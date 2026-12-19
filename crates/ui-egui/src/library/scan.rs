//! Reading the library folder: its subfolders as sections and the PDFs in them as books, and each book's title,
//! author and page count. Everything here only reads; nothing in the library folder is ever changed.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Folders below the library folder that are read: deeper ones are left out, so a link loop or a huge tree can't
/// stall the scan.
pub const MAX_DEPTH: usize = 8;
/// Directory entries read in all, so a huge library can't stall the scan.
pub const MAX_ENTRIES: usize = 100_000;
/// Books listed in all.
pub const MAX_BOOKS: usize = 20_000;

/// A folder of the library: the library folder itself (`rel` empty) or one below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Its path below the library folder, with `/` between the parts; empty for the library folder.
    pub rel: String,
    /// Its own name.
    pub name: String,
    /// How deep it is: 1 for a folder right inside the library folder.
    pub depth: usize,
    /// The books in it and in the folders below it.
    pub books: usize,
}

/// A PDF of the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    /// Who it is: its path, size and time of change together, so a changed file is read again.
    pub key: u64,
    pub path: String,
    /// The section it is in (`Section::rel`).
    pub section: String,
    pub file_name: String,
    pub size: u64,
    /// When the file last changed, in seconds since 1970.
    pub modified: Option<u64>,
}

/// What a scan of the library folder found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shelf {
    pub root: String,
    /// The sections in the order they are listed: each folder followed by the folders inside it, by name.
    /// Folders without a book in them or below them are left out. The library folder is not one of them.
    pub sections: Vec<Section>,
    /// The books, in no order.
    pub books: Vec<Book>,
    /// The library folder could not be read.
    pub unavailable: bool,
    /// The scan stopped at one of its limits; some books are not listed.
    pub cut: bool,
}

/// A stable 64-bit hash (FNV-1a), for keys that are written to disk.
pub fn stable_hash(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.iter().chain(&[0xff]) {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// The key of the book at `path` with `size` and `modified`.
pub fn book_key(path: &str, size: u64, modified: Option<u64>) -> u64 {
    stable_hash(&[path.as_bytes(), &size.to_le_bytes(), &modified.unwrap_or(0).to_le_bytes()])
}

fn seconds(time: SystemTime) -> Option<u64> {
    time.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Reads the library folder `root`: its PDFs and those of the folders below it (hidden ones left out).
pub fn scan(root: &str) -> Shelf {
    let mut shelf = Shelf { root: root.to_owned(), ..Shelf::default() };
    if std::fs::read_dir(root).is_err() {
        shelf.unavailable = true;
        return shelf;
    }
    let mut entries = 0usize;
    // Depth first, each folder's own books before its subfolders, so sections come out in tree order.
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(PathBuf::from(root), String::new(), 0)];
    let mut found: Vec<Section> = Vec::new();
    while let Some((dir, rel, depth)) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        let mut folders = Vec::new();
        for entry in read.flatten() {
            entries += 1;
            if entries > MAX_ENTRIES || shelf.books.len() >= MAX_BOOKS {
                shelf.cut = true;
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            // Follows links, like opening a file does; a link loop ends at MAX_DEPTH.
            let Ok(meta) = std::fs::metadata(&path) else { continue };
            if meta.is_dir() {
                if depth < MAX_DEPTH {
                    folders.push((name, path));
                } else {
                    shelf.cut = true;
                }
            } else if meta.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
                let path_text = path.to_string_lossy().into_owned();
                let modified = meta.modified().ok().and_then(seconds);
                shelf.books.push(Book {
                    key: book_key(&path_text, meta.len(), modified),
                    path: path_text,
                    section: rel.clone(),
                    file_name: name,
                    size: meta.len(),
                    modified,
                });
            }
        }
        if depth > 0 {
            let name = Path::new(&rel).file_name().map_or_else(|| rel.clone(), |n| n.to_string_lossy().into_owned());
            found.push(Section { rel: rel.clone(), name, depth, books: 0 });
        }
        // Pushed in reverse so the stack hands them back by name.
        folders.sort_by(|a, b| natural_cmp(&b.0, &a.0));
        for (name, path) in folders {
            let child = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            stack.push((path, child, depth + 1));
        }
    }
    for section in &mut found {
        let prefix = format!("{}/", section.rel);
        section.books = shelf.books.iter().filter(|b| b.section == section.rel || b.section.starts_with(&prefix)).count();
    }
    found.retain(|s| s.books > 0);
    shelf.sections = found;
    shelf
}

/// Compares names as a person sorts them: case-insensitively, with runs of digits by their value ("Part 2" before
/// "Part 10").
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        digits.push(c);
                        it.next();
                    }
                    digits
                };
                let (da, db) = (take(&mut a), take(&mut b));
                let (ta, tb) = (da.trim_start_matches('0'), db.trim_start_matches('0'));
                let order = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// What a book's file says about it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BookMeta {
    /// Its title, from the PDF's own data or else from its file name.
    pub title: String,
    /// Its author, from the PDF's own data or a file name like "Author - Title.pdf"; empty when neither says.
    pub author: String,
    /// Its pages; 0 when the file could not be read (a password, a damaged file).
    pub pages: usize,
    /// Width over height of its first page, for its cover; 0 when unknown.
    pub aspect: f32,
}

/// The longest title or author kept.
const MAX_META_CHARS: usize = 200;

/// `text` made fit to show: control characters out, spaces joined, trimmed and cut to [`MAX_META_CHARS`].
fn tidy(text: &str) -> String {
    let joined = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_META_CHARS).collect()
}

/// Whether `title` from a PDF's data is no title at all: empty, a placeholder, or the name of the file it was made
/// from ("Microsoft Word - report.docx", "untitled", "document1.pdf").
pub fn junk_title(title: &str) -> bool {
    let t = title.trim().to_lowercase();
    let made_from_file = [".doc", ".docx", ".pdf", ".odt", ".rtf", ".txt", ".tex", ".dvi", ".indd", ".qxd", ".ps"].iter().any(|ext| t.ends_with(ext));
    t.chars().filter(|c| c.is_alphanumeric()).count() < 2
        || made_from_file
        || t.starts_with("microsoft word")
        || t.starts_with("microsoft powerpoint")
        || ["untitled", "untitled document", "sem título", "document", "documento", "title", "unknown", "none"].contains(&t.as_str())
}

/// Whether `author` from a PDF's data names nobody.
fn junk_author(author: &str) -> bool {
    let t = author.trim().to_lowercase();
    t.chars().filter(|c| c.is_alphanumeric()).count() < 2
        || ["unknown", "author", "admin", "administrator", "user", "owner", "none"].contains(&t.as_str())
}

/// The title and author a file name gives: "Author - Title.pdf" names both, anything else the title alone, with
/// underscores as spaces.
pub fn from_file_name(file_name: &str) -> (String, String) {
    let stem = Path::new(file_name).file_stem().map_or_else(|| file_name.to_owned(), |s| s.to_string_lossy().into_owned());
    let stem = tidy(&stem.replace('_', " "));
    match stem.split_once(" - ") {
        Some((author, title)) if !author.trim().is_empty() && !title.trim().is_empty() => (tidy(title), tidy(author)),
        _ => (stem, String::new()),
    }
}

/// The title and author to show for a book whose PDF data says `title` and `author` and whose file is `file_name`.
pub fn title_and_author(title: Option<&str>, author: Option<&str>, file_name: &str) -> (String, String) {
    let (name_title, name_author) = from_file_name(file_name);
    let title = title.map(tidy).filter(|t| !junk_title(t)).unwrap_or(name_title);
    let author = author.map(tidy).filter(|a| !junk_author(a)).unwrap_or(name_author);
    (title, author)
}

/// Reads `book`'s title, author and pages from its file. A file that can't be read gets its file name's.
pub fn read_meta(book: &Book) -> BookMeta {
    let read = std::fs::read(&book.path)
        .ok()
        .and_then(|bytes| myapp_engine::guard(|| myapp_render::inspect(std::sync::Arc::new(bytes), None).ok()).ok().flatten());
    match read {
        Some(info) => {
            let (title, author) = title_and_author(info.title.as_deref(), info.author.as_deref(), &book.file_name);
            let aspect = info.pages.first().map_or(0.0, |p| if p.height > 0.0 { p.width / p.height } else { 0.0 });
            BookMeta { title, author, pages: info.pages.len(), aspect: if aspect.is_finite() { aspect } else { 0.0 } }
        }
        None => {
            let (title, author) = from_file_name(&book.file_name);
            BookMeta { title, author, pages: 0, aspect: 0.0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_fall_back_to_the_file_name_when_the_pdf_has_none() {
        assert_eq!(title_and_author(Some("Microsoft Word - doc1.docx"), None, "Plato - The Republic.pdf"), ("The Republic".into(), "Plato".into()));
        assert_eq!(title_and_author(Some("  Ética a Nicômaco "), Some("Aristóteles"), "x.pdf"), ("Ética a Nicômaco".into(), "Aristóteles".into()));
        assert_eq!(title_and_author(None, Some("unknown"), "rust_in_action.pdf"), ("rust in action".into(), String::new()));
        assert_eq!(title_and_author(Some("untitled"), Some("Admin"), "Dune.pdf"), ("Dune".into(), String::new()));
    }

    #[test]
    fn names_sort_as_people_sort_them() {
        let mut names = vec!["Part 10", "part 2", "Part 1", "Appendix"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["Appendix", "Part 1", "part 2", "Part 10"]);
    }

    #[test]
    fn a_scan_lists_sections_in_tree_order_with_their_books() {
        let root = std::env::temp_dir().join(format!("myapp-library-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (dir, file) in
            [("Philosophy", "a.pdf"), ("Philosophy/Greek", "b.pdf"), ("Novels", "c.PDF"), ("Empty", "notes.txt"), (".hidden", "d.pdf"), ("", "e.pdf")]
        {
            let dir = root.join(dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(file), b"%PDF-1.4").unwrap();
        }
        let shelf = scan(&root.to_string_lossy());
        let _ = std::fs::remove_dir_all(&root);
        let sections: Vec<(&str, usize, usize)> = shelf.sections.iter().map(|s| (s.rel.as_str(), s.depth, s.books)).collect();
        assert_eq!(sections, [("Novels", 1, 1), ("Philosophy", 1, 2), ("Philosophy/Greek", 2, 1)], "no empty or hidden folders");
        assert_eq!(shelf.books.len(), 4, "the hidden folder's book is left out");
        assert!(shelf.books.iter().any(|b| b.section.is_empty() && b.file_name == "e.pdf"), "books right in the library folder are listed");
    }
}
