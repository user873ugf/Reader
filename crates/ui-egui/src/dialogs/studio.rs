//! The layout the windows that customise things share, so each says at every moment what is being changed: the list of
//! categories, the options of the one chosen in titled groups, and the preview. In a row the words come first, a name and
//! what it does, and the control stands small at its end.

use craft::behavior::IconId;
use craft::theme::{ControlSize, TypeRole};
use craft::ui::contract::{Bind, Entry, Overlay, Props as _, Show as _};
use craft::ui::display::{Icon, Shade, Text};
use craft::ui::form::{SliderField, SliderFieldLayout};
use craft::ui::pickers::Select;
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

/// The size a window that customises things opens at where the app's window has the room.
pub(crate) const WINDOW: egui::Vec2 = vec2(1280.0, 880.0);
const LEAST: egui::Vec2 = vec2(700.0, 440.0);
/// The share of the app's window a dialog takes at most.
const SHARE: f32 = 0.95;
/// The width of the list of categories, and its width in a narrow window, where only the icons show.
const RAIL: f32 = 200.0;
const RAIL_NARROW: f32 = 44.0;
/// The widest and the least the options are.
const OPTIONS: f32 = 480.0;
const OPTIONS_LEAST: f32 = 300.0;
/// The room for a row's control at its end.
const CONTROL: f32 = 190.0;
/// The width under which a row's control goes under its words.
const NARROW_ROW: f32 = 330.0;
const GAP: f32 = 20.0;

/// The size a window opens at: `ideal`, or as much of it as the app's window has room for.
pub(crate) fn window_size(ctx: &egui::Context, ideal: egui::Vec2) -> egui::Vec2 {
    ideal.min(ctx.content_rect().size() * SHARE)
}

/// Sizes a window that customises things: `ideal` at first, within the app's window, and no smaller than its columns need.
pub(crate) fn sized(overlay: Overlay, ctx: &egui::Context, ideal: egui::Vec2) -> Overlay {
    let size = window_size(ctx, ideal);
    overlay.size(size).min_size(LEAST.min(size))
}

/// A category of the options.
#[derive(Clone, Copy)]
pub(crate) struct Section<T> {
    pub id: T,
    pub label: &'static str,
    pub icon: &'static str,
    /// What is set in it, said under its title.
    pub about: &'static str,
}

/// What a row says: its name, and what it does where the name alone doesn't tell.
pub(crate) struct Says<'a> {
    pub label: &'a str,
    pub help: &'a str,
}

impl<'a> From<&'a str> for Says<'a> {
    fn from(label: &'a str) -> Self {
        Says { label, help: "" }
    }
}

impl<'a> From<(&'a str, &'a str)> for Says<'a> {
    fn from((label, help): (&'a str, &'a str)) -> Self {
        Says { label, help }
    }
}

fn tone([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn accent(ui: &Ui) -> Color32 {
    tone(Env::of(ui).tokens.color.accent.solid.0)
}

/// The gap between neighbours on a line, inside a column.
pub(crate) const INLINE: f32 = 6.0;

/// The widths of the list and of the options in a window `room` wide; the preview has the rest.
pub(crate) fn widths(room: f32) -> (f32, f32) {
    let rail = if room < 940.0 { RAIL_NARROW } else { RAIL };
    (rail, OPTIONS.min((room - rail) * 0.46).max(OPTIONS_LEAST))
}

/// Shows the three columns of a window: the categories, the options of the one chosen, and the preview. `state` is lent to
/// both sides in turn.
pub(crate) fn columns<S, T: Copy + PartialEq>(
    ui: &mut Ui,
    (key, name): (&str, &str),
    sections: &[Section<T>],
    state: &mut S,
    now: fn(&mut S) -> &mut T,
    (options, preview): (impl FnOnce(&mut Ui, &mut S), impl FnOnce(&mut Ui, &mut S)),
) {
    let room = ui.available_size();
    let (rail_width, options_width) = widths(room.x);
    ui.horizontal_top(|ui| {
        ui.set_min_height(room.y);
        ui.spacing_mut().item_spacing.x = GAP;
        rail(ui, name, sections, now(state), (rail_width, room.y));
        let chosen = *now(state);
        if let Some(at) = sections.iter().position(|s| s.id == chosen) {
            page(ui, (key, at), &sections[at], vec2(options_width, room.y), |ui| options(ui, state));
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = INLINE;
            preview(ui, state);
        });
    });
}

/// The list of categories down a window's side, the one shown marked. The arrows step through it.
pub(crate) fn rail<T: Copy + PartialEq>(ui: &mut Ui, name: &str, sections: &[Section<T>], now: &mut T, (width, height): (f32, f32)) {
    let accent = accent(ui);
    let narrow = width <= RAIL_NARROW;
    ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(egui::accesskit::Role::RadioGroup);
            node.set_label(name.to_owned());
        });
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical().id_salt(("rail", name)).show(ui, |ui| {
            let mut step = None;
            for (at, section) in sections.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(width - 4.0, 34.0), Sense::click());
                let chosen = *now == section.id;
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), chosen, section.label));
                let visuals = ui.visuals();
                if chosen || response.hovered() {
                    let ground = if chosen { visuals.widgets.active.weak_bg_fill } else { visuals.widgets.hovered.weak_bg_fill };
                    ui.painter().rect_filled(rect, 6.0, ground);
                }
                if chosen {
                    let mark = Rect::from_min_size(rect.left_top() + vec2(0.0, 8.0), vec2(3.0, rect.height() - 16.0));
                    ui.painter().rect_filled(mark, 1.5, accent);
                }
                if response.has_focus() {
                    ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.5, accent), StrokeKind::Inside);
                    let (up, down) = ui.input_mut(|i| {
                        let none = egui::Modifiers::NONE;
                        (i.consume_key(none, egui::Key::ArrowUp), i.consume_key(none, egui::Key::ArrowDown))
                    });
                    if up || down {
                        step = Some(if up { at.saturating_sub(1) } else { at + 1 });
                    }
                }
                let icon = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), egui::Vec2::splat(18.0));
                let layout = egui::Layout::centered_and_justified(egui::Direction::TopDown);
                let mut spot = ui.new_child(UiBuilder::new().id_salt(at).max_rect(icon).layout(layout));
                Icon::new(IconSpec::svg(IconId::new(section.icon))).show(&mut spot);
                if narrow {
                    _ = response.clone().on_hover_text(section.label);
                } else {
                    let ink = if chosen { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let galley = ui.painter().layout(section.label.to_owned(), font, ink, rect.width() - 46.0);
                    ui.painter().galley(pos2(rect.left() + 38.0, rect.center().y - galley.size().y / 2.0), galley, ink);
                }
                if response.clicked() || step.is_some_and(|to| to == at) {
                    *now = section.id;
                    response.request_focus();
                    step = None;
                }
            }
            // A step up lands on a row already drawn this pass.
            if let Some(section) = step.and_then(|to| sections.get(to)) {
                *now = section.id;
            }
        });
    });
}

/// The options of one category: its title, what is set in it, and `add` in a column that scrolls.
pub(crate) fn page<T>(ui: &mut Ui, key: (&str, usize), section: &Section<T>, size: egui::Vec2, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(size.x);
        ui.spacing_mut().item_spacing.x = INLINE;
        Text::new(section.label).role(TypeRole::Title).show(ui);
        if !section.about.is_empty() {
            Text::new(section.about).shade(Shade::Muted).show(ui);
        }
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt(key).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            add(ui);
            ui.add_space(12.0);
        });
    });
}

/// Options that belong together, under their title.
pub(crate) fn group<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    if !title.is_empty() {
        ui.add_space(10.0);
        Text::new(title.to_owned()).role(TypeRole::BodyStrong).show(ui);
    }
    let tokens = &Env::of(ui).tokens;
    let (ground, line) = (tone(tokens.color.surface.raised.0), tone(tokens.color.line.border.0));
    egui::Frame::new()
        .fill(ground)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
        .inner
}

/// The hairline over every row of a group but the first.
fn line_above(ui: &Ui) {
    if ui.min_rect().height() > 1.0 {
        let line = tone(Env::of(ui).tokens.color.line.divider.0);
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, line));
    }
}

/// Writes what a row says in `width`, from `at`; how tall it is.
fn words(ui: &Ui, says: &Says<'_>, width: f32) -> (std::sync::Arc<egui::Galley>, Option<std::sync::Arc<egui::Galley>>) {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::FontId::new(body.size * 0.88, body.family.clone());
    let muted = tone(Env::of(ui).tokens.color.text.muted.0);
    let strong = if ui.is_enabled() { ui.visuals().strong_text_color() } else { muted };
    let label = ui.painter().layout(says.label.to_owned(), body, strong, width);
    (label, (!says.help.is_empty()).then(|| ui.painter().layout(says.help.to_owned(), small, muted, width)))
}

/// A row: what it says, and a control `reserved` wide at its end, or under the words in a narrow column. The row's response
/// takes clicks, for a control that is as wide as its row.
fn laid<R>(ui: &mut Ui, says: Says<'_>, reserved: f32, sense: Sense, control: impl FnOnce(&mut Ui) -> R) -> (egui::Response, R) {
    line_above(ui);
    let width = ui.available_width();
    let under = width < NARROW_ROW && reserved > 60.0;
    let (label, help) = words(ui, &says, if under { width } else { (width - reserved - 14.0).max(80.0) });
    let written = label.size().y + help.as_ref().map_or(0.0, |h| h.size().y + 3.0);
    let tall = ui.spacing().interact_size.y.max(22.0);
    let height = if under { written + 6.0 + tall } else { written.max(tall) } + 18.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let top = if under { rect.top() + 9.0 } else { rect.center().y - written / 2.0 };
    let below = top + label.size().y + 3.0;
    let ink = ui.visuals().text_color();
    ui.painter().galley(pos2(rect.left(), top), label, ink);
    if let Some(help) = help {
        let place = Rect::from_min_size(pos2(rect.left(), below), help.size());
        let said = says.help.to_owned();
        // Read out as the text it is; the control bears the row's name itself.
        ui.interact(place, response.id.with("help"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
        ui.painter().galley(place.min, help, ink);
    }
    let place = if under {
        Rect::from_min_max(pos2(rect.left(), rect.bottom() - 9.0 - tall), pos2(rect.right(), rect.bottom() - 9.0))
    } else {
        Rect::from_min_max(pos2(rect.right() - reserved, rect.top()), rect.max)
    };
    let layout = if under { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::right_to_left(egui::Align::Center) };
    let mut spot = ui.new_child(UiBuilder::new().id_salt(says.label).max_rect(place).layout(layout));
    let out = control(&mut spot);
    (response, out)
}

/// A row with a control of the usual room at its end.
pub(crate) fn row<'a, R>(ui: &mut Ui, says: impl Into<Says<'a>>, control: impl FnOnce(&mut Ui) -> R) -> R {
    laid(ui, says.into(), CONTROL, Sense::hover(), control).1
}

/// A row with a control `reserved` wide at its end.
pub(crate) fn row_of<'a, R>(ui: &mut Ui, says: impl Into<Says<'a>>, reserved: f32, control: impl FnOnce(&mut Ui) -> R) -> R {
    laid(ui, says.into(), reserved, Sense::hover(), control).1
}

/// A row whose control needs the whole width, under its words.
pub(crate) fn wide<'a, R>(ui: &mut Ui, says: impl Into<Says<'a>>, control: impl FnOnce(&mut Ui) -> R) -> R {
    laid(ui, says.into(), 0.0, Sense::hover(), |_| ());
    let out = control(ui);
    ui.add_space(10.0);
    out
}

/// A row with a small switch at its end, turned by a press anywhere on it. Whether it was.
pub(crate) fn toggle<'a>(ui: &mut Ui, says: impl Into<Says<'a>>, on: &mut bool) -> bool {
    let says = says.into();
    let name = says.label.to_owned();
    let (response, place) = laid(ui, says, 34.0, Sense::click(), |ui| ui.max_rect());
    let turned = response.clicked();
    *on ^= turned;
    let is = *on;
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), is, &name));
    let tokens = &Env::of(ui).tokens;
    let track = Rect::from_center_size(pos2(place.right() - 15.0, place.center().y), vec2(28.0, 16.0));
    let at = ui.ctx().animate_bool_responsive(response.id.with("knob"), is);
    let (off, accent) = (tone(tokens.color.text.muted.0), tone(tokens.color.accent.solid.0));
    let fade = if ui.is_enabled() { 1.0 } else { 0.4 };
    if is {
        ui.painter().rect_filled(track, 8.0, accent.gamma_multiply(fade));
    } else {
        ui.painter().rect_stroke(track, 8.0, Stroke::new(1.2, off.gamma_multiply(fade)), StrokeKind::Inside);
    }
    let knob = pos2(egui::lerp(track.left() + 8.0..=track.right() - 8.0, at), track.center().y);
    let ink = if is { tone(tokens.color.text.on_accent.0) } else { off };
    ui.painter().circle_filled(knob, 4.8, ink.gamma_multiply(fade));
    if response.has_focus() {
        ui.painter().rect_stroke(track.expand(3.0), 11.0, Stroke::new(1.5, tone(tokens.color.line.focus.0)), StrokeKind::Outside);
    }
    turned
}

/// A slider and its number over a value kept as `f32`.
pub(crate) fn slider<'a>(
    ui: &mut Ui,
    key: &str,
    says: impl Into<Says<'a>>,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    (step, decimals, unit): (f64, usize, &str),
) -> bool {
    let says = says.into();
    let label = says.label.to_owned();
    let mut now = f64::from(*value);
    let range = f64::from(*range.start())..=f64::from(*range.end());
    row(ui, says, |ui| {
        let field = SliderField::new(label, Bind::bound(&mut now), range).id_salt(key).step(step).typed_decimals(decimals);
        let field = field.layout(SliderFieldLayout::Inline).size(ControlSize::Sm);
        if unit.is_empty() {
            field.show(ui)
        } else {
            field.unit(unit.to_owned()).show(ui)
        };
    });
    let changed = (now - f64::from(*value)).abs() > 1e-4;
    if changed {
        *value = now as f32;
    }
    changed
}

/// One of a few, by their names.
pub(crate) fn choice<'a, T: Clone + PartialEq + Send + Sync + 'static>(
    ui: &mut Ui,
    key: &str,
    says: impl Into<Says<'a>>,
    now: &mut T,
    all: &[(T, &'static str)],
) {
    let says = says.into();
    let label = says.label.to_owned();
    let entries: Vec<Entry<T>> = all.iter().map(|(value, name)| Entry::new(value.clone(), *name)).collect();
    row(ui, says, |ui| Select::new(label, Bind::bound(now), &entries).id_salt(key).size(ControlSize::Sm).show(ui));
}

/// The parts of something, all in sight, one of them chosen.
pub(crate) fn chips<T: Copy + PartialEq>(ui: &mut Ui, name: &str, now: &mut T, all: &[(T, &str)]) {
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(egui::accesskit::Role::RadioGroup);
            node.set_label(name.to_owned());
        });
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        let accent = accent(ui);
        for (value, label) in all {
            let chosen = value == now;
            let ink = if chosen { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley = ui.painter().layout_no_wrap((*label).to_owned(), font, ink);
            let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(20.0, 10.0), Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), chosen, *label));
            let visuals = ui.visuals();
            let ground = if chosen { visuals.widgets.active.weak_bg_fill } else { visuals.widgets.inactive.weak_bg_fill };
            let ground = if response.hovered() && !chosen { visuals.widgets.hovered.weak_bg_fill } else { ground };
            ui.painter().rect_filled(rect, rect.height() / 2.0, ground);
            if chosen || response.has_focus() {
                ui.painter().rect_stroke(rect, rect.height() / 2.0, Stroke::new(1.2, accent), StrokeKind::Inside);
            }
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
            if response.clicked() {
                *now = *value;
            }
        }
    });
    ui.add_space(6.0);
}
