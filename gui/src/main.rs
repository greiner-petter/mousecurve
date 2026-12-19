macro_rules! weak {
    ($owner:expr, |$this:ident $(, $arg:pat_param)*| $body:block) => {{
        let weak = std::rc::Rc::downgrade($owner);
        move |$($arg),*| {
            if let Some($this) = weak.upgrade() $body
        }
    }};
}

mod controls;
mod desktop;
mod editor;
mod graph;
mod info;
mod link;
mod mice;
mod window;

use adw::prelude::*;
use mousecurve_core::config::{self, Config};
use std::cell::RefCell;
use std::rc::Rc;
use window::Window;

pub const DEVELOPMENT: bool = cfg!(debug_assertions);

pub const APPLICATION_ID: &str =
    if DEVELOPMENT { "net.greinerpetter.mousecurve.Devel" } else { "net.greinerpetter.mousecurve" };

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
    let loaded = config::path().and_then(|path| Ok((Config::load(&path)?, path)));
    match loaded {
        Ok((config, path)) => Some(Window::new(application, path, config)),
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

fn main() {
    let application = adw::Application::builder().application_id(APPLICATION_ID).build();
    application.connect_startup(|_| controls::install_css());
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
