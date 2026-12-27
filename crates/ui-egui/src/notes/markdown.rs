//! The notes' Markdown as the editor shows and changes it: the source laid out with its formatting (headings larger,
//! bold, italic, struck, highlighted and coloured text, lists, quotes, code), the blocks the "/" menu and the toolbar
//! insert, and the edits typing makes (a list continued by Enter).
//!
//! Everything here works on the note's text alone, so it is tested without a window.

use std::ops::Range;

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
    /// `$x$`: a formula in the line.
    pub math: bool,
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
        // <span style="color:#rrggbb">text</span> and <mark style="background:#rrggbb">text</mark>.
        if let Some(tint) = tint_at(rest) {
            flush(plain, i, out);
            out.push(Span { range: at + i..at + i + tint.open, look: mark });
            let look = if tint.behind { Look { back: Some(tint.color), ..base } } else { Look { color: Some(tint.color), ..base } };
            inline_spans(&rest[tint.open..tint.open + tint.inner], at + i + tint.open, look, out);
            let close = tint.open + tint.inner;
            out.push(Span { range: at + i + close..at + i + close + tint.close, look: mark });
            i += close + tint.close;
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
    let inner = after.find('$')?;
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

/// Coloured text: the colour, whether it goes behind the text, and the lengths of the opening tag, the text and the closing
/// tag.
struct Tint {
    color: [u8; 3],
    behind: bool,
    open: usize,
    inner: usize,
    close: usize,
}

/// `<span style="color:#rrggbb">`, or a `span` or `mark` with `background:#rrggbb`, at the start of `text`.
fn tint_at(text: &str) -> Option<Tint> {
    let (tag, close) = [("<span style=\"", "</span>"), ("<mark style=\"", "</mark>")].into_iter().find(|(tag, _)| text.starts_with(tag))?;
    let end = text.find('>')?;
    let style = text.get(tag.len()..end)?.strip_suffix('"')?.trim().trim_end_matches(';');
    let (property, value) = style.split_once(':')?;
    let behind = match property.trim() {
        "color" => false,
        "background" | "background-color" => true,
        _ => return None,
    };
    // A colour may carry its opacity as two more digits, which the note keeps and the editor leaves out.
    let color = parse_hex(value.trim().get(..7)?)?;
    let inner = text[end + 1..].find(close)?;
    Some(Tint { color, behind, open: end + 1, inner, close: close.len() })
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
    Picture,
    Video,
    YouTube,
    Html,
}

impl Block {
    pub const ALL: [Block; 19] = [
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
        Block::Picture,
        Block::Video,
        Block::YouTube,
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
            Block::Formula => "Formula",
            Block::Picture => "Picture",
            Block::Video => "Video",
            Block::YouTube => "YouTube video",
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
            Block::Picture => "picture",
            Block::Video => "video",
            Block::YouTube => "youtube",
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
            Block::Picture => "image-plus",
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
            Block::Picture | Block::Video => ("![]()", 4),
            Block::YouTube => ("![]()", 4),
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
    /// The text's colour.
    Color([u8; 3]),
    /// The colour behind the text.
    Back([u8; 3]),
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
            Wrap::Color([r, g, b]) => (format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">"), "</span>".into()),
            Wrap::Back([r, g, b]) => (format!("<mark style=\"background:#{r:02x}{g:02x}{b:02x}\">"), "</mark>".into()),
            Wrap::Link => ("[".into(), "](https://)".into()),
        }
    }
}

/// `wrap` applied to the selection `anchor`..`caret` (chars) of `text`: the marks put around it, or taken off when
/// they already wrap it. An empty selection gets the marks with the caret between them.
pub fn wrap(text: &str, anchor: usize, caret: usize, wrap: Wrap) -> Edited {
    let (open, close) = wrap.marks();
    let (from, to) = (byte_of(text, anchor.min(caret)), byte_of(text, anchor.max(caret)));
    let before = &text[..from];
    let after = &text[to..];
    if !matches!(wrap, Wrap::Link | Wrap::Color(_) | Wrap::Back(_)) && before.ends_with(open.as_str()) && after.starts_with(close.as_str()) {
        let mut out = String::with_capacity(text.len());
        out.push_str(&before[..before.len() - open.len()]);
        out.push_str(&text[from..to]);
        out.push_str(&after[close.len()..]);
        return edited(out, from - open.len(), to - open.len());
    }
    let out = format!("{before}{open}{}{close}{after}", &text[from..to]);
    if wrap == Wrap::Link {
        // The caret goes to the address, ready to type over "https://".
        let target = to + open.len() + 2;
        return edited(out, target, target + "https://".len());
    }
    edited(out, from + open.len(), to + open.len())
}

/// The selection `anchor`..`caret` (chars) of `text` without the colours put on it: the ones it lies in, and the ones inside it.
pub fn untinted(text: &str, anchor: usize, caret: usize) -> Edited {
    let (from, to) = (byte_of(text, anchor.min(caret)), byte_of(text, anchor.max(caret)));
    let mut cuts: Vec<Range<usize>> = Vec::new();
    for (at, _) in text.match_indices('<') {
        let Some(tint) = tint_at(&text[at..]) else { continue };
        let inner = at + tint.open..at + tint.open + tint.inner;
        let end = inner.end + tint.close;
        if (inner.start <= from && to <= inner.end) || (from <= at && end <= to) {
            cuts.push(at..inner.start);
            cuts.push(inner.end..end);
        }
    }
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

/// `line` put at the start of the caret's line in place of its list or heading marks, or the marks taken off when the
/// line already starts with them: the toolbar's heading and list buttons.
pub fn toggle_line(text: &str, caret: usize, block: Block) -> Edited {
    let at = byte_of(text, caret);
    let line = line_around(text, at);
    let current = &text[line.clone()];
    let marks_len = line_marks(current);
    let (insert, _) = block.text();
    let single_line = !insert.contains('\n');
    if !single_line {
        return insert_block(text, caret, None, block);
    }
    let same = &current[..marks_len] == insert;
    let mut out = text.to_owned();
    let new_marks = if same { "" } else { insert };
    out.replace_range(line.start..line.start + marks_len, new_marks);
    let shift = new_marks.len() as isize - marks_len as isize;
    let caret_byte = (at as isize + shift).max((line.start + new_marks.len()) as isize) as usize;
    edited(out, caret_byte, caret_byte)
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
    Block::ALL.into_iter().filter(|b| query.is_empty() || label(*b).to_lowercase().contains(&query) || b.id().contains(&query)).collect()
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
        assert_eq!(toggle_line("- item", 3, Block::Heading1).text, "# item");
        assert_eq!(toggle_line("# item", 3, Block::Heading1).text, "item");
        assert_eq!(toggle_line("item", 0, Block::Tasks).text, "- [ ] item");
    }

    #[test]
    fn a_task_is_checked_from_the_reading_view() {
        assert_eq!(toggle_task("a\n- [ ] b", 1).as_deref(), Some("a\n- [x] b"));
        assert_eq!(toggle_task("- [x] b", 0).as_deref(), Some("- [ ] b"));
        assert!(toggle_task("plain", 0).is_none());
    }
}
