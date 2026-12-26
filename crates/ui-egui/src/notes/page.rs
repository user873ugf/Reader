//! A note laid out as its page of blocks: every character of the Markdown keeps its place in the text, the marks take no
//! room, and tables, pictures and the like leave a gap where the editor puts what they show. The line with the caret
//! shows its marks, so what is typed is what is there.

use std::collections::HashMap;
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::sync::Arc;

use egui::text::{ByteIndex, LayoutJob, LayoutSection, TextFormat};
use egui::{Color32, FontFamily, FontId, Galley, Stroke, Ui, Vec2, vec2};

use super::NotesStyle;
use super::blocks::{self, Kind, Part};
use super::cite_look::CiteLook;
use super::markdown::{self, Line, Look, Span};
use super::panel::Inks;

/// The size marks are laid out at where they don't show: too small to see or to take room.
const HIDDEN: f32 = 0.02;
/// The room above and below the words of a box.
pub(super) const BOX_PAD: f32 = 8.0;

/// A line of the note on the page.
#[derive(Clone, Debug)]
pub(super) struct LineAt {
    /// Its bytes in the note, without the line break.
    pub range: Range<usize>,
    /// How many of them are the marks of its block (`## `, `- [ ] `), which never show.
    pub lead: usize,
    /// Where its words start, from the page's left edge.
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
}

/// A block of the note on the page.
#[derive(Clone, Debug)]
pub(super) struct PartAt {
    pub part: Part,
    /// Its lines in [`Page::lines`].
    pub lines: Range<usize>,
    pub top: f32,
    pub bottom: f32,
    /// The top of the gap left for what it shows, when it shows something of its own.
    pub gap: Option<f32>,
    /// The caret is in it: it shows as it is written.
    pub live: bool,
    /// It cites a book.
    pub cites: bool,
}

pub(super) struct Page {
    pub galley: Arc<Galley>,
    pub lines: Vec<LineAt>,
    pub parts: Vec<PartAt>,
}

/// How the page is drawn.
pub(super) struct Drawing<'a> {
    pub style: &'a NotesStyle,
    pub inks: Inks,
    pub width: f32,
    /// The byte the caret is at, while the note has the keys.
    pub caret: Option<usize>,
    /// How high what a block shows was, by [`shown_key`].
    pub heights: &'a HashMap<u64, f32>,
}

/// What the height of a block that shows something is kept by.
pub(super) fn shown_key(source: &str, width: f32) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    source.hash(&mut hasher);
    (width.round() as i64).hash(&mut hasher);
    hasher.finish()
}

/// Whether a block shows something of its own in place of its words.
pub(super) fn shows(kind: &Kind) -> bool {
    matches!(kind, Kind::Table | Kind::Divider | Kind::Formula | Kind::Embed(_) | Kind::Code { live: true, .. })
}

/// Whether the box `source` cites a passage of a book: its first line links to a page of one.
pub(super) fn cites(source: &str, kind: &Kind) -> bool {
    matches!(kind, Kind::Callout { name, .. } if name == "quote") && source.split('\n').next().is_some_and(|l| super::cite::first_target(l).is_some())
}

/// Whether `look` is set in the note's typeface rather than the typewriter one.
fn in_typeface(style: &NotesStyle, look: &Look) -> bool {
    !(look.code || look.math || style.mono)
}

/// The font of `look` at `style`'s size.
pub(super) fn font(style: &NotesStyle, look: &Look) -> FontId {
    let scale = match look.heading {
        1 => 1.7,
        2 => 1.4,
        3 => 1.2,
        _ => 1.0,
    };
    let family = if !in_typeface(style, look) {
        FontFamily::Monospace
    } else {
        style.face.family(look.bold || look.heading > 0, look.italic && style.face.has_italic())
    };
    FontId::new(style.size * scale, family)
}

/// The colour behind a stretch of text, light enough to read over.
fn behind([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, 102)
}

/// The format of a stretch that looks like `look`.
pub(super) fn format(style: &NotesStyle, inks: Inks, look: &Look) -> TextFormat {
    let mut color = if look.mark && !look.bullet {
        inks.faint
    } else if look.bullet || look.link {
        inks.link
    } else if look.done {
        inks.faint
    } else {
        inks.text
    };
    if let Some([r, g, b]) = look.color.filter(|_| !look.mark) {
        color = Color32::from_rgb(r, g, b);
    }
    let line = Stroke::new(1.0, color);
    TextFormat {
        line_height: Some(style.size * style.spacing * if look.heading > 0 { 1.3 } else { 1.0 }),
        font_id: font(style, look),
        color,
        italics: look.italic && !(in_typeface(style, look) && style.face.has_italic()),
        underline: if look.underline || look.link { line } else { Stroke::NONE },
        strikethrough: if look.strike { line } else { Stroke::NONE },
        background: match look.back {
            Some(back) => behind(back),
            None if look.highlight => behind([0xe0, 0xb4, 0x00]),
            None if look.code => inks.code_bg,
            None => Color32::TRANSPARENT,
        },
        ..Default::default()
    }
}

fn hidden() -> TextFormat {
    TextFormat {
        font_id: FontId::new(HIDDEN, FontFamily::Proportional),
        color: Color32::TRANSPARENT,
        line_height: Some(HIDDEN),
        ..Default::default()
    }
}

/// How the words of a block are drawn, beside their own marks.
#[derive(Clone, Copy, Default)]
struct Dress {
    italic: bool,
    color: Option<Color32>,
    mono: bool,
    /// Every character shows, the block's own marks too.
    bare: bool,
    /// The bytes at its start that never show.
    lead: usize,
    /// Its marks show: the caret is on it.
    live: bool,
    /// The line that names the source of a citation: smaller, and without the marks of its link.
    source: bool,
    /// The colour behind the words, as of a highlighter.
    behind: Option<Color32>,
}

/// How much smaller than the text the source of a citation is.
const SOURCE: f32 = 0.84;

/// One line of the note, `line`, laid out in `width`. `spans` are its stretches, at bytes of the note from `at`.
fn line_galley(ui: &Ui, drawing: &Drawing<'_>, line: &str, at: usize, spans: &[Span], dress: Dress, width: f32) -> Arc<Galley> {
    let Dress { lead, live, .. } = dress;
    let mut job = LayoutJob { text: line.to_owned(), ..Default::default() };
    job.wrap.max_width = width;
    let mut sections = Vec::with_capacity(spans.len() + 1);
    let mut push = |range: Range<usize>, format: TextFormat| {
        if !range.is_empty() || line.is_empty() {
            sections.push(LayoutSection { leading_space: 0.0, byte_range: ByteIndex(range.start)..ByteIndex(range.end), format });
        }
    };
    let words = |look: &Look| {
        let mut look = *look;
        look.code |= dress.mono;
        look.italic |= dress.italic;
        let mut format = format(drawing.style, drawing.inks, &look);
        if let Some(color) = dress.color.filter(|_| !look.mark && (!look.link || dress.source) && look.color.is_none()) {
            format.color = color;
        }
        if dress.source {
            format.font_id.size *= SOURCE;
            format.underline = Stroke::NONE;
        }
        if let Some(behind) = dress.behind.filter(|_| format.background == Color32::TRANSPARENT) {
            format.background = behind;
        }
        if dress.mono {
            // The block has a ground of its own.
            format.background = Color32::TRANSPARENT;
        }
        format
    };
    if line.is_empty() {
        // An empty line still has a caret, as high as the text's.
        push(0..0, words(&Look::default()));
    }
    if lead > 0 {
        // A line of marks alone is as high as one with words: its caret has a place, and what follows stands clear of it.
        let alone = lead >= line.len();
        let height = if alone { words(&Look::default()).line_height } else { Some(HIDDEN) };
        push(0..lead, TextFormat { line_height: height, ..hidden() });
    }
    for span in spans {
        let range = span.range.start.max(at + lead) - at..span.range.end.max(at + lead) - at;
        if dress.bare && !span.look.mark {
            push(range, words(&Look { bullet: false, ..span.look }));
        } else if span.look.mark && !live && !dress.bare {
            push(range, hidden());
        } else {
            push(range, words(&span.look));
        }
    }
    job.sections = sections;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The bytes of `line` that are its block's marks.
fn lead_of(line: &str, kind: &Line) -> usize {
    match kind {
        Line::Heading(_) | Line::Bullet { .. } | Line::Numbered { .. } | Line::Task { .. } | Line::Quote => markdown::line_marks(line),
        Line::Callout => blocks::callout_head(line).map_or(0, |head| head.title.start.min(line.len())),
        _ => 0,
    }
}

/// The colour a box of kind `name` is tinted with.
pub(super) fn box_colour(name: &str, inks: Inks) -> Color32 {
    match name {
        "tip" | "hint" | "success" | "check" | "done" => Color32::from_rgb(0x4c, 0x9f, 0x70),
        "warning" | "caution" | "attention" | "question" | "help" | "faq" => Color32::from_rgb(0xc9, 0x8a, 0x2b),
        "danger" | "error" | "bug" | "failure" | "fail" | "missing" => Color32::from_rgb(0xc4, 0x55, 0x55),
        "info" | "todo" | "important" => Color32::from_rgb(0x5a, 0x8f, 0xc4),
        _ => inks.faint,
    }
}

/// How far a line stands from the page's left edge, in text sizes. `own`: its block draws itself; `boxed`: it is in a
/// box; `marks`: the box has its large quotation mark on the left; `depth`: how deep a list's item is.
fn left_of(kind: &Line, own: bool, boxed: bool, marks: bool, depth: f32) -> f32 {
    match kind {
        _ if marks => 2.6,
        _ if boxed => 1.1,
        Line::Bullet { .. } | Line::Numbered { .. } | Line::Task { .. } if !own => 1.6 + depth * 0.36,
        Line::Quote if !own => 0.9,
        _ => 0.0,
    }
}

/// The height a block that draws itself is given until it has been drawn once, with lines `row` high.
fn guessed_height(kind: &Kind, source: &str, row: f32) -> f32 {
    match kind {
        Kind::Divider => row * 0.8,
        Kind::Table => (source.split('\n').count().saturating_sub(1)) as f32 * (row + 8.0) + 16.0,
        Kind::Formula => row * 1.6,
        _ => row * 3.0,
    }
}

/// Lays `text` out as `drawing` says.
pub(super) fn compose(ui: &Ui, text: &str, drawing: &Drawing<'_>) -> Page {
    let (style, inks) = (drawing.style, drawing.inks);
    let spans = markdown::spans(text);
    let kinds = markdown::lines(text);
    let row = style.size * style.spacing;
    let mut galleys: Vec<Arc<Galley>> = Vec::with_capacity(kinds.len());
    let mut lines: Vec<LineAt> = Vec::with_capacity(kinds.len());
    let mut parts: Vec<PartAt> = Vec::new();
    let (mut y, mut span_at) = (0.0f32, 0usize);
    for part in blocks::parts(text) {
        let source = &text[part.range.clone()];
        let live = drawing.caret.is_some_and(|c| (part.range.start..=part.range.end).contains(&c));
        let cites = cites(source, &part.kind);
        let own = shows(&part.kind);
        let boxed = matches!(part.kind, Kind::Callout { .. } | Kind::Code { live: false, .. } | Kind::Html);
        let shut = matches!(part.kind, Kind::Callout { folded: Some(true), .. }) && !live;
        let first = lines.len();
        let from = y;
        y += match part.kind {
            Kind::Heading(level) if !parts.is_empty() => style.size * if level < 3 { 0.7 } else { 0.4 },
            _ if boxed => BOX_PAD,
            _ => 0.0,
        };
        // A citation stands apart from the words around it.
        let apart = if cites { style.size * 0.45 } else { 0.0 };
        y += apart;
        let from = from + apart;
        let mut start = part.range.start;
        for (nth, line) in source.split('\n').enumerate() {
            let range = start..start + line.len();
            start = range.end + 1;
            let kind = kinds.get(lines.len()).cloned().unwrap_or(Line::Text);
            let from_span = span_at;
            while spans.get(span_at).is_some_and(|s| s.range.start < range.end) {
                span_at += 1;
            }
            let line_spans = &spans[from_span..span_at];
            // The span of the line break itself.
            while spans.get(span_at).is_some_and(|s| s.range.start == range.end && s.range.end == range.end + 1) {
                span_at += 1;
            }
            let caret_here = drawing.caret.is_some_and(|c| (range.start..=range.end).contains(&c));
            let fence = matches!(kind, Line::Fence) && matches!(part.kind, Kind::Code { .. });
            let gone = (own && !live) || (shut && nth > 0) || (fence && !live) || (part.kind == Kind::Properties && !live);
            let depth = blocks::indent(line) as f32;
            let left = style.size * left_of(&kind, own, boxed || cites, cites && style.cite == CiteLook::Marks, depth);
            let lead = if own || matches!(part.kind, Kind::Code { .. } | Kind::Html | Kind::Properties) { 0 } else { lead_of(line, &kind) };
            let dress = Dress {
                italic: matches!(part.kind, Kind::Quote),
                color: match (cites, nth) {
                    (true, 0) => Some(inks.cite.title),
                    (true, _) => Some(inks.cite.words),
                    _ => (part.kind == Kind::Quote).then_some(inks.quote),
                },
                source: cites && nth == 0,
                behind: (cites && nth > 0 && style.cite == CiteLook::Marker).then(|| inks.cite.tint.gamma_multiply(0.28)),
                mono: own || matches!(part.kind, Kind::Code { .. } | Kind::Html | Kind::Properties),
                bare: own || matches!(part.kind, Kind::Code { .. } | Kind::Html | Kind::Properties),
                lead,
                // The address in a citation's source never shows: it is long, and nothing to type in.
                live: caret_here && !(cites && nth == 0),
            };
            let top = y;
            let galley = if gone {
                let mut job = LayoutJob::single_section(line.to_owned(), hidden());
                job.wrap.max_width = f32::INFINITY;
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            } else {
                let right = if boxed { style.size * 0.9 } else { 0.0 };
                line_galley(ui, drawing, line, range.start, line_spans, dress, (drawing.width - left - right).max(40.0))
            };
            if !gone {
                // An empty line between a citation's paragraphs is half as high, unless it is being typed in.
                let spacer = cites && nth > 0 && lead >= line.len() && !caret_here;
                y += galley.rect.height() * if spacer { 0.5 } else { 1.0 };
                if cites && nth == 0 {
                    y += style.size * 0.4;
                }
            }
            galleys.push(galley);
            lines.push(LineAt { range, lead, left, top, bottom: y });
        }
        let gap = own.then_some(y);
        if own && !(live && matches!(part.kind, Kind::Table | Kind::Divider)) {
            let kept = drawing.heights.get(&shown_key(source, drawing.width)).copied();
            y += kept.unwrap_or_else(|| guessed_height(&part.kind, source, row));
        }
        if boxed {
            y += BOX_PAD;
        }
        parts.push(PartAt { lines: first..lines.len(), top: from, bottom: y, gap, live, cites, part });
        // Blocks breathe a little, and boxes more.
        y += apart + style.size * if boxed { 0.5 } else { 0.15 };
    }
    Page { galley: Arc::new(together(ui, text, drawing, &galleys, &lines, y)), lines, parts }
}

/// The lines' galleys as one of the whole text, each line's rows where the page has the line.
fn together(ui: &Ui, text: &str, drawing: &Drawing<'_>, galleys: &[Arc<Galley>], lines: &[LineAt], height: f32) -> Galley {
    let job =
        Arc::new(LayoutJob::single_section(text.to_owned(), TextFormat { font_id: font(drawing.style, &Look::default()), ..Default::default() }));
    let mut galley = Galley::concat(job, galleys, ui.pixels_per_point());
    let mut rows = galley.rows.iter_mut();
    let mut bounds = egui::Rect::NOTHING;
    for (line, laid) in lines.iter().zip(galleys) {
        for placed in &laid.rows {
            let Some(row) = rows.next() else { break };
            row.pos = egui::pos2(line.left, line.top) + placed.pos.to_vec2();
            bounds |= row.visuals.mesh_bounds.translate(row.pos.to_vec2());
        }
    }
    galley.rect = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(drawing.width, height));
    galley.mesh_bounds = bounds;
    galley
}

impl Page {
    /// The line that holds byte `at`.
    pub fn line_at(&self, at: usize) -> Option<&LineAt> {
        self.lines.iter().find(|line| at <= line.range.end)
    }

    /// The block at height `y`: the one it is on, or the nearest.
    pub fn part_near(&self, y: f32) -> Option<usize> {
        self.parts.iter().position(|p| y < p.bottom + 1.0).or(self.parts.len().checked_sub(1))
    }

    /// Where a dragged block would go at height `y`: before that block (the number of blocks: at the end).
    pub fn slot_near(&self, y: f32) -> usize {
        self.parts.iter().position(|p| y < (p.top + p.bottom) / 2.0).unwrap_or(self.parts.len())
    }

    pub fn size(&self) -> Vec2 {
        self.galley.rect.size()
    }
}
