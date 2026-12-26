//! Reads a page as paragraphs, each with the part it plays, and pictures.

use std::collections::{BTreeMap, HashMap};

use myapp_cos::Document;
use myapp_edit::PageLine;

use crate::{Fix, Rect, Role, holds, meet, union};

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
    /// Its text runs in columns or beside a picture.
    Columns,
    /// The page is turned or scaled.
    Turned,
    /// It is in a script the view can't set, or a typeface that doesn't say its characters.
    Script,
    /// Its content could not be read whole.
    Unread,
    /// Its text doesn't fit the page in the look chosen, even set tighter.
    Full,
}

impl Reason {
    pub fn id(self) -> &'static str {
        match self {
            Reason::NoText => "no-text",
            Reason::Behind => "behind",
            Reason::Columns => "columns",
            Reason::Turned => "turned",
            Reason::Script => "script",
            Reason::Unread => "unread",
            Reason::Full => "full",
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
    pub(crate) words: Vec<Vec<Piece>>,
    pub(crate) centred: bool,
    pub(crate) right: bool,
    /// How far in from the text's left edge it stands, as a share of the text's width.
    pub(crate) inset: f32,
    /// Its first line is indented.
    pub(crate) indented: bool,
    /// It goes on on the next page, so its last line is full.
    pub(crate) goes_on: bool,
}

impl Paragraph {
    pub fn text(&self) -> String {
        let words: Vec<String> = self.words.iter().map(|w| w.iter().map(|p| p.text.as_str()).collect()).collect();
        words.join(" ")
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
}

/// A page's paragraphs and pictures.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub size: [f32; 2],
    pub blocks: Vec<Block>,
    pub book: Book,
}

struct Raw {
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
        kept.push((line, rect));
    }
    enlarged_initials(&mut kept);
    Ok(Raw { size, lines: kept, whole })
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
fn enlarged_initials(lines: &mut Vec<(PageLine, Rect)>) {
    let Some(usual) = common_size(lines.iter().map(|(l, _)| l)) else { return };
    let initial = |(l, _): &(PageLine, Rect)| {
        l.size as f32 > usual * 1.9 && l.text.trim().chars().count() == 1 && l.text.trim().chars().all(char::is_alphabetic)
    };
    let Some(at) = lines.iter().position(initial) else { return };
    let Some((letter, rect)) = lines.get(at).cloned() else { return };
    let beside = |r: &Rect| r[0] >= rect[2] - usual && r[0] < rect[2] + usual * 1.5 && r[1] < rect[3] - usual * 0.4 && r[3] > rect[1];
    let first = lines.iter().enumerate().filter(|(i, (_, r))| *i != at && beside(r)).min_by(|a, b| a.1.1[1].total_cmp(&b.1.1[1])).map(|(i, _)| i);
    let Some(first) = first else { return };
    for (i, (line, r)) in lines.iter_mut().enumerate().filter(|(i, (_, r))| *i != at && beside(r)) {
        let shift = f64::from(r[0] - rect[0]);
        // Only the box the line is placed by moves; its words keep the places the page draws them in.
        r[0] = rect[0];
        line.rect[0] -= shift;
        if i == first {
            line.text = format!("{}{}", letter.text.trim(), line.text.trim_start());
            if let Some(word) = line.words.first_mut() {
                word[0] = letter.rect[0];
            }
        }
    }
    lines.remove(at);
}

/// A box in user space as one on the page shown.
fn view(crop: [f64; 4], r: [f64; 4]) -> Rect {
    [(r[0] - crop[0]) as f32, (crop[3] - r[3]) as f32, (r[2] - crop[0]) as f32, (crop[3] - r[1]) as f32]
}

/// One line of the page, which can hold several styles.
struct Row {
    rect: Rect,
    baseline: f32,
    size: f32,
    /// Indexes of its lines, left to right.
    lines: Vec<usize>,
    /// It can't be set anew: a formula, a line of a table, unknown characters.
    odd: bool,
    /// It is a line of a program, whose columns mean something.
    code: bool,
    /// It is in pieces far apart.
    apart: bool,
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
        let symbols = line.base_font.is_empty() && !digits && worded.is_some_and(|fonts| !fonts.contains(&line.font));
        let odd = symbols || !line.decodable || line.angle.abs() > 0.5 || mathematical(&line.base_font) || !settable(&line.text);
        match rows.last_mut().filter(|_| joins) {
            Some(row) => {
                if s > row.size {
                    (row.size, row.baseline) = (s, y);
                }
                row.rect = union(row.rect, *rect);
                row.lines.push(i);
                row.odd |= odd;
            }
            None => rows.push(Row { rect: *rect, baseline: y, size: s, lines: vec![i], odd, code: false, apart: false }),
        }
    }
    // A mark set small over a line, as a question over an equals sign, is part of a formula in it.
    let mut whole: Vec<Row> = Vec::with_capacity(rows.len());
    for row in rows {
        match whole.last_mut() {
            Some(above) if row.baseline - above.baseline < row.size * 0.95 && above.size < row.size * 0.8 && within(above.rect, row.rect) => {
                above.rect = union(above.rect, row.rect);
                (above.baseline, above.size, above.odd) = (row.baseline, row.size, true);
                above.lines.extend(row.lines);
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
        row.odd |= texts.windows(2).any(|pair| {
            let [(a, _), (b, small)] = pair else { return false };
            let lone = a.rsplit(|c: char| !c.is_alphabetic()).next().is_some_and(|w| w.chars().count() == 1);
            *small && lone && !b.starts_with(['º', 'ª', 'o', 'a'])
        });
        let gap = (row.size * 2.2).max(14.0);
        row.apart = row.lines.windows(2).any(|pair| {
            let [a, b] = pair else { return false };
            left(raw, *b) - raw.lines.get(*a).map_or(0.0, |(_, r)| r[2]) > gap
        });
    }
    rows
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
    let texts: Vec<&str> = row.lines.iter().filter_map(|i| raw.lines.get(*i)).map(|(l, _)| l.text.trim()).collect();
    texts.join(" ")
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
        Book { size, frame, leading: median(leadings).unwrap_or(size * 1.3), justified: full * 5 > counted * 2, headings, worded, running }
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

impl Sheet {
    /// Reads page `page` (0-based) of a book set as `book` says; or why it stays as it is.
    pub fn read(doc: &Document, page: usize, book: &Book, fixes: &[Fix]) -> Result<Sheet, Reason> {
        let raw = raw(doc, page)?;
        if !raw.whole {
            return Err(Reason::Unread);
        }
        if raw.lines.is_empty() {
            return Err(Reason::NoText);
        }
        let top = myapp_model::page_at(doc, page).ok_or(Reason::Unread)?.crop(doc)[3];
        let mut rows = rows(&raw, top, Some(&book.worded));
        let mut figures = figures(doc, page, raw.size, &rows)?;
        let inside = |figures: &[(Rect, bool)], row: &Row| figures.iter().any(|(f, _)| holds(grown(*f, 4.0), row.rect));
        let within = rows.iter().filter(|r| inside(&figures, r)).count();
        if within * 5 > rows.len() * 2 && rows.len() > 4 {
            return Err(Reason::Behind);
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
        if figures.iter().any(|(f, picture)| *picture && rows.iter().any(|r| cut(f, r))) {
            return Err(Reason::Behind);
        }
        // A line a drawing reaches into, as a boxed figure in a formula does, goes with it.
        for row in &mut rows {
            let shared = |f: &Rect| f[3].min(row.rect[3]) - f[1].max(row.rect[1]);
            row.odd |= figures.iter().any(|(f, _)| f[3] - f[1] > 3.0 && meet(*f, row.rect) && shared(f) > row.size * 0.45);
        }
        let height = raw.size[1];
        let zone = |r: &Row| {
            let (above, below) = book.zones(r.rect, height);
            above || below
        };
        // Where each line can be cut from the page without its neighbours' words.
        let cuts: Vec<Rect> = rows.iter().map(|r| [r.rect[0], r.baseline - r.size * 0.92, r.rect[2], r.baseline + r.size * 0.28]).collect();
        let (apart, odd) = (rows.iter().filter(|r| r.apart && !zone(r)).count(), rows.iter().filter(|r| r.odd).count());
        if apart * 5 > rows.len() * 2 && apart >= 6 {
            return Err(Reason::Columns);
        }
        if odd * 2 > rows.len() {
            return Err(Reason::Script);
        }
        // Text beside a figure would run into it.
        let beside = |f: &Rect| rows.iter().filter(|r| !zone(r) && r.rect[1] < f[3] - 2.0 && r.rect[3] > f[1] + 2.0).count();
        if figures.iter().any(|(f, _)| f[3] - f[1] > 3.0 && beside(f) > 1) {
            return Err(Reason::Columns);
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
            })
            .collect();
        // The margins' lines, from the outside in.
        let mut body: Vec<Row> = Vec::new();
        let baselines: Vec<Rect> = rows.iter().map(|r| r.rect).collect();
        for (i, row) in rows.into_iter().enumerate() {
            let text = row_text(&raw, &row);
            let above = book.zones(row.rect, height).0;
            let next = if above {
                baselines.get(i + 1).map(|n| n[1] - row.rect[3])
            } else {
                i.checked_sub(1).and_then(|p| baselines.get(p)).map(|p| row.rect[1] - p[3])
            };
            let outermost = if above { i < 2 } else { i + 2 >= baselines.len() };
            let role = outermost.then(|| book.margin_role(&text, row.rect, row.size, height, next.unwrap_or(f32::INFINITY))).flatten();
            match role {
                Some(role) if !row.odd => blocks.extend(margin_blocks(&raw, &row, role, page)),
                _ => body.push(row),
            }
        }
        if body.is_empty() && blocks.iter().all(|b| b.role.in_margin()) {
            return Err(Reason::NoText);
        }
        blocks.extend(paragraphs(&raw, body, book, page));
        blocks.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
        let mut blocks = whole_originals(blocks);
        for block in blocks.iter_mut().filter(|b| matches!(b.content, Content::Original { .. })) {
            let [left, mut top, right, mut bottom] = block.rect;
            let middle = (top + bottom) / 2.0;
            // The lines of other paragraphs it reaches into.
            for c in cuts
                .iter()
                .filter(|c| c[1] < block.rect[3] && c[3] > block.rect[1] && (c[0] < left - 6.0 || c[2] > right + 6.0 || !holds(block.rect, **c)))
            {
                if (c[1] + c[3]) / 2.0 < middle {
                    top = top.max(c[3]);
                } else {
                    bottom = bottom.min(c[1]);
                }
            }
            // Never through one of its own lines.
            let own = |c: &&Rect| holds(block.rect, **c) && c[0] >= left - 6.0 && c[2] <= right + 6.0;
            if cuts.iter().filter(own).any(|c| c[1] + (c[3] - c[1]) * 0.3 < top || c[3] - (c[3] - c[1]) * 0.3 > bottom) {
                return Err(Reason::Behind);
            }
            if bottom > top + 1.0 {
                (block.rect[1], block.rect[3]) = (top, bottom);
            }
        }
        // What is kept and what is set again must not share a line, or words would show twice or cut.
        let text = |b: &&Block| matches!(b.content, Content::Text(_));
        let shared = |a: &Block, b: &Block| a.rect[3].min(b.rect[3]) - a.rect[1].max(b.rect[1]) > b.size * 0.5;
        if blocks.iter().filter(|b| !text(b)).any(|kept| blocks.iter().filter(text).any(|b| shared(kept, b))) {
            return Err(Reason::Behind);
        }
        for block in &mut blocks {
            // What the reader said of this one goes before what they said of all like it.
            let said = |key: &str| fixes.iter().rev().find(|f| f.key == key).map(|f| f.role);
            if let Some(role) = said(&block.own).or_else(|| said(&block.like))
                && matches!(block.content, Content::Text(_))
            {
                block.role = role;
            }
        }
        Ok(Sheet { size: raw.size, blocks, book: book.clone() })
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
        let shares =
            |b: &&mut Block| matches!(b.content, Content::Original { .. }) && b.rect[1] < block.rect[3] - 1.0 && block.rect[1] < b.rect[3] - 1.0;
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
fn margin_blocks(raw: &Raw, row: &Row, role: Role, page: usize) -> Vec<Block> {
    let words = words_of(raw, row);
    let mut groups: Vec<Vec<Vec<Piece>>> = Vec::new();
    let reach = |word: &Vec<Piece>| word.iter().flat_map(|p| &p.from).copied().reduce(union);
    for word in words {
        let text: String = word.iter().map(|p| p.text.as_str()).collect();
        let gap = groups.last().and_then(|g| g.last()).and_then(reach).zip(reach(&word)).map_or(0.0, |(a, b)| b[0] - a[2]);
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
            let rect = words.iter().filter_map(reach).reduce(union)?;
            let text = words.iter().map(|w| w.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" ");
            let role = if is_number(&text) { Role::PageNumber } else { role };
            let middle = (rect[0] + rect[2]) / 2.0;
            let centred = (middle - sheet / 2.0).abs() < sheet * 0.06;
            let paragraph = Paragraph { words, centred, right: !centred && middle > sheet / 2.0, inset: 0.0, indented: false, goes_on: false };
            let zone = if role == Role::PageNumber { "number" } else { "margin" };
            Some(Block { rect, role, content: Content::Text(paragraph), size: row.size, like: like(row, raw, zone), own: own(page, rect, &text) })
        })
        .collect()
}

/// The words of a row, left to right, each in its styles.
fn words_of(raw: &Raw, row: &Row) -> Vec<Vec<Piece>> {
    let mut words: Vec<Vec<Piece>> = Vec::new();
    // Where the line before ended, and whether a space came after it.
    let mut before: Option<(f32, bool)> = None;
    for (line, rect) in row.lines.iter().filter_map(|i| raw.lines.get(*i)) {
        let size = line.size as f32;
        let shift = (size < 0.8 * row.size).then(|| ((rect[3] - row.baseline) / row.size - 0.05).mul_add(-1.0, 0.0).clamp(-0.25, 0.45));
        let parts: Vec<&str> = line.text.split_whitespace().collect();
        let boxes = word_boxes(line, *rect, &parts);
        let exact = line.words.len() == parts.len();
        for (k, (part, from)) in parts.iter().zip(boxes).enumerate() {
            let piece =
                Piece { text: (*part).to_owned(), from: vec![from], bold: line.bold, italic: line.italic, mono: program(&line.base_font), shift };
            // Some lines hold a space where the page draws none, after two letters joined in one.
            let touching = k > 0 && exact && !line.base_font.is_empty() && before.is_some_and(|(end, _)| from[0] - end < 0.05 * size);
            let glued = touching
                || k == 0
                    && !line.text.starts_with(char::is_whitespace)
                    && before.is_some_and(|(end, space)| !space && from[0] - end < 0.16 * row.size);
            before = Some((from[2], true));
            match words.last_mut().filter(|_| glued) {
                Some(word) => word.push(piece),
                None => words.push(vec![piece]),
            }
        }
        before = Some((rect[2], line.text.ends_with(char::is_whitespace)));
    }
    words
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
fn paragraphs(raw: &Raw, rows: Vec<Row>, book: &Book, page: usize) -> Vec<Block> {
    let bold_of = |row: &Row| row.lines.iter().filter_map(|i| raw.lines.get(*i)).filter(|(l, _)| !l.text.trim().is_empty()).all(|(l, _)| l.bold);
    let plain: Vec<&Row> = rows.iter().filter(|r| (r.size - book.size).abs() < book.size * 0.06).collect();
    // The page's own text edges: a book bound on one side shifts them from page to page.
    let edge = |values: Vec<f32>, share: f32, usual: f32| {
        let mut values = values;
        if values.len() < 4 { usual } else { at_share(&mut values, share).unwrap_or(usual) }
    };
    let page_left = edge(plain.iter().map(|r| r.rect[0]).collect(), 0.2, book.frame[0]);
    let page_right = edge(plain.iter().map(|r| r.rect[2]).collect(), 0.8, page_left + book.frame[2] - book.frame[0]);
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
            let odd_alike = row.apart == last.apart;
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

    let count = groups.len();
    groups
        .into_iter()
        .enumerate()
        .filter_map(|(at, rows)| {
            let rect = rows.iter().map(|r| r.rect).reduce(union)?;
            let first = rows.first()?;
            let size = first.size;
            let text: String = rows.iter().map(|r| row_text(raw, r)).collect::<Vec<_>>().join(" ");
            let own = own(page, rect, &text);
            if rows.iter().any(|r| r.odd || r.apart) || rows.iter().all(|r| r.code) {
                // A list's mark can be a drawing, or a character the page doesn't say: it stands before the text.
                let rect = [if all_in(&rows, page_left + size) { page_left.min(rect[0]) } else { rect[0] }, rect[1], rect[2], rect[3]];
                return Some(Block { rect, role: Role::Original, content: Content::Original { picture: false }, size, like: "original".into(), own });
            }
            let all_centred = rows.iter().all(&centred);
            let left = rows.iter().skip(1).map(|r| r.rect[0]).reduce(f32::min).unwrap_or(first.rect[0]);
            let indented = !all_centred
                && first.rect[0] > left.min(if rows.len() == 1 { page_left } else { left }) + size * 0.6
                && first.rect[0] < page_left + size * 5.0;
            let inset = if all_centred || (rows.len() == 1 && indented) { 0.0 } else { ((left - page_left) / width).clamp(0.0, 0.5) };
            let short = rows.len() <= 3 && text.chars().count() < 200;
            let role = book.text_role(size, rows.iter().all(bold_of), short);
            let last = rows.last()?;
            let ended = text.trim_end().ends_with(['.', '!', '?', ':', '"', '”', '»']);
            let goes_on = at + 1 == count && rows.len() > 1 && !ended && last.rect[2] > page_right - size * 1.5;
            let like = like(first, raw, if all_centred { "centred" } else { "text" });
            let paragraph = Paragraph { words: joined(raw, &rows), centred: all_centred, right: false, inset, indented, goes_on };
            Some(Block { rect, role, content: Content::Text(paragraph), size, like, own })
        })
        .collect()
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

/// Pronouns Portuguese writes after a verb with a hyphen, which stays when a line breaks there.
const JOINED_BY_HYPHEN: [&str; 17] = ["se", "me", "te", "lhe", "lhes", "nos", "vos", "lo", "la", "los", "las", "no", "na", "o", "a", "os", "as"];

/// The words of a paragraph's rows, a word broken over two of them made whole.
fn joined(raw: &Raw, rows: &[Row]) -> Vec<Vec<Piece>> {
    let mut out: Vec<Vec<Piece>> = Vec::new();
    for row in rows {
        let mut words = words_of(raw, row);
        let broken = |word: &[Piece]| {
            let text: String = word.iter().map(|p| p.text.as_str()).collect();
            let mut chars = text.chars().rev();
            matches!(chars.next(), Some('-' | '\u{ad}' | '\u{2010}')) && chars.next().is_some_and(char::is_alphabetic)
        };
        let lower = words.first().and_then(|w| w.first()).and_then(|p| p.text.chars().next()).is_some_and(char::is_lowercase);
        if lower
            && out.last().is_some_and(|w| broken(w))
            && let Some(last) = out.last_mut()
        {
            let rest = words.remove(0);
            let start: String = rest.iter().flat_map(|p| p.text.chars()).take_while(|c| c.is_alphabetic()).collect();
            if let Some(piece) = last.last_mut().filter(|p| !p.text.ends_with('-') || !JOINED_BY_HYPHEN.contains(&start.as_str())) {
                piece.text.pop();
            }
            let mut rest = rest.into_iter();
            if let (Some(a), Some(b)) = (last.last_mut(), rest.next()) {
                if a.bold == b.bold && a.italic == b.italic && a.mono == b.mono && a.shift.is_some() == b.shift.is_some() {
                    a.text.push_str(&b.text);
                    a.from.extend(b.from);
                } else {
                    last.push(b);
                }
            }
            last.extend(rest);
        }
        out.extend(words);
    }
    out
}
