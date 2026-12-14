mod autostart;
mod curve_graph;
mod curve_page;
mod desktop;
mod devices_page;
mod document;
mod rows;
mod runtime;
mod window;

use adw::prelude::*;
use gtk::glib;
use mousecurve_profile::{Settings, settings_path};
use std::cell::RefCell;
use std::rc::Rc;
use window::Window;

pub const APPLICATION_ID: &str = "net.greinerpetter.mousecurve";

fn show_problem(application: &adw::Application, title: &str, description: &str) {
    let status =
        adw::StatusPage::builder().icon_name("input-mouse-symbolic").title(title).description(description).build();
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

fn open_window(application: &adw::Application) -> Option<Rc<Window>> {
    let path = match settings_path() {
        Ok(path) => path,
        Err(error) => {
            show_problem(application, "No place to keep settings", &error.to_string());
            return None;
        }
    };
    match Settings::load(&path) {
        Ok(settings) => Some(Window::new(application, path, settings)),
        Err(error) => {
            show_problem(
                application,
                "Your settings file has a problem",
                &format!("{error}\n\nFix or remove it, then open mousecurve again."),
            );
            None
        }
    }
}

pub fn run() -> glib::ExitCode {
    let application = adw::Application::builder().application_id(APPLICATION_ID).build();
    let window: Rc<RefCell<Option<Rc<Window>>>> = Rc::default();
    application.connect_activate(move |application| {
        if window.borrow().is_none() {
            *window.borrow_mut() = open_window(application);
        }
        if let Some(window) = window.borrow().as_ref() {
            window.present();
        }
    });
    application.run_with_args::<&str>(&[])
}
