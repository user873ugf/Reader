//! A note divided into the sheets of its exported page: what goes on each, and the sheets drawn one under another on the
//! screen, with room between them where nothing is typed.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::NotesStyle;
use super::blocks::Kind;
use super::page::Page;
use super::panel::Inks;
use super::style::{PRINT, PageNumbers};

/// The room between two sheets on the screen.
const BETWEEN: f32 = 22.0;

/// Something that stays whole on a page: a row of words, a row of a table, a picture.
pub(super) struct Piece {
    pub top: f32,
    pub bottom: f32,
    /// Where it starts in the note (bytes).
    pub start: usize,
    /// The room above it, left out at the top of a page.
    pub lead: f32,
    /// A page may start with it.
    pub breaks: bool,
    /// A page must start with it.
    pub forced: bool,
    /// It is an empty line, which starts no page.
    pub blank: bool,
}

/// A page's stretches of the long sheet: from, to, and where the stretch goes on the page.
pub(super) type Cut = Vec<(f32, f32, f32)>;

/// The sheets a note is shown on, in points of the screen at the size they are shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Paper {
    pub size: egui::Vec2,
    /// The margins: top, right, bottom, left.
    pub margins: [f32; 4],
    /// The room the note's name takes at the top of the first sheet.
    pub down: f32,
}

impl Paper {
    /// The sheets of `style`, `scale` times their size.
    pub fn of(style: &NotesStyle, scale: f32) -> Self {
        let shown = |v: f32| v / PRINT * scale;
        Self { size: vec2(shown(style.page[0]), shown(style.page[1])), margins: style.page_margins.map(shown), down: 0.0 }
    }

    /// How much of a sheet's height its words take.
    pub fn tall(&self) -> f32 {
        (self.size.y - self.margins[0] - self.margins[2]).max(60.0)
    }

    /// From the top of a sheet to the top of the next.
    fn step(&self) -> f32 {
        self.margins[0] + self.tall() + self.margins[2] + BETWEEN
    }

    pub fn words(&self) -> f32 {
        (self.size.x - self.margins[1] - self.margins[3]).max(60.0)
    }

    /// Sheet `nth` of a note whose words start at `origin`.
    pub fn sheet(&self, origin: Pos2, nth: usize) -> Rect {
        let corner = origin - vec2(self.margins[3], self.down + self.margins[0]) + vec2(0.0, nth as f32 * self.step());
        Rect::from_min_size(corner, vec2(self.size.x, self.step() - BETWEEN))
    }

    /// What tells two apart when a note is laid out.
    pub fn key(&self) -> [u32; 4] {
        [self.tall(), self.step(), self.down, self.size.x].map(f32::to_bits)
    }
}

/// The pieces of `page`, whose top is at `down` on the sheet; one taller than `tallest` is cut.
pub(super) fn cut_up(page: &Page, tables: &HashMap<usize, Vec<f32>>, text: &str, citations: bool, (down, tallest): (f32, f32), out: &mut Vec<Piece>) {
    let mut above = out.last().map_or(0.0, |p| p.bottom);
    let (mut forced, mut held) = (false, !out.is_empty());
    let mut chars = page.galley.rows.iter();
    let mut at = 0usize;
    let bytes: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
    for (index, part) in page.parts.iter().enumerate() {
        // The rows of its lines, with the bytes they start at.
        let mut rows = Vec::new();
        for line in &page.lines[part.lines.clone()] {
            for placed in chars.by_ref().take(line.laid.rows.len()) {
                let start = bytes.get(at).copied().unwrap_or(text.len());
                at += placed.glyphs.len() + usize::from(placed.ends_with_newline);
                if line.bottom - line.top > 0.5 {
                    rows.push((placed.pos.y, start));
                }
            }
        }
        if !citations && part.cites {
            above = part.bottom + down;
            continue;
        }
        if part.part.kind == Kind::PageBreak {
            if forced {
                // One break right after another: the page between them has nothing on it.
                let top = part.top + down;
                out.push(Piece { top, bottom: top, start: part.part.range.start, lead: 0.0, breaks: true, forced: true, blank: false });
            }
            (forced, above) = (true, part.bottom + down);
            continue;
        }
        let first = part.part.range.start;
        let table = matches!(part.part.kind, Kind::Table) && !part.live;
        let tops: Vec<(f32, usize)> = if table {
            let head = part.gap.unwrap_or(part.top) + down;
            let tops = tables.get(&index).cloned().unwrap_or_default();
            let lines: Vec<usize> = text[part.part.range.clone()].match_indices('\n').map(|(at, _)| first + at + 1).collect();
            tops.iter().enumerate().map(|(n, y)| (y + head, if n == 0 { first } else { lines.get(n).copied().unwrap_or(first) })).collect()
        } else {
            rows.iter().map(|(y, start)| (y + down, *start)).collect()
        };
        let count = tops.len().max(1);
        let heading = matches!(part.part.kind, Kind::Heading(_));
        let (top, bottom) = (part.top + down, part.bottom + down);
        for n in 0..count {
            let from = if n == 0 { top } else { tops[n].0 };
            let to = tops.get(n + 1).map_or(bottom, |(y, _)| *y).max(from);
            // Two rows of a paragraph stay together at the foot of a page and at the head of the next; a heading stays with
            // what it is the heading of, and a table's first row with the second.
            let alone = n == 0 || if table { n > 1 } else { !heading && n > 1 && n + 1 < count };
            let mut piece = Piece {
                top: from,
                bottom: to,
                start: if n == 0 { first } else { tops[n].1 },
                lead: if n == 0 { (top - above).max(0.0) } else { 0.0 },
                breaks: alone && !(held && n == 0),
                forced: forced && n == 0,
                // The empty line being typed in goes on to the next page, as any other.
                blank: matches!(part.part.kind, Kind::Blank) && !part.live,
            };
            forced &= n != 0;
            while piece.bottom - piece.top > tallest {
                let rest = piece.top + tallest;
                let last = Piece { top: rest, bottom: piece.bottom, lead: 0.0, breaks: true, forced: false, ..piece };
                piece.bottom = rest;
                out.push(piece);
                piece = last;
            }
            out.push(piece);
        }
        above = bottom;
        held = heading || (held && matches!(part.part.kind, Kind::Blank));
    }
}

/// Puts `pieces` on pages `height` high: the first piece and the cuts of each.
pub(super) fn paged(pieces: &[Piece], height: f32) -> Vec<(usize, Cut)> {
    let mut pages: Vec<(usize, usize)> = Vec::new();
    let mut first = 0;
    let (mut n, mut y) = (0, 0.0);
    while n < pieces.len() {
        let piece = &pieces[n];
        let lead = if n == first { 0.0 } else { piece.lead };
        let needs = y + lead + piece.bottom - piece.top;
        if n > first && (piece.forced || (needs > height + 0.5 && !piece.blank)) {
            // The page ends before the last place it may.
            let end = if piece.forced { n } else { (first + 1..=n).rev().find(|k| pieces[*k].breaks).unwrap_or(n) };
            pages.push((first, end));
            // An empty line starts no page, not even after a page break; a second break after it does.
            let last = if piece.forced { pieces.len() } else { n + 1 };
            first = (end..last).find(|k| !pieces[*k].blank || (pieces[*k].forced && *k > end)).unwrap_or(n);
            (n, y) = (first, 0.0);
            continue;
        }
        y = needs;
        n += 1;
    }
    if first < pieces.len() || pages.is_empty() {
        pages.push((first, pieces.len()));
    }
    pages
        .into_iter()
        .map(|(first, end)| {
            let mut cut: Cut = Vec::new();
            let mut y = 0.0;
            for (nth, piece) in pieces[first..end].iter().enumerate() {
                y += if nth == 0 { 0.0 } else { piece.lead };
                let high = piece.bottom - piece.top;
                match cut.last_mut().filter(|last| (last.1 - piece.top).abs() < 0.05 && (last.2 + last.1 - last.0 - y).abs() < 0.05) {
                    Some(last) => last.1 = piece.bottom,
                    None => cut.push((piece.top, piece.bottom, y)),
                }
                y += high;
            }
            (first, cut)
        })
        .collect()
}

/// `page`, the page of `text`, with what is on each sheet moved to its place on the screen. `tables` has how far down each
/// row of a table is from the table's top.
pub(super) fn divide(mut page: Page, text: &str, tables: &HashMap<usize, Vec<f32>>, paper: &Paper) -> Page {
    let mut pieces = Vec::new();
    if paper.down > 0.0 {
        pieces.push(Piece { top: 0.0, bottom: paper.down, start: 0, lead: 0.0, breaks: true, forced: false, blank: false });
    }
    // A picture or a player too tall for a sheet has one to itself: it can't be cut.
    cut_up(&page, tables, text, true, (paper.down, f32::INFINITY), &mut pieces);
    let sheets = paged(&pieces, paper.tall());
    let (step, tall, down) = (paper.step(), paper.tall(), paper.down);
    // Where height `y` of the long page goes. What no sheet has (the empty lines at a sheet's end) stays at the end of the one
    // before.
    let place = |y: f32| {
        let y = y + down;
        let mut last = 0.0;
        for (nth, (_, cuts)) in sheets.iter().enumerate() {
            let top = nth as f32 * step;
            for (from, to, at) in cuts {
                if y < from - 0.05 {
                    return last - down;
                }
                if y < to - 0.05 {
                    return top + at + (y - from) - down;
                }
                last = top + (at + to - from).min(tall);
            }
        }
        last - down
    };
    let end = |y: f32| place(y - 0.1) + 0.1;
    let mut galley = (*page.galley).clone();
    let mut rows = galley.rows.iter_mut();
    for line in &mut page.lines {
        let (mut top, mut bottom) = (None, line.bottom);
        for row in rows.by_ref().take(line.laid.rows.len()) {
            let was = row.pos.y;
            row.pos.y = place(was);
            top = top.or(Some(line.top + row.pos.y - was));
            bottom = line.bottom + row.pos.y - was;
        }
        (line.top, line.bottom) = (top.unwrap_or_else(|| place(line.top)), bottom);
    }
    for (index, part) in page.parts.iter_mut().enumerate() {
        if let Some(gap) = part.gap {
            let moved = place(gap);
            if let Some(rows) = tables.get(&index).filter(|_| part.part.kind == Kind::Table) {
                page.apart.insert(index, rows.iter().map(|row| (place(gap + row) - moved - row).max(0.0)).collect());
            }
            part.gap = Some(moved);
        }
        (part.top, part.bottom) = (place(part.top), end(part.bottom));
    }
    page.starts = sheets.iter().map(|(first, _)| pieces.get(*first).map_or(0, |p| p.start)).collect();
    galley.rect.set_height((sheets.len().max(1) - 1) as f32 * step + tall - down);
    page.galley = Arc::new(galley);
    page
}

/// Covers what lies between the words of two sheets: their margins, the ground between them, the pages' numbers. A press
/// there reaches no words.
pub(super) fn between(ui: &Ui, paper: &Paper, sheets: usize, origin: Pos2, style: &NotesStyle, inks: Inks) {
    let clip = ui.clip_rect();
    let ground = inks.around(style);
    let seen = |nth: &usize| paper.sheet(origin, *nth).expand(BETWEEN).intersects(clip);
    for nth in (0..sheets).filter(seen) {
        let sheet = paper.sheet(origin, nth);
        if nth > 0 {
            let before = paper.sheet(origin, nth - 1);
            let foot = Rect::from_min_max(pos2(sheet.left(), before.bottom() - paper.margins[2]), before.max);
            let head = Rect::from_min_max(sheet.min, pos2(sheet.right(), sheet.top() + paper.margins[0]));
            let gap = Rect::from_min_max(foot.left_bottom(), head.right_top());
            let id = super::panel::editor_id().with(("between-sheets", nth));
            ui.interact(foot.union(head), id, Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Default);
            for (rect, ink) in [(foot, inks.paper), (gap, ground), (head, inks.paper)] {
                ui.painter().rect_filled(rect, CornerRadius::ZERO, ink);
            }
            edge(ui, before, style, inks);
        }
        edge(ui, sheet, style, inks);
    }
    // Over the margins, which are all covered by now.
    for nth in (0..sheets).filter(seen) {
        let sheet = paper.sheet(origin, nth);
        let size = (style.size * 0.8).max(7.0);
        let [top, right, bottom, _] = paper.margins;
        let low = sheet.bottom() - bottom * 0.45;
        let (at, align) = match style.numbers {
            PageNumbers::None => return,
            PageNumbers::BottomCenter => (pos2(sheet.center().x, low), Align2::CENTER_BOTTOM),
            PageNumbers::BottomRight => (pos2(sheet.right() - right, low), Align2::RIGHT_BOTTOM),
            PageNumbers::TopRight => (pos2(sheet.right() - right, sheet.top() + (top * 0.6).max(size)), Align2::RIGHT_BOTTOM),
        };
        ui.painter().text(at, align, (nth + 1).to_string(), egui::FontId::new(size, style.face.family(false, false)), inks.faint);
    }
}

/// The line around a sheet: the style's own, or a faint one where the ground has the sheet's colour.
fn edge(ui: &Ui, sheet: Rect, style: &NotesStyle, inks: Inks) {
    let ink = match (style.frame, style.frame_color) {
        (true, Some([r, g, b])) => Color32::from_rgb(r, g, b),
        (true, None) => inks.edge,
        (false, _) if inks.around(style) == inks.paper => inks.edge,
        (false, _) => return,
    };
    ui.painter().rect_stroke(sheet, CornerRadius::ZERO, Stroke::new(1.0, ink), StrokeKind::Outside);
}
