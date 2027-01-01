mod profiles;

use super::desktop::{self, Desktop};
use super::editor::{Editor, MORE, SHADOW};
use super::graph::Graph;
use super::info;
use super::link;
use super::mice::Mice;
use adw::prelude::*;
use gtk::{gio, glib};
use mousecurve_core::accel::Axis;
use mousecurve_core::config::{self, BadFile, Config, Profiles, validate_profile};
use mousecurve_core::engine;
use mousecurve_core::status::Status;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const SAVE_DELAY: Duration = Duration::from_millis(250);
const NARROW_WIDTH_SP: f64 = 900.0;
const SMALLEST_WIDTH_SP: f64 = 520.0;
const WIDE_CONTENT: i32 = 1240;
const EDITOR_WIDTH: i32 = 450;
const PAGE_MARGIN: i32 = 12;
const WIDE_GRAPH_HEIGHT: i32 = 380;
const NARROW_GRAPH_HEIGHT: i32 = 260;
const NARROW_CONTENT: i32 = 560;

const WIDE: &str = "wide";
const NARROW: &str = "narrow";
const GRAPH: &str = "graph";
const MICE: &str = "mice";
const EDITOR: &str = "editor";

#[derive(Clone, Copy, PartialEq, Eq)]
enum BannerAction {
    None,
    FlattenDesktop,
    ShowFileProblem,
}

#[derive(Clone)]
struct FileProblem {
    /// None if no single file is at fault.
    file: Option<PathBuf>,
    details: String,
}

pub struct Window {
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    banner: adw::Banner,
    banner_action: Cell<BannerAction>,
    folder: PathBuf,
    config: Rc<RefCell<Config>>,
    saved: RefCell<Config>,
    pending_save: RefCell<Option<glib::SourceId>>,
    status: RefCell<Option<Status>>,
    apply_problem: RefCell<String>,
    curve_problem: RefCell<String>,
    file_problem: RefCell<Option<FileProblem>>,
    problem_dialog: RefCell<Option<adw::AlertDialog>>,
    desktop: Desktop,
    desktop_accelerates: Cell<bool>,
    kernel_driver: Cell<Option<&'static str>>,
    profile_button: gtk::MenuButton,
    switch: gtk::Switch,
    switch_label: gtk::Label,
    layouts: adw::MultiLayoutView,
    graph: Rc<Graph>,
    editor: Rc<Editor>,
    mice: Rc<Mice>,
    monitors: RefCell<Vec<gio::FileMonitor>>,
}

impl Window {
    /// A file that does not load leaves the defaults showing and nothing saved, so the file stays as it is.
    pub fn new(application: &adw::Application, folder: PathBuf, loaded: anyhow::Result<Config>) -> Rc<Self> {
        let (config, file_problem) = match loaded {
            Ok(config) => (config, None),
            Err(error) => (Config::default(), Some(file_problem(&error))),
        };
        let saved = RefCell::new(config.clone());
        let config = Rc::new(RefCell::new(config));
        let window = Rc::new_cyclic(|weak: &std::rc::Weak<Window>| {
            let edited = weak.clone();
            let changed = Rc::new(move || {
                if let Some(window) = edited.upgrade() {
                    window.profile_edited();
                }
            });
            let moved = weak.clone();
            let point_moved = move |index, speed, sensitivity| {
                if let Some(window) = moved.upgrade() {
                    window.editor.move_point(index, speed, sensitivity);
                }
            };
            let mice = weak.clone();
            let mice_changed = Rc::new(move || {
                if let Some(window) = mice.upgrade() {
                    window.write();
                    window.show_status();
                }
            });
            let axis = Rc::new(Cell::new(Axis::X));
            Window {
                window: adw::ApplicationWindow::builder()
                    .application(application)
                    .title("mousecurve")
                    .default_width(1100)
                    .default_height(760)
                    .width_request(400)
                    .height_request(480)
                    .build(),
                toasts: adw::ToastOverlay::new(),
                banner: adw::Banner::new(""),
                banner_action: Cell::new(BannerAction::None),
                folder,
                profile_button: gtk::MenuButton::builder()
                    .tooltip_text("Profiles")
                    .always_show_arrow(true)
                    .can_shrink(true)
                    .css_classes(["flat"])
                    .build(),
                switch: gtk::Switch::new(),
                switch_label: gtk::Label::new(Some("Acceleration")),
                layouts: adw::MultiLayoutView::new(),
                graph: Graph::new(Rc::clone(&config), Rc::clone(&axis), point_moved),
                editor: Editor::new(Rc::clone(&config), axis, changed),
                mice: Mice::new(Rc::clone(&config), mice_changed),
                config,
                saved,
                pending_save: RefCell::new(None),
                status: RefCell::new(None),
                apply_problem: RefCell::new(String::new()),
                curve_problem: RefCell::new(String::new()),
                file_problem: RefCell::new(None),
                problem_dialog: RefCell::new(None),
                desktop: Desktop::detect(),
                desktop_accelerates: Cell::new(false),
                kernel_driver: Cell::new(None),
                monitors: RefCell::default(),
            }
        });
        window.build(application);
        window.show_curve();
        window.set_file_problem(file_problem);
        window.watch_files();
        link::follow(
            weak!(&window, |window, status| {
                window.status_changed(status);
            }),
            weak!(&window, |window, speed| {
                if window.config.borrow().active {
                    window.graph.show_live_speed(speed);
                }
            }),
        );
        window
    }

    pub fn present(&self) {
        self.window.present();
    }

    fn build(self: &Rc<Self>, application: &adw::Application) {
        let primary = gio::Menu::new();
        primary.append(Some("_Import Settings…"), Some("win.import"));
        primary.append(Some("_About mousecurve"), Some("win.about"));
        let primary_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main Menu")
            .menu_model(&primary)
            .primary(true)
            .build();

        self.switch.set_valign(gtk::Align::Center);
        self.switch.set_tooltip_text(Some("Accelerate Your Mice"));
        self.switch.connect_active_notify(weak!(self, |window, switch| {
            window.set_active(switch.is_active());
        }));
        let switch = gtk::Box::builder().spacing(9).margin_start(6).build();
        switch.append(&self.switch);
        switch.append(&self.switch_label);
        let switch_info = info::button("When off, every mouse moves as if mousecurve were not there.");
        switch.append(&switch_info);

        let header = adw::HeaderBar::new();
        header.pack_start(&switch);
        header.set_title_widget(Some(&self.profile_button));
        header.pack_end(&primary_button);

        self.layouts.add_layout(wide_layout());
        self.layouts.add_layout(narrow_layout());
        self.layouts.set_child(GRAPH, self.graph.widget());
        self.layouts.set_child(MICE, &self.mice.group);
        for widget in [self.graph.widget().upcast_ref::<gtk::Widget>(), self.mice.group.upcast_ref()] {
            widget.set_margin_start(SHADOW);
            widget.set_margin_end(SHADOW);
        }
        self.graph.widget().set_margin_top(SHADOW);
        self.layouts.set_child(EDITOR, self.editor.widget());

        let main = adw::ToolbarView::new();
        main.add_top_bar(&header);
        main.add_top_bar(&self.banner);
        main.set_content(Some(&self.layouts));
        let pages = adw::NavigationView::new();
        pages.add(&adw::NavigationPage::new(&main, "mousecurve"));
        pages.add(&adw::NavigationPage::with_tag(&self.more_page(), "More Settings", MORE));
        self.toasts.set_child(Some(&pages));
        self.window.set_content(Some(&self.toasts));
        if super::DEVELOPMENT {
            self.window.add_css_class("devel");
        }

        let below = |width| {
            let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
                adw::BreakpointConditionLengthType::MaxWidth,
                width,
                adw::LengthUnit::Sp,
            ));
            breakpoint.add_setter(&self.layouts, "layout-name", Some(&NARROW.to_value()));
            breakpoint
        };
        self.window.add_breakpoint(below(NARROW_WIDTH_SP));
        let smallest = below(SMALLEST_WIDTH_SP);
        smallest.add_setter(&self.switch_label, "label", Some(&"Accel".to_value()));
        smallest.add_setter(&switch_info, "visible", Some(&false.to_value()));
        self.window.add_breakpoint(smallest);
        self.graph.set_height(WIDE_GRAPH_HEIGHT);
        self.layouts.connect_layout_name_notify(weak!(self, |window, layouts| {
            let narrow = layouts.layout_name().as_deref() == Some(NARROW);
            window.graph.set_height(if narrow { NARROW_GRAPH_HEIGHT } else { WIDE_GRAPH_HEIGHT });
        }));

        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            if let Some(window) = weak.upgrade() {
                window.save_now();
            }
            glib::Propagation::Proceed
        });

        self.add_profile_actions();
        self.add_action("import", |window| {
            glib::spawn_future_local(async move { window.import().await });
        });
        self.add_action("about", |window| window.show_about());
        application.set_accels_for_action("window.close", &["<Ctrl>w"]);
    }

    fn more_page(self: &Rc<Self>) -> adw::ToolbarView {
        let banner = adw::Banner::new("");
        for property in ["title", "button-label", "revealed"] {
            self.banner.bind_property(property, &banner, property).sync_create().build();
        }
        for banner in [&self.banner, &banner] {
            banner.connect_button_clicked(weak!(self, |window, _| {
                window.banner_clicked();
            }));
        }
        let content = scroller(self.editor.more_page(), NARROW_CONTENT);
        self.layouts.bind_property("sensitive", &content, "sensitive").sync_create().build();
        let page = adw::ToolbarView::new();
        page.add_top_bar(&adw::HeaderBar::new());
        page.add_top_bar(&banner);
        page.set_content(Some(&content));
        page
    }

    fn add_action(self: &Rc<Self>, name: &str, activate: fn(Rc<Self>)) {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(weak!(self, |window, _, _| {
            activate(window);
        }));
        self.window.add_action(&action);
    }

    fn toast(&self, message: &str) {
        self.toasts.add_toast(plain_toast(message));
    }

    fn report(&self, error: &anyhow::Error) {
        self.toast(&format!("{error:#}"));
    }

    fn profile_edited(self: &Rc<Self>) {
        self.graph.redraw();
        self.update_profile_actions();
        let problem = validate_profile(self.config.borrow().profiles.current()).err().map(|error| error.to_string());
        if *self.curve_problem.borrow() != problem.clone().unwrap_or_default() {
            *self.curve_problem.borrow_mut() = problem.clone().unwrap_or_default();
            self.update_banner();
        }
        if problem.is_some() {
            return;
        }
        if let Some(source) = self.pending_save.borrow_mut().take() {
            source.remove();
        }
        let source = glib::timeout_add_local_once(
            SAVE_DELAY,
            weak!(self, |window| {
                window.pending_save.borrow_mut().take();
                window.write();
            }),
        );
        *self.pending_save.borrow_mut() = Some(source);
    }

    fn save_now(&self) {
        if let Some(source) = self.pending_save.borrow_mut().take() {
            source.remove();
            self.write();
        }
    }

    fn savable(&self) -> Config {
        let mut config = self.config.borrow().clone();
        if validate_profile(config.profiles.current()).is_err() {
            config.profiles = self.saved.borrow().profiles.clone();
        }
        config
    }

    fn write(&self) {
        if self.file_problem.borrow().is_some() {
            return;
        }
        let config = self.savable();
        if config == *self.saved.borrow() {
            return;
        }
        let saved = config::lock(&self.folder).and_then(|_lock| {
            config.save(&self.folder, &self.saved.borrow())?;
            self.apply(&config);
            Ok(())
        });
        match saved {
            Ok(()) => *self.saved.borrow_mut() = config,
            Err(error) => self.report(&error),
        }
    }

    fn apply(&self, config: &Config) {
        if self.file_problem.borrow().is_some() {
            return;
        }
        let problem = engine::apply(config).err().map(|error| format!("{error:#}")).unwrap_or_default();
        if *self.apply_problem.borrow() != problem {
            *self.apply_problem.borrow_mut() = problem;
            self.update_banner();
        }
    }

    fn set_active(&self, active: bool) {
        if self.config.borrow().active == active {
            return;
        }
        self.config.borrow_mut().active = active;
        self.show_active();
        self.write();
        self.show_status();
    }

    fn show_active(&self) {
        let active = self.config.borrow().active;
        let readable = self.file_problem.borrow().is_none();
        self.switch.set_active(active);
        self.switch.set_sensitive(readable);
        self.profile_button.set_sensitive(readable);
        self.layouts.set_sensitive(readable);
        self.graph.redraw();
    }

    fn show_curve(&self) {
        self.show_active();
        self.show_profiles();
        self.editor.refresh();
        self.curve_problem.borrow_mut().clear();
        self.update_banner();
        self.graph.redraw();
    }

    fn toast_with_undo(self: &Rc<Self>, message: &str, undo: impl Fn(&Rc<Self>) + 'static) {
        let toast = plain_toast(message);
        toast.set_button_label(Some("_Undo"));
        toast.connect_button_clicked(weak!(self, |window, _| {
            undo(&window);
        }));
        self.toasts.add_toast(toast);
    }

    fn replace_profiles(self: &Rc<Self>, profiles: Profiles) {
        self.config.borrow_mut().profiles = profiles;
        self.show_profiles();
        self.editor.refresh();
        self.profile_edited();
    }

    fn watch_files(self: &Rc<Self>) {
        let profiles = self.folder.join("profiles");
        let _ = std::fs::create_dir_all(&profiles);
        for folder in [&self.folder, &profiles] {
            match gio::File::for_path(folder)
                .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
            {
                Ok(monitor) => {
                    monitor.connect_changed(weak!(self, |window, _, _, _, _| {
                        window.file_changed();
                    }));
                    self.monitors.borrow_mut().push(monitor);
                }
                Err(error) => self.toast(&format!("Changes made elsewhere will not show up: {error}")),
            }
        }
    }

    fn set_file_problem(&self, problem: Option<FileProblem>) {
        let readable = problem.is_none();
        *self.file_problem.borrow_mut() = problem;
        let dialog = if readable { self.problem_dialog.take() } else { None };
        if let Some(dialog) = dialog {
            dialog.force_close();
        }
        if let Some(import) = self.window.lookup_action("import").and_downcast::<gio::SimpleAction>() {
            import.set_enabled(readable);
        }
        self.show_active();
        self.update_banner();
    }

    fn file_changed(&self) {
        let config = match Config::load(&self.folder) {
            Ok(config) => config,
            Err(error) => {
                if self.pending_save.borrow().is_none() {
                    self.set_file_problem(Some(file_problem(&error)));
                }
                return;
            }
        };
        if self.file_problem.borrow().is_some() {
            self.use_loaded(config);
            return;
        }
        if self.pending_save.borrow().is_some() {
            if config.active != self.config.borrow().active {
                self.config.borrow_mut().active = config.active;
                self.saved.borrow_mut().active = config.active;
                self.show_active();
            }
            return;
        }
        // The files hold only the chosen curves' settings; comparing them keeps the others this session set.
        let saved = self.saved.borrow().clone();
        if config.files().ok() != saved.files().ok() || !config.profiles.broken().eq(saved.profiles.broken()) {
            self.use_loaded(config);
        }
    }

    fn use_loaded(&self, config: Config) {
        *self.saved.borrow_mut() = config.clone();
        *self.config.borrow_mut() = config;
        self.set_file_problem(None);
        self.show_curve();
        self.show_mice();
    }

    fn show_file_problem(self: &Rc<Self>) {
        let Some(FileProblem { file, details }) = self.file_problem.borrow().clone() else { return };
        let body = match &file {
            Some(file) => format!(
                "Until {} is fixed, mousecurve shows the defaults and saves nothing. Start Over sets the file aside \
                 as {}.",
                home_relative(file),
                backup_path(file).file_name().unwrap_or_default().to_string_lossy()
            ),
            None => "Until this is fixed, mousecurve shows the defaults and saves nothing.".to_owned(),
        };
        let dialog = adw::AlertDialog::builder()
            .heading("Settings File Problem")
            .body(body)
            .extra_child(&problem_card(&details))
            .close_response("close")
            .build();
        dialog.add_response("close", "_Close");
        if let Some(file) = file {
            dialog.add_responses(&[("open", "_Open File"), ("start-over", "_Start Over")]);
            dialog.set_response_appearance("start-over", adw::ResponseAppearance::Destructive);
            dialog.connect_response(
                None,
                weak!(self, |window, _, response| {
                    match response {
                        "open" => window.open_file(&file),
                        "start-over" => window.start_over(&file),
                        _ => {}
                    }
                }),
            );
        }
        dialog.connect_closed(weak!(self, |window, _| {
            window.problem_dialog.take();
        }));
        dialog.present(Some(&self.window));
        self.problem_dialog.replace(Some(dialog));
    }

    fn open_file(&self, file: &Path) {
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(file)));
        let toasts = self.toasts.clone();
        launcher.launch(Some(&self.window), gio::Cancellable::NONE, move |result| {
            if let Err(error) = result {
                toasts.add_toast(plain_toast(&format!("Could not open the file: {error}")));
            }
        });
    }

    fn start_over(&self, file: &Path) {
        // Every file may be empty, but a profile in use has to exist.
        match std::fs::rename(file, backup_path(file)).and_then(|()| std::fs::write(file, "")) {
            Ok(()) => match Config::load(&self.folder) {
                Ok(config) => self.use_loaded(config),
                Err(error) => self.set_file_problem(Some(file_problem(&error))),
            },
            Err(error) => self.toast(&format!("Could not set the file aside: {error}")),
        }
    }

    fn show_mice(&self) {
        if let Some(status) = self.status.borrow().as_ref() {
            self.mice.show(status);
        }
    }

    /// Without waiting for the next look at the engine.
    fn show_status(&self) {
        self.status_changed(&Status::read());
    }

    fn status_changed(&self, status: &Status) {
        let engine = |status: &Status| {
            (status.reachable(), status.mice.iter().map(|entry| entry.mouse.clone()).collect::<Vec<_>>())
        };
        let previous = self.status.replace(Some(status.clone()));
        if previous.as_ref().map(engine) != Some(engine(status)) {
            self.desktop_accelerates.set(self.desktop.accelerates());
            self.kernel_driver.set(desktop::kernel_driver());
            if status.reachable() {
                self.apply(&self.saved.borrow().clone());
            }
        }
        self.show_mice();
        self.update_banner();
    }

    fn banner(&self) -> (String, &'static str, BannerAction) {
        let plain = |title: String| (title, "", BannerAction::None);
        if self.file_problem.borrow().is_some() {
            return (
                "The settings file has a problem, so changes are not saved".into(),
                "_Show More",
                BannerAction::ShowFileProblem,
            );
        }
        if !self.curve_problem.borrow().is_empty() {
            return plain(format!("The curve is not saved: {}", self.curve_problem.borrow()));
        }
        if let Some(problem) = self.status.borrow().as_ref().and_then(|status| status.problem.clone()) {
            return plain(problem);
        }
        if !self.apply_problem.borrow().is_empty() {
            plain(format!("Changes are not applied: {}", self.apply_problem.borrow()))
        } else if let Some(driver) = self.kernel_driver.get() {
            plain(format!("The {driver} kernel driver also accelerates the mouse, which distorts your curve"))
        } else if self.desktop_accelerates.get() {
            (
                format!("{} also accelerates the pointer, which distorts your curve", self.desktop.name()),
                "_Turn Off",
                BannerAction::FlattenDesktop,
            )
        } else {
            plain(String::new())
        }
    }

    fn update_banner(&self) {
        let (title, button, action) = self.banner();
        self.banner.set_title(&glib::markup_escape_text(&title));
        self.banner.set_button_label(if button.is_empty() { None } else { Some(button) });
        self.banner.set_revealed(!title.is_empty());
        self.banner_action.set(action);
    }

    fn banner_clicked(self: &Rc<Self>) {
        match self.banner_action.get() {
            BannerAction::ShowFileProblem => self.show_file_problem(),
            BannerAction::FlattenDesktop => match self.desktop.make_flat() {
                Ok(()) => {
                    self.desktop_accelerates.set(self.desktop.accelerates());
                    self.update_banner();
                }
                Err(error) => self.report(&error),
            },
            BannerAction::None => {}
        }
    }

    async fn import(self: Rc<Self>) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("settings.json, yeetmouse.conf"));
        filter.add_suffix("json");
        filter.add_suffix("conf");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title("Import from Raw Accel or YeetMouse")
            .modal(true)
            .filters(&filters)
            .build();
        let Ok(file) = dialog.open_future(Some(&self.window)).await else { return };
        let mut imported = self.savable();
        let summary = file
            .load_contents_future()
            .await
            .map_err(anyhow::Error::from)
            .and_then(|(bytes, _)| imported.import(std::str::from_utf8(&bytes)?));
        let summary = match summary {
            Ok(summary) => summary,
            Err(error) => return self.report(&error.context("Could not import")),
        };
        let before = self.savable();
        self.replace_settings(&imported);
        let undo = move |window: &Rc<Self>| window.replace_settings(&before);
        let names: Vec<String> = summary.profiles.iter().map(|name| format!("“{name}”")).collect();
        let message = format!("Imported {}", names.join(", "));
        if summary.left_out.is_empty() {
            self.toast_with_undo(&message, undo);
            return;
        }
        let dialog = adw::AlertDialog::builder()
            .heading("Imported in Part")
            .body(format!("{message}, but without {}.", summary.left_out.join(", ")))
            .close_response("keep")
            .default_response("keep")
            .build();
        dialog.add_responses(&[("undo", "_Undo Import"), ("keep", "_Keep")]);
        if dialog.choose_future(Some(&self.window)).await == "undo" {
            undo(&self);
        }
    }

    fn replace_settings(self: &Rc<Self>, config: &Config) {
        self.config.borrow_mut().mice = config.mice.clone();
        self.replace_profiles(config.profiles.clone());
        self.show_mice();
    }

    fn show_about(self: Rc<Self>) {
        let about = adw::AboutDialog::builder()
            .application_name("mousecurve")
            .application_icon("input-mouse")
            .version(env!("CARGO_PKG_VERSION"))
            .website(env!("CARGO_PKG_REPOSITORY"))
            .license_type(gtk::License::MitX11)
            .build();
        about.present(Some(&self.window));
    }
}

fn scroller(content: &impl IsA<gtk::Widget>, width: i32) -> gtk::ScrolledWindow {
    let clamp = adw::Clamp::builder()
        .maximum_size(width)
        .tightening_threshold(width)
        .child(content)
        .margin_top(PAGE_MARGIN)
        .margin_bottom(24)
        .margin_start(PAGE_MARGIN)
        .margin_end(PAGE_MARGIN)
        .build();
    gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&clamp).build()
}

fn column(slots: &[&str]) -> gtk::Box {
    let column = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build();
    for slot in slots {
        column.append(&adw::LayoutSlot::new(slot));
    }
    column
}

fn wide_layout() -> adw::Layout {
    let left = scroller(&column(&[GRAPH, MICE]), WIDE_CONTENT);
    left.set_hexpand(true);
    let right = scroller(&column(&[EDITOR]), EDITOR_WIDTH);
    right.set_hexpand(false);
    right.set_width_request(EDITOR_WIDTH + 2 * PAGE_MARGIN);
    let sides = gtk::Box::builder().build();
    sides.append(&left);
    sides.append(&right);
    let clamp =
        adw::Clamp::builder().maximum_size(WIDE_CONTENT).tightening_threshold(WIDE_CONTENT).child(&sides).build();
    let layout = adw::Layout::new(&clamp);
    layout.set_name(Some(WIDE));
    layout
}

fn narrow_layout() -> adw::Layout {
    let layout = adw::Layout::new(&scroller(&column(&[GRAPH, EDITOR, MICE]), NARROW_CONTENT));
    layout.set_name(Some(NARROW));
    layout
}

fn problem_card(details: &str) -> gtk::Box {
    let details = gtk::Label::builder()
        .label(details)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .hexpand(true)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["monospace"])
        .build();
    let card = gtk::Box::builder().css_classes(["card"]).build();
    card.append(&details);
    card
}

fn plain_toast(message: &str) -> adw::Toast {
    adw::Toast::builder().title(message).use_markup(false).build()
}

/// The cause alone; the dialog already names the file.
fn file_problem(error: &anyhow::Error) -> FileProblem {
    let file = error.downcast_ref::<BadFile>().map(|BadFile(file)| file.clone());
    let causes: Vec<String> = error.chain().skip(1).map(ToString::to_string).collect();
    let details = if causes.is_empty() { error.to_string() } else { causes.join(": ") };
    FileProblem { file, details }
}

fn backup_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let numbered = (2..).map(|number| format!("{name}.bak{number}"));
    std::iter::once(format!("{name}.bak"))
        .chain(numbered)
        .map(|name| path.with_file_name(name))
        .find(|path| !path.exists())
        .expect("the numbers do not run out")
}

fn home_relative(path: &Path) -> String {
    match std::env::var_os("HOME").and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}
