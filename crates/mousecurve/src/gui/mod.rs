mod curve_graph;
mod curve_page;
mod desktop;
mod devices_page;
mod document;
mod rows;
mod runtime;
mod window;

use crate::engine;
use adw::prelude::*;
use gtk::glib;
use mousecurve_profile::Settings;
use runtime::on_runtime;
use std::cell::RefCell;
use std::rc::Rc;
use window::Window;

pub const APPLICATION_ID: &str = "net.greinerpetter.mousecurve";

async fn load() -> anyhow::Result<(mousecurve_dbus::EngineProxy<'static>, u64, Settings)> {
    on_runtime(async {
        let engine = engine::connect().await?;
        let (version, document) = engine.get_settings().await?;
        Ok((engine, version, Settings::parse(&document)?))
    })
    .await
}

fn show_unreachable(application: &adw::Application, error: &anyhow::Error) {
    let status = adw::StatusPage::builder()
        .icon_name("input-mouse-symbolic")
        .title("The mousecurve engine is not running")
        .description(format!("{error:#}"))
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&status));
    adw::ApplicationWindow::builder()
        .application(application)
        .title("mousecurve")
        .default_width(560)
        .default_height(420)
        .content(&toolbar)
        .build()
        .present();
}

pub fn run() -> glib::ExitCode {
    let application = adw::Application::builder().application_id(APPLICATION_ID).build();
    let windows: Rc<RefCell<Vec<Rc<Window>>>> = Rc::default();
    application.connect_activate(move |application| {
        if let Some(window) = windows.borrow().first() {
            window.present();
            return;
        }
        let application = application.clone();
        let windows = Rc::clone(&windows);
        glib::spawn_future_local(async move {
            match load().await {
                Ok((engine, version, settings)) => {
                    let window = Window::new(&application, engine, version, settings);
                    window.present();
                    windows.borrow_mut().push(window);
                }
                Err(error) => show_unreachable(&application, &error),
            }
        });
    });
    application.run_with_args::<&str>(&[])
}
