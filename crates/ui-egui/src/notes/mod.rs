//! Notes: a page of the person's own notes for each book, written in the Notes side panel beside the page and kept as
//! a plain Markdown file.
//!
//! A book's note lives next to the library: `<library>/_Notes/<section>/<book>.md` for a book in the library folder,
//! else in the app's notes folder, wherever the book is (another disk, a network share, a cloud drive's folder). An
//! index in the notes folder remembers each note by the book's path and by a fingerprint of its file, so a book renamed
//! or moved keeps its note. A document with no file on this computer (opened from bytes, not yet saved) gets a note by
//! the fingerprint of its contents, and keeps it once saved. The PDF is never changed.
//!
//! Notes are read and written on background jobs; a change is written a moment after typing stops, when another book
//! takes the panel, and when the app closes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use craft::host::queue::{JobQueue, Priority};

use crate::MyAppApp;

pub mod blocks;
pub mod cite;
pub mod cite_look;
pub mod code;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod editor;
#[cfg(not(target_arch = "wasm32"))]
pub mod embeds;
#[cfg(not(target_arch = "wasm32"))]
mod equation;
pub mod export;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod find;
pub mod frame;
#[cfg(not(target_arch = "wasm32"))]
mod language;
pub mod markdown;
#[cfg(not(target_arch = "wasm32"))]
mod page;
#[cfg(not(target_arch = "wasm32"))]
pub mod panel;
#[cfg(not(target_arch = "wasm32"))]
mod pick;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod print;
#[cfg(not(target_arch = "wasm32"))]
mod sheets;
#[cfg(not(target_arch = "wasm32"))]
mod size;
pub mod style;

pub use style::NotesStyle;

/// Seconds after the last change a note is written.
const SAVE_AFTER_SECS: f64 = 1.0;
/// The largest note read or kept; a bigger file is not opened (so a stray huge file can't stall the panel).
pub const MAX_NOTE_BYTES: usize = 8 << 20;
/// The bytes of a book read from its start and from its end for its fingerprint.
const PRINT_BYTES: u64 = 64 * 1024;
/// The largest picture a note's "Insert picture…" copies.
pub const MAX_PICTURE_BYTES: u64 = 40 << 20;

/// The note of the book the panel shows.
#[derive(Clone, Debug)]
pub struct OpenNote {
    /// The book: its file, or `doc:<id>` for a document with none ([`book_key`]).
    pub book: String,
    /// The open document the note is for.
    doc: Option<myapp_engine::DocId>,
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
    /// Where the caret was last (char offset), once the person put it in the note: a citation goes there.
    pub(crate) caret: Option<usize>,
    /// A selection (anchor, caret) the editor takes in its next pass.
    pub(crate) select: Option<(usize, usize)>,
}

impl OpenNote {
    /// Takes `edit` as the note's text and selection at egui time `now`.
    pub(crate) fn apply(&mut self, edit: markdown::Edited, now: f64) {
        self.text = edit.text;
        self.caret = Some(edit.caret);
        self.select = Some((edit.anchor, edit.caret));
        self.changed_at = Some(now);
    }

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

/// A citation waiting for its note.
pub(crate) struct Waiting {
    /// The book ([`book_key`]).
    pub book: String,
    pub title: String,
    /// The first page's label.
    pub label: String,
    /// The book's file; `None` for a document with none.
    pub path: Option<PathBuf>,
    pub place: cite::Place,
    pub selected: String,
}

/// The notes: where they are kept, how they show, and the open one.
pub struct Notes {
    /// The app's notes folder: the index, and the notes of books outside the library. `None` keeps notes of books
    /// outside the library nowhere (they can't be written) — tests and the web.
    pub dir: Option<PathBuf>,
    /// The folder the person chose for new notes; the usual one when `None`.
    pub(crate) folder: Option<PathBuf>,
    pub style: NotesStyle,
    /// The reading view (formatting shown, marks hidden) in place of the editor.
    pub reading: bool,
    pub open: Option<OpenNote>,
    /// What is typed in the title, until it is taken as the note's name.
    pub(crate) title: Option<String>,
    /// A new name for the note, waiting for the note to be written.
    pub(crate) rename_to: Option<String>,
    /// A citation waiting for its book's note to be read.
    pub(crate) pending_quote: Option<Waiting>,
    /// The citation being gone to.
    pub(crate) jump: Option<cite::Jump>,
    /// Where the person was reading before the last citation they followed.
    pub(crate) left: Option<cite::Left>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) editor: editor::State,
    /// The search in the note, while its bar is open.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) search: Option<find::NoteFind>,
    /// The pass the panel was last drawn in while the note was what the person last pressed.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) used: Option<u64>,
    /// The videos and pages that play in the note.
    #[cfg(not(target_arch = "wasm32"))]
    pub embeds: embeds::Embeds,
    /// Export takes the quoted passages along (as quotes with their page).
    pub export_citations: bool,
    /// How large the note shows beside its usual size.
    pub zoom: f32,
    /// The colour of blocks chosen in the margin and of selected words; the theme's own when none.
    pub selection: Option<[u8; 3]>,
    /// The looks the person saved.
    pub templates: Vec<style::NoteTemplate>,
    /// The fonts the window draws with, which the exported pages are laid out with too.
    pub(crate) fonts: Option<egui::epaint::text::FontDefinitions>,
    pub(crate) find_jobs: JobQueue<(), Found>,
    pub(crate) save_jobs: JobQueue<(), Written>,
}

impl Notes {
    /// The zooms a note shows at.
    pub const ZOOMS: std::ops::RangeInclusive<f32> = 0.5..=3.0;

    pub(crate) fn new(find_jobs: JobQueue<(), Found>, save_jobs: JobQueue<(), Written>) -> Self {
        Self {
            dir: None,
            folder: None,
            style: NotesStyle::default(),
            reading: false,
            title: None,
            rename_to: None,
            open: None,
            pending_quote: None,
            jump: None,
            left: None,
            #[cfg(not(target_arch = "wasm32"))]
            editor: editor::State::default(),
            #[cfg(not(target_arch = "wasm32"))]
            search: None,
            #[cfg(not(target_arch = "wasm32"))]
            used: None,
            #[cfg(not(target_arch = "wasm32"))]
            embeds: embeds::Embeds::default(),
            export_citations: true,
            zoom: 1.0,
            selection: None,
            templates: Vec::new(),
            fonts: None,
            find_jobs,
            save_jobs,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Notes {
    /// Makes the note larger or smaller: Ctrl (Command on a Mac) with +, - and 0 while the note has the keys, or with the
    /// wheel over it.
    pub(crate) fn zoom_from(&mut self, ui: &egui::Ui) {
        use egui::{Key, Modifiers};
        let ctx = ui.ctx();
        if ctx.memory(|m| m.focused()).is_some_and(panel::has_keys) {
            let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
            if pressed(Key::Plus) || pressed(Key::Equals) {
                self.step_zoom(true);
            }
            if pressed(Key::Minus) {
                self.step_zoom(false);
            }
            if pressed(Key::Num0) {
                self.zoom = 1.0;
            }
        }
        if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
            let by = ctx.input(|i| i.zoom_delta());
            if by != 1.0 {
                self.zoom = (self.zoom * by).clamp(*Self::ZOOMS.start(), *Self::ZOOMS.end());
            }
        }
    }

    /// Whether the keys mean the note rather than the book: the note has them, or was what the person last pressed.
    pub(crate) fn has_keys(&self, ctx: &egui::Context) -> bool {
        let shown = self.used.is_some_and(|pass| ctx.cumulative_pass_nr().saturating_sub(pass) <= 2);
        self.open.as_ref().is_some_and(OpenNote::ready) && (shown || ctx.memory(|m| m.focused()).is_some_and(panel::has_keys))
    }

    /// Opens the note's find bar, or gives it the keys.
    pub(crate) fn open_find(&mut self) {
        self.search.get_or_insert_default().open();
    }

    fn step_zoom(&mut self, larger: bool) {
        // In tenths, as the zoom of a web page goes.
        let tenths = (self.zoom * 10.0).round() + if larger { 1.0 } else { -1.0 };
        self.zoom = (tenths / 10.0).clamp(*Self::ZOOMS.start(), *Self::ZOOMS.end());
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
    fingerprint_file(path)
}

/// [`fingerprint`] of a file's bytes held in memory: the same value the file gives.
pub fn fingerprint_bytes(bytes: &[u8]) -> u64 {
    let size = bytes.len() as u64;
    let head = &bytes[..usize::try_from(PRINT_BYTES.min(size)).unwrap_or(bytes.len()).min(bytes.len())];
    let tail: &[u8] = if size > PRINT_BYTES {
        let take = usize::try_from(PRINT_BYTES.min(size - PRINT_BYTES)).unwrap_or(0);
        &bytes[bytes.len() - take..]
    } else {
        &[]
    };
    crate::library::scan::stable_hash(&[&size.to_le_bytes(), head, tail])
}

fn fingerprint_file(path: &Path) -> Option<u64> {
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

/// The book a document is: its file's absolute path, or `doc:<id>` for a document with no file.
pub fn book_key(path: Option<&str>, doc: myapp_engine::DocId) -> String {
    match path {
        Some(path) => crate::persist::last_view::absolute(path),
        None => format!("doc:{}", doc.0),
    }
}

/// The book whose note is wanted: its key ([`book_key`]), its file if it has one, its name, and, for one with no
/// file, its bytes (for the fingerprint).
pub(crate) struct Wanted {
    pub book: String,
    pub path: Option<PathBuf>,
    pub name: String,
    pub bytes: Option<std::sync::Arc<Vec<u8>>>,
}

/// A name for a new note in the notes folder: `<stem>.md`, or `<stem> (2).md` and on when another book's note has it.
fn free_name(dir: &Path, stem: &str, index: &Index) -> PathBuf {
    let taken = |f: &Path| f.exists() || index.by_path.values().chain(index.by_print.values()).any(|known| known == f);
    let first = dir.join(format!("{stem}.md"));
    if !taken(&first) {
        return first;
    }
    (2..1000).map(|n| dir.join(format!("{stem} ({n}).md"))).find(|f| !taken(f)).unwrap_or(first)
}

/// The folder the note of `path` goes to in the folder the person chose for notes: its section's, for a book in the library.
fn chosen_folder(chosen: &Path, path: Option<&Path>, library: Option<&Path>) -> PathBuf {
    let section = path.zip(library).and_then(|(path, root)| path.strip_prefix(root).ok()?.parent());
    section.map_or_else(|| chosen.to_owned(), |section| chosen.join(section))
}

/// Finds and reads the note of `wanted`. A note that is nowhere yet goes to the folder `chosen`, when the person chose one.
fn find(wanted: &Wanted, library: Option<&Path>, dir: Option<&Path>, chosen: Option<&Path>) -> Found {
    let book = wanted.book.as_str();
    let print = match &wanted.path {
        Some(path) => fingerprint(path),
        None => wanted.bytes.as_deref().map(|b| fingerprint_bytes(b)),
    };
    let index = Index::read(dir);
    let known = wanted
        .path
        .as_ref()
        .and_then(|_| index.by_path.get(book))
        .filter(|f| f.is_file())
        .or_else(|| print.and_then(|p| index.by_print.get(&format!("{p:016x}"))).filter(|f| f.is_file()))
        .cloned();
    let fresh = || {
        let in_library = wanted.path.as_deref().and_then(|path| library.filter(|root| path.starts_with(root)).and(default_file(path, library, dir)));
        let stem = Path::new(&wanted.name).file_stem().map(|s| safe_name(&s.to_string_lossy())).unwrap_or_else(|| safe_name(""));
        if let Some(chosen) = chosen {
            // A note written before the folder was chosen stays where it is.
            let earlier = in_library.filter(|file| file.is_file());
            return earlier.or_else(|| Some(free_name(&chosen_folder(chosen, wanted.path.as_deref(), library), &stem, &index)));
        }
        in_library.or_else(|| dir.map(|dir| free_name(dir, &stem, &index)))
    };
    let Some(file) = known.or_else(fresh) else {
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
    remember(file, book, print, dir)
}

/// Records in the index of `dir` that the note of `book` is `file`.
fn remember(file: &Path, book: &str, print: Option<u64>, dir: Option<&Path>) -> Option<String> {
    // A document with no file is remembered by its fingerprint alone: its `doc:` key lasts one session.
    let by_path = !book.starts_with("doc:");
    if let Some(dir) = dir {
        let mut index = Index::read(Some(dir));
        if by_path {
            index.by_path.insert(book.to_owned(), file.to_owned());
        }
        if let Some(p) = print {
            index.by_print.insert(format!("{p:016x}"), file.to_owned());
        }
        if let Err(error) = index.write(dir) {
            return Some(error.to_string());
        }
    }
    None
}

/// Gives the note of `open` the name `name`: its file is `<name>.md` in the folder it is in. A note not written yet is
/// written, so its name stays. Another file is never replaced.
fn rename(open: &OpenNote, name: &str, dir: Option<&Path>) -> Result<PathBuf, String> {
    let file = open.file.as_deref().ok_or_else(|| tl!("Opening the note…").to_owned())?;
    let stem = safe_name(name);
    let to = file.with_file_name(format!("{stem}.md"));
    if to == file {
        return Ok(to);
    }
    let mut index = Index::read(dir);
    // On a disk that takes capitals and small letters for the same, the note itself stands at its new name.
    let itself = to.to_string_lossy().to_lowercase() == file.to_string_lossy().to_lowercase();
    if !itself && (to.exists() || index.by_path.values().chain(index.by_print.values()).any(|known| *known == to)) {
        return Err(crate::i18n::fmt(tl!("There is already a note called {name}."), &[("name", &stem)]));
    }
    if file.exists() {
        std::fs::rename(file, &to).map_err(|e| e.to_string())?;
    } else {
        write_atomic(&to, open.text.as_bytes()).map_err(|e| e.to_string())?;
    }
    for known in index.by_path.values_mut().chain(index.by_print.values_mut()).filter(|known| known.as_path() == file) {
        known.clone_from(&to);
    }
    if let Some(dir) = dir {
        index.write(dir).map_err(|e| e.to_string())?;
    }
    remember(&to, &open.book, open.print, dir).map_or(Ok(to), Err)
}

/// The book at `old` is at `new` now: the index of `dir` finds its note there. A note kept without an entry, where the
/// old name puts it, gets one.
fn index_moved(old: &Path, new: &Path, library: Option<&Path>, dir: &Path) -> std::io::Result<()> {
    let mut index = Index::read(Some(dir));
    let key = |path: &Path| path.to_string_lossy().into_owned();
    let note = index.by_path.remove(&key(old)).or_else(|| default_file(old, library, None)).filter(|f| f.is_file());
    let Some(note) = note else { return Ok(()) };
    if let Some(print) = fingerprint(new) {
        index.by_print.insert(format!("{print:016x}"), note.clone());
    }
    index.by_path.insert(key(new), note);
    index.write(dir)
}

impl MyAppApp {
    /// The book whose file was `old` is `new` now (absolute paths): its note stays its note.
    pub(crate) fn note_book_moved(&mut self, old: &str, new: &str) {
        if let Some(open) = self.notes.open.as_mut().filter(|o| o.book == old) {
            open.book = new.to_owned();
        }
        let library = self.library.root.clone().map(PathBuf::from);
        if let Some(dir) = &self.notes.dir
            && let Err(e) = index_moved(Path::new(old), Path::new(new), library.as_deref(), dir)
        {
            self.notify_error(e);
        }
    }

    /// The active document's book key ([`book_key`]); `None` with no document open.
    pub(crate) fn active_book(&self) -> Option<String> {
        let (_, id) = self.active_ids()?;
        Some(book_key(self.session.get(id)?.path.as_deref(), id))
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
                        // A new note is written beside its book, half of the window each.
                        if !file.exists() {
                            self.columns.halve_notes();
                        }
                        open.file = Some(file);
                        open.text.clone_from(&found.text);
                        open.saved = found.text;
                        open.problem = None;
                    }
                    Err(problem) => open.problem = Some(problem),
                }
            }
        }
        self.place_waiting_quote(now);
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
        self.rename_note_when_written();
        if let Some(open) = &self.notes.open
            && open.unsaved()
            && open.changed_at.is_none_or(|at| now < at || now - at >= SAVE_AFTER_SECS)
        {
            self.save_note();
        }
        if crate::side_panels::panel_shows(self, crate::RightPanel::Notes) {
            let book = self.active_book();
            let doc = self.active_ids().map(|(_, id)| id);
            let open = self.notes.open.as_mut();
            if book.as_deref() != open.as_ref().map(|o| o.book.as_str()) {
                match open {
                    // The same document saved to a file keeps its note, now remembered by the file too.
                    Some(open) if open.doc.is_some() && open.doc == doc && open.book.starts_with("doc:") && open.ready() => {
                        if let Some(book) = book {
                            open.book = book;
                            open.saved.clear();
                            open.changed_at = None;
                        }
                    }
                    _ => self.open_note(book),
                }
            }
        }
    }

    /// Asks for the open note to be called `name`, its file too.
    pub(crate) fn rename_note(&mut self, name: &str) {
        self.save_note();
        self.notes.rename_to = Some(name.to_owned());
    }

    /// Renames the note once no writing of it is under way, which would bring its old file back.
    fn rename_note_when_written(&mut self) {
        if self.notes.rename_to.is_none() || self.notes.save_jobs.counts() != craft::host::queue::QueueCounts::default() {
            return;
        }
        let (Some(name), Some(open)) = (self.notes.rename_to.take(), self.notes.open.as_mut().filter(|o| o.ready())) else { return };
        match rename(open, &name, self.notes.dir.as_deref()) {
            Ok(file) => {
                #[cfg(not(target_arch = "wasm32"))]
                self.notes.editor.renamed(&file);
                open.file = Some(file);
                open.problem = None;
            }
            Err(problem) => open.problem = Some(problem),
        }
    }

    /// Shows the note of `book` (`None`: no note), writing the open one first.
    pub(crate) fn open_note(&mut self, book: Option<String>) {
        self.save_note();
        self.notes.title = None;
        self.notes.rename_to = None;
        let Some(book) = book else {
            self.notes.open = None;
            return;
        };
        let doc = self.active_ids().map(|(_, id)| id).filter(|_| self.active_book().as_deref() == Some(book.as_str()));
        let document = doc.and_then(|id| self.session.get(id));
        let wanted = Wanted {
            book: book.clone(),
            path: document.and_then(|d| d.path.as_deref()).map(|p| PathBuf::from(crate::persist::last_view::absolute(p))),
            name: document.map_or_else(|| book.clone(), |d| d.name.clone()),
            bytes: document.filter(|d| d.path.is_none()).map(|d| d.saved_bytes()),
        };
        let wanted = if document.is_none() && !book.starts_with("doc:") {
            Wanted { path: Some(PathBuf::from(&book)), name: book.clone(), ..wanted }
        } else {
            wanted
        };
        self.notes.open = Some(OpenNote {
            book: book.clone(),
            doc,
            file: None,
            print: None,
            text: String::new(),
            saved: String::new(),
            changed_at: None,
            problem: None,
            caret: None,
            select: None,
        });
        let library = self.library.root.clone().map(PathBuf::from);
        let (dir, chosen) = (self.notes.dir.clone(), self.notes.folder.clone());
        self.notes.find_jobs.submit((), Priority::VISIBLE, move |_| find(&wanted, library.as_deref(), dir.as_deref(), chosen.as_deref()));
    }

    /// The folder new notes go to from now on, `None` for the usual one. Notes already written stay where they are.
    pub(crate) fn set_notes_folder(&mut self, folder: Option<PathBuf>) -> Result<(), String> {
        if folder.as_deref().is_some_and(|f| !f.is_absolute() || !f.is_dir()) {
            return Err(tl!("The notes folder must be a folder that exists.").to_owned());
        }
        self.notes.folder = folder;
        // A note not written yet has no file to keep: it is looked for again.
        if self.notes.open.as_ref().is_some_and(|open| open.text.is_empty() && open.file.as_deref().is_none_or(|f| !f.exists())) {
            self.notes.open = None;
        }
        Ok(())
    }

    /// Asks for the folder new notes go to, an Obsidian vault or a folder in it say.
    pub(crate) fn choose_notes_folder(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.pick_first(craft::host::PickRequest::folder("notes-folder").title(tl!("Choose the notes folder").to_string()), None, |app, _, dir| {
            if let Err(problem) = app.set_notes_folder(Some(dir.to_path_buf())) {
                app.notify(problem);
            }
        });
        #[cfg(target_arch = "wasm32")]
        self.notify_tr("The notes folder needs the desktop app");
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

    /// Writes the open note to `path` as `format`: Markdown, a web page, Word or PDF, with or without its citations
    /// ([`Notes::export_citations`]).
    pub(crate) fn export_note(&mut self, path: &Path, format: export::Format) -> Result<(), String> {
        let open = self.notes.open.as_ref().filter(|o| o.ready()).ok_or("Open the Notes panel on a book's note first.")?;
        let text = export::prepared(&open.text, self.notes.export_citations);
        let title = open.file.as_deref().and_then(Path::file_stem).map_or_else(|| tl!("Note").to_owned(), |s| s.to_string_lossy().into_owned());
        let folder = open.file.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let bytes = match format {
            export::Format::Markdown => text.into_bytes(),
            export::Format::Html => export::html(&text, &title, folder.as_deref()).into_bytes(),
            export::Format::Word => {
                let bytes = myapp_engine::note_docx(&export::for_word(&text), &title);
                if bytes.is_empty() {
                    return Err(tl!("The note could not be written as a Word document.").to_owned());
                }
                bytes
            }
            #[cfg(not(target_arch = "wasm32"))]
            export::Format::Pdf => {
                let asked = self.note_to_print(&open.text, &title).ok_or("Open the Notes panel on a book's note first.")?;
                print::pdf(&asked)?.to_vec()
            }
            #[cfg(target_arch = "wasm32")]
            export::Format::Pdf => self.session.create_note_pdf(&title, &export::plain(&text)).map_err(|e| e.to_string())?.to_vec(),
        };
        write_atomic(path, &bytes).map_err(|e| e.to_string())
    }

    /// The note `text` as it is laid out on pages; none before the panel has shown it, which reads the fonts.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn note_to_print(&self, text: &str, title: &str) -> Option<print::Asked> {
        Some(print::Asked {
            text: text.to_owned(),
            title: title.to_owned(),
            style: self.notes.style,
            file: self.notes.open.as_ref().and_then(|o| o.file.clone()),
            page: self.page_inks(),
            citations: self.notes.export_citations,
            fonts: self.notes.fonts.clone()?,
        })
    }

    /// The colours of the active book's pages, when a theme gives them some.
    pub(crate) fn page_inks(&self) -> Option<cite_look::PageInks> {
        let (paper, words, heading) = crate::dialogs::paper_preview::inks(&self.active_look()?);
        Some([paper, words, heading])
    }

    /// Keeps the fonts `ctx` draws with, taken again when it has others.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn keep_note_fonts(&mut self, ctx: &egui::Context) {
        ctx.fonts(|fonts| {
            let now = fonts.definitions();
            if self
                .notes
                .fonts
                .as_ref()
                .is_none_or(|kept| kept.families.len() != now.families.len() || !kept.font_data.keys().eq(now.font_data.keys()))
            {
                self.notes.fonts = Some(now.clone());
            }
        });
    }

    /// Where each sheet starts in the note (chars), for one divided into sheets.
    fn note_pages(&self) -> Vec<usize> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(open) = self.notes.open.as_ref() {
            return self.notes.editor.breaks.iter().map(|at| markdown::char_of(&open.text, open.text.floor_char_boundary(*at))).collect();
        }
        Vec::new()
    }

    /// What is looked for in the note, how often it is there and which one is current (from 1).
    fn note_find(&self) -> serde_json::Value {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(find) = &self.notes.search {
            let current = find.matches.current().map(|n| n + 1);
            return serde_json::json!({ "query": find.query, "matches": find.matches.len(), "current": current });
        }
        serde_json::Value::Null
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
            "folder": self.notes.folder,
            "reading": self.notes.reading,
            "blocks": open.filter(|o| o.ready()).map(|o| blocks::parts(&o.text).len()),
            "going_to_citation": self.notes.jump.is_some(),
            "can_go_back": self.notes.left.is_some(),
            "export_citations": self.notes.export_citations,
            "quote_waiting": self.notes.pending_quote.is_some(),
            "style": self.notes.style,
            "zoom": self.notes.zoom,
            "selection": self.notes.selection,
            "templates": style::templates(&self.notes.templates).map(|t| t.name).collect::<Vec<_>>(),
            "pages": self.note_pages(),
            "find": self.note_find(),
        })
    }

    /// `ui.set`'s notes keys: `note_text` (the whole note), `note_block` (a "/" block put at the end), `note_align` (a block's
    /// number, from 1, and left, center, right or justify: `3 center`), `note_frame` (a block's number and its size in points,
    /// `3 480x300`, `3 480` or `3 own`), `note_code_language` (`3 rust`, `3 auto`), `note_new_page` (after the block of that
    /// number, in a note divided into pages), `note_find` (looks for words in the note; none shuts the bar), `note_reading`
    /// (true or false), `note_follow` (goes to the words of the note's nth citation), `note_size`, `note_spacing`, `note_width`, `note_margin` (the share of the panel free at each side), `note_cite_look` and `note_cite_colours` (how
    /// citations look), `note_title` (the note's name, and its file's), `note_folder` (where new notes go), `note_font` (a family installed on this computer), `note_mono`, `note_quote` (the selected text, quoted),
    /// `note_zoom`, `note_selection` (the colour of what is chosen), `note_style` (any part of the look, as JSON), `note_template`
    /// (takes one by its name), `note_save_template` and `note_delete_template`,
    /// `note_citations` (export takes citations along) and `note_export` (a file path ending in .md, .html, .docx or
    /// .pdf).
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
                    open.caret = None;
                } else {
                    let block = markdown::Block::parse(value).ok_or(
                        "note_block must be one of text, heading1, heading2, heading3, bullets, numbers, tasks, quote, callout, toggle, code, table, divider, page_break, formula, inline_formula, picture, picture_link, video, youtube, embed, html",
                    )?;
                    if block == markdown::Block::PageBreak && !self.notes.style.breaks {
                        return Err("note_block: the note runs on; divide it into pages first (note_style {\"breaks\": true})".into());
                    }
                    let end = open.text.chars().count();
                    open.text = markdown::insert_block(&open.text, end, None, block).text;
                }
                self.note_changed(now);
            }
            "note_align" | "note_frame" | "note_code_language" | "note_new_page" => {
                let style = self.notes.style;
                let open = self.notes.open.as_mut().filter(|o| o.ready()).ok_or(format!("{key}: open a book and the Notes panel first"))?;
                open.text = block_changed(&open.text, key, value, &style)?;
                self.note_changed(now);
            }
            // The words looked for in the note; none shuts the find bar.
            #[cfg(not(target_arch = "wasm32"))]
            "note_find" => {
                if value.is_empty() {
                    self.notes.search = None;
                } else {
                    let text = self
                        .notes
                        .open
                        .as_ref()
                        .filter(|o| o.ready())
                        .map(|o| o.text.clone())
                        .ok_or("note_find: open a book and the Notes panel first")?;
                    let find = self.notes.search.get_or_insert_default();
                    find.ask(value);
                    find.refresh(&text, None);
                }
            }
            // The folder new notes go to; empty for the usual one.
            "note_folder" => self.set_notes_folder((!value.is_empty()).then(|| PathBuf::from(value)))?,
            "note_reading" => self.notes.reading = flag(value)?,
            "note_quote" => self.cite_selection()?,
            "note_follow" => {
                let nth = value.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).ok_or("note_follow must be a citation's number, from 1")?;
                let text = self.notes.open.as_ref().filter(|o| o.ready()).map(|o| o.text.clone()).ok_or("note_follow: open the Notes panel first")?;
                let cited = blocks::parts(&text).into_iter().filter_map(|p| Some((cite::first_target(&text[p.range.clone()])?, p.range))).nth(nth);
                let (target, range) = cited.ok_or("note_follow: the note has no such citation")?;
                self.go_to_citation(target, cite::words(&text[range]), now);
            }
            "note_citations" => self.notes.export_citations = flag(value)?,
            "note_export" => {
                let path = PathBuf::from(value);
                let format = export::Format::of(&path).ok_or("note_export: the file must end in .md, .html, .docx or .pdf")?;
                self.export_note(&path, format)?;
            }
            "note_size" => self.notes.style.size = in_range(number(value)?, NotesStyle::SIZES)?,
            "note_spacing" => self.notes.style.spacing = in_range(number(value)?, NotesStyle::SPACINGS)?,
            "note_width" => self.notes.style.width = in_range(number(value)?, NotesStyle::WIDTHS)?,
            "note_margin" => self.notes.style.margin = in_range(number(value)?, NotesStyle::MARGINS)?,
            "note_cite_look" => {
                self.notes.style.cite = cite_look::CiteLook::parse(value).ok_or("note_cite_look must be one of card, line, frame, marks, marker")?;
            }
            "note_cite_colours" => {
                self.notes.style.cite_ink = cite_look::CiteInk::parse(value).ok_or("note_cite_colours must be one of theme, accent, page")?;
            }
            "note_title" => {
                self.notes.open.as_ref().filter(|o| o.ready()).ok_or("note_title: open a book and the Notes panel first")?;
                self.rename_note(value);
            }
            "note_font" => self.notes.style.face = crate::typeface::Typeface::named(value),
            "note_zoom" => self.notes.zoom = in_range(number(value)?, Notes::ZOOMS)?,
            // The colour of what is chosen in a note; empty for the theme's.
            "note_selection" => {
                let colour = (!value.is_empty()).then(|| crate::comments::mark_of(value).ok_or("note_selection must be a colour such as #c8a070"));
                self.notes.selection = colour.transpose()?;
            }
            // Any part of the look, as `ui.state.notes.style` lists them.
            "note_style" => {
                let changes = serde_json::from_str(value).map_err(|e| format!("note_style must be a JSON object: {e}"))?;
                self.notes.style = self.notes.style.changed(&changes)?;
            }
            "note_template" => {
                let found = style::templates(&self.notes.templates).find(|t| t.name == value);
                // The size of the words is the toolbar's.
                self.notes.style = found.ok_or("note_template: there is no template of that name")?.style.with_size(self.notes.style.size);
            }
            #[cfg(not(target_arch = "wasm32"))]
            "note_save_template" => self.notes.keep_template(value, self.notes.style)?,
            "note_delete_template" => {
                let before = self.notes.templates.len();
                self.notes.templates.retain(|t| t.name != value);
                if self.notes.templates.len() == before {
                    return Err("note_delete_template: you have no template of that name".into());
                }
            }
            "note_mono" => self.notes.style.mono = flag(value)?,
            _ => return Err(format!("unknown option {key}")),
        }
        Ok(())
    }
}

/// The note `text` with the block `value` begins with the number of changed as `key` says, for [`MyAppApp::set_notes_option`].
fn block_changed(text: &str, key: &str, value: &str, style: &NotesStyle) -> Result<String, String> {
    let (number, asked) = value.trim().split_once(' ').unwrap_or((value.trim(), ""));
    let parts = blocks::parts(text);
    let index = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < parts.len());
    let index = index.ok_or(format!("{key} must begin with a block's number, from 1 to {}", parts.len()))?;
    let (part, only) = (&parts[index], std::collections::BTreeSet::from([index]));
    let refused = || format!("{key}: block {number} takes no such change");
    match key {
        "note_align" => {
            let to = frame::named(asked).ok_or("note_align must end in left, center, right or justify")?;
            if !frame::alignments(&part.kind).contains(&to) {
                return Err(refused());
            }
            frame::align(text, &only, to, style.width).ok_or_else(refused)
        }
        "note_frame" => {
            let (wide, tall) = frame::sides(&part.kind);
            let side = |s: &str, least: f32| {
                s.parse::<f32>().ok().filter(|n| (least..=5000.0).contains(n)).ok_or("note_frame must end in a size such as 480x300 or 480, or own")
            };
            let (width, height) = match asked.split_once('x') {
                _ if asked == "own" => (None, None),
                Some((w, h)) => (Some(side(w, frame::SMALLEST[0])?), Some(side(h, frame::SMALLEST[1])?)),
                None => (Some(side(asked, frame::SMALLEST[0])?), None),
            };
            if !wide || (height.is_some() && !tall) {
                return Err(refused());
            }
            frame::resize(text, &only, width, height).ok_or_else(refused)
        }
        "note_code_language" => {
            let name = match asked {
                "auto" => None,
                said => Some(code::named(said).ok_or("note_code_language: there are no colours for that language")?),
            };
            let new = blocks::in_language(&text[part.range.clone()], name.map(code::written).as_deref()).ok_or_else(refused)?;
            let mut text = text.to_owned();
            text.replace_range(part.range.clone(), &new);
            Ok(text)
        }
        _ if !style.breaks => Err("note_new_page: the note runs on; divide it into pages first (note_style {\"breaks\": true})".into()),
        _ => Ok(blocks::new_page(text, Some(markdown::char_of(text, part.range.end))).text),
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
        let wanted =
            |path: &Path| Wanted { book: path.to_string_lossy().into_owned(), path: Some(path.to_owned()), name: "first.pdf".into(), bytes: None };
        let found = find(&wanted(&book), None, Some(&dir), None);
        let file = found.file.unwrap();
        assert!(write(&file, "# My note", &book.to_string_lossy(), found.print, Some(&dir)).is_none());
        let moved = base.join("renamed.pdf");
        std::fs::rename(&book, &moved).unwrap();
        let again = find(&wanted(&moved), None, Some(&dir), None);
        assert_eq!(again.text, "# My note");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A document with no file on this computer gets a note by its contents, which the same file opened from a disk
    /// finds; two books of one name keep two notes.
    #[test]
    fn a_document_without_a_file_keeps_a_note_by_its_contents() {
        let base = std::env::temp_dir().join(format!("myapp-notes-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("notes");
        std::fs::create_dir_all(base.join("a")).unwrap();
        std::fs::create_dir_all(base.join("b")).unwrap();
        let bytes: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let unsaved = Wanted { book: "doc:7".into(), path: None, name: "Report.pdf".into(), bytes: Some(std::sync::Arc::new(bytes.clone())) };
        let found = find(&unsaved, None, Some(&dir), None);
        let file = found.file.unwrap();
        assert!(write(&file, "from memory", "doc:7", found.print, Some(&dir)).is_none());
        let on_disk = base.join("a").join("Report.pdf");
        std::fs::write(&on_disk, &bytes).unwrap();
        let from_disk = Wanted { book: on_disk.to_string_lossy().into_owned(), path: Some(on_disk.clone()), name: "Report.pdf".into(), bytes: None };
        assert_eq!(find(&from_disk, None, Some(&dir), None).text, "from memory", "the file finds the note by its contents");
        let other = base.join("b").join("Report.pdf");
        std::fs::write(&other, b"%PDF another book").unwrap();
        let other = Wanted { book: other.to_string_lossy().into_owned(), path: Some(other), name: "Report.pdf".into(), bytes: None };
        let second = find(&other, None, Some(&dir), None);
        assert_ne!(second.file.unwrap(), file, "another book of the same name gets its own note");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// In a folder the person chose, a new note goes to its book's section, and a free name keeps a stranger's file of the
    /// same name whole; a note written beside the library before stays the book's.
    #[test]
    fn a_new_note_goes_to_the_folder_chosen_for_notes() {
        let base = std::env::temp_dir().join(format!("myapp-notes-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (library, vault, dir) = (base.join("books"), base.join("vault"), base.join("data"));
        std::fs::create_dir_all(library.join("Science")).unwrap();
        std::fs::create_dir_all(vault.join("Science")).unwrap();
        let book = |name: &str| {
            let path = library.join("Science").join(name);
            std::fs::write(&path, name).unwrap();
            Wanted { book: path.to_string_lossy().into_owned(), path: Some(path), name: name.into(), bytes: None }
        };
        let file = |wanted: &Wanted| find(wanted, Some(&library), Some(&dir), Some(&vault)).file.unwrap();
        assert_eq!(file(&book("Stars.pdf")), vault.join("Science").join("Stars.md"));
        std::fs::write(vault.join("Science").join("Stars.md"), "someone else's").unwrap();
        assert_ne!(file(&book("Stars.pdf")), vault.join("Science").join("Stars.md"));
        let earlier = library.join(LIBRARY_NOTES).join("Science").join("Moons.md");
        std::fs::create_dir_all(earlier.parent().unwrap()).unwrap();
        std::fs::write(&earlier, "written before").unwrap();
        assert_eq!(file(&book("Moons.pdf")), earlier);
        let _ = std::fs::remove_dir_all(&base);
    }
}
