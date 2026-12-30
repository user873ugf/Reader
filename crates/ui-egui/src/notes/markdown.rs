//! The notes' Markdown as the editor shows and changes it: the source laid out with its formatting (headings larger,
//! bold, italic, struck, highlighted and coloured text, lists, quotes, code), the blocks the "/" menu and the toolbar
//! insert, and the edits typing makes (a list continued by Enter).
//!
//! Everything here works on the note's text alone, so it is tested without a window.

use std::ops::Range;

use super::style::NoteAlign;

/// What a part of the source is, for its look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// 0 for body text, 1 to 3 for a heading's level.
    pub heading: u8,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub highlight: bool,
    pub link: bool,
    /// Markdown's own marks (`**`, `# `, `- `): drawn faint.
    pub mark: bool,
    /// A list's bullet, number or check box, or a quote's bar: drawn in the accent colour.
    pub bullet: bool,
    pub quote: bool,
    /// A done task's text.
    pub done: bool,
    /// `<span style="color:#rrggbb">`: the text's colour.
    pub color: Option<[u8; 3]>,
    /// `<mark style="background:#rrggbb">`: the colour behind the text.
    pub back: Option<[u8; 3]>,
    /// `<span style="font-size:1.4em">`: hundredths of the size its block has.
    pub size: Option<u16>,
    /// `$x$`: a formula in the line.
    pub math: bool,
    /// A mark that is a tag of colour, size or alignment, which never shows.
    pub tag: bool,
}

/// One styled stretch of the source, by byte range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub look: Look,
}

/// What a line of the source is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Blank,
    Heading(u8),
    /// A bullet (`- `, `* `, `+ `) at an indent of `indent` spaces.
    Bullet {
        indent: usize,
    },
    /// `1. ` at an indent: its number.
    Numbered {
        indent: usize,
        number: u64,
    },
    /// `- [ ] ` or `- [x] `.
    Task {
        indent: usize,
        done: bool,
    },
    Quote,
    /// `> [!NOTE]`: the first line of a highlighted box.
    Callout,
    /// A fenced code block's fence (```).
    Fence,
    /// A line inside a fenced code block.
    Code,
    /// `---`, `***` or `___`.
    Rule,
    /// A table row (`| a | b |`).
    TableRow,
    Text,
}

/// The longest note the editor lays out with formatting; a longer one shows as plain text (still edited and saved).
pub const MAX_STYLED_BYTES: usize = 1 << 20;

/// What kind each line of `text` is, in order.
pub fn lines(text: &str) -> Vec<Line> {
    let mut fenced = false;
    text.split('\n')
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                fenced = !fenced;
                return Line::Fence;
            }
            if fenced {
                return Line::Code;
            }
            classify(line)
        })
        .collect()
}

/// What `line` is, outside a code block.
pub(super) fn classify(line: &str) -> Line {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[indent..];
    if rest.trim().is_empty() {
        return Line::Blank;
    }
    let hashes = rest.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
        return Line::Heading(hashes.min(3) as u8);
    }
    let compact: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() >= 3 && ["-", "*", "_"].iter().any(|m| compact.chars().all(|c| c.to_string() == *m)) {
        return Line::Rule;
    }
    if let Some(after) = rest.strip_prefix("> ").or_else(|| rest.strip_prefix('>')) {
        return if after.trim_start().starts_with("[!") { Line::Callout } else { Line::Quote };
    }
    for bullet in ["- ", "* ", "+ "] {
        if let Some(after) = rest.strip_prefix(bullet) {
            if let Some(done) = task_box(after) {
                return Line::Task { indent, done };
            }
            return Line::Bullet { indent };
        }
    }
    if let Some((number, _)) = numbered(rest) {
        return Line::Numbered { indent, number };
    }
    if rest.starts_with('|') {
        return Line::TableRow;
    }
    Line::Text
}

/// `[ ] ` or `[x] ` at the start of `text`: whether the task is done.
fn task_box(text: &str) -> Option<bool> {
    let head = text.get(..3)?;
    let rest = &text[3..];
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    match head {
        "[ ]" => Some(false),
        "[x]" | "[X]" => Some(true),
        _ => None,
    }
}

/// `12. ` at the start of `text`: the number and the bytes of the marker.
fn numbered(text: &str) -> Option<(u64, usize)> {
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 9 || !text[digits..].starts_with(". ") {
        return None;
    }
    Some((text[..digits].parse().ok()?, digits + 2))
}

/// The styled stretches of `text`, covering every byte once, in order.
pub fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let kinds = lines(text);
    let mut start = 0;
    for (line, kind) in text.split('\n').zip(kinds) {
        line_spans(line, start, &kind, &mut out);
        let end = start + line.len();
        if end < text.len() {
            out.push(Span { range: end..end + 1, look: Look::default() });
        }
        start = end + 1;
    }
    out
}

/// The stretches of one line at byte `at` of the note.
fn line_spans(line: &str, at: usize, kind: &Line, out: &mut Vec<Span>) {
    let mark = Look { mark: true, ..Look::default() };
    let bullet = Look { bullet: true, ..Look::default() };
    let whole = |look: Look, out: &mut Vec<Span>| {
        if !line.is_empty() {
            out.push(Span { range: at..at + line.len(), look });
        }
    };
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    match kind {
        Line::Blank | Line::Rule => whole(mark, out),
        Line::Fence => whole(Look { code: true, mark: true, ..Look::default() }, out),
        Line::Code => whole(Look { code: true, ..Look::default() }, out),
        Line::TableRow => inline_spans(line, at, Look { code: false, ..Look::default() }, out),
        Line::Heading(level) => {
            let hashes = line[indent..].bytes().take_while(|b| *b == b'#').count() + 1;
            let body = Look { heading: *level, bold: true, ..Look::default() };
            out.push(Span { range: at..at + indent + hashes, look: Look { mark: true, ..body } });
            inline_spans(&line[indent + hashes..], at + indent + hashes, body, out);
        }
        Line::Quote | Line::Callout => {
            let marker = indent + if line[indent..].starts_with("> ") { 2 } else { 1 };
            let body = Look { quote: true, ..Look::default() };
            out.push(Span { range: at..at + marker, look: Look { bullet: true, quote: true, ..Look::default() } });
            let body = if *kind == Line::Callout { Look { bold: true, ..body } } else { body };
            inline_spans(&line[marker..], at + marker, body, out);
        }
        Line::Bullet { .. } => {
            out.push(Span { range: at..at + indent + 2, look: bullet });
            inline_spans(&line[indent + 2..], at + indent + 2, Look::default(), out);
        }
        Line::Numbered { .. } => {
            let marker = indent + numbered(&line[indent..]).map_or(0, |(_, n)| n);
            out.push(Span { range: at..at + marker, look: bullet });
            inline_spans(&line[marker..], at + marker, Look::default(), out);
        }
        Line::Task { done, .. } => {
            let marker = (indent + 6).min(line.len());
            out.push(Span { range: at..at + marker, look: bullet });
            let body = if *done { Look { done: true, strike: true, ..Look::default() } } else { Look::default() };
            inline_spans(&line[marker..], at + marker, body, out);
        }
        Line::Text => inline_spans(line, at, Look::default(), out),
    }
}

/// A pair of marks that wraps text, with the look it gives.
struct Pair {
    open: &'static str,
    close: &'static str,
    apply: fn(&mut Look),
}

const PAIRS: [Pair; 10] = [
    Pair {
        open: "***",
        close: "***",
        apply: |l| {
            l.bold = true;
            l.italic = true;
        },
    },
    Pair { open: "**", close: "**", apply: |l| l.bold = true },
    Pair { open: "__", close: "__", apply: |l| l.bold = true },
    Pair { open: "~~", close: "~~", apply: |l| l.strike = true },
    Pair { open: "==", close: "==", apply: |l| l.highlight = true },
    Pair { open: "<u>", close: "</u>", apply: |l| l.underline = true },
    Pair { open: "%%", close: "%%", apply: |l| l.mark = true },
    Pair { open: "<mark>", close: "</mark>", apply: |l| l.highlight = true },
    Pair { open: "*", close: "*", apply: |l| l.italic = true },
    Pair { open: "_", close: "_", apply: |l| l.italic = true },
];

/// The stretches of inline text `text` at byte `at`, each in `base` plus its own marks.
fn inline_spans(text: &str, at: usize, base: Look, out: &mut Vec<Span>) {
    let mark = Look { mark: true, ..base };
    let mut plain = 0;
    let mut i = 0;
    let flush = |from: usize, to: usize, out: &mut Vec<Span>| {
        if to > from {
            out.push(Span { range: at + from..at + to, look: base });
        }
    };
    while i < text.len() {
        let rest = &text[i..];
        // `\*`: the character itself.
        if let Some(escaped) = rest.strip_prefix('\\').and_then(|r| r.chars().next()).filter(char::is_ascii_punctuation) {
            flush(plain, i, out);
            out.push(Span { range: at + i..at + i + 1, look: mark });
            out.push(Span { range: at + i + 1..at + i + 1 + escaped.len_utf8(), look: base });
            i += 1 + escaped.len_utf8();
            plain = i;
            continue;
        }
        // Where a block stands and how large it is, in a comment behind it.
        if let Some((comment, _)) = rest.starts_with("<!--").then(|| super::frame::comment(rest)).flatten().filter(|(at, _)| at.start == 0) {
            flush(plain, i, out);
            out.push(Span { range: at + i..at + i + comment.end, look: Look { mark: true, tag: true, ..base } });
            i += comment.end;
            plain = i;
            continue;
        }
        // $x$: a formula, not two prices ("$5 and $6").
        if let Some(inner) = math_at(rest) {
            flush(plain, i, out);
            out.push(Span { range: at + i..at + i + 1, look: mark });
            out.push(Span { range: at + i + 1..at + i + 1 + inner, look: Look { math: true, italic: true, ..base } });
            out.push(Span { range: at + i + 1 + inner..at + i + 2 + inner, look: mark });
            i += inner + 2;
            plain = i;
            continue;
        }
        // [[note]], [[note|text]] and [^1], and an address or a #tag as it is.
        if let Some((shown, whole)) = wiki_at(rest) {
            flush(plain, i, out);
            out.push(Span { range: at + i..at + i + shown.start, look: mark });
            out.push(Span { range: at + i + shown.start..at + i + shown.end, look: Look { link: true, ..base } });
            out.push(Span { range: at + i + shown.end..at + i + whole, look: mark });
            i += whole;
            plain = i;
            continue;
        }
        let word_starts = !text[..i].ends_with(|c: char| c.is_alphanumeric() || c == '/' || c == '_');
        if let Some(len) = word_starts.then(|| bare_link(rest)).flatten() {
            flush(plain, i, out);
            out.push(Span { range: at + i..at + i + len, look: Look { link: true, ..base } });
            i += len;
            plain = i;
            continue;
        }
        // `code`: nothing inside is formatting.
        if rest.starts_with('`')
            && let Some(end) = rest[1..].find('`')
        {
            flush(plain, i, out);
            out.push(Span { range: at + i..at + i + 1, look: mark });
            out.push(Span { range: at + i + 1..at + i + 1 + end, look: Look { code: true, ..base } });
            out.push(Span { range: at + i + 1 + end..at + i + 2 + end, look: mark });
            i += end + 2;
            plain = i;
            continue;
        }
        // [text](target) and ![alt](picture).
        if let Some((label, whole)) = link_at(rest) {
            flush(plain, i, out);
            let open = if rest.starts_with('!') { 2 } else { 1 };
            out.push(Span { range: at + i..at + i + open, look: mark });
            inline_spans(&rest[open..open + label], at + i + open, Look { link: true, ..base }, out);
            out.push(Span { range: at + i + open + label..at + i + whole, look: mark });
            i += whole;
            plain = i;
            continue;
        }
        // <span style="color:#rrggbb">text</span> and the other tags of a style.
        if let Some(tag) = tag_at(rest) {
            flush(plain, i, out);
            let hidden = Look { mark: true, tag: true, ..base };
            out.push(Span { range: at + i..at + i + tag.open, look: hidden });
            let look = match tag.gives {
                Gives::Color(color) => Look { color: Some(color), ..base },
                Gives::Back(back) => Look { back: Some(back), ..base },
                Gives::Size(size) => Look { size: Some(scaled(base.size, size)), ..base },
                Gives::Align(_) => base,
            };
            inline_spans(&rest[tag.open..tag.open + tag.inner], at + i + tag.open, look, out);
            let close = tag.open + tag.inner;
            out.push(Span { range: at + i + close..at + i + close + tag.close, look: hidden });
            i += close + tag.close;
            plain = i;
            continue;
        }
        if let Some((pair, inner)) = PAIRS.iter().find_map(|p| pair_at(rest, p).map(|inner| (p, inner))) {
            flush(plain, i, out);
            let mut look = base;
            (pair.apply)(&mut look);
            out.push(Span { range: at + i..at + i + pair.open.len(), look: Look { mark: true, ..look } });
            inline_spans(&rest[pair.open.len()..pair.open.len() + inner], at + i + pair.open.len(), look, out);
            let close = pair.open.len() + inner;
            out.push(Span { range: at + i + close..at + i + close + pair.close.len(), look: Look { mark: true, ..look } });
            i += close + pair.close.len();
            plain = i;
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    flush(plain, text.len(), out);
}

/// `pair` opening `text`, with text before its close: the inner text's length.
fn pair_at(text: &str, pair: &Pair) -> Option<usize> {
    let after = text.strip_prefix(pair.open)?;
    // An opening mark is followed by text, not a space ("2 * 3 * 4" is no emphasis).
    if after.starts_with(char::is_whitespace) || after.is_empty() {
        return None;
    }
    // A single `*` or `_` is not the start of a double one.
    if pair.open.len() == 1 && after.starts_with(pair.open) {
        return None;
    }
    // A mark written `\*` closes nothing.
    let escaped = |at: usize| after[..at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1;
    let inner = after.match_indices(pair.close).map(|(at, _)| at).find(|at| !escaped(*at))?;
    (inner > 0 && !after[..inner].ends_with(char::is_whitespace)).then_some(inner)
}

/// `[label](target)` or `![label](target)` at the start of `text`: the label's length and the whole's.
pub(super) fn link_at(text: &str) -> Option<(usize, usize)> {
    let open = if text.starts_with("![") {
        2
    } else if text.starts_with('[') {
        1
    } else {
        return None;
    };
    // The label ends at the `]` that closes it: brackets inside it come in pairs, or escaped.
    let (mut depth, mut escaped) = (0usize, false);
    let label = text[open..].char_indices().find_map(|(i, c)| {
        let skip = escaped;
        escaped = c == '\\' && !skip;
        match c {
            _ if skip => {}
            '[' => depth += 1,
            ']' if depth == 0 => return Some(i),
            ']' => depth -= 1,
            _ => {}
        }
        None
    })?;
    if !text[open + label..].starts_with("](") {
        return None;
    }
    let target = text[open + label + 2..].find(')')?;
    let line_break = text[..open + label + 2 + target].contains('\n');
    (!line_break).then_some((label, open + label + 2 + target + 1))
}

/// The formula `$…$` at the start of `text`: its length without the signs.
fn math_at(text: &str) -> Option<usize> {
    let after = text.strip_prefix('$')?;
    if after.starts_with(|c: char| c.is_whitespace() || c == '$') {
        return None;
    }
    let inner = after.match_indices('$').map(|(at, _)| at).find(|at| after[..*at].bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 0)?;
    let next = after[inner + 1..].chars().next();
    (inner > 0 && !after[..inner].ends_with(char::is_whitespace) && !after[..inner].contains('\n') && !next.is_some_and(|c| c.is_ascii_digit()))
        .then_some(inner)
}

/// `[[target]]`, `[[target|text]]` or `[^note]` at the start of `text`: the part that shows and the whole's length.
pub(super) fn wiki_at(text: &str) -> Option<(Range<usize>, usize)> {
    if text.starts_with("[^") {
        let end = text.find(']')?;
        return (end > 2 && !text[..end].contains(char::is_whitespace)).then_some((2..end, end + 1));
    }
    let open = if text.starts_with("![[") {
        3
    } else if text.starts_with("[[") {
        2
    } else {
        return None;
    };
    let end = open + text[open..].find("]]")?;
    if end == open || text[..end].contains('\n') {
        return None;
    }
    let shown = text[open..end].find('|').map_or(open, |bar| open + bar + 1);
    Some((if shown < end { shown } else { open }..end, end + 2))
}

/// An address (`https://…`) or a tag (`#idea/plato`) at the start of `text`: its length.
pub(super) fn bare_link(text: &str) -> Option<usize> {
    if text.starts_with("https://") || text.starts_with("http://") {
        let end = text.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '*' | '|')).unwrap_or(text.len());
        let address = text[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']']);
        return (address.len() > "https://".len()).then_some(address.len());
    }
    let tag = text.strip_prefix('#')?;
    let end = tag.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))).unwrap_or(tag.len());
    // A number alone is no tag ("#3").
    tag[..end].contains(char::is_alphabetic).then_some(end + 1)
}

/// What a tag of the note gives the text in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gives {
    Color([u8; 3]),
    Back([u8; 3]),
    /// Hundredths of the size around it.
    Size(u16),
    Align(NoteAlign),
}

impl Gives {
    fn is_colour(self) -> bool {
        matches!(self, Gives::Color(_) | Gives::Back(_))
    }
}

/// A tag, and the lengths of its opening, of the text in it and of its closing.
struct Tag {
    gives: Gives,
    open: usize,
    inner: usize,
    close: usize,
}

/// `size` hundredths of a text that is `around` hundredths of its block's size.
fn scaled(around: Option<u16>, size: u16) -> u16 {
    (u32::from(around.unwrap_or(100)) * u32::from(size) / 100).clamp(10, 1000) as u16
}

const TAGS: [(&str, &str, &str); 2] = [("<span style=\"", "<span", "</span>"), ("<mark style=\"", "<mark", "</mark>")];

/// What the opening tag at the start of `text` gives, and its length.
fn tag_head(text: &str) -> Option<(Gives, usize)> {
    let (tag, ..) = TAGS.into_iter().find(|(tag, ..)| text.starts_with(tag))?;
    let end = text.find('>')?;
    let style = text.get(tag.len()..end)?.strip_suffix('"')?;
    let gives = style.split(';').find_map(|one| {
        let (property, value) = one.split_once(':')?;
        let value = value.trim();
        // A colour may carry its opacity as two more digits, which the note keeps and the editor leaves out.
        let color = || parse_hex(value.get(..7)?);
        match property.trim() {
            "color" => color().map(Gives::Color),
            "background" | "background-color" => color().map(Gives::Back),
            "font-size" => {
                // 16 pixels are the usual size of a page's text.
                let (number, usual) = value.strip_suffix("em").map(|n| (n, 1.0)).or_else(|| value.strip_suffix("px").map(|n| (n, 16.0)))?;
                let size = number.trim().parse::<f32>().ok().filter(|n| n.is_finite())? / usual;
                Some(Gives::Size((size.clamp(0.1, 10.0) * 100.0).round() as u16))
            }
            "text-align" => Some(Gives::Align(match value {
                "left" => NoteAlign::Left,
                "center" => NoteAlign::Center,
                "right" => NoteAlign::Right,
                "justify" => NoteAlign::Justify,
                _ => return None,
            })),
            _ => None,
        }
    })?;
    Some((gives, end + 1))
}

/// The tag at the start of `text`, closed on the same line.
fn tag_at(text: &str) -> Option<Tag> {
    let text = text.split('\n').next()?;
    let (gives, open) = tag_head(text)?;
    let (_, name, close) = TAGS.into_iter().find(|(tag, ..)| text.starts_with(tag))?;
    // Its own closing, not that of one inside it.
    let (mut depth, mut at) = (1usize, open);
    loop {
        let next = at + text[at..].find('<')?;
        if text[next..].starts_with(close) {
            depth -= 1;
            if depth == 0 {
                return Some(Tag { gives, open, inner: next - open, close: close.len() });
            }
        } else if text[next..].starts_with(name) {
            depth += 1;
        }
        at = next + 1;
    }
}

/// The alignment a line has of its own, and where its words start and end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Aligned {
    pub align: NoteAlign,
    /// Where its tag starts.
    pub from: usize,
    pub start: usize,
    pub end: usize,
}

/// The alignment of `line`, whose tag is around all of its words.
pub(super) fn aligned(line: &str) -> Option<Aligned> {
    let from = own_marks(line);
    let tag = tag_at(&line[from..])?;
    let Gives::Align(align) = tag.gives else { return None };
    let (start, end) = (from + tag.open, from + tag.open + tag.inner);
    (end + tag.close == line.len()).then_some(Aligned { align, from, start, end })
}

/// Where the words of `line` start and end: past its own marks and the tag of its alignment.
pub(super) fn words_in(line: &str) -> Range<usize> {
    aligned(line).map_or_else(|| own_marks(line)..line.len(), |a| a.start..a.end)
}

/// The bytes of `line` before its words: its marks, and for the first line of a box all that is before its title.
fn own_marks(line: &str) -> usize {
    let marks = match classify(line) {
        Line::Callout => super::blocks::callout_head(line).map_or(line.len(), |head| head.title.start),
        _ => line_marks(line),
    };
    marks.min(line.len())
}

/// The tags in `line`, each with where it starts.
fn tags(line: &str) -> Vec<(usize, Tag)> {
    line.match_indices('<').filter_map(|(at, _)| Some((at, tag_at(&line[at..])?))).collect()
}

/// Where the tags that never show are in `line`.
pub(super) fn hidden_tags(line: &str) -> Vec<Range<usize>> {
    let mut out: Vec<_> = tags(line).iter().flat_map(|(at, t)| [*at..at + t.open, at + t.open + t.inner..at + t.open + t.inner + t.close]).collect();
    out.extend(super::frame::comment(line).map(|(at, _)| at));
    out.sort_by_key(|r| r.start);
    out
}

/// `text` without `cuts`, and the selection `from`..`to` (bytes) where it is then.
fn without(text: &str, mut cuts: Vec<Range<usize>>, from: usize, to: usize) -> Edited {
    cuts.sort_by_key(|c| c.start);
    let moved = |at: usize| at - cuts.iter().map(|c| c.end.min(at).saturating_sub(c.start)).sum::<usize>();
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for cut in &cuts {
        out.push_str(&text[done..cut.start]);
        done = cut.end;
    }
    out.push_str(&text[done..]);
    edited(out, moved(from), moved(to))
}

/// `text` without the tags an edit left half of, or put where they mean nothing; `None` when all are whole.
pub(super) fn mended(text: &str, caret: usize) -> Option<Edited> {
    let mut cuts: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    for (line, kind) in text.split('\n').zip(lines(text)) {
        let first = start;
        start += line.len() + 1;
        if matches!(kind, Line::Code | Line::Fence) || !line.contains("</") && !line.contains(" style=") {
            continue;
        }
        // The tags open so far: which kind, where, and whether it is one of the note's.
        let mut open: Vec<(&str, Range<usize>, Option<Gives>)> = Vec::new();
        for (at, _) in line.match_indices('<') {
            let rest = &line[at..];
            if let Some((_, name, _)) = TAGS.into_iter().find(|(_, name, _)| rest.starts_with(name)) {
                let head = tag_head(rest);
                open.push((name, at..at + head.map_or(0, |(_, len)| len), head.map(|(gives, _)| gives)));
            } else if let Some((_, name, close)) = TAGS.into_iter().find(|(.., close)| rest.starts_with(close)) {
                let end = at..at + close.len();
                match open.iter().rposition(|(of, ..)| *of == name) {
                    Some(n) => {
                        let (_, head, gives) = open.remove(n);
                        let whole = head.start == line_marks(line) && end.end == line.len();
                        if matches!(gives, Some(Gives::Align(_))) && !whole {
                            cuts.extend([first + head.start..first + head.end, first + end.start..first + end.end]);
                        }
                    }
                    None => cuts.push(first + end.start..first + end.end),
                }
            }
        }
        cuts.extend(open.into_iter().filter(|(.., gives)| gives.is_some()).map(|(_, head, _)| first + head.start..first + head.end));
    }
    let at = byte_of(text, caret);
    (!cuts.is_empty()).then(|| without(text, cuts, at, at))
}

/// Enter at char `caret` inside tags of its line: they end with the first line and start again on the next. `mark` is what the
/// next line starts with.
pub(super) fn split_tags(text: &str, caret: usize, mark: &str) -> Option<Edited> {
    let mut at = byte_of(text, caret);
    let line = line_around(text, at);
    let source = &text[line.clone()];
    let mut around: Vec<_> =
        tags(source).into_iter().filter(|(from, t)| (from + t.open..=from + t.open + t.inner).contains(&(at - line.start))).collect();
    // What is coloured or sized up to the caret stays behind.
    while let Some((from, tag)) = around.last()
        && !matches!(tag.gives, Gives::Align(_))
        && line.start + from + tag.open + tag.inner == at
    {
        at += tag.close;
        around.pop();
    }
    if around.is_empty() && at == byte_of(text, caret) {
        return None;
    }
    let closes: String = around.iter().rev().map(|(from, t)| &source[from + t.open + t.inner..from + t.open + t.inner + t.close]).collect();
    let opens: String = around.iter().map(|(from, t)| &source[*from..from + t.open]).collect();
    let piece = format!("{closes}\n{mark}{opens}");
    let mut out = text.to_owned();
    out.insert_str(at, &piece);
    Some(edited(out, at + piece.len(), at + piece.len()))
}

/// The lines the selection `anchor`..`caret` (chars) touches.
fn lines_of(text: &str, anchor: usize, caret: usize) -> Vec<Range<usize>> {
    let (from, to) = (byte_of(text, anchor.min(caret)), byte_of(text, anchor.max(caret)));
    let mut start = line_around(text, from).start;
    let mut out = Vec::new();
    loop {
        let line = line_around(text, start);
        let end = line.end;
        out.push(line);
        if end >= to || end >= text.len() {
            return out;
        }
        start = end + 1;
    }
}

/// Changes each line of the selection as `change` says (its new text, and where its words start in it); the selection stays on
/// the same words.
fn each_line(text: &str, anchor: usize, caret: usize, mut change: impl FnMut(&str) -> Option<(String, usize)>) -> Edited {
    let mut places = [byte_of(text, anchor), byte_of(text, caret)];
    let mut out = text.to_owned();
    for line in lines_of(text, anchor, caret).into_iter().rev() {
        let source = &text[line.clone()];
        let Some((new, words)) = change(source) else { continue };
        let was = words_in(source);
        for place in &mut places {
            if (line.start..=line.end).contains(place) {
                *place = line.start + words + (*place - line.start).clamp(was.start, was.end) - was.start;
            } else if *place > line.end {
                *place = *place + new.len() - source.len();
            }
        }
        out.replace_range(line, &new);
    }
    edited(out, places[0], places[1])
}

/// Aligns the lines of the selection, or takes their own alignment off.
pub fn align(text: &str, anchor: usize, caret: usize, to: Option<NoteAlign>) -> Edited {
    let one = lines_of(text, anchor, caret).len() == 1;
    each_line(text, anchor, caret, |line| {
        let fits = match classify(line) {
            Line::Blank => one,
            Line::Rule | Line::TableRow | Line::Fence | Line::Code => false,
            // A box without a title has nothing there to align.
            Line::Callout => !line[own_marks(line)..].trim().is_empty(),
            _ => true,
        };
        if !fits {
            return None;
        }
        let (marks, words) = (&line[..own_marks(line)], &line[words_in(line)]);
        let name = match to {
            None => return Some((format!("{marks}{words}"), marks.len())),
            Some(NoteAlign::Left) => "left",
            Some(NoteAlign::Center) => "center",
            Some(NoteAlign::Right) => "right",
            Some(NoteAlign::Justify) => "justify",
        };
        // A block of its own inside the line: other apps that read Markdown align it too, and keep reading what is in it.
        let open = format!("<span style=\"display:block;text-align:{name}\">");
        Some((format!("{marks}{open}{words}</span>"), marks.len() + open.len()))
    })
}

/// How the text at byte `at` of `line` looks: as what is before it.
pub(super) fn look_at(line: &str, at: usize) -> Look {
    let spans = spans(line);
    let words = |s: &&Span| !s.look.mark && !s.range.is_empty();
    let on = spans.iter().filter(words).rfind(|s| s.range.start < at && at <= s.range.end);
    on.or_else(|| spans.iter().filter(words).find(|s| s.range.contains(&at))).map(|s| s.look).unwrap_or_default()
}

/// `#rrggbb` as a colour.
pub fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    let digits = hex.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// What the toolbar and the "/" menu put in a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    Text,
    Heading1,
    Heading2,
    Heading3,
    Bullets,
    Numbers,
    Tasks,
    Quote,
    Callout,
    Code,
    Table,
    Divider,
    /// The exported note starts a new page here.
    PageBreak,
    /// A box whose text folds away under its title.
    Toggle,
    Formula,
    /// An equation among the words of a line.
    InlineFormula,
    /// A picture of this computer, copied beside the note.
    Picture,
    /// A picture at an address.
    PictureLink,
    Video,
    YouTube,
    /// A page at an address, shown in the note.
    Embed,
    Html,
}

impl Block {
    pub const ALL: [Block; 22] = [
        Block::Text,
        Block::Heading1,
        Block::Heading2,
        Block::Heading3,
        Block::Bullets,
        Block::Numbers,
        Block::Tasks,
        Block::Quote,
        Block::Callout,
        Block::Toggle,
        Block::Code,
        Block::Table,
        Block::Divider,
        Block::PageBreak,
        Block::Formula,
        Block::InlineFormula,
        Block::Picture,
        Block::PictureLink,
        Block::Video,
        Block::YouTube,
        Block::Embed,
        Block::Html,
    ];

    /// The name the menu shows and filters by (English; the panel translates it).
    pub fn label(self) -> &'static str {
        match self {
            Block::Text => "Text",
            Block::Heading1 => "Heading 1",
            Block::Heading2 => "Heading 2",
            Block::Heading3 => "Heading 3",
            Block::Bullets => "Bulleted list",
            Block::Numbers => "Numbered list",
            Block::Tasks => "To-do list",
            Block::Quote => "Quote",
            Block::Callout => "Callout box",
            Block::Code => "Code block",
            Block::Table => "Table",
            Block::Divider => "Divider",
            Block::PageBreak => "Page break",
            Block::Toggle => "Foldable box",
            Block::Formula => "Block equation",
            Block::InlineFormula => "Inline equation",
            Block::Picture => "Picture from this computer",
            Block::PictureLink => "Picture from a link",
            Block::Video => "Video from this computer",
            Block::YouTube => "YouTube video",
            Block::Embed => "Embed a link",
            Block::Html => "Interactive HTML",
        }
    }

    /// The id automation names it by.
    pub fn id(self) -> &'static str {
        match self {
            Block::Text => "text",
            Block::Heading1 => "heading1",
            Block::Heading2 => "heading2",
            Block::Heading3 => "heading3",
            Block::Bullets => "bullets",
            Block::Numbers => "numbers",
            Block::Tasks => "tasks",
            Block::Quote => "quote",
            Block::Callout => "callout",
            Block::Code => "code",
            Block::Table => "table",
            Block::Divider => "divider",
            Block::PageBreak => "page_break",
            Block::Toggle => "toggle",
            Block::Formula => "formula",
            Block::InlineFormula => "inline_formula",
            Block::Picture => "picture",
            Block::PictureLink => "picture_link",
            Block::Video => "video",
            Block::YouTube => "youtube",
            Block::Embed => "embed",
            Block::Html => "html",
        }
    }

    pub fn parse(id: &str) -> Option<Block> {
        Self::ALL.into_iter().find(|b| b.id() == id)
    }

    /// The icon the menus show it with.
    pub fn icon(self) -> &'static str {
        match self {
            Block::Text => "type",
            Block::Heading1 | Block::Heading2 | Block::Heading3 => "heading",
            Block::Bullets => "list",
            Block::Numbers => "list_numbered",
            Block::Tasks => "list-checks",
            Block::Quote => "message-square-quote",
            Block::Callout => "info",
            Block::Toggle => "chevron_right",
            Block::Code => "square-terminal",
            Block::Table => "rows-3",
            Block::Divider => "minus",
            Block::PageBreak => "file-plus-2",
            Block::Formula => "fx",
            Block::InlineFormula => "text_superscript",
            Block::Picture => "image-plus",
            Block::PictureLink => "image",
            Block::Embed => "globe",
            Block::Video | Block::YouTube => "film",
            Block::Html => "code-xml",
        }
    }

    /// The text the block starts a line with, and where the caret goes in it (bytes).
    pub(super) fn text(self) -> (&'static str, usize) {
        match self {
            Block::Text => ("", 0),
            Block::Heading1 => ("# ", 2),
            Block::Heading2 => ("## ", 3),
            Block::Heading3 => ("### ", 4),
            Block::Bullets => ("- ", 2),
            Block::Numbers => ("1. ", 3),
            Block::Tasks => ("- [ ] ", 6),
            Block::Quote => ("> ", 2),
            Block::Callout => ("> [!NOTE]\n> ", 12),
            Block::Code => ("```\n\n```", 4),
            Block::Table => ("| Column 1 | Column 2 |\n| --- | --- |\n|  |  |", 41),
            Block::Divider => ("---\n", 4),
            Block::PageBreak => ("<div style=\"page-break-after: always;\"></div>\n", 46),
            Block::Toggle => ("> [!note]- \n> ", 11),
            Block::Formula => ("$$\n\n$$", 3),
            Block::InlineFormula => ("$x$", 2),
            Block::Picture | Block::PictureLink | Block::Video | Block::YouTube => ("![]()", 4),
            Block::Embed => ("<iframe src=\"\"></iframe>", 13),
            Block::Html => ("```html live\n\n```", 13),
        }
    }
}

/// An edit of the note: its new text and where the selection ends up (char offsets: anchor, caret).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edited {
    pub text: String,
    pub anchor: usize,
    pub caret: usize,
}

/// The byte offset of char `at` in `text` (its end past the last char).
pub fn byte_of(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(b, _)| b)
}

/// The char offset of byte `at` in `text`.
pub fn char_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].chars().count()
}

pub(super) fn edited(text: String, anchor_byte: usize, caret_byte: usize) -> Edited {
    let anchor = char_of(&text, anchor_byte);
    let caret = char_of(&text, caret_byte);
    Edited { text, anchor, caret }
}

/// The byte range of the line that holds byte `at`.
pub(super) fn line_around(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    start..end
}

/// `block` put into `text` where the caret is (char `caret`): on the caret's line when it is empty, else on a new line
/// after it. `replace` is a char range taken out first (the "/" and what was typed after it).
pub fn insert_block(text: &str, caret: usize, replace: Option<Range<usize>>, block: Block) -> Edited {
    let mut text = text.to_owned();
    let mut at = byte_of(&text, caret);
    if let Some(range) = replace {
        let (start, end) = (byte_of(&text, range.start), byte_of(&text, range.end));
        text.replace_range(start..end, "");
        at = start;
    }
    if block == Block::InlineFormula {
        // It goes among the words, its first letter chosen to be typed over.
        text.insert_str(at, block.text().0);
        return edited(text, at + 1, at + 2);
    }
    let line = line_around(&text, at);
    let (insert, caret_in) = block.text();
    let (start, prefix) = if text[line.clone()].trim().is_empty() {
        text.replace_range(line.clone(), "");
        (line.start, "")
    } else {
        (line.end, "\n")
    };
    let piece = format!("{prefix}{insert}");
    text.insert_str(start, &piece);
    let caret = start + prefix.len() + caret_in;
    edited(text, caret, caret)
}

/// Inline formatting the toolbar and the keys put around the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    Bold,
    Italic,
    Underline,
    Strike,
    Highlight,
    Code,
    /// An equation, written in LaTeX.
    Math,
    /// The text's colour.
    Color([u8; 3]),
    /// The colour behind the text.
    Back([u8; 3]),
    /// The text's size, in hundredths of the size its block has.
    Size(u16),
    /// A link: the selection becomes its text.
    Link,
}

impl Wrap {
    fn marks(self) -> (String, String) {
        match self {
            Wrap::Bold => ("**".into(), "**".into()),
            Wrap::Italic => ("*".into(), "*".into()),
            Wrap::Underline => ("<u>".into(), "</u>".into()),
            Wrap::Strike => ("~~".into(), "~~".into()),
            Wrap::Highlight => ("==".into(), "==".into()),
            Wrap::Code => ("`".into(), "`".into()),
            Wrap::Math => ("$".into(), "$".into()),
            Wrap::Color([r, g, b]) => (format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">"), "</span>".into()),
            Wrap::Back([r, g, b]) => (format!("<mark style=\"background:#{r:02x}{g:02x}{b:02x}\">"), "</mark>".into()),
            Wrap::Size(size) => (format!("<span style=\"font-size:{}em\">", f32::from(size) / 100.0), "</span>".into()),
            Wrap::Link => ("[".into(), "](https://)".into()),
        }
    }
}

/// `wrap` applied to the selection `anchor`..`caret` (chars) of `text`: the marks put around the words of each of its lines, or
/// taken off when they already wrap them all. An empty selection gets the marks with the caret between them.
pub fn wrap(text: &str, anchor: usize, caret: usize, wrap: Wrap) -> Edited {
    let (from, to) = (byte_of(text, anchor.min(caret)), byte_of(text, anchor.max(caret)));
    let mut pieces = if wrap == Wrap::Link { Vec::new() } else { words_of_lines(text, from, to) };
    if wrap == Wrap::Math && from == to {
        return insert_block(text, caret, None, Block::InlineFormula);
    }
    if pieces.is_empty() {
        let (open, close) = wrap.marks();
        let out = format!("{}{open}{}{close}{}", &text[..from], &text[from..to], &text[to..]);
        if wrap == Wrap::Link {
            // The caret goes to the address, ready to type over "https://".
            let target = to + open.len() + 2;
            return edited(out, target, target + "https://".len());
        }
        return edited(out, from + open.len(), to + open.len());
    }
    let tagged = matches!(wrap, Wrap::Color(_) | Wrap::Back(_) | Wrap::Size(_));
    let (open, close) = wrap.marks();
    // Whether the marks are right around a piece already.
    let around = |p: &Range<usize>| {
        let stars = |at: usize| {
            let star = |c: &char| *c == '*';
            text[..at].chars().rev().take_while(star).count() + text[at..].chars().take_while(star).count()
        };
        // One star of two is no italics.
        let single = wrap != Wrap::Italic || stars(p.start) % 2 == 1 && stars(p.end) % 2 == 1;
        single && text[..p.start].ends_with(open.as_str()) && text[p.end..].starts_with(close.as_str())
    };
    if !tagged {
        // A selection that takes in the marks at its ends is of the words between them.
        for piece in &mut pieces {
            let words = &text[piece.clone()];
            let start = piece.start + if words.starts_with(open.as_str()) { open.len() } else { 0 };
            let end = piece.end - if words.ends_with(close.as_str()) { close.len() } else { 0 };
            if let Some(inner) = [start..end, start..piece.end, piece.start..end].into_iter().find(|p| p.start < p.end && around(p)) {
                *piece = inner;
            }
        }
    }
    let off = !tagged && pieces.iter().all(around);
    let mut out = text.to_owned();
    let (mut first, mut last) = (0, 0);
    for (nth, piece) in pieces.iter().enumerate().rev() {
        let (range, new, lead) = if tagged {
            retagged(text, piece.clone(), wrap)
        } else if off {
            (piece.start - open.len()..piece.end + close.len(), text[piece.clone()].to_owned(), 0)
        } else if around(piece) {
            (piece.clone(), text[piece.clone()].to_owned(), 0)
        } else {
            (piece.clone(), format!("{open}{}{close}", &text[piece.clone()]), open.len())
        };
        let trail = if lead > 0 { close.len() } else { 0 };
        if nth + 1 == pieces.len() {
            last = range.start + new.len() - trail;
        } else {
            last = last + new.len() - range.len();
        }
        first = range.start + lead;
        out.replace_range(range, &new);
    }
    if anchor <= caret { edited(out, first, last) } else { edited(out, last, first) }
}

/// The words of each line in `from`..`to`, without the marks of the lines and the spaces at their ends.
fn words_of_lines(text: &str, from: usize, to: usize) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    for (line, kind) in text.split('\n').zip(lines(text)) {
        let first = start;
        start += line.len() + 1;
        if start <= from || first >= to || matches!(kind, Line::Fence | Line::Code | Line::Rule | Line::TableRow) {
            continue;
        }
        let words = words_in(line);
        let (a, b) = ((first + words.start).max(from), (first + words.end).min(to));
        let Some(piece) = text.get(a..b.max(a)) else { continue };
        let (a, b) = (a + piece.len() - piece.trim_start().len(), b - (piece.len() - piece.trim_end().len()).min(b - a));
        if a < b {
            out.push(a..b);
        }
    }
    // A selection of part of a table or of code is taken as it is.
    out
}

/// `piece` of `text` in the colour or size `wrap`, in place of those it has: the stretch it takes the place of, its new text, and
/// how long the tag before its words is.
fn retagged(text: &str, piece: Range<usize>, wrap: Wrap) -> (Range<usize>, String, usize) {
    let same =
        |gives: Gives| matches!((wrap, gives), (Wrap::Color(_), Gives::Color(_)) | (Wrap::Back(_), Gives::Back(_)) | (Wrap::Size(_), Gives::Size(_)));
    let line = line_around(text, piece.start);
    let all: Vec<_> = tags(&text[line.clone()]).into_iter().filter(|(_, t)| same(t.gives)).map(|(at, t)| (line.start + at, t)).collect();
    let mut range = piece;
    // A tag around these words alone goes with them.
    while let Some((at, tag)) = all.iter().find(|(at, t)| at + t.open == range.start && at + t.open + t.inner == range.end) {
        range = *at..at + tag.open + tag.inner + tag.close;
    }
    let inside = all.iter().filter(|(at, t)| *at >= range.start && at + t.open + t.inner + t.close <= range.end);
    let cuts: Vec<_> = inside
        .flat_map(|(at, t)| {
            let end = at + t.open + t.inner;
            [at - range.start..at + t.open - range.start, end - range.start..end + t.close - range.start]
        })
        .collect();
    let words = without(&text[range.clone()], cuts, 0, 0).text;
    let wrap = match wrap {
        Wrap::Size(size) => {
            // Its size goes by the size around it.
            let around = all.iter().filter(|(at, t)| at + t.open <= range.start && range.end <= at + t.open + t.inner);
            let around = around.fold(100, |n, (_, t)| if let Gives::Size(size) = t.gives { scaled(Some(n), size) } else { n });
            let size = (u32::from(size) * 100 / u32::from(around.max(1))).clamp(10, 1000) as u16;
            if size == 100 {
                return (range, words, 0);
            }
            Wrap::Size(size)
        }
        other => other,
    };
    let (open, close) = wrap.marks();
    let lead = open.len();
    (range, format!("{open}{words}{close}"), lead)
}

/// The selection `anchor`..`caret` (chars) of `text` without the colours put on it: the ones it lies in, and the ones inside it.
pub fn untinted(text: &str, anchor: usize, caret: usize) -> Edited {
    let (from, to) = (byte_of(text, anchor.min(caret)), byte_of(text, anchor.max(caret)));
    let mut cuts: Vec<Range<usize>> = Vec::new();
    for (at, _) in text.match_indices('<') {
        let Some(tag) = tag_at(&text[at..]).filter(|t| t.gives.is_colour()) else { continue };
        let inner = at + tag.open..at + tag.open + tag.inner;
        let end = inner.end + tag.close;
        if (inner.start <= from && to <= inner.end) || (from <= at && end <= to) {
            cuts.push(at..inner.start);
            cuts.push(inner.end..end);
        }
    }
    without(text, cuts, from, to)
}

/// What a link in the text leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTo {
    /// The address of `[label](address)`, or one written out.
    Address(String),
    /// The note or file of `[[name|label]]`, without the heading or block after it.
    Note(String),
}

/// The link that holds byte `at` of `text`.
pub fn link_under(text: &str, at: usize) -> Option<LinkTo> {
    let line = line_around(text, at);
    let (source, at) = (&text[line.clone()], at - line.start);
    for (start, c) in source.char_indices() {
        let rest = &source[start..];
        let found = match c {
            '[' if rest.starts_with("[[") => {
                let end = rest.find("]]")?;
                let name = rest[2..end].split(['|', '#']).next().unwrap_or_default().trim().to_owned();
                (end + 2, LinkTo::Note(name))
            }
            '[' => match link_at(rest) {
                Some((label, whole)) => (whole, LinkTo::Address(rest[label + 3..whole - 1].trim().to_owned())),
                None => continue,
            },
            'h' => match bare_link(rest) {
                Some(len) => (len, LinkTo::Address(rest[..len].to_owned())),
                None => continue,
            },
            _ => continue,
        };
        if (start..start + found.0).contains(&at) {
            return Some(found.1);
        }
    }
    None
}

/// `block` put at the start of each line of the selection in place of its list or heading marks, or the marks taken off when all
/// of them have it: the toolbar's heading and list buttons.
pub fn toggle_line(text: &str, anchor: usize, caret: usize, block: Block) -> Edited {
    let (insert, _) = block.text();
    if insert.contains('\n') || block == Block::InlineFormula {
        return insert_block(text, caret, None, block);
    }
    let lines = lines_of(text, anchor, caret);
    let several = lines.len() > 1;
    let alike = |line: &str| std::mem::discriminant(&classify(line)) == std::mem::discriminant(&classify(&format!("{insert}x")));
    let same = |line: &str| alike(line) && (!matches!(classify(line), Line::Heading(_)) || line.trim_start().starts_with(insert));
    let skipped = |line: &str| several && line.trim().is_empty();
    let off = lines.iter().map(|l| &text[l.clone()]).filter(|l| !skipped(l)).all(same);
    let mut left = lines.iter().filter(|l| !skipped(&text[(*l).clone()])).count();
    each_line(text, anchor, caret, |line| {
        if skipped(line) {
            return None;
        }
        // The lines come from the last to the first.
        let marks = match block {
            _ if off => String::new(),
            Block::Numbers => format!("{left}. "),
            _ => insert.to_owned(),
        };
        left = left.saturating_sub(1);
        let own = line_marks(line).min(line.len());
        Some((format!("{marks}{}", &line[own..]), marks.len() + words_in(line).start - own))
    })
}

/// The bytes of a line's own marks: its heading hashes, bullet, number, task box or quote bar.
pub(super) fn line_marks(line: &str) -> usize {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[indent..];
    let len = match classify(line) {
        Line::Heading(_) => rest.bytes().take_while(|b| *b == b'#').count() + 1,
        Line::Bullet { .. } => 2,
        Line::Task { .. } => 6.min(rest.len()),
        Line::Numbered { .. } => numbered(rest).map_or(0, |(_, n)| n),
        Line::Quote => {
            if rest.starts_with("> ") {
                2
            } else {
                1
            }
        }
        _ => 0,
    };
    indent + len
}

/// What Enter does at the end of a list line (char `caret`): the list goes on with the next item ("- ", "2. ",
/// "- [ ] "), or an empty item ends the list. `None` for a line that is no list, or a caret not at its end.
pub fn continue_list(text: &str, caret: usize) -> Option<Edited> {
    let at = byte_of(text, caret);
    let line = line_around(text, at);
    if at != line.end {
        return None;
    }
    let current = &text[line.clone()];
    let indent = &current[..current.len() - current.trim_start_matches([' ', '\t']).len()];
    let next = match classify(current) {
        Line::Bullet { .. } => format!("{indent}{}", &current[indent.len()..indent.len() + 2]),
        Line::Task { .. } => format!("{indent}- [ ] "),
        Line::Numbered { number, .. } => format!("{indent}{}. ", number.saturating_add(1)),
        Line::Quote => format!("{indent}> "),
        _ => return None,
    };
    let marks = line_marks(current);
    let mut out = text.to_owned();
    if current[marks..].trim().is_empty() {
        // An empty item ends the list: its marks go, the line stays.
        out.replace_range(line.start..line.end, "");
        return Some(edited(out, line.start, line.start));
    }
    let piece = format!("\n{next}");
    out.insert_str(at, &piece);
    let caret = at + piece.len();
    Some(edited(out, caret, caret))
}

/// The "/" the caret follows on its line, if the menu is open: the "/" typed at a line's start or after a space, and
/// the text typed after it (no space). The range is in chars, the "/" included.
pub fn slash_query(text: &str, caret: usize) -> Option<(Range<usize>, String)> {
    let at = byte_of(text, caret);
    let line = line_around(text, at);
    let before = &text[line.start..at];
    let slash = before.rfind('/')?;
    let typed = &before[slash + 1..];
    if typed.contains(char::is_whitespace) || typed.chars().count() > 24 {
        return None;
    }
    let lead = &before[..slash];
    if !(lead.is_empty() || lead.ends_with(' ')) {
        return None;
    }
    let start = char_of(text, line.start + slash);
    Some((start..caret, typed.to_owned()))
}

/// The blocks whose label (or id) holds `query`, ignoring case: the "/" menu's rows.
pub fn matching_blocks(query: &str, label: impl Fn(Block) -> String) -> Vec<Block> {
    let query = query.to_lowercase();
    // What an equation is asked for as, too.
    let maths = |b: Block| matches!(b, Block::Formula | Block::InlineFormula) && ["latex", "math"].iter().any(|word| word.starts_with(&query));
    let named = |b: Block| label(b).to_lowercase().contains(&query) || b.id().contains(&query) || maths(b);
    Block::ALL.into_iter().filter(|b| query.is_empty() || named(*b)).collect()
}

/// `text` with task `line` (0-based) checked or unchecked: the reading view's check boxes.
pub fn toggle_task(text: &str, line: usize) -> Option<String> {
    let mut start = 0;
    for (index, current) in text.split('\n').enumerate() {
        if index == line {
            let Line::Task { indent, done } = classify(current) else { return None };
            let at = start + indent + 3;
            let mut out = text.to_owned();
            out.replace_range(at..at + 1, if done { " " } else { "x" });
            return Some(out);
        }
        start += current.len() + 1;
    }
    None
}

/// The pictures a note shows, `![alt](path)`, with their paths, in order.
pub fn pictures(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("![") {
        if let Some((label, whole)) = link_at(&rest[i..]) {
            let target = &rest[i + 2 + label + 2..i + whole - 1];
            out.push(target.trim().to_owned());
            rest = &rest[i + whole..];
        } else {
            rest = &rest[i + 2..];
        }
    }
    out
}

/// `%20` and the like in a picture's path, decoded.
pub fn decode_target(target: &str) -> String {
    let target = target.trim_start_matches('<').trim_end_matches('>');
    let bytes = target.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(byte) = target.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks(text: &str) -> Vec<(String, Look)> {
        spans(text).into_iter().map(|s| (text[s.range].to_owned(), s.look)).collect()
    }

    #[test]
    fn the_spans_cover_the_whole_text_in_order() {
        let text = "# Title **b**\n- [x] done\n1. one *it* `c`\n\n> quote ==hi==\n```\nlet x = 1;\n```\n| a | b |\n---\nç [l](u) <u>und</u>";
        let mut at = 0;
        for span in spans(text) {
            assert_eq!(span.range.start, at, "no gap or overlap at {at}");
            at = span.range.end;
        }
        assert_eq!(at, text.len());
    }

    #[test]
    fn marks_give_their_look_and_stay_faint() {
        let l = looks("## Sub **bold** and *it*");
        assert!(l.iter().any(|(t, k)| t == "## " && k.mark && k.heading == 2));
        assert!(l.iter().any(|(t, k)| t == "bold" && k.bold && k.heading == 2 && !k.mark));
        assert!(l.iter().any(|(t, k)| t == "it" && k.italic));
        let l = looks("- [x] bought milk");
        assert!(l.iter().any(|(t, k)| t == "bought milk" && k.done && k.strike));
        let l = looks("a <span style=\"color:#ff0000\">red</span> b");
        assert!(l.iter().any(|(t, k)| t == "red" && k.color == Some([255, 0, 0])));
        let l = looks("2 * 3 * 4");
        assert!(l.iter().all(|(_, k)| !k.italic), "a lone star between spaces is no emphasis");
    }

    #[test]
    fn code_blocks_show_their_text_as_typed() {
        let l = looks("```\n**not bold**\n```");
        assert!(l.iter().any(|(t, k)| t == "**not bold**" && k.code && !k.bold));
    }

    #[test]
    fn enter_continues_a_list_and_an_empty_item_ends_it() {
        let text = "- milk";
        let e = continue_list(text, 6).unwrap();
        assert_eq!(e.text, "- milk\n- ");
        let e = continue_list("3. three", 8).unwrap();
        assert_eq!(e.text, "3. three\n4. ");
        let e = continue_list("- [x] done", 10).unwrap();
        assert_eq!(e.text, "- [x] done\n- [ ] ");
        let e = continue_list("- milk\n- ", 9).unwrap();
        assert_eq!(e.text, "- milk\n");
        assert_eq!(e.caret, 7);
        assert!(continue_list("plain", 5).is_none());
    }

    #[test]
    fn wrapping_twice_takes_the_marks_off() {
        let e = wrap("say hi now", 4, 6, Wrap::Bold);
        assert_eq!(e.text, "say **hi** now");
        assert_eq!((e.anchor, e.caret), (6, 8));
        let back = wrap(&e.text, e.anchor, e.caret, Wrap::Bold);
        assert_eq!(back.text, "say hi now");
    }

    #[test]
    fn the_slash_menu_opens_at_a_line_start_or_after_a_space() {
        assert_eq!(slash_query("/hea", 4), Some((0..4, "hea".into())));
        assert_eq!(slash_query("text /ta", 8), Some((5..8, "ta".into())));
        assert_eq!(slash_query("and/or", 6), None);
        assert_eq!(slash_query("/two words", 10), None);
        let e = insert_block("/hea", 4, Some(0..4), Block::Heading2);
        assert_eq!(e.text, "## ");
        let e = insert_block("first", 5, None, Block::Tasks);
        assert_eq!(e.text, "first\n- [ ] ");
    }

    #[test]
    fn heading_and_list_buttons_replace_the_line_marks() {
        assert_eq!(toggle_line("- item", 3, 3, Block::Heading1).text, "# item");
        assert_eq!(toggle_line("# item", 3, 3, Block::Heading1).text, "item");
        assert_eq!(toggle_line("item", 0, 0, Block::Tasks).text, "- [ ] item");
    }

    #[test]
    fn a_task_is_checked_from_the_reading_view() {
        assert_eq!(toggle_task("a\n- [ ] b", 1).as_deref(), Some("a\n- [x] b"));
        assert_eq!(toggle_task("- [x] b", 0).as_deref(), Some("- [ ] b"));
        assert!(toggle_task("plain", 0).is_none());
    }

    /// Formats go around the words of each selected line, never around the marks of a line or a break, and come off again.
    #[test]
    fn a_selection_of_several_lines_is_formatted_line_by_line() {
        let text = "- one\n\n## two ";
        let bold = wrap(text, 0, text.len(), Wrap::Bold);
        assert_eq!(bold.text, "- **one**\n\n## **two** ");
        assert_eq!(wrap(&bold.text, bold.anchor, bold.caret, Wrap::Bold).text, text);
        let nested = wrap("**word**", 2, 6, Wrap::Italic);
        assert_eq!(nested.text, "***word***");
        assert_eq!(wrap(&nested.text, nested.anchor, nested.caret, Wrap::Italic).text, "**word**");
        let listed = toggle_line("a\n\nb", 0, 4, Block::Numbers);
        assert_eq!(listed.text, "1. a\n\n2. b");
        assert_eq!(toggle_line(&listed.text, listed.anchor, listed.caret, Block::Numbers).text, "a\n\nb");
    }

    /// A new size takes the place of the one words have, and words sized inside sized words come out at the size asked for.
    #[test]
    fn a_size_is_the_one_asked_for() {
        let once = wrap("some words here", 5, 10, Wrap::Size(200));
        assert_eq!(once.text, "some <span style=\"font-size:2em\">words</span> here");
        let twice = wrap(&once.text, once.anchor, once.caret, Wrap::Size(150));
        assert_eq!(twice.text, "some <span style=\"font-size:1.5em\">words</span> here");
        assert_eq!(wrap(&twice.text, twice.anchor, twice.caret, Wrap::Size(100)).text, "some words here");
        let part = wrap(&once.text, once.anchor, once.anchor + 2, Wrap::Size(300));
        let size = spans(&part.text).into_iter().find(|s| &part.text[s.range.clone()] == "wo").and_then(|s| s.look.size);
        assert_eq!(size, Some(300), "{}", part.text);
    }

    /// An edit that leaves half of a tag, or joins two aligned lines, leaves no tag in sight.
    #[test]
    fn half_a_tag_is_taken_out() {
        let aligned = align("one\ntwo", 0, 7, Some(NoteAlign::Right));
        assert!(mended(&aligned.text, 0).is_none(), "whole tags stay");
        assert_eq!(align(&aligned.text, aligned.anchor, aligned.caret, None).text, "one\ntwo");
        let joined = aligned.text.replace('\n', "");
        assert_eq!(mended(&joined, 0).unwrap().text, "onetwo");
        assert_eq!(mended("a <span style=\"color:#112233\">b", 0).unwrap().text, "a b");
        assert_eq!(mended("a</span> b\n<div>c</div>", 0).unwrap().text, "a b\n<div>c</div>");
        assert!(mended("```\n</span>\n```", 0).is_none(), "code is left as it is");
    }
}
