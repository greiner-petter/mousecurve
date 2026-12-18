use super::desktop::Desktop;
use super::editor::Editor;
use super::graph::Graph;
use super::{link, mice, service};
use crate::accel::Profile;
use crate::config::{self, Config};
use crate::ipc::{Message, Status};
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Edits reach the disk, and so the engine, this long after the last change.
const SAVE_DELAY: Duration = Duration::from_millis(250);
/// Below this width the graph moves above the controls.
const NARROW_WIDTH_SP: f64 = 800.0;
/// The controls' column beside the graph.
const SIDEBAR_WIDTH: i32 = 390;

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
    path: std::path::PathBuf,
    config: Rc<RefCell<Config>>,
    /// The file as it is on disk.
    saved: RefCell<Config>,
    pending_save: RefCell<Option<glib::SourceId>>,
    engine: Cell<Engine>,
    status: RefCell<Status>,
    desktop: Desktop,
    desktop_accelerates: Cell<bool>,
    graph: Rc<Graph>,
    editor: Rc<Editor>,
    monitor: RefCell<Option<gio::FileMonitor>>,
}

impl Window {
    pub fn new(application: &adw::Application, path: std::path::PathBuf, config: Config) -> Rc<Self> {
        let saved = RefCell::new(config.clone());
        let config = Rc::new(RefCell::new(config));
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
                    .default_width(1100)
                    .default_height(760)
                    .width_request(360)
                    .height_request(480)
                    .build(),
                toasts: adw::ToastOverlay::new(),
                banner: adw::Banner::new(""),
                banner_action: Cell::new(BannerAction::None),
                path,
                graph: Graph::new(Rc::clone(&config)),
                editor: Editor::new(Rc::clone(&config), changed),
                config,
                saved,
                pending_save: RefCell::new(None),
                engine: Cell::new(Engine::Unknown),
                status: RefCell::new(Status::default()),
                desktop: Desktop::detect(),
                desktop_accelerates: Cell::new(false),
                monitor: RefCell::new(None),
            }
        });
        window.build(application);
        window.show_curve();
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
        let curve = gio::Menu::new();
        curve.append(Some("_Import from Raw Accel…"), Some("win.import"));
        curve.append(Some("_Reset to Defaults"), Some("win.reset-profile"));
        let app = gio::Menu::new();
        app.append(Some("_Mice & Startup"), Some("win.mice"));
        app.append(Some("_About mousecurve"), Some("win.about"));
        let primary = gio::Menu::new();
        primary.append_section(None, &curve);
        primary.append_section(None, &app);
        let primary_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main Menu")
            .menu_model(&primary)
            .primary(true)
            .build();

        let header = adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new("mousecurve", "")).build();
        header.pack_end(&primary_button);

        // The graph takes the room; the controls keep a fixed-width sidebar
        // on the same background.
        let editor = self.editor.widget();
        editor.set_width_request(SIDEBAR_WIDTH);
        // Its sliders would otherwise make it grab the extra width.
        editor.set_hexpand(false);
        editor.set_vexpand(true);
        let content = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).build();
        content.append(self.graph.widget());
        content.append(editor);
        self.toasts.set_child(Some(&content));

        // A filled header bar, set apart from the window below it.
        let toolbar = adw::ToolbarView::builder().top_bar_style(adw::ToolbarStyle::Raised).build();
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
        narrow.add_setter(editor, "width-request", Some(&(-1i32).to_value()));
        narrow.add_setter(editor, "hexpand", Some(&true.to_value()));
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

        self.add_action("reset-profile", |window| window.reset_profile());
        self.add_action("mice", |window| window.show_mice());
        self.add_action("import", |window| {
            glib::spawn_future_local(async move { window.import_rawaccel().await });
        });
        self.add_action("about", |window| window.show_about());
        application.set_accels_for_action("window.close", &["<Ctrl>w"]);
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

    fn toast(&self, message: &str) {
        self.toasts.add_toast(adw::Toast::new(message));
    }

    fn report(&self, error: &anyhow::Error) {
        self.toast(&format!("{error:#}"));
    }

    // Editing and saving

    fn profile_edited(self: &Rc<Self>) {
        self.graph.redraw();
        let problem = config::check_curve(&self.config.borrow().curve).err().map(|error| error.to_string());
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
                window.write();
            }
        });
        *self.pending_save.borrow_mut() = Some(source);
    }

    /// Writes pending edits right away.
    fn save_now(&self) {
        if let Some(source) = self.pending_save.borrow_mut().take() {
            source.remove();
            self.write();
        }
    }

    /// Writes the file if it changed, keeping the last good curve while
    /// the one being edited has a problem.
    fn write(&self) {
        let mut config = self.config.borrow().clone();
        if config::check_curve(&config.curve).is_err() {
            config.curve = self.saved.borrow().curve.clone();
        }
        if config == *self.saved.borrow() {
            return;
        }
        match config.save(&self.path) {
            Ok(()) => *self.saved.borrow_mut() = config,
            Err(error) => self.report(&error),
        }
    }

    fn show_curve(&self) {
        self.editor.refresh();
        self.editor.show_problem(None);
        self.graph.redraw();
    }

    /// Puts every value back to the defaults, with a way back.
    fn reset_profile(self: Rc<Self>) {
        if self.config.borrow().curve == Profile::default() {
            self.toast("Already at the defaults");
            return;
        }
        self.replace_with_undo(Profile::default(), "Reset to the defaults");
    }

    /// Swaps in a new curve and offers to bring the old one back.
    fn replace_with_undo(self: &Rc<Self>, curve: Profile, message: &str) {
        let before = self.config.borrow().curve.clone();
        self.replace_curve(curve);
        let toast = adw::Toast::builder().title(message).button_label("_Undo").build();
        let weak = Rc::downgrade(self);
        toast.connect_button_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                window.replace_curve(before.clone());
            }
        });
        self.toasts.add_toast(toast);
    }

    /// Swaps in a new curve and saves it like an edit.
    fn replace_curve(self: &Rc<Self>, curve: Profile) {
        self.config.borrow_mut().curve = curve;
        self.editor.refresh();
        self.profile_edited();
    }

    // The file changed by someone else, like `mousecurve import-rawaccel`

    fn watch_files(self: &Rc<Self>) {
        let Some(directory) = self.path.parent() else { return };
        let _ = std::fs::create_dir_all(directory);
        match gio::File::for_path(directory)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
        {
            Ok(monitor) => {
                let weak = Rc::downgrade(self);
                monitor.connect_changed(move |_, _, _, _| {
                    if let Some(window) = weak.upgrade() {
                        window.file_changed();
                    }
                });
                self.monitor.replace(Some(monitor));
            }
            Err(error) => self.toast(&format!("Changes made elsewhere will not show up: {error}")),
        }
    }

    /// Takes in changes someone else made, unless an edit is about to be
    /// written over them.
    fn file_changed(&self) {
        if self.pending_save.borrow().is_some() {
            return;
        }
        let Ok(config) = Config::load(&self.path) else { return };
        if config != *self.saved.borrow() {
            *self.saved.borrow_mut() = config.clone();
            *self.config.borrow_mut() = config;
            self.show_curve();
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
                    self.desktop_accelerates.set(self.desktop.accelerates());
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

    // Menu items

    fn show_mice(self: Rc<Self>) {
        let connected = (self.engine.get() == Engine::Running).then(|| self.status.borrow().mice.clone());
        let weak = Rc::downgrade(&self);
        mice::present(
            &self.window,
            Rc::clone(&self.config),
            connected.as_deref(),
            Rc::new(move || {
                if let Some(window) = weak.upgrade() {
                    window.write();
                }
            }),
        );
    }

    /// Takes the curve from a Raw Accel settings file, and its settings for
    /// mice that have none yet.
    async fn import_rawaccel(self: Rc<Self>) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("settings.json"));
        filter.add_suffix("json");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder().title("Import from Raw Accel").modal(true).filters(&filters).build();
        let Ok(file) = dialog.open_future(Some(&self.window)).await else { return };
        let mut imported = self.config.borrow().clone();
        let name = file
            .load_contents_future()
            .await
            .map_err(anyhow::Error::from)
            .and_then(|(bytes, _)| imported.import_rawaccel(std::str::from_utf8(&bytes)?));
        let name = match name {
            Ok(name) => name,
            Err(error) => return self.report(&error.context("Could not import")),
        };
        if imported.mice != self.config.borrow().mice {
            self.config.borrow_mut().mice = imported.mice;
            self.write();
        }
        self.replace_with_undo(imported.curve, &format!("Imported “{name}”"));
    }

    fn show_about(self: Rc<Self>) {
        let about = adw::AboutDialog::builder()
            .application_name("mousecurve")
            .application_icon("input-mouse")
            .version(env!("CARGO_PKG_VERSION"))
            .website(env!("CARGO_PKG_REPOSITORY"))
            .license_type(gtk::License::MitX11)
            .build();
        about.add_credit_section(
            Some("Curve math ported from"),
            &["Raw Accel https://github.com/RawAccelOfficial/rawaccel"],
        );
        about.present(Some(&self.window));
    }
}
