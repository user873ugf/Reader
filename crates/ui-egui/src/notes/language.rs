//! The language of a block of code: its name over the code, and the card that chooses another.

use egui::{Align2, CornerRadius, FontId, Key, Modifiers, Rect, Sense, Ui, pos2, vec2};

use super::blocks;
use super::code;
use super::editor::{Ask, Editor, keep_focus, over_text};
use super::page::PartAt;
use super::panel::{Inks, editor_id};

/// The card that asks for the language of a block of code.
pub(super) struct LanguageCard {
    pub part: usize,
    typed: String,
    /// The row the arrows are on.
    row: usize,
    fresh: bool,
}

impl LanguageCard {
    pub fn of(part: usize) -> Self {
        Self { part, typed: String::new(), row: 0, fresh: true }
    }
}

/// The field a language is looked for in.
pub(super) fn language_field() -> egui::Id {
    egui::Id::unique("myapp.notes.language-field")
}

impl Editor<'_> {
    /// The name of the language over the code at `rect`: a button, while writing, that opens the card of languages.
    pub(super) fn language_name(&mut self, ui: &mut Ui, part: &PartAt, index: usize, rect: Rect, inks: Inks) {
        let shown = match part.language {
            Some(("Plain Text", _)) | None => tl!("Plain text").to_owned(),
            Some((name, _)) => name.to_owned(),
        };
        let writing = !self.reading && self.printing.is_none();
        let font = FontId::proportional((self.style.size * 0.78).max(8.0));
        let painted = if writing { format!("{shown}  ▾") } else { shown.clone() };
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(painted, font, inks.faint));
        let at = Align2::RIGHT_TOP.anchor_size(rect.right_top() + vec2(-8.0, 5.0), galley.size());
        if !writing {
            ui.painter().galley(at.min, galley, inks.faint);
            return;
        }
        let button = ui.interact(at.expand2(vec2(5.0, 2.0)), editor_id().with(("language", index)), over_text());
        let label = crate::i18n::fmt(tl!("Language of the code: {name}"), &[("name", &shown)]);
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let lit = button.hovered() || button.has_focus();
        if lit {
            ui.painter().rect_filled(button.rect, CornerRadius::same(4), inks.hover);
        }
        ui.painter().galley_with_override_text_color(at.min, galley, if lit { inks.text } else { inks.faint });
        if button.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label).clicked() {
            self.state.language = Some(LanguageCard::of(index));
        }
        if self.state.language.as_ref().is_some_and(|card| card.part == index) {
            self.state.language_at = Some(at);
        }
    }

    /// The card of languages, under the name of the block it is for.
    pub(super) fn language_card(&mut self, ui: &mut Ui, inks: Inks) -> Option<Ask> {
        let card = self.state.language.as_mut()?;
        let under = self.state.language_at?;
        let ctx = ui.ctx().clone();
        let source = blocks::parts(self.text).get(card.part).map(|p| p.range.clone())?;
        let fresh = std::mem::take(&mut card.fresh);
        let had = ctx.memory(|m| m.has_focus(language_field()));
        let (enter, escape, step) = ctx.input_mut(|i| {
            let mut pressed = |key| had && i.consume_key(Modifiers::NONE, key);
            let step = i32::from(pressed(Key::ArrowDown)) - i32::from(pressed(Key::ArrowUp));
            (pressed(Key::Enter), pressed(Key::Escape), step)
        });
        let asked = card.typed.trim().to_lowercase();
        let by_name = |name: &&&str| {
            let name = name.to_lowercase();
            name.contains(&asked) || code::named(&asked).is_some_and(|n| n.to_lowercase() == name)
        };
        let mut rows: Vec<Option<&str>> = code::languages().iter().filter(by_name).map(|name| Some(*name)).collect();
        // What starts with the letters typed comes first.
        rows.sort_by_key(|name| !name.unwrap_or_default().to_lowercase().starts_with(&asked));
        if asked.is_empty() {
            rows.insert(0, None);
        }
        let count = rows.len();
        if step != 0 && count > 0 {
            card.row = (card.row.min(count - 1) as i32 + step).rem_euclid(count as i32) as usize;
        }
        let on = card.row.min(count.saturating_sub(1));
        let mut picked = enter.then(|| rows.get(on).copied()).flatten();
        let mut shut = escape;
        let hint = tl!("Find a language");
        let shown = egui::Area::new(egui::Id::unique("myapp.notes.language-card"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(under.right() - 232.0, under.bottom() + 6.0))
            .constrain_to(ctx.content_rect())
            .show(&ctx, |ui| {
                inks.sheet(ui).show(ui, |ui| {
                    ui.set_width(220.0);
                    let field = egui::TextEdit::singleline(&mut card.typed).id(language_field()).hint_text(hint).desired_width(f32::INFINITY);
                    let field = ui.add(field);
                    if field.changed() {
                        card.row = 0;
                    }
                    ui.ctx().accesskit_node_builder(field.id, |node| node.set_label(hint));
                    egui::ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (nth, name) in rows.iter().enumerate() {
                            let label = name.unwrap_or(tl!("Detect automatically"));
                            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItem, true, nth == on, label));
                            if nth == on || response.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(5), inks.hover);
                            }
                            if nth == on && step != 0 {
                                response.scroll_to_me(None);
                            }
                            let ink = if name.is_none() { inks.link } else { inks.text };
                            ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.0), ink);
                            if response.clicked() {
                                picked = Some(*name);
                            }
                        }
                        if rows.is_empty() {
                            ui.label(egui::RichText::new(tl!("No language of that name.")).color(inks.faint).size(12.0));
                        }
                    });
                });
            });
        keep_focus(ui, language_field(), had);
        if fresh {
            ctx.memory_mut(|m| m.request_focus(language_field()));
            ctx.request_repaint();
        } else if shown.response.clicked_elsewhere() {
            shut = true;
        }
        if shut || picked.is_some() {
            (self.state.language, self.state.language_at) = (None, None);
        }
        let name = picked?;
        let mut text = self.text.clone();
        let new = blocks::in_language(&text[source.clone()], name.map(code::written).as_deref())?;
        text.replace_range(source, &new);
        Some(Ask::Text(text))
    }
}
