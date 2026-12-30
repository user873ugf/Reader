//! The comment colour rows: the named swatches as the framework palette takes them, the session's
//! recent custom colours, and the "no fill" / "same as text" / form fields' "no color" choices above a palette.

use std::sync::{Arc, PoisonError, RwLock};

use craft::behavior::Mixed;
use craft::color_ui::ui::SwatchPalette;
use craft::theme::Srgba;
use craft::ui::buttons::ToggleButton;
use craft::ui::contract::{Bind, Show as _};
use craft::ui::runtime::env::Label;
use craft::ui::runtime::requests::ColorRequest;

use super::{Rgb, SWATCHES};

/// How many custom colours the "Recent colours" row keeps.
const RECENT_CUSTOM: usize = 5;

/// How far apart two colours' components may be and still count as the same colour.
const SAME_WITHIN: f64 = 0.02;

/// The named swatches in the palette's own types, named in the current language.
pub(crate) fn swatches() -> Vec<(Label, Srgba)> {
    SWATCHES.iter().map(|(name, c)| (Label::from(tl!(name).to_string()), to_srgba(*c))).collect()
}

/// A colour in the palette's float type; components outside 0..=1 are clamped.
pub(crate) fn to_srgba(c: Rgb) -> Srgba {
    let [r, g, b] = c.map(|v| v.clamp(0.0, 1.0) as f32);
    Srgba::rgb(r, g, b)
}

/// A palette colour as the engine's colour; alpha is dropped.
pub(crate) fn to_rgb(c: Srgba) -> Rgb {
    [c.r, c.g, c.b].map(|v| f64::from(v.clamp(0.0, 1.0)))
}

/// Whether two colours are the same one, give or take the rounding a picker adds.
pub(crate) fn same_colour(a: &Rgb, b: &Rgb) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < SAME_WITHIN)
}

/// The colours offered for highlights until the person chooses their own, with their names.
const MARKS: [(&str, [u8; 3]); 8] = [
    ("Yellow", [255, 240, 0]),
    ("Green", [140, 226, 110]),
    ("Light blue", [120, 208, 255]),
    ("Pink", [255, 150, 205]),
    ("Orange", [255, 180, 70]),
    ("Purple", [200, 160, 255]),
    ("Red", [255, 120, 110]),
    ("Teal", [96, 222, 200]),
];
/// How many colours the highlighter offers at most.
pub(crate) const MAX_MARKS: usize = 12;

/// The highlighter's colours as the app has them by itself.
pub(crate) fn usual_marks() -> Vec<[u8; 3]> {
    MARKS.iter().map(|(_, c)| *c).collect()
}

/// The named swatches in the eight bits a channel the settings show.
pub(crate) fn swatch_bytes() -> Vec<[u8; 3]> {
    SWATCHES.iter().map(|(_, c)| mark_bytes(*c)).collect()
}

/// `c` as the engine's colour.
pub(crate) fn mark_rgb(c: [u8; 3]) -> Rgb {
    c.map(|v| f64::from(v) / 255.0)
}

/// `c` in the eight bits a channel the highlighter's colours are kept in.
pub(crate) fn mark_bytes(c: Rgb) -> [u8; 3] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The colour a `#rrggbb` stands for.
pub(crate) fn mark_of(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.is_ascii())?;
    let part = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// `marks` as `#rrggbb`.
pub(crate) fn mark_names(marks: &[[u8; 3]]) -> Vec<String> {
    marks.iter().map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")).collect()
}

/// What a colour is called: its name when it is one of the app's, else `#RRGGBB`.
pub(crate) fn colour_name(c: [u8; 3]) -> String {
    let rgb = mark_rgb(c);
    let named = MARKS.iter().find(|(_, mark)| *mark == c).map(|(name, _)| *name);
    let named = named.or_else(|| SWATCHES.iter().find(|(_, s)| same_colour(s, &rgb)).map(|(name, _)| *name));
    named.map_or_else(|| format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]), |name| tl!(name).to_owned())
}

/// A round button in colour `c` called `name`, ringed while it is `chosen`; whether it was pressed.
pub(crate) fn colour_dot(ui: &mut egui::Ui, name: &str, c: [u8; 3], chosen: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(DOT), egui::Sense::click());
    let response = response.on_hover_text(name);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), chosen, name));
    let tokens = &craft::ui::runtime::env::Env::of(ui).tokens.color;
    let token = |[r, g, b, a]: [u8; 4]| egui::Color32::from_rgba_unmultiplied(r, g, b, a);
    let radius = if response.hovered() { DOT * 0.38 } else { DOT * 0.34 };
    ui.painter().circle(rect.center(), radius, egui::Color32::from_rgb(c[0], c[1], c[2]), egui::Stroke::new(1.0, token(tokens.line.divider.0)));
    if chosen || response.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            DOT * 0.47,
            egui::Stroke::new(if response.has_focus() { 2.0 } else { 1.5 }, token(tokens.accent.solid.0)),
        );
    }
    response.clicked()
}

/// The room a [`colour_dot`] takes.
const DOT: f32 = 22.0;

/// Custom colours picked with "Other colour…" this session, newest first. A handle: clones share the
/// list, so a dialog's colour rows, which cannot borrow the app, show what the app remembers.
#[derive(Clone, Default)]
pub(crate) struct RecentColours(Arc<RwLock<Vec<Rgb>>>);

impl RecentColours {
    /// Puts `c` first (once, at most five). A colour that is a swatch, or not a finite colour, is not kept.
    pub(crate) fn remember(&self, c: Rgb) {
        if !c.iter().all(|v| v.is_finite()) || SWATCHES.iter().any(|(_, s)| same_colour(s, &c)) {
            return;
        }
        let c = c.map(|v| v.clamp(0.0, 1.0));
        let mut recent = self.0.write().unwrap_or_else(PoisonError::into_inner);
        recent.retain(|r| !same_colour(r, &c));
        recent.insert(0, c);
        recent.truncate(RECENT_CUSTOM);
    }

    /// The remembered colours, newest first, as the palette takes them.
    pub(crate) fn as_srgba(&self) -> Vec<Srgba> {
        self.0.read().unwrap_or_else(PoisonError::into_inner).iter().copied().map(to_srgba).collect()
    }
}

/// What a palette reported this pass.
#[derive(Default)]
pub(crate) struct PalettePick {
    /// The colour of a swatch or recent colour that was clicked, also the one already current.
    pub(crate) picked: Option<Rgb>,
    /// The Other… cell was activated: the host opens its colour picker for this request.
    pub(crate) request: Option<ColorRequest>,
}

/// The swatches, an Other… cell keyed `key` and the recent colours, with `current` marked (none marks no
/// swatch). Every click on a swatch is reported, so a click on the colour a lead comment has still colours
/// the others of a selection.
pub(crate) fn palette(ui: &mut egui::Ui, label: &str, current: Option<Rgb>, key: &str, recent: &RecentColours) -> PalettePick {
    let mut shown: Mixed<Option<Srgba>> = Mixed::Same(current.map(to_srgba));
    let named = swatches();
    let recent = recent.as_srgba();
    let out = SwatchPalette::optional(Label::from(label.to_string()), Bind::bound_mixed(&mut shown), &named)
        .other(key, tl!("Other colour…"))
        .recent(tl!("Recent colours"), &recent)
        .show(ui);
    // Snap swatch picks back to the exact f64 SWATCHES entry instead of an f32 round-trip.
    let picked = out.picked.map(|c| SWATCHES.iter().find(|(_, rgb)| to_srgba(*rgb) == c).map_or_else(|| to_rgb(c), |(_, rgb)| *rgb));
    PalettePick { picked, request: out.pick_color }
}

/// What a none-or-colour choice reported this pass.
#[derive(Default)]
pub(crate) struct ColourChoice {
    /// `Some(None)`: the "none" row was chosen; `Some(Some(c))`: a colour.
    pub(crate) choice: Option<Option<Rgb>>,
    /// The Other… cell was activated.
    pub(crate) request: Option<ColorRequest>,
}

fn choice(ui: &mut egui::Ui, none_label: &str, current: Option<Rgb>, key: &str, recent: &RecentColours) -> ColourChoice {
    let was = current.is_none();
    let mut on = was;
    ToggleButton::new(none_label.to_string(), Bind::bound(&mut on)).show(ui);
    let pick = palette(ui, tl!("Colour"), current, key, recent);
    // Turning the row off does nothing: it stands for no colour, which only another pick replaces.
    let choice = if on && !was { Some(None) } else { pick.picked.map(Some) };
    ColourChoice { choice, request: pick.request }
}

/// "No fill" above the palette.
pub(crate) fn fill_choice(ui: &mut egui::Ui, current: Option<Rgb>, key: &str, recent: &RecentColours) -> ColourChoice {
    choice(ui, tl!("No fill"), current, key, recent)
}

/// "Same as text" above the palette, for a border that takes the text's colour unless picked.
pub(crate) fn border_choice(ui: &mut egui::Ui, current: Option<Rgb>, key: &str, recent: &RecentColours) -> ColourChoice {
    choice(ui, tl!("Same as text"), current, key, recent)
}

/// "No color" above the palette, for a form field's border or fill: on, the field has none; off, it is black
/// until a colour is picked. Fields that differ (`mixed`) show it off, so it can be turned on for all of them.
pub(crate) fn field_choice(ui: &mut egui::Ui, current: Option<Rgb>, mixed: bool, key: &str, recent: &RecentColours) -> ColourChoice {
    let was = !mixed && current.is_none();
    let mut none = was;
    ToggleButton::new(tl!("No color").to_string(), Bind::bound(&mut none)).show(ui);
    let pick = palette(ui, tl!("Colour"), current, key, recent);
    let choice = if none != was { Some((!none).then_some([0.0; 3])) } else { pick.picked.map(Some) };
    ColourChoice { choice, request: pick.request }
}
