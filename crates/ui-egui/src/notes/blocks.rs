//! The note as blocks: each line, or a run of lines that belong together (a code block, a box, a table), is a block that
//! can be edited, moved, duplicated, turned into another kind or deleted by itself. The note stays plain Markdown that
//! Obsidian reads: a block is a range of the text, and every change is a change of the text that leaves the rest of it
//! byte for byte as it was.

use std::collections::BTreeSet;
use std::ops::Range;

use super::markdown::{self, Block, Edited, Line};

/// What a block is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Blank,
    Text,
    Heading(u8),
    Bullet,
    Numbered(u64),
    Task(bool),
    Quote,
    /// A box: `> [!note] Title`, its kind in lower case, and whether it folds: `Some(true)` while folded.
    Callout {
        name: String,
        folded: Option<bool>,
    },
    Code {
        language: String,
        /// `` ```html live ``: shown as a page of its own.
        live: bool,
    },
    Table,
    Divider,
    /// What follows starts a new page when the note is exported.
    PageBreak,
    Formula,
    Embed(Embed),
    /// Lines of raw HTML.
    Html,
    /// The properties Obsidian keeps between `---` at the top of a note.
    Properties,
}

/// What a line that holds only an embed shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Embed {
    /// A picture: a file beside the note, or an address.
    Picture(String),
    Video(String),
    Audio(String),
    /// A YouTube video, by its id.
    YouTube(String),
    /// A web page in a frame.
    Web(String),
    /// Any other file or note.
    File(String),
}

/// A block: its bytes in the note, without the line break after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub range: Range<usize>,
    pub kind: Kind,
}

/// The tags that start a block of raw HTML (CommonMark's list, the ones people paste).
const HTML_TAGS: [&str; 34] = [
    "!doctype",
    "address",
    "article",
    "aside",
    "audio",
    "blockquote",
    "body",
    "button",
    "canvas",
    "center",
    "details",
    "dialog",
    "div",
    "fieldset",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "header",
    "html",
    "main",
    "nav",
    "ol",
    "p",
    "script",
    "section",
    "style",
    "svg",
    "table",
    "ul",
    "video",
    "iframe",
];

/// The blocks of `text`, in order. Together with the line breaks between them they are the whole text.
pub fn parts(text: &str) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    let lines: Vec<Range<usize>> = line_ranges(text);
    let mut at = 0;
    while at < lines.len() {
        let line = &text[lines[at].clone()];
        let (kind, last) = part_at(text, &lines, at, line);
        out.push(Part { range: lines[at].start..lines[last].end, kind });
        at = last + 1;
    }
    out
}

fn line_ranges(text: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    text.split('\n')
        .map(|line| {
            let range = start..start + line.len();
            start = range.end + 1;
            range
        })
        .collect()
}

/// The bytes of block `part` that are its words, without the marks around them.
pub fn words_of(text: &str, part: &Part) -> Range<usize> {
    let source = &text[part.range.clone()];
    let first = source.split('\n').next().unwrap_or_default();
    let (from, to) = match &part.kind {
        Kind::Heading(_) | Kind::Bullet | Kind::Numbered(_) | Kind::Task(_) | Kind::Quote => (markdown::line_marks(first), source.len()),
        Kind::Callout { .. } => (callout_head(first).map_or(0, |head| head.title.start.min(first.len())), source.len()),
        Kind::Code { .. } | Kind::Properties => {
            let last = source.rfind('\n').filter(|at| *at > first.len() && source[at + 1..].trim_start().starts_with(['`', '-']));
            ((first.len() + 1).min(source.len()), last.unwrap_or(source.len()))
        }
        _ => (0, source.len()),
    };
    part.range.start + from..part.range.start + to.max(from)
}

/// The kind of the block that starts at line `at`, and its last line.
fn part_at(text: &str, lines: &[Range<usize>], at: usize, line: &str) -> (Kind, usize) {
    let get = |i: usize| lines.get(i).map(|r| &text[r.clone()]);
    let until = |stop: &dyn Fn(&str) -> bool| (at + 1..lines.len()).find(|i| get(*i).is_some_and(stop));
    let trimmed = line.trim();
    if at == 0
        && trimmed == "---"
        && let Some(end) = until(&|l| l.trim_end() == "---")
        && (at + 1..end).all(|i| get(i).is_some_and(|l| l.contains(':') || l.starts_with([' ', '-']) || l.trim().is_empty()))
        && end > at + 1
    {
        return (Kind::Properties, end);
    }
    if let Some(info) = trimmed.strip_prefix("```") {
        // A block never closed runs to the end, as Markdown has it.
        let last = until(&|l| l.trim_start().starts_with("```")).unwrap_or(lines.len() - 1);
        // What it says of its place and size (`align=center`) is no language.
        let mut words = info.split_whitespace().filter(|w| !w.contains('='));
        let language = words.next().unwrap_or_default().to_lowercase();
        let live = language == "html" && words.any(|w| w == "live");
        return (Kind::Code { language, live }, last);
    }
    let bare = super::frame::bare(trimmed);
    if let Some(rest) = bare.strip_prefix("$$") {
        if rest.trim_end().len() >= 2 && rest.trim_end().ends_with("$$") {
            return (Kind::Formula, at);
        }
        if let Some(end) = until(&|l| super::frame::bare(l).trim_end().ends_with("$$")) {
            return (Kind::Formula, end);
        }
    }
    if let Some(embed) = embed(trimmed) {
        return (Kind::Embed(embed), at);
    }
    if is_page_break(trimmed) {
        return (Kind::PageBreak, at);
    }
    if let Some(tag) = html_tag(trimmed) {
        // A script or a style runs to its end; other HTML to the next blank line.
        let close = format!("</{tag}");
        let last = if matches!(tag.as_str(), "script" | "style") {
            if trimmed.to_ascii_lowercase().contains(&close) { at } else { until(&|l| l.to_ascii_lowercase().contains(&close)).unwrap_or(at) }
        } else {
            until(&|l| l.trim().is_empty()).map_or(lines.len() - 1, |blank| blank - 1)
        };
        return (Kind::Html, last);
    }
    let run = |same: &dyn Fn(&str) -> bool| until(&|l| !same(l)).map_or(lines.len() - 1, |i| i - 1);
    match markdown::classify(line) {
        Line::Blank => (Kind::Blank, at),
        Line::Heading(level) => (Kind::Heading(level), at),
        Line::Bullet { .. } => (Kind::Bullet, at),
        Line::Numbered { number, .. } => (Kind::Numbered(number), at),
        Line::Task { done, .. } => (Kind::Task(done), at),
        Line::Rule => (Kind::Divider, at),
        Line::TableRow => (Kind::Table, run(&|l| l.trim_start().starts_with('|'))),
        Line::Quote => (Kind::Quote, run(&|l| l.trim_start().starts_with('>') && !is_callout(l))),
        Line::Callout => {
            let (name, folded) = callout_head(line).map_or_else(|| ("note".to_owned(), None), |head| (head.name, head.folded));
            (Kind::Callout { name, folded }, run(&|l| l.trim_start().starts_with('>') && !is_callout(l)))
        }
        Line::Fence | Line::Code | Line::Text => (Kind::Text, at),
    }
}

fn is_callout(line: &str) -> bool {
    line.trim_start().strip_prefix('>').is_some_and(|rest| rest.trim_start().starts_with("[!"))
}

/// The line that starts a new page: an empty `<div>` styled to, as people write it for Obsidian, or LaTeX's command.
pub(super) fn is_page_break(line: &str) -> bool {
    let line = line.trim().to_ascii_lowercase();
    let asks = ["page-break-after", "page-break-before", "break-after: page", "break-after:page", "break-before: page", "break-before:page"];
    matches!(line.as_str(), "\\newpage" | "\\pagebreak")
        || (line.starts_with("<div") && line.ends_with("></div>") && line.matches('<').count() == 2 && asks.iter().any(|ask| line.contains(ask)))
}

/// The HTML tag `line` opens a block with, in lower case.
fn html_tag(line: &str) -> Option<String> {
    let rest = line.strip_prefix('<')?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '!')).unwrap_or(rest.len());
    let tag = rest[..end].to_ascii_lowercase();
    HTML_TAGS.contains(&tag.as_str()).then_some(tag)
}

/// A box's first line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalloutHead {
    pub name: String,
    pub folded: Option<bool>,
    /// The bytes of its title in the line.
    pub title: Range<usize>,
}

/// `> [!name]- Title` read.
pub fn callout_head(line: &str) -> Option<CalloutHead> {
    let open = line.find("[!")?;
    let close = open + line[open..].find(']')?;
    let name = line[open + 2..close].split('|').next().unwrap_or_default().trim().to_lowercase();
    let after = &line[close + 1..];
    let (folded, skip) = match after.as_bytes().first() {
        Some(b'-') => (Some(true), 1),
        Some(b'+') => (Some(false), 1),
        _ => (None, 0),
    };
    let from = close + 1 + skip;
    let start = from + (line[from..].len() - line[from..].trim_start().len());
    Some(CalloutHead { name, folded, title: start..start.max(line.trim_end().len()) })
}

/// The text of a quote or box without its `>` marks; a box's first line is left out.
pub fn quoted(text: &str, callout: bool) -> String {
    text.split('\n').skip(usize::from(callout)).map(unquote).collect::<Vec<_>>().join("\n")
}

fn unquote(line: &str) -> &str {
    let rest = line.trim_start().strip_prefix('>').unwrap_or(line);
    rest.strip_prefix(' ').unwrap_or(rest)
}

/// The inside of a code block or a formula, without its fences.
pub fn inside(text: &str) -> String {
    let fenced = text.trim_start().starts_with("```");
    let trimmed = if fenced { text.trim() } else { super::frame::bare(text.trim()) };
    if let Some(one) = trimmed.strip_prefix("$$").and_then(|t| t.strip_suffix("$$"))
        && !one.contains('\n')
    {
        return one.trim().to_owned();
    }
    let mut lines: Vec<&str> = if fenced { text } else { trimmed }.split('\n').collect();
    lines.remove(0);
    if lines.last().is_some_and(|l| l.trim_start().starts_with("```") || l.trim_end().ends_with("$$")) {
        let last = lines.pop().unwrap_or_default();
        // `x = 1 $$` closes on the formula's own line.
        if let Some(rest) = last.trim_end().strip_suffix("$$").filter(|r| !r.trim().is_empty()) {
            lines.push(rest);
        }
    }
    lines.join("\n")
}

/// The block of code `source` said to be in `language`, or in none; `None` for another block.
pub fn in_language(source: &str, language: Option<&str>) -> Option<String> {
    let (first, rest) = source.split_once('\n').unwrap_or((source, ""));
    let fence = first.trim_start();
    let marks = fence.len() - fence.trim_start_matches('`').len();
    if marks < 3 {
        return None;
    }
    let lead = &first[..first.len() - fence.len() + marks];
    let mut kept = fence[marks..].split_whitespace().peekable();
    _ = kept.next_if(|word| !word.contains('='));
    let words: Vec<&str> = language.into_iter().chain(kept).collect();
    let break_after = if source.contains('\n') { "\n" } else { "" };
    Some(format!("{lead}{}{break_after}{rest}", words.join(" ")))
}

/// A page begun after the block that char `caret` is in, or at the end of the note: what follows goes on it, after the caret.
pub fn new_page(text: &str, caret: Option<usize>) -> Edited {
    let at = caret.map_or(text.len(), |caret| markdown::byte_of(text, caret));
    let end = parts(text).into_iter().find(|p| (p.range.start..=p.range.end).contains(&at)).map_or(text.len(), |p| p.range.end);
    markdown::insert_block(text, markdown::char_of(text, end), None, Block::PageBreak)
}

const PICTURES: [&str; 9] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "svg"];
const VIDEOS: [&str; 6] = ["mp4", "webm", "ogv", "mov", "mkv", "m4v"];
const SOUNDS: [&str; 7] = ["mp3", "wav", "m4a", "ogg", "flac", "3gp", "opus"];

/// The embed `line` holds and nothing else: `![…](…)`, `![[…]]` or an `<iframe>`.
pub fn embed(line: &str) -> Option<Embed> {
    let line = super::frame::bare(line.trim());
    if let Some(inner) = line.strip_prefix("![[").and_then(|l| l.strip_suffix("]]")) {
        if inner.contains("]]") {
            return None;
        }
        let target = inner.split('|').next().unwrap_or(inner).trim();
        return (!target.is_empty()).then(|| of_target(target.to_owned(), false));
    }
    if line.starts_with("![") {
        let (label, whole) = markdown::link_at(line)?;
        if whole != line.len() {
            return None;
        }
        let target = line[2 + label + 2..whole - 1].trim();
        let target = target.split(" \"").next().unwrap_or(target);
        return (!target.is_empty()).then(|| of_target(markdown::decode_target(target), true));
    }
    let lower = line.to_ascii_lowercase();
    if lower.starts_with("<iframe") && lower.ends_with("</iframe>") && lower.matches("<iframe").count() == 1 {
        let src = attribute(line, "src")?;
        return Some(match youtube_id(&src) {
            Some(id) => Embed::YouTube(id),
            None if src.starts_with("https://") || src.starts_with("http://") => Embed::Web(src),
            None => return None,
        });
    }
    None
}

/// What an embed of `target` shows, by its address or its extension. A picture is what Markdown's own `![](…)` means.
fn of_target(target: String, markdown: bool) -> Embed {
    if let Some(id) = youtube_id(&target) {
        return Embed::YouTube(id);
    }
    let path = target.split(['?', '#']).next().unwrap_or(&target);
    let ext = path.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default();
    let known = |list: &[&str]| list.contains(&ext.as_str());
    if known(&VIDEOS) {
        Embed::Video(target)
    } else if known(&SOUNDS) {
        Embed::Audio(target)
    } else if known(&PICTURES) || (markdown && ext != "pdf" && ext != "md") {
        Embed::Picture(target)
    } else {
        Embed::File(target)
    }
}

/// The value of `name="…"` in an HTML tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let at = lower.find(&format!(" {name}="))? + name.len() + 2;
    let quote = tag[at..].chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let rest = &tag[at + 1..];
    Some(rest[..rest.find(quote)?].replace("&amp;", "&"))
}

/// The id of the YouTube video `address` plays: a watch, share, shorts or embed address.
pub fn youtube_id(address: &str) -> Option<String> {
    let rest = address.trim().strip_prefix("https://").or_else(|| address.trim().strip_prefix("http://"))?;
    let (host, path) = rest.split_once('/')?;
    let host = host.trim_start_matches("www.").trim_start_matches("m.").to_ascii_lowercase();
    let id = match host.as_str() {
        "youtu.be" => path,
        "youtube.com" | "youtube-nocookie.com" | "music.youtube.com" => {
            if let Some(query) = path.strip_prefix("watch?") {
                query.split('&').find_map(|pair| pair.strip_prefix("v="))?
            } else {
                path.strip_prefix("embed/").or_else(|| path.strip_prefix("shorts/")).or_else(|| path.strip_prefix("live/"))?
            }
        }
        _ => return None,
    };
    let id: String = id.chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    (id.len() == 11).then_some(id)
}

/// How far in a list line is: a tab counts as four spaces.
pub fn indent(line: &str) -> usize {
    line.chars().take_while(|c| matches!(c, ' ' | '\t')).map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

fn is_item(kind: &Kind) -> bool {
    matches!(kind, Kind::Bullet | Kind::Numbered(_) | Kind::Task(_))
}

/// The blocks that go with block `at`: itself, and for a list item the deeper items under it.
pub fn with_children(text: &str, parts: &[Part], at: usize) -> Range<usize> {
    let Some(first) = parts.get(at) else { return at..at };
    if !is_item(&first.kind) {
        return at..at + 1;
    }
    let depth = indent(&text[first.range.clone()]);
    let more = parts[at + 1..].iter().take_while(|p| is_item(&p.kind) && indent(&text[p.range.clone()]) > depth).count();
    at..at + 1 + more
}

/// The block that holds byte `at`: the one it is in or right after.
pub fn part_of(parts: &[Part], at: usize) -> usize {
    parts.iter().position(|p| at <= p.range.end).unwrap_or(parts.len().saturating_sub(1))
}

/// `pieces` put together again, one line break between them.
fn joined(pieces: &[&str]) -> String {
    pieces.join("\n")
}

fn pieces<'t>(text: &'t str, parts: &[Part]) -> Vec<&'t str> {
    parts.iter().map(|p| &text[p.range.clone()]).collect()
}

/// The note with the caret at the end of block `at`.
fn at_end_of(text: String, at: usize) -> Edited {
    let end = parts(&text).get(at).map_or(text.len(), |p| p.range.end);
    markdown::edited(text, end, end)
}

/// Block `at` (with the items under it) put before block `to` (`to` = the number of blocks: at the end).
pub fn moved(text: &str, at: usize, to: usize) -> Option<Edited> {
    let parts = parts(text);
    let group = with_children(text, &parts, at);
    if group.is_empty() || to > parts.len() || (group.start..=group.end).contains(&to) {
        return None;
    }
    let mut all = pieces(text, &parts);
    let taken: Vec<&str> = all.drain(group.clone()).collect();
    let target = if to > group.start { to - group.len() } else { to };
    all.splice(target..target, taken);
    Some(at_end_of(joined(&all), target))
}

/// Block `at` moved past its neighbour, up or down.
pub fn nudged(text: &str, at: usize, down: bool) -> Option<Edited> {
    let parts = parts(text);
    let group = with_children(text, &parts, at);
    if down {
        let next = (group.end < parts.len()).then(|| with_children(text, &parts, group.end))?;
        moved(text, at, next.end)
    } else {
        moved(text, at, at.checked_sub(1)?)
    }
}

/// Block `at` (with the items under it) again, right after itself.
pub fn duplicated(text: &str, at: usize) -> Option<Edited> {
    let parts = parts(text);
    let group = with_children(text, &parts, at);
    if group.is_empty() {
        return None;
    }
    let mut all = pieces(text, &parts);
    // A block's id names one block only.
    let copy: Vec<String> = all[group.clone()].iter().map(|p| without_id(p).to_owned()).collect();
    all.splice(group.end..group.end, copy.iter().map(String::as_str));
    Some(at_end_of(joined(&all), group.end))
}

/// The blocks `picked` as Markdown, one under the other.
pub fn text_of(text: &str, picked: &BTreeSet<usize>) -> String {
    let parts = parts(text);
    joined(&pieces(text, &parts).into_iter().enumerate().filter(|(n, _)| picked.contains(n)).map(|(_, p)| p).collect::<Vec<_>>())
}

/// The blocks `picked` taken out.
pub fn deleted_all(text: &str, picked: &BTreeSet<usize>) -> Option<Edited> {
    let first = *picked.first()?;
    let parts = parts(text);
    let left: Vec<&str> = pieces(text, &parts).into_iter().enumerate().filter(|(n, _)| !picked.contains(n)).map(|(_, p)| p).collect();
    Some(at_end_of(joined(&left), first.saturating_sub(1)))
}

/// The blocks `picked` again, right after the last of them. Returns the copies' places too.
pub fn duplicated_all(text: &str, picked: &BTreeSet<usize>) -> Option<(Edited, BTreeSet<usize>)> {
    let last = *picked.last()?;
    let parts = parts(text);
    let mut all = pieces(text, &parts);
    let copies: Vec<&str> = picked.iter().filter_map(|n| all.get(*n).map(|p| without_id(p))).collect();
    let after = (last + 1).min(all.len());
    let places = (after..after + copies.len()).collect();
    all.splice(after..after, copies);
    Some((at_end_of(joined(&all), last), places))
}

/// The blocks `picked` put together before block `to` (`to` = the number of blocks: at the end), and their new places.
pub fn moved_all(text: &str, picked: &BTreeSet<usize>, to: usize) -> Option<(Edited, BTreeSet<usize>)> {
    let parts = parts(text);
    let (taken, mut left): (Vec<_>, Vec<_>) = pieces(text, &parts).into_iter().enumerate().partition(|(n, _)| picked.contains(n));
    let target = left.iter().position(|(n, _)| *n >= to).unwrap_or(left.len());
    let places: BTreeSet<usize> = (target..target + taken.len()).collect();
    if taken.is_empty() || places == *picked {
        return None;
    }
    let last = target + taken.len() - 1;
    left.splice(target..target, taken);
    Some((at_end_of(joined(&left.into_iter().map(|(_, p)| p).collect::<Vec<_>>()), last), places))
}

/// Block `at` (with the items under it) taken out.
pub fn deleted(text: &str, at: usize) -> Option<Edited> {
    let parts = parts(text);
    let group = with_children(text, &parts, at);
    if group.is_empty() {
        return None;
    }
    let mut all = pieces(text, &parts);
    all.drain(group.clone());
    Some(at_end_of(joined(&all), group.start.saturating_sub(1)))
}

/// A line without the ` ^id` that links to it.
fn without_id(text: &str) -> &str {
    match text.rfind(" ^") {
        Some(at) if text[at + 2..].chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && text.len() > at + 2 => &text[..at],
        _ => text,
    }
}

/// The words of a block without its marks, as another kind of block takes them.
fn body(text: &str, kind: &Kind) -> Option<String> {
    Some(match kind {
        Kind::Blank | Kind::Text => text.to_owned(),
        Kind::Heading(_) | Kind::Bullet | Kind::Numbered(_) | Kind::Task(_) => text[markdown::line_marks(text)..].to_owned(),
        Kind::Quote => quoted(text, false),
        Kind::Callout { .. } => {
            let first = text.split('\n').next().unwrap_or_default();
            let title = callout_head(first).map(|h| first[h.title].to_owned()).unwrap_or_default();
            let rest = quoted(text, true);
            if title.is_empty() {
                rest
            } else if rest.is_empty() {
                title
            } else {
                format!("{title}\n{rest}")
            }
        }
        Kind::Code { .. } | Kind::Formula => inside(text),
        Kind::Table | Kind::Divider | Kind::PageBreak | Kind::Embed(_) | Kind::Html | Kind::Properties => return None,
    })
}

/// Whether a block of `kind` can become another kind.
pub fn can_turn(kind: &Kind) -> bool {
    body("", kind).is_some()
}

/// Block `at` turned into a `to`, its words kept.
pub fn turned(text: &str, at: usize, to: Block) -> Option<Edited> {
    let parts = parts(text);
    let part = parts.get(at)?;
    let words = body(&text[part.range.clone()], &part.kind)?;
    let each = |mark: &dyn Fn(usize) -> String| {
        words.split('\n').enumerate().map(|(n, line)| format!("{}{}", mark(n), line.trim_start())).collect::<Vec<_>>().join("\n")
    };
    let quoted = || words.split('\n').map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n");
    let new = match to {
        Block::Text => words.clone(),
        // A heading is one line.
        Block::Heading1 | Block::Heading2 | Block::Heading3 => format!("{}{}", to.text().0, words.split('\n').collect::<Vec<_>>().join(" ").trim()),
        Block::Bullets => each(&|_| "- ".into()),
        Block::Numbers => each(&|n| format!("{}. ", n + 1)),
        Block::Tasks => each(&|_| "- [ ] ".into()),
        Block::Quote => quoted(),
        Block::Callout => format!("> [!note]\n{}", quoted()),
        Block::Toggle => {
            let (title, rest) = words.split_once('\n').unwrap_or((&words, ""));
            let rest: Vec<String> = rest.split('\n').map(|l| format!("> {l}")).collect();
            format!("> [!note]+ {title}\n{}", rest.join("\n"))
        }
        Block::Code => format!("```\n{words}\n```"),
        Block::Formula => format!("$$\n{words}\n$$"),
        Block::Table
        | Block::Divider
        | Block::PageBreak
        | Block::InlineFormula
        | Block::Picture
        | Block::PictureLink
        | Block::Video
        | Block::YouTube
        | Block::Embed
        | Block::Html => return None,
    };
    let mut out = text.to_owned();
    out.replace_range(part.range.clone(), &new);
    // The caret stays with the words: on the first line for the kinds that close with a fence.
    let end = match to {
        Block::Code | Block::Formula => part.range.start + new.len() - 4.min(new.len()),
        _ => part.range.start + new.len(),
    };
    Some(markdown::edited(out, end, end))
}

/// The box that is block `at` folded or opened.
pub fn folded(text: &str, at: usize) -> Option<String> {
    let parts = parts(text);
    let part = parts.get(at)?;
    let Kind::Callout { folded: Some(now), .. } = part.kind else { return None };
    let close = part.range.start + text[part.range.clone()].find(']')?;
    let mut out = text.to_owned();
    out.replace_range(close + 1..close + 2, if now { "+" } else { "-" });
    Some(out)
}

/// Enter in the block that holds the caret (char `caret`), when it does more than break the line: a list or a quote goes on,
/// an empty item ends, and a heading is followed by text.
pub fn entered(text: &str, anchor: usize, caret: usize) -> Option<Edited> {
    if anchor != caret {
        return None;
    }
    if let Some(edit) = markdown::continue_list(text, caret) {
        return Some(edit);
    }
    // In the middle of an item, its rest becomes the next item.
    let at = markdown::byte_of(text, caret);
    let line = markdown::line_around(text, at);
    let current = &text[line.clone()];
    let marks = markdown::line_marks(current);
    let words = markdown::words_in(current);
    if marks > 0 && words.is_empty() && words.start > marks && !matches!(markdown::classify(current), Line::Heading(_)) {
        // An empty item with an alignment of its own ends the list too.
        let mut out = text.to_owned();
        out.replace_range(line.start..line.start + marks, "");
        let at = line.start + words.start - marks;
        return Some(markdown::edited(out, at, at));
    }
    let lead = &current[..current.len() - current.trim_start_matches([' ', '\t']).len()];
    let mark = match markdown::classify(current) {
        Line::Bullet { .. } => current[lead.len()..marks].to_owned(),
        Line::Task { .. } => "- [ ] ".to_owned(),
        Line::Numbered { number, .. } => format!("{}. ", number.saturating_add(1)),
        Line::Quote | Line::Callout => "> ".to_owned(),
        _ => return markdown::split_tags(text, caret, ""),
    };
    if at < line.start + marks {
        return None;
    }
    if let Some(edit) = markdown::split_tags(text, caret, &format!("{lead}{mark}")) {
        return Some(edit);
    }
    let piece = format!("\n{lead}{mark}");
    let mut out = text.to_owned();
    out.insert_str(at, &piece);
    Some(markdown::edited(out, at + piece.len(), at + piece.len()))
}

/// Backspace at the start of a block's words: its alignment and its marks go first, so a heading or an item becomes text before it joins the
/// line above.
pub fn unmarked(text: &str, anchor: usize, caret: usize) -> Option<Edited> {
    if anchor != caret {
        return None;
    }
    let at = markdown::byte_of(text, caret);
    let line = markdown::line_around(text, at);
    let marks = markdown::line_marks(&text[line.clone()]);
    if markdown::aligned(&text[line.clone()]).is_some_and(|a| at == line.start + a.start) {
        // An alignment of its own goes before its marks do.
        return Some(markdown::align(text, caret, caret, None));
    }
    if marks == 0 || at != line.start + marks {
        return None;
    }
    let mut out = text.to_owned();
    out.replace_range(line.start..line.start + marks, "");
    Some(markdown::edited(out, line.start, line.start))
}

/// Tab and Shift+Tab on a list item: a level deeper or shallower, with the items under it.
pub fn shifted(text: &str, caret: usize, deeper: bool) -> Option<Edited> {
    let at = markdown::byte_of(text, caret);
    let parts = parts(text);
    let index = part_of(&parts, at);
    let part = parts.get(index).filter(|p| is_item(&p.kind))?;
    let group = with_children(text, &parts, index);
    // An item goes at most one level below the one above it.
    if deeper {
        let above = index.checked_sub(1).and_then(|i| parts.get(i)).filter(|p| is_item(&p.kind))?;
        if indent(&text[part.range.clone()]) > indent(&text[above.range.clone()]) {
            return None;
        }
    }
    let mut out = String::with_capacity(text.len() + group.len());
    out.push_str(&text[..part.range.start]);
    let mut caret_at = at;
    for (n, p) in parts[group.clone()].iter().enumerate() {
        let line = &text[p.range.clone()];
        let line = if deeper {
            caret_at += usize::from(n == 0);
            format!("\t{line}")
        } else {
            let cut = if line.starts_with('\t') { 1 } else { line.len() - line.trim_start_matches(' ').len() }.min(4);
            if cut == 0 {
                return None;
            }
            if n == 0 {
                caret_at = at.saturating_sub(cut).max(part.range.start);
            }
            line[cut..].to_owned()
        };
        if n > 0 {
            out.push('\n');
        }
        out.push_str(&line);
    }
    out.push_str(&text[parts[group.end - 1].range.end..]);
    Some(markdown::edited(out, caret_at, caret_at))
}

/// A table's cells: its rows without the row of dashes, and that row as it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    /// The dashes under the first row, by column (`:---:` centres one); empty when the table has none.
    pub rule: Vec<String>,
}

/// The cells of `| a | b |`; `\|` is a bar inside a cell, and one inside `[[a|b]]` or `` `a|b` `` is too.
fn cells(row: &str) -> Vec<String> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let mut out = vec![String::new()];
    let mut escaped = false;
    for c in row.chars() {
        let Some(cell) = out.last_mut() else { break };
        match c {
            '|' if !escaped => out.push(String::new()),
            _ => cell.push(c),
        }
        escaped = c == '\\' && !escaped;
    }
    if out.len() > 1 && out.last().is_some_and(|c| c.trim().is_empty()) && row.trim_end().ends_with('|') {
        out.pop();
    }
    out.iter().map(|c| c.trim().to_owned()).collect()
}

fn is_rule(row: &[String]) -> bool {
    row.iter().all(|c| c.contains('-') && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

impl Table {
    pub fn read(text: &str) -> Self {
        let mut rows: Vec<Vec<String>> = text.split('\n').map(cells).collect();
        let rule = if rows.get(1).is_some_and(|r| is_rule(r)) { rows.remove(1) } else { Vec::new() };
        Self { rows, rule }
    }

    pub fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// The table as Markdown, every row with every column.
    pub fn write(&self) -> String {
        let columns = self.columns();
        let line = |row: &[String], empty: &str| {
            let cells: Vec<&str> = (0..columns).map(|c| row.get(c).map_or(empty, String::as_str)).collect();
            format!("| {} |", cells.join(" | "))
        };
        let mut out = Vec::with_capacity(self.rows.len() + 1);
        for (at, row) in self.rows.iter().enumerate() {
            out.push(line(row, ""));
            if at == 0 {
                out.push(line(&self.rule, "---"));
            }
        }
        out.join("\n")
    }

    /// `typed` in the cell at `row`, `column`: one line, its bars escaped.
    pub fn set(&mut self, row: usize, column: usize, typed: &str) {
        let mut clean = String::with_capacity(typed.len());
        let mut escaped = false;
        for c in typed.chars() {
            match c {
                '\n' | '\r' => clean.push(' '),
                '|' if !escaped => clean.push_str("\\|"),
                _ => clean.push(c),
            }
            escaped = c == '\\' && !escaped;
        }
        if let Some(cells) = self.rows.get_mut(row) {
            if cells.len() <= column {
                cells.resize(column + 1, String::new());
            }
            cells[column] = clean;
        }
    }

    /// A row more, after `row`.
    pub fn add_row(&mut self, row: usize) {
        let columns = self.columns().max(1);
        self.rows.insert((row + 1).min(self.rows.len()), vec![String::new(); columns]);
    }

    /// A column more, after `column`.
    pub fn add_column(&mut self, column: usize) {
        let columns = self.columns();
        for row in &mut self.rows {
            row.resize(columns, String::new());
            row.insert((column + 1).min(columns), String::new());
        }
        if !self.rule.is_empty() {
            self.rule.resize(columns, "---".to_owned());
            self.rule.insert((column + 1).min(columns), "---".to_owned());
        }
    }

    /// Takes row `row` out; the last one stays.
    pub fn remove_row(&mut self, row: usize) {
        if self.rows.len() > 1 && row < self.rows.len() {
            self.rows.remove(row);
        }
    }

    /// Takes column `column` out; the last one stays.
    pub fn remove_column(&mut self, column: usize) {
        if self.columns() > 1 {
            for row in self.rows.iter_mut().chain([&mut self.rule]) {
                if column < row.len() {
                    row.remove(column);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\ntags: [a]\n---\n# Title\n\nText **b**\n- one\n\t- under\n- two\n> [!note]- Box\n> inside\n```rust\nlet x = 1;\n\n```\n| a | b |\n| --- | --- |\n| 1 | 2 |\n$$\nx^2\n$$\n<div>\nraw\n</div>\n\n![[clip.mp4]]\n> quote\n> more\n---\nç end";

    fn kinds(text: &str) -> Vec<Kind> {
        parts(text).into_iter().map(|p| p.kind).collect()
    }

    #[test]
    fn the_blocks_are_the_whole_note_whatever_it_holds() {
        for text in [NOTE, "", "\n\n", "```\nnever closed", "> [!", "|", "$$", "<script>", "![[", "---\n---", "- \n\t", "[[a|]] $ \\"] {
            let found = parts(text);
            assert_eq!(joined(&pieces(text, &found)), text);
        }
        let found = kinds(NOTE);
        assert_eq!(found[0], Kind::Properties);
        assert!(found.contains(&Kind::Callout { name: "note".into(), folded: Some(true) }));
        assert!(found.contains(&Kind::Code { language: "rust".into(), live: false }), "a blank line stays inside the code");
        assert!(found.contains(&Kind::Embed(Embed::Video("clip.mp4".into()))));
        assert_eq!(found.iter().filter(|k| matches!(k, Kind::Table | Kind::Formula | Kind::Html | Kind::Quote | Kind::Divider)).count(), 5);
    }

    #[test]
    fn moving_a_block_takes_its_items_along_and_keeps_every_line() {
        let text = "- one\n\t- under\n- two\nend";
        let down = moved(text, 0, 3).unwrap();
        assert_eq!(down.text, "- two\n- one\n\t- under\nend");
        assert_eq!(nudged(&down.text, 1, false).unwrap().text, text);
        assert_eq!(moved(text, 0, 1), None, "not into itself");
        assert_eq!(moved(text, 0, 4).unwrap().text, "- two\nend\n- one\n\t- under");
        assert_eq!(deleted(text, 0).unwrap().text, "- two\nend");
        assert_eq!(duplicated("say it ^id1", 0).unwrap().text, "say it ^id1\nsay it", "a copy has no id of its own");
    }

    #[test]
    fn a_block_turned_into_every_kind_and_back_keeps_its_words() {
        for to in Block::ALL {
            let Some(there) = turned("some *words*", 0, to) else { continue };
            assert_eq!(turned(&there.text, 0, Block::Text).unwrap().text.trim(), "some *words*", "{to:?}");
        }
        assert_eq!(turned("> a\n> b", 0, Block::Numbers).unwrap().text, "1. a\n2. b");
        assert!(turned("| a |\n| --- |", 0, Block::Heading1).is_none(), "a table has no single line of words");
    }

    #[test]
    fn enter_backspace_and_tab_work_on_the_item_at_the_caret() {
        assert_eq!(entered("- one two", 5, 5).unwrap().text, "- one\n-  two");
        assert_eq!(unmarked("# Title", 2, 2).unwrap().text, "Title");
        assert!(unmarked("# Title", 4, 4).is_none());
        let deep = shifted("- a\n- b\n- c", 6, true).unwrap();
        assert_eq!(deep.text, "- a\n\t- b\n- c");
        assert!(shifted(&deep.text, 8, true).is_none(), "one level at a time");
        assert_eq!(shifted(&deep.text, 8, false).unwrap().text, "- a\n- b\n- c");
    }

    #[test]
    fn tables_keep_bars_inside_cells_and_grow_and_shrink() {
        let text = "| a | b \\| c |\n| :-- | --: |\n| 1 | 2 |";
        let mut table = Table::read(text);
        assert_eq!(table.write(), text);
        table.set(1, 1, "x|y");
        table.add_column(1);
        table.add_row(1);
        assert_eq!(table.write(), "| a | b \\| c |  |\n| :-- | --: | --- |\n| 1 | x\\|y |  |\n|  |  |  |");
        table.remove_column(0);
        table.remove_row(2);
        assert_eq!(table.write(), "| b \\| c |  |\n| --: | --- |\n| x\\|y |  |");
    }

    #[test]
    fn embeds_are_told_apart_by_what_they_point_at() {
        assert_eq!(embed("![](https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=3)"), Some(Embed::YouTube("dQw4w9WgXcQ".into())));
        assert_eq!(embed("<iframe src=\"https://www.youtube.com/embed/dQw4w9WgXcQ\"></iframe>"), Some(Embed::YouTube("dQw4w9WgXcQ".into())));
        assert_eq!(embed("![x](a%20b/c.png)"), Some(Embed::Picture("a b/c.png".into())));
        assert_eq!(embed("![[book.pdf#page=2]]"), Some(Embed::File("book.pdf#page=2".into())));
        assert_eq!(embed("![x](a.png) and words"), None);
        assert_eq!(embed("<iframe src=\"javascript:alert(1)\"></iframe>"), None);
        assert_eq!(youtube_id("https://youtube.com.evil.example/watch?v=dQw4w9WgXcQ"), None);
    }
}
