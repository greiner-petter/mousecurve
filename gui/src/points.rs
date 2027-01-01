use super::controls::{Number, Spec};
use adw::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const GAP: f64 = 0.1;
const HIGHEST_SPEED: f64 = 10_000.0;
const SPEED: Spec = Spec::new("Hand speed", "In counts per millisecond.", (GAP, HIGHEST_SPEED), 0.5, 1);
const SENSITIVITY: Spec = Spec::new("Sensitivity", "The sensitivity at this speed.", (0.0, 100.0), 0.05, 2);
const OUTPUT: Spec = Spec::new("Output speed", "In counts per millisecond.", (0.0, 100_000.0), 0.5, 2);

#[derive(Clone, Copy)]
pub enum Change {
    Speed(usize, f64),
    Value(usize, f64),
    Remove(usize),
    Add,
}

type Changed = Rc<dyn Fn(Change)>;

struct Row {
    row: adw::ActionRow,
    speed: Number,
    value: Number,
    remove: gtk::Button,
}

/// The points of a lookup curve as numbers.
pub struct Points {
    pub group: adw::PreferencesGroup,
    rows: RefCell<Vec<Row>>,
    shows_output: RefCell<Option<bool>>,
    changed: Changed,
}

/// Each speed stays above the one before it.
pub fn speed_bounds(points: &[[f64; 2]], index: usize) -> (f64, f64) {
    let low = if index == 0 { GAP } else { points[index - 1][0] + GAP };
    let high = points.get(index + 1).map_or(HIGHEST_SPEED, |next| next[0] - GAP);
    (low, high.max(low))
}

impl Points {
    pub fn new(changed: Changed) -> Self {
        let add = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text("Add Point")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let on_add = Rc::clone(&changed);
        add.connect_clicked(move |_| on_add(Change::Add));
        let group = adw::PreferencesGroup::builder().title("Points").header_suffix(&add).build();
        Self { group, rows: RefCell::default(), shows_output: RefCell::default(), changed }
    }

    fn row(&self, index: usize, value: Spec) -> Row {
        let row = adw::ActionRow::builder().title((index + 1).to_string()).build();
        let (speed, value) = (Number::new(SPEED), Number::new(value));
        let remove = gtk::Button::builder()
            .icon_name("list-remove-symbolic")
            .tooltip_text("Remove Point")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        row.add_suffix(&speed.spin);
        row.add_suffix(&value.spin);
        row.add_suffix(&remove);
        let changed = Rc::clone(&self.changed);
        speed.connect_changed(move |speed| changed(Change::Speed(index, speed)));
        let changed = Rc::clone(&self.changed);
        value.connect_changed(move |value| changed(Change::Value(index, value)));
        let changed = Rc::clone(&self.changed);
        remove.connect_clicked(move |_| changed(Change::Remove(index)));
        Row { row, speed, value, remove }
    }

    pub fn show(&self, points: &[[f64; 2]], output: bool) {
        let mut rows = self.rows.borrow_mut();
        let keep = if self.shows_output.replace(Some(output)) == Some(output) { points.len() } else { 0 };
        while rows.len() > keep {
            if let Some(row) = rows.pop() {
                self.group.remove(&row.row);
            }
        }
        for index in rows.len()..points.len() {
            let row = self.row(index, if output { OUTPUT } else { SENSITIVITY });
            self.group.add(&row.row);
            rows.push(row);
        }
        self.group.set_description(Some(if output {
            "Hand speed and output speed. Drag them in the graph, or type."
        } else {
            "Hand speed and sensitivity. Drag them in the graph, or type."
        }));
        for (index, (row, &[speed, value])) in rows.iter().zip(points).enumerate() {
            let (low, high) = speed_bounds(points, index);
            row.speed.set_range(low.min(speed), high.max(speed));
            row.speed.spin.set_value(speed);
            row.value.show(value);
            row.remove.set_sensitive(points.len() > 1);
        }
    }
}
