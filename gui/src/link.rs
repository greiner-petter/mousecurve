use gtk::glib;
use mousecurve_core::engine;
use mousecurve_core::status::Status;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const STATUS_INTERVAL: Duration = Duration::from_secs(1);
const SPEED_INTERVAL: Duration = Duration::from_millis(16);

pub fn follow(on_status: impl Fn(&Status) + 'static, on_speed: impl Fn(f64) + 'static) {
    let status: Rc<RefCell<Option<Status>>> = Rc::default();
    let watched = Rc::clone(&status);
    let poll_status = move || {
        let next = Status::read();
        if watched.borrow().as_ref() != Some(&next) {
            on_status(&next);
            *watched.borrow_mut() = Some(next);
        }
        glib::ControlFlow::Continue
    };
    poll_status();
    glib::timeout_add_local(STATUS_INTERVAL, poll_status);

    let last = Cell::new(None);
    glib::timeout_add_local(SPEED_INTERVAL, move || {
        if status.borrow().as_ref().is_some_and(Status::reachable)
            && let Ok(stats) = engine::stats()
            && last.replace(Some(stats.reports)).is_some_and(|last| last != stats.reports)
        {
            on_speed(stats.speed());
        }
        glib::ControlFlow::Continue
    });
}
