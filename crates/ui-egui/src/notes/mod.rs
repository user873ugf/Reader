//! Notes: a page of the person's own notes for each book, written in the Notes side panel beside the page and kept as
//! a plain Markdown file.
//!
//! A book's note lives next to the library: `<library>/_Notes/<section>/<book>.md` for a book in the library folder,
//! else in the app's notes folder. An index in the notes folder remembers each note by the book's path and by a
//! fingerprint of its file, so a book renamed or moved keeps its note. The PDF is never changed.
//!
//! Notes are read and written on background jobs; a change is written a moment after typing stops, when another book
//! takes the panel, and when the app closes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use craft::host::queue::{JobQueue, Priority};

use crate::MyAppApp;

pub mod markdown;
#[cfg(not(target_arch = "wasm32"))]
pub mod panel;

/// Seconds after the last change a note is written.
const SAVE_AFTER_SECS: f64 = 1.0;
/// The largest note read or kept; a bigger file is not opened (so a stray huge file can't stall the panel).
pub const MAX_NOTE_BYTES: usize = 8 << 20;
/// The bytes of a book read from its start and from its end for its fingerprint.
const PRINT_BYTES: u64 = 64 * 1024;
/// The largest picture a note's "Insert picture…" copies.
pub const MAX_PICTURE_BYTES: u64 = 40 << 20;

/// How the notes editor shows text: Settings › Notes.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct NotesStyle {
    /// The text size, points.
    pub size: f32,
    /// The line height as a multiple of the size.
    pub spacing: f32,
    /// The widest a line of text grows, points; the panel's width when narrower.
    pub width: f32,
    /// A typewriter (monospace) face in place of the interface's.
    pub mono: bool,
}

impl Default for NotesStyle {
    fn default() -> Self {
        Self { size: 15.0, spacing: 1.35, width: 720.0, mono: false }
    }
}

impl NotesStyle {
    pub const SIZES: std::ops::RangeInclusive<f32> = 10.0..=28.0;
    pub const SPACINGS: std::ops::RangeInclusive<f32> = 1.0..=2.2;
    pub const WIDTHS: std::ops::RangeInclusive<f32> = 280.0..=1600.0;

    /// The style with every value in its range (settings are untrusted).
    pub fn clamped(self) -> Self {
        let fit = |v: f32, r: std::ops::RangeInclusive<f32>, d: f32| if v.is_finite() { v.clamp(*r.start(), *r.end()) } else { d };
        let d = Self::default();
        Self {
            size: fit(self.size, Self::SIZES, d.size),
            spacing: fit(self.spacing, Self::SPACINGS, d.spacing),
            width: fit(self.width, Self::WIDTHS, d.width),
            mono: self.mono,
        }
    }
}

/// The note of the book the panel shows.
#[derive(Clone, Debug)]
pub struct OpenNote {
    /// The book's file.
    pub book: String,
    /// The note's file, once found; `None` while it is being looked for.
    pub file: Option<PathBuf>,
    /// The book's fingerprint, once read.
    print: Option<u64>,
    pub text: String,
    /// The text as last written (or read).
    saved: String,
    /// When (egui time) the text last changed, while it differs from `saved`.
    changed_at: Option<f64>,
    /// The note couldn't be read or written: why.
    pub problem: Option<String>,
}

impl OpenNote {
    /// The note is read and shown.
    pub fn ready(&self) -> bool {
        self.file.is_some()
    }

    /// The note has changes not written yet.
    pub fn unsaved(&self) -> bool {
        self.ready() && self.text != self.saved
    }
}

/// What finding a book's note brought back.
pub(crate) struct Found {
    book: String,
    file: Result<PathBuf, String>,
    print: Option<u64>,
    text: String,
}

/// What writing a note brought back: the note, the text written, and the problem if it failed.
pub(crate) type Written = (PathBuf, String, Option<String>);

/// The notes: where they are kept, how they show, and the open one.
pub struct Notes {
    /// The app's notes folder: the index, and the notes of books outside the library. `None` keeps notes of books
    /// outside the library nowhere (they can't be written) — tests and the web.
    pub dir: Option<PathBuf>,
    pub style: NotesStyle,
    /// The reading view (formatting shown, marks hidden) in place of the editor.
    pub reading: bool,
    pub open: Option<OpenNote>,
    pub(crate) find_jobs: JobQueue<(), Found>,
    pub(crate) save_jobs: JobQueue<(), Written>,
}

impl Notes {
    pub(crate) fn new(find_jobs: JobQueue<(), Found>, save_jobs: JobQueue<(), Written>) -> Self {
        Self { dir: None, style: NotesStyle::default(), reading: false, open: None, find_jobs, save_jobs }
    }
}

/// The app's notes folder, beside its other data.
pub fn default_dir() -> Option<PathBuf> {
    if let Some(root) = crate::settings::nightly_profile_root() {
        return Some(root.join("notes"));
    }
    if let Some(dir) = crate::settings::portable_dir() {
        return Some(dir.join("Notes"));
    }
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/MyApp/Notes"))
    } else if cfg!(windows) {
        env("APPDATA").or_else(|| env("LOCALAPPDATA")).map(|d| d.join("MyApp").join("Notes"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("myapp/notes"))
    }
}

/// The name of the notes folder inside the library folder.
pub const LIBRARY_NOTES: &str = "_Notes";

/// A fingerprint of the file at `path`: its size and its first and last bytes, so renaming or moving it keeps it.
pub fn fingerprint(path: &Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut head = vec![0; usize::try_from(PRINT_BYTES.min(size)).ok()?];
    file.read_exact(&mut head).ok()?;
    let mut tail = Vec::new();
    if size > PRINT_BYTES {
        let from = size - PRINT_BYTES.min(size - PRINT_BYTES);
        file.seek(SeekFrom::Start(from)).ok()?;
        file.take(PRINT_BYTES).read_to_end(&mut tail).ok()?;
    }
    Some(crate::library::scan::stable_hash(&[&size.to_le_bytes(), &head, &tail]))
}

/// A file name made safe: no separators or characters Windows refuses, not empty, not too long.
fn safe_name(name: &str) -> String {
    let cleaned: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    let cleaned = cleaned.trim().trim_end_matches('.').chars().take(120).collect::<String>();
    if cleaned.is_empty() { "Note".to_owned() } else { cleaned }
}

/// Where the note of `book` goes when it has none yet: beside the library for a book in it, else in `dir`.
pub fn default_file(book: &Path, library: Option<&Path>, dir: Option<&Path>) -> Option<PathBuf> {
    let stem = safe_name(&book.file_stem()?.to_string_lossy());
    if let Some(root) = library
        && let Ok(rel) = book.strip_prefix(root)
    {
        let mut out = root.join(LIBRARY_NOTES);
        if let Some(parent) = rel.parent() {
            out.push(parent);
        }
        return Some(out.join(format!("{stem}.md")));
    }
    dir.map(|d| d.join(format!("{stem}.md")))
}

/// The notes folder's index: each note by its book's path and by its book's fingerprint.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Index {
    by_path: HashMap<String, PathBuf>,
    by_print: HashMap<String, PathBuf>,
}

impl Index {
    fn read(dir: Option<&Path>) -> Self {
        dir.and_then(|d| std::fs::read_to_string(d.join("index.json")).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn write(&self, dir: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        write_atomic(&dir.join("index.json"), text.as_bytes())
    }
}

/// Writes `bytes` to `file` through a temporary file beside it, so a crash never leaves half a note.
fn write_atomic(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = file.with_extension("md.part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

/// Finds and reads the note of `book`.
fn find(book: &str, library: Option<&Path>, dir: Option<&Path>) -> Found {
    let path = Path::new(book);
    let print = fingerprint(path);
    let index = Index::read(dir);
    let known = index
        .by_path
        .get(book)
        .filter(|f| f.is_file())
        .or_else(|| print.and_then(|p| index.by_print.get(&format!("{p:016x}"))).filter(|f| f.is_file()))
        .cloned();
    let Some(file) = known.or_else(|| default_file(path, library, dir)) else {
        return Found {
            book: book.to_owned(),
            file: Err(tl!("Notes need a notes folder, which this computer doesn't have.").to_owned()),
            print,
            text: String::new(),
        };
    };
    let text = match std::fs::metadata(&file) {
        Ok(meta) if meta.len() > MAX_NOTE_BYTES as u64 => {
            return Found { book: book.to_owned(), file: Err(tl!("This note is too large to open here.").to_owned()), print, text: String::new() };
        }
        Ok(_) => match std::fs::read(&file) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).replace("\r\n", "\n"),
            Err(error) => return Found { book: book.to_owned(), file: Err(error.to_string()), print, text: String::new() },
        },
        Err(_) => String::new(),
    };
    Found { book: book.to_owned(), file: Ok(file), print, text }
}

/// Writes `text` to `file` and records it in the index under `book` and `print`. An empty note never written before
/// makes no file.
fn write(file: &Path, text: &str, book: &str, print: Option<u64>, dir: Option<&Path>) -> Option<String> {
    if text.trim().is_empty() && !file.exists() {
        return None;
    }
    if let Err(error) = write_atomic(file, text.as_bytes()) {
        return Some(error.to_string());
    }
    if let Some(dir) = dir {
        let mut index = Index::read(Some(dir));
        index.by_path.insert(book.to_owned(), file.to_owned());
        if let Some(p) = print {
            index.by_print.insert(format!("{p:016x}"), file.to_owned());
        }
        if let Err(error) = index.write(dir) {
            return Some(error.to_string());
        }
    }
    None
}

impl MyAppApp {
    /// The file of the active document, absolute; `None` for a document without one.
    pub(crate) fn active_book(&self) -> Option<String> {
        let (_, id) = self.active_ids()?;
        let path = self.session.get(id)?.path.clone()?;
        Some(crate::persist::last_view::absolute(&path))
    }

    /// Each frame: brings in finished reads and writes, writes a note a moment after typing stops, and, while the
    /// Notes panel shows, opens the active book's note.
    pub(crate) fn notes_tick(&mut self, now: f64) {
        while let Some(done) = self.notes.find_jobs.try_recv() {
            let found = done.result;
            if let Some(open) = self.notes.open.as_mut().filter(|o| o.book == found.book && o.file.is_none()) {
                open.print = found.print;
                match found.file {
                    Ok(file) => {
                        open.file = Some(file);
                        open.text.clone_from(&found.text);
                        open.saved = found.text;
                        open.problem = None;
                    }
                    Err(problem) => open.problem = Some(problem),
                }
            }
        }
        while let Some(done) = self.notes.save_jobs.try_recv() {
            let (file, text, problem) = done.result;
            if let Some(open) = self.notes.open.as_mut().filter(|o| o.file.as_deref() == Some(file.as_path())) {
                if problem.is_none() {
                    open.saved = text;
                }
                open.problem = problem;
            } else if let Some(problem) = problem {
                self.notify(problem);
            }
        }
        if let Some(open) = &self.notes.open
            && open.unsaved()
            && open.changed_at.is_none_or(|at| now < at || now - at >= SAVE_AFTER_SECS)
        {
            self.save_note();
        }
        if self.right() == Some(crate::RightPanel::Notes) {
            let book = self.active_book();
            if book.as_deref() != self.notes.open.as_ref().map(|o| o.book.as_str()) {
                self.open_note(book);
            }
        }
    }

    /// Shows the note of `book` (`None`: no note), writing the open one first.
    pub(crate) fn open_note(&mut self, book: Option<String>) {
        self.save_note();
        let Some(book) = book else {
            self.notes.open = None;
            return;
        };
        self.notes.open = Some(OpenNote {
            book: book.clone(),
            file: None,
            print: None,
            text: String::new(),
            saved: String::new(),
            changed_at: None,
            problem: None,
        });
        let library = self.library.root.clone().map(PathBuf::from);
        let dir = self.notes.dir.clone();
        self.notes.find_jobs.submit((), Priority::VISIBLE, move |_| find(&book, library.as_deref(), dir.as_deref()));
    }

    /// Writes the open note if it changed (on a job).
    pub(crate) fn save_note(&mut self) {
        let Some(open) = self.notes.open.as_mut().filter(|o| o.unsaved()) else { return };
        let Some(file) = open.file.clone() else { return };
        open.changed_at = None;
        // Written as far as this side knows; a failure puts the problem back.
        let text = open.text.clone();
        open.saved.clone_from(&text);
        let (book, print, dir) = (open.book.clone(), open.print, self.notes.dir.clone());
        self.notes.save_jobs.submit((), Priority::VISIBLE, move |_| {
            let problem = write(&file, &text, &book, print, dir.as_deref());
            (file, text, problem)
        });
    }

    /// Writes the open note now, on this thread: the app is closing.
    pub(crate) fn flush_note(&mut self) {
        let Some(open) = self.notes.open.as_mut().filter(|o| o.unsaved()) else { return };
        let Some(file) = open.file.clone() else { return };
        if write(&file, &open.text, &open.book, open.print, self.notes.dir.as_deref()).is_none() {
            open.saved.clone_from(&open.text);
        }
    }

    /// The open note's text changed (typed, or a toolbar edit) at egui time `now`.
    pub(crate) fn note_changed(&mut self, now: f64) {
        if let Some(open) = self.notes.open.as_mut() {
            if open.text.len() > MAX_NOTE_BYTES {
                let cut = markdown::byte_of(&open.text, open.text[..MAX_NOTE_BYTES].chars().count());
                open.text.truncate(cut);
            }
            open.changed_at = Some(now);
        }
    }

    /// `ui.state`'s `notes`.
    pub fn notes_state(&self) -> serde_json::Value {
        let open = self.notes.open.as_ref();
        serde_json::json!({
            "book": open.map(|o| o.book.clone()),
            "file": open.and_then(|o| o.file.as_ref()).map(|f| f.to_string_lossy().into_owned()),
            "text": open.filter(|o| o.ready()).map(|o| o.text.clone()),
            "saved": open.is_some_and(|o| o.ready() && !o.unsaved()),
            "problem": open.and_then(|o| o.problem.clone()),
            "reading": self.notes.reading,
            "style": self.notes.style,
        })
    }

    /// `ui.set`'s notes keys: `note_text` (the whole note), `note_block` (a "/" block put at the end), `note_reading`
    /// (true or false), `note_size`, `note_spacing`, `note_width` and `note_mono`.
    pub(crate) fn set_notes_option(&mut self, key: &str, value: &str, now: f64) -> Result<(), String> {
        let number = |v: &str| v.parse::<f32>().ok().filter(|n| n.is_finite()).ok_or(format!("{key} must be a number"));
        let flag = |v: &str| v.parse::<bool>().map_err(|_| format!("{key} must be true or false"));
        let in_range = |n: f32, r: std::ops::RangeInclusive<f32>| {
            if r.contains(&n) { Ok(n) } else { Err(format!("{key} must be {} to {}", r.start(), r.end())) }
        };
        match key {
            "note_text" | "note_block" => {
                let open = self.notes.open.as_mut().filter(|o| o.ready()).ok_or("note_text: open a book and the Notes panel first")?;
                if key == "note_text" {
                    if value.len() > MAX_NOTE_BYTES {
                        return Err("note_text is too long".into());
                    }
                    open.text = value.to_owned();
                } else {
                    let block = markdown::Block::parse(value).ok_or(
                        "note_block must be one of heading1, heading2, heading3, bullets, numbers, tasks, quote, callout, code, table, divider",
                    )?;
                    let end = open.text.chars().count();
                    open.text = markdown::insert_block(&open.text, end, None, block).text;
                }
                self.note_changed(now);
            }
            "note_reading" => self.notes.reading = flag(value)?,
            "note_size" => self.notes.style.size = in_range(number(value)?, NotesStyle::SIZES)?,
            "note_spacing" => self.notes.style.spacing = in_range(number(value)?, NotesStyle::SPACINGS)?,
            "note_width" => self.notes.style.width = in_range(number(value)?, NotesStyle::WIDTHS)?,
            "note_mono" => self.notes.style.mono = flag(value)?,
            _ => return Err(format!("unknown option {key}")),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_in_the_library_keeps_its_note_beside_the_library() {
        let root = Path::new("/books");
        let file = default_file(Path::new("/books/Philosophy/Greek/Ethics.pdf"), Some(root), Some(Path::new("/data/notes")));
        assert_eq!(file.as_deref(), Some(Path::new("/books/_Notes/Philosophy/Greek/Ethics.md")));
        let file = default_file(Path::new("/elsewhere/a:b.pdf"), Some(root), Some(Path::new("/data/notes")));
        assert_eq!(file.as_deref(), Some(Path::new("/data/notes/a_b.md")));
        assert_eq!(default_file(Path::new("/elsewhere/x.pdf"), None, None), None);
    }

    #[test]
    fn a_moved_book_finds_its_note_by_its_fingerprint() {
        let base = std::env::temp_dir().join(format!("myapp-notes-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("notes");
        std::fs::create_dir_all(&base).unwrap();
        let book = base.join("first.pdf");
        std::fs::write(&book, b"%PDF-1.7 some book").unwrap();
        let found = find(&book.to_string_lossy(), None, Some(&dir));
        let file = found.file.unwrap();
        assert!(write(&file, "# My note", &book.to_string_lossy(), found.print, Some(&dir)).is_none());
        let moved = base.join("renamed.pdf");
        std::fs::rename(&book, &moved).unwrap();
        let again = find(&moved.to_string_lossy(), None, Some(&dir));
        assert_eq!(again.text, "# My note");
        let _ = std::fs::remove_dir_all(&base);
    }
}
