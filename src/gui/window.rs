use super::desktop::Desktop;
use super::editor::Editor;
use super::graph::Graph;
use super::{link, mice, service};
use crate::cli;
use adw::prelude::*;
use gtk::{gio, glib};
use mousecurve::accel::Profile;
use mousecurve::config::{Paths, Settings, profiles};
use mousecurve::ipc::{Message, Status};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Edits reach the disk, and so the engine, this long after the last change.
const SAVE_DELAY: Duration = Duration::from_millis(250);
/// Below this width the graph moves above the controls.
const NARROW_WIDTH_SP: f64 = 800.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Engine {
    Unknown,
    Unreachable,
    Running,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BannerAction {
    None,
    StartService,
    FlattenDesktop,
}

pub struct Window {
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    banner: adw::Banner,
    banner_action: Cell<BannerAction>,
    profile_button: gtk::MenuButton,
    profile_menu: gio::Menu,
    paths: Paths,
    settings: Rc<RefCell<Settings>>,
    profile: Rc<RefCell<Profile>>,
    /// The active profile as it is on disk.
    saved: RefCell<Profile>,
    names: RefCell<Vec<String>>,
    pending_save: RefCell<Option<glib::SourceId>>,
    engine: Cell<Engine>,
    status: RefCell<Status>,
    desktop: Desktop,
    desktop_accelerates: Cell<bool>,
    graph: Rc<Graph>,
    editor: Rc<Editor>,
    monitors: RefCell<Vec<gio::FileMonitor>>,
}

impl Window {
    pub fn new(application: &adw::Application, paths: Paths, settings: Settings, profile: Profile) -> Rc<Self> {
        let profile = Rc::new(RefCell::new(profile));
        let saved = RefCell::new(profile.borrow().clone());
        let window = Rc::new_cyclic(|weak: &std::rc::Weak<Window>| {
            let weak = weak.clone();
            let changed = Rc::new(move || {
                if let Some(window) = weak.upgrade() {
                    window.profile_edited();
                }
            });
            Window {
                window: adw::ApplicationWindow::builder()
                    .application(application)
                    .title("mousecurve")
                    .default_width(980)
                    .default_height(640)
                    .width_request(360)
                    .height_request(480)
                    .build(),
                toasts: adw::ToastOverlay::new(),
                banner: adw::Banner::new(""),
                banner_action: Cell::new(BannerAction::None),
                profile_button: gtk::MenuButton::builder()
                    .always_show_arrow(true)
                    .tooltip_text("Switch Profile")
                    .css_classes(["flat"])
                    .build(),
                profile_menu: gio::Menu::new(),
                paths,
                settings: Rc::new(RefCell::new(settings)),
                graph: Graph::new(Rc::clone(&profile)),
                editor: Editor::new(Rc::clone(&profile), changed),
                profile,
                saved,
                names: RefCell::new(Vec::new()),
                pending_save: RefCell::new(None),
                engine: Cell::new(Engine::Unknown),
                status: RefCell::new(Status::default()),
                desktop: Desktop::detect(),
                desktop_accelerates: Cell::new(false),
                monitors: RefCell::new(Vec::new()),
            }
        });
        window.build(application);
        window.reload_names();
        window.show_active_profile();
        window.watch_files();
        let weak = Rc::downgrade(&window);
        link::follow(move |message| {
            if let Some(window) = weak.upgrade() {
                window.engine_message(message);
            }
        });
        window
    }

    pub fn present(&self) {
        self.window.present();
    }

    fn build(self: &Rc<Self>, application: &adw::Application) {
        let primary = gio::Menu::new();
        primary.append(Some("_Mice & Startup"), Some("win.mice"));
        primary.append(Some("_Import from Raw Accel…"), Some("win.import"));
        primary.append(Some("_About mousecurve"), Some("win.about"));
        let primary_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main Menu")
            .menu_model(&primary)
            .primary(true)
            .build();

        let actions = gio::Menu::new();
        actions.append(Some("_New Profile…"), Some("win.new-profile"));
        actions.append(Some("_Duplicate"), Some("win.duplicate-profile"));
        actions.append(Some("_Rename…"), Some("win.rename-profile"));
        actions.append(Some("Reset to _Defaults"), Some("win.reset-profile"));
        actions.append(Some("De_lete"), Some("win.delete-profile"));
        let menu = gio::Menu::new();
        menu.append_section(None, &self.profile_menu);
        menu.append_section(None, &actions);
        self.profile_button.set_menu_model(Some(&menu));

        let header = adw::HeaderBar::builder().title_widget(&self.profile_button).build();
        header.pack_end(&primary_button);

        let editor = self.editor.widget();
        editor.set_width_request(360);
        editor.set_vexpand(true);
        // Side by side, the graph and the controls share the width equally.
        let content = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).homogeneous(true).build();
        content.append(self.graph.widget());
        content.append(editor);
        self.toasts.set_child(Some(&content));

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.add_top_bar(&self.banner);
        toolbar.set_content(Some(&self.toasts));
        self.window.set_content(Some(&toolbar));
        if super::DEVELOPMENT {
            self.window.add_css_class("devel");
        }

        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            NARROW_WIDTH_SP,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&content, "homogeneous", Some(&false.to_value()));
        narrow.add_setter(editor, "width-request", Some(&(-1i32).to_value()));
        // Narrow, the graph moves into the controls' scrolling column, so it
        // can stay large and still leave the controls room.
        let weak = Rc::downgrade(self);
        let stacked_content = content.clone();
        narrow.connect_apply(move |_| {
            let Some(window) = weak.upgrade() else { return };
            let graph = window.graph.widget();
            stacked_content.remove(graph);
            window.graph.set_stacked(true);
            window.editor.set_header(Some(graph.upcast_ref()));
        });
        let weak = Rc::downgrade(self);
        let side_content = content.clone();
        narrow.connect_unapply(move |_| {
            let Some(window) = weak.upgrade() else { return };
            let graph = window.graph.widget();
            window.editor.set_header(None);
            window.graph.set_stacked(false);
            side_content.prepend(graph);
        });
        self.window.add_breakpoint(narrow);

        let weak = Rc::downgrade(self);
        self.banner.connect_button_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                window.banner_clicked();
            }
        });
        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            if let Some(window) = weak.upgrade() {
                window.save_now();
            }
            glib::Propagation::Proceed
        });

        let switch = gio::SimpleAction::new_stateful(
            "profile",
            Some(glib::VariantTy::STRING),
            &self.profile.borrow().name.to_variant(),
        );
        let weak = Rc::downgrade(self);
        switch.connect_activate(move |_, target| {
            if let (Some(window), Some(name)) = (weak.upgrade(), target.and_then(|t| t.get::<String>())) {
                window.switch_to(&name);
            }
        });
        self.window.add_action(&switch);
        self.add_action("new-profile", |window| window.new_profile());
        self.add_action("duplicate-profile", |window| window.duplicate_profile());
        self.add_action("rename-profile", |window| window.rename_profile());
        self.add_action("delete-profile", |window| window.delete_profile());
        self.add_action("reset-profile", |window| window.reset_profile());
        self.add_action("mice", |window| window.show_mice());
        self.add_action("import", |window| {
            glib::spawn_future_local(async move { window.import_rawaccel().await });
        });
        self.add_action("about", |window| window.show_about());
        application.set_accels_for_action("window.close", &["<Ctrl>w"]);
        application.set_accels_for_action("win.new-profile", &["<Ctrl>n"]);
    }

    fn add_action(self: &Rc<Self>, name: &str, activate: fn(Rc<Self>)) {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, _| {
            if let Some(window) = weak.upgrade() {
                activate(window);
            }
        });
        self.window.add_action(&action);
    }

    fn action(&self, name: &str) -> Option<gio::SimpleAction> {
        self.window.lookup_action(name).and_downcast::<gio::SimpleAction>()
    }

    fn toast(&self, message: &str) {
        self.toasts.add_toast(adw::Toast::new(message));
    }

    fn report(&self, error: &anyhow::Error) {
        self.toast(&format!("{error:#}"));
    }

    // Editing and saving

    fn profile_edited(self: &Rc<Self>) {
        self.graph.redraw();
        let problem = profiles::validate(&self.profile.borrow()).err().map(|error| error.to_string());
        self.editor.show_problem(problem.as_deref());
        if problem.is_some() {
            return;
        }
        if let Some(source) = self.pending_save.borrow_mut().take() {
            source.remove();
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(SAVE_DELAY, move || {
            if let Some(window) = weak.upgrade() {
                window.pending_save.borrow_mut().take();
                window.write_profile();
            }
        });
        *self.pending_save.borrow_mut() = Some(source);
    }

    /// Writes pending edits right away.
    fn save_now(&self) {
        if let Some(source) = self.pending_save.borrow_mut().take() {
            source.remove();
            self.write_profile();
        }
    }

    fn write_profile(&self) {
        let profile = self.profile.borrow().clone();
        if profile == *self.saved.borrow() {
            return;
        }
        match profiles::save(&self.paths.profiles, &profile) {
            Ok(()) => *self.saved.borrow_mut() = profile,
            Err(error) => self.report(&error),
        }
    }

    fn save_settings(&self) {
        if let Err(error) = self.settings.borrow().save(&self.paths.settings) {
            self.report(&error);
        }
    }

    // Profiles

    fn reload_names(&self) {
        let names = profiles::list(&self.paths.profiles).unwrap_or_default();
        self.profile_menu.remove_all();
        for name in &names {
            let item = gio::MenuItem::new(Some(&name.replace('_', "__")), None);
            item.set_action_and_target_value(Some("win.profile"), Some(&name.to_variant()));
            self.profile_menu.append_item(&item);
        }
        if let Some(delete) = self.action("delete-profile") {
            delete.set_enabled(names.len() > 1);
        }
        *self.names.borrow_mut() = names;
    }

    fn show_active_profile(&self) {
        let name = self.profile.borrow().name.clone();
        self.profile_button.set_label(&name);
        if let Some(switch) = self.action("profile") {
            switch.set_state(&name.to_variant());
        }
        self.editor.refresh();
        self.editor.show_problem(None);
        self.graph.redraw();
    }

    /// Shows `profile` without changing which profile is active on disk.
    fn load_profile(&self, profile: Profile) {
        *self.saved.borrow_mut() = profile.clone();
        *self.profile.borrow_mut() = profile;
        self.show_active_profile();
    }

    fn switch_to(&self, name: &str) {
        self.save_now();
        match profiles::load(&self.paths.profiles, name) {
            Ok(profile) => {
                self.settings.borrow_mut().profile = name.to_owned();
                self.save_settings();
                self.load_profile(profile);
            }
            Err(error) => self.report(&error),
        }
    }

    fn new_profile(self: Rc<Self>) {
        let suggestion = profiles::free_name(&self.paths.profiles, "New Profile");
        self.ask_name("New Profile", "_Create", &suggestion, None, |window, name| {
            let profile = Profile { name: name.clone(), ..Profile::default() };
            match profiles::save(&window.paths.profiles, &profile) {
                Ok(()) => {
                    window.reload_names();
                    window.switch_to(&name);
                }
                Err(error) => window.report(&error),
            }
        });
    }

    fn duplicate_profile(self: Rc<Self>) {
        self.save_now();
        let mut copy = self.profile.borrow().clone();
        copy.name = profiles::free_name(&self.paths.profiles, &format!("{} Copy", copy.name));
        match profiles::save(&self.paths.profiles, &copy) {
            Ok(()) => {
                self.reload_names();
                self.switch_to(&copy.name);
                self.toast(&format!("Created “{}”", copy.name));
            }
            Err(error) => self.report(&error),
        }
    }

    fn rename_profile(self: Rc<Self>) {
        let current = self.profile.borrow().name.clone();
        self.ask_name("Rename Profile", "_Rename", &current.clone(), Some(current.clone()), move |window, name| {
            if name == current {
                return;
            }
            window.save_now();
            if let Err(error) = profiles::rename(&window.paths.profiles, &current, &name) {
                window.report(&error);
                return;
            }
            window.settings.borrow_mut().profile = name.clone();
            window.save_settings();
            window.profile.borrow_mut().name = name.clone();
            window.saved.borrow_mut().name = name;
            window.reload_names();
            window.show_active_profile();
        });
    }

    /// Puts every value of the profile back to Raw Accel's defaults, with a
    /// way back.
    fn reset_profile(self: Rc<Self>) {
        let before = self.profile.borrow().clone();
        let defaults = Profile { name: before.name.clone(), ..Profile::default() };
        if before == defaults {
            self.toast("Already at the defaults");
            return;
        }
        self.replace_profile(defaults);
        let toast = adw::Toast::builder().title(format!("Reset “{}”", before.name)).button_label("_Undo").build();
        let weak = Rc::downgrade(&self);
        toast.connect_button_clicked(move |_| {
            if let Some(window) = weak.upgrade()
                && window.profile.borrow().name == before.name
            {
                window.replace_profile(before.clone());
            }
        });
        self.toasts.add_toast(toast);
    }

    /// Swaps in new values for the active profile and saves them like an edit.
    fn replace_profile(self: &Rc<Self>, profile: Profile) {
        *self.profile.borrow_mut() = profile;
        self.editor.refresh();
        self.profile_edited();
    }

    /// Deletes right away and offers to undo, rather than asking first.
    fn delete_profile(self: Rc<Self>) {
        self.save_now();
        let name = self.profile.borrow().name.clone();
        let Some(next) = self.names.borrow().iter().find(|other| **other != name).cloned() else { return };
        let path = self.paths.profile(&name);
        let backup = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => return self.report(&error.into()),
        };
        if let Err(error) = profiles::delete(&self.paths.profiles, &name) {
            return self.report(&error);
        }
        self.reload_names();
        self.switch_to(&next);
        let toast = adw::Toast::builder().title(format!("Deleted “{name}”")).button_label("_Undo").build();
        let weak = Rc::downgrade(&self);
        toast.connect_button_clicked(move |_| {
            let Some(window) = weak.upgrade() else { return };
            match std::fs::write(&path, &backup) {
                Ok(()) => {
                    window.reload_names();
                    window.switch_to(&name);
                }
                Err(error) => window.report(&error.into()),
            }
        });
        self.toasts.add_toast(toast);
    }

    fn ask_name(
        self: &Rc<Self>,
        heading: &str,
        confirm: &str,
        initial: &str,
        current: Option<String>,
        done: impl Fn(Rc<Self>, String) + 'static,
    ) {
        let dialog = adw::AlertDialog::new(Some(heading), None);
        dialog.add_responses(&[("cancel", "_Cancel"), ("ok", confirm)]);
        dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("ok"));
        dialog.set_close_response("cancel");
        let entry = gtk::Entry::builder().text(initial).activates_default(true).build();
        dialog.set_extra_child(Some(&entry));
        let paths = self.paths.clone();
        let check = {
            let dialog = dialog.clone();
            move |entry: &gtk::Entry| {
                let name = entry.text().trim().to_owned();
                let problem = match profiles::check_name(&name) {
                    Err(error) => Some(error.to_string()),
                    Ok(()) if current.as_deref() != Some(&name) && paths.profile(&name).exists() => {
                        Some("A profile with this name already exists".to_owned())
                    }
                    Ok(()) => None,
                };
                dialog.set_body(problem.as_deref().unwrap_or(""));
                dialog.set_response_enabled("ok", problem.is_none());
            }
        };
        check(&entry);
        entry.connect_changed(check);
        let weak = Rc::downgrade(self);
        dialog.connect_response(Some("ok"), move |_, _| {
            if let Some(window) = weak.upgrade() {
                done(window, entry.text().trim().to_owned());
            }
        });
        dialog.present(Some(&self.window));
    }

    // Files changed by someone else, like `mousecurve use`

    fn watch_files(self: &Rc<Self>) {
        let mut monitors = Vec::new();
        for directory in [&self.paths.directory, &self.paths.profiles] {
            let file = gio::File::for_path(directory);
            match file.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
                Ok(monitor) => {
                    let weak = Rc::downgrade(self);
                    monitor.connect_changed(move |_, _, _, _| {
                        if let Some(window) = weak.upgrade() {
                            window.files_changed();
                        }
                    });
                    monitors.push(monitor);
                }
                Err(error) => self.toast(&format!("Changes made elsewhere will not show up: {error}")),
            }
        }
        *self.monitors.borrow_mut() = monitors;
    }

    fn files_changed(&self) {
        if profiles::list(&self.paths.profiles).unwrap_or_default() != *self.names.borrow() {
            self.reload_names();
        }
        let Ok(settings) = Settings::load(&self.paths.settings) else { return };
        let active = settings.profile.clone();
        if settings != *self.settings.borrow() {
            *self.settings.borrow_mut() = settings;
        }
        if active != self.profile.borrow().name {
            self.save_now();
            if let Ok(profile) = profiles::load(&self.paths.profiles, &active) {
                self.load_profile(profile);
            }
        } else if self.pending_save.borrow().is_none()
            && let Ok(profile) = profiles::load(&self.paths.profiles, &active)
            && profile != *self.saved.borrow()
        {
            self.load_profile(profile);
        }
    }

    // The engine

    fn engine_message(&self, message: Option<Message>) {
        match message {
            Some(Message::Speed(speed)) => self.graph.show_live_speed(speed),
            Some(Message::SteppedAside) => {}
            Some(Message::Status(status)) => {
                let mice_changed = status.mice != self.status.borrow().mice || self.engine.get() != Engine::Running;
                self.engine.set(Engine::Running);
                *self.status.borrow_mut() = status;
                if mice_changed {
                    self.desktop_accelerates.set(self.desktop.accelerates(&self.status.borrow().mice));
                }
                self.update_banner();
            }
            None => {
                if self.engine.replace(Engine::Unreachable) != Engine::Unreachable {
                    self.update_banner();
                }
            }
        }
    }

    fn update_banner(&self) {
        let status = self.status.borrow();
        let (title, button, action) = if self.engine.get() == Engine::Unreachable {
            ("The background service is not running".to_owned(), "_Start", BannerAction::StartService)
        } else if self.engine.get() == Engine::Unknown {
            (String::new(), "", BannerAction::None)
        } else if !status.problem.is_empty() {
            (format!("Changes are not applied: {}", status.problem), "", BannerAction::None)
        } else if self.desktop_accelerates.get() {
            (
                format!("{} also accelerates the pointer, which distorts your curve", self.desktop.name()),
                "_Turn Off",
                BannerAction::FlattenDesktop,
            )
        } else {
            (String::new(), "", BannerAction::None)
        };
        self.banner.set_title(&glib::markup_escape_text(&title));
        self.banner.set_button_label(if button.is_empty() { None } else { Some(button) });
        self.banner.set_revealed(!title.is_empty());
        self.banner_action.set(action);
    }

    fn banner_clicked(&self) {
        match self.banner_action.get() {
            BannerAction::StartService => {
                if !service::start() {
                    self.toast("Could not start the background service");
                }
            }
            BannerAction::FlattenDesktop => {
                let mice = self.status.borrow().mice.clone();
                match self.desktop.make_flat(&mice) {
                    Ok(()) => {
                        self.desktop_accelerates.set(self.desktop.accelerates(&mice));
                        self.update_banner();
                    }
                    Err(error) => self.report(&error),
                }
            }
            BannerAction::None => {}
        }
    }

    // Menu items

    fn show_mice(self: Rc<Self>) {
        let connected = (self.engine.get() == Engine::Running).then(|| self.status.borrow().mice.clone());
        let weak = Rc::downgrade(&self);
        mice::present(
            &self.window,
            Rc::clone(&self.settings),
            connected.as_deref(),
            Rc::new(move || {
                if let Some(window) = weak.upgrade() {
                    window.save_settings();
                }
            }),
        );
    }

    async fn import_rawaccel(self: Rc<Self>) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Raw Accel settings"));
        filter.add_suffix("json");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder().title("Import from Raw Accel").modal(true).filters(&filters).build();
        let Ok(file) = dialog.open_future(Some(&self.window)).await else { return };
        let result = file
            .load_contents_future()
            .await
            .map_err(anyhow::Error::from)
            .and_then(|(bytes, _)| cli::import(&self.paths, std::str::from_utf8(&bytes)?));
        match result {
            Ok(names) => {
                self.reload_names();
                if let Some(first) = names.first() {
                    self.switch_to(first);
                }
                let toast = match names.len() {
                    1 => "Imported 1 profile".to_owned(),
                    count => format!("Imported {count} profiles"),
                };
                self.toast(&toast);
            }
            Err(error) => self.report(&error.context("Could not import")),
        }
    }

    fn show_about(self: Rc<Self>) {
        let about = adw::AboutDialog::builder()
            .application_name("mousecurve")
            .application_icon("input-mouse")
            .version(env!("CARGO_PKG_VERSION"))
            .website(env!("CARGO_PKG_REPOSITORY"))
            .license_type(gtk::License::MitX11)
            .build();
        about.add_credit_section(Some("Curve math ported from"), &["Raw Accel https://github.com/RawAccelOfficial/rawaccel"]);
        about.present(Some(&self.window));
    }
}
