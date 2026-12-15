//! The window. It edits files; the engine follows them.

mod desktop;
mod editor;
mod graph;
mod link;
mod mice;
mod service;
mod window;

use adw::prelude::*;
use mousecurve::config::{self, Paths};
use std::cell::RefCell;
use std::rc::Rc;
use window::Window;

pub const APPLICATION_ID: &str = "net.greinerpetter.mousecurve";

fn show_problem(application: &adw::Application, title: &str, description: &str) {
    let status = adw::StatusPage::builder()
        .icon_name("input-mouse-symbolic")
        .title(title)
        .description(gtk::glib::markup_escape_text(description))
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

fn open_window(application: &adw::Application) -> Option<Rc<Window>> {
    let loaded = Paths::locate().and_then(|paths| {
        config::prepare(&paths)?;
        let (settings, profile) = config::load_active(&paths)?;
        Ok((paths, settings, profile))
    });
    match loaded {
        Ok((paths, settings, profile)) => Some(Window::new(application, paths, settings, profile)),
        Err(error) => {
            show_problem(
                application,
                "Your settings have a problem",
                &format!("{error:#}\n\nFix or remove the file, then open mousecurve again."),
            );
            None
        }
    }
}

pub fn run() {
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
    application.set_accels_for_action("app.quit", &["<Ctrl>q"]);
    let quit = gtk::gio::SimpleAction::new("quit", None);
    let app = application.clone();
    quit.connect_activate(move |_, _| {
        for window in app.windows() {
            window.close();
        }
    });
    application.add_action(&quit);
    application.run_with_args::<&str>(&[]);
}
