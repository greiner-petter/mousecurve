use super::curve_page::CurvePage;
use super::desktop::{self, Desktop};
use super::devices_page::DevicesPage;
use super::document::Document;
use super::runtime::spawn_on_runtime;
use crate::engine;
use adw::prelude::*;
use futures_util::StreamExt;
use gtk::{gio, glib};
use mousecurve_dbus::{DeviceInfo, EngineProxy};
use mousecurve_profile::{Settings, rawaccel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use tokio::sync::mpsc;

pub struct Window {
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    desktop_banner: adw::Banner,
    engine_banner: adw::Banner,
    apply_button: gtk::Button,
    revert_button: gtk::Button,
    document: Rc<RefCell<Document>>,
    curve_page: Rc<CurvePage>,
    devices_page: Rc<DevicesPage>,
    settings_path: PathBuf,
    settings_monitor: RefCell<Option<gio::FileMonitor>>,
    profile_names: RefCell<Vec<String>>,
    desktop: Desktop,
}

enum Event {
    Speed(f64),
    Devices(Vec<DeviceInfo>),
    EngineUnreachable(String),
}

fn changed_callback(weak: &Weak<Window>) -> Rc<dyn Fn()> {
    let weak = weak.clone();
    Rc::new(move || {
        if let Some(window) = weak.upgrade() {
            window.document_changed();
        }
    })
}

impl Window {
    pub fn new(application: &adw::Application, settings_path: PathBuf, settings: Settings) -> Rc<Self> {
        let profile_names = RefCell::new(settings.profiles.iter().map(|p| p.name.clone()).collect());
        let document = Rc::new(RefCell::new(Document::new(settings)));
        let window = Rc::new_cyclic(|weak: &Weak<Window>| {
            let curve_page = CurvePage::new(Rc::clone(&document), changed_callback(weak));
            let devices_page = DevicesPage::new(Rc::clone(&document), changed_callback(weak));
            Window {
                window: adw::ApplicationWindow::builder()
                    .application(application)
                    .title("mousecurve")
                    .default_width(720)
                    .default_height(860)
                    .build(),
                toasts: adw::ToastOverlay::new(),
                desktop_banner: adw::Banner::builder()
                    .title("Your desktop accelerates the mouse as well")
                    .button_label("Make it flat")
                    .build(),
                engine_banner: adw::Banner::builder().title("The mousecurve engine is not running").build(),
                apply_button: gtk::Button::builder().label("Apply").css_classes(["suggested-action"]).build(),
                revert_button: gtk::Button::builder().label("Revert").build(),
                profile_names,
                document,
                curve_page,
                devices_page,
                settings_path,
                settings_monitor: RefCell::new(None),
                desktop: desktop::detect(),
            }
        });
        window.build(application);
        window.listen();
        window.watch_settings_file();
        window.document_changed();
        window
    }

    pub fn present(&self) {
        self.window.present();
    }

    fn build(self: &Rc<Self>, application: &adw::Application) {
        let stack = adw::ViewStack::new();
        stack.add_titled_with_icon(self.curve_page.widget(), Some("curve"), "Curve", "input-mouse-symbolic");
        stack.add_titled_with_icon(
            self.devices_page.widget(),
            Some("devices"),
            "Devices",
            "preferences-desktop-peripherals-symbolic",
        );
        let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();
        let header = adw::HeaderBar::builder().title_widget(&switcher).build();
        header.pack_start(&self.revert_button);
        header.pack_end(&self.apply_button);
        let menu = gio::Menu::new();
        menu.append(Some("Import Raw Accel Settings…"), Some("win.import-rawaccel"));
        menu.append(Some("Export Raw Accel Settings…"), Some("win.export-rawaccel"));
        menu.append(Some("About mousecurve"), Some("win.about"));
        header.pack_end(&gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).build());
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.add_top_bar(&self.engine_banner);
        toolbar.add_top_bar(&self.desktop_banner);
        toolbar.set_content(Some(&stack));
        self.toasts.set_child(Some(&toolbar));
        self.window.set_content(Some(&self.toasts));

        let weak = Rc::downgrade(self);
        self.apply_button.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                glib::spawn_future_local(async move { window.apply().await });
            }
        });
        let weak = Rc::downgrade(self);
        self.revert_button.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                window.document.borrow_mut().revert();
                window.reload_pages();
            }
        });
        let weak = Rc::downgrade(self);
        self.desktop_banner.connect_button_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                glib::spawn_future_local(async move { window.make_desktop_flat().await });
            }
        });
        self.add_action("import-rawaccel", |window| {
            glib::spawn_future_local(async move { window.import_rawaccel().await })
        });
        self.add_action("export-rawaccel", |window| {
            glib::spawn_future_local(async move { window.export_rawaccel().await })
        });
        self.add_action("about", |window| {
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
            about.present(Some(&window.window));
            glib::spawn_future_local(async {})
        });
        application.set_accels_for_action("win.close", &["<Ctrl>w"]);
    }

    fn add_action(self: &Rc<Self>, name: &str, activate: fn(Rc<Self>) -> glib::JoinHandle<()>) {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, _| {
            if let Some(window) = weak.upgrade() {
                activate(window);
            }
        });
        self.window.add_action(&action);
    }

    fn listen(self: &Rc<Self>) {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        spawn_on_runtime(forward_events(sender));
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Some(event) = receiver.recv().await {
                let Some(window) = weak.upgrade() else { return };
                match event {
                    Event::Speed(speed) => window.curve_page.graph().show_live_speed(speed),
                    Event::Devices(devices) => {
                        window.devices_page.set_devices(devices);
                        window.check_desktop().await;
                    }
                    Event::EngineUnreachable(reason) => {
                        window.engine_banner.set_title(&format!("The mousecurve engine is not running: {reason}"));
                        window.engine_banner.set_revealed(true);
                    }
                }
            }
        });
    }

    fn document_changed(&self) {
        let dirty = self.document.borrow().is_dirty();
        self.apply_button.set_sensitive(dirty);
        self.revert_button.set_sensitive(dirty);
        let names = self.document.borrow().profile_names();
        if *self.profile_names.borrow() != names {
            *self.profile_names.borrow_mut() = names;
            self.devices_page.refresh();
        }
        self.curve_page.graph().redraw();
    }

    fn reload_pages(&self) {
        self.curve_page.refresh();
        self.devices_page.refresh();
        self.document_changed();
    }

    fn toast(&self, message: &str) {
        self.toasts.add_toast(adw::Toast::new(message));
    }

    async fn apply(self: Rc<Self>) {
        let settings = self.document.borrow().settings.clone();
        if let Err(error) = settings.validate() {
            self.toast(&error.to_string());
            return;
        }
        match settings.save(&self.settings_path) {
            Ok(()) => {
                self.document.borrow_mut().load(settings);
                self.document_changed();
                self.toast("Applied");
            }
            Err(error) => self.toast(&format!("Could not apply: {error}")),
        }
    }

    fn watch_settings_file(self: &Rc<Self>) {
        let file = gio::File::for_path(&self.settings_path);
        let monitor = match file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
            Ok(monitor) => monitor,
            Err(error) => {
                self.toast(&format!("Changes made elsewhere will not show up: {error}"));
                return;
            }
        };
        let weak = Rc::downgrade(self);
        monitor.connect_changed(move |_, _, _, _| {
            if let Some(window) = weak.upgrade() {
                window.reload_from_file();
            }
        });
        *self.settings_monitor.borrow_mut() = Some(monitor);
    }

    fn reload_from_file(&self) {
        if self.document.borrow().is_dirty() {
            return;
        }
        match Settings::load(&self.settings_path) {
            Ok(settings) if settings != self.document.borrow().saved => {
                self.document.borrow_mut().load(settings);
                self.reload_pages();
            }
            Ok(_) => {}
            Err(error) => self.toast(&error.to_string()),
        }
    }

    async fn check_desktop(&self) {
        let accelerates = desktop::accelerates(self.desktop, &self.devices_page.devices()).await;
        self.desktop_banner.set_revealed(accelerates);
    }

    async fn make_desktop_flat(self: Rc<Self>) {
        match desktop::make_flat(self.desktop, &self.devices_page.devices()).await {
            Ok(()) => self.check_desktop().await,
            Err(error) => self.toast(&format!("Could not change the desktop setting: {error}")),
        }
    }

    fn json_dialog(title: &str) -> gtk::FileDialog {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("Raw Accel settings"));
        filter.add_suffix("json");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        gtk::FileDialog::builder().title(title).modal(true).filters(&filters).build()
    }

    async fn import_rawaccel(self: Rc<Self>) {
        let Ok(file) = Self::json_dialog("Import Raw Accel Settings").open_future(Some(&self.window)).await else {
            return;
        };
        let result = file
            .load_contents_future()
            .await
            .map_err(anyhow::Error::from)
            .and_then(|(bytes, _)| Ok(rawaccel::import(std::str::from_utf8(&bytes)?)?));
        match result {
            Ok(settings) => {
                let mut document = self.document.borrow_mut();
                document.settings = settings;
                document.profile = 0;
                drop(document);
                self.reload_pages();
                self.toast("Imported, apply to use it");
            }
            Err(error) => self.toast(&format!("Could not import: {error}")),
        }
    }

    async fn export_rawaccel(self: Rc<Self>) {
        let dialog = Self::json_dialog("Export Raw Accel Settings");
        dialog.set_initial_name(Some("settings.json"));
        let Ok(file) = dialog.save_future(Some(&self.window)).await else { return };
        let text = rawaccel::export(&self.document.borrow().settings);
        let result = file
            .replace_contents_future(text.into_bytes(), None, false, gio::FileCreateFlags::REPLACE_DESTINATION)
            .await;
        match result {
            Ok(_) => self.toast("Exported"),
            Err((_, error)) => self.toast(&format!("Could not export: {error}")),
        }
    }
}

async fn forward_events(sender: mpsc::UnboundedSender<Event>) {
    if let Err(error) = relay_engine_events(&sender).await {
        let _ = sender.send(Event::EngineUnreachable(error.to_string()));
    }
}

async fn relay_engine_events(sender: &mpsc::UnboundedSender<Event>) -> anyhow::Result<()> {
    let engine: EngineProxy<'static> = engine::connect().await?;
    let mut speed = engine.receive_speed_sample().await?;
    let mut devices = engine.receive_devices_changed().await?;
    sender.send(Event::Devices(engine.list_devices().await?))?;
    engine.watch_speed().await?;
    loop {
        let event = tokio::select! {
            Some(sample) = speed.next() => sample.args().ok().map(|args| Event::Speed(args.input_speed)),
            Some(_) = devices.next() => engine.list_devices().await.ok().map(Event::Devices),
            else => return Ok(()),
        };
        if let Some(event) = event {
            sender.send(event)?;
        }
    }
}
