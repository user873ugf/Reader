//! The place and the size of a note's blocks as the person sets them: edges that are dragged, and the rows of a block's menu.

use std::collections::BTreeSet;

use craft::behavior::IconId;
use craft::ui::contract::{Props as _, Show as _};
use craft::ui::menu::{Menu, MenuItem};
use egui::{CornerRadius, CursorIcon, Pos2, Rect, Sense, Ui, pos2, vec2};

use super::blocks::{self, Kind};
use super::editor::{Ask, Editor};
use super::frame::{self, Frame};
use super::markdown::Edited;
use super::page::Page;
use super::panel::{Inks, editor_id};
use super::style::NoteAlign;

/// How far from an edge it can be taken.
const REACH: f32 = 5.0;

/// The names and icons of the alignments.
pub(super) const ALIGNS: [(&str, &str, NoteAlign); 4] = [
    ("align_left", "Align left", NoteAlign::Left),
    ("align_center", "Centre", NoteAlign::Center),
    ("align_right", "Align right", NoteAlign::Right),
    ("align_justify", "Justify", NoteAlign::Justify),
];

/// A block whose edge is being dragged.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sizing {
    pub part: usize,
    /// Its size as the drag began, points of the screen, and where the pointer was.
    from: egui::Vec2,
    press: Pos2,
    edge: Edge,
    /// What it stands as now.
    pub frame: Frame,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Left,
    Right,
    Bottom,
    Corner,
}

impl Editor<'_> {
    /// The blocks a change of block `index` is for: all that are chosen, when it is one of them.
    pub(super) fn meant(&self, index: usize) -> BTreeSet<usize> {
        let picked = &self.state.picked;
        if picked.contains(&index) { picked.clone() } else { BTreeSet::from([index]) }
    }

    /// The note is `text` now, with the same blocks as before: what plays in one of them goes on.
    pub(super) fn reframed(&mut self, text: String, picked: BTreeSet<usize>) -> Ask {
        if let Some((source, _)) = &mut self.embeds.open {
            let nth = blocks::parts(self.text).iter().position(|p| self.text[p.range.clone()] == **source);
            if let Some(part) = nth.and_then(|n| blocks::parts(&text).into_iter().nth(n)) {
                *source = text[part.range].to_owned();
            }
        }
        Ask::Blocks(Edited { text, anchor: 0, caret: 0 }, picked)
    }

    /// The rows that align block `index`, and the others chosen with it.
    pub(super) fn align_rows(&mut self, ui: &mut Ui, page: &Page, index: usize) -> Option<Ask> {
        let meant = self.meant(index);
        let kinds = |n: &usize| page.parts.get(*n).map(|p| frame::alignments(&p.part.kind)).unwrap_or_default();
        let now = frame::shared(self.text, &meant);
        let width = page.size().x / self.scale;
        let mut picked = None;
        for (icon, label, align) in ALIGNS {
            if meant.iter().any(|n| kinds(n).contains(&align))
                && MenuItem::new(tl!(label)).icon(IconId::new(icon)).selected(now == Some(align)).show(ui).ran
            {
                picked = Some(align);
            }
        }
        let text = frame::align(self.text, &meant, picked?, width)?;
        Some(self.reframed(text, meant))
    }

    /// The rows that give block `index` a share of the page's width, or its own size back.
    pub(super) fn size_rows(&mut self, ui: &mut Ui, page: &Page, index: usize) -> Option<Ask> {
        let part = page.parts.get(index).filter(|p| frame::sides(&p.part.kind).0)?;
        let (frame, meant) = (part.frame, self.meant(index));
        let width = page.size().x / self.scale;
        let mut picked = None;
        Menu::submenu_row(ui, tl!("Size"), |ui, _| {
            for share in [25.0, 50.0, 75.0, 100.0] {
                let wide = width * share / 100.0;
                let on = frame.width.is_some_and(|w| (w - wide).abs() < 1.0);
                let label = crate::i18n::fmt(tl!("{n}% of the page's width"), &[("n", &format!("{share:.0}"))]);
                if MenuItem::new(label).selected(on).show(ui).ran {
                    picked = Some((Some(wide), frame.height));
                }
            }
            if MenuItem::new(tl!("Its own size")).selected(frame.width.is_none() && frame.height.is_none()).show(ui).ran {
                picked = Some((None, None));
            }
        });
        let (wide, high) = picked?;
        let text = frame::resize(self.text, &meant, wide, high)?;
        Some(self.reframed(text, meant))
    }

    /// The edges of block `index`, which stands at `rect`: dragged, they make it narrower, wider, lower or higher.
    pub(super) fn edges(&mut self, ui: &mut Ui, page: &Page, index: usize, rect: Rect, inks: Inks) -> Option<Ask> {
        let part = page.parts.get(index)?;
        let (wide, tall) = frame::sides(&part.part.kind);
        let mine = self.state.sizing.filter(|s| s.part == index);
        if !wide || (mine.is_none() && !ui.rect_contains_pointer(rect.expand(REACH + 2.0))) || self.state.drag.is_some() {
            return None;
        }
        let room = page.size().x;
        let strips = [
            (Edge::Left, Rect::from_min_max(rect.left_top(), rect.left_bottom()).expand2(vec2(REACH, 0.0)), CursorIcon::ResizeHorizontal),
            (Edge::Right, Rect::from_min_max(rect.right_top(), rect.right_bottom()).expand2(vec2(REACH, 0.0)), CursorIcon::ResizeHorizontal),
            (Edge::Bottom, Rect::from_min_max(rect.left_bottom(), rect.right_bottom()).expand2(vec2(0.0, REACH)), CursorIcon::ResizeVertical),
            (Edge::Corner, Rect::from_center_size(rect.right_bottom(), vec2(16.0, 16.0)), CursorIcon::ResizeNwSe),
        ];
        for (edge, strip, cursor) in strips.into_iter().filter(|(edge, ..)| tall || !matches!(edge, Edge::Bottom | Edge::Corner)) {
            let response = ui.interact(strip, editor_id().with(("edge", index, edge as u8)), Sense::DRAG).on_hover_cursor(cursor);
            let held = mine.is_some_and(|s| s.edge == edge);
            let ink = if held || response.hovered() { inks.link } else { inks.faint.gamma_multiply(0.7) };
            let mark = match edge {
                Edge::Left | Edge::Right => {
                    let x = if edge == Edge::Left { rect.left() + 5.0 } else { rect.right() - 5.0 };
                    Rect::from_center_size(pos2(x, rect.center().y), vec2(4.0, (rect.height() * 0.4).clamp(12.0, 44.0)))
                }
                Edge::Bottom => Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 4.0), vec2((rect.width() * 0.2).clamp(12.0, 44.0), 4.0)),
                Edge::Corner => corner_mark(ui, rect, ink),
            };
            ui.painter().rect_filled(mark, CornerRadius::same(2), ink);
            if response.drag_started()
                && let Some(press) = ui.input(|i| i.pointer.press_origin())
            {
                self.state.sizing = Some(Sizing { part: index, from: rect.size(), press, edge, frame: part.frame });
            }
        }
        let sizing = self.state.sizing.as_mut().filter(|s| s.part == index)?;
        let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.any_down()));
        if let Some(at) = at {
            let moved = at - sizing.press;
            // One in the middle grows at both sides.
            let twice = if part.frame.align == Some(NoteAlign::Center) { 2.0 } else { 1.0 };
            let across = match sizing.edge {
                Edge::Left => -moved.x * twice,
                Edge::Right | Edge::Corner => moved.x * twice,
                Edge::Bottom => 0.0,
            };
            if sizing.edge != Edge::Bottom {
                let width = (sizing.from.x + across).clamp((frame::SMALLEST[0] * self.scale).min(room), room);
                let picture = matches!(part.part.kind, Kind::Embed(blocks::Embed::Picture(_)));
                // As wide as the page, and staying so as the page changes.
                sizing.frame.width = (picture || width < room - 1.5).then_some(width / self.scale);
            }
            if matches!(sizing.edge, Edge::Bottom | Edge::Corner) {
                sizing.frame.height = Some((sizing.from.y + moved.y).max(frame::SMALLEST[1] * self.scale) / self.scale);
            }
        }
        ui.ctx().set_cursor_icon(match sizing.edge {
            Edge::Left | Edge::Right => CursorIcon::ResizeHorizontal,
            Edge::Bottom => CursorIcon::ResizeVertical,
            Edge::Corner => CursorIcon::ResizeNwSe,
        });
        ui.ctx().request_repaint();
        if down {
            return None;
        }
        let new = self.state.sizing.take()?.frame;
        let text = frame::resize(self.text, &BTreeSet::from([index]), new.width, new.height)?;
        let picked = self.state.picked.clone();
        Some(self.reframed(text, picked))
    }
}

/// The two short lines at the lower right corner; they are drawn here, so what is left to fill is nothing.
fn corner_mark(ui: &Ui, rect: Rect, ink: egui::Color32) -> Rect {
    let c = rect.right_bottom() - vec2(3.0, 3.0);
    for n in [4.0, 8.0] {
        ui.painter().line_segment([c - vec2(n, 0.0), c - vec2(0.0, n)], egui::Stroke::new(1.3, ink));
    }
    Rect::NOTHING
}
