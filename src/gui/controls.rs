//! The rows the controls are made of: a slider with an editable value, a
//! switch and a choice. Each shows a low-key (i) next to its title and, once
//! changed, a button that puts the default back.

use super::info::Info;
use adw::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Styles for the pieces the stock widgets don't cover. Colors come from the
/// theme, except for the two curve colors the graph uses too.
///
/// One rhythm runs through every row: small controls are 30px tall (value
/// boxes, reset buttons, pickers, the segmented switches), and the space
/// between a card's edge and what is in it, and between the parts of a row,
/// is always 10px.
const CSS: &str = "
/* A pill of options, the selected one raised: the view switcher and the
   horizontal / vertical switch. */
.segmented { background-color: alpha(currentColor, 0.08); border-radius: 9px; padding: 3px; }
.segmented > button { background: none; box-shadow: none; border: none; min-height: 30px;
                      padding: 0 12px; border-radius: 6px; font-weight: 700; }
.segmented > button:hover { background-color: alpha(currentColor, 0.05); }
.segmented > button:checked { background-color: alpha(currentColor, 0.15); }
.segmented > button:disabled { background: none; }
.segmented > button.link-toggle { padding: 0 10px; }

/* The (i) is no bigger than its icon, so it sits right after its title. */
.info-button, .info-button > button { min-width: 18px; min-height: 18px; padding: 0; margin: 0; }
.info-button { opacity: 0.5; }
.info-button:hover { opacity: 0.9; }
.info-button image { -gtk-icon-size: 13px; }
.reset-button { min-width: 30px; min-height: 30px; padding: 0; border-radius: 7px;
                background-color: alpha(currentColor, 0.08); }
.reset-button image { -gtk-icon-size: 14px; }
.value-entry { min-height: 30px; padding: 0 9px; border-radius: 7px; font-weight: 600;
               font-feature-settings: \"tnum\"; }
.value-entry:not(:focus-within) { background-color: alpha(currentColor, 0.07); box-shadow: none; }
.text-entry { font-weight: normal; }
/* Rows set their own spacing with margins. */
.control-row { padding: 0; min-height: 0; }
.row-title { font-size: 1.07em; }
/* The knob hangs 4px below the scale; the margin makes room for it, so the
   track is exactly as tall as the knob and the row's margins are exact. */
.slider-row scale.horizontal { padding: 0 9px; margin: 0 0 4px 0; }
.slider-row scale > trough { min-height: 4px; }
.slider-row scale > trough > slider { min-width: 18px; min-height: 18px; margin: -7px; }
.section-title { margin: 0 2px; }
.curve-tile { padding: 6px 2px 5px 2px; border-radius: 10px; font-size: 0.85em; font-weight: 600;
              background-color: alpha(currentColor, 0.06); }
.curve-tile:hover { background-color: alpha(currentColor, 0.1); }
.split-h .curve-section .curve-tile:checked { background-color: alpha(#00a888, 0.2); color: #33c4a6;
                               box-shadow: inset 0 0 0 2px #00a888; }
.split-v .curve-section .curve-tile:checked { background-color: alpha(#e76624, 0.2); color: #f08a55;
                               box-shadow: inset 0 0 0 2px #e76624; }
.split-h .curve-section scale > trough > highlight { background-color: #00a888; }
.split-v .curve-section scale > trough > highlight { background-color: #e76624; }
.curve-dot { font-size: 0.75em; }
.curve-dot.horizontal { color: #00a888; }
.curve-dot.vertical { color: #e76624; }
button:disabled .curve-dot { color: alpha(currentColor, 0.5); }
.nav-row { min-height: 50px; padding: 0; }
dropdown.choice > button { background: none; box-shadow: none; font-weight: normal; min-height: 30px;
                           padding-top: 0; padding-bottom: 0; border-radius: 7px; }
dropdown.choice > button:hover { background-color: alpha(currentColor, 0.07); }
.nav-row .subtitle { font-size: 0.85em; }
.nav-row .chevron { -gtk-icon-size: 14px; opacity: 0.55; }
.back-button { font-weight: 700; font-size: 1.1em; padding: 4px 10px 4px 6px; margin-left: -6px; }
";

/// From libadwaita 1.6 the accent color is a CSS variable; the old named
/// colors no longer resolve in an app's own styles.
const ACCENT_CSS: &str = "
.segmented > button.link-toggle:checked { background-color: color-mix(in srgb, var(--accent-bg-color) 25%, transparent);
                                          color: var(--accent-color); }
.curve-tile:checked { background-color: color-mix(in srgb, var(--accent-bg-color) 20%, transparent);
                      color: var(--accent-color); box-shadow: inset 0 0 0 2px var(--accent-bg-color); }
";

const NAMED_ACCENT_CSS: &str = "
.segmented > button.link-toggle:checked { background-color: alpha(@accent_bg_color, 0.25); color: @accent_color; }
.curve-tile:checked { background-color: alpha(@accent_bg_color, 0.2); color: @accent_color;
                      box-shadow: inset 0 0 0 2px @accent_bg_color; }
";

pub fn install_css() {
    let provider = gtk::CssProvider::new();
    let variables = (adw::major_version(), adw::minor_version()) >= (1, 6);
    let accent = if variables { ACCENT_CSS } else { NAMED_ACCENT_CSS };
    provider.load_from_string(&format!("{CSS}{accent}"));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

/// How a number is shown and how its slider moves.
#[derive(Clone, Copy)]
pub struct Spec {
    pub title: &'static str,
    pub info: &'static str,
    /// What the slider covers. Typing can go further, up to `limits`.
    pub range: (f64, f64),
    pub limits: (f64, f64),
    /// Slider steps grow with the value, for values that span magnitudes.
    pub log: bool,
    pub digits: usize,
    pub unit: &'static str,
}

impl Spec {
    pub const fn new(title: &'static str, info: &'static str, range: (f64, f64), limits: (f64, f64)) -> Self {
        Self { title, info, range, limits, log: false, digits: 2, unit: "" }
    }

    pub const fn log(mut self) -> Self {
        self.log = true;
        self
    }

    pub const fn digits(mut self, digits: usize) -> Self {
        self.digits = digits;
        self
    }

    pub const fn unit(mut self, unit: &'static str) -> Self {
        self.unit = unit;
        self
    }

    pub fn format(&self, value: f64) -> String {
        format!("{value:.*}{}", self.digits, self.unit)
    }

    fn round(&self, value: f64) -> f64 {
        let factor = 10f64.powi(self.digits as i32);
        (value * factor).round() / factor
    }

    /// Where `value` sits along the slider, from 0 to 1.
    fn position(&self, value: f64) -> f64 {
        let (low, high) = self.range;
        let position = if self.log {
            if value <= low { 0.0 } else { (value / low).ln() / (high / low).ln() }
        } else {
            (value - low) / (high - low)
        };
        position.clamp(0.0, 1.0)
    }

    fn value_at(&self, position: f64) -> f64 {
        let (low, high) = self.range;
        let value = if self.log { low * (high / low).powf(position) } else { low + (high - low) * position };
        self.round(value)
    }

    fn same(&self, a: f64, b: f64) -> bool {
        (self.round(a) - self.round(b)).abs() < 0.5 * 10f64.powi(-(self.digits as i32))
    }
}

const SLIDER_STEPS: f64 = 1000.0;

/// The height of every small control, so all rows line up. The CSS above
/// uses the same number.
const CONTROL_HEIGHT: i32 = 30;
/// The space between a card's edge and its contents, and between the parts
/// of a row.
pub const GAP: i32 = 10;

/// The title line every row shares: the title, the (i), and at the end the
/// reset button followed by `control`.
fn title_line(title: &str, info: &str, reset: &gtk::Button, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let line = gtk::Box::builder().spacing(6).height_request(CONTROL_HEIGHT).build();
    // Centered in the line: even space from the card's edge above and from
    // the slider below.
    let name = gtk::Box::builder().spacing(6).valign(gtk::Align::Center).build();
    name.append(&gtk::Label::builder().label(title).xalign(0.0).css_classes(["row-title"]).build());
    if !info.is_empty() {
        let info = Info::new(info).button;
        info.set_valign(gtk::Align::Center);
        name.append(&info);
    }
    line.append(&name);
    line.append(&gtk::Box::builder().hexpand(true).build());
    line.append(reset);
    line.append(control);
    line
}

fn reset_button() -> gtk::Button {
    gtk::Button::builder()
        .icon_name("edit-undo-symbolic")
        .tooltip_text("Reset to Default")
        .valign(gtk::Align::Center)
        .css_classes(["reset-button"])
        .visible(false)
        .build()
}

fn plain_row(child: &impl IsA<gtk::Widget>) -> gtk::ListBoxRow {
    gtk::ListBoxRow::builder()
        .activatable(false)
        .selectable(false)
        .focusable(false)
        .child(child)
        .css_classes(["control-row"])
        .build()
}

/// A one-line row: 10px above and below the 30px line.
fn line_row(line: &gtk::Box) -> gtk::ListBoxRow {
    line.set_margin_top(GAP);
    line.set_margin_bottom(GAP);
    line.set_margin_start(12);
    line.set_margin_end(12);
    plain_row(line)
}

type Handler<T> = RefCell<Option<Box<dyn Fn(T)>>>;

/// Scrolling over a slider scrolls the page instead of moving the slider, so
/// values never change by accident while scrolling through the controls.
fn scroll_to_page() -> gtk::EventControllerScroll {
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
    scroll.connect_scroll(|controller, _, dy| {
        let Some(page) = controller.widget().and_then(|widget| widget.ancestor(gtk::ScrolledWindow::static_type()))
        else {
            return gtk::glib::Propagation::Proceed;
        };
        let adjustment = page.downcast_ref::<gtk::ScrolledWindow>().map(|page| page.vadjustment());
        if let Some(adjustment) = adjustment {
            // A wheel click moves as far as GTK's own scrolling does.
            let step = match controller.unit() {
                gtk::gdk::ScrollUnit::Wheel => adjustment.page_size().powf(2.0 / 3.0),
                _ => 1.0,
            };
            adjustment.set_value(adjustment.value() + dy * step);
        }
        gtk::glib::Propagation::Stop
    });
    scroll
}

/// A number with a slider under its title and the exact value at the end,
/// which can be typed over.
pub struct SliderRow {
    pub row: gtk::ListBoxRow,
    pub spec: Spec,
    scale: gtk::Scale,
    track: gtk::Box,
    entry: gtk::Entry,
    reset: gtk::Button,
    value: Cell<f64>,
    default: Cell<f64>,
    quiet: Cell<bool>,
    changed: Handler<f64>,
}

impl SliderRow {
    pub fn new(spec: Spec, default: f64) -> Rc<Self> {
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, SLIDER_STEPS, 1.0);
        scale.set_draw_value(false);
        scale.set_hexpand(true);
        let entry = gtk::Entry::builder()
            .width_chars(4)
            .max_width_chars(5)
            .xalign(1.0)
            .valign(gtk::Align::Center)
            .css_classes(["value-entry"])
            .build();
        let reset = reset_button();
        let track = gtk::Box::builder().build();
        track.append(&scale);
        // 10px from the card's edge to the value, from the value to the
        // knob, and from the knob to the card's edge.
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(GAP)
            .margin_top(GAP)
            .margin_bottom(GAP)
            .margin_start(12)
            .margin_end(12)
            .build();
        column.append(&title_line(spec.title, spec.info, &reset, &entry));
        column.append(&track);
        let row = plain_row(&column);
        row.add_css_class("slider-row");
        let slider = Rc::new(Self {
            row,
            spec,
            scale,
            track,
            entry,
            reset,
            value: Cell::new(default),
            default: Cell::new(default),
            quiet: Cell::new(false),
            changed: RefCell::new(None),
        });
        slider.scale.add_controller(scroll_to_page());
        slider.connect();
        slider.show(default);
        slider
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.scale.connect_value_changed(move |scale| {
            let Some(slider) = weak.upgrade() else { return };
            if slider.quiet.get() {
                return;
            }
            let value = slider.spec.value_at(scale.value() / SLIDER_STEPS);
            if !slider.spec.same(value, slider.value.get()) {
                slider.commit(value, false);
            }
        });
        let weak = Rc::downgrade(self);
        self.entry.connect_activate(move |_| {
            if let Some(slider) = weak.upgrade() {
                slider.take_typed();
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(slider) = weak.upgrade() {
                slider.take_typed();
            }
        });
        self.entry.add_controller(focus);
        let weak = Rc::downgrade(self);
        self.reset.connect_clicked(move |_| {
            if let Some(slider) = weak.upgrade() {
                slider.commit(slider.default.get(), true);
            }
        });
    }

    fn take_typed(&self) {
        let text = self.entry.text();
        let number = text.trim().trim_end_matches(self.spec.unit.trim()).trim().replace(',', ".");
        match number.parse::<f64>() {
            Ok(value) if value.is_finite() => {
                let value = self.spec.round(value.clamp(self.spec.limits.0, self.spec.limits.1));
                self.commit(value, true);
            }
            _ => self.show(self.value.get()),
        }
    }

    fn commit(&self, value: f64, move_slider: bool) {
        self.value.set(value);
        if move_slider {
            self.show(value);
        } else {
            self.show_text(value);
        }
        if let Some(changed) = self.changed.borrow().as_ref() {
            changed(value);
        }
    }

    fn show_text(&self, value: f64) {
        let text = self.spec.format(value);
        // As wide as the value, so it never gets cut off.
        let width = text.chars().count().max(4) as i32;
        self.entry.set_width_chars(width);
        self.entry.set_max_width_chars(width);
        self.entry.set_text(&text);
        self.reset.set_visible(!self.spec.same(value, self.default.get()));
        self.reset.set_tooltip_text(Some(&format!("Reset to {}", self.spec.format(self.default.get()))));
    }

    fn show(&self, value: f64) {
        self.quiet.set(true);
        self.scale.set_value(self.spec.position(value) * SLIDER_STEPS);
        self.quiet.set(false);
        self.show_text(value);
    }

    /// Shows `value` without reporting it as a change.
    pub fn set_value(&self, value: f64) {
        self.value.set(value);
        self.show(value);
    }

    /// Leaves only the value to type, for numbers a slider doesn't suit.
    pub fn hide_slider(&self) {
        self.track.set_visible(false);
    }

    pub fn is_changed(&self) -> bool {
        !self.spec.same(self.value.get(), self.default.get())
    }

    pub fn value(&self) -> f64 {
        self.value.get()
    }

    pub fn connect_changed(&self, changed: impl Fn(f64) + 'static) {
        self.changed.replace(Some(Box::new(changed)));
    }
}

/// An on/off setting.
pub struct SwitchRow {
    pub row: gtk::ListBoxRow,
    switch: gtk::Switch,
    reset: gtk::Button,
    default: bool,
    /// Whether the row offers to put the default back once changed.
    resettable: Cell<bool>,
    quiet: Cell<bool>,
    changed: Handler<bool>,
}

impl SwitchRow {
    pub fn new(title: &str, info: &str, default: bool) -> Rc<Self> {
        let switch = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let reset = reset_button();
        let line = title_line(title, info, &reset, &switch);
        let row = Rc::new(Self {
            row: line_row(&line),
            switch,
            reset,
            default,
            resettable: Cell::new(true),
            quiet: Cell::new(false),
            changed: RefCell::new(None),
        });
        let weak = Rc::downgrade(&row);
        row.switch.connect_active_notify(move |switch| {
            let Some(row) = weak.upgrade() else { return };
            row.reset.set_visible(row.resettable.get() && switch.is_active() != row.default);
            if !row.quiet.get()
                && let Some(changed) = row.changed.borrow().as_ref()
            {
                changed(switch.is_active());
            }
        });
        let weak = Rc::downgrade(&row);
        row.reset.connect_clicked(move |_| {
            if let Some(row) = weak.upgrade() {
                row.switch.set_active(row.default);
            }
        });
        row
    }

    pub fn set_active(&self, active: bool) {
        self.quiet.set(true);
        self.switch.set_active(active);
        self.quiet.set(false);
        self.reset.set_visible(self.resettable.get() && active != self.default);
    }

    /// For settings that have no default to go back to.
    pub fn set_resettable(&self, resettable: bool) {
        self.resettable.set(resettable);
        self.reset.set_visible(resettable && self.switch.is_active() != self.default);
    }

    pub fn connect_changed(&self, changed: impl Fn(bool) + 'static) {
        self.changed.replace(Some(Box::new(changed)));
    }
}

/// Text typed over the row's full width, under its title. It is taken on
/// Enter or when the focus leaves it.
pub struct TextRow {
    pub row: gtk::ListBoxRow,
    entry: gtk::Entry,
    /// The text as last shown or taken, so leaving the box unchanged does
    /// nothing.
    last: RefCell<String>,
    applied: Handler<String>,
}

impl TextRow {
    pub fn new(title: &str, info: &str, placeholder: &str) -> Rc<Self> {
        let entry = gtk::Entry::builder()
            .hexpand(true)
            .placeholder_text(placeholder)
            .css_classes(["value-entry", "text-entry"])
            .build();
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(GAP)
            .margin_top(GAP)
            .margin_bottom(GAP)
            .margin_start(12)
            .margin_end(12)
            .build();
        column.append(&title_line(title, info, &reset_button(), &gtk::Box::new(gtk::Orientation::Horizontal, 0)));
        column.append(&entry);
        let row = Rc::new(Self {
            row: plain_row(&column),
            entry,
            last: RefCell::new(String::new()),
            applied: RefCell::new(None),
        });
        let weak = Rc::downgrade(&row);
        row.entry.connect_activate(move |_| {
            if let Some(row) = weak.upgrade() {
                row.apply();
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(&row);
        focus.connect_leave(move |_| {
            if let Some(row) = weak.upgrade() {
                row.apply();
            }
        });
        row.entry.add_controller(focus);
        row
    }

    fn apply(&self) {
        let text = self.entry.text().to_string();
        if text == *self.last.borrow() {
            return;
        }
        *self.last.borrow_mut() = text.clone();
        if let Some(applied) = self.applied.borrow().as_ref() {
            applied(text);
        }
    }

    /// Shows `text` without reporting it.
    pub fn set_text(&self, text: &str) {
        *self.last.borrow_mut() = text.to_owned();
        self.entry.set_text(text);
        self.set_error(false);
    }

    pub fn set_error(&self, error: bool) {
        if error {
            self.entry.add_css_class("error");
        } else {
            self.entry.remove_css_class("error");
        }
    }

    pub fn connect_apply(&self, applied: impl Fn(String) + 'static) {
        self.applied.replace(Some(Box::new(applied)));
    }
}

/// One of a few named options.
pub struct ChoiceRow {
    pub row: gtk::ListBoxRow,
    dropdown: gtk::DropDown,
    reset: gtk::Button,
    default: u32,
    quiet: Cell<bool>,
    changed: Handler<u32>,
}

impl ChoiceRow {
    pub fn new(title: &str, info: &str, options: &[&str], default: u32) -> Rc<Self> {
        let dropdown = gtk::DropDown::from_strings(options);
        dropdown.set_valign(gtk::Align::Center);
        dropdown.add_css_class("choice");
        let reset = reset_button();
        let line = title_line(title, info, &reset, &dropdown);
        let row = Rc::new(Self {
            row: line_row(&line),
            dropdown,
            reset,
            default,
            quiet: Cell::new(false),
            changed: RefCell::new(None),
        });
        let weak = Rc::downgrade(&row);
        row.dropdown.connect_selected_notify(move |dropdown| {
            let Some(row) = weak.upgrade() else { return };
            row.reset.set_visible(dropdown.selected() != row.default);
            if !row.quiet.get()
                && let Some(changed) = row.changed.borrow().as_ref()
            {
                changed(dropdown.selected());
            }
        });
        let weak = Rc::downgrade(&row);
        row.reset.connect_clicked(move |_| {
            if let Some(row) = weak.upgrade() {
                row.dropdown.set_selected(row.default);
            }
        });
        row
    }

    pub fn set_selected(&self, selected: u32) {
        self.quiet.set(true);
        self.dropdown.set_selected(selected);
        self.quiet.set(false);
        self.reset.set_visible(selected != self.default);
    }

    pub fn connect_changed(&self, changed: impl Fn(u32) + 'static) {
        self.changed.replace(Some(Box::new(changed)));
    }
}

/// A rounded list for rows, as in GNOME's settings.
pub fn boxed_list() -> gtk::ListBox {
    gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).css_classes(["boxed-list"]).build()
}

/// A row that names something with a line under it, and `suffix` at the
/// end, as tall as the one-line rows.
pub fn header_row(title: &str, subtitle: &str, suffix: &impl IsA<gtk::Widget>) -> gtk::ListBoxRow {
    let text =
        gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).valign(gtk::Align::Center).build();
    text.append(&gtk::Label::builder().label(title).xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::End).build());
    text.append(&gtk::Label::builder().label(subtitle).xalign(0.0).css_classes(["subtitle", "dim-label"]).build());
    let line = gtk::Box::builder().spacing(6).margin_start(12).margin_end(12).build();
    line.append(&text);
    line.append(suffix);
    let row = plain_row(&line);
    row.add_css_class("nav-row");
    row
}

/// A heading above a list.
pub fn section_title(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).css_classes(["heading", "section-title"]).build()
}

/// A row that opens a page: its name, what is set there, and a chevron.
pub struct NavRow {
    pub row: gtk::ListBoxRow,
    subtitle: gtk::Label,
}

impl NavRow {
    pub fn new(title: &str) -> Self {
        let text = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        text.append(&gtk::Label::builder().label(title).xalign(0.0).build());
        let subtitle = gtk::Label::builder().xalign(0.0).css_classes(["subtitle", "dim-label"]).build();
        text.append(&subtitle);
        let line = gtk::Box::builder().spacing(6).margin_start(12).margin_end(12).build();
        line.append(&text);
        line.append(
            &gtk::Image::builder().icon_name("go-next-symbolic").pixel_size(12).css_classes(["chevron"]).build(),
        );
        let row = gtk::ListBoxRow::builder()
            .activatable(true)
            .selectable(false)
            .child(&line)
            .css_classes(["nav-row"])
            .build();
        Self { row, subtitle }
    }

    /// Says what is set on the page, in the accent color once anything is.
    pub fn set_summary(&self, text: &str, changed: bool) {
        self.subtitle.set_label(text);
        if changed {
            self.subtitle.remove_css_class("dim-label");
            self.subtitle.add_css_class("accent");
        } else {
            self.subtitle.remove_css_class("accent");
            self.subtitle.add_css_class("dim-label");
        }
    }
}
