use gtk::glib;
use mousecurve_core::engine::{self, Mouse};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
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
    match mice.first().map(|mouse| engine::reachable(&mouse.device)) {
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

    let reports = RefCell::new(HashMap::new());
    glib::timeout_add_local(SPEED_INTERVAL, move || {
        let mut latest = None;
        for mouse in state.borrow().mice() {
            let Ok(stats) = engine::stats(&mouse.device) else { continue };
            let last = reports.borrow_mut().insert(mouse.device.clone(), stats.reports);
            if last.is_some_and(|last| last != stats.reports) {
                latest = Some(stats.speed());
            }
        }
        if let Some(speed) = latest {
            on_speed(speed);
        }
        glib::ControlFlow::Continue
    });
}
