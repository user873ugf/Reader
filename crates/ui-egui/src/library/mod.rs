//! The Library: a folder on this computer chosen in Settings › Library, whose subfolders are its sections and whose
//! PDFs are its books, shown on Home as a shelf of covers with their titles, authors and reading progress.
//!
//! The library folder is only read. Covers, titles and authors are kept in the app's own cache folder, and the folder
//! is read again every few seconds while Home shows, so a book copied into it appears by itself.

use std::collections::HashMap;
use std::path::PathBuf;

use craft::host::queue::{JobQueue, Priority};

use crate::MyAppApp;

pub mod covers;
pub mod scan;
#[cfg(not(target_arch = "wasm32"))]
pub mod ui;

pub use scan::{Book, BookMeta, Section, Shelf};

/// While Home shows, the library folder is read again at most this often (seconds).
const RESCAN_SECS: f64 = 10.0;
/// Books whose title and author are read per job.
const META_BATCH: usize = 12;
/// Longest folder path accepted, from the picker, the control channel or settings.
const MAX_PATH_CHARS: usize = 4096;
/// The covers' size range (the size slider's ladder).
const MIN_ZOOM: f64 = 0.6;
const MAX_ZOOM: f64 = 5.0;
/// The longest search kept.
pub const MAX_SEARCH_CHARS: usize = 200;
/// The section key of a pinned folder shown on the shelf: this prefix and the folder.
pub const PINNED_PREFIX: &str = "pinned:";
/// The section key of the recent files. The colon keeps it apart from a subfolder's name, as the prefix above.
pub const RECENT: &str = "recent:";

/// The order of the shelf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Title,
    Author,
    /// Newest file first.
    Added,
    /// Read most recently first; books not read yet after them, by title.
    Read,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Title, Sort::Author, Sort::Added, Sort::Read];

    /// The name settings and the control channel use.
    pub fn id(self) -> &'static str {
        match self {
            Sort::Title => "title",
            Sort::Author => "author",
            Sort::Added => "added",
            Sort::Read => "read",
        }
    }

    pub fn parse(id: &str) -> Option<Sort> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Sort::Title => tl!("Title"),
            Sort::Author => tl!("Author"),
            Sort::Added => tl!("Recently added"),
            Sort::Read => tl!("Recently read"),
        }
    }
}

/// What a scan job brings back: the shelf, and what the cache already knew of its books.
pub(crate) type Scanned = (Shelf, Vec<(u64, BookMeta)>);

/// The library's settings, what was last read of its folder, and the jobs that read it.
pub struct Library {
    /// The library folder; `None` until one is chosen.
    pub root: Option<String>,
    /// The section the shelf shows: empty for every book, [`RECENT`], a section's `rel`, or [`PINNED_PREFIX`] and a pinned
    /// folder.
    pub section: String,
    pub sort: Sort,
    /// The covers' size, as a factor on the card size (`TileZoom::Ladder`).
    pub zoom: f64,
    /// The search over titles, authors and file names; not kept in settings.
    pub search: String,
    /// The cache folder for covers and titles; `None` keeps them in memory only (tests, a run without a data folder).
    pub cache_dir: Option<PathBuf>,
    /// What the last scan of `root` found.
    pub shelf: Option<Shelf>,
    /// Titles, authors and pages, by book key.
    pub meta: HashMap<u64, BookMeta>,
    last_scan: Option<f64>,
    stale: bool,
    meta_busy: bool,
    /// `meta` has entries the cache file doesn't have yet.
    unsaved: bool,
    pub(crate) scan_jobs: JobQueue<(), Scanned>,
    pub(crate) meta_jobs: JobQueue<(), Vec<(u64, BookMeta)>>,
    pub(crate) save_jobs: JobQueue<(), ()>,
}

impl Library {
    pub(crate) fn new(scan_jobs: JobQueue<(), Scanned>, meta_jobs: JobQueue<(), Vec<(u64, BookMeta)>>, save_jobs: JobQueue<(), ()>) -> Self {
        Self {
            root: None,
            section: String::new(),
            sort: Sort::Title,
            zoom: 1.0,
            search: String::new(),
            cache_dir: None,
            shelf: None,
            meta: HashMap::new(),
            last_scan: None,
            stale: false,
            meta_busy: false,
            unsaved: false,
            scan_jobs,
            meta_jobs,
            save_jobs,
        }
    }

    /// Restores the library from settings, which are untrusted: a folder that isn't an absolute path, an unknown order
    /// or a size outside the slider's are ignored. An empty folder is none.
    pub(crate) fn restore(&mut self, root: Option<&str>, section: Option<&str>, sort: Option<&str>, zoom: Option<f64>) {
        if let Some(root) = root {
            self.root = clean_root(root);
            self.shelf = None;
            self.stale = true;
        }
        if let Some(section) = section.filter(|s| s.chars().count() <= MAX_PATH_CHARS + PINNED_PREFIX.len()) {
            // Checked against the sections when the first scan finishes.
            self.section = section.to_owned();
        }
        if let Some(sort) = sort.and_then(Sort::parse) {
            self.sort = sort;
        }
        if let Some(zoom) = zoom.filter(|z| z.is_finite()) {
            self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        }
    }

    /// The covers' folder inside the cache folder.
    pub fn covers_dir(&self) -> Option<PathBuf> {
        self.cache_dir.as_ref().map(|d| d.join("covers"))
    }

    fn index_file(&self) -> Option<PathBuf> {
        self.cache_dir.as_ref().map(|d| d.join("books.json"))
    }

    /// The sections of the last scan.
    pub fn sections(&self) -> &[Section] {
        self.shelf.as_ref().map_or(&[], |s| s.sections.as_slice())
    }

    /// A book's title and author: what its file says, or its file name until that has been read.
    pub fn title_author(&self, book: &Book) -> (String, String) {
        match self.meta.get(&book.key) {
            Some(m) => (m.title.clone(), m.author.clone()),
            None => scan::from_file_name(&book.file_name),
        }
    }
}

/// The cache folder of the library, beside the app's other data: covers and the titles read from the books.
pub fn default_cache_dir() -> Option<PathBuf> {
    if let Some(root) = crate::settings::nightly_profile_root() {
        return Some(root.join("library"));
    }
    if let Some(dir) = crate::settings::portable_dir() {
        return Some(dir.join("Library"));
    }
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Caches/MyApp/Library"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(|d| d.join("MyApp").join("Library"))
    } else {
        env("XDG_CACHE_HOME").or_else(|| env("HOME").map(|h| h.join(".cache"))).map(|d| d.join("myapp/library"))
    }
}

/// `path` as a library folder: trimmed, without a trailing separator, and absolute; `None` if it can't be one.
pub fn clean_root(path: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() || path.chars().count() > MAX_PATH_CHARS || path.contains('\0') {
        return None;
    }
    let trimmed = path.trim_end_matches(['/', '\\']);
    let path = if trimmed.is_empty() || trimmed.ends_with(':') { path } else { trimmed };
    std::path::Path::new(path).is_absolute().then(|| path.to_owned())
}

/// The cache file's books: key (hex) → what was read of it.
fn read_index(file: &std::path::Path) -> HashMap<u64, BookMeta> {
    let Ok(text) = std::fs::read_to_string(file) else { return HashMap::new() };
    let Ok(map) = serde_json::from_str::<HashMap<String, BookMeta>>(&text) else { return HashMap::new() };
    map.into_iter().filter_map(|(k, v)| Some((u64::from_str_radix(&k, 16).ok()?, v))).collect()
}

fn write_index(file: &std::path::Path, meta: &HashMap<u64, BookMeta>) {
    let map: std::collections::BTreeMap<String, &BookMeta> = meta.iter().map(|(k, v)| (format!("{k:016x}"), v)).collect();
    let Ok(text) = serde_json::to_string(&map) else { return };
    if let Some(dir) = file.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let part = file.with_extension("part");
        if std::fs::write(&part, text).is_ok() && std::fs::rename(&part, file).is_err() {
            let _ = std::fs::remove_file(&part);
        }
    }
}

impl MyAppApp {
    /// Uses `folder` as the library folder (`None` stops using one). Returns false, after telling the user, when it
    /// can't be one.
    pub fn set_library_root(&mut self, folder: Option<&str>) -> bool {
        let Some(folder) = folder else {
            self.library.root = None;
            self.library.shelf = None;
            self.library.section.clear();
            return true;
        };
        let Some(folder) = clean_root(folder) else {
            self.notify_tr("Choose a folder on this computer for the library");
            return false;
        };
        if self.library.root.as_deref() != Some(folder.as_str()) {
            self.library.root = Some(folder);
            self.library.shelf = None;
            self.library.section.clear();
            self.library.stale = true;
        }
        true
    }

    /// Settings › Library › Choose folder…: picks the library folder.
    pub fn choose_library_folder(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.pick_first(
            craft::host::PickRequest::folder("library-folder").title(tl!("Choose the library folder").to_string()),
            None,
            |app, _, dir| {
                app.set_library_root(Some(&dir.to_string_lossy()));
            },
        );
        #[cfg(target_arch = "wasm32")]
        self.notify_tr("The library needs the desktop app");
    }

    /// Reads the library folder again when the last read is a few seconds old or the folder changed, and the titles
    /// of books not read yet; called while Home shows. `now` is egui time.
    pub fn refresh_library(&mut self, now: f64) {
        self.poll_library();
        let Some(root) = self.library.root.clone() else {
            // Without a library only a pinned folder has covers.
            if self.library.section.starts_with(PINNED_PREFIX) {
                self.read_missing_titles();
            }
            return;
        };
        let due = self.library.stale || self.library.last_scan.is_none_or(|last| now < last || now - last >= RESCAN_SECS);
        if due {
            self.library.stale = false;
            self.library.last_scan = Some(now);
            let index = self.library.index_file();
            let known = self.library.meta.is_empty();
            self.library.scan_jobs.submit((), Priority::BACKGROUND, move |_| {
                let shelf = myapp_engine::guard(|| scan::scan(&root)).unwrap_or_default();
                // The cache file is read with the first scan only; after that the titles are already here.
                let cached = match (known, index) {
                    (true, Some(file)) => {
                        let mut all = read_index(&file);
                        shelf.books.iter().filter_map(|b| Some((b.key, all.remove(&b.key)?))).collect()
                    }
                    _ => Vec::new(),
                };
                (shelf, cached)
            });
        }
        self.read_missing_titles();
    }

    /// Starts reading the titles of up to [`META_BATCH`] books not read yet: the shelf's, the pinned folder's shown
    /// and the recent files'.
    fn read_missing_titles(&mut self) {
        if self.library.meta_busy {
            return;
        }
        let mut todo: Vec<Book> = self.library_books_to_read();
        todo.retain(|b| !self.library.meta.contains_key(&b.key));
        todo.dedup_by_key(|b| b.key);
        todo.truncate(META_BATCH);
        if todo.is_empty() {
            if self.library.unsaved
                && let Some(file) = self.library.index_file()
            {
                self.library.unsaved = false;
                let meta = self.library.meta.clone();
                self.library.save_jobs.submit((), Priority::BACKGROUND, move |_| write_index(&file, &meta));
            }
            return;
        }
        self.library.meta_busy = true;
        self.library.meta_jobs.submit((), Priority::BACKGROUND, move |_| {
            todo.iter().map(|b| (b.key, myapp_engine::guard(|| scan::read_meta(b)).unwrap_or_else(|_| b.fallback_meta()))).collect()
        });
    }

    /// The books whose titles are worth reading now: the section shown first, then the rest of the library, then
    /// the recent files.
    fn library_books_to_read(&self) -> Vec<Book> {
        let mut books = self.shelf_books();
        if let Some(shelf) = &self.library.shelf {
            books.extend(shelf.books.iter().cloned());
        }
        if self.library.root.is_some() {
            books.extend(self.recent_books());
        }
        books
    }

    /// Takes what finished jobs brought back.
    fn poll_library(&mut self) {
        while let Some(done) = self.library.scan_jobs.try_recv() {
            let (shelf, cached) = done.result;
            // A folder changed while it was being read stays changed.
            if self.library.root.as_deref() == Some(shelf.root.as_str()) {
                self.library.meta.extend(cached);
                // A section that is gone shows every book.
                if !self.library.section.is_empty()
                    && self.library.section != RECENT
                    && !self.library.section.starts_with(PINNED_PREFIX)
                    && !shelf.sections.iter().any(|s| s.rel == self.library.section)
                {
                    self.library.section.clear();
                }
                self.library.shelf = Some(shelf);
            }
        }
        while let Some(done) = self.library.meta_jobs.try_recv() {
            self.library.meta_busy = false;
            if !done.result.is_empty() {
                self.library.unsaved = true;
            }
            self.library.meta.extend(done.result);
        }
        while self.library.save_jobs.try_recv().is_some() {}
    }

    /// The books of the section shown, unsorted and unfiltered.
    pub(crate) fn shelf_books(&self) -> Vec<Book> {
        let section = &self.library.section;
        if section == RECENT {
            return self.recent_books();
        }
        if let Some(folder) = section.strip_prefix(PINNED_PREFIX) {
            let Some(listing) = self.pinned.listing(folder) else { return Vec::new() };
            return listing
                .files
                .iter()
                .map(|f| {
                    let modified = f.modified.and_then(|m| m.duration_since(std::time::SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs());
                    Book {
                        key: scan::book_key(&f.path, f.size, modified),
                        path: f.path.clone(),
                        section: section.clone(),
                        file_name: f.name.clone(),
                        size: f.size,
                        modified,
                    }
                })
                .collect();
        }
        let Some(shelf) = &self.library.shelf else { return Vec::new() };
        let prefix = format!("{section}/");
        shelf.books.iter().filter(|b| section.is_empty() || b.section == *section || b.section.starts_with(&prefix)).cloned().collect()
    }

    /// The recent files as books, newest first.
    pub(crate) fn recent_books(&self) -> Vec<Book> {
        self.recent
            .iter()
            .map(|r| {
                let size = r.size as u64;
                Book {
                    key: scan::book_key(&r.path, size, None),
                    path: r.path.clone(),
                    section: String::new(),
                    file_name: r.name.clone(),
                    size,
                    modified: None,
                }
            })
            .collect()
    }

    /// The page a file was last read at (0-based) and when, as a rank: 0 is the most recent. `None` for a file not
    /// read since the app remembers.
    pub(crate) fn last_read(&self, path: &str) -> Option<(usize, usize)> {
        let absolute = crate::persist::last_view::absolute(path);
        let open = self.views.iter().find_map(|v| {
            let doc_path = self.session.get(v.id)?.path.as_deref()?;
            (doc_path == path || crate::persist::last_view::absolute(doc_path) == absolute).then(|| (v.current(), 0))
        });
        open.or_else(|| self.last_views.iter().position(|l| l.path == absolute || l.path == path).map(|rank| (self.last_views[rank].page, rank + 1)))
    }

    /// How far into `book` the reader got, from 0 to 1; `None` for a book not opened yet or whose pages aren't known.
    pub(crate) fn progress(&self, book: &Book) -> Option<f32> {
        let pages = self.library.meta.get(&book.key).map_or(0, |m| m.pages);
        let (page, _) = self.last_read(&book.path)?;
        (pages > 0).then(|| ((page + 1) as f32 / pages as f32).clamp(0.0, 1.0))
    }

    /// The section's books as the shelf shows them: searched and sorted.
    pub(crate) fn shelf_shown(&self) -> Vec<Book> {
        let needle = self.library.search.trim().to_lowercase();
        let mut books: Vec<(Book, String, String)> = self
            .shelf_books()
            .into_iter()
            .map(|b| {
                let (title, author) = self.library.title_author(&b);
                (b, title, author)
            })
            .filter(|(b, title, author)| {
                needle.is_empty()
                    || title.to_lowercase().contains(&needle)
                    || author.to_lowercase().contains(&needle)
                    || b.file_name.to_lowercase().contains(&needle)
            })
            .collect();
        let by_title = |a: &(Book, String, String), b: &(Book, String, String)| scan::natural_cmp(&a.1, &b.1);
        match self.library.sort {
            Sort::Title => books.sort_by(by_title),
            Sort::Author => books.sort_by(|a, b| {
                // Books without an author go last.
                (a.2.is_empty(), &a.2.to_lowercase()).cmp(&(b.2.is_empty(), &b.2.to_lowercase())).then_with(|| by_title(a, b))
            }),
            Sort::Added => books.sort_by(|a, b| b.0.modified.cmp(&a.0.modified).then_with(|| by_title(a, b))),
            Sort::Read => {
                let rank = |b: &Book| self.last_read(&b.path).map_or(usize::MAX, |(_, rank)| rank);
                books.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then_with(|| by_title(a, b)));
            }
        }
        books.into_iter().map(|(b, ..)| b).collect()
    }

    /// `ui.state`'s `library`.
    pub fn library_state(&self) -> serde_json::Value {
        let shown: Vec<serde_json::Value> = self
            .shelf_shown()
            .iter()
            .map(|b| {
                let (title, author) = self.library.title_author(b);
                serde_json::json!({ "title": title, "author": author, "path": b.path, "progress": self.progress(b) })
            })
            .collect();
        serde_json::json!({
            "root": self.library.root,
            "section": self.library.section,
            "sort": self.library.sort.id(),
            "search": self.library.search,
            "scanned": self.library.shelf.is_some(),
            "unavailable": self.library.shelf.as_ref().is_some_and(|s| s.unavailable),
            "sections": self.library.sections().iter().map(|s| serde_json::json!({ "section": s.rel, "name": s.name, "books": s.books })).collect::<Vec<_>>(),
            "books": shown,
        })
    }

    /// `ui.set`'s library keys: `library_root` (a folder, or empty for none), `library_section`, `library_sort`
    /// (title, author, added or read), `library_search` and `library_zoom`.
    pub(crate) fn set_library_option(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "library_root" if value.trim().is_empty() => {
                self.set_library_root(None);
            }
            "library_root" => {
                let folder = clean_root(value).ok_or("library_root must be an absolute folder path, or empty for none")?;
                if !std::path::Path::new(&folder).is_dir() {
                    return Err(format!("library_root: {folder} is not a folder"));
                }
                self.set_library_root(Some(&folder));
            }
            "library_section" => self.set_library_section(value)?,
            "library_sort" => self.library.sort = Sort::parse(value).ok_or("library_sort must be title, author, added or read")?,
            "library_search" => self.library.search = value.chars().take(MAX_SEARCH_CHARS).collect(),
            "library_zoom" => {
                let zoom: f64 = value.parse().map_err(|_| "library_zoom must be a number")?;
                if !(MIN_ZOOM..=MAX_ZOOM).contains(&zoom) {
                    return Err(format!("library_zoom must be {MIN_ZOOM} to {MAX_ZOOM}"));
                }
                self.library.zoom = zoom;
            }
            _ => return Err(format!("unknown option {key}")),
        }
        Ok(())
    }

    /// What the library page shows: the section chosen, or the recent files while there is no library to show every book of.
    /// A pinned folder that was unpinned counts as nothing chosen.
    pub(crate) fn home_section(&self) -> &str {
        let section = self.library.section.as_str();
        let unpinned = section.strip_prefix(PINNED_PREFIX).is_some_and(|f| !self.pinned.folders.iter().any(|p| p == f));
        match (self.library.root.is_some(), unpinned) {
            (true, true) => "",
            (false, true) => RECENT,
            (false, false) if !section.starts_with(PINNED_PREFIX) => RECENT,
            _ => section,
        }
    }

    /// `ui.set library_section`: a section by its path below the library folder, `recent:`, `pinned:<folder>`, or empty for
    /// all.
    pub(crate) fn set_library_section(&mut self, section: &str) -> Result<(), String> {
        let known = section.is_empty()
            || section == RECENT
            || self.library.sections().iter().any(|s| s.rel == section)
            || section.strip_prefix(PINNED_PREFIX).is_some_and(|f| self.pinned.folders.iter().any(|p| p == f));
        if !known {
            return Err(format!("library_section: {section} is not a section of the library (ui.state lists them)"));
        }
        self.library.section = section.to_owned();
        Ok(())
    }
}

impl scan::Book {
    /// What a book shows when reading its file failed outright.
    pub fn fallback_meta(&self) -> BookMeta {
        let (title, author) = scan::from_file_name(&self.file_name);
        BookMeta { title, author, pages: 0, aspect: 0.0 }
    }
}
