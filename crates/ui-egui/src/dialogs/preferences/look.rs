//! The settings drawn as pictures and samples rather than rows: the theme cards, the accents, the interface's text, the
//! columns and the look of notes. What they change is applied at once, as every setting is.

use craft::behavior::IconId;
use craft::theme::{ControlSize, Variant};
use craft::ui::buttons::IconButton;
use craft::ui::choice::Checkbox;
use craft::ui::display::Icon;
use craft::ui::form::SliderField;
use craft::ui::pickers::Select;
use craft::ui::primitives::IconSpec;
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Sense, Stroke, StrokeKind, pos2, vec2};

use super::*;
use crate::chrome::functions::{Arrangement, Bar, Function};
use crate::side_panels::Side;
use crate::themes::{self, Swatch};
use crate::typeface::{self, InterfaceText, Typeface};

/// The size of a theme card's picture.
const CARD: egui::Vec2 = vec2(124.0, 76.0);

fn ink([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A small picture of the window in the colours `c`: its bar, rail and column, and a page with an accent mark.
fn window_picture(ui: &Ui, rect: Rect, c: Swatch, chosen: bool) {
    let painter = ui.painter_at(rect.expand(3.0));
    let part = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(rect.lerp_inside(vec2(x, y)), vec2(rect.width() * w, rect.height() * h));
    painter.rect_filled(rect, 6.0, ink(c.window));
    let top = CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 };
    painter.rect_filled(part(0.0, 0.0, 1.0, 0.16), top, ink(c.panel));
    let side = CornerRadius { nw: 0, ne: 0, sw: 6, se: 0 };
    painter.rect_filled(part(0.0, 0.16, 0.32, 0.84), side, ink(c.panel));
    painter.rect_filled(part(0.05, 0.26, 0.22, 0.09), 2.0, ink(c.raised));
    for (row, width) in [(0.3, 0.14), (0.44, 0.19), (0.58, 0.12), (0.72, 0.17)] {
        painter.rect_filled(part(0.07, row, width, 0.035), 1.0, ink(if row < 0.4 { c.text } else { c.muted }));
    }
    painter.rect_filled(part(0.42, 0.28, 0.48, 0.72), 2.0, ink(c.raised));
    painter.rect_filled(part(0.48, 0.38, 0.24, 0.05), 1.0, ink(c.text));
    for (row, width) in [(0.5, 0.36), (0.58, 0.33), (0.66, 0.36), (0.74, 0.2)] {
        painter.rect_filled(part(0.48, row, width, 0.03), 1.0, ink(c.muted));
    }
    painter.rect_filled(part(0.48, 0.85, 0.16, 0.07), 3.0, ink(c.accent));
    let [r, g, b, a] = craft::ui::runtime::env::Env::of(ui).tokens.color.accent.solid.0;
    let edge = if chosen { Stroke::new(2.0, Color32::from_rgba_unmultiplied(r, g, b, a)) } else { Stroke::new(1.0, ink(c.line)) };
    painter.rect_stroke(rect, 6.0, edge, StrokeKind::Outside);
}

/// A percentage set with a slider and taken once it is let go: what it sets moves the slider itself.
fn percentage(ui: &mut Ui, key: &str, label: &str, now: f32, range: std::ops::RangeInclusive<f32>) -> Option<f32> {
    let held = egui::Id::unique(("myapp.settings.held", key));
    let usual = f64::from((now * 100.0).round());
    let mut value = ui.data(|data| data.get_temp::<f64>(held)).unwrap_or(usual);
    let range = f64::from(range.start() * 100.0).round()..=f64::from(range.end() * 100.0).round();
    let out = SliderField::new(label.to_owned(), Bind::bound(&mut value), range).id_salt(key).step(5.0).typed_decimals(0).unit("%").show(ui);
    let set = out.edit.events.committed().is_some();
    ui.data_mut(|data| {
        if set || value == usual {
            data.remove::<f64>(held);
        } else {
            data.insert_temp(held, value);
        }
    });
    (set && value != usual).then_some(value as f32 / 100.0)
}

/// Chooses a typeface among those installed; `own` names the app's own.
pub(crate) fn typeface_select(ui: &mut Ui, key: &str, label: &str, own: &str, now: Typeface) -> Option<Typeface> {
    let mut entries = vec![Entry::new(String::new(), own.to_owned())];
    let listed = typeface::installed(ui.ctx());
    entries.extend(listed.iter().flat_map(|names| names.iter()).map(|name| Entry::new(name.clone(), name.clone())));
    if !now.name().is_empty() && !entries.iter().any(|e| e.value().is_some_and(|v| v == now.name())) {
        entries.push(Entry::new(now.name().to_owned(), now.name().to_owned()));
    }
    let mut value = now.name().to_owned();
    studio::row(ui, label, |ui| {
        let select = Select::new(label.to_owned(), Bind::bound(&mut value), &entries).id_salt(key).size(ControlSize::Sm);
        select.searchable().list_width(280.0).show(ui);
    });
    if listed.is_none() {
        Text::new(tl!("Reading the fonts installed on this computer…")).show(ui);
    }
    (value != now.name()).then(|| Typeface::named(&value))
}

impl Prefs<'_> {
    /// The themes as small pictures of the window, the light ones and the dark ones, each with its name under it.
    pub(super) fn gallery(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        for dark in [true, false] {
            Text::new(if dark { tl!("Dark theme") } else { tl!("Light theme") }).role(TypeRole::Label).show(ui);
            // Under a picture the plain name is enough; the longer one, which tells an earlier theme, is its description.
            let entries = if dark { self.texts.dark_themes.clone() } else { self.texts.light_themes.clone() };
            let now = if dark { self.draft.dark_theme.clone() } else { self.draft.light_theme.clone() };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(14.0, 10.0);
                for (id, name) in entries {
                    let Some(swatch) = themes::swatch(&id, &self.draft.accent, &self.draft.custom_themes) else { continue };
                    let chosen = id == now;
                    let mut picked = false;
                    ui.allocate_ui(vec2(CARD.x, CARD.y + 34.0), |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(CARD.x);
                            let (rect, picture) = ui.allocate_exact_size(CARD, Sense::click());
                            window_picture(ui, rect, swatch, chosen);
                            // The button under the picture is the card's control for the keyboard and a screen reader.
                            let button = Button::new(name.clone()).painted(themes::name(&id).map_or(name, str::to_owned)).variant(Variant::GHOST);
                            let button = button.selected(chosen).id_salt(("theme", &id));
                            picked = button.show(ui).clicks > 0 || picture.clicked();
                        });
                    });
                    if picked && !chosen {
                        *(if dark { &mut self.draft.dark_theme } else { &mut self.draft.light_theme }) = id;
                        changed = true;
                    }
                }
            });
            ui.add_space(6.0);
        }
        changed
    }

    /// The accents, each a button with its colour and name.
    pub(super) fn accents(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let entries: Vec<Entry<String>> = themes::accents().map(|(id, name)| Entry::new(id.to_owned(), name.to_owned())).collect();
        let mut value = self.draft.accent.clone();
        ui.horizontal(|ui| {
            Text::new(tl!("Accent colour")).show(ui);
            Select::new(tl!("Accent colour"), Bind::bound(&mut value), &entries).show(ui);
            if let Some(colour) = themes::accent_colour(&value) {
                let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 8.0, ink(colour));
            }
        });
        if value != self.draft.accent {
            self.draft.accent = value;
            changed = true;
        }
        changed
    }

    /// Settings ▸ Appearance ▸ Size and text: the size of the whole interface, and its typeface, text size and spacing.
    pub(super) fn text_page(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let system = craft::ui::runtime::env::system_text_scale(self.ctx).unwrap_or(1.0);
        let native = self.ctx.native_pixels_per_point().unwrap_or(1.0);
        let drawn = ui_scale::drawn(self.draft.ui_scale, system, native);
        Text::new(tl!("Everything in the window, larger or smaller:")).show(ui);
        if let Some(scale) = percentage(ui, "scale", tl!("Size of the whole interface"), drawn, 0.5..=2.0) {
            self.draft.ui_scale = ui_scale::valid(f64::from(scale));
            changed = true;
        }
        if self.draft.ui_scale.is_some() && Button::new(tl!("Follow the system's size")).id_salt("scale-auto").show(ui).clicks > 0 {
            self.draft.ui_scale = None;
            changed = true;
        }
        ui.add_space(8.0);
        let mut text = self.app.interface_text;
        if let Some(face) = typeface_select(ui, "interface-face", tl!("Interface typeface"), tl!("Inter (MyApp's own)"), text.face) {
            text.face = face;
        }
        if let Some(size) = percentage(ui, "text-size", tl!("Text size in the interface"), text.size, InterfaceText::SIZES) {
            text.size = size;
        }
        if let Some(room) = percentage(ui, "text-room", tl!("Spacing in the interface"), text.room, InterfaceText::ROOMS) {
            text.room = room;
        }
        self.app.interface_text = text.clamped();
        ui.add_space(6.0);
        let [r, g, b, a] = craft::ui::runtime::env::Env::of(ui).tokens.color.surface.canvas.0;
        let ground = Color32::from_rgba_unmultiplied(r, g, b, a);
        egui::Frame::new().fill(ground).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Text::new(tl!("How it looks")).role(TypeRole::Label).show(ui);
            Text::new(tl!("The old man and the sea")).role(TypeRole::Heading).show(ui);
            Text::new(tl!("A page of a good book is worth reading twice. 0123456789")).show(ui);
        });
        changed
    }

    /// Settings ▸ Appearance ▸ Columns: which button stands where and in which order, the side each panel opens on, and the
    /// columns' widths, over a picture of the window.
    pub(super) fn columns_page(&mut self, ui: &mut Ui) {
        let mut arrangement = self.app.columns.arrangement.clone();
        arrangement_picture(ui, &arrangement);
        ui.add_space(8.0);
        let places =
            [(Some(Bar::Left), tl!("Left column")), (Some(Bar::Top), tl!("Top bar")), (Some(Bar::Right), tl!("Right column")), (None, tl!("Hidden"))];
        let before = arrangement.clone();
        for (at, (bar, title)) in places.iter().enumerate() {
            Text::new((*title).to_owned()).role(TypeRole::BodyStrong).show(ui);
            let listed: Vec<Function> = match bar {
                Some(bar) => before.list(*bar).to_vec(),
                None => Function::all().filter(|function| before.bar_of(*function).is_none()).collect(),
            };
            if listed.is_empty() {
                Text::new(tl!("Nothing here.")).show(ui);
            }
            let last = listed.len().saturating_sub(1);
            for (row, function) in listed.into_iter().enumerate() {
                let name = function.label();
                ui.push_id(function.id(), |ui| {
                    ui.horizontal(|ui| {
                        Icon::new(IconSpec::svg(function.icon())).show(ui);
                        ui.allocate_ui_with_layout(vec2(170.0, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_width(170.0);
                            Text::new(name.clone()).show(ui);
                        });
                        let step = |ui: &mut Ui, icon: &'static str, label: &str, on: bool| {
                            let label = i18n::fmt(label, &[("name", &name)]);
                            IconButton::new(IconId::new(icon)).label(label).enabled(on).show(ui).clicked()
                        };
                        if bar.is_some() {
                            if step(ui, "chevrons-up", tl!("Move {name} earlier"), row > 0) {
                                arrangement.nudge(function, -1);
                            }
                            if step(ui, "chevrons-down", tl!("Move {name} later"), row < last) {
                                arrangement.nudge(function, 1);
                            }
                        }
                        // The page's tools stand in a column only.
                        let entries: Vec<Entry<usize>> = places
                            .iter()
                            .enumerate()
                            .filter(|(_, (bar, _))| function != Function::QuickTools || *bar != Some(Bar::Top))
                            .map(|(i, (_, title))| Entry::new(i, (*title).to_owned()))
                            .collect();
                        let mut place = at;
                        let label = i18n::fmt(tl!("Where {name} stands"), &[("name", &name)]);
                        Select::new(label, Bind::bound(&mut place), &entries).id_salt("place").show(ui);
                        if place != at
                            && let Some((to, _)) = places.get(place)
                        {
                            arrangement.place(function, *to, usize::MAX);
                        }
                        if let Function::Panel(panel) = function {
                            let mut right = before.side_of(panel) == Side::Right;
                            let sides = [Entry::new(false, tl!("Opens on the left")), Entry::new(true, tl!("Opens on the right"))];
                            let label = i18n::fmt(tl!("The side {name} opens on"), &[("name", &name)]);
                            let was = right;
                            Select::new(label, Bind::bound(&mut right), &sides).id_salt("side").show(ui);
                            if right != was {
                                arrangement.open_on(panel, if right { Side::Right } else { Side::Left });
                            }
                        }
                    });
                });
            }
            ui.add_space(8.0);
        }
        if arrangement != before {
            self.app.columns.arrange(arrangement);
        }
        Text::new(tl!("Width of the columns")).role(TypeRole::BodyStrong).show(ui);
        for (side, label, own) in [
            (Side::Left, tl!("Left column's width"), tl!("Let the left column choose its width")),
            (Side::Right, tl!("Right column's width"), tl!("Let the right column choose its width")),
        ] {
            let set = self.app.columns.set_widths()[usize::from(side == Side::Right)];
            let mut free = set.is_none();
            Checkbox::new(Bind::bound(&mut free)).label(own).id_salt(("free", label)).show(ui);
            if free != set.is_none() {
                self.app.columns.free_width(side, free);
            }
            if let Some(width) = set.filter(|_| !free) {
                let widths = crate::side_panels::WIDTHS;
                let mut value = f64::from(width);
                let range = f64::from(*widths.start())..=f64::from(*widths.end());
                SliderField::new(label.to_owned(), Bind::bound(&mut value), range).id_salt(("width", label)).step(10.0).typed_decimals(0).show(ui);
                self.app.columns.set_width(side, value as f32);
            }
        }
        ui.add_space(4.0);
        Text::new(tl!("What is hidden stays in the menus and in the search of commands. Reset puts everything back in its usual place.")).show(ui);
    }

    /// The Paper themes as small pages, a press on one making it the theme every document opens in, and buttons to the
    /// preview on the open book and to the templates.
    pub(super) fn paper_themes(&mut self, ui: &mut Ui) -> bool {
        let looks = crate::reading::looks(&self.draft.reading_profiles);
        let now = if self.draft.custom_reading_colors {
            None
        } else {
            crate::reading::id_of(&self.draft.reading_profiles, self.draft.reading_colors, self.draft.reading_text.as_ref())
        };
        let picked = crate::dialogs::paper_preview::cards(ui, &looks, now.as_deref().unwrap_or_default());
        ui.horizontal_wrapped(|ui| {
            for (label, command) in
                [(tl!("Preview on a page of the book…"), crate::menus::PREVIEW), (tl!("Paper templates…"), crate::menus::TEMPLATES)]
            {
                if Button::new(label).show(ui).clicks > 0 {
                    self.asked = Some(command);
                }
            }
        });
        let Some(id) = picked else { return false };
        self.set("appearance.reading.mode", PrefValue::Choice(id));
        true
    }

    /// The typeface of notes, and a sample of a note in the look chosen.
    pub(super) fn note_look(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let own = tl!("The interface's typeface");
        if let Some(face) = typeface_select(ui, "note-face", tl!("Typeface of notes"), own, self.draft.notes.face) {
            self.draft.notes.face = face;
            changed = true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut style = self.draft.notes;
            style.face = style.face.ready(ui.ctx());
            let page = self.app.active_look().map(|look| {
                let (paper, words, heading) = crate::dialogs::paper_preview::inks(&look);
                [paper, words, heading]
            });
            crate::notes::panel::sample(ui, &style, page);
            if Button::new(tl!("Colours, type and page…")).show(ui).clicks > 0 {
                self.asked = Some(crate::menus::NOTES_LOOK);
            }
        }
        changed
    }

    /// Where new notes are kept: beside the library, or in a folder the person chose.
    pub(super) fn note_folder(&mut self, ui: &mut Ui) -> bool {
        let folder = self.app.notes.folder.as_ref().map(|f| f.to_string_lossy().into_owned());
        match &folder {
            Some(folder) => Text::new(i18n::fmt(tl!("New notes go to {folder}"), &[("folder", folder)])).show(ui),
            None => Text::new(tl!("New notes go to the _Notes folder inside the library.")).show(ui),
        };
        ui.horizontal_wrapped(|ui| {
            if Button::new(tl!("Choose the notes folder…")).id_salt("notes-folder").show(ui).clicks > 0 {
                self.app.choose_notes_folder();
            }
            if folder.is_some() && Button::new(tl!("Use the usual folder")).id_salt("notes-folder-usual").show(ui).clicks > 0 {
                _ = self.app.set_notes_folder(None);
            }
        });
        Text::new(tl!("Choose a folder inside your Obsidian vault to have the notes in Obsidian too. Notes already written stay where they are."))
            .show(ui);
        false
    }
}

/// A picture of the window with the buttons of `arrangement` in their places.
fn arrangement_picture(ui: &mut Ui, arrangement: &Arrangement) {
    let width = ui.available_width().min(560.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 210.0), Sense::hover());
    let env = craft::ui::runtime::env::Env::of(ui);
    let c = &env.tokens.color;
    let tone = |[r, g, b, a]: [u8; 4]| Color32::from_rgba_unmultiplied(r, g, b, a);
    let (ground, bar) = (tone(c.surface.canvas.0), tone(c.surface.raised.0));
    let line = Stroke::new(1.0, tone(c.text.muted.0).gamma_multiply(0.25));
    ui.painter().rect(rect, 8.0, ground, line, StrokeKind::Inside);
    let top = Rect::from_min_size(rect.min, vec2(width, 30.0)).shrink(1.0);
    ui.painter().rect_filled(top, CornerRadius { nw: 7, ne: 7, sw: 0, se: 0 }, bar);
    let rail = |left: bool| {
        let x = if left { rect.left() + 1.0 } else { rect.right() - 27.0 };
        Rect::from_min_max(pos2(x, top.bottom()), pos2(x + 26.0, rect.bottom() - 1.0))
    };
    let mut page = Rect::from_min_max(pos2(rect.left() + 8.0, top.bottom()), rect.max - vec2(8.0, 1.0));
    let icon = |ui: &mut Ui, at: egui::Pos2, function: Function| {
        let rect = Rect::from_center_size(at, vec2(16.0, 16.0));
        // A child of its own, which leaves the page's cursor below the picture.
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("picture", function.id())).max_rect(rect));
        Icon::new(IconSpec::svg(function.icon())).show(&mut child);
    };
    for (bar_side, left) in [(Bar::Left, true), (Bar::Right, false)] {
        let functions = arrangement.list(bar_side);
        if functions.is_empty() {
            continue;
        }
        let rail = rail(left);
        ui.painter().rect_filled(rail, 0.0, bar);
        if left {
            page.min.x = rail.right() + 8.0;
        } else {
            page.max.x = rail.left() - 8.0;
        }
        let step = 21.0_f32.min((rail.height() - 6.0) / functions.len() as f32);
        for (i, function) in functions.iter().enumerate() {
            icon(ui, pos2(rail.center().x, rail.top() + 14.0 + i as f32 * step), *function);
        }
    }
    let tops = arrangement.list(Bar::Top);
    let step = 24.0_f32.min((width - 60.0) / tops.len().max(1) as f32);
    for (i, function) in tops.iter().rev().enumerate() {
        icon(ui, pos2(top.right() - 16.0 - i as f32 * step, top.center().y), *function);
    }
    let sheet = Rect::from_center_size(page.center() + vec2(0.0, 10.0), vec2((page.width() * 0.5).min(120.0), page.height() - 12.0));
    ui.painter().rect_filled(sheet.with_max_y(rect.bottom() - 1.0), 2.0, Color32::from_gray(236));
    ui.painter().text(
        sheet.center_top() + vec2(0.0, 24.0),
        Align2::CENTER_CENTER,
        "Aa",
        FontId::new(18.0, FontFamily::Proportional),
        Color32::from_gray(50),
    );
}
