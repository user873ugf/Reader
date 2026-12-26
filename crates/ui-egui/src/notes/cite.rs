//! Citations: a passage of the book in its note, as a block of its own look whose link goes back to the very words. In the
//! file it is a `[!quote]` box that Obsidian shows as one, titled with the book and the page; the link leads to the PDF at
//! that page, and carries where on the page the passage starts and ends (`&at=120-260`), which Obsidian passes over.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use super::markdown::{self, Edited, Line};
use crate::MyAppApp;

/// The longest passage a citation holds, in characters.
const MAX_CHARS: usize = 20_000;
/// How long a book may take to open, and its text to be read, before a citation's link gives up on the exact place.
#[cfg(not(target_arch = "wasm32"))]
const PATIENCE_SECS: f64 = 30.0;

/// Where a citation's words are: 0-based pages, and the glyphs on them, the last one included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub page: usize,
    /// The first glyph, the last glyph's page and the last glyph. `None` for a link to a whole page.
    pub words: Option<(usize, usize, usize)>,
}

/// What a citation's link leads to: the book's file as the link writes it (`None`: the note's own book), and the place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub file: Option<String>,
    pub place: Place,
}

/// A path as a link writes it.
fn encoded(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        match c {
            '%' | ' ' | '(' | ')' | '#' | '?' | '<' | '>' | '[' | ']' | '|' | '^' | '"' => out.push_str(&format!("%{:02X}", u32::from(c))),
            '\\' if cfg!(windows) => out.push('/'),
            _ => out.push(c),
        }
    }
    out
}

/// The link from the note at `note` to the PDF at `book`: relative where one leads to the other, so a library moved as a
/// whole keeps its links, else the file's own address.
pub fn file_link(note: Option<&Path>, book: &Path) -> String {
    let parts = |path: &Path| path.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    if let Some(folder) = note.and_then(Path::parent) {
        let (from, to) = (parts(folder), parts(book));
        let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        // A root alone is no place in common: the two are only on the same disk.
        if shared > 1 || (cfg!(windows) && shared == 1 && matches!(book.components().next(), Some(Component::Prefix(_)))) {
            let up = std::iter::repeat_n("..", from.len() - shared).map(str::to_owned);
            return encoded(&up.chain(to[shared..].iter().cloned()).collect::<Vec<_>>().join("/"));
        }
    }
    let path = encoded(&book.to_string_lossy());
    if path.starts_with('/') { format!("file://{path}") } else { format!("file:///{path}") }
}

/// The part of a citation's link after the file.
fn fragment(place: Place) -> String {
    let mut out = format!("#page={}", place.page + 1);
    if let Some((from, last_page, to)) = place.words {
        out.push_str(&format!("&at={from}-{to}"));
        if last_page != place.page {
            out.push_str(&format!("&to={}", last_page + 1));
        }
    }
    out
}

/// Reads the address of a link: `None` when it doesn't name a page of a PDF.
pub fn target(address: &str) -> Option<Target> {
    let (file, fragment) = address.trim().trim_start_matches('<').trim_end_matches('>').split_once('#')?;
    let value = |name: &str| fragment.split('&').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='));
    let page = value("page")?.parse::<usize>().ok()?.checked_sub(1)?;
    let file = markdown::decode_target(file);
    if !file.is_empty() && !file.to_lowercase().ends_with(".pdf") {
        return None;
    }
    let words = value("at").and_then(|at| {
        let (from, to) = at.split_once('-')?;
        let last_page = value("to").and_then(|p| p.parse::<usize>().ok()?.checked_sub(1)).unwrap_or(page);
        Some((from.parse().ok()?, last_page, to.parse().ok()?))
    });
    Some(Target { file: Some(file).filter(|f| !f.is_empty()), place: Place { page, words: words.filter(|(_, last, _)| *last >= page) } })
}

/// The first link to a page in `text`.
pub fn first_target(text: &str) -> Option<Target> {
    links(text).find_map(|range| target(&text[range]))
}

/// The bytes of each `(address)` that follows a `]` in `text`.
fn links(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut from = 0;
    std::iter::from_fn(move || {
        let open = from + text[from..].find("](")? + 2;
        let end = open + text[open..].find([')', '\n']).unwrap_or(text.len() - open);
        from = end;
        Some(open..end)
    })
}

/// `text` with the characters that would be Markdown escaped, so the book's words stay as they are.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let double = |c: char| chars.get(i + 1) == Some(&c) || i > 0 && chars.get(i - 1) == Some(&c);
        let special = match c {
            '*' | '_' | '`' | '[' | ']' | '<' | '\\' | '$' => true,
            '=' | '~' | '%' => double(*c),
            '#' => i == 0 || chars.get(i - 1).is_some_and(|p| p.is_whitespace()),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(*c);
    }
    out
}

/// The citation block: the passage `selected` of the book `title`, page labelled `label`, with the link to `place` in
/// `file`. Each paragraph is a line in italics, the whole in quotation marks.
pub fn block(title: &str, label: &str, file: &str, place: Place, selected: &str) -> String {
    let label = if label.trim().is_empty() { (place.page + 1).to_string() } else { label.trim().to_owned() };
    let paragraphs: Vec<String> = paragraphs(selected).iter().map(|p| escaped(p)).collect();
    let mut out = format!("> [!quote] [{}, p. {}]({file}{})\n", escaped(title), escaped(&label), fragment(place));
    let last = paragraphs.len().saturating_sub(1);
    for (at, text) in paragraphs.iter().enumerate() {
        let (open, close) = (if at == 0 { "“" } else { "" }, if at == last { "”" } else { "" });
        out.push_str(&format!("> *{open}{text}{close}*\n"));
        if at != last {
            out.push_str(">\n");
        }
    }
    out
}

/// The selected lines as paragraphs: the page's line breaks inside a sentence go, and a word the page broke is whole again.
fn paragraphs(selected: &str) -> Vec<String> {
    let cut: String = selected.chars().take(MAX_CHARS).collect();
    let mut out: Vec<String> = Vec::new();
    let mut ended = true;
    for line in cut.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            ended = true;
            continue;
        }
        let starts_new = ended && line.chars().find(|c| c.is_alphanumeric()).is_some_and(|c| !c.is_lowercase());
        match out.last_mut().filter(|_| !starts_new) {
            Some(before) => {
                let broken = before.ends_with('-')
                    && before.chars().rev().nth(1).is_some_and(char::is_alphabetic)
                    && line.chars().next().is_some_and(char::is_lowercase);
                if broken {
                    before.pop();
                } else {
                    before.push(' ');
                }
                before.push_str(&line);
            }
            None => out.push(line.clone()),
        }
        ended = line.ends_with(['.', '!', '?', ':', '”', '"']);
    }
    out
}

/// The book's words a citation block quotes, without its marks.
pub fn words(block: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in block.split('\n') {
        let kind = markdown::classify(line);
        if !matches!(kind, Line::Quote) {
            continue;
        }
        let mut plain = String::new();
        for span in markdown::spans(line).into_iter().filter(|s| !s.look.mark && !s.look.bullet) {
            plain.push_str(&line[span.range]);
        }
        if !plain.trim().is_empty() {
            out.push(plain.trim().to_owned());
        }
    }
    let joined = out.join("\n");
    let joined = joined.strip_prefix('“').unwrap_or(&joined);
    joined.strip_suffix('”').unwrap_or(joined).to_owned()
}

/// `block` put into `text` as a block of its own: after the block that holds `caret` (chars), or at the end. The caret goes
/// to the line after it, ready for the person's own words.
pub fn placed(text: &str, caret: Option<usize>, block: &str) -> Edited {
    let at = caret.map_or(text.len(), |c| markdown::byte_of(text, c));
    let parts = super::blocks::parts(text);
    let part = parts.get(super::blocks::part_of(&parts, at));
    let empty = part.is_some_and(|p| p.kind == super::blocks::Kind::Blank);
    let (start, end) = part.map_or((text.len(), text.len()), |p| if empty { (p.range.start, p.range.end) } else { (p.range.end, p.range.end) });
    let mut out = text[..start].trim_end_matches('\n').to_owned();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(block.trim_end_matches('\n'));
    out.push_str("\n\n");
    let caret_at = out.len();
    let rest = text[end..].trim_start_matches('\n');
    if !rest.is_empty() {
        // An empty line for the person's words, and one before what follows.
        out.push_str("\n\n");
        out.push_str(rest);
    }
    markdown::edited(out, caret_at, caret_at)
}

/// A jump to a citation's words, while its book opens and its text is read.
pub(crate) struct Jump {
    /// The book's file, absolute; `None` for the document the note is for.
    book: Option<PathBuf>,
    place: Place,
    words: String,
    /// When it was asked for (egui time).
    since: f64,
    opened: bool,
    shown: bool,
    /// The passage was not where the link says: every page's text is looked through.
    searching: bool,
}

/// Where the person was reading before a citation took them elsewhere.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Left {
    doc: myapp_engine::DocId,
    page: usize,
    fraction: f64,
}

/// `text` as a passage is compared: letters and digits alone, so line breaks, hyphens and quotation marks don't matter.
fn compared(text: &str) -> Vec<char> {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The glyphs of `page` that `words` are, the first time they come.
fn found_on(page: &myapp_render::PageText, words: &[char]) -> Option<Range<usize>> {
    if words.is_empty() {
        return None;
    }
    page.find_with(|chars| {
        let kept: Vec<(usize, char)> =
            chars.iter().enumerate().filter(|(_, c)| c.is_alphanumeric()).flat_map(|(i, c)| c.to_lowercase().map(move |l| (i, l))).collect();
        let hit = kept.windows(words.len()).find(|w| w.iter().zip(words).all(|((_, a), b)| a == b));
        hit.and_then(|w| Some(w.first()?.0..w.last()?.0 + 1)).into_iter().collect()
    })
    .into_iter()
    .next()
}

impl MyAppApp {
    /// Cites the selected words in the book's note: a block with the passage, the book, the page and the link back, at the
    /// note's caret or at its end. The Notes panel opens on it.
    pub(crate) fn cite_selection(&mut self) -> Result<(), String> {
        let (index, id) = self.active_ids().ok_or("Open a document and select text to quote.")?;
        let view = self.views.get(index).ok_or("Open a document and select text to quote.")?;
        let selected = view
            .selected_text()
            .filter(|t| !t.trim().is_empty())
            .ok_or_else(|| tl!("Select text on the page to quote it in the note.").to_owned())?;
        let place = view.selected_place().unwrap_or(Place { page: view.current(), words: None });
        let doc = self.session.get(id).ok_or("Open a document and select text to quote.")?;
        let label = doc.info.pages.get(place.page).map(|p| p.label.clone()).unwrap_or_default();
        let path = doc.path.as_deref().map(|p| PathBuf::from(crate::persist::last_view::absolute(p)));
        let title = Path::new(&doc.display_name()).with_extension("").to_string_lossy().into_owned();
        let book = self.active_book().ok_or("Open a document and select text to quote.")?;
        if !crate::side_panels::panel_shows(self, crate::RightPanel::Notes) {
            self.choose_right_panel(Some(crate::RightPanel::Notes));
        }
        if self.notes.open.as_ref().map(|o| o.book.as_str()) != Some(book.as_str()) {
            self.open_note(Some(book.clone()));
        }
        self.notes.pending_quote = Some(super::Waiting { book, title, label, path, place, selected });
        Ok(())
    }

    /// Puts a waiting citation in the note once the note is read.
    pub(super) fn place_waiting_quote(&mut self, now: f64) {
        let Some(waiting) = self.notes.pending_quote.take() else { return };
        match self.notes.open.as_mut() {
            Some(open) if open.book == waiting.book && open.ready() => {
                let file = waiting.path.as_deref().map(|book| file_link(open.file.as_deref(), book)).unwrap_or_default();
                let block = block(&waiting.title, &waiting.label, &file, waiting.place, &waiting.selected);
                let caret = open.caret;
                let edit = placed(&open.text, caret, &block);
                open.apply(edit, now);
                self.notes.reading = false;
            }
            // Still being read, or failed to read (its problem shows): the quote waits while the note is that book's.
            Some(open) if open.book == waiting.book && open.problem.is_none() => self.notes.pending_quote = Some(waiting),
            _ => {}
        }
    }

    /// The Quote tool: once a selection drawn with it is finished, it is cited, and the tool is ready for the next.
    pub(crate) fn cite_tool_pass(&mut self, ctx: &egui::Context) {
        if self.quick_tool != crate::QuickTool::Cite || ctx.input(|i| i.pointer.any_down()) {
            return;
        }
        let Some(view) = self.active.and_then(|i| self.views.get(i)) else { return };
        if view.session.text.selection.is_none() || view.selected_text().is_none_or(|t| t.trim().is_empty()) {
            return;
        }
        if self.execute(ctx, "notes.quote")
            && let Some(view) = self.active.and_then(|i| self.views.get_mut(i))
        {
            view.session.clear_selection();
        }
    }

    /// Goes to the words of a citation: `words` are the passage as the note has it. A book that is closed is opened first.
    pub(crate) fn go_to_citation(&mut self, target: Target, words: String, now: f64) {
        let note = self.notes.open.as_ref();
        let own = note.map(|o| PathBuf::from(&o.book)).filter(|p| p.is_absolute());
        let book = target.file.as_deref().and_then(|file| {
            let path = match file.strip_prefix("file://") {
                Some(rest) if cfg!(windows) => PathBuf::from(rest.trim_start_matches('/')),
                Some(rest) => PathBuf::from(rest),
                None => note.and_then(|o| o.file.as_deref()).and_then(Path::parent).map(|dir| dir.join(file))?,
            };
            path.canonicalize().ok()
        });
        // A book that moved since: the note is its own book's.
        let book = book.or(own);
        self.notes.jump = Some(Jump { book, place: target.place, words, since: now, opened: false, shown: false, searching: false });
    }

    /// Moves a jump on: opens its book, shows the page, and selects the words once the page's text is read.
    pub(crate) fn jump_pass(&mut self, ctx: &egui::Context) {
        let Some(mut jump) = self.notes.jump.take() else { return };
        let now = ctx.input(|i| i.time);
        let showing = self.jump_view(&jump);
        let Some(index) = showing else {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(book) = jump.book.clone() {
                if !std::mem::replace(&mut jump.opened, true) {
                    if !book.is_file() {
                        self.notify_fmt("The cited book is no longer at {file}.", &[("file", &book.to_string_lossy())]);
                        return;
                    }
                    self.open_recent(&book.to_string_lossy());
                }
                if now - jump.since < PATIENCE_SECS {
                    self.notes.jump = Some(jump);
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
            }
            return;
        };
        self.active = Some(index);
        let Some(view) = self.views.get_mut(index) else { return };
        if !std::mem::replace(&mut jump.shown, true) {
            let (page, fraction) = view.reading_place();
            self.notes.left = Some(Left { doc: view.id, page, fraction });
            view.organize = false;
            view.go_to_page(jump.place.page);
        }
        let Some((from, last_page, to)) = jump.place.words else { return };
        let words = compared(&jump.words);
        let pages = view.page_count();
        let page = jump.place.page.min(pages.saturating_sub(1));
        // Text only comes for pages a selection or a search asks for: the jump asks for its own.
        view.session.wanted_text = if jump.searching { (0..pages).collect() } else { (page..=last_page.min(pages.saturating_sub(1))).collect() };
        let unread = view.session.wanted_text.iter().any(|p| !view.session.texts.contains_key(p) && !view.session.text_failed.contains(p));
        if !jump.searching && !unread {
            view.select_words(page, from, last_page, to);
            let same = words.is_empty() || view.selected_text().is_some_and(|t| compared(&t) == words);
            if same && view.center_selection() {
                view.session.wanted_text.clear();
                return;
            }
            view.session.clear_selection();
            jump.searching = true;
        } else if jump.searching {
            // The nearest page to the link's that has the words.
            let mut near: Vec<usize> = (0..pages).filter(|p| view.session.texts.contains_key(p)).collect();
            near.sort_by_key(|p| p.abs_diff(page));
            let hit = near.into_iter().find_map(|p| Some((p, found_on(view.session.texts.get(&p)?, &words)?)));
            if let Some((p, range)) = hit {
                view.session.wanted_text.clear();
                view.go_to_page(p);
                view.select_words(p, range.start, p, range.end.saturating_sub(1));
                view.center_selection();
                return;
            }
            if !unread {
                view.session.wanted_text.clear();
                self.notify_tr("The cited words are no longer in the book. This is the page they were on.");
                return;
            }
        }
        if now - jump.since < PATIENCE_SECS {
            self.notes.jump = Some(jump);
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        } else if let Some(view) = self.views.get_mut(index) {
            view.session.wanted_text.clear();
            self.notify_tr("The cited words were not found in time. This is the page they are on.");
        }
    }

    /// The tab a jump leads to, when it is open.
    fn jump_view(&self, jump: &Jump) -> Option<usize> {
        let Some(book) = &jump.book else { return self.active };
        let same = |path: &str| {
            let path = Path::new(path);
            path == book.as_path() || path.canonicalize().is_ok_and(|p| Some(p) == book.canonicalize().ok())
        };
        self.views.iter().position(|v| self.session.get(v.id).and_then(|d| d.path.as_deref()).is_some_and(same))
    }

    /// Back to where the person was reading before the last citation they followed.
    pub(crate) fn back_from_citation(&mut self) {
        let Some(left) = self.notes.left.take() else { return };
        self.notes.jump = None;
        if let Some(index) = self.views.iter().position(|v| v.id == left.doc) {
            self.active = Some(index);
            let view = &mut self.views[index];
            view.session.clear_selection();
            view.go_to_page(left.page);
            view.view.go_to_fraction(left.page, left.fraction);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_leads_back_to_its_words_from_anywhere() {
        for words in [None, Some((120, 41, 260)), Some((120, 42, 8))] {
            let place = Place { page: 41, words };
            let link = format!("{}{}", file_link(Some(Path::new("/books/_Notes/A/x.md")), Path::new("/books/A/One (2nd) #1.pdf")), fragment(place));
            assert!(link.starts_with("../../A/One") && !link.contains([' ', '(', ')']), "{link}");
            let read = target(&link).unwrap();
            assert_eq!(read, Target { file: Some("../../A/One (2nd) #1.pdf".into()), place });
        }
        assert_eq!(target("#page=3"), Some(Target { file: None, place: Place { page: 2, words: None } }), "a link of an earlier version");
        for no in ["#page=0", "#page=x", "note.md#page=2", "https://a.b/", ""] {
            assert_eq!(target(no), None, "{no}");
        }
        assert!(target("a.pdf#page=9&at=5-2&to=3").is_some_and(|t| t.place.words.is_none()), "an end before the start is no passage");
    }

    #[test]
    fn a_citation_keeps_the_books_words_whatever_they_hold() {
        let words_in = "The *star* costs $5,\nwhile well-\nbeing [1] is_free.\n\nNew == thought";
        let block = block("A_Book", "iv", "b.pdf", Place { page: 3, words: Some((1, 3, 9)) }, words_in);
        assert!(block.starts_with("> [!quote] [A\\_Book, p. iv](b.pdf#page=4&at=1-9)\n"), "{block}");
        assert_eq!(words(&block), "The *star* costs $5, while wellbeing [1] is_free.\nNew == thought");
        assert_eq!(first_target(&block).unwrap().place.page, 3);
        assert_eq!(super::super::blocks::parts(block.trim_end()).len(), 1, "one block, which moves as one");
    }

    #[test]
    fn a_citation_goes_after_the_block_at_the_caret_and_leaves_room_to_write() {
        let edit = placed("one\ntwo\nthree", Some(5), "> q\n");
        assert_eq!(edit.text, "one\ntwo\n\n> q\n\n\n\nthree");
        assert_eq!(&edit.text[..edit.caret], "one\ntwo\n\n> q\n\n");
        assert_eq!(placed("", None, "> q").text, "> q\n\n");
        assert_eq!(placed("a\n\n", Some(2), "> q").text, "a\n\n> q\n\n", "on the empty line it was asked for");
    }
}
