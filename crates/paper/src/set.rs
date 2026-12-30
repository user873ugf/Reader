//! Restyles a page's text where it stands: every line keeps its words and its place among the others.

use crate::face::MONO;
use crate::place::{Node, PageMap, flow};
use crate::read::{Line, Paragraph, Piece, Run};
use crate::{
    Align, Block, Border, Case, Content, Faces, Fit, HeaderText, Look, NumberPlace, NumberStyle, PaperText, Reason, Rect, Role, Sheet, union,
};

/// The narrowest a margin gets on a page that keeps its size.
const LEAST_MARGIN: f32 = 18.0;
/// The least room between words, as a share of the size.
const LEAST_SPACE: f32 = 0.17;
/// The size of small capitals beside capitals.
const SMALL: f32 = 0.8;

/// A stretch of text in its new place.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub text: String,
    pub x: f32,
    pub baseline: f32,
    pub size: f32,
    /// The face it is set in, among [`Faces::list`].
    pub face: usize,
    /// Its own colour; the paper's text colour without one.
    pub color: Option<[u8; 3]>,
    /// Its box in the new place, and those the page draws it in.
    pub to: Rect,
    pub from: Vec<Rect>,
    /// A space follows it on its line, up to where the next word starts.
    pub space: Option<f32>,
    /// Room added after each letter in points, and how wide its letters are drawn, 1 as the typeface has them.
    pub letter: f32,
    pub stretch: f32,
}

/// A stretch of the page shown as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kept {
    /// Where the page draws it, and where it goes.
    pub from: Rect,
    pub to: Rect,
    /// It holds a picture, whose colours stay.
    pub picture: bool,
}

/// A colour behind a part, or a line along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub rect: Rect,
    /// `None` for the paper's text colour.
    pub color: Option<[u8; 3]>,
    /// Drawn along its edges only, this wide.
    pub line: Option<f32>,
}

/// A page restyled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetPage {
    pub size: [f32; 2],
    pub words: Vec<Placed>,
    pub originals: Vec<Kept>,
    /// Drawn under the text, in order.
    pub shapes: Vec<Shape>,
    /// The share of the size asked for that the text has, on a page that keeps its size.
    pub limited: Option<f32>,
    /// Where each of the sheet's blocks went, by its index; hidden ones are missing.
    pub blocks: Vec<(usize, Rect)>,
    pub map: PageMap,
}

/// Where a page is in its book, for its header and its number.
#[derive(Clone, Copy, Debug, Default)]
pub struct Setting<'a> {
    /// The page, from 0, and how many there are.
    pub page: usize,
    pub pages: usize,
    pub title: &'a str,
    pub chapter: &'a str,
}

/// The type a part is set in.
#[derive(Clone)]
struct Type<'a> {
    family: &'a str,
    weight: u16,
    italic: bool,
    underline: bool,
    case: Case,
    /// Room between letters and words, as shares of the size.
    letter: f32,
    word: f32,
    color: Option<[u8; 3]>,
    /// The size, as a share of the one the book has.
    scale: f32,
}

/// A stretch of a word measured.
struct Part<'a> {
    piece: &'a Piece,
    text: String,
    face: usize,
    size: f32,
    width: f32,
}

struct Measured<'a> {
    parts: Vec<Part<'a>>,
    width: f32,
    /// Room after each letter beside the type's own, as titles in spaced capitals have it.
    track: f32,
}

/// Where a run may stand.
#[derive(Clone, Copy)]
struct Room {
    from: f32,
    to: f32,
    /// How far right it may reach.
    end: f32,
    align: Align,
    baseline: f32,
    size: f32,
}

struct Setter<'a> {
    sheet: &'a Sheet,
    text: &'a PaperText,
    faces: &'a Faces,
    setting: Setting<'a>,
    /// Where the text stands in the book and here, and how much wider it is.
    book: Rect,
    here: Rect,
    across: f32,
    down: f32,
    out: SetPage,
}

/// Restyles `sheet` as `text` says. Characters no face draws are an error when they are most of its text.
pub fn set(sheet: &Sheet, text: &PaperText, faces: &Faces, setting: Setting<'_>) -> Result<SetPage, Reason> {
    let mut setter = Setter::new(sheet, text, faces, setting);
    setter.body();
    setter.margins();
    setter.finish();
    if setter.out.words.is_empty() && sheet.blocks.iter().any(|b| matches!(b.content, Content::Text(_)) && !b.role.in_margin()) {
        return Err(Reason::Script);
    }
    Ok(setter.out)
}

impl<'a> Setter<'a> {
    fn new(sheet: &'a Sheet, text: &'a PaperText, faces: &'a Faces, setting: Setting<'a>) -> Self {
        let [w, h] = sheet.size;
        let usual = sheet.book.frame;
        let body = sheet.blocks.iter().filter(|b| !b.role.in_margin()).map(|b| b.rect).reduce(union).unwrap_or(usual);
        let wide = body[2] - body[0] > (usual[2] - usual[0]) * 0.75;
        let [left, right] = if wide { [body[0], body[2]] } else { [usual[0].min(body[0]), usual[2].max(body[2])] };
        // The text starts under what stands in the margin, and ends over it.
        let margins = |above: bool| sheet.blocks.iter().filter(move |b| b.role.in_margin() && (b.rect[1] < h / 2.0) == above).map(|b| b.rect);
        let under = margins(true).map(|r| r[3]).fold(0.0, f32::max);
        let over = margins(false).map(|r| r[1]).fold(h, f32::min);
        let book = [left.max(0.0), usual[1].max(under).min(body[1]).max(0.0), right.min(w), usual[3].min(over).max(body[3]).min(h)];
        let mut setter =
            Setter { sheet, text, faces, setting, book, here: book, across: 1.0, down: 1.0, out: SetPage { size: [w, h], ..SetPage::default() } };
        let body = setter.type_of(&text.body, false, None);
        let sizes = text.scale / 100.0 * text.body.scale / 100.0;
        setter.across = sizes * setter.spread(&body);
        setter.down = sizes;
        let own = [book[1], w - book[2], h - book[3], book[0]];
        let [mut top, mut right, mut bottom, mut left] = text.margins.unwrap_or(own);
        if text.margins.is_some() && text.facing && setting.page % 2 == 1 {
            std::mem::swap(&mut left, &mut right);
        }
        // A margin holds what stands in it.
        for block in sheet.blocks.iter().filter(|b| b.role.in_margin() && !text.look(b.role).hidden) {
            let least = block.size * text.scale / 100.0 * text.look(block.role).scale / 100.0 * 2.2;
            let margin = if block.rect[1] < h / 2.0 { &mut top } else { &mut bottom };
            *margin = margin.max(least);
        }
        // Every page of a book has one size, whatever stands on it.
        let columns = (book[2] - book[0]).max(usual[2] - usual[0]);
        let mut width = if text.margins.is_some() { left + columns * setter.across + right } else { w + columns * (setter.across - 1.0) };
        if text.fit == Fit::Keep && text.page.is_none() && width > w {
            let spare = (left - LEAST_MARGIN).max(0.0) + (right - LEAST_MARGIN).max(0.0);
            let taken = ((width - w) / spare.max(0.01)).min(1.0);
            left -= (left - LEAST_MARGIN).max(0.0) * taken;
            right -= (right - LEAST_MARGIN).max(0.0) * taken;
            width -= spare * taken;
        }
        setter.here = [left, top, (width - right).max(left + 20.0), top + (book[3] - book[1]) * setter.down * text.leading / 100.0];
        setter.out.size = [width, setter.here[3] + bottom];
        setter
    }

    /// The type of a part, `mono` for text of programs; `own` is the look of the one paragraph.
    fn type_of(&self, look: &'a Look, code: bool, own: Option<&'a Look>) -> Type<'a> {
        let look = own.unwrap_or(look);
        let family = match (look.face.as_str(), code) {
            ("", true) if self.faces.has(MONO) => MONO,
            ("", _) => self.text.face.as_str(),
            (face, _) => face,
        };
        let weight = if look.weight > 0 { look.weight } else { self.text.weight };
        let (letter, word) = ((look.letter + self.text.letter) / 100.0, (look.word + self.text.word) / 100.0);
        let (italic, underline) = (look.italic || self.text.italic, look.underline);
        let mut set = Type { family, weight, italic, underline, case: look.case, letter, word, color: look.color, scale: 1.0 };
        set.scale = self.text.scale / 100.0 * look.scale / 100.0 * self.evened(&set);
        set
    }

    /// The width of `text` in one size of 1, without the room added between its letters and words.
    fn natural(&self, set: &Type<'_>, text: &str) -> f32 {
        let weight = if set.weight == 0 { 400 } else { set.weight };
        let Some(face) = self.faces.choose(set.family, weight, set.italic, text).and_then(|at| self.faces.list().get(at)) else { return 0.0 };
        face.width(text, 1.0)
    }

    /// The book's lines as shares: how wide each is in the type, to how wide the book has it.
    fn shares(&self, width: impl Fn(&str, f32) -> f32) -> f32 {
        let mut all: Vec<f32> = self
            .sheet
            .book
            .samples
            .iter()
            .filter_map(|(text, wide, size)| {
                let set = width(text, *size);
                (set > 0.0 && *wide > 0.0).then_some(set / wide)
            })
            .collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 2).copied().unwrap_or(1.0)
    }

    /// The share of the size at which the typeface runs as wide as the book's, so changing it moves no line's end.
    fn evened(&self, set: &Type<'_>) -> f32 {
        if set.family == MONO {
            return 1.0;
        }
        (1.0 / self.shares(|text, size| self.natural(set, text) * size)).clamp(0.72, 1.3)
    }

    /// How much wider lines get by the letters and the room asked for.
    fn spread(&self, set: &Type<'_>) -> f32 {
        if set.letter == 0.0 && set.word == 0.0 && set.case == Case::Book {
            return 1.0;
        }
        let even = self.evened(set);
        let wide = self.shares(|text, size| {
            let (letters, spaces) = (text.chars().count() as f32, text.chars().filter(|c| *c == ' ').count() as f32);
            let natural = cased(text, set.case).into_iter().map(|(text, scale)| self.natural(set, &text) * scale).sum::<f32>();
            size * even * (natural + letters * set.letter + spaces * set.word)
        });
        wide / self.shares(|text, size| self.natural(set, text) * size * even).max(0.01)
    }

    fn x(&self, x: f32) -> f32 {
        self.here[0] + (x - self.book[0]) * self.across
    }

    /// The words of a run in `set`; `None` when no face draws one of them.
    fn measure<'p>(&self, words: &'p [Vec<Piece>], set: &Type<'_>, size: f32) -> Option<Vec<Measured<'p>>> {
        let measure = |word: &'p Vec<Piece>| {
            let mut parts = Vec::new();
            for piece in word {
                // The page's own drawing of a symbol, as large as the text beside it.
                if piece.kept {
                    let width = piece.from.first().map_or(0.0, |r| r[2] - r[0]) * set.scale;
                    parts.push(Part { piece, text: piece.text.clone(), face: 0, size, width });
                    continue;
                }
                let family = if piece.mono && self.faces.has(MONO) { MONO } else { set.family };
                let own = if piece.bold { 700 } else { 400 };
                let weight = if set.weight == 0 { own } else { set.weight.max(if piece.bold && set.weight < 600 { 700 } else { 0 }) };
                // Emphasis in text that is itself in italics stands upright.
                let italic = set.italic != piece.italic;
                let size = size * piece.shift.map_or(1.0, |_| 0.65) * if piece.mono && set.family != MONO { 0.9 } else { 1.0 };
                for (text, scale) in cased(&piece.text, set.case) {
                    let face = self.faces.choose(family, weight, italic, &text)?;
                    let size = size * scale;
                    let width = self.faces.list().get(face)?.width(&text, size) + set.letter * size * text.chars().count() as f32;
                    parts.push(Part { piece, text, face, size, width });
                }
            }
            let width = parts.iter().map(|p| p.width).sum();
            Some(Measured { parts, width, track: 0.0 })
        };
        words.iter().map(measure).collect()
    }

    fn space(&self, set: &Type<'_>, size: f32) -> f32 {
        (self.natural(set, " ") + set.word + set.letter).max(LEAST_SPACE) * size
    }

    /// The size of a line in `set`, before its block is made to fit.
    fn size(line: &Line, set: &Type<'_>) -> f32 {
        line.size * set.scale
    }

    /// The runs of a line and where each may stand.
    fn rooms(&self, line: &Line, paragraph: &Paragraph, shift: f32, align: Align) -> Vec<(usize, Room)> {
        let edge = self.x(paragraph.column[1]);
        let last = line.runs.len().saturating_sub(1);
        line.runs
            .iter()
            .enumerate()
            .map(|(at, run)| {
                let (from, to) = (self.x(run.rect[0]) + shift, self.x(run.rect[2]));
                let next = line
                    .runs
                    .get(at + 1)
                    .map_or(edge.max(to), |r| self.x(r.rect[0]) - ((self.x(r.rect[0]) - to).max(0.0) * 0.6).min(line.size * 0.3));
                // The last cell of a line and the number a row of dots leads to end where they end.
                let ends = at > 0 && at == last && run.rect[2] > paragraph.column[1] - line.size * 0.6;
                let align = match align {
                    Align::Book if ends && !run.leader => Align::Right,
                    Align::Book if paragraph.centred => Align::Center,
                    _ if line.runs.len() > 1 => Align::Left,
                    align => align,
                };
                let before = at.checked_sub(1).and_then(|p| line.runs.get(p)).map_or(from, |r| self.x(r.rect[2]) + line.size * 0.3);
                let from = if align == Align::Right && at > 0 { before.min(from) } else { from };
                (at, Room { from, to: to.max(from + 1.0), end: next.max(from + 1.0), align, baseline: 0.0, size: line.size })
            })
            .collect()
    }

    /// The share of its size at which every line of a block fits its room.
    fn fits(&self, paragraph: &Paragraph, set: &Type<'_>, shift: f32, align: Align) -> f32 {
        let mut least = 1.0f32;
        for line in &paragraph.lines {
            let size = Self::size(line, set);
            for (at, room) in self.rooms(line, paragraph, shift, align) {
                let Some(run) = line.runs.get(at).filter(|r| !r.leader) else { continue };
                let Some(words) = self.measure(&run.words, set, size) else { continue };
                let width = words.iter().map(|w| w.width).sum::<f32>() + words.len().saturating_sub(1) as f32 * LEAST_SPACE * size;
                let end = if room.align == Align::Center { room.end + (room.from - self.x(paragraph.column[0])) } else { room.end };
                // Letters a little narrower than drawn don't show.
                least = least.min((end - room.from) / width.max(0.01) * 1.05);
            }
        }
        least.min(1.0)
    }

    /// Restyles everything between the margins.
    fn body(&mut self) {
        let sheet = self.sheet;
        let blocks: Vec<(usize, &Block)> = sheet.blocks.iter().enumerate().filter(|(_, b)| !b.role.in_margin()).collect();
        let mut nodes = Vec::new();
        let mut styles: Vec<Option<(Type<'a>, &'a Look)>> = Vec::new();
        for (nth, (_, block)) in blocks.iter().enumerate() {
            let own = block.look.as_ref();
            let look = own.unwrap_or_else(|| self.text.look(block.role));
            match &block.content {
                Content::Text(paragraph) => {
                    let mut set = self.type_of(look, block.role == Role::Code, own);
                    if block.role == Role::Code {
                        set.scale *= self.as_wide(paragraph, &set);
                    }
                    let shift = look.inset / 100.0 * block.size * set.scale;
                    set.scale *= self.fits(paragraph, &set, shift, look.align);
                    let size = block.size * set.scale;
                    let framed = if look.background.is_some() || look.border != Border::None { 0.5 } else { 0.0 };
                    let between = if block.role.is_heading() { 0.0 } else { self.text.paragraph / 100.0 };
                    let grown = self.text.scale / 100.0 * look.scale / 100.0;
                    let count = paragraph.lines.len();
                    for (at, line) in paragraph.lines.iter().enumerate() {
                        nodes.push(Node {
                            block: nth,
                            sides: [block.rect[0], block.rect[2]],
                            from: line.baseline,
                            to: line.baseline,
                            scale: grown,
                            pitch: sheet.book.leading * line.size / sheet.book.size,
                            line: self.text.leading / 100.0 * look.leading / 100.0,
                            before: if at == 0 { (look.before / 100.0 + between + framed) * size } else { 0.0 },
                            after: if at + 1 == count { (look.after / 100.0 + framed) * size } else { 0.0 },
                        });
                    }
                    styles.push(Some((set, look)));
                }
                Content::Original { .. } => {
                    let [x0, y0, x1, y1] = block.rect;
                    let scale = self.text.scale / 100.0;
                    let scale = self
                        .across
                        .clamp(scale.min(self.across), scale * if matches!(block.content, Content::Original { picture: true }) { 1.0 } else { 1.12 });
                    nodes.push(Node { block: nth, sides: [x0, x1], from: y0, to: y1, scale, pitch: 0.0, line: 1.0, before: 0.0, after: 0.0 });
                    styles.push(None);
                }
            }
        }
        let first = [self.book[1], self.here[1]];
        let leading = self.text.leading / 100.0;
        let at = flow(&nodes, sheet.size[0], self.down, first);
        self.draw_map(&nodes, &at, leading);
        let mut places = nodes.iter().zip(&at);
        for (nth, (index, block)) in blocks.iter().enumerate() {
            let style = styles.get(nth).and_then(Option::as_ref);
            match (&block.content, style) {
                (Content::Text(paragraph), Some((set, look))) => {
                    let baselines: Vec<f32> = places.by_ref().take(paragraph.lines.len()).map(|(_, y)| *y).collect();
                    let opens = block.role == Role::Body && nth.checked_sub(1).and_then(|p| blocks.get(p)).is_some_and(|(_, b)| b.role.is_heading());
                    if look.hidden {
                        continue;
                    }
                    if let Some(rect) = self.paragraph(block, paragraph, (set, look), &baselines, opens) {
                        self.out.blocks.push((*index, rect));
                    }
                }
                (Content::Original { picture }, _) => {
                    let Some((node, y)) = places.next() else { continue };
                    // What it draws can reach a little past the boxes of its text.
                    let from = [block.rect[0] - 1.5, block.rect[1], block.rect[2] + 1.5, block.rect[3]];
                    let (w, h) = ((from[2] - from[0]) * node.scale, (from[3] - from[1]) * node.scale);
                    let middle = (self.x(from[0]) + self.x(from[2])) / 2.0;
                    let x = if self.across > node.scale * 1.001 { middle - w / 2.0 } else { self.x(from[0]) };
                    let to = [x, *y, x + w, *y + h];
                    self.out.originals.push(Kept { from, to, picture: *picture });
                    self.out.blocks.push((*index, to));
                }
                _ => {}
            }
        }
    }

    /// The share of the size at which a block's own lines run as wide as the book has them.
    fn as_wide(&self, paragraph: &Paragraph, set: &Type<'_>) -> f32 {
        let (mut book, mut here) = (0.0, 0.0);
        for (line, run) in paragraph.lines.iter().flat_map(|l| l.runs.iter().map(move |r| (l, r))) {
            let text = run.words.iter().map(|w| w.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" ");
            book += run.rect[2] - run.rect[0];
            here += self.natural(set, &text) * line.size;
        }
        if here > 0.0 { (book / here).clamp(0.6, 1.3) } else { 1.0 }
    }

    /// Notes how places move, and how long the page is.
    fn draw_map(&mut self, nodes: &[Node], at: &[f32], leading: f32) {
        let (book, here) = (self.book, self.here);
        let mut down = vec![[book[1], here[1]]];
        let mut ends: Vec<[f32; 2]> = nodes.iter().zip(at).flat_map(|(n, y)| [[n.from, *y], [n.to, y + (n.to - n.from) * n.scale]]).collect();
        ends.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for pair in ends {
            if down.last().is_some_and(|last| pair[0] > last[0] + 0.3 && pair[1] >= last[1]) {
                down.push(pair);
            }
        }
        let last = down.last().copied().unwrap_or([book[1], here[1]]);
        // Under the last line, the room the letters take below it.
        let end = last[1] + (book[3] - last[0]).max(0.0) * self.down * leading;
        let lowest = nodes.iter().zip(at).map(|(n, y)| y + (n.to - n.from) * n.scale + if n.pitch > 0.0 { n.pitch * 0.25 * n.scale } else { 0.0 });
        let end = lowest.fold(end, f32::max);
        if end > here[3] || self.sheet.blocks.is_empty() {
            self.out.size[1] += end - here[3];
            self.here[3] = end;
        }
        if book[3] > last[0] + 0.3 {
            down.push([book[3], self.here[3].min(end).max(last[1])]);
        }
        let [w, h] = self.sheet.size;
        let mut across = vec![[book[0], here[0]], [book[2], self.x(book[2])]];
        across.insert(0, [0.0, 0.0]);
        across.push([w, self.out.size[0]]);
        down.insert(0, [0.0, 0.0]);
        down.push([h, self.out.size[1]]);
        self.out.map = PageMap { across, down };
    }

    /// Restyles a paragraph on `baselines`; its box.
    fn paragraph(&mut self, block: &Block, paragraph: &Paragraph, (set, look): (&Type<'a>, &Look), baselines: &[f32], opens: bool) -> Option<Rect> {
        let align = look.align.on(self.setting.page % 2 == 0);
        let size = block.size * set.scale;
        let shift = look.inset / 100.0 * size;
        if block.role == Role::Break
            && let Some(mark) = self.text.ornament.text()
        {
            return self.ornament(mark, block, set, *baselines.first()?);
        }
        let capital = if opens && self.text.drop_cap > 1 || paragraph.initial > 1 { self.drop_cap(paragraph, set, baselines) } else { None };
        let mut reach: Option<Rect> = None;
        let count = paragraph.lines.len();
        for (nth, (line, baseline)) in paragraph.lines.iter().zip(baselines).enumerate() {
            let size = Self::size(line, set);
            let mut inside = shift;
            if let Some((lines, width)) = capital
                && nth < lines
            {
                // The words beside the book's own large letter start after it already.
                let own = line.runs.first().map_or(0.0, |r| self.x(r.rect[0]) - self.x(line.rect[0]));
                inside += width - own;
            } else if let Some(indent) = self.text.indent.filter(|_| nth == 0 && paragraph.indented && align != Align::Center) {
                let edge = paragraph.lines.get(1).map_or(paragraph.column[0], |l| l.rect[0]);
                inside += self.x(edge) - self.x(line.rect[0]) + indent / 100.0 * size;
            }
            let aligned = match align {
                // The last line of a paragraph isn't stretched.
                Align::Justify if nth + 1 == count => Align::Left,
                align => align,
            };
            let mut before = None;
            for (at, room) in self.rooms(line, paragraph, inside, aligned) {
                let Some(run) = line.runs.get(at) else { continue };
                if run.leader {
                    before = Some((at, room));
                    continue;
                }
                let mut from = Room { baseline: *baseline, size, ..room };
                if capital.is_some_and(|(lines, _)| nth < lines) {
                    from.align = Align::Justify;
                }
                if !matches!(aligned, Align::Book) && line.runs.len() == 1 {
                    let edge = self.x(paragraph.column[1]);
                    let start = if aligned == Align::Left { from.from } else { self.x(paragraph.column[0]) + shift };
                    (from.from, from.to, from.end) = (if aligned == Align::Justify { from.from } else { start }, edge, edge);
                }
                let skip = if nth == 0 && at == 0 && capital.is_some() { 1 } else { 0 };
                let Some(rect) = self.run(run, set, from, skip) else {
                    self.keep(run, line, *baseline);
                    continue;
                };
                // The dots reach from the text to the number.
                if let Some((dots, room)) = before.take()
                    && let Some(run) = line.runs.get(dots)
                {
                    let start = reach.filter(|r| (r[3] - rect[3]).abs() < size && dots > 0).map_or(room.from, |_| self.end_of_line(*baseline));
                    self.dots(run, set, Room { from: start + size * 0.35, to: rect[0] - size * 0.35, ..from });
                }
                reach = Some(reach.map_or(rect, |r| union(r, rect)));
            }
            if let Some((at, room)) = before
                && let Some(run) = line.runs.get(at)
            {
                self.dots(run, set, Room { baseline: *baseline, size, ..room });
            }
        }
        let rect = reach?;
        self.frame(rect, paragraph, look, size, shift);
        Some(rect)
    }

    /// Where the words set last on the line at `baseline` end.
    fn end_of_line(&self, baseline: f32) -> f32 {
        let own = self.out.words.iter().rev().skip_while(|w| (w.baseline - baseline).abs() > 0.5);
        let own: Vec<f32> = own.take_while(|w| (w.baseline - baseline).abs() <= w.size * 0.6).map(|w| w.to[2]).collect();
        // The run after the dots is there already: the one before them ends where the widest gap starts.
        let starts: Vec<f32> = self.out.words.iter().rev().take(own.len()).map(|w| w.x).collect();
        let gaps = own.iter().skip(1).zip(&starts).map(|(end, start)| (start - end, *end));
        gaps.max_by(|a, b| a.0.total_cmp(&b.0)).map_or_else(|| own.last().copied().unwrap_or(0.0), |(_, end)| end)
    }

    /// The colour behind a part and the line around it.
    fn frame(&mut self, rect: Rect, paragraph: &Paragraph, look: &Look, size: f32, shift: f32) {
        if look.background.is_none() && look.border == Border::None {
            return;
        }
        let [left, right] = paragraph.column.map(|x| self.x(x));
        let pad = size * 0.35;
        let all = [(left + shift).min(rect[0]) - pad, rect[1] - pad, right.max(rect[2]) + pad, rect[3] + pad];
        if look.background.is_some() {
            self.out.shapes.push(Shape { rect: all, color: look.background, line: None });
        }
        let (color, thick) = (look.border_color.or(look.color), (size * 0.07).max(0.5));
        let side = match look.border {
            Border::None => return,
            Border::Box => {
                self.out.shapes.push(Shape { rect: all, color, line: Some(thick) });
                return;
            }
            Border::Left => [all[0], all[1], all[0] + thick * 2.0, all[3]],
            Border::Above => [all[0], all[1], all[2], all[1] + thick],
            Border::Below => [all[0], all[3] - thick, all[2], all[3]],
        };
        self.out.shapes.push(Shape { rect: side, color, line: None });
    }

    /// Sets the mark between two sections; its box.
    fn ornament(&mut self, mark: &str, block: &Block, set: &Type<'a>, baseline: f32) -> Option<Rect> {
        let size = block.size * set.scale;
        let from: Vec<Rect> = match &block.content {
            Content::Text(p) => p.lines.iter().map(|l| l.rect).collect(),
            Content::Original { .. } => Vec::new(),
        };
        self.say(mark, from, set, Room { from: self.here[0], to: self.x(self.book[2]), end: 0.0, align: Align::Center, baseline, size })
    }

    /// Sets `text`, which the page doesn't have or says otherwise, on one line of `room`; its box.
    fn say(&mut self, text: &str, from: Vec<Rect>, set: &Type<'a>, room: Room) -> Option<Rect> {
        let piece = |text: &str| Piece {
            text: text.to_owned(),
            from: from.clone(),
            bold: false,
            italic: false,
            mono: false,
            shift: None,
            link: false,
            color: None,
            kept: false,
        };
        let words: Vec<Vec<Piece>> = text.split_whitespace().map(|w| vec![piece(w)]).collect();
        let run = Run { words, rect: [0.0; 4], leader: false };
        self.run(&run, set, Room { end: room.to, ..room }, 0)
    }

    /// Sets a paragraph's first letter large; over how many lines, and how far they start from it.
    fn drop_cap(&mut self, paragraph: &Paragraph, set: &Type<'a>, baselines: &[f32]) -> Option<(usize, f32)> {
        let own = usize::from(self.text.drop_cap);
        let lines = if own > 0 { own } else { paragraph.initial }.min(paragraph.lines.len());
        if lines < 2 {
            return None;
        }
        let line = paragraph.lines.first()?;
        let piece = line.runs.first()?.words.first()?.first()?;
        let letter = piece.text.chars().next().filter(|c| c.is_alphabetic())?.to_uppercase().to_string();
        let size = Self::size(line, set);
        let (first, last) = (*baselines.first()?, *baselines.get(lines - 1)?);
        let weight = if set.weight == 0 { 400 } else { set.weight };
        let face = self.faces.choose(set.family, weight, set.italic, &letter)?;
        // Capitals are about seven tenths of the size tall.
        let tall = (last - first + size * 0.7) / 0.7;
        let width = self.faces.list().get(face)?.width(&letter, tall);
        let x = self.x(paragraph.lines.get(1).map_or(line.rect[0], |l| l.rect[0]));
        self.out.words.push(Placed {
            text: letter,
            x,
            baseline: last,
            size: tall,
            face,
            color: set.color,
            to: [x, last - tall * 0.72, x + width, last],
            from: piece
                .from
                .first()
                .map(|r| [r[0], r[1], r[0] + (r[2] - r[0]) / piece.text.chars().count().max(1) as f32, r[3]])
                .into_iter()
                .collect(),
            space: None,
            letter: 0.0,
            stretch: 1.0,
        });
        Some((lines, width + size * 0.12 - (self.x(line.rect[0]) - x).max(0.0)))
    }

    /// Shows a run as the page draws it, where no face draws it.
    fn keep(&mut self, run: &Run, line: &Line, baseline: f32) {
        let from = [run.rect[0] - 0.5, line.baseline - line.size * 0.92, run.rect[2] + 0.5, line.baseline + line.size * 0.28];
        let scale = self.text.scale / 100.0;
        let (x, y) = (self.x(run.rect[0]), baseline - line.size * 0.92 * scale);
        let to = [x, y, x + (from[2] - from[0]) * scale, y + (from[3] - from[1]) * scale];
        self.out.originals.push(Kept { from, to, picture: false });
    }

    /// Sets a run in its room, without the first `skip` letters; its box. `None` when no face draws it.
    fn run(&mut self, run: &Run, set: &Type<'a>, room: Room, skip: usize) -> Option<Rect> {
        let size = room.size;
        let mut words = run.words.clone();
        if skip > 0
            && let Some(piece) = words.first_mut().and_then(|w| w.first_mut())
        {
            piece.text = piece.text.chars().skip(skip).collect();
        }
        let mut words = self.measure(&words, set, size)?;
        self.track(run, set, &mut words, room);
        let mut wider = wider(run, self.across);
        let letters: f32 = words.iter().map(|w| w.width).sum();
        if letters + wider.iter().sum::<f32>() + words.len() as f32 * size * 0.2 > room.end - room.from {
            wider.clear();
        }
        let letters = letters + wider.iter().sum::<f32>();
        let gaps = words.len().saturating_sub(1) as f32;
        let usual = self.space(set, size);
        let book = room.to - room.from;
        // The room between the words that ends the line where the book ends it.
        let even = if gaps > 0.0 { (book - letters) / gaps } else { usual };
        let full = room.to >= room.end - size * 0.25;
        let mut space = match room.align {
            Align::Justify if even < size * 1.6 => even,
            Align::Book if even > usual * 0.7 && even < usual * if full { 2.4 } else { 1.35 } => even,
            _ => usual,
        };
        let most = room.end - room.from;
        if letters + gaps * space > most && gaps > 0.0 {
            space = (most - letters) / gaps;
        }
        space = space.max((LEAST_SPACE * size).min(usual));
        // Letters a little narrower take what is left.
        let stretch = if gaps * space + letters > most * 1.001 { ((most - gaps * space) / letters.max(0.01)).clamp(0.5, 1.0) } else { 1.0 };
        let width = letters * stretch + gaps * space;
        let mut x = match room.align {
            Align::Center => (room.from + room.to - width) / 2.0,
            Align::Right => room.to - width,
            _ => room.from,
        };
        let mut reach: Option<Rect> = None;
        let count = words.len();
        for (at, word) in words.iter().enumerate() {
            let next = (at + 1 < count).then(|| x + word.width * stretch + space + wider.get(at).copied().unwrap_or(0.0) * stretch);
            let rect = self.place(word, set, x, room.baseline, stretch, next);
            reach = Some(reach.map_or(rect, |r| union(r, rect)));
            x = next.unwrap_or(x);
        }
        let rect = reach?;
        if set.underline {
            self.underline(rect, room.baseline, size, set.color);
        }
        Some(rect)
    }

    /// Spaces the letters of capitals as far as the book does.
    fn track(&self, run: &Run, set: &Type<'_>, words: &mut [Measured<'_>], room: Room) {
        let count = words.iter().flat_map(|w| &w.parts).map(|p| p.text.chars().count()).sum::<usize>();
        let capitals = words.iter().flat_map(|w| &w.parts).all(|p| !p.text.chars().any(char::is_lowercase) && !p.piece.kept);
        if set.letter != 0.0 || !capitals || count < 4 {
            return;
        }
        let gaps = words.len().saturating_sub(1) as f32 * self.space(set, room.size) * 1.2;
        let width = words.iter().map(|w| w.width).sum::<f32>() + gaps;
        let book = (run.rect[2] - run.rect[0]) * set.scale;
        if book < width * 1.1 {
            return;
        }
        let track = ((book - width) / count as f32).min(room.size * 0.4);
        for word in words {
            word.track = track;
            for part in &mut word.parts {
                part.width += track * part.text.chars().count() as f32;
            }
            word.width = word.parts.iter().map(|p| p.width).sum();
        }
    }

    fn underline(&mut self, rect: Rect, baseline: f32, size: f32, color: Option<[u8; 3]>) {
        let y = baseline + size * 0.13;
        self.out.shapes.push(Shape { rect: [rect[0], y, rect[2], y + (size * 0.055).max(0.4)], color, line: None });
    }

    /// Spreads the dots of a row that leads to a number over the room between them.
    fn dots(&mut self, run: &Run, set: &Type<'a>, room: Room) {
        let width = room.to - room.from;
        let plain = Type { case: Case::Book, letter: 0.0, ..set.clone() };
        let one = self.natural(&plain, ".") * room.size;
        if width < one * 2.0 || one <= 0.0 {
            return;
        }
        let text: String = run.words.iter().flatten().map(|p| p.text.as_str()).collect::<String>().replace('…', "...");
        // As many as the book has, unless they would touch.
        let count = text.chars().count().min((width / one) as usize).max(2);
        let text: String = text.chars().take(count).collect();
        let Some(face) = self.faces.choose(set.family, 400, false, &text) else { return };
        let natural = self.faces.list().get(face).map_or(0.0, |f| f.width(&text, room.size));
        self.out.words.push(Placed {
            text,
            x: room.from,
            baseline: room.baseline,
            size: room.size,
            face,
            color: set.color,
            to: [room.from, room.baseline - room.size * 0.7, room.to, room.baseline + room.size * 0.2],
            from: vec![run.rect],
            space: Some(room.to),
            letter: (width - natural) / count as f32,
            stretch: 1.0,
        });
    }

    /// Places a word's parts from `x` on; its box. `next` is where the next word of its line starts.
    fn place(&mut self, word: &Measured<'_>, set: &Type<'a>, mut x: f32, baseline: f32, stretch: f32, next: Option<f32>) -> Rect {
        let start = x;
        let last = word.parts.len().saturating_sub(1);
        let mut tall = [baseline, baseline];
        for (i, part) in word.parts.iter().enumerate() {
            let (ascent, descent) = self.faces.list().get(part.face).map_or((0.9, 0.2), |f| (f.ascent / 1000.0, f.descent / 1000.0));
            let piece = part.piece;
            let y = baseline - piece.shift.filter(|_| !piece.kept).unwrap_or(0.0) * part.size / 0.65;
            let width = part.width * stretch;
            let to = [x, y - ascent * part.size, x + width, y + descent * part.size];
            tall = [tall[0].min(to[1]), tall[1].max(to[3])];
            if let Some(from) = piece.from.first().filter(|_| piece.kept) {
                let scale = width / (from[2] - from[0]).max(0.01);
                let height = (from[3] - from[1]) * scale;
                let under = piece.shift.unwrap_or(0.0) * scale;
                self.out.originals.push(Kept { from: *from, to: [x, baseline + under - height, x + width, baseline + under], picture: false });
            } else {
                let own = piece.color.filter(|_| self.text.keep_colors);
                let link = self.text.link_color.filter(|_| piece.link);
                if self.text.link_underline && piece.link {
                    self.underline(to, y, part.size, link.or(own).or(set.color));
                }
                self.out.words.push(Placed {
                    text: part.text.clone(),
                    x,
                    baseline: y,
                    size: part.size,
                    face: part.face,
                    color: link.or(own).or(set.color),
                    to,
                    from: piece.from.clone(),
                    space: next.filter(|_| i == last),
                    letter: set.letter * part.size + word.track,
                    stretch,
                });
            }
            x += width;
        }
        [start, tall[0], x, tall[1]]
    }

    /// Sets the header, the footer and the page's number, each in its place in the margin.
    fn margins(&mut self) {
        let sheet = self.sheet;
        let mut said = false;
        for (index, block) in sheet.blocks.iter().enumerate().filter(|(_, b)| b.role.in_margin()) {
            let Content::Text(paragraph) = &block.content else { continue };
            let look = block.look.as_ref().unwrap_or_else(|| self.text.look(block.role));
            if look.hidden {
                continue;
            }
            let Some(line) = paragraph.lines.first() else { continue };
            let set = self.type_of(look, false, None);
            let text = paragraph.text();
            let new = match block.role {
                Role::PageNumber => self.number(&text),
                Role::Header if self.text.header_text != HeaderText::Book => {
                    if std::mem::replace(&mut said, true) {
                        continue;
                    }
                    Some(self.header().to_owned()).filter(|t| !t.is_empty())
                }
                _ => None,
            };
            let place = if block.role == Role::PageNumber { self.text.number_place } else { NumberPlace::Book };
            let baseline = self.margin_line(line.baseline, place, line.size * set.scale);
            let align = match look.align.on(self.setting.page % 2 == 0) {
                Align::Book if paragraph.centred => Align::Center,
                Align::Book if paragraph.right => Align::Right,
                Align::Book | Align::Justify => Align::Left,
                align => align,
            };
            let [left, right] = [self.here[0], self.x(self.book[2])];
            let own = [self.x(line.rect[0]).max(0.0), self.x(line.rect[2]).min(self.out.size[0])];
            // The book's own side, unless another is asked for.
            let sides = if look.align == Align::Book && align != Align::Center { [left.min(own[0]), right.max(own[1])] } else { [left, right] };
            let sides = match align {
                Align::Left if look.align == Align::Book => [own[0], sides[1]],
                Align::Right if look.align == Align::Book => [sides[0], own[1]],
                _ => sides,
            };
            let mut size = line.size * set.scale;
            let wide = line.runs.iter().filter_map(|r| self.measure(&r.words, &set, size)).flatten().map(|w| w.width + size * 0.27).sum::<f32>();
            if new.is_none() && wide > sides[1] - sides[0] {
                size *= (sides[1] - sides[0]) / wide;
            }
            let room = Room { from: sides[0], to: sides[1], end: sides[1], align, baseline, size };
            let rect = match (new, line.runs.first()) {
                (Some(new), _) => self.say(&new, line.runs.iter().map(|r| r.rect).collect(), &set, room),
                (None, Some(run)) => self.run(run, &set, room, 0),
                _ => None,
            };
            match rect {
                Some(rect) => {
                    self.frame(rect, paragraph, look, size, 0.0);
                    self.out.blocks.push((index, rect));
                }
                None => {
                    let to = self.out.map.shown_rect(block.rect);
                    let to = [to[0], to[1], to[0] + block.rect[2] - block.rect[0], to[1] + block.rect[3] - block.rect[1]];
                    self.out.originals.push(Kept { from: block.rect, to, picture: false });
                    self.out.blocks.push((index, to));
                }
            }
        }
        if self.text.number_all && !self.text.page_number.hidden && !sheet.blocks.iter().any(|b| b.role == Role::PageNumber) {
            self.add_number();
        }
    }

    /// Where a line of the margin stands: as near the page's edge, in proportion, as in the book.
    fn margin_line(&self, baseline: f32, place: NumberPlace, size: f32) -> f32 {
        let (h, height) = (self.sheet.size[1], self.out.size[1]);
        let (above, below) = (self.here[1], height - self.here[3]);
        let top = match place {
            NumberPlace::Top => return (above * 0.55).max(size),
            NumberPlace::Bottom => return height - below * 0.45,
            NumberPlace::Book => baseline < h / 2.0,
        };
        if top {
            (baseline * above / self.book[1].max(1.0)).clamp(size.min(above), (above - size * 0.4).max(size))
        } else {
            let from = (h - baseline) * below / (h - self.book[3]).max(1.0);
            height - from.clamp(size * 0.3, (below - size * 0.9).max(size * 0.3))
        }
    }

    fn header(&self) -> &'a str {
        let Setting { page, title, chapter, .. } = self.setting;
        match self.text.header_text {
            HeaderText::Title => title,
            HeaderText::Chapter if chapter.is_empty() => title,
            HeaderText::Chapter => chapter,
            HeaderText::TitleAndChapter if page % 2 == 0 && !chapter.is_empty() => chapter,
            HeaderText::TitleAndChapter => title,
            HeaderText::Book => "",
        }
    }

    /// The page's number, which the book writes as `text`, as it is asked for; `None` to leave it as it is.
    fn number(&self, text: &str) -> Option<String> {
        if self.text.number == NumberStyle::Book {
            return None;
        }
        written(value_of(text)?, self.text.number, self.setting.pages)
    }

    /// Numbers a page the book leaves without one.
    fn add_number(&mut self) {
        let look = &self.text.page_number;
        let set = self.type_of(look, false, None);
        let size = self.sheet.book.size * 0.85 * set.scale;
        let number = self.setting.page + 1;
        let Some(text) = written(number, self.text.number, self.setting.pages) else { return };
        let place = if self.text.number_place == NumberPlace::Top { NumberPlace::Top } else { NumberPlace::Bottom };
        let align = match look.align.on(self.setting.page % 2 == 0) {
            Align::Book | Align::Justify => Align::Center,
            align => align,
        };
        let to = self.x(self.book[2]);
        let baseline = self.margin_line(0.0, place, size);
        self.say(&text, Vec::new(), &set, Room { from: self.here[0], to, end: to, align, baseline, size });
    }

    /// Brings the page to the size it keeps, or is asked to have.
    fn finish(&mut self) {
        let [w, h] = self.out.size;
        let book = self.sheet.size;
        let target = match (self.text.page, self.text.fit) {
            (Some(page), _) => page,
            (None, Fit::Keep) => [w.min(book[0]), h.min(book[1])],
            (None, Fit::Grow) => return,
        };
        let scale = (target[0] / w.max(1.0)).min(target[1] / h.max(1.0));
        let by = [(target[0] - w * scale) / 2.0, (target[1] - h * scale) / 2.0];
        self.out.size = target;
        if (scale - 1.0).abs() < 1e-3 && by.iter().all(|b| b.abs() < 0.05) {
            return;
        }
        if self.text.page.is_none() {
            self.out.limited = Some(scale);
        }
        let moved = |r: &mut Rect| *r = [r[0] * scale + by[0], r[1] * scale + by[1], r[2] * scale + by[0], r[3] * scale + by[1]];
        for word in &mut self.out.words {
            moved(&mut word.to);
            (word.x, word.baseline) = (word.x * scale + by[0], word.baseline * scale + by[1]);
            word.size *= scale;
            word.letter *= scale;
            word.space = word.space.map(|x| x * scale + by[0]);
        }
        self.out.originals.iter_mut().for_each(|k| moved(&mut k.to));
        self.out.blocks.iter_mut().for_each(|(_, r)| moved(r));
        for shape in &mut self.out.shapes {
            moved(&mut shape.rect);
            shape.line = shape.line.map(|l| l * scale);
        }
        self.out.map.scaled(scale, by);
    }
}

/// How much further than usual each word of a run stands from the next, as after the end of a sentence.
fn wider(run: &Run, across: f32) -> Vec<f32> {
    let ends = |w: &Vec<Piece>| w.iter().flat_map(|p| &p.from).copied().reduce(union);
    let gaps: Vec<f32> =
        run.words.windows(2).map(|w| w.last().and_then(ends).zip(w.first().and_then(ends)).map_or(0.0, |(b, a)| b[0] - a[2])).collect();
    let mut sorted = gaps.clone();
    sorted.sort_by(f32::total_cmp);
    let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    if gaps.len() < 3 || usual <= 0.0 {
        return Vec::new();
    }
    gaps.into_iter().map(|g| if g > usual * 1.3 { (g - usual) * across } else { 0.0 }).collect()
}

/// `text` in the letters asked for: stretches, each with the share of the size it is set in.
fn cased(text: &str, case: Case) -> Vec<(String, f32)> {
    match case {
        Case::Book => vec![(text.to_owned(), 1.0)],
        Case::Capitals => vec![(text.to_uppercase(), 1.0)],
        Case::SmallCapitals => {
            let chars: Vec<char> = text.chars().collect();
            let stretch = |run: &[char]| {
                let small = run.first().is_some_and(|c| c.is_lowercase());
                (run.iter().collect::<String>().to_uppercase(), if small { SMALL } else { 1.0 })
            };
            chars.chunk_by(|a, b| a.is_lowercase() == b.is_lowercase()).map(stretch).collect()
        }
    }
}

/// The digits of Roman numbers, largest first.
const ROMAN: [(usize, &str); 13] = [
    (1000, "m"),
    (900, "cm"),
    (500, "d"),
    (400, "cd"),
    (100, "c"),
    (90, "xc"),
    (50, "l"),
    (40, "xl"),
    (10, "x"),
    (9, "ix"),
    (5, "v"),
    (4, "iv"),
    (1, "i"),
];

fn roman(mut number: usize) -> String {
    let mut out = String::new();
    for (value, digits) in ROMAN {
        while number >= value {
            out.push_str(digits);
            number -= value;
        }
    }
    out
}

/// The number `text` says, in figures or in Roman digits.
fn value_of(text: &str) -> Option<usize> {
    let core = text.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    core.parse().ok().filter(|n| *n < 100_000).or_else(|| (1..1000).find(|n| roman(*n) == core))
}

fn written(number: usize, style: NumberStyle, pages: usize) -> Option<String> {
    (number > 0).then(|| match style {
        NumberStyle::Book | NumberStyle::Arabic => number.to_string(),
        NumberStyle::Roman => roman(number),
        NumberStyle::RomanCapitals => roman(number).to_uppercase(),
        NumberStyle::OfAll => format!("{number} / {}", pages.max(number)),
        NumberStyle::Dashes => format!("– {number} –"),
    })
}
