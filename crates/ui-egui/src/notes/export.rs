//! Citations and export: a passage of the book quoted into its note with a link to its page, and a note written out
//! as Markdown, HTML, Word or PDF, with or without its citations.

use std::path::Path;

use super::MAX_PICTURE_BYTES;
use super::blocks::{self, Embed, Kind};
use super::cite;
use super::frame::{self, Frame};
use super::markdown::{self, Line, Look};
use super::style::NoteAlign;

/// A note's export formats, by file extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Html,
    Word,
    Pdf,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Markdown, Self::Html, Self::Word, Self::Pdf];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
            Self::Word => "docx",
            Self::Pdf => "pdf",
        }
    }

    /// The format a file name's extension names.
    pub fn of(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        let ext = match ext.as_str() {
            "htm" => "html",
            "markdown" => "md",
            other => other,
        };
        Self::ALL.into_iter().find(|f| f.extension() == ext)
    }

    /// The English label of the format in the Export menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown (.md)",
            Self::Html => "Web page (.html)",
            Self::Word => "Word document (.docx)",
            Self::Pdf => "PDF (.pdf)",
        }
    }
}

/// The note without its citations: each quote block that links to a page of the book.
fn without_citations(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut keep = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim_start().starts_with('>') {
            let end = (i..lines.len()).find(|&j| !lines[j].trim_start().starts_with('>')).unwrap_or(lines.len());
            if !lines[i..end].iter().any(|l| cite::first_target(l).is_some()) {
                keep.extend_from_slice(&lines[i..end]);
            }
            i = end;
        } else {
            keep.push(lines[i]);
            i += 1;
        }
    }
    keep.join("\n")
}

/// The note as it goes out: without its citations when `citations` is off, and with each link to a place in a book as its
/// plain label (`p. 42`), which means nothing outside the app.
pub fn prepared(text: &str, citations: bool) -> String {
    let text = if citations { text.to_owned() } else { without_citations(text) };
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(open) = rest.find('[') {
        let link = markdown::link_at(&rest[open..]).filter(|(label, whole)| cite::target(&rest[open + label + 3..open + whole - 1]).is_some());
        match link {
            Some((label, whole)) => {
                out.push_str(&rest[..open]);
                out.push_str(&rest[open + 1..open + 1 + label]);
                rest = &rest[open + whole..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The note's text without Markdown's marks, its lists' bullets and boxes kept: for a PDF.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for span in markdown::spans(text) {
        let piece = &text[span.range.clone()];
        if span.look.mark {
            continue;
        }
        if !span.look.bullet {
            out.push_str(piece);
            continue;
        }
        let marker = piece.trim_start();
        out.push_str(&piece[..piece.len() - marker.len()]);
        if span.look.quote {
            out.push_str("    ");
        } else if marker.starts_with("- [x]") || marker.starts_with("- [X]") {
            out.push_str("[x] ");
        } else if marker.starts_with("- [") {
            out.push_str("[ ] ");
        } else if marker.starts_with(['-', '*', '+']) {
            out.push_str("• ");
        } else {
            out.push_str(marker);
        }
    }
    out
}

/// The note as Word's Markdown reader takes it: marks it does not read (underline, highlight, colour, size, alignment, page
/// breaks) taken off.
pub fn for_word(text: &str) -> String {
    let text = sizes_dropped(text);
    let kept: Vec<&str> = text.split('\n').filter(|line| !blocks::is_page_break(line)).map(frame::bare).collect();
    let mut out = kept.join("\n").replace("<u>", "").replace("</u>", "").replace("</span>", "").replace("</mark>", "").replace("==", "");
    while let Some(open) = out.find("<span style=").or_else(|| out.find("<mark style=")) {
        let Some(close) = out[open..].find('>') else { break };
        out.replace_range(open..open + close + 1, "");
    }
    out
}

/// The note with its pictures and videos at their own size and place, and its code naming only its language: other programs
/// read a size as a part of a picture's words.
fn sizes_dropped(text: &str) -> String {
    let mut out = text.to_owned();
    for part in blocks::parts(text).into_iter().rev() {
        let source = &text[part.range.clone()];
        if matches!(part.kind, Kind::Embed(_) | Kind::Code { .. })
            && let Some(new) = frame::with(source, &part.kind, &Frame::default())
        {
            out.replace_range(part.range, &new);
        }
    }
    out
}

/// The style of a block that stands as `frame` says; `tall` when its height counts too.
fn framed(frame: &Frame, tall: bool) -> String {
    let mut style = String::new();
    if let Some(width) = frame.width {
        style.push_str(&format!("width:{width:.0}pt;max-width:100%;box-sizing:border-box;"));
    }
    if let Some(height) = frame.height.filter(|_| tall) {
        style.push_str(&format!("max-height:{height:.0}pt;overflow:auto;"));
    }
    match frame.align {
        Some(NoteAlign::Center) => style.push_str("margin-left:auto;margin-right:auto;"),
        Some(NoteAlign::Right) => style.push_str("margin-left:auto;margin-right:0;"),
        _ => {}
    }
    if style.is_empty() { style } else { format!(" style=\"{style}\"") }
}

/// LaTeX as a browser's own equation.
fn equation(latex: &str, display: bool) -> String {
    craft_math::mathml::to_mathml(&craft_math::math_latex::parse_latex(latex), display, "")
}

/// A block of code, its words in the colours of its language.
fn code(source: &str, says: &str, frame: &Frame) -> String {
    let inside = blocks::inside(source);
    let mut out = format!("<pre{}><code>", framed(frame, true));
    let mut at = 0;
    let words = super::code::language(says, &inside).map(|(name, _)| super::code::words(&inside, name)).unwrap_or_default();
    for (range, word) in words {
        out.push_str(&escape(inside.get(at..range.start).unwrap_or_default()));
        at = range.end.max(at);
        let piece = escape(&inside[range]);
        match word.on_paper() {
            Some([r, g, b]) => out.push_str(&format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">{piece}</span>")),
            None => out.push_str(&piece),
        }
    }
    out.push_str(&escape(&inside[at..]));
    out.push_str("</code></pre>\n");
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The note as a web page titled `title`; pictures from `folder` go inside it, so the page stands alone.
pub fn html(text: &str, title: &str, folder: Option<&Path>) -> String {
    let mut body = String::new();
    let kinds = markdown::lines(text);
    let all: Vec<&str> = text.split('\n').collect();
    let mut open_list: Option<&str> = None;
    let mut in_quote = false;
    let mut in_code = false;
    let mut in_table = false;
    let parts = blocks::parts(text);
    let mut starts = 0;
    let line_starts: Vec<usize> = all.iter().map(|line| (starts, starts += line.len() + 1).0).collect();
    let mut columns: Vec<Option<NoteAlign>> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let (line, kind) = (all[i], &kinds[i]);
        let list = match kind {
            Line::Bullet { .. } | Line::Task { .. } => Some("ul"),
            Line::Numbered { .. } => Some("ol"),
            _ => None,
        };
        if open_list.is_some() && list != open_list {
            body.push_str(&format!("</{}>\n", open_list.unwrap_or("ul")));
            open_list = None;
        }
        let quoting = matches!(kind, Line::Quote | Line::Callout);
        if in_quote && !quoting {
            body.push_str("</blockquote>\n");
            in_quote = false;
        }
        if in_table && !matches!(kind, Line::TableRow) {
            body.push_str("</table>\n");
            in_table = false;
        }
        let part = parts.iter().find(|p| p.range.start == line_starts[i]);
        let whole = part.and_then(|part| {
            let source = &text[part.range.clone()];
            let frame = frame::of(source, &part.kind);
            let drawn = match &part.kind {
                Kind::Code { language, .. } => code(source, language, &frame),
                Kind::Formula => {
                    let align = match frame.align {
                        Some(NoteAlign::Left) => "left",
                        Some(NoteAlign::Right) => "right",
                        _ => "center",
                    };
                    format!("<div style=\"text-align:{align}\">{}</div>\n", equation(&blocks::inside(source), true))
                }
                Kind::Embed(Embed::Picture(target)) => picture(target, folder, &frame),
                _ => return None,
            };
            Some((drawn, source.split('\n').count()))
        });
        if let Some((drawn, lines)) = whole {
            body.push_str(&drawn);
            i += lines;
            continue;
        }
        match kind {
            Line::Fence => {
                body.push_str(if in_code { "</code></pre>\n" } else { "<pre><code>" });
                in_code = !in_code;
            }
            Line::Code => {
                body.push_str(&escape(line));
                body.push('\n');
            }
            Line::Blank => {}
            Line::Rule => body.push_str("<hr>\n"),
            Line::Heading(level) => {
                let level = (*level).clamp(1, 6);
                let text = line.trim_start().trim_start_matches('#').trim_start();
                body.push_str(&format!("<h{level}>{}</h{level}>\n", inline(text)));
            }
            Line::Bullet { .. } | Line::Numbered { .. } | Line::Task { .. } => {
                if open_list.is_none() {
                    body.push_str(&format!("<{}>\n", list.unwrap_or("ul")));
                    open_list = list;
                }
                let trimmed = line.trim_start();
                let item = match kind {
                    Line::Task { done, .. } => {
                        let rest = trimmed.get(6..).unwrap_or("");
                        format!("<input type=\"checkbox\" disabled{}> {}", if *done { " checked" } else { "" }, inline(rest))
                    }
                    Line::Numbered { .. } => inline(trimmed.split_once(". ").map_or(trimmed, |(_, rest)| rest)),
                    _ => inline(trimmed.get(2..).unwrap_or("")),
                };
                body.push_str(&format!("<li>{item}</li>\n"));
            }
            Line::Quote | Line::Callout => {
                if !in_quote {
                    body.push_str("<blockquote>\n");
                    in_quote = true;
                }
                let rest = line.trim_start().trim_start_matches('>').trim_start();
                let rest = if matches!(kind, Line::Callout) { rest.split_once(']').map_or(rest, |(_, r)| r.trim_start()) } else { rest };
                body.push_str(&format!("<p>{}</p>\n", inline(rest)));
            }
            Line::TableRow => {
                let cells: Vec<&str> = {
                    let row = line.trim();
                    let row = row.strip_prefix('|').unwrap_or(row);
                    let row = row.strip_suffix('|').unwrap_or(row);
                    row.split('|').map(str::trim).collect()
                };
                // The `| --- |` row marks the one above as the header.
                if cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':'))) {
                    i += 1;
                    continue;
                }
                if !in_table {
                    let source = part.map(|p| (&text[p.range.clone()], &p.kind));
                    let frame = source.map(|(source, kind)| frame::of(source, kind)).unwrap_or_default();
                    columns = source.map(|(s, _)| blocks::Table::read(s).rule.iter().map(|r| frame::cell_align(r)).collect()).unwrap_or_default();
                    body.push_str(&format!("<table{}>\n", framed(&frame, false)));
                    in_table = true;
                }
                let header = matches!(kinds.get(i + 1), Some(Line::TableRow))
                    && all.get(i + 1).is_some_and(|next| next.contains("---"))
                    && !matches!(kinds.get(i.wrapping_sub(1)), Some(Line::TableRow));
                let tag = if header { "th" } else { "td" };
                body.push_str("<tr>");
                for (n, cell) in cells.into_iter().enumerate() {
                    let style = match columns.get(n).copied().flatten() {
                        Some(NoteAlign::Center) => " style=\"text-align:center\"",
                        Some(NoteAlign::Right) => " style=\"text-align:right\"",
                        _ => "",
                    };
                    body.push_str(&format!("<{tag}{style}>{}</{tag}>", inline(cell)));
                }
                body.push_str("</tr>\n");
            }
            Line::Text if super::blocks::is_page_break(line) => body.push_str("<div style=\"page-break-after: always;\"></div>\n"),
            Line::Text => {
                let pictures = markdown::pictures(line);
                if let Some(target) = pictures.first() {
                    body.push_str(&picture(target, folder, &Frame::default()));
                } else {
                    body.push_str(&format!("<p>{}</p>\n", inline(frame::bare(line))));
                }
            }
        }
        i += 1;
    }
    if let Some(list) = open_list {
        body.push_str(&format!("</{list}>\n"));
    }
    if in_quote {
        body.push_str("</blockquote>\n");
    }
    if in_table {
        body.push_str("</table>\n");
    }
    if in_code {
        body.push_str("</code></pre>\n");
    }
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>\nbody {{ font-family: system-ui, sans-serif; max-width: 46em; margin: 2em auto; padding: 0 1em; line-height: 1.5; }}\nblockquote {{ border-left: 3px solid #888; margin: 0; padding-left: 1em; color: #444; }}\npre {{ background: #f2f2f2; padding: 0.6em; overflow-x: auto; }}\ntable {{ border-collapse: collapse; }} td, th {{ border: 1px solid #bbb; padding: 0.3em 0.6em; }}\nimg {{ max-width: 100%; }}\n</style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(title)
    )
}

/// A picture of the note, put inside the page as data so the page needs no folder beside it.
fn picture(target: &str, folder: Option<&Path>, frame: &Frame) -> String {
    use base64::Engine as _;
    let file = folder.map(|f| f.join(markdown::decode_target(target)));
    let bytes = file.and_then(|f| std::fs::read(f).ok()).filter(|b| b.len() as u64 <= MAX_PICTURE_BYTES);
    let style = framed(frame, false).replace(" style=\"", " style=\"display:block;");
    match bytes {
        Some(bytes) => {
            let ext = Path::new(target).extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let mime = match ext.as_str() {
                "jpg" | "jpeg" => "image/jpeg",
                "gif" => "image/gif",
                "webp" => "image/webp",
                "bmp" => "image/bmp",
                "tif" | "tiff" => "image/tiff",
                _ => "image/png",
            };
            format!("<p><img src=\"data:{mime};base64,{}\" alt=\"\"{style}></p>\n", base64::engine::general_purpose::STANDARD.encode(bytes))
        }
        None => format!("<p><img src=\"{}\" alt=\"\"{style}></p>\n", escape(target)),
    }
}

/// One line's text as HTML: its formatting as tags, Markdown's marks dropped, links kept.
fn inline(line: &str) -> String {
    let links = link_targets(line);
    let mut link = 0;
    let mut out = String::new();
    for span in markdown::spans(line) {
        let piece = &line[span.range.clone()];
        if span.look.mark {
            if piece.starts_with("](") {
                link += 1;
            }
            continue;
        }
        let Look { bold, italic, underline, strike, code, highlight, color, back, size, .. } = span.look;
        if span.look.math {
            out.push_str(&equation(piece, false));
            continue;
        }
        let mut html = escape(piece);
        if code {
            html = format!("<code>{html}</code>");
        }
        if bold {
            html = format!("<strong>{html}</strong>");
        }
        if italic {
            html = format!("<em>{html}</em>");
        }
        if underline {
            html = format!("<u>{html}</u>");
        }
        if strike {
            html = format!("<s>{html}</s>");
        }
        if highlight {
            html = format!("<mark>{html}</mark>");
        }
        if let Some([r, g, b]) = color {
            html = format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">{html}</span>");
        }
        if let Some([r, g, b]) = back {
            html = format!("<mark style=\"background:#{r:02x}{g:02x}{b:02x}\">{html}</mark>");
        }
        if let Some(size) = size {
            html = format!("<span style=\"font-size:{}em\">{html}</span>", f32::from(size) / 100.0);
        }
        if span.look.link
            && let Some(url) = links.get(link)
        {
            html = format!("<a href=\"{}\">{html}</a>", escape(url));
        }
        out.push_str(&html);
    }
    match markdown::aligned(line).map(|a| a.align) {
        Some(NoteAlign::Center) => format!("<span style=\"display:block;text-align:center\">{out}</span>"),
        Some(NoteAlign::Right) => format!("<span style=\"display:block;text-align:right\">{out}</span>"),
        Some(NoteAlign::Justify) => format!("<span style=\"display:block;text-align:justify\">{out}</span>"),
        Some(NoteAlign::Left) | None => out,
    }
}

/// The targets of the `[text](target)` links of `line`, in order.
fn link_targets(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("](") {
        let after = &rest[at + 2..];
        let Some(end) = after.find(')') else { break };
        out.push(after[..end].to_owned());
        rest = &after[end..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exporting without citations drops the quoted passages and keeps the rest; with them, each link reads as its
    /// label alone.
    #[test]
    fn citations_go_out_as_their_page_or_not_at_all() {
        let place = cite::Place { page: 11, words: Some((3, 11, 9)) };
        let block = cite::block("A [draft] book", "12", "../A%20book.pdf", place, "A passage.");
        let note = format!("# Thoughts\n\nMy own [words](https://example.org).\n\n{block}\n> A quote of my own, no page.\n");
        let with = prepared(&note, true);
        assert!(with.contains("A passage.") && with.contains("p. 12") && !with.contains("#page="), "{with}");
        assert!(with.contains("[words](https://example.org)"), "other links stay");
        let without = prepared(&note, false);
        assert!(!without.contains("A passage.") && !without.contains("p. 12"));
        assert!(without.contains("My own") && without.contains("A quote of my own"), "the rest stays");
    }

    /// The web page shows the note's formatting as HTML and not its marks.
    #[test]
    fn the_web_page_has_the_notes_formatting() {
        let page = html("# Title\n\n- **bold** and [a link](https://example.org)\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n", "T", None);
        assert!(page.contains("<h1>Title</h1>"));
        assert!(page.contains("<strong>bold</strong>"));
        assert!(page.contains("<a href=\"https://example.org\">a link</a>"));
        assert!(page.contains("<th>a</th>") && page.contains("<td>1</td>"));
        assert!(!page.contains("**") && !page.contains("---"));
    }

    /// Equations, code and pictures keep their look, place and size in the web page, and leave no words of the note's own
    /// about it.
    #[test]
    fn blocks_go_out_as_the_note_shows_them() {
        let note = "Area $x^2$ here\n\n$$\n\\frac{a}{b}\n$$ <!-- align:right -->\n\n```rust align=center size=300x90\nlet a = 1;\n```\n\n![|200](a.png) <!-- align:center -->";
        let page = html(note, "T", None);
        assert!(page.matches("<math").count() == 2 && page.contains("<mfrac") && page.contains("text-align:right"), "{page}");
        assert!(page.contains("width:300pt") && page.contains("<span style=\"color:#"), "{page}");
        assert!(page.contains("width:200pt") && !page.contains("<!--") && !page.contains("|200") && !page.contains("size="), "{page}");
        let word = for_word(note);
        assert!(word.contains("```rust\n") && word.contains("![](a.png)") && !word.contains("<!--"), "{word}");
    }

    /// A page break goes into the web page, for when it is printed, and leaves no trace of its mark in Word's copy.
    #[test]
    fn a_page_break_is_kept_for_print_and_left_out_of_words_copy() {
        let note = "Before\n\n<div style=\"page-break-after: always;\"></div>\n\nAfter";
        assert!(html(note, "T", None).contains("page-break-after"));
        let word = for_word(note);
        assert!(!word.contains("<div") && word.contains("Before") && word.contains("After"), "{word}");
    }
}
