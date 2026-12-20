//! Citations and export: a passage of the book quoted into its note with a link to its page, and a note written out
//! as Markdown, HTML, Word or PDF, with or without its citations.

use std::path::Path;

use super::MAX_PICTURE_BYTES;
use super::markdown::{self, Line, Look};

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

/// The link to page `page` (0-based) of the book, labelled with the page's label: `[p. 42](#page=42)`.
pub fn page_link(label: &str, page: usize) -> String {
    let label = if label.trim().is_empty() { (page + 1).to_string() } else { label.trim().to_owned() };
    format!("[p. {label}](#page={})", page + 1)
}

/// `selected` quoted as a block, its lines one quote line each, ending with the link to its page.
pub fn quote(selected: &str, label: &str, page: usize) -> String {
    let mut out = String::new();
    for line in selected.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()) {
        out.push_str("> ");
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("> — ");
    out.push_str(&page_link(label, page));
    out.push('\n');
    out
}

/// The 0-based page the first page link of `line` goes to.
pub fn linked_page(line: &str) -> Option<usize> {
    let at = line.find("(#page=")? + "(#page=".len();
    let digits: String = line[at..].chars().take_while(char::is_ascii_digit).collect();
    line[at + digits.len()..].starts_with(')').then_some(())?;
    digits.parse::<usize>().ok()?.checked_sub(1)
}

/// `text` with `block` appended as a block of its own: on a new line, a blank line before it after other text.
pub fn appended(text: &str, block: &str) -> String {
    let mut out = text.trim_end_matches('\n').to_owned();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(block);
    out
}

/// The note without its citations: each quote block that links to a page of the book.
fn without_citations(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut keep = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim_start().starts_with('>') {
            let end = (i..lines.len()).find(|&j| !lines[j].trim_start().starts_with('>')).unwrap_or(lines.len());
            if !lines[i..end].iter().any(|l| linked_page(l).is_some()) {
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

/// The note as it goes out: without its citations when `citations` is off, and with each page link as its plain label
/// (`p. 42`), which means nothing outside the app.
pub fn prepared(text: &str, citations: bool) -> String {
    let text = if citations { text.to_owned() } else { without_citations(text) };
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(open) = rest.find("[p. ") {
        let Some(close) = rest[open..].find("](#page=").map(|c| open + c) else { break };
        let Some(end) = rest[close..].find(')').map(|e| close + e) else { break };
        if linked_page(&rest[close + 1..=end]).is_none() {
            out.push_str(&rest[..close + 1]);
            rest = &rest[close + 1..];
            continue;
        }
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..close]);
        rest = &rest[end + 1..];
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

/// The note as Word's Markdown reader takes it: marks it does not read (underline, highlight, colour) taken off.
pub fn for_word(text: &str) -> String {
    let mut out = text.replace("<u>", "").replace("</u>", "").replace("</span>", "").replace("==", "");
    while let Some(open) = out.find("<span style=") {
        let Some(close) = out[open..].find('>') else { break };
        out.replace_range(open..open + close + 1, "");
    }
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
                    body.push_str("<table>\n");
                    in_table = true;
                }
                let header = matches!(kinds.get(i + 1), Some(Line::TableRow))
                    && all.get(i + 1).is_some_and(|next| next.contains("---"))
                    && !matches!(kinds.get(i.wrapping_sub(1)), Some(Line::TableRow));
                let tag = if header { "th" } else { "td" };
                body.push_str("<tr>");
                for cell in cells {
                    body.push_str(&format!("<{tag}>{}</{tag}>", inline(cell)));
                }
                body.push_str("</tr>\n");
            }
            Line::Text => {
                let pictures = markdown::pictures(line);
                if let Some(target) = pictures.first() {
                    body.push_str(&picture(target, folder));
                } else {
                    body.push_str(&format!("<p>{}</p>\n", inline(line)));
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
fn picture(target: &str, folder: Option<&Path>) -> String {
    use base64::Engine as _;
    let file = folder.map(|f| f.join(markdown::decode_target(target)));
    let bytes = file.and_then(|f| std::fs::read(f).ok()).filter(|b| b.len() as u64 <= MAX_PICTURE_BYTES);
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
            format!("<p><img src=\"data:{mime};base64,{}\" alt=\"\"></p>\n", base64::engine::general_purpose::STANDARD.encode(bytes))
        }
        None => format!("<p><img src=\"{}\" alt=\"\"></p>\n", escape(target)),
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
        let Look { bold, italic, underline, strike, code, highlight, color, .. } = span.look;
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
        if span.look.link
            && let Some(url) = links.get(link)
        {
            html = format!("<a href=\"{}\">{html}</a>", escape(url));
        }
        out.push_str(&html);
    }
    out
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

    /// A quoted passage keeps its words, one quote line for each of its lines, and links to its page.
    #[test]
    fn a_quote_links_to_its_page() {
        let block = quote("Virtue is a   habit\nof choosing well.", "iv", 41);
        assert!(block.lines().all(|l| l.starts_with("> ")));
        assert!(block.contains("Virtue is a habit") && block.contains("of choosing well."));
        assert_eq!(block.lines().find_map(linked_page), Some(41), "the link goes to the passage's page");
        assert!(block.contains("p. iv"), "the link reads the page's own label");
    }

    /// Exporting without citations drops the quoted passages and keeps the rest; with them, each link reads as its
    /// label alone.
    #[test]
    fn citations_go_out_as_their_page_or_not_at_all() {
        let note = appended("# Thoughts\n\nMy own words.", &quote("A passage.", "12", 11));
        let note = appended(&note, "> A quote of my own, no page.\n");
        let with = prepared(&note, true);
        assert!(with.contains("A passage.") && with.contains("p. 12") && !with.contains("#page="));
        let without = prepared(&note, false);
        assert!(!without.contains("A passage.") && !without.contains("p. 12"));
        assert!(without.contains("My own words.") && without.contains("A quote of my own"), "the rest stays");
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
}
