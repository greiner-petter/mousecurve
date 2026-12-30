use gtk::glib;
use mousecurve_core::engine::{self, Mouse};
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const STATUS_INTERVAL: Duration = Duration::from_secs(1);
const SPEED_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Clone, Debug, PartialEq)]
pub enum Engine {
    Unknown,
    Unsupported,
    Detached,
    Unreachable(String),
    Attached(Vec<Mouse>),
}

impl Engine {
    pub fn mice(&self) -> &[Mouse] {
        match self {
            Engine::Attached(mice) => mice,
            _ => &[],
        }
    }
}

fn read(supported: &OnceCell<bool>) -> Engine {
    let mice = engine::attached();
    match mice.first().map(|_| engine::reachable()) {
        Some(Ok(())) => Engine::Attached(mice),
        Some(Err(error)) => Engine::Unreachable(format!("{error:#}")),
        None if *supported.get_or_init(engine::supported) => Engine::Detached,
        None => Engine::Unsupported,
    }
}

pub fn follow(on_engine: impl Fn(&Engine) + 'static, on_speed: impl Fn(f64) + 'static) {
    let state = Rc::new(RefCell::new(Engine::Unknown));
    let supported = OnceCell::new();
    let watched = Rc::clone(&state);
    let poll_status = move || {
        let next = read(&supported);
        if next != *watched.borrow() {
            on_engine(&next);
            *watched.borrow_mut() = next;
        }
        glib::ControlFlow::Continue
    };
    poll_status();
    glib::timeout_add_local(STATUS_INTERVAL, poll_status);

    let last = Cell::new(None);
    glib::timeout_add_local(SPEED_INTERVAL, move || {
        if !state.borrow().mice().is_empty()
            && let Ok(stats) = engine::stats()
            && last.replace(Some(stats.reports)).is_some_and(|last| last != stats.reports)
        {
            on_speed(stats.speed());
        }
        glib::ControlFlow::Continue
    });
}
