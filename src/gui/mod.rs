//! The window. It edits files; the engine follows them.

mod desktop;
mod editor;
mod graph;
mod info;
mod link;
mod mice;
mod service;
mod window;

use adw::prelude::*;
use mousecurve::config::{self, Paths};
use std::cell::RefCell;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::rc::Rc;
use window::Window;

/// A development build, as `cargo run` makes, brings its own engine: it takes
/// the mice from the installed one while the window is open and hands them
/// back when it closes, so testing a change needs no install or restart.
pub const DEVELOPMENT: bool = cfg!(debug_assertions);

/// A separate id, so a development build opens next to the installed one
/// instead of raising it.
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

/// Runs this very binary's engine next to the window. It also stops if the
/// window crashes, and the installed engine then takes the mice back.
fn start_own_engine() -> Option<Child> {
    let mut command = Command::new(std::env::current_exe().ok()?);
    command.arg("engine");
    // SAFETY: prctl is async-signal-safe.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command.spawn().inspect_err(|error| eprintln!("could not start the development engine: {error}")).ok()
}

fn stop_own_engine(mut engine: Child) {
    // SIGTERM rather than kill(), so it lets go of the mice the normal way.
    unsafe { libc::kill(engine.id() as libc::pid_t, libc::SIGTERM) };
    let _ = engine.wait();
}

pub fn run() {
    let engine = if DEVELOPMENT { start_own_engine() } else { None };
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
    if let Some(engine) = engine {
        stop_own_engine(engine);
    }
}
