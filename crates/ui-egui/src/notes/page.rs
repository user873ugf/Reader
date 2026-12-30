//! A note laid out as its page of blocks: every character of the Markdown keeps its place in the text, the marks take no
//! room, and tables, pictures and the like leave a gap where the editor puts what they show. The line with the caret
//! shows its marks, so what is typed is what is there.

use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::sync::Arc;

use egui::text::{ByteIndex, LayoutJob, LayoutSection, TextFormat};
use egui::{Color32, FontFamily, FontId, Galley, Stroke, Ui, Vec2, vec2};

use super::NotesStyle;
use super::blocks::{self, Kind, Part};
use super::cite_look::CiteLook;
use super::equation::{self, Equation, Pen};
use super::frame::{self, Frame};
use super::markdown::{self, Line, Look, Span};
use super::panel::Inks;
use super::style::{NoteAlign, NoteBorder, NotePart, NoteWeight, PartLook};
use crate::typeface::Typeface;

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
    /// The line laid out, and how far it is moved right to stand centred or at the right.
    pub laid: Arc<Galley>,
    pub shift: f32,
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
    /// How it stands on the page and how large it is, as the note says.
    pub frame: Frame,
    /// How far in the ground under its words starts, and how wide it is.
    pub inset: f32,
    pub width: f32,
    /// How many of its lines its height leaves out.
    pub rest: usize,
    /// The language of its code, and whether it was told from the code.
    pub language: Option<(&'static str, bool)>,
}

/// An equation among the words of a line.
pub(super) struct MathAt {
    /// Its first character in the note (chars), and its bytes.
    pub at: usize,
    pub range: Range<usize>,
    pub drawn: Equation,
    /// How far under the middle of its row the words' baseline is.
    pub down: f32,
    pub ink: Color32,
}

pub(super) struct Page {
    pub galley: Arc<Galley>,
    pub lines: Vec<LineAt>,
    pub parts: Vec<PartAt>,
    /// Where each sheet starts in the text (bytes), for a note divided into sheets.
    pub starts: Vec<usize>,
    /// The room over each row of a table (by its block) that the sheets it lies on put there.
    pub apart: HashMap<usize, Vec<f32>>,
    pub maths: Vec<MathAt>,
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
    /// It is laid out for paper: folded boxes are open.
    pub printing: bool,
    /// How much larger than on paper it shows: sizes in the note are for paper.
    pub scale: f32,
    /// What equations are set in.
    pub math: Typeface,
    /// The blocks that show all their lines whatever their height.
    pub open: &'a BTreeSet<usize>,
    /// The block whose sides are being dragged, and how it stands meanwhile.
    pub sizing: Option<(usize, Frame)>,
}

/// The kind of block a look is chosen for; a citation has looks of its own.
pub(super) fn cast(kind: &Kind, cites: bool) -> NotePart {
    match kind {
        Kind::Heading(level) => NotePart::heading(*level),
        Kind::Bullet | Kind::Numbered(_) | Kind::Task(_) => NotePart::List,
        Kind::Quote => NotePart::Quote,
        Kind::Callout { .. } if !cites => NotePart::Callout,
        Kind::Code { .. } | Kind::Html => NotePart::Code,
        Kind::Table => NotePart::Table,
        _ => NotePart::Text,
    }
}

/// The look of `part`; one with no change for a citation.
pub(super) fn look_of(style: &NotesStyle, kind: &Kind, cites: bool) -> PartLook {
    if cites { PartLook::default() } else { *style.looks.of(cast(kind, cites)) }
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
    matches!(kind, Kind::Table | Kind::Divider | Kind::PageBreak | Kind::Formula | Kind::Embed(_) | Kind::Code { live: true, .. })
}

/// Whether the box `source` cites a passage of a book: its first line links to a page of one.
pub(super) fn cites(source: &str, kind: &Kind) -> bool {
    matches!(kind, Kind::Callout { name, .. } if name == "quote") && source.split('\n').next().is_some_and(|l| super::cite::first_target(l).is_some())
}

/// Whether `look` is set in the note's typeface rather than the typewriter one.
fn in_typeface(style: &NotesStyle, look: &Look) -> bool {
    !(look.code || look.math || style.mono)
}

/// What `look` is part of when nothing else says so: a heading by its level, else the text.
fn part_by(look: &Look) -> NotePart {
    if look.heading > 0 { NotePart::heading(look.heading) } else { NotePart::Text }
}

/// The font of `look` at `style`'s size.
pub(super) fn font(style: &NotesStyle, look: &Look) -> FontId {
    font_in(style, look, part_by(look))
}

/// The font of `look` in a block that is `part`.
pub(super) fn font_in(style: &NotesStyle, look: &Look, part: NotePart) -> FontId {
    let own = style.looks.of(part);
    let family = if !in_typeface(style, look) {
        FontFamily::Monospace
    } else {
        let face = if own.face == crate::typeface::Typeface::OWN { style.face } else { own.face };
        let bold = match own.weight {
            NoteWeight::Usual => look.bold || part.is_heading(),
            NoteWeight::Regular => look.bold && !part.is_heading(),
            NoteWeight::Bold => true,
        };
        face.family(bold, (look.italic || own.italic) && face.has_italic())
    };
    FontId::new(style.size * part.size() * own.scale / 100.0 * f32::from(look.size.unwrap_or(100)) / 100.0, family)
}

/// The colour behind a stretch of text, light enough to read over.
fn behind([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, 102)
}

/// The format of a stretch that looks like `look` in a block that is `part`.
pub(super) fn format_in(style: &NotesStyle, inks: Inks, look: &Look, part: NotePart) -> TextFormat {
    let own = style.looks.of(part);
    let mut color = if look.mark && !look.bullet {
        inks.faint
    } else if look.bullet || look.link {
        inks.link
    } else if look.done {
        inks.faint
    } else {
        own.color.map_or(inks.text, |[r, g, b]| Color32::from_rgb(r, g, b))
    };
    if let Some([r, g, b]) = look.color.filter(|_| !look.mark) {
        color = Color32::from_rgb(r, g, b);
    }
    let line = Stroke::new(1.0, color);
    let font_id = font_in(style, look, part);
    let face = if own.face == crate::typeface::Typeface::OWN { style.face } else { own.face };
    let height = style.size * style.spacing * own.scale / 100.0 * own.leading / 100.0 * f32::from(look.size.unwrap_or(100).max(100)) / 100.0;
    TextFormat {
        line_height: Some(height * if part.is_heading() { 1.3 } else { 1.0 }),
        extra_letter_spacing: (style.letter + own.letter) / 100.0 * font_id.size,
        font_id,
        color,
        italics: (look.italic || own.italic) && !(in_typeface(style, look) && face.has_italic()),
        underline: if look.underline || look.link || own.underline { line } else { Stroke::NONE },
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
    part: NotePart,
    align: NoteAlign,
    /// How far the first line starts in.
    indent: f32,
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

/// The equation that starts at span `nth` of a line: its bytes with its signs, unless the caret is in it.
fn formula_at(drawing: &Drawing<'_>, spans: &[Span], nth: usize) -> Option<Range<usize>> {
    let [open, inner, close] = spans.get(nth..nth + 3)? else { return None };
    let whole = open.range.start..close.range.end;
    let typed_in = drawing.caret.is_some_and(|c| c > whole.start && c < whole.end);
    (open.look.mark && inner.look.math && close.look.mark && !typed_in).then_some(whole)
}

/// The stretches of code `code`, at byte `at` of the note, in the colours of its `language`.
fn coloured(code: &str, at: usize, language: Option<&str>, inks: Inks) -> Vec<Span> {
    let plain = Look { code: true, ..Look::default() };
    let words = language.map(|name| super::code::words(code, name)).unwrap_or_default();
    let mut out = Vec::new();
    let mut put = |range: Range<usize>, look: Look| {
        // A line break belongs to no line.
        let mut from = range.start;
        for piece in code[range].split('\n') {
            if !piece.is_empty() {
                out.push(Span { range: at + from..at + from + piece.len(), look });
            }
            from += piece.len() + 1;
        }
    };
    let mut done = 0;
    for (range, word) in words {
        let ink = word.ink(inks.text, inks.paper).map(|c| [c.r(), c.g(), c.b()]);
        put(done..range.start, plain);
        done = range.end;
        put(range, Look { color: ink, italic: word == super::code::Word::Comment, ..plain });
    }
    put(done..code.len(), plain);
    out
}

/// One line of the note, `line`, laid out in `width`. `spans` are its stretches, at bytes of the note from `at`; its equations
/// are added to `maths`.
fn line_galley(
    ui: &Ui,
    drawing: &Drawing<'_>,
    (line, at): (&str, usize),
    spans: &[Span],
    dress: Dress,
    width: f32,
    maths: &mut Vec<MathAt>,
) -> Arc<Galley> {
    let Dress { lead, live, .. } = dress;
    let mut job = LayoutJob { text: line.to_owned(), ..Default::default() };
    job.wrap.max_width = width;
    let mut sections = Vec::with_capacity(spans.len() + 1);
    let mut stands: Vec<Range<usize>> = Vec::new();
    job.halign = match dress.align {
        NoteAlign::Center => egui::Align::Center,
        NoteAlign::Right => egui::Align::RIGHT,
        NoteAlign::Left | NoteAlign::Justify => egui::Align::LEFT,
    };
    job.justify = dress.align == NoteAlign::Justify;
    let room = drawing.style.word / 100.0 * drawing.style.size;
    let mut leading_space = dress.indent;
    let mut push = |range: Range<usize>, format: TextFormat| {
        if !range.is_empty() || line.is_empty() {
            // More room between words is room after each space.
            let mut from = range.start;
            for (at, _) in line[range.clone()].match_indices(' ').filter(|_| room > 0.0 && format.font_id.size > HIDDEN) {
                let at = range.start + at;
                if from < at {
                    sections.push(LayoutSection { leading_space, byte_range: ByteIndex(from)..ByteIndex(at), format: format.clone() });
                    leading_space = 0.0;
                }
                let wider = TextFormat { extra_letter_spacing: format.extra_letter_spacing + room, ..format.clone() };
                sections.push(LayoutSection { leading_space, byte_range: ByteIndex(at)..ByteIndex(at + 1), format: wider });
                leading_space = 0.0;
                from = at + 1;
            }
            if from < range.end || line.is_empty() {
                sections.push(LayoutSection { leading_space, byte_range: ByteIndex(from)..ByteIndex(range.end), format });
                leading_space = 0.0;
            }
        }
    };
    let words = |look: &Look| {
        let mut look = *look;
        look.code |= dress.mono;
        look.italic |= dress.italic;
        let mut format = format_in(drawing.style, drawing.inks, &look, dress.part);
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
    // A line of marks alone is as high as one with words: its caret has a place, and what follows stands clear of it.
    // The comment with a block's place and size shows nowhere.
    let tagged = |span: &Span| span.look.tag && (!dress.bare || line[span.range.start - at..].trim_start().starts_with("<!--"));
    let alone = !line.is_empty() && (lead >= line.len() || spans.iter().all(|s| s.range.end <= at + lead || tagged(s)));
    let unseen = TextFormat { line_height: if alone { words(&Look::default()).line_height } else { Some(HIDDEN) }, ..hidden() };
    if lead > 0 {
        push(0..lead, unseen.clone());
    }
    let mut past = 0;
    for (nth, span) in spans.iter().enumerate() {
        if span.range.start < past {
            continue;
        }
        if !dress.bare
            && let Some(whole) = formula_at(drawing, spans, nth)
        {
            let format = words(&Look { code: false, math: false, italic: false, mark: false, ..spans[nth + 1].look });
            let latex = &line[whole.start + 1 - at..whole.end - 1 - at];
            let pen = Pen { face: drawing.math, words: drawing.style.face, size: format.font_id.size, ink: format.color };
            if let Some(drawn) = equation::laid(ui, latex, pen, false, width - dress.indent) {
                let (range, high) = (whole.start - at..whole.end - at, format.line_height.unwrap_or(format.font_id.size * 1.4));
                let down = equation::baseline(ui, &format.font_id, high);
                // Its row is high enough for all of it.
                let past_row = (drawn.over - down).max(drawn.under + down) - high * 0.5;
                let count = line[range.clone()].chars().count();
                let room = TextFormat {
                    line_height: Some(high + 2.0 * past_row.max(0.0)),
                    extra_letter_spacing: (drawn.width - count as f32 * HIDDEN).max(0.0) / count.saturating_sub(1).max(1) as f32,
                    ..hidden()
                };
                // An equation's first letter has none of it: egui puts it before each letter of a section, the first too.
                let first = range.start..range.start + 1;
                push(first.clone(), TextFormat { extra_letter_spacing: 0.0, ..room.clone() });
                push(first.end..range.end, room);
                stands.push(range);
                past = whole.end;
                maths.push(MathAt { at: 0, range: whole, drawn, down, ink: format.color });
                continue;
            }
        }
        let range = span.range.start.max(at + lead) - at..span.range.end.max(at + lead) - at;
        if dress.bare && !span.look.mark {
            push(range, words(&Look { bullet: false, ..span.look }));
        } else if tagged(span) || (span.look.mark && !live && !dress.bare) {
            push(range, unseen.clone());
        } else {
            push(range, words(&span.look));
        }
    }
    if !stands.is_empty() {
        // The words stay in the middle of a row an equation makes higher, as the equation is.
        for section in &mut sections {
            section.format.valign = egui::Align::Center;
        }
    }
    // The room of an equation is one word: no line breaks in it.
    for range in stands {
        let letters = equation::stood_in(&line[range.clone()]);
        job.text.replace_range(range, &letters);
    }
    // The spaces of what doesn't show take no part in filling a justified line.
    if job.justify {
        for section in sections.iter().filter(|s| s.format.font_id.size <= HIDDEN) {
            let range = section.byte_range.start.0..section.byte_range.end.0;
            let filled = job.text[range.clone()].replace(' ', "_");
            job.text.replace_range(range, &filled);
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
        Kind::Divider | Kind::PageBreak => row * 0.8,
        Kind::Table => (source.split('\n').count().saturating_sub(1)) as f32 * (row + 8.0) + 16.0,
        Kind::Formula => row * 1.6,
        _ => row * 3.0,
    }
}

/// The room a block takes around its words, in points.
struct Room {
    /// From the block before it to where its ground or its lines start.
    top: f32,
    /// From the block before it to its words.
    words: f32,
    /// Between its words and its lines, over and under them.
    pad: f32,
    /// The same at its sides.
    side: f32,
    /// How far in it stands.
    inset: f32,
    after: f32,
}

impl Room {
    fn around(style: &NotesStyle, kind: &Kind, look: &PartLook, (cites, boxed): (bool, bool), first: bool) -> Self {
        let over = match kind {
            Kind::Heading(level) if !first => style.size * if *level < 3 { 0.7 } else { 0.4 },
            _ if boxed => BOX_PAD,
            _ => 0.0,
        };
        // A citation stands apart from the words around it.
        let apart = if cites { style.size * 0.45 } else { 0.0 };
        let before = apart + if first { 0.0 } else { look.before / 100.0 * style.size };
        let lined = look.border != NoteBorder::None;
        // A ground and lines are drawn close around the words.
        let close = look.is_framed() || lined;
        let top = before + if close { over - if boxed { BOX_PAD } else { 0.0 } } else { 0.0 };
        let pad = if boxed || !lined && look.background.is_none() { 0.0 } else { style.size * 0.35 };
        let side = if boxed || !(look.is_framed() || look.border == NoteBorder::Left) { 0.0 } else { style.size * 0.7 };
        // Blocks breathe a little, and boxes more.
        let breath = if boxed { style.paragraph.max(50.0) } else { style.paragraph };
        let after = apart + style.size * (look.after + breath) / 100.0;
        Self { top, words: over + before + pad, pad, side, inset: look.inset / 100.0 * style.size, after }
    }
}

/// Where a line stands in its block.
#[derive(Clone, Copy)]
struct Place {
    nth: usize,
    /// The block draws itself in place of its text.
    own: bool,
    cites: bool,
    caret_here: bool,
}

/// How a line of a block of `kind` is dressed; `lead` is what starts it as the kind of line it is.
/// The words of a table's cell in at most `width`, and the equations among them.
pub(super) fn cell(ui: &Ui, drawing: &Drawing<'_>, text: &str, width: f32) -> (Arc<Galley>, Vec<MathAt>) {
    let mut maths = Vec::new();
    let dress = Dress {
        part: NotePart::Text,
        align: NoteAlign::Left,
        indent: 0.0,
        italic: false,
        color: None,
        mono: false,
        bare: false,
        lead: 0,
        live: false,
        source: false,
        behind: None,
    };
    let galley = line_galley(ui, drawing, (text, 0), &markdown::spans(text), dress, width, &mut maths);
    for math in &mut maths {
        math.at = markdown::char_of(text, math.range.start);
    }
    (galley, maths)
}

fn dress_of(drawing: &Drawing<'_>, kind: &Kind, look: &PartLook, at: Place, (lead, align): (usize, NoteAlign)) -> Dress {
    let (style, inks) = (drawing.style, drawing.inks);
    let Place { nth, own, cites, caret_here } = at;
    let bare = own || matches!(kind, Kind::Code { .. } | Kind::Html | Kind::Properties);
    Dress {
        part: if cites { NotePart::Text } else { cast(kind, cites) },
        align,
        indent: if *kind == Kind::Text && align != NoteAlign::Center { style.indent / 100.0 * style.size } else { 0.0 },
        italic: matches!(kind, Kind::Quote),
        color: match (cites, nth) {
            (true, 0) => Some(inks.cite.title),
            (true, _) => Some(inks.cite.words),
            _ => (*kind == Kind::Quote && look.color.is_none()).then_some(inks.quote),
        },
        source: cites && nth == 0,
        behind: (cites && nth > 0 && style.cite == CiteLook::Marker).then(|| inks.cite.tint.gamma_multiply(0.28)),
        mono: bare,
        bare,
        lead: if bare { 0 } else { lead },
        // The address in a citation's source never shows: it is long, and nothing to type in.
        live: caret_here && !(cites && nth == 0),
    }
}

/// The stretches of the code in block `source` in their colours, none for another block, and the language it is in.
fn colours_of(source: &str, part: &Part, inks: Inks) -> (Vec<Span>, Option<(&'static str, bool)>) {
    let at = part.range.start;
    match &part.kind {
        Kind::Code { language, .. } => {
            let Some(from) = source.find('\n').map(|n| n + 1) else { return (Vec::new(), None) };
            let closed = source[from..].rfind('\n').filter(|n| source[from + n + 1..].trim_start().starts_with("```"));
            let ends_at_once = source[from..].trim_start().starts_with("```");
            let to = if ends_at_once { from } else { closed.map_or(source.len(), |n| from + n + 1) };
            let code = &source[from..to];
            let found = super::code::language(language, code);
            (coloured(code, at + from, found.map(|(name, _)| name), inks), found)
        }
        Kind::Html => {
            let shown = frame::bare(source);
            let mut spans = coloured(shown, at, super::code::named("html"), inks);
            if shown.len() < source.len() {
                spans.push(Span { range: at + shown.len()..at + source.len(), look: Look { mark: true, tag: true, ..Look::default() } });
            }
            (spans, None)
        }
        _ => (Vec::new(), None),
    }
}

/// Lays `text` out as `drawing` says.
pub(super) fn compose(ui: &Ui, text: &str, drawing: &Drawing<'_>) -> Page {
    let style = drawing.style;
    let spans = markdown::spans(text);
    let kinds = markdown::lines(text);
    let row = style.size * style.spacing;
    let mut galleys: Vec<Arc<Galley>> = Vec::with_capacity(kinds.len());
    let mut lines: Vec<LineAt> = Vec::with_capacity(kinds.len());
    let mut parts: Vec<PartAt> = Vec::new();
    let mut maths = Vec::new();
    let (mut y, mut span_at) = (0.0f32, 0usize);
    for part in blocks::parts(text) {
        let source = &text[part.range.clone()];
        let live = drawing.caret.is_some_and(|c| (part.range.start..=part.range.end).contains(&c));
        let cites = cites(source, &part.kind);
        let own = shows(&part.kind);
        let boxed = matches!(part.kind, Kind::Callout { .. } | Kind::Code { live: false, .. } | Kind::Html);
        let shut = matches!(part.kind, Kind::Callout { folded: Some(true), .. }) && !live && !drawing.printing;
        let first = lines.len();
        let frame = drawing.sizing.filter(|(index, _)| *index == parts.len()).map_or_else(|| frame::of(source, &part.kind), |(_, f)| f);
        // Code stands on a ground of its own, as wide and as high as the note says.
        let framed = matches!(part.kind, Kind::Code { live: false, .. } | Kind::Html);
        let wide = frame.width.filter(|_| framed).map_or(drawing.width, |w| (w * drawing.scale).clamp(40.0_f32.min(drawing.width), drawing.width));
        let aside = frame::inset(frame.align.filter(|_| framed), wide, drawing.width);
        let (colours, language) = colours_of(source, &part, drawing.inks);
        let mut colours = colours.into_iter().peekable();
        let look = look_of(style, &part.kind, cites);
        let room = Room::around(style, &part.kind, &look, (cites, boxed), parts.is_empty());
        let from = y + room.top;
        y += room.words;
        if framed {
            // The name of its language stands over its lines.
            y += style.size * 1.1;
        }
        let (pad, side, inset) = (room.pad, room.side, room.inset);
        let mut start = part.range.start;
        for (nth, line) in source.split('\n').enumerate() {
            let range = start..start + line.len();
            start = range.end + 1;
            let kind = kinds.get(lines.len()).cloned().unwrap_or(Line::Text);
            let from_span = span_at;
            while spans.get(span_at).is_some_and(|s| s.range.start < range.end) {
                span_at += 1;
            }
            let mut line_spans = &spans[from_span..span_at];
            let mut own_spans = Vec::new();
            while let Some(span) = colours.next_if(|s| s.range.start <= range.end) {
                own_spans.push(span);
            }
            if !own_spans.is_empty() {
                line_spans = &own_spans;
            }
            // The span of the line break itself.
            while spans.get(span_at).is_some_and(|s| s.range.start == range.end && s.range.end == range.end + 1) {
                span_at += 1;
            }
            let caret_here = drawing.caret.is_some_and(|c| (range.start..=range.end).contains(&c));
            let fence = matches!(kind, Line::Fence) && matches!(part.kind, Kind::Code { .. });
            let gone = (own && !live) || (shut && nth > 0) || (fence && !caret_here) || (part.kind == Kind::Properties && !live);
            let depth = blocks::indent(line) as f32;
            let left = style.size * left_of(&kind, own, boxed || cites, cites && style.cite == CiteLook::Marks, depth) + inset + side + aside;
            let at = Place { nth, own, cites, caret_here };
            // A line may have an alignment of its own.
            let own_align = if own || matches!(part.kind, Kind::Code { .. } | Kind::Html) { None } else { markdown::aligned(line) };
            let align = own_align.map_or(look.align, |a| a.align);
            let dress = dress_of(drawing, &part.kind, &look, at, (own_align.map_or_else(|| lead_of(line, &kind), |a| a.start), align));
            let lead = dress.lead;
            let top = y;
            let mut shift = 0.0;
            let galley = if gone {
                let mut job = LayoutJob::single_section(line.to_owned(), hidden());
                job.wrap.max_width = f32::INFINITY;
                ui.fonts_mut(|fonts| fonts.layout_job(job))
            } else {
                let right = if boxed { style.size * 0.9 } else { side };
                let room = (aside + wide - left - right).max(40.0);
                shift = match align {
                    NoteAlign::Center => room * 0.5,
                    NoteAlign::Right => room,
                    NoteAlign::Left | NoteAlign::Justify => 0.0,
                };
                line_galley(ui, drawing, (line, range.start), line_spans, dress, room, &mut maths)
            };
            if !gone {
                // An empty line between a citation's paragraphs is half as high, unless it is being typed in.
                let spacer = cites && nth > 0 && lead >= line.len() && !caret_here;
                y += galley.rect.height() * if spacer { 0.5 } else { 1.0 };
                if cites && nth == 0 {
                    y += style.size * 0.4;
                }
            }
            galleys.push(galley.clone());
            lines.push(LineAt { range, lead, left, laid: galley, shift, top, bottom: y });
        }
        let gap = own.then_some(y);
        if own && !(live && matches!(part.kind, Kind::Table | Kind::Divider | Kind::PageBreak)) {
            let kept = drawing.heights.get(&shown_key(source, drawing.width)).copied();
            y += kept.unwrap_or_else(|| guessed_height(&part.kind, source, row));
        }
        y += if boxed { BOX_PAD } else { pad };
        let mut rest = 0;
        if let Some(high) = frame.height.filter(|_| framed).map(|h| h * drawing.scale) {
            let end = from + high;
            if y > end + 0.5 && !live && !drawing.printing && !drawing.open.contains(&parts.len()) {
                // What is under its lower edge doesn't show; a line there says how much that is.
                let last = end - BOX_PAD - row;
                for (line, galley) in lines[first..].iter_mut().zip(&mut galleys[first..]) {
                    if line.bottom > last && line.bottom > line.top {
                        rest += 1;
                        let mut job = LayoutJob::single_section(text[line.range.clone()].to_owned(), hidden());
                        job.wrap.max_width = f32::INFINITY;
                        *galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                        line.laid = galley.clone();
                        (line.top, line.bottom) = (last, last);
                    }
                }
                y = end;
            }
            y = y.max(end);
        }
        let lines = first..lines.len();
        parts.push(PartAt { part, lines, top: from, bottom: y, gap, live, cites, frame, inset: aside, width: wide, rest, language });
        // Blocks breathe a little, and boxes more.
        y += room.after;
    }
    // The characters before each equation, counted once from the one before it.
    let (mut chars, mut bytes) = (0, 0);
    for math in &mut maths {
        chars += text[bytes..math.range.start].chars().count();
        bytes = math.range.start;
        math.at = chars;
    }
    let galley = Arc::new(together(ui, text, drawing, &galleys, &lines, y));
    Page { galley, lines, parts, starts: Vec::new(), apart: HashMap::new(), maths }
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
            row.pos = egui::pos2(line.left + line.shift, line.top) + placed.pos.to_vec2();
            bounds |= row.visuals.mesh_bounds.translate(row.pos.to_vec2());
        }
    }
    galley.rect = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(drawing.width, height));
    galley.mesh_bounds = bounds;
    galley
}

impl LineAt {
    /// How tall the first row of its words is; nothing for a line that doesn't show.
    pub fn row(&self) -> f32 {
        self.laid.rows.first().map_or(0.0, |row| row.height()).min(self.bottom - self.top)
    }
}

impl Page {
    /// The line that holds byte `at`.
    pub fn line_at(&self, at: usize) -> Option<&LineAt> {
        self.lines.iter().find(|line| at <= line.range.end)
    }

    /// The block at `y`, or the closer one of the two that `y` is between; none below the last.
    pub fn part_at(&self, y: f32) -> Option<usize> {
        let below = self.parts.iter().position(|p| y <= p.bottom)?;
        let above = below.checked_sub(1);
        let nearer = |a: &usize| self.parts.get(*a).zip(self.parts.get(below)).is_some_and(|(a, b)| y - a.bottom < b.top - y);
        Some(above.filter(nearer).unwrap_or(below))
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
