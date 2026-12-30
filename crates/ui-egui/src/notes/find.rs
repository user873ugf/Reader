//! Looking for words in the open note, with the bar the book is searched with.

use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;

use craft::behavior::overlay::Align;
use craft::text::find::{FindMatches, FindOptions, FindPattern};
use craft::text::ui::find::{FindBar, FindBarState};
use craft::ui::canvas_controls::TaskBar;
use egui::{CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, pos2};

use super::markdown;
use super::page::Page;
use super::panel::Inks;

/// The most matches listed, as a letter alone can be on every line.
const MOST: usize = 5000;

/// The find bar of the note: what is looked for, and where it was found.
#[derive(Default)]
pub(crate) struct NoteFind {
    pub query: String,
    options: FindOptions,
    /// In chars of the note, all of them on page 0: a note is searched as one.
    pub matches: FindMatches,
    bar: FindBarState,
    /// What the matches were worked out for.
    of: Option<u64>,
    /// The search alone they were worked out for.
    asked: Option<u64>,
    /// The current match is to be brought into sight.
    reveal: bool,
}

/// Where `pattern` is in what a reader sees of `text`, in chars of `text`: Markdown's marks are left out, so a word that is
/// partly bold is found whole.
fn found(text: &str, pattern: &FindPattern) -> Vec<Range<usize>> {
    let mut seen = String::with_capacity(text.len());
    // The char of the note each char of what is seen comes from: a pattern tells its places in chars.
    let mut from = Vec::with_capacity(text.len());
    let mut at = 0;
    let mut end = 0;
    let mut take = |piece: &str, shown: bool, at: &mut usize| {
        for c in piece.chars() {
            if shown {
                seen.push(c);
                from.push(*at);
            }
            *at += 1;
        }
    };
    for span in markdown::spans(text) {
        // What lies between the spans is the ends of the lines.
        take(text.get(end..span.range.start).unwrap_or_default(), true, &mut at);
        take(&text[span.range.clone()], !span.look.mark, &mut at);
        end = span.range.end;
    }
    take(text.get(end..).unwrap_or_default(), true, &mut at);
    let chars = |r: Range<usize>| Some(*from.get(r.start)?..*from.get(r.end.checked_sub(1)?)? + 1);
    pattern.find_all(&seen, MOST).into_iter().filter_map(chars).collect()
}

impl NoteFind {
    pub fn open(&mut self) {
        self.bar.open();
        self.reveal = !self.matches.is_empty();
    }

    /// Looks for `query`, from the bar or from outside.
    pub fn ask(&mut self, query: &str) {
        self.query = query.to_owned();
        self.bar.open();
    }

    /// Looks again when the note or what is looked for changed. `caret` is where the person was writing: the first match
    /// from there on is the current one.
    pub fn refresh(&mut self, text: &str, caret: Option<usize>) {
        let mut hasher = std::hash::DefaultHasher::new();
        self.query.hash(&mut hasher);
        format!("{:?}", self.options).hash(&mut hasher);
        let asked = hasher.finish();
        text.hash(&mut hasher);
        let key = hasher.finish() ^ asked.rotate_left(1);
        if self.of == Some(key) {
            return;
        }
        // The note changed under the same search: the match that was current stays so as far as it can.
        let kept = (self.asked == Some(asked)).then(|| self.matches.current()).flatten();
        (self.of, self.asked) = (Some(key), Some(asked));
        self.matches = FindMatches::new(0);
        let Ok(pattern) = FindPattern::compile(&self.query, &self.options) else { return };
        if pattern.is_empty() {
            return;
        }
        self.matches.set_page(0, found(text, &pattern));
        let after = |from: usize| self.matches.matches().iter().position(|m| m.range.start >= from);
        let current = kept.map(|n| n.min(self.matches.len().saturating_sub(1))).or_else(|| after(caret.unwrap_or(0))).unwrap_or(0);
        self.matches.pick(current);
        self.reveal |= kept.is_none();
    }

    /// The cells (row, column) of the table at the bytes `table` of `text` that have a match, and whether it is the current one.
    pub fn cells(&self, text: &str, table: &Range<usize>) -> Vec<((usize, usize), bool)> {
        let current = self.matches.current();
        let at = |nth: usize, range: &Range<usize>| {
            let start = markdown::byte_of(text, range.start);
            let before = table.contains(&start).then(|| text.get(table.start..start)).flatten()?;
            let line = before.matches('\n').count();
            let row = before.rsplit('\n').next().unwrap_or_default().trim_start();
            let row = row.strip_prefix('|').unwrap_or(row);
            let bars = row.matches('|').count() - row.matches("\\|").count();
            // The row under the first is the rule.
            Some(((if line == 0 { 0 } else { line - 1 }, bars), current == Some(nth)))
        };
        self.matches.matches().iter().enumerate().filter_map(|(nth, one)| at(nth, &one.range)).collect()
    }

    /// The bar, at the top of the note's `area`. Returns whether it was shut.
    pub fn bar(&mut self, ui: &mut Ui, area: Rect) -> bool {
        let shown = ui.push_id("note-find-bar", |ui| {
            TaskBar::at_edge(tl!("Find in this note"), Align::Start)
                .show(ui, area.shrink(6.0), |ui, _| FindBar::new(&mut self.query, &mut self.options, &mut self.matches).state(&mut self.bar).show(ui))
        });
        let Some(out) = shown.inner.inner else { return false };
        self.reveal |= out.stepped;
        out.closed
    }

    /// The matches in sight as fills behind the words of `page`, the current one stronger and framed; and brings the
    /// current one into sight when it changed.
    pub(super) fn paint(&mut self, ui: &Ui, page: &Page, text: &str, origin: Pos2, inks: Inks) {
        let clip = ui.clip_rect();
        let current = self.matches.current();
        for (nth, one) in self.matches.matches().iter().enumerate() {
            let now = current == Some(nth);
            let to_see = now && self.reveal;
            let rects = places(page, text, &one.range);
            if to_see && let Some(first) = rects.first() {
                ui.scroll_to_rect(first.translate(origin.to_vec2()).expand(24.0), Some(egui::Align::Center));
            }
            if table_at(page, text, &one.range) {
                // Its cells are tinted as they are drawn.
                continue;
            }
            for rect in rects {
                let rect = rect.translate(origin.to_vec2()).expand2(egui::vec2(1.0, 0.0));
                if !rect.intersects(clip) {
                    continue;
                }
                tint(ui, rect, now, inks);
            }
        }
        self.reveal = false;
    }
}

/// The ground of a match, stronger and framed for the current one.
pub(super) fn tint(ui: &Ui, rect: Rect, now: bool, inks: Inks) {
    ui.painter().add(Shape::rect_filled(rect, CornerRadius::same(2), inks.link.gamma_multiply(if now { 0.45 } else { 0.22 })));
    if now {
        ui.painter().rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.5, inks.link), StrokeKind::Outside);
    }
}

/// Whether char `range.start` is in a table drawn as a grid.
fn table_at(page: &Page, text: &str, range: &Range<usize>) -> bool {
    let at = markdown::byte_of(text, range.start);
    page.parts.iter().any(|p| p.part.kind == super::blocks::Kind::Table && p.gap.is_some() && !p.live && p.part.range.contains(&at))
}

/// Where the chars `range` of the note stand on its page: a piece of each row they are on, or the whole of a block that draws
/// itself, such as a table.
fn places(page: &Page, text: &str, range: &Range<usize>) -> Vec<Rect> {
    let at = markdown::byte_of(text, range.start);
    let on = page.parts.iter().find(|p| (p.part.range.start..p.part.range.end.max(p.part.range.start + 1)).contains(&at));
    if let Some(part) = on.filter(|p| p.gap.is_some() && !p.live) {
        let left = part.inset;
        return vec![Rect::from_min_max(pos2(left, part.top), pos2(left + part.width, part.bottom))];
    }
    let mut out = Vec::new();
    let mut first = 0;
    for row in &page.galley.rows {
        let count = row.char_count_excluding_newline().0;
        let (from, to) = (range.start.max(first), range.end.min(first + count));
        if from < to {
            let x = |at: usize| row.pos.x + row.x_offset((at - first).into());
            let (a, b) = (x(from), x(to));
            out.push(Rect::from_min_max(pos2(a.min(b), row.rect().top()), pos2(a.max(b), row.rect().bottom())));
        }
        first += row.char_count_including_newline().0;
        if first >= range.end {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str, query: &str) -> Vec<String> {
        let pattern = FindPattern::compile(query, &FindOptions::default()).expect("a pattern");
        let chars: Vec<char> = text.chars().collect();
        found(text, &pattern).into_iter().map(|r| chars[r].iter().collect()).collect()
    }

    /// A word is found as it is read, whatever marks stand among its letters, and marks alone are never found.
    #[test]
    fn words_are_found_as_they_are_read() {
        assert_eq!(all("Açúcar e har**bour**\n\n> Harbour", "harbour"), ["har**bour", "Harbour"]);
        assert!(all("A <span style=\"color:#ff0000\">red</span> word", "span").is_empty());
        assert_eq!(all("```rust\nlet a = 1;\n```", "let a"), ["let a"]);
    }

    /// A match in a table is of one of its cells.
    #[test]
    fn a_match_in_a_table_is_in_its_cell() {
        let text = "Ada\n\n| Name | Role |\n| --- | --- |\n| Bruno | with Ada |";
        let mut find = NoteFind::default();
        find.ask("ada");
        find.refresh(text, None);
        assert_eq!(find.cells(text, &(5..text.len())), [((1, 1), false)]);
    }

    /// Typing in the note keeps the match the person was at.
    #[test]
    fn the_current_match_stays_as_the_note_is_written() {
        let mut find = NoteFind::default();
        find.ask("one");
        find.refresh("one two one two one", Some(5));
        assert_eq!(find.matches.current(), Some(1), "the first from the caret on");
        find.refresh("one two one two one, more", Some(0));
        assert_eq!((find.matches.current(), find.matches.len()), (Some(1), 3));
    }
}
