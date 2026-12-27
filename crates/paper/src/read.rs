//! Reads a page as paragraphs, each with the part it plays, and pictures.

use std::collections::{BTreeMap, HashMap};

use myapp_cos::Document;
use myapp_edit::PageLine;

use crate::{Fix, Look, Rect, Role, holds, meet, union};

/// Pages read to learn how a book is set.
const SAMPLED: usize = 48;
/// The share of a page's height its header and its footer lie in.
const MARGIN_ZONE: f32 = 0.14;

/// Why a page is left as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// It holds no text: a picture, or a scan that needs text recognition.
    NoText,
    /// Its text lies over a picture or a drawing.
    Behind,
    /// The page is turned or scaled.
    Turned,
    /// It is in a script the view can't set, or a typeface that doesn't say its characters.
    Script,
    /// Its content could not be read whole.
    Unread,
}

impl Reason {
    pub fn id(self) -> &'static str {
        match self {
            Reason::NoText => "no-text",
            Reason::Behind => "behind",
            Reason::Turned => "turned",
            Reason::Script => "script",
            Reason::Unread => "unread",
        }
    }
}

/// A stretch of a word in one style.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    pub text: String,
    /// Where the page draws it: two boxes for a word the page breaks over two lines.
    pub from: Vec<Rect>,
    pub bold: bool,
    pub italic: bool,
    /// Set as programs are, every character as wide.
    pub mono: bool,
    /// Set small and higher than its line, as the number of a note is, or lower; in shares of the line's size.
    pub shift: Option<f32>,
    /// It is part of a link.
    pub link: bool,
    /// The colour the page prints it in, when that is one and not a grey.
    pub color: Option<[u8; 3]>,
    /// Shown as the page draws it: a symbol whose character isn't known.
    pub kept: bool,
}

/// Words of a line that stand together: the line's own, a cell of a table, or the dots that lead to a page's number.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub words: Vec<Vec<Piece>>,
    pub rect: Rect,
    pub leader: bool,
}

/// A line of a paragraph, which keeps its words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub baseline: f32,
    pub size: f32,
    pub rect: Rect,
    pub runs: Vec<Run>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// A paragraph.
    Text(Paragraph),
    /// A stretch of the page shown as it is, in the paper's colours unless it holds a picture.
    Original { picture: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paragraph {
    pub(crate) lines: Vec<Line>,
    pub(crate) centred: bool,
    pub(crate) right: bool,
    /// Its first line is indented.
    pub(crate) indented: bool,
    /// The left and right edges of the text it stands in: the page's, or a column's.
    pub(crate) column: [f32; 2],
    /// How many lines the book sets beside its large first letter; 0 without one.
    pub(crate) initial: usize,
}

impl Paragraph {
    pub fn text(&self) -> String {
        let words = self.lines.iter().flat_map(|l| &l.runs).flat_map(|r| &r.words);
        words.map(|w| w.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" ")
    }
}

/// A paragraph or a picture of a page, top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub rect: Rect,
    pub role: Role,
    pub content: Content,
    /// The size the page sets it in.
    pub size: f32,
    /// What paragraphs set alike share, for correcting them together.
    pub like: String,
    /// What tells this one from the others.
    pub own: String,
    /// The look the reader gave it, in place of its part's.
    pub look: Option<Look>,
}

impl Block {
    /// The boxes of its lines on the page.
    fn rows(&self) -> Vec<Rect> {
        match &self.content {
            Content::Text(paragraph) => paragraph.lines.iter().map(|l| l.rect).collect(),
            Content::Original { .. } => Vec::new(),
        }
    }
}

/// How a book is set, learnt from its pages.
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    /// The size most of its text has.
    pub size: f32,
    /// Where its text stands on a page.
    pub frame: Rect,
    /// The distance between its lines.
    pub(crate) leading: f32,
    /// Its lines end at one right edge.
    pub(crate) justified: bool,
    /// The sizes headings have, largest first.
    headings: Vec<f32>,
    /// The fonts without a name that set words, by their name in the pages' resources. The others set symbols, whose
    /// characters the page can only be guessed to say.
    worded: Vec<String>,
    /// Text that comes back in the margin of several pages, with its figures left out.
    running: Vec<String>,
    /// The name of the font most of its text is in.
    pub font: String,
    /// Lines of its text, each with the width and the size the book sets it in: how wide a typeface runs is told by them.
    pub(crate) samples: Vec<(String, f32, f32)>,
}

/// The most lines kept as [`Book::samples`].
const SAMPLES: usize = 160;

/// A page's paragraphs and pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub size: [f32; 2],
    pub blocks: Vec<Block>,
    pub book: Book,
}

/// A chapter's enlarged first letter.
struct Initial {
    letter: PageLine,
    rect: Rect,
    /// The box of the first line beside it, and how many there are.
    line: Rect,
    lines: usize,
}

struct Raw {
    initials: Vec<Initial>,
    links: Vec<Rect>,
    size: [f32; 2],
    lines: Vec<(PageLine, Rect)>,
    whole: bool,
}

/// The page's lines in view space, or why it can't be set.
fn raw(doc: &Document, page: usize) -> Result<Raw, Reason> {
    let p = myapp_model::page_at(doc, page).ok_or(Reason::Unread)?;
    if p.rotation(doc) % 360 != 0 || (p.user_unit(doc) - 1.0).abs() > 1e-6 {
        return Err(Reason::Turned);
    }
    let crop = p.crop(doc);
    let (lines, whole) = myapp_edit::page_lines(doc, page).map_err(|_| Reason::Unread)?;
    let size = [(crop[2] - crop[0]) as f32, (crop[3] - crop[1]) as f32];
    let mut kept: Vec<(PageLine, Rect)> = Vec::with_capacity(lines.len());
    for mut line in lines {
        let rect = view(crop, line.rect);
        // Off the page, or drawn a second time in the same place, as some programs thicken text.
        let twice = kept
            .iter()
            .rev()
            .take(40)
            .any(|(other, r)| other.text.trim() == line.text.trim() && r.iter().zip(rect).all(|(a, b)| (a - b).abs() < 1.2));
        // A printer's slug at the very edge of the sheet is no part of the book.
        let edge = size[1] * 0.02;
        if twice || !holds([0.0, edge, size[0], size[1] - edge], rect) {
            continue;
        }
        if line.text.contains(LIGATURES) {
            line.text = line.text.chars().map(|c| if LIGATURES.contains(&c) { spelled(c) } else { c.to_string() }).collect();
        }
        space_out(&mut line);
        if let Some(text) = accented(&line.text) {
            line.text = text;
        }
        kept.extend(parted(line).into_iter().map(|line| (view(crop, line.rect), line)).map(|(rect, line)| (line, rect)));
    }
    let initials = enlarged_initials(&mut kept);
    Ok(Raw { initials, links: links(doc, &p.dict, crop), size, lines: kept, whole })
}

/// The boxes of the page's links.
fn links(doc: &Document, page: &myapp_cos::Dict, crop: [f64; 4]) -> Vec<Rect> {
    let list = page.get(b"Annots").map(|a| doc.resolve(a)).and_then(|a| a.as_array().cloned()).unwrap_or_default();
    let boxes = list.iter().filter_map(|entry| doc.dict(entry)).filter(|a| a.name(b"Subtype") == Some(b"Link")).filter_map(|a| {
        let rect = doc.resolve(a.get(b"Rect")?);
        let r: Vec<f64> = rect.as_array()?.iter().filter_map(|v| doc.resolve(v).as_f64()).collect();
        let [x0, y0, x1, y1] = <[f64; 4]>::try_from(r).ok()?;
        Some(view(crop, [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]))
    });
    boxes.collect()
}

fn is_dot(c: char) -> bool {
    matches!(c, '.' | '·' | '…' | '_')
}

/// Whether `text` is dots that lead from a title to its page.
fn leads(text: &str) -> bool {
    let dots = text.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '…' { 3 } else { usize::from(is_dot(c)) });
    dots.sum::<usize>() >= 4 && text.chars().all(|c| is_dot(c) || c.is_whitespace())
}

/// `word` in parts where a row of dots starts or ends in it, each with its box: dots are narrow.
fn undotted(word: &str, rect: [f64; 4], size: f64) -> Vec<(String, [f64; 4])> {
    let mut parts: Vec<String> = Vec::new();
    let chars: Vec<char> = word.chars().collect();
    for run in chars.chunk_by(|a, b| is_dot(*a) == is_dot(*b)) {
        let long = run.first().is_some_and(|c| is_dot(*c)) && run.len() >= 4;
        let text: String = run.iter().collect();
        match parts.last_mut().filter(|last| !long && !leads(last)) {
            Some(last) => last.push_str(&text),
            None => parts.push(text),
        }
    }
    if parts.len() < 2 {
        return vec![(word.to_owned(), rect)];
    }
    let letters = parts.iter().filter(|p| !leads(p)).map(|p| p.chars().count()).sum::<usize>() as f64;
    let dots = parts.iter().filter(|p| leads(p)).map(|p| p.chars().count()).sum::<usize>() as f64;
    let width = rect[2] - rect[0];
    let dotted = (dots * size * 0.27).min(width * 0.9).max(width - letters * size * 0.62);
    let mut x = rect[0];
    let widths: Vec<f64> = parts
        .iter()
        .map(|p| {
            let n = p.chars().count() as f64;
            if leads(p) { dotted * n / dots.max(1.0) } else { (width - dotted) * n / letters.max(1.0) }
        })
        .collect();
    let boxed = |(part, w): (String, f64)| {
        let from = x;
        x += w;
        (part, [from, rect[1], x, rect[3]])
    };
    parts.into_iter().zip(widths).map(boxed).collect()
}

/// A line in the stretches that stand apart: where dots lead across it, and at gaps no space between words makes.
fn parted(line: PageLine) -> Vec<PageLine> {
    let texts: Vec<&str> = line.text.split_whitespace().collect();
    if texts.len() != line.words.len() || line.angle.abs() > 0.5 {
        return vec![line];
    }
    let words: Vec<(String, [f64; 4])> = texts.iter().zip(&line.words).flat_map(|(t, r)| undotted(t, *r, line.size)).collect();
    let mut gaps: Vec<f64> = words.windows(2).filter_map(|w| Some(w.get(1)?.1[0] - w.first()?.1[2])).collect();
    gaps.sort_by(f64::total_cmp);
    let usual = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    let wide = (line.size * 1.3).max(usual * 2.2);
    let dots = |t: &str| !t.is_empty() && t.chars().all(is_dot);
    let mut groups: Vec<Vec<(String, [f64; 4])>> = Vec::new();
    for word in words {
        let joins = groups.last().and_then(|g| g.last()).is_some_and(|last| {
            let gap = word.1[0] - last.1[2];
            gap <= wide && dots(&word.0) == dots(&last.0) || gap <= wide * 2.0 && dots(&word.0) && dots(&last.0)
        });
        match groups.last_mut().filter(|_| joins) {
            Some(group) => group.push(word),
            None => groups.push(vec![word]),
        }
    }
    // A full stop or an ellipsis that stands alone leads nowhere: it stays with its line.
    let mut whole: Vec<Vec<(String, [f64; 4])>> = Vec::new();
    let mut after_stop = false;
    for group in groups {
        let text: String = group.iter().map(|(t, _)| t.as_str()).collect();
        let stop = dots(&text) && !leads(&text);
        let gap = whole.last().and_then(|g| g.last()).zip(group.first()).map_or(f64::MAX, |(a, b)| b.1[0] - a.1[2]);
        match whole.last_mut().filter(|_| (stop || after_stop) && gap <= wide) {
            Some(last) => last.extend(group),
            None => whole.push(group),
        }
        after_stop = stop;
    }
    if whole.len() < 2 {
        return vec![line];
    }
    let last = whole.len() - 1;
    let part = |(at, group): (usize, Vec<(String, [f64; 4])>)| {
        let boxes: Vec<[f64; 4]> = group.iter().map(|(_, r)| *r).collect();
        let (from, to) = (boxes.first().map_or(line.rect[0], |r| r[0]), boxes.last().map_or(line.rect[2], |r| r[2]));
        let text = group.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" ");
        PageLine {
            // The spaces around it are what keeps it from the words beside it.
            text: format!("{}{text}{}", if at > 0 { " " } else { "" }, if at < last { " " } else { "" }),
            rect: [from, line.rect[1], to, line.rect[3]],
            baseline: [from, line.baseline[1]],
            words: boxes,
            ..line.clone()
        }
    };
    whole.into_iter().enumerate().map(part).collect()
}

/// Letters joined in one character, which few typefaces have: they are set letter by letter.
const LIGATURES: [char; 7] = ['\u{fb00}', '\u{fb01}', '\u{fb02}', '\u{fb03}', '\u{fb04}', '\u{fb05}', '\u{fb06}'];

fn spelled(ligature: char) -> String {
    match ligature {
        '\u{fb00}' => "ff",
        '\u{fb01}' => "fi",
        '\u{fb02}' => "fl",
        '\u{fb03}' => "ffi",
        '\u{fb04}' => "ffl",
        _ => "st",
    }
    .to_owned()
}

/// Accents some typefaces draw before their letter, with the letters they make.
const ACCENTS: [(char, &str, &str); 7] = [
    ('\u{a8}', "aeiouyAEIOU", "äëïöüÿÄËÏÖÜ"),
    ('\u{b4}', "aeiouycnszAEIOUCNSZ", "áéíóúýćńśźÁÉÍÓÚĆŃŚŹ"),
    ('`', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
    ('\u{2c6}', "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
    ('\u{2dc}', "aonAON", "ãõñÃÕÑ"),
    ('\u{b8}', "cCsS", "çÇşŞ"),
    ('\u{2c7}', "cszrenCSZREN", "čšžřěňČŠŽŘĚŇ"),
];

/// `text` with each accent put on the letter after it; `None` when it has none.
fn accented(text: &str) -> Option<String> {
    let of = |c: char| ACCENTS.iter().find(|(a, ..)| *a == c);
    if !text.contains(|c| of(c).is_some()) {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let whole = of(c).zip(chars.peek().copied()).and_then(|((_, from, to), next)| to.chars().nth(from.chars().position(|f| f == next)?));
        if whole.is_some() {
            chars.next();
        }
        out.push(whole.unwrap_or(c));
    }
    Some(out)
}

/// Puts back the spaces of a line set so tightly that its words read as one.
fn space_out(line: &mut PageLine) {
    let chars: Vec<char> = line.text.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() != line.words.len() || !line.text.split_whitespace().any(|w| w.chars().count() > 24) {
        return;
    }
    let mut text = String::new();
    let mut end: Option<f64> = None;
    for (c, r) in chars.iter().zip(&line.words) {
        if end.is_some_and(|end| r[0] - end > line.size * 0.09) {
            text.push(' ');
        }
        text.push(*c);
        end = Some(r[2]);
    }
    line.text = text;
}

/// Gives a chapter's enlarged first letter back to its word, and the lines beside it their place at the text's edge.
fn enlarged_initials(lines: &mut Vec<(PageLine, Rect)>) -> Vec<Initial> {
    let Some(usual) = common_size(lines.iter().map(|(l, _)| l)) else { return Vec::new() };
    let initial = |(l, _): &(PageLine, Rect)| {
        l.size as f32 > usual * 1.9 && l.text.trim().chars().count() == 1 && l.text.trim().chars().all(char::is_alphabetic)
    };
    let all: Vec<(PageLine, Rect)> = lines.iter().filter(|l| initial(l)).cloned().collect();
    all.into_iter().filter_map(|(letter, rect)| beside_initial(lines, letter, rect, usual)).collect()
}

fn beside_initial(lines: &mut Vec<(PageLine, Rect)>, letter: PageLine, rect: Rect, usual: f32) -> Option<Initial> {
    let at = lines.iter().position(|(l, r)| *r == rect && l.text == letter.text)?;
    let beside = |r: &Rect| r[0] >= rect[2] - usual && r[0] < rect[2] + usual * 1.5 && r[1] < rect[3] - usual * 0.4 && r[3] > rect[1];
    let first = lines.iter().enumerate().filter(|(i, (_, r))| *i != at && beside(r)).min_by(|a, b| a.1.1[1].total_cmp(&b.1.1[1])).map(|(i, _)| i);
    let first = first?;
    // One on the line of the letters after it is a capital among small ones, and stays there.
    if lines.get(first).is_none_or(|(l, _)| l.baseline[1] - letter.baseline[1] < f64::from(usual) * 0.5) {
        return None;
    }
    let mut baselines: Vec<f64> = Vec::new();
    let mut start = None;
    for (i, (line, r)) in lines.iter_mut().enumerate().filter(|(i, (_, r))| *i != at && beside(r)) {
        baselines.push(line.baseline[1]);
        let shift = f64::from(r[0] - rect[0]);
        // Only the box the line is placed by moves; its words keep the places the page draws them in.
        r[0] = rect[0];
        line.rect[0] -= shift;
        if i == first {
            start = Some(*r);
        }
    }
    lines.remove(at);
    baselines.sort_by(f64::total_cmp);
    baselines.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    start.map(|line| Initial { letter, rect, line, lines: baselines.len() })
}

/// A box in user space as one on the page shown.
fn view(crop: [f64; 4], r: [f64; 4]) -> Rect {
    [(r[0] - crop[0]) as f32, (crop[3] - r[3]) as f32, (r[2] - crop[0]) as f32, (crop[3] - r[1]) as f32]
}

/// A column of the page: its number and its edges.
type Column = (usize, [f32; 2]);

/// One line of the page, which can hold several styles.
struct Row {
    rect: Rect,
    baseline: f32,
    size: f32,
    /// Indexes of its lines, left to right.
    lines: Vec<usize>,
    /// It can't be set anew: a formula, a line of a table, unknown characters.
    odd: bool,
    /// Those of its lines it shows as the page draws them: symbols amid its words.
    kept: Vec<usize>,
    /// It is a line of a program, whose columns mean something.
    code: bool,
    /// It is a line of a table, in pieces far apart.
    cells: bool,
    /// Dots lead across it to a page's number.
    contents: bool,
    /// The column it stands in; `None` for the page's whole width.
    column: Option<Column>,
}

fn rows(raw: &Raw, crop_top: f64, worded: Option<&[String]>) -> Vec<Row> {
    let mut order: Vec<usize> = (0..raw.lines.len()).collect();
    let baseline = |i: usize| raw.lines.get(i).map_or(0.0, |(l, _)| (crop_top - l.baseline[1]) as f32);
    let size = |i: usize| raw.lines.get(i).map_or(0.0, |(l, _)| l.size as f32);
    order.sort_by(|a, b| baseline(*a).total_cmp(&baseline(*b)));
    let mut rows: Vec<Row> = Vec::new();
    for i in order {
        let Some((line, rect)) = raw.lines.get(i) else { continue };
        let (y, s) = (baseline(i), size(i));
        // The number of a note stands higher than its line, and an index lower.
        let joins = rows.last().is_some_and(|row| {
            let near = (y - row.baseline).abs();
            near < 0.2 * s.max(row.size) || (near < 0.5 * s.max(row.size) && (s < 0.8 * row.size || row.size < 0.8 * s))
        });
        let digits = line.text.chars().all(|c| c.is_ascii_digit() || c.is_whitespace());
        let odd = unknown(line, worded) && (!digits || mathematical(&line.base_font)) || line.angle.abs() > 0.5;
        match rows.last_mut().filter(|_| joins) {
            Some(row) => {
                if s > row.size {
                    (row.size, row.baseline) = (s, y);
                }
                row.rect = union(row.rect, *rect);
                row.lines.push(i);
                row.odd |= odd;
            }
            None => rows.push(Row {
                rect: *rect,
                baseline: y,
                size: s,
                lines: vec![i],
                odd,
                kept: Vec::new(),
                code: false,
                cells: false,
                contents: false,
                column: None,
            }),
        }
    }
    // A mark set small over a line, as a question over an equals sign, is part of a formula in it.
    let mut whole: Vec<Row> = Vec::with_capacity(rows.len());
    for row in rows {
        match whole.last_mut() {
            Some(above) if row.baseline - above.baseline < row.size * 0.95 && above.size < row.size * 0.8 && within(above.rect, row.rect) => {
                above.rect = union(above.rect, row.rect);
                (above.baseline, above.size, above.odd) = (row.baseline, row.size, true);
                above.kept = std::mem::replace(&mut above.lines, row.lines);
                above.lines.extend(&above.kept);
            }
            _ => whole.push(row),
        }
    }
    let mut rows = whole;
    for row in &mut rows {
        row.lines.sort_by(|a, b| left(raw, *a).total_cmp(&left(raw, *b)));
        // An index after a letter alone, and dots as formulas set them, are mathematics.
        let texts: Vec<(&str, bool)> =
            row.lines.iter().filter_map(|i| raw.lines.get(*i)).map(|(l, _)| (l.text.trim(), (l.size as f32) < 0.8 * row.size)).collect();
        row.code = row.lines.iter().filter_map(|i| raw.lines.get(*i)).filter(|(l, _)| !l.text.trim().is_empty()).all(|(l, _)| program(&l.base_font));
        row.odd |= texts.iter().any(|(t, _)| t.contains(":::") || t.contains(";:"));
        let turned = row.lines.iter().filter_map(|i| raw.lines.get(*i)).any(|(l, _)| l.angle.abs() > 0.5);
        row.odd |= texts.windows(2).any(|pair| {
            let [(a, _), (b, small)] = pair else { return false };
            let lone = a.rsplit(|c: char| !c.is_alphabetic()).next().is_some_and(|w| w.chars().count() == 1);
            *small && lone && !b.starts_with(['º', 'ª', 'o', 'a'])
        });
        if row.odd && !turned && !row.code {
            amid_words(raw, row, worded);
        }
    }
    rows
}

/// Finds the symbols of a line of prose, which stay as the page draws them while the words around them are set anew.
fn amid_words(raw: &Raw, row: &mut Row, worded: Option<&[String]>) {
    let of = |i: usize| raw.lines.get(i);
    let symbol = |i: usize| {
        of(i).is_some_and(|(l, _)| {
            unknown(l, worded) && (mathematical(&l.base_font) || !l.text.chars().all(|c| c.is_ascii_digit() || c.is_whitespace()))
        })
    };
    let mut kept: Vec<usize> = row.lines.iter().copied().filter(|i| row.kept.contains(i) || symbol(*i)).collect();
    // A line that says all but a few of its characters keeps only the words with those.
    let apart = |i: &usize| {
        of(*i).is_some_and(|(l, _)| {
            let words = l.text.split_whitespace();
            let (all, odd) = words.fold((0, 0), |(all, odd), w| (all + 1, odd + usize::from(!settable(w))));
            let glyphs = || l.text.chars().filter(|c| !c.is_whitespace()).count();
            (l.words.len() == all || l.words.len() == glyphs())
                && odd * 4 <= all
                && l.decodable
                && !mathematical(&l.base_font)
                && !l.base_font.is_empty()
        })
    };
    kept.retain(|i| !apart(i) || row.kept.contains(i));
    // What stands over or under a symbol is part of it.
    loop {
        let over = |i: &usize| {
            let Some((_, r)) = of(*i) else { return false };
            kept.iter().filter_map(|k| of(*k)).any(|(_, k)| r[2].min(k[2]) - r[0].max(k[0]) > 0.3 * (r[2] - r[0]).min(k[2] - k[0]))
        };
        let more: Vec<usize> = row.lines.iter().copied().filter(|i| !kept.contains(i) && over(i)).collect();
        if more.is_empty() {
            break;
        }
        kept.extend(more);
    }
    let words = row.lines.iter().filter(|i| !kept.contains(i)).filter_map(|i| of(*i));
    let (wide, letters) = words.fold((0.0, 0), |(w, n), (l, r)| (w + r[2] - r[0], n + l.text.chars().filter(|c| c.is_alphabetic()).count()));
    if letters >= 12 && wide > 0.5 * (row.rect[2] - row.rect[0]) {
        row.odd = false;
        row.kept = kept;
    }
}

/// Whether the page doesn't say the characters of `line`, or they are in a script the view can't set.
fn unknown(line: &PageLine, worded: Option<&[String]>) -> bool {
    let symbols = line.base_font.is_empty() && worded.is_some_and(|fonts| !fonts.contains(&line.font));
    symbols || !line.decodable || mathematical(&line.base_font) || !settable(&line.text)
}

/// The gaps of a row that part columns or cells, each from where a stretch ends to where the next starts.
fn gaps(raw: &Raw, row: &Row) -> Vec<[f32; 2]> {
    let text = |i: usize| raw.lines.get(i).map_or("", |(l, _)| l.text.as_str());
    let pairs = row.lines.windows(2).filter_map(|pair| {
        let [a, b] = pair else { return None };
        let (from, to) = (raw.lines.get(*a).map_or(0.0, |(_, r)| r[2]), left(raw, *b));
        (to - from > (row.size * 1.1).max(8.0) && !leads(text(*a)) && !leads(text(*b))).then_some([from, to])
    });
    pairs.collect()
}

/// A gutter between two columns, and the stretch of the page it runs down.
struct Gutter {
    gap: [f32; 2],
    from: f32,
    to: f32,
}

/// Where text on both sides of a gap runs down the page in columns of prose. The gaps between the cells of a table are
/// none, as a narrow column beside them tells.
fn gutters(raw: &Raw, rows: &[Row], leading: f32) -> Vec<Gutter> {
    let all: Vec<(usize, [f32; 2])> = rows.iter().enumerate().flat_map(|(i, r)| gaps(raw, r).into_iter().map(move |g| (i, g))).collect();
    let mut taken = vec![false; all.len()];
    let wide = rows.iter().map(|r| r.rect[2]).fold(0.0, f32::max) - rows.iter().map(|r| r.rect[0]).fold(f32::MAX, f32::min);
    let mut out: Vec<Gutter> = Vec::new();
    for start in 0..all.len() {
        let Some((first, gap)) = all.get(start).copied().filter(|_| !taken.get(start).copied().unwrap_or(true)) else { continue };
        let (mut shared, mut members, mut last) = (gap, vec![start], first);
        for (at, (row, gap)) in all.iter().enumerate().skip(start + 1) {
            let both = [shared[0].max(gap[0]), shared[1].min(gap[1])];
            let (Some(above), Some(here)) = (rows.get(last), rows.get(*row)) else { continue };
            let near = here.baseline - above.baseline < leading * 6.0;
            if near && *row != last && !taken.get(at).copied().unwrap_or(true) && both[1] - both[0] > here.size * 0.6 {
                (shared, last) = (both, *row);
                members.push(at);
            }
        }
        let (Some(top), Some(bottom)) = (rows.get(first), rows.get(last)) else { continue };
        // The stretch on each side of the gap, in the rows that have it.
        let sides = members.iter().filter_map(|m| all.get(*m)).filter_map(|(row, gap)| {
            let row = rows.get(*row)?;
            let others = gaps(raw, row);
            let start = others.iter().filter(|g| g[1] < gap[0]).map(|g| g[1]).fold(row.rect[0], f32::max);
            let end = others.iter().filter(|g| g[0] > gap[1]).map(|g| g[0]).fold(row.rect[2], f32::min);
            Some((gap[0] - start, end - gap[1]))
        });
        let (before, after): (Vec<f32>, Vec<f32>) = sides.unzip();
        let least = median(before).unwrap_or(0.0).min(median(after).unwrap_or(0.0));
        if members.len() >= 3 && least > wide * 0.2 {
            members.iter().for_each(|m| taken.iter_mut().skip(*m).take(1).for_each(|t| *t = true));
            out.push(Gutter { gap: shared, from: top.rect[1], to: bottom.rect[3] });
        }
    }
    out
}

/// Parts the rows that run across columns into one for each, and marks those of tables and of contents.
fn in_columns(raw: &Raw, rows: Vec<Row>, leading: f32) -> Vec<Row> {
    let gutters = gutters(raw, &rows, leading);
    let page = rows.iter().map(|r| r.rect).reduce(union).unwrap_or([0.0; 4]);
    let mut out: Vec<Row> = Vec::with_capacity(rows.len());
    for row in rows {
        let middle = (row.rect[1] + row.rect[3]) / 2.0;
        let mut beside: Vec<(usize, &Gutter)> = gutters.iter().enumerate().filter(|(_, g)| middle > g.from && middle < g.to).collect();
        beside.sort_by(|a, b| a.1.gap[0].total_cmp(&b.1.gap[0]));
        // A line that runs over a gutter belongs to the whole page.
        let across = row.lines.iter().filter_map(|i| raw.lines.get(*i)).any(|(_, r)| {
            let over = |g: &Gutter| r[0] < g.gap[0] - 1.0 && r[2] > g.gap[1] + 1.0;
            beside.iter().any(|(_, g)| over(g))
        });
        if beside.is_empty() || across {
            out.push(row);
            continue;
        }
        let edges: Vec<f32> = beside.iter().map(|(_, g)| (g.gap[0] + g.gap[1]) / 2.0).collect();
        for nth in 0..=beside.len() {
            let from = nth.checked_sub(1).and_then(|n| beside.get(n)).map_or(page[0], |(_, g)| g.gap[1]);
            let to = beside.get(nth).map_or(page[2], |(_, g)| g.gap[0]);
            let holds = |x: f32| nth.checked_sub(1).and_then(|n| edges.get(n)).is_none_or(|e| x > *e) && edges.get(nth).is_none_or(|e| x <= *e);
            let lines: Vec<usize> =
                row.lines.iter().copied().filter(|i| raw.lines.get(*i).is_some_and(|(_, r)| holds((r[0] + r[2]) / 2.0))).collect();
            let Some(rect) = lines.iter().filter_map(|i| raw.lines.get(*i)).map(|(_, r)| *r).reduce(union) else { continue };
            let number = beside.first().map_or(0, |(at, _)| at + 1) * 16 + nth;
            out.push(Row { rect, lines, column: Some((number, [from, to])), kept: row.kept.clone(), ..row });
        }
    }
    let text = |i: &usize| raw.lines.get(*i).map_or("", |(l, _)| l.text.trim());
    for row in &mut out {
        row.contents = row.lines.iter().any(|i| leads(text(i))) || {
            let numbered = row.lines.last().is_some_and(|i| is_number(text(i)));
            numbered && gaps(raw, row).len() == 1 && row.lines.first().is_some_and(|i| text(i).chars().any(char::is_alphabetic))
        };
        row.cells = !row.contents && !row.odd && !gaps(raw, row).is_empty();
    }
    // One line with a gap is a line with a gap.
    let cells: Vec<bool> = out.iter().map(|r| r.cells || r.contents).collect();
    for (at, row) in out.iter_mut().enumerate() {
        let near = |to: Option<usize>| to.and_then(|to| cells.get(to)).copied().unwrap_or(false);
        row.cells &= near(at.checked_sub(1)) || near(Some(at + 1));
    }
    out
}

/// Whether `inner` lies between the sides of `outer`.
fn within(inner: Rect, outer: Rect) -> bool {
    inner[0] >= outer[0] - 1.0 && inner[2] <= outer[2] + 1.0
}

fn left(raw: &Raw, i: usize) -> f32 {
    raw.lines.get(i).map_or(0.0, |(_, r)| r[0])
}

/// A typeface of formulas, by its name.
fn mathematical(font: &str) -> bool {
    let name = font.rsplit('+').next().unwrap_or(font).to_ascii_lowercase();
    ["cmmi", "cmsy", "cmex", "msam", "msbm", "math", "symbol", "mt-extra", "mtextra", "stix-ext"]
        .iter()
        .any(|m| name.starts_with(m) || name.contains("math"))
}

/// Whether the font sets programs and what computers print, whose columns and spaces mean something.
fn program(font: &str) -> bool {
    let name = font.rsplit('+').next().unwrap_or(font).to_ascii_lowercase();
    ["courier", "consolas", "menlo", "monaco", "cmtt", "inconsolata", "mono"].iter().any(|m| name.contains(m)) && !name.contains("monotype")
}

/// Whether the view sets this text right: a script written left to right, one character after another.
fn settable(text: &str) -> bool {
    !text.chars().any(|c| {
        matches!(u32::from(c), 0x0590..=0x109F | 0x1100..=0x11FF | 0x1780..=0x18AF | 0x2E80..=0xD7FF | 0xE000..=0xFAFF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0xFFFD | 0x1D400..=0x1D7FF)
    })
}

fn row_text(raw: &Raw, row: &Row) -> String {
    let lines = row.lines.iter().filter_map(|i| raw.lines.get(*i));
    let initial = |r: &Rect| raw.initials.iter().find(|i| i.line == *r).map_or("", |i| i.letter.text.trim());
    lines.map(|(l, r)| format!("{}{}", initial(r), l.text.trim())).collect::<Vec<_>>().join(" ")
}

/// Text with its figures left out, which a header shares from page to page.
fn without_figures(text: &str) -> String {
    let words = text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase());
    words.filter(|w| !w.is_empty() && !roman(w)).collect::<Vec<_>>().join(" ")
}

fn roman(word: &str) -> bool {
    !word.is_empty() && word.len() <= 8 && word.chars().all(|c| matches!(c.to_ascii_lowercase(), 'i' | 'v' | 'x' | 'l' | 'c'))
}

/// A page's number, alone or between dashes.
fn is_number(text: &str) -> bool {
    let core = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | '.' | '[' | ']' | '(' | ')' | '|'));
    !core.is_empty() && core.chars().count() <= 8 && (core.chars().all(|c| c.is_ascii_digit()) || roman(core))
}

fn median(mut values: Vec<f32>) -> Option<f32> {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied()
}

/// The value `share` of the way through `values`.
fn at_share(values: &mut [f32], share: f32) -> Option<f32> {
    values.sort_by(f32::total_cmp);
    values.get(((values.len().saturating_sub(1)) as f32 * share) as usize).copied()
}

/// The size most characters have, in tenths of a point.
fn common_size<'a>(lines: impl Iterator<Item = &'a PageLine>) -> Option<f32> {
    let mut by: BTreeMap<i64, usize> = BTreeMap::new();
    for line in lines {
        *by.entry((line.size * 10.0).round() as i64).or_default() += line.text.chars().count();
    }
    by.into_iter().max_by_key(|(_, n)| *n).map(|(size, _)| size as f32 / 10.0)
}

impl Book {
    /// Learns how the document sets its text, from pages spread over it and those around `near`.
    pub fn learn(doc: &Document, near: usize) -> Book {
        let count = myapp_model::pages(doc).len();
        let step = (count / (SAMPLED * 2 / 3)).max(1);
        let around = near.saturating_sub(8)..near.saturating_add(9).min(count);
        // Neighbours come in pairs, as a header comes back on the next page or the one after it.
        let spread = (0..count).step_by(step * 4).flat_map(|p| [p, p + 1, p + 2, p + 3]);
        let mut pages: Vec<usize> = around.chain(spread).filter(|p| *p < count).collect();
        pages.sort_unstable();
        pages.dedup();
        let raws: Vec<(Raw, f64)> =
            pages.into_iter().take(SAMPLED * 2).filter_map(|p| Some((raw(doc, p).ok()?, myapp_model::page_at(doc, p)?.crop(doc)[3]))).collect();
        let size = common_size(raws.iter().flat_map(|(r, _)| r.lines.iter().map(|(l, _)| l))).unwrap_or(11.0).max(4.0);
        let (mut lefts, mut tops, mut rights, mut bottoms, mut leadings) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut full, mut counted) = (0usize, 0usize);
        let mut larger: BTreeMap<i64, usize> = BTreeMap::new();
        let mut marginal: HashMap<String, usize> = HashMap::new();
        for (raw, top) in &raws {
            let rows = rows(raw, *top, None);
            let height = raw.size[1];
            let mut seen = Vec::new();
            for row in &rows {
                let in_margin = row.rect[3] < height * 0.2 || row.rect[1] > height * 0.8;
                let text = without_figures(&row_text(raw, row));
                if in_margin && !text.is_empty() && !seen.contains(&text) {
                    *marginal.entry(text.clone()).or_default() += 1;
                    seen.push(text);
                }
                if row.size > size * 1.12 {
                    *larger.entry((row.size * 2.0).round() as i64).or_default() += 1;
                }
            }
            let body: Vec<&Row> = rows.iter().filter(|r| (r.size - size).abs() < size * 0.06).collect();
            for pair in body.windows(2) {
                if let [a, b] = pair {
                    leadings.push(b.baseline - a.baseline);
                }
            }
            // A page of text, not a title page: its text says where the book puts it.
            if body.len() >= 8 {
                let edge = at_share(&mut body.iter().map(|r| r.rect[2]).collect::<Vec<_>>(), 0.6).unwrap_or(0.0);
                full += body.iter().filter(|r| (r.rect[2] - edge).abs() < 1.5).count();
                counted += body.len();
                lefts.push(body.iter().map(|r| r.rect[0]).fold(f32::INFINITY, f32::min));
                rights.push(body.iter().map(|r| r.rect[2]).fold(0.0, f32::max));
                let inside: Vec<&&Row> = body.iter().filter(|r| marginal.get(&without_figures(&row_text(raw, r))).is_none_or(|n| *n < 2)).collect();
                tops.extend(inside.first().map(|r| r.rect[1]));
                bottoms.extend(inside.last().map(|r| r.rect[3]));
            }
        }
        let mut named: HashMap<&str, usize> = HashMap::new();
        let mut samples = Vec::new();
        for (raw, _) in &raws {
            for (line, rect) in raw.lines.iter().filter(|(l, _)| (l.size as f32 - size).abs() < size * 0.06) {
                *named.entry(line.base_font.as_str()).or_default() += line.text.chars().count();
                let text = line.text.trim();
                if line.decodable && line.angle.abs() < 0.5 && !leads(text) && text.split_whitespace().count() > 4 {
                    samples.push((text.to_owned(), rect[2] - rect[0], line.size as f32));
                }
            }
        }
        // From all over the book.
        let samples: Vec<_> = samples.iter().step_by((samples.len() / SAMPLES).max(1)).take(SAMPLES).cloned().collect();
        let font = named.into_iter().max_by_key(|(name, n)| (*n, std::cmp::Reverse(*name))).map(|(name, _)| name.to_owned()).unwrap_or_default();
        let mut spoken: HashMap<String, (usize, usize)> = HashMap::new();
        for (line, _) in raws.iter().flat_map(|(r, _)| &r.lines).filter(|(l, _)| l.base_font.is_empty()) {
            let n = spoken.entry(line.font.clone()).or_default();
            *n = (n.0 + line.text.chars().filter(|c| c.is_alphabetic()).count(), n.1 + line.text.split_whitespace().count());
        }
        let worded = spoken.into_iter().filter(|(_, (letters, words))| *letters as f32 > *words as f32 * 2.2).map(|(font, _)| font).collect();
        let page = raws.first().map_or([612.0, 792.0], |(r, _)| r.size);
        let usual = [page[0] * 0.12, page[1] * 0.1, page[0] * 0.88, page[1] * 0.9];
        let frame = [
            at_share(&mut lefts, 0.3).unwrap_or(usual[0]),
            at_share(&mut tops, 0.2).unwrap_or(usual[1]),
            at_share(&mut rights, 0.7).unwrap_or(usual[2]),
            at_share(&mut bottoms, 0.8).unwrap_or(usual[3]),
        ];
        leadings.retain(|l| *l > size * 0.9 && *l < size * 3.0);
        let running = marginal.into_iter().filter(|(_, n)| *n >= 2).map(|(text, _)| text).collect();
        let headings = larger.into_keys().rev().map(|s| s as f32 / 2.0).collect();
        let leading = median(leadings).unwrap_or(size * 1.3);
        Book { size, frame, leading, justified: full * 5 > counted * 2, headings, worded, running, font, samples }
    }

    /// Whether a box stands where the header is, and where the footer is.
    fn zones(&self, rect: Rect, height: f32) -> (bool, bool) {
        let (top, bottom) = (self.frame[1] + self.size * 0.3, self.frame[3] - self.size * 0.3);
        (rect[3] < (height * MARGIN_ZONE).max(top), rect[1] > (height * (1.0 - MARGIN_ZONE)).min(bottom))
    }

    /// The part a line plays in the page's margin, for a line that stands in the margin's zone.
    fn margin_role(&self, text: &str, rect: Rect, size: f32, height: f32, gap: f32) -> Option<Role> {
        let (above, below) = self.zones(rect, height);
        if !above && !below {
            return None;
        }
        if is_number(text) && gap > self.leading * 0.25 {
            return Some(Role::PageNumber);
        }
        let words = without_figures(text);
        let comes_back = !words.is_empty() && self.running.contains(&words);
        let apart = gap > self.leading * 0.75 && size < self.size * 1.12 && text.chars().count() < 90;
        let outside = if above { rect[3] <= self.frame[1] + self.size * 0.5 } else { rect[1] >= self.frame[3] - self.size * 0.5 };
        (comes_back || (apart && outside)).then_some(if above { Role::Header } else { Role::Footer })
    }

    /// The part a paragraph of the text plays, by how it is set.
    fn text_role(&self, size: f32, bold: bool, short: bool) -> Role {
        let ratio = size / self.size;
        if ratio >= 1.12 && short {
            // The largest sizes of the book are its titles; a book with one size of heading has chapters.
            let rank = self.headings.iter().position(|s| (s - size).abs() < 0.6).unwrap_or(self.headings.len());
            return if ratio >= 1.55 || (rank == 0 && ratio >= 1.35) {
                Role::Title
            } else if ratio >= 1.25 {
                Role::Heading
            } else {
                Role::Subheading
            };
        }
        if bold && short && ratio > 0.92 {
            return Role::Subheading;
        }
        if ratio < 0.92 { Role::Note } else { Role::Body }
    }
}

/// The boxes of pictures and drawings, those that touch as one; or why the page can't be set over them.
fn figures(doc: &Document, page: usize, size: [f32; 2], rows: &[Row]) -> Result<Vec<(Rect, bool)>, Reason> {
    let crop = myapp_model::page_at(doc, page).ok_or(Reason::Unread)?.crop(doc);
    let sheet: Rect = [0.0, 0.0, size[0], size[1]];
    let clip = |r: Rect| [r[0].max(0.0), r[1].max(0.0), r[2].min(size[0]), r[3].min(size[1])];
    let area = |r: Rect| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let mut out: Vec<(Rect, f32)> = Vec::new();
    for image in myapp_edit::reading_images(doc, page).map_err(|_| Reason::Unread)? {
        let r = clip(view(crop, image.visible_rect.unwrap_or(image.rect)));
        if area(r) > 0.6 * area(sheet) {
            return Err(if rows.is_empty() { Reason::NoText } else { Reason::Behind });
        }
        // A rule drawn as a picture is a rule.
        out.push((r, if r[3] - r[1] < 4.0 { 0.0 } else { area(r) }));
    }
    for drawing in myapp_edit::page_drawings(doc, page).map_err(|_| Reason::Unread)? {
        let r = clip(view(crop, drawing.rect));
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        // The page's own ground is replaced by the paper chosen.
        if drawing.white || w < 0.0 || h < 0.0 || area(r) > 0.85 * area(sheet) {
            continue;
        }
        // The line under a link, or through struck text.
        let marks_text = h < 3.0 && rows.iter().any(|row| row.rect[0] < r[2] && r[0] < row.rect[2] && r[1] > row.rect[1] && r[1] < row.rect[3] + 2.0);
        if !marks_text {
            out.push((r, 0.0));
        }
    }
    // Shapes that touch, or nearly, are one figure.
    let near = median(rows.iter().map(|r| r.size).collect()).unwrap_or(10.0);
    let mut joined: Vec<(Rect, f32)> = Vec::new();
    for (r, drawn) in out {
        let (mut whole, mut picture) = (r, drawn);
        while let Some(at) = joined.iter().position(|(o, _)| meet(grown(*o, near), grown(whole, 0.1))) {
            let (other, pictured) = joined.swap_remove(at);
            (whole, picture) = (union(whole, other), picture + pictured);
        }
        joined.push((whole, picture));
    }
    // Specks draw nothing worth keeping.
    joined.retain(|(r, _)| (r[2] - r[0]).max(r[3] - r[1]) > 6.0);
    // A figure is a picture when one takes much of it; else it is drawn in the paper's colours.
    Ok(joined.into_iter().map(|(r, pictured)| (r, pictured > 0.3 * area(r))).collect())
}

fn grown(r: Rect, by: f32) -> Rect {
    [r[0] - by, r[1] - by, r[2] + by, r[3] + by]
}

/// Why a page couldn't be read.
enum Halt {
    For(Reason),
    /// Lines that share their place with something kept as the page draws it, and must be kept with it.
    Clash(Vec<Rect>),
}

impl From<Reason> for Halt {
    fn from(reason: Reason) -> Self {
        Halt::For(reason)
    }
}

impl Sheet {
    /// Reads page `page` (0-based) of a book set as `book` says; or why it stays as it is.
    pub fn read(doc: &Document, page: usize, book: &Book, fixes: &[Fix]) -> Result<Sheet, Reason> {
        let raw = raw(doc, page)?;
        let mut kept: Vec<Rect> = Vec::new();
        // Keeping a line can bring another into the way.
        for _ in 0..6 {
            match Self::keeping(doc, page, book, fixes, &raw, &kept) {
                Ok(sheet) => return Ok(sheet),
                Err(Halt::For(reason)) => return Err(reason),
                Err(Halt::Clash(lines)) => kept.extend(lines),
            }
        }
        Err(Reason::Behind)
    }

    /// Reads a page whose lines at `kept` stay as the page draws them.
    fn keeping(doc: &Document, page: usize, book: &Book, fixes: &[Fix], raw: &Raw, kept: &[Rect]) -> Result<Sheet, Halt> {
        if !raw.whole {
            return Err(Reason::Unread.into());
        }
        if raw.lines.is_empty() {
            return Err(Reason::NoText.into());
        }
        let top = myapp_model::page_at(doc, page).ok_or(Reason::Unread)?.crop(doc)[3];
        let mut rows = in_columns(raw, rows(raw, top, Some(&book.worded)), book.leading);
        for row in &mut rows {
            row.odd |= kept.contains(&row.rect);
        }
        let mut figures = figures(doc, page, raw.size, &rows)?;
        let inside = |figures: &[(Rect, bool)], row: &Row| figures.iter().any(|(f, _)| holds(grown(*f, 4.0), row.rect));
        let within = rows.iter().filter(|r| inside(&figures, r)).count();
        if within * 5 > rows.len() * 2 && rows.len() > 4 {
            return Err(Reason::Behind.into());
        }
        // Words in a figure are part of it.
        for row in rows.iter().filter(|r| inside(&figures, r)).map(|r| r.rect).collect::<Vec<_>>() {
            if let Some((f, _)) = figures.iter_mut().find(|(f, _)| holds(grown(*f, 4.0), row)) {
                *f = union(*f, row);
            }
        }
        rows.retain(|r| !inside(&figures, r));
        // A picture that covers part of a line can't be cut out without it.
        let cut = |f: &Rect, r: &Row| meet(*f, r.rect) && f[3].min(r.rect[3]) - f[1].max(r.rect[1]) > r.size * 0.3;
        let covered: Vec<Rect> = rows.iter().filter(|r| !r.odd && figures.iter().any(|(f, picture)| *picture && cut(f, r))).map(|r| r.rect).collect();
        if !covered.is_empty() {
            return Err(Halt::Clash(covered));
        }
        // A line a drawing reaches into, as a boxed figure in a formula does, goes with it.
        for row in rows.iter_mut().filter(|r| !r.cells && !r.contents) {
            let shared = |f: &Rect| f[3].min(row.rect[3]) - f[1].max(row.rect[1]);
            row.odd |= figures.iter().any(|(f, _)| f[3] - f[1] > 3.0 && meet(*f, row.rect) && shared(f) > row.size * 0.45);
        }
        let height = raw.size[1];
        // Where each line can be cut from the page without its neighbours' words.
        let cuts: Vec<(Rect, Rect)> =
            rows.iter().map(|r| ([r.rect[0], r.baseline - r.size * 0.92, r.rect[2], r.baseline + r.size * 0.28], r.rect)).collect();
        // Too many lines in the book's own type among those set anew make a page of two books.
        let odd = rows.iter().filter(|r| r.odd).count();
        if odd * 2 > rows.len()
            || rows.iter().filter(|r| r.odd && r.rect[2] - r.rect[0] > (book.frame[2] - book.frame[0]) * 0.8).count() * 10 > rows.len() * 3
        {
            return Err(Reason::Script.into());
        }

        let mut blocks: Vec<Block> = figures
            .iter()
            .map(|(f, picture)| Block {
                rect: *f,
                role: Role::Original,
                content: Content::Original { picture: *picture },
                size: book.size,
                like: "figure".into(),
                own: own(page, *f, ""),
                look: None,
            })
            .collect();
        // The margins' lines, from the outside in.
        let mut body: Vec<Row> = Vec::new();
        let baselines: Vec<Rect> = rows.iter().map(|r| r.rect).collect();
        for (i, row) in rows.into_iter().enumerate() {
            let text = row_text(raw, &row);
            let above = book.zones(row.rect, height).0;
            let next = if above {
                baselines.get(i + 1).map(|n| n[1] - row.rect[3])
            } else {
                i.checked_sub(1).and_then(|p| baselines.get(p)).map(|p| row.rect[1] - p[3])
            };
            let outermost = if above { i < 2 } else { i + 2 >= baselines.len() };
            let role = outermost.then(|| book.margin_role(&text, row.rect, row.size, height, next.unwrap_or(f32::INFINITY))).flatten();
            match role {
                Some(role) if !row.odd => blocks.extend(margin_blocks(raw, &row, role, page, book)),
                _ => body.push(row),
            }
        }
        if body.is_empty() && blocks.iter().all(|b| b.role.in_margin()) {
            return Err(Reason::NoText.into());
        }
        // Each column is read down before the next one.
        let mut columns: Vec<(Option<Column>, Vec<Row>)> = Vec::new();
        for row in body {
            match columns.iter_mut().find(|(column, _)| column.map(|c| c.0) == row.column.map(|c| c.0)) {
                Some((_, rows)) => rows.push(row),
                None => columns.push((row.column, vec![row])),
            }
        }
        for (column, rows) in columns {
            blocks.extend(paragraphs(raw, rows, book, page, column.map(|c| c.1)));
        }
        blocks.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
        let mut blocks = whole_originals(blocks);
        name_captions(&mut blocks, book);
        for block in blocks.iter_mut().filter(|b| matches!(b.content, Content::Original { .. })) {
            let [left, mut top, right, mut bottom] = block.rect;
            let middle = (top + bottom) / 2.0;
            // The lines of other paragraphs it reaches into.
            let mine = |c: &Rect| holds(block.rect, *c) && c[0] >= left - 6.0 && c[2] <= right + 6.0;
            let others: Vec<&(Rect, Rect)> = cuts.iter().filter(|(c, _)| meet(*c, block.rect) && !mine(c)).collect();
            for (c, _) in &others {
                if (c[1] + c[3]) / 2.0 < middle {
                    top = top.max(c[3]);
                } else {
                    bottom = bottom.min(c[1]);
                }
            }
            // Never through one of its own lines: what it reaches into stays with it.
            let through = |c: &Rect| c[1] + (c[3] - c[1]) * 0.3 < top || c[3] - (c[3] - c[1]) * 0.3 > bottom;
            if cuts.iter().any(|(c, _)| mine(c) && through(c)) {
                return Err(Halt::Clash(others.into_iter().map(|(_, row)| *row).collect()));
            }
            if bottom > top + 1.0 {
                (block.rect[1], block.rect[3]) = (top, bottom);
            }
        }
        // What is kept and what is set again must not share a line, or words would show twice or cut.
        let text = |b: &&Block| matches!(b.content, Content::Text(_));
        let shared = |a: &Block, r: Rect, size: f32| meet(a.rect, r) && a.rect[3].min(r[3]) - a.rect[1].max(r[1]) > size * 0.5;
        let runs = |b: &Block| -> Vec<Rect> {
            let Content::Text(p) = &b.content else { return Vec::new() };
            p.lines.iter().flat_map(|l| &l.runs).map(|r| [r.rect[0] + 1.0, r.rect[1], r.rect[2] - 1.0, r.rect[3]]).collect()
        };
        let originals: Vec<&Block> = blocks.iter().filter(|b| !text(b)).collect();
        let sharing = |b: &&Block| runs(b).iter().any(|r| originals.iter().any(|kept| shared(kept, *r, b.size)));
        let clash: Vec<Rect> = blocks.iter().filter(text).filter(sharing).flat_map(|b| b.rows()).collect();
        if !clash.is_empty() {
            return Err(Halt::Clash(clash));
        }
        for block in &mut blocks {
            // What the reader said of this one goes before what they said of all like it.
            let said = |key: &str| fixes.iter().rev().find(|f| f.key == key);
            if let Some(fix) = said(&block.own).or_else(|| said(&block.like))
                && matches!(block.content, Content::Text(_))
            {
                (block.role, block.look) = (fix.role, fix.look.clone());
            }
        }
        Ok(Sheet { size: raw.size, blocks, book: book.clone() })
    }
}

/// Text set small right under or over a figure or a table is its caption, as is a short text that says so.
fn name_captions(blocks: &mut [Block], book: &Book) {
    let shown: Vec<Rect> =
        blocks.iter().filter(|b| matches!(b.role, Role::Original | Role::Table) && b.rect[3] - b.rect[1] > 24.0).map(|b| b.rect).collect();
    for block in blocks.iter_mut().filter(|b| matches!(b.role, Role::Note | Role::Body)) {
        let Content::Text(paragraph) = &block.content else { continue };
        let text = paragraph.text();
        let start = text.split_whitespace().next().unwrap_or_default().trim_end_matches(['.', ':']).to_lowercase();
        let says = ["figure", "fig", "table", "figura", "tabela", "quadro", "gráfico", "imagem"].contains(&start.as_str());
        let r = block.rect;
        let beside = shown.iter().any(|f| {
            let gap = (r[1] - f[3]).max(f[1] - r[3]);
            gap > -2.0 && gap < book.leading * 1.8 && f[0] < r[2] && r[0] < f[2]
        });
        if beside && (block.role == Role::Note || says) && text.chars().count() < 400 {
            block.role = Role::Caption;
        }
    }
}

/// Joins the stretches kept as they are that share lines of the page, so none is drawn twice.
fn whole_originals(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::with_capacity(blocks.len());
    for block in blocks {
        let Content::Original { picture } = block.content else {
            out.push(block);
            continue;
        };
        let shares = |b: &&mut Block| matches!(b.content, Content::Original { .. }) && meet(b.rect, grown(block.rect, -1.0));
        match out.iter_mut().rev().take(3).find(shares) {
            Some(other) => {
                other.rect = union(other.rect, block.rect);
                if picture {
                    other.content = Content::Original { picture };
                }
            }
            None => out.push(block),
        }
    }
    out
}

fn own(page: usize, rect: Rect, text: &str) -> String {
    let start: String = text.chars().filter(|c| c.is_alphanumeric()).take(24).collect();
    format!("{page}:{}:{start}", rect[1].round())
}

fn like(row: &Row, raw: &Raw, zone: &str) -> String {
    let line = row.lines.iter().filter_map(|i| raw.lines.get(*i)).map(|(l, _)| l).max_by(|a, b| a.size.total_cmp(&b.size));
    let (bold, italic) = line.map_or((false, false), |l| (l.bold, l.italic));
    format!("{zone}:{:.1}:{}{}", row.size, if bold { "b" } else { "" }, if italic { "i" } else { "" })
}

/// A header with the page's number at one end is two parts.
fn margin_blocks(raw: &Raw, row: &Row, role: Role, page: usize, book: &Book) -> Vec<Block> {
    let words = words_of(raw, row);
    let mut groups: Vec<Vec<Vec<Piece>>> = Vec::new();
    for word in words {
        let text: String = word.iter().map(|p| p.text.as_str()).collect();
        let gap = groups.last().and_then(|g| g.last()).and_then(|w| reach(w)).zip(reach(&word)).map_or(0.0, |(a, b)| b[0] - a[2]);
        let split = groups.is_empty() || gap > row.size * 1.6 || (is_number(&text) && gap > row.size * 0.8);
        if split {
            groups.push(vec![word]);
        } else if let Some(last) = groups.last_mut() {
            last.push(word);
        }
    }
    let sheet = raw.size[0];
    groups
        .into_iter()
        .filter_map(|words| {
            let rect = words.iter().filter_map(|w| reach(w)).reduce(union)?;
            let text = words.iter().map(|w| w.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" ");
            let role = if is_number(&text) { Role::PageNumber } else { role };
            let middle = (rect[0] + rect[2]) / 2.0;
            let centred = (middle - sheet / 2.0).abs() < sheet * 0.06;
            let runs = vec![Run { words, rect, leader: false }];
            let lines = vec![Line { baseline: row.baseline, size: row.size, rect, runs }];
            let column = [book.frame[0], book.frame[2]];
            let paragraph = Paragraph { lines, centred, right: !centred && middle > sheet / 2.0, indented: false, column, initial: 0 };
            let zone = if role == Role::PageNumber { "number" } else { "margin" };
            let (like, own) = (like(row, raw, zone), own(page, rect, &text));
            Some(Block { rect, role, content: Content::Text(paragraph), size: row.size, like, own, look: None })
        })
        .collect()
}

/// The box of a word.
fn reach(word: &[Piece]) -> Option<Rect> {
    word.iter().flat_map(|p| &p.from).copied().reduce(union)
}

/// A row's words in the runs that stand together.
fn line_of(raw: &Raw, row: &Row) -> Line {
    let mut runs: Vec<Run> = Vec::new();
    let wide = row.size * 1.1;
    let text = |word: &[Piece]| word.iter().map(|p| p.text.as_str()).collect::<String>();
    let dots = |word: &[Piece]| text(word).chars().all(is_dot);
    let words = words_of(raw, row);
    for group in words.chunk_by(|a, b| dots(a) == dots(b)) {
        let leader = leads(&group.iter().map(|w| text(w)).collect::<String>());
        let mut starts = true;
        for word in group {
            let Some(rect) = reach(word) else { continue };
            // Dots too few to lead anywhere are a stop, which stands by its word.
            let joins = runs.last().is_some_and(|r| r.leader == leader && (leader && !starts || !leader && rect[0] - r.rect[2] <= wide));
            starts = false;
            match runs.last_mut().filter(|_| joins) {
                Some(run) => {
                    run.rect = union(run.rect, rect);
                    run.words.push(word.clone());
                }
                None => runs.push(Run { words: vec![word.clone()], rect, leader }),
            }
        }
    }
    Line { baseline: row.baseline, size: row.size, rect: row.rect, runs }
}

/// The words of a row, left to right, each in its styles.
fn words_of(raw: &Raw, row: &Row) -> Vec<Vec<Piece>> {
    let mut words: Vec<Vec<Piece>> = Vec::new();
    // Where the line before ended, and whether a space came after it.
    let mut before: Option<(f32, bool)> = None;
    for (index, (line, rect)) in row.lines.iter().filter_map(|i| Some((*i, raw.lines.get(*i)?))) {
        let size = line.size as f32;
        let shift = (size < 0.8 * row.size).then(|| ((rect[3] - row.baseline) / row.size - 0.05).mul_add(-1.0, 0.0).clamp(-0.25, 0.45));
        let parts: Vec<&str> = line.text.split_whitespace().collect();
        let boxes = word_boxes(line, *rect, &parts);
        let exact = line.words.len() == parts.len();
        let kept = row.kept.contains(&index);
        let color = printed(line.color);
        // The marks of programs are set in their typeface even in a line of prose.
        let mono = program(&line.base_font);
        for (k, (part, from)) in parts.iter().zip(boxes).enumerate() {
            let link = raw.links.iter().any(|l| holds(*l, from));
            // How far under the line's own a symbol reaches.
            let kept = kept || !settable(part);
            let shift = if kept { Some(from[3] - row.baseline) } else { shift };
            let (text, from_all) = ((*part).to_owned(), vec![from]);
            let piece = Piece { text, from: from_all, bold: line.bold, italic: line.italic, mono, shift, link, color, kept };
            // Some lines hold a space where the page draws none, after two letters joined in one.
            let joined = k.checked_sub(1).and_then(|p| parts.get(p)).is_some_and(|p| ["fi", "fl", "ff"].iter().any(|l| p.ends_with(l)));
            let touching = joined && exact && !line.base_font.is_empty() && before.is_some_and(|(end, _)| from[0] - end < 0.05 * size);
            let glued = touching
                || k == 0
                    && !line.text.starts_with(char::is_whitespace)
                    && before.is_some_and(|(end, space)| !space && from[0] - end < 0.16 * row.size);
            let within = kept.then(|| words.last_mut().and_then(|w| w.last_mut())).flatten().filter(|p| p.kept);
            if let Some((other, r)) = within.and_then(|p| p.from.first().copied().map(|r| (p, r))).filter(|(_, r)| from[0] < r[2]) {
                let whole = union(r, from);
                (other.from, other.shift) = (vec![whole], Some(whole[3] - row.baseline));
                before = Some((whole[2], true));
                continue;
            }
            before = Some((from[2], true));
            if let Some(initial) = raw.initials.iter().find(|i| k == 0 && i.line == *rect) {
                let l = &initial.letter;
                let (text, from) = (l.text.trim().to_owned(), vec![initial.rect]);
                let first = Piece { text, from, bold: line.bold, italic: line.italic, mono: false, shift: None, link: false, color, kept: false };
                words.push(vec![first, piece]);
                continue;
            }
            match words.last_mut().filter(|_| glued) {
                Some(word) => word.push(piece),
                None => words.push(vec![piece]),
            }
        }
        before = Some((rect[2], line.text.ends_with(char::is_whitespace)));
    }
    words
}

/// The colour text is printed in, when it is one: black, white and the greys follow the paper.
fn printed(color: [f64; 3]) -> Option<[u8; 3]> {
    let (least, most) = color.iter().fold((1.0f64, 0.0f64), |(a, b), v| (a.min(*v), b.max(*v)));
    (most - least > 0.18).then(|| color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8))
}

/// The box of each word of `line`; shared out by length when the page doesn't draw them word by word.
fn word_boxes(line: &PageLine, rect: Rect, parts: &[&str]) -> Vec<Rect> {
    // The line's boxes are in user space: its own rectangle says how they lie on the page shown.
    let (dx, dy) = (f64::from(rect[0]) - line.rect[0], f64::from(rect[1]) + line.rect[3]);
    if line.words.len() == parts.len() {
        return line.words.iter().map(|w| [(w[0] + dx) as f32, (dy - w[3]) as f32, (w[2] + dx) as f32, (dy - w[1]) as f32]).collect();
    }
    let on_page = |w: [f64; 4]| [(w[0] + dx) as f32, (dy - w[3]) as f32, (w[2] + dx) as f32, (dy - w[1]) as f32];
    if line.words.len() == parts.iter().map(|p| p.chars().count()).sum::<usize>() {
        // The page draws it character by character.
        let mut boxes = line.words.iter().copied().map(on_page);
        return parts.iter().map(|p| boxes.by_ref().take(p.chars().count()).reduce(union).unwrap_or(rect)).collect();
    }
    let total = line.text.trim().chars().count().max(1) as f32;
    let mut at = 0.0;
    let width = rect[2] - rect[0];
    parts
        .iter()
        .map(|part| {
            let n = part.chars().count() as f32;
            let out = [rect[0] + width * at / total, rect[1], rect[0] + width * (at + n) / total, rect[3]];
            at += n + 1.0;
            out
        })
        .collect()
}

/// Groups the rows of the page's text into paragraphs.
fn paragraphs(raw: &Raw, rows: Vec<Row>, book: &Book, page: usize, column: Option<[f32; 2]>) -> Vec<Block> {
    let bold_of = |row: &Row| row.lines.iter().filter_map(|i| raw.lines.get(*i)).filter(|(l, _)| !l.text.trim().is_empty()).all(|(l, _)| l.bold);
    let plain: Vec<&Row> = rows.iter().filter(|r| (r.size - book.size).abs() < book.size * 0.06).collect();
    // The page's own text edges: a book bound on one side shifts them from page to page.
    let edge = |values: Vec<f32>, share: f32, usual: f32| {
        let mut values = values;
        if values.len() < 4 { usual } else { at_share(&mut values, share).unwrap_or(usual) }
    };
    let usual = column.unwrap_or([book.frame[0], book.frame[2]]);
    let page_left = edge(plain.iter().map(|r| r.rect[0]).collect(), 0.2, usual[0]);
    let page_right = edge(plain.iter().map(|r| r.rect[2]).collect(), 0.8, page_left + usual[1] - usual[0]);
    let width = (page_right - page_left).max(40.0);
    let middle = (page_left + page_right) / 2.0;
    let centred = |r: &Row| {
        ((r.rect[0] + r.rect[2]) / 2.0 - middle).abs() < width * 0.03 && r.rect[0] > page_left + width * 0.04 && r.rect[2] < page_right - width * 0.04
    };

    // How far right the lines reach that stand together with each: a stanza's, or a narrow column's.
    let together = |a: &Row, b: &Row| b.baseline - a.baseline < (book.leading * a.size / book.size) * 1.15;
    let reach: Vec<f32> = rows.chunk_by(together).flat_map(|c| vec![c.iter().map(|r| r.rect[2]).fold(0.0, f32::max); c.len()]).collect();
    let starts_at: Vec<f32> = rows.iter().map(|r| r.rect[0]).collect();
    let mut groups: Vec<Vec<Row>> = Vec::new();
    for (at, row) in rows.into_iter().enumerate() {
        let goes_on = groups.last().and_then(|g| g.last().zip(g.first())).is_some_and(|(last, first)| {
            let leading = row.baseline - last.baseline;
            // A program's lines keep their places to each other.
            let whole_code = groups.last().is_some_and(|g| g.iter().all(|r| r.code));
            if whole_code || row.code && last.rect[2] < page_right - row.size * 4.0 {
                return whole_code && row.code && leading < last.size * 2.2;
            }
            let set_alike = (row.size - last.size).abs() < 0.08 * last.size && bold_of(&row) == bold_of(last);
            let odd_alike = row.odd == last.odd && row.cells == last.cells && row.contents == last.contents;
            if (row.cells && last.cells) || (row.contents && last.contents) {
                return set_alike && leading < last.size * 2.6;
            }
            let near = leading < last.size * 1.9 && leading < (book.leading * last.size / book.size) * 1.35;
            // An indented line starts a paragraph, except the second line of a hanging one.
            let em = row.size;
            let item = is_item(&row_text(raw, first));
            let hangs = item && g_len(&groups) == 1 && row.rect[0] < last.rect[0] + em * 3.0;
            let starts = row.rect[0] > last.rect[0] + em * 0.8
                && !hangs
                && !centred(&row)
                && !(last.rect[0] < page_left + em * 0.3 && row.rect[0] > first.rect[0] + em * 3.5);
            // A line that ends early though the next word would fit ends its paragraph.
            let next = words_of(raw, &row).first().and_then(|w| w.iter().flat_map(|p| &p.from).copied().reduce(union)).map_or(0.0, |r| r[2] - r[0]);
            let ends = last.rect[2] + next + em * 0.6 < page_right.min(reach.get(at).copied().unwrap_or(page_right) + em * 0.5) && !centred(last);
            // Two short lines, each with a capital, are a name or an address and not one sentence.
            let capital = row_text(raw, &row).chars().next().is_some_and(char::is_uppercase);
            // Lines that all stop far short of the text's edge are verses.
            let verse = last.rect[0] < page_left + em * 0.5 && reach.get(at).is_some_and(|r| *r < page_left + width * 0.6);
            let open = row_text(raw, last).ends_with('-') || !verse && row_text(raw, last).ends_with(',');
            let ends = ends || (capital || verse) && last.rect[2] < page_left + width * 0.6 && !open;
            // Two indented lines before one at the edge are two paragraphs, the first of one line.
            let indented = |x: f32| x > page_left + em * 0.8 && (x - row.rect[0]).abs() < em * 0.2;
            let both = g_len(&groups) == 1
                && indented(last.rect[0])
                && starts_at.get(at + 1).is_some_and(|next| *next < row.rect[0] - em * 0.8)
                && !centred(&row);
            let steps_out = row.rect[0] < last.rect[0] - em * 0.8 && (item || g_len(&groups) > 1);
            set_alike && odd_alike && near && !starts && !ends && !both && !(steps_out && !centred(&row))
        });
        match groups.last_mut().filter(|_| goes_on) {
            Some(group) => group.push(row),
            None => groups.push(vec![row]),
        }
    }

    groups
        .into_iter()
        .filter_map(|rows| {
            let rect = rows.iter().map(|r| r.rect).reduce(union)?;
            let first = rows.first()?;
            let size = first.size;
            let text: String = rows.iter().map(|r| row_text(raw, r)).collect::<Vec<_>>().join(" ");
            let own = own(page, rect, &text);
            if rows.iter().any(|r| r.odd) {
                // A list's mark can be a drawing, or a character the page doesn't say: it stands before the text.
                let rect = [if all_in(&rows, page_left + size) { page_left.min(rect[0]) } else { rect[0] }, rect[1], rect[2], rect[3]];
                let content = Content::Original { picture: false };
                return Some(Block { rect, role: Role::Original, content, size, like: "original".into(), own, look: None });
            }
            // Lines that share both edges are set in, not centred.
            let square = rows.len() > 2 && {
                let spread = |x: &dyn Fn(&Row) -> f32| {
                    let edges = rows.iter().take(rows.len() - 1).map(x);
                    edges.clone().fold(f32::MIN, f32::max) - edges.fold(f32::MAX, f32::min)
                };
                spread(&|r| r.rect[0]) < size * 0.3 && spread(&|r| r.rect[2]) < size * 0.6
            };
            let all_centred = rows.iter().all(&centred) && !square;
            let left = rows.iter().skip(1).map(|r| r.rect[0]).reduce(f32::min).unwrap_or(first.rect[0]);
            let indented = !all_centred
                && first.rect[0] > left.min(if rows.len() == 1 { page_left } else { left }) + size * 0.6
                && first.rect[0] < page_left + size * 5.0;
            let short = rows.len() <= 3 && text.chars().count() < 200;
            let set_in = rows.len() > 1 && left > page_left + size * 1.2 && rect[2] < page_right - size * 0.8;
            let role = match book.text_role(size, rows.iter().all(bold_of), short) {
                _ if rows.iter().all(|r| r.code) => Role::Code,
                _ if rows.iter().all(|r| r.contents) => Role::Contents,
                _ if rows.iter().all(|r| r.cells) => Role::Table,
                _ if is_break(&text) && all_centred => Role::Break,
                Role::Body if is_item(&row_text(raw, first)) => Role::List,
                // Text set in on both sides, a little smaller or not, is quoted.
                Role::Body | Role::Note if set_in && size > book.size * 0.8 && !all_centred => Role::Quote,
                role => role,
            };
            let like = like(first, raw, if all_centred { "centred" } else { "text" });
            let lines = rows.iter().map(|r| line_of(raw, r)).collect();
            let column = [page_left.min(rect[0]), page_right.max(rect[2])];
            let initial = raw.initials.iter().find(|i| holds(first.rect, i.line)).map_or(0, |i| i.lines);
            let paragraph = Paragraph { lines, centred: all_centred, right: false, indented, column, initial };
            Some(Block { rect, role, content: Content::Text(paragraph), size, like, own, look: None })
        })
        .collect()
}

/// Whether `text` is only the mark between two sections.
fn is_break(text: &str) -> bool {
    let marks = text.chars().filter(|c| !c.is_whitespace());
    let count = marks.clone().count();
    (1..=9).contains(&count) && marks.into_iter().all(|c| matches!(c, '*' | '•' | '·' | '⁂' | '#' | '~' | '◆' | '❦' | '—' | '–' | '∗' | '†' | '§'))
}

/// Whether `text` starts with the mark of a list's item: a bullet, or a number or letter with a point or bracket.
fn is_item(text: &str) -> bool {
    let mark = text.split_whitespace().next().unwrap_or_default();
    let numbered = |m: &str| m.chars().count() <= 3 && m.chars().all(char::is_alphanumeric) && !m.is_empty();
    matches!(mark, "•" | "◦" | "▪" | "–" | "-" | "*") || mark.strip_suffix(['.', ')']).is_some_and(|m| numbered(m.trim_start_matches('(')))
}

/// Whether every line starts to the right of `edge`, as an item of a list does, but not far from it.
fn all_in(rows: &[Row], edge: f32) -> bool {
    rows.len() > 1 && rows.iter().all(|r| r.rect[0] > edge && r.rect[0] < edge + r.size * 5.0)
}

fn g_len(groups: &[Vec<Row>]) -> usize {
    groups.last().map_or(0, Vec::len)
}
