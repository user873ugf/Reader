//! Whole blocks chosen in the margin of a note: a press beside a block, or a rectangle drawn over several, chooses them, and
//! the keys then copy, cut, repeat, move or delete them all.

use std::collections::BTreeSet;
use std::hash::{Hash as _, Hasher as _};

use egui::{Color32, CornerRadius, Event, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::blocks;
use super::editor::{Ask, Editor, State, keep_focus};
use super::markdown;
use super::page::Page;
use super::panel::{editor_id, select};

/// What has the keys while blocks are chosen.
pub(super) fn picked_id() -> egui::Id {
    egui::Id::unique("myapp.notes.picked-blocks")
}

fn mark_of(text: &str) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl State {
    /// Chooses the blocks `picked` of `text`.
    pub(super) fn pick(&mut self, picked: BTreeSet<usize>, text: &str) {
        self.picked = picked;
        self.picked_in = mark_of(text);
    }
}

impl Editor<'_> {
    /// The keys while blocks are chosen.
    pub(super) fn block_keys(&mut self, ui: &Ui) -> Option<Ask> {
        if !self.state.picked.is_empty() && self.state.picked_in != mark_of(self.text) {
            self.state.picked.clear();
        }
        let ctx = ui.ctx();
        if self.state.picked.is_empty() || !ctx.memory(|m| m.has_focus(picked_id())) {
            return None;
        }
        let picked = self.state.picked.clone();
        let (first, last) = (*picked.first()?, *picked.last()?);
        let count = blocks::parts(self.text).len();
        let pressed = |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        let mut taken = [false; 2];
        ctx.input_mut(|i| {
            i.events.retain(|event| match event {
                Event::Copy => {
                    taken[0] = true;
                    false
                }
                Event::Cut => {
                    taken = [true; 2];
                    false
                }
                _ => true,
            });
        });
        if taken[0] {
            ctx.copy_text(blocks::text_of(self.text, &picked));
        }
        if taken[1] || pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
            self.state.picked.clear();
            return blocks::deleted_all(self.text, &picked).map(Ask::Edit);
        }
        if pressed(Modifiers::COMMAND, Key::D) {
            return blocks::duplicated_all(self.text, &picked).map(|(edit, now)| Ask::Blocks(edit, now));
        }
        if pressed(Modifiers::COMMAND, Key::A) {
            self.state.pick((0..count).collect(), self.text);
            return None;
        }
        if pressed(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowUp) {
            return blocks::moved_all(self.text, &picked, first.checked_sub(1)?).map(|(edit, now)| Ask::Blocks(edit, now));
        }
        if pressed(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowDown) {
            return blocks::moved_all(self.text, &picked, (last + 2).min(count)).map(|(edit, now)| Ask::Blocks(edit, now));
        }
        for (key, next) in [(Key::ArrowUp, first.saturating_sub(1)), (Key::ArrowDown, (last + 1).min(count.saturating_sub(1)))] {
            if pressed(Modifiers::SHIFT, key) {
                self.state.picked.insert(next);
            } else if pressed(Modifiers::NONE, key) {
                self.state.picked = BTreeSet::from([next]);
            }
        }
        if pressed(Modifiers::NONE, Key::Escape) {
            self.state.picked.clear();
            ctx.memory_mut(|m| m.surrender_focus(picked_id()));
        } else if pressed(Modifiers::NONE, Key::Enter) {
            self.state.picked.clear();
            let end = blocks::parts(self.text).get(last).map_or(self.text.len(), |p| p.range.end);
            let end = markdown::char_of(self.text, end);
            select(ctx, end, end);
        }
        None
    }

    /// What the menu of a block does to all the blocks chosen: repeats (0), moves up (1) or down (2), or deletes them.
    pub(super) fn of_all(&self, what: u8) -> Option<Ask> {
        let picked = &self.state.picked;
        match what {
            0 => blocks::duplicated_all(self.text, picked),
            1 => blocks::moved_all(self.text, picked, picked.first()?.checked_sub(1)?),
            2 => blocks::moved_all(self.text, picked, (picked.last()? + 2).min(blocks::parts(self.text).len())),
            _ => return blocks::deleted_all(self.text, picked).map(Ask::Edit),
        }
        .map(|(edit, now)| Ask::Blocks(edit, now))
    }

    /// The room beside the words, where a press or a drag chooses blocks.
    pub(super) fn margins(&mut self, ui: &mut Ui, page: &Page, origin: Pos2, width: f32) {
        let clip = ui.clip_rect();
        let full = ui.available_rect_before_wrap();
        let bottom = clip.bottom().max(origin.y + page.size().y);
        let left = Rect::from_min_max(pos2(full.left(), origin.y), pos2(origin.x - 3.0, bottom));
        let right = Rect::from_min_max(pos2(origin.x + width + 3.0, origin.y), pos2(full.right(), bottom));
        let sides = [(left, "margin-left"), (right, "margin-right")].map(|(rect, id)| {
            let response = ui.interact(rect, editor_id().with(id), Sense::click_and_drag());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Pane, true, tl!("Margin: drag to choose blocks")));
            response
        });
        let more = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        for side in &sides {
            if side.drag_started()
                && let Some(at) = ui.input(|i| i.pointer.press_origin())
            {
                let kept = if more { self.state.picked.clone() } else { BTreeSet::new() };
                self.state.marquee = Some((at - origin, kept));
            }
            if side.clicked()
                && let Some(at) = side.interact_pointer_pos()
            {
                let y = at.y - origin.y;
                let on = page.parts.iter().position(|p| (p.top..=p.bottom).contains(&y));
                let mut picked = if more { self.state.picked.clone() } else { BTreeSet::new() };
                // A press while blocks are chosen lets them go.
                if let Some(on) = on.filter(|_| more || self.state.picked.is_empty())
                    && !picked.remove(&on)
                {
                    picked.insert(on);
                }
                self.choose(ui, picked);
            }
        }
        let Some((from, kept)) = self.state.marquee.clone() else { return };
        let Some(at) = ui.input(|i| i.pointer.latest_pos().filter(|_| i.pointer.any_down())) else {
            self.state.marquee = None;
            return;
        };
        let (top, bottom) = (from.y.min(at.y - origin.y), from.y.max(at.y - origin.y));
        let touched = page.parts.iter().enumerate().filter(|(_, p)| p.top < bottom && p.bottom > top).map(|(n, _)| n);
        self.choose(ui, touched.chain(kept).collect());
        // The note scrolls while the drag is at its edge.
        let past = (at.y - (clip.bottom() - 24.0)).max(0.0) - ((clip.top() + 24.0) - at.y).max(0.0);
        if past != 0.0 {
            ui.scroll_with_delta(vec2(0.0, -past.clamp(-24.0, 24.0) * 0.6));
        }
        ui.ctx().request_repaint();
    }

    /// Chooses the blocks `picked`, and gives them the keys.
    pub(super) fn choose(&mut self, ui: &Ui, picked: BTreeSet<usize>) {
        if picked.is_empty() {
            ui.memory_mut(|m| m.surrender_focus(picked_id()));
        } else {
            ui.memory_mut(|m| m.request_focus(picked_id()));
        }
        self.state.pick(picked, self.text);
    }

    /// The colour over the blocks chosen, and the rectangle being drawn.
    pub(super) fn tint_picked(&mut self, ui: &mut Ui, page: &Page, origin: Pos2, width: f32, chosen: Color32) {
        if self.reading {
            return;
        }
        let rect_of = |n: &usize| {
            let part = page.parts.get(*n)?;
            let (first, last) = (page.lines.get(part.lines.start)?, page.lines.get(part.lines.end.checked_sub(1)?)?);
            // The room a heading keeps above it is no part of the colour, so the words stand in its middle.
            let top = part.top.max(first.top - (part.bottom - last.bottom).max(0.0));
            Some(Rect::from_min_max(origin + vec2(-6.0, top), origin + vec2(width + 6.0, part.bottom.max(part.top + 4.0))))
        };
        if let Some(first) = self.state.picked.first().and_then(rect_of) {
            // The one thing that has the keys for all of them, and says how many there are.
            let had = ui.memory(|m| m.has_focus(picked_id()));
            let held = ui.interact(first.shrink(4.0), picked_id(), Sense::focusable_noninteractive());
            let count = self.state.picked.len().to_string();
            held.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, crate::i18n::fmt(tl!("{n} blocks chosen"), &[("n", &count)])));
            keep_focus(ui, picked_id(), had);
            if had {
                let filter = egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true };
                ui.memory_mut(|m| m.set_focus_lock_filter(picked_id(), filter));
            } else if ui.is_enabled() && ui.memory(|m| m.has_focus(editor_id())) {
                if ui.input(|i| i.pointer.secondary_down() || i.pointer.secondary_clicked()) {
                    // A right-click asks for the menu of what is chosen: the words, which it was on, give the keys back.
                    ui.memory_mut(|m| m.request_focus(picked_id()));
                } else {
                    // The caret is back in the words.
                    self.state.picked.clear();
                }
            }
        }
        for rect in self.state.picked.iter().filter_map(rect_of).filter(|r| r.intersects(ui.clip_rect())) {
            ui.painter().rect_filled(rect, CornerRadius::same(6), chosen);
        }
        if let Some((from, _)) = self.state.marquee
            && let Some(at) = ui.input(|i| i.pointer.latest_pos())
        {
            let rect = Rect::from_two_pos(origin + from, at);
            ui.painter().rect(rect, CornerRadius::same(3), chosen.gamma_multiply(0.45), Stroke::new(1.0, chosen), StrokeKind::Inside);
        }
    }
}
