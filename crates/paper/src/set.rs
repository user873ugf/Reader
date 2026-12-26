//! Sets a page's paragraphs in the look chosen, on the same page.

use crate::face::MONO;
use crate::read::Piece;
use crate::{Align, Block, Content, Faces, PaperText, Reason, Rect, Role, Sheet, union};

/// The narrowest a side margin gets when a page's text is made to fit.
const LEAST_MARGIN: f32 = 18.0;
/// The smallest share of its size text is set in to fit the page.
const LEAST_TYPE: f32 = 0.62;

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

/// What it took to keep a page's text on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub enum Squeeze {
    /// It fits as chosen.
    #[default]
    None,
    /// The room between lines and paragraphs is smaller.
    Spacing,
    /// The margins are narrower too.
    Margins,
    /// The text is smaller too, by this share.
    Type(f32),
}

/// A page set anew.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetPage {
    pub size: [f32; 2],
    pub words: Vec<Placed>,
    pub originals: Vec<Kept>,
    pub squeeze: Squeeze,
    /// Where each of the sheet's blocks went, by its index; hidden ones are missing.
    pub blocks: Vec<(usize, Rect)>,
}

/// How tight a page is set.
#[derive(Clone, Copy)]
struct Tight {
    /// Shares of the size, of the room beyond what lines need and of the room between blocks.
    size: f32,
    line: f32,
    gaps: f32,
    /// The share the margins keep.
    margins: f32,
}

struct Setter<'a> {
    sheet: &'a Sheet,
    text: &'a PaperText,
    faces: &'a Faces,
    tight: Tight,
    frame: Rect,
    out: SetPage,
}

/// Sets `sheet` as `text` says. The page's text stays on the page: it is set tighter until it fits, and a page it can't fit
/// is an error, as is one with characters no face draws in most of its text.
pub fn set(sheet: &Sheet, text: &PaperText, faces: &Faces) -> Result<SetPage, Reason> {
    let looser = |gaps, line| Tight { size: 1.0, line, gaps, margins: 1.0 };
    let mut tries = vec![(looser(1.0, 1.0), Squeeze::None)];
    tries.extend([(0.7, 1.0), (0.45, 0.8), (0.3, 0.55), (0.25, 0.3)].map(|(gaps, line)| (looser(gaps, line), Squeeze::Spacing)));
    tries.extend([0.8, 0.62, 0.45].map(|margins| (Tight { margins, ..looser(0.25, 0.3) }, Squeeze::Margins)));
    let mut size = 0.97;
    while size >= LEAST_TYPE {
        tries.push((Tight { size, line: 0.3, gaps: 0.25, margins: 0.45 }, Squeeze::Type(size)));
        size -= 0.03;
    }
    for (tight, squeeze) in tries {
        let mut setter = Setter::new(sheet, text, faces, tight);
        let bottom = setter.flow();
        if bottom <= setter.frame[3] + 0.5 {
            setter.margins();
            setter.out.squeeze = squeeze;
            return Ok(setter.out);
        }
    }
    Err(Reason::Full)
}

/// A word measured: its pieces, each with its face, size and width.
struct Measured<'a> {
    pieces: Vec<(&'a Piece, usize, f32, f32)>,
    width: f32,
}

impl<'a> Setter<'a> {
    fn new(sheet: &'a Sheet, text: &'a PaperText, faces: &'a Faces, tight: Tight) -> Self {
        let [w, h] = sheet.size;
        let own = Self::book_frame(sheet);
        let frame = match text.margins {
            Some([top, right, bottom, left]) => [left.min(w * 0.4), top.min(h * 0.4), w - right.min(w * 0.4), h - bottom.min(h * 0.4)],
            None => own,
        };
        let narrower = |margin: f32| if margin <= LEAST_MARGIN { margin } else { (margin * tight.margins).max(LEAST_MARGIN) };
        // The header and the footer keep their room.
        let edge = |role: fn(Role) -> bool, above: bool| {
            let blocks =
                sheet.blocks.iter().filter(|b| b.role.in_margin() && !text.look(b.role).hidden && role(b.role) && (b.rect[1] < h / 2.0) == above);
            blocks.map(|b| if above { b.rect[3] } else { h - b.rect[1] }).fold(0.0, f32::max)
        };
        let (above, below) = (edge(|_| true, true), edge(|_| true, false));
        let top = if tight.margins < 1.0 { narrower(frame[1]).max(above + 4.0).min(frame[1]) } else { frame[1] };
        let bottom = if tight.margins < 1.0 { narrower(h - frame[3]).max(below + 4.0).min(h - frame[3]) } else { h - frame[3] };
        let frame = [narrower(frame[0]), top, w - narrower(w - frame[2]), h - bottom];
        Setter { sheet, text, faces, tight, frame, out: SetPage { size: sheet.size, ..SetPage::default() } }
    }

    /// Where the page itself puts its text, so a book's inner and outer margins stay.
    fn book_frame(sheet: &Sheet) -> Rect {
        let usual = sheet.book.frame;
        let body = sheet.blocks.iter().filter(|b| !b.role.in_margin()).map(|b| b.rect).reduce(union).unwrap_or(usual);
        let wide = body[2] - body[0] > (usual[2] - usual[0]) * 0.75;
        let [left, right] = if wide { [body[0], body[2]] } else { [usual[0], usual[2]] };
        [left, usual[1].min(body[1]), right, usual[3].max(body[3]).min(sheet.size[1] - 4.0)]
    }

    /// A size of a look in points, in this book.
    fn points(&self, size: f32) -> f32 {
        size / 100.0 * self.sheet.book.size
    }

    fn width(&self) -> f32 {
        (self.frame[2] - self.frame[0]).max(20.0)
    }

    /// Sets everything between the margins, top to bottom; where it ends.
    fn flow(&mut self) -> f32 {
        let sheet = self.sheet;
        let own = Self::book_frame(sheet);
        let mut y = self.frame[1];
        let mut before: Option<&Block> = None;
        for (index, block) in sheet.blocks.iter().enumerate().filter(|(_, b)| !b.role.in_margin()) {
            let look = self.text.look(block.role);
            if look.hidden && block.role != Role::Original {
                continue;
            }
            let size = self.points(look.size) * self.tight.size;
            // The room the book leaves beyond that of its lines: before a chapter, a heading, a figure, a break.
            let usual = (sheet.book.leading - sheet.book.size).max(0.0);
            let room = match before {
                Some(b) => block.rect[1] - b.rect[3] - usual,
                None => block.rect[1] - own[1],
            };
            let grown = (self.text.body.size / 100.0).clamp(0.6, 1.6);
            let mut gap = if room > sheet.book.leading * 0.45 { room * grown } else { 0.0 };
            if before.is_some() {
                gap = gap.max(self.text.paragraph / 100.0 * self.points(self.text.body.size));
                if block.role.is_heading() || before.is_some_and(|b| b.role.is_heading() || b.role == Role::Original) || block.role == Role::Original
                {
                    gap = gap.max(self.points(self.text.body.size) * 0.5);
                }
            }
            y += gap * self.tight.gaps;
            let top = y;
            let rect = match &block.content {
                Content::Text(paragraph) if block.role != Role::Original => {
                    let follows = before.is_none_or(|b| b.role.is_heading() || b.role == Role::Original);
                    match self.paragraph(block, paragraph, size, y, follows) {
                        Some((rect, end)) => {
                            y = end;
                            rect
                        }
                        None => self.original(block, &mut y),
                    }
                }
                _ => self.original(block, &mut y),
            };
            self.out.blocks.push((index, [rect[0], top, rect[2], y]));
            before = Some(block);
        }
        y
    }

    /// Puts a stretch of the page as it is at `y`, smaller when it is wider than the text.
    fn original(&mut self, block: &Block, y: &mut f32) -> Rect {
        let [x0, y0, x1, y1] = block.rect;
        let own = Self::book_frame(self.sheet);
        // What it draws can reach a little past the boxes of its text.
        let from = [x0 - 1.5, y0, x1 + 1.5, y1];
        let (w, h) = (from[2] - from[0], from[3] - from[1]);
        let scale = (self.width() / w).min(1.0) * if self.tight.size < 1.0 { self.tight.size } else { 1.0 };
        let (w, h) = (w * scale, h * scale);
        // It keeps its place across the text: centred, or at an edge.
        let share = ((from[0] + from[2]) / 2.0 - own[0]) / (own[2] - own[0]).max(1.0);
        let x = (self.frame[0] + share * self.width() - w / 2.0).min(self.frame[2] - w).max(self.frame[0]);
        let to = [x, *y, x + w, *y + h];
        *y += h;
        let picture = matches!(block.content, Content::Original { picture: true });
        self.out.originals.push(Kept { from, to, picture });
        to
    }

    fn measure<'p>(&self, words: &'p [Vec<Piece>], role: Role, size: f32) -> Option<Vec<Measured<'p>>> {
        let look = self.text.look(role);
        let family = if look.face.is_empty() { self.text.face.as_str() } else { look.face.as_str() };
        words
            .iter()
            .map(|word| {
                let mut width = 0.0;
                let pieces = word
                    .iter()
                    .map(|piece| {
                        // Emphasis in text that is itself in italics stands upright.
                        let family = if piece.mono && self.faces.has(MONO) { MONO } else { family };
                        let face = self.faces.choose(family, look.bold || piece.bold, look.italic != piece.italic, &piece.text)?;
                        // Fixed-width letters look larger than others of their size.
                        let size = if piece.shift.is_some() {
                            size * 0.65
                        } else if piece.mono {
                            size * 0.9
                        } else {
                            size
                        };
                        let w = self.faces.list().get(face)?.width(&piece.text, size);
                        width += w;
                        Some((piece, face, size, w))
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(Measured { pieces, width })
            })
            .collect()
    }

    /// Sets a paragraph from `y` down; its box and where it ends. `None` when no face draws it.
    fn paragraph(&mut self, block: &Block, paragraph: &crate::read::Paragraph, size: f32, y: f32, follows: bool) -> Option<(Rect, f32)> {
        let look = self.text.look(block.role);
        let words = self.measure(&paragraph.words, block.role, size)?;
        let face = self.faces.list().get(words.first()?.pieces.first()?.1)?;
        let (ascent, descent) = (face.ascent * size / 1000.0, face.descent * size / 1000.0);
        let space = face.width(" ", size) + self.text.word / 100.0 * size;
        let align = match look.align {
            Align::Book if paragraph.centred => Align::Center,
            Align::Book if block.role.is_heading() => Align::Left,
            Align::Book if self.sheet.book.justified => Align::Justify,
            Align::Book => Align::Left,
            align => align,
        };
        let heading = block.role.is_heading();
        // Headings are set closer than text.
        let line = if heading { self.text.line.min(1.25) } else { self.text.line };
        let leading = size * (1.0 + (line - 1.0) * self.tight.line).max((ascent + descent) / size * 0.96);
        let inset = if align == Align::Center { 0.0 } else { paragraph.inset * self.width() };
        let (left, right) = (self.frame[0] + inset, self.frame[2]);
        // The first paragraph under a heading, and one that goes on from the page before, starts at the edge if the book does so.
        let indent = if paragraph.indented && !heading && align != Align::Center && !(follows && self.text.indent <= 0.0) {
            self.text.indent / 100.0 * size
        } else {
            0.0
        };
        let count = words.len();
        let (mut from, mut top, mut start) = (0usize, y, indent);
        let mut reach: Option<Rect> = None;
        while from < count {
            let room = right - left - start;
            let (mut to, mut width) = (from, 0.0);
            for word in words.iter().skip(from) {
                let next = if to == from { word.width } else { width + space + word.width };
                if to > from && next > room {
                    break;
                }
                (to, width) = (to + 1, next);
            }
            let last = to >= count;
            let gaps = to - from - 1;
            let spare = room - width;
            let (mut x, mut stretch) = (left + start, 0.0);
            match align {
                Align::Center => x += spare / 2.0,
                Align::Right => x += spare,
                // A line far too short to fill stays ragged rather than gaping.
                Align::Justify if gaps > 0 && (!last || paragraph.goes_on) && spare / gaps as f32 <= size * 1.1 => stretch = spare / gaps as f32,
                _ => {}
            }
            let baseline = top + (leading - ascent - descent) / 2.0 + ascent;
            for (i, word) in words.iter().enumerate().take(to).skip(from) {
                let end = x + word.width;
                let next = (i + 1 < to).then_some(end + space + stretch);
                x = self.place(word, x, baseline, look.color, next);
                x = next.unwrap_or(x);
                reach = Some(reach.map_or([end - word.width, top, end, top + leading], |r| union(r, [end - word.width, top, end, top + leading])));
            }
            top += leading;
            (from, start) = (to, 0.0);
        }
        Some((reach?, top))
    }

    /// Places a word's pieces from `x` on; where it ends. `next` is where the next word of its line starts.
    fn place(&mut self, word: &Measured<'_>, mut x: f32, baseline: f32, color: Option<[u8; 3]>, next: Option<f32>) -> f32 {
        let last = word.pieces.len().saturating_sub(1);
        for (i, (piece, face, size, width)) in word.pieces.iter().enumerate() {
            let (ascent, descent) = self.faces.list().get(*face).map_or((0.9, 0.2), |f| (f.ascent / 1000.0, f.descent / 1000.0));
            let y = baseline - piece.shift.unwrap_or(0.0) * size / 0.65;
            self.out.words.push(Placed {
                text: piece.text.clone(),
                x,
                baseline: y,
                size: *size,
                face: *face,
                color,
                to: [x, y - ascent * size, x + width, y + descent * size],
                from: piece.from.clone(),
                space: next.filter(|_| i == last),
            });
            x += width;
        }
        x
    }

    /// Sets the header, the footer and the page's number, each at its height on the page.
    fn margins(&mut self) {
        let sheet = self.sheet;
        let height = sheet.size[1];
        for (index, block) in sheet.blocks.iter().enumerate().filter(|(_, b)| b.role.in_margin()) {
            let Content::Text(paragraph) = &block.content else { continue };
            let look = self.text.look(block.role);
            if look.hidden {
                continue;
            }
            let above = block.rect[1] < height / 2.0;
            let mut size = self.points(look.size);
            let Some(mut words) = self.measure(&paragraph.words, block.role, size) else {
                self.out.originals.push(Kept { from: block.rect, to: block.rect, picture: false });
                self.out.blocks.push((index, block.rect));
                continue;
            };
            let wide =
                |words: &[Measured<'_>], size: f32| words.iter().map(|w| w.width).sum::<f32>() + words.len().saturating_sub(1) as f32 * size * 0.27;
            // One line, however long.
            let width = wide(&words, size);
            if width > self.width() {
                size *= self.width() / width;
                let Some(smaller) = self.measure(&paragraph.words, block.role, size) else { continue };
                words = smaller;
            }
            let width = wide(&words, size);
            let align = match look.align {
                Align::Book if paragraph.centred => Align::Center,
                Align::Book if paragraph.right => Align::Right,
                Align::Book | Align::Justify => Align::Left,
                align => align,
            };
            let mut x = match align {
                Align::Center => (self.frame[0] + self.frame[2] - width) / 2.0,
                Align::Right => self.frame[2] - width,
                _ => self.frame[0],
            };
            let middle = (block.rect[1] + block.rect[3]) / 2.0;
            // Clear of the text, wherever its margin puts it.
            let middle = if above { middle.min(self.frame[1] - size).max(size) } else { middle.max(self.frame[3] + size).min(height - size) };
            let baseline = middle + size * 0.35;
            let start = x;
            let count = words.len();
            for (i, word) in words.iter().enumerate() {
                let next = (i + 1 < count).then_some(x + word.width + size * 0.27);
                x = self.place(word, x, baseline, look.color, next);
                x = next.unwrap_or(x);
            }
            self.out.blocks.push((index, [start, middle - size * 0.7, x, middle + size * 0.7]));
        }
    }
}
