//! The small (i) button that explains a setting without cluttering its row.
//! The explanation opens when the pointer rests on it and closes when the
//! pointer leaves; a click opens it to stay, or closes it.

use gtk::glib;
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// How long the pointer rests on the (i) before it opens, as for tooltips.
const HOVER_DELAY: std::time::Duration = std::time::Duration::from_millis(500);

/// How long closing waits for the pointer to come back.
const CLOSE_DELAY: std::time::Duration = std::time::Duration::from_millis(150);

pub struct Info {
    pub button: gtk::Button,
    label: gtk::Label,
}

impl Info {
    pub fn new(text: &str) -> Self {
        let label = gtk::Label::builder()
            .label(text)
            .wrap(true)
            .max_width_chars(36)
            .xalign(0.0)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        let button = gtk::Button::builder()
            .icon_name("help-about-symbolic")
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular", "info-button"])
            .build();
        // Not hiding by itself, so showing it on hover does not take the
        // pointer away from the button.
        let popover = gtk::Popover::builder().child(&label).autohide(false).build();
        popover.set_parent(&button);
        let pinned = Rc::new(Cell::new(false));
        // Closed with a click: hovering does not open it again until the
        // pointer has left.
        let dismissed = Rc::new(Cell::new(false));
        let pending: Rc<Cell<Option<glib::SourceId>>> = Rc::default();
        let cancel = {
            let pending = pending.clone();
            move || {
                if let Some(source) = pending.take() {
                    source.remove();
                }
            }
        };

        // Opening a popover can make the pointer leave the button and come
        // back at once, so closing waits a moment for that return.
        let later = {
            let pending = pending.clone();
            move |delay, action: Box<dyn FnOnce()>| {
                let done = pending.clone();
                pending.set(Some(glib::timeout_add_local_once(delay, move || {
                    done.set(None);
                    action();
                })));
            }
        };
        let hover = gtk::EventControllerMotion::new();
        hover.connect_enter({
            let (popover, dismissed, cancel, later) =
                (popover.clone(), dismissed.clone(), cancel.clone(), later.clone());
            move |_, _, _| {
                cancel();
                if !popover.is_visible() && !dismissed.get() {
                    let popover = popover.clone();
                    later(HOVER_DELAY, Box::new(move || popover.popup()));
                }
            }
        });
        hover.connect_leave({
            let (popover, pinned, dismissed, cancel) =
                (popover.clone(), pinned.clone(), dismissed.clone(), cancel.clone());
            move |_| {
                cancel();
                let (popover, pinned, dismissed) = (popover.clone(), pinned.clone(), dismissed.clone());
                later(
                    CLOSE_DELAY,
                    Box::new(move || {
                        dismissed.set(false);
                        if !pinned.get() {
                            popover.popdown();
                        }
                    }),
                );
            }
        });
        button.add_controller(hover);
        button.connect_destroy({
            let (popover, cancel) = (popover.clone(), cancel.clone());
            move |_| {
                cancel();
                popover.unparent();
            }
        });
        // A click closes it if it is open, hovered or not, and otherwise
        // opens it to stay.
        button.connect_clicked(move |_| {
            cancel();
            let open = !popover.is_visible();
            pinned.set(open);
            dismissed.set(!open);
            if open {
                popover.popup();
            } else {
                popover.popdown();
            }
        });
        Self { button, label }
    }

    pub fn set_text(&self, text: &str) {
        self.label.set_label(text);
    }
}
