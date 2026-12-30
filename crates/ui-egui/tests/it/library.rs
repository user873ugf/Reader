//! The library on Home: a folder chosen from Home or Settings › Library, its subfolders as sections, its books with
//! titles and authors, search and order, opening a book and its reading progress, and the folder kept in settings.

use std::path::PathBuf;
use std::sync::Arc;

use craft::host::{ManualJobs, Picked, ScriptedFiles};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_ui_egui::MyAppApp;

use crate::support::AppHarness as _;
use crate::support::fixtures::pdf_pages;

/// A library folder under the temp dir, removed when dropped:
/// `Plato - The Republic.pdf` (4 pages) at the top, `Novels/Dune.pdf` and `Novels/Classics/Emma.pdf`.
struct Shelf(PathBuf);

impl Shelf {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("myapp-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Novels/Classics")).unwrap();
        std::fs::write(dir.join("Plato - The Republic.pdf"), pdf_pages(4)).unwrap();
        std::fs::write(dir.join("Novels/Dune.pdf"), pdf_pages(1)).unwrap();
        std::fs::write(dir.join("Novels/Classics/Emma.pdf"), pdf_pages(2)).unwrap();
        std::fs::write(dir.join("Novels/notes.txt"), b"not a book").unwrap();
        Self(dir)
    }

    fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Session {
    h: Harness<'static, MyAppApp>,
    jobs: Arc<ManualJobs>,
}

impl Session {
    /// Runs the waiting jobs (the scan, then the titles, then the index) and shows their result.
    fn settle(&mut self) {
        for _ in 0..4 {
            self.h.run_steps(2);
            self.jobs.run_all();
        }
        self.h.run_steps(2);
    }

    fn library(&self) -> serde_json::Value {
        self.h.state().library_state()
    }

    /// The titles of the books the shelf shows, in its order.
    fn titles(&self) -> Vec<String> {
        self.library()["books"].as_array().unwrap().iter().map(|b| b["title"].as_str().unwrap().to_owned()).collect()
    }
}

fn session(files: ScriptedFiles, setup: impl FnOnce(&mut MyAppApp) + 'static) -> Session {
    let jobs = Arc::new(ManualJobs::new());
    let host_jobs = jobs.clone();
    let files = Arc::new(files);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1200.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::test_app(crate::support::host_with(host_jobs, files));
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(4);
    let mut s = Session { h, jobs };
    s.settle();
    s
}

#[test]
fn choosing_a_library_folder_on_home_shows_its_sections_and_books() {
    let shelf = Shelf::new("choose");
    let picked = Picked::Paths(vec![shelf.0.clone()]);
    let mut s = session(ScriptedFiles::answering([picked]), |_| {});
    assert!(s.h.state().library.root.is_none());
    s.h.get_by_label("Choose library folder…").click();
    s.settle();
    assert_eq!(s.h.state().library.root.as_deref(), Some(shelf.path().as_str()));

    // The sections are the subfolders, in tree order; the text file is no book.
    let sections: Vec<String> = s.library()["sections"].as_array().unwrap().iter().map(|x| x["section"].as_str().unwrap().to_owned()).collect();
    assert_eq!(sections, ["Novels", "Novels/Classics"]);
    s.h.get_by_role_and_label(egui::accesskit::Role::List, "Library sections");
    // "Author - Title.pdf" names both; a plain name is the title.
    let books = s.library()["books"].clone();
    let republic = books.as_array().unwrap().iter().find(|b| b["title"] == "The Republic").expect("the book is on the shelf");
    assert_eq!(republic["author"], "Plato");
    assert_eq!(s.titles(), ["Dune", "Emma", "The Republic"], "every book, by title");
    assert!(s.h.query_by_label_contains("notes.txt").is_none());
    s.h.get_by_label_contains("The Republic, Plato");
}

#[test]
fn a_section_shows_its_books_and_those_of_its_subsections() {
    let shelf = Shelf::new("sections");
    let root = shelf.path();
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&root));
    });
    s.h.get_by_role_and_label(egui::accesskit::Role::List, "Library sections")
        .get_by_role_and_label(egui::accesskit::Role::TreeItem, "Novels")
        .click();
    s.h.run_steps(3);
    assert_eq!(s.h.state().library.section, "Novels");
    assert_eq!(s.titles(), ["Dune", "Emma"]);
    s.h.set_option("library_section", "Novels/Classics").unwrap();
    assert_eq!(s.titles(), ["Emma"]);
    assert!(s.h.set_option("library_section", "Nowhere").is_err(), "an unknown section is refused");
}

#[test]
fn search_and_order_change_what_the_shelf_shows() {
    let shelf = Shelf::new("search");
    let root = shelf.path();
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&root));
    });
    s.h.set_option("library_search", "plato").unwrap();
    assert_eq!(s.titles(), ["The Republic"], "the search looks at authors too");
    s.h.set_option("library_search", "").unwrap();
    s.h.set_option("library_sort", "author").unwrap();
    assert_eq!(s.titles().first().map(String::as_str), Some("The Republic"), "books with an author come before those without");
    assert!(s.h.set_option("library_sort", "colour").is_err());
}

#[test]
fn opening_a_book_from_the_shelf_shows_how_far_it_was_read() {
    let shelf = Shelf::new("open");
    let root = shelf.path();
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&root));
    });
    let unread = s.library()["books"].as_array().unwrap().iter().find(|b| b["title"] == "The Republic").unwrap()["progress"].clone();
    assert!(unread.is_null(), "a book not opened yet has no progress");
    s.h.get_by_label_contains("The Republic, Plato").click();
    s.settle();
    s.h.get_by_role_and_label(egui::accesskit::Role::Tab, "Plato - The Republic.pdf");
    let read = s.library()["books"].as_array().unwrap().iter().find(|b| b["title"] == "The Republic").unwrap()["progress"].as_f64();
    assert!(read.is_some_and(|p| p > 0.0 && p < 1.0), "the first of four pages is part of the way in: {read:?}");
}

#[test]
fn the_library_folder_survives_a_restart_and_settings_can_stop_using_it() {
    let shelf = Shelf::new("settings");
    let root = shelf.path();
    let set = root.clone();
    let s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&set));
        app.set_option(&egui::Context::default(), "library_sort", "added").unwrap();
    });
    let saved = s.h.state().settings_snapshot();
    let mut s = session(ScriptedFiles::new(), move |app| app.apply_settings(&saved));
    assert_eq!(s.h.state().library.root.as_deref(), Some(root.as_str()));
    assert_eq!(s.library()["sort"], "added");

    s.h.set_option("dialog", "preferences").unwrap();
    s.h.run_steps(3);
    crate::support::settings_tab(&mut s.h, "Library");
    s.h.get_by_label("Stop using this folder").click();
    s.h.run_steps(3);
    assert!(s.h.state().library.root.is_none());
    assert!(shelf.0.join("Plato - The Republic.pdf").exists(), "the library's files are never touched");
}

#[test]
fn a_library_folder_from_settings_must_be_an_absolute_path() {
    let s = session(ScriptedFiles::new(), |app| {
        let mut saved = app.settings_snapshot();
        saved.layout.library_root = Some("relative/books".into());
        app.apply_settings(&saved);
    });
    assert!(s.h.state().library.root.is_none());
}

/// The library's book named `file`.
fn book(s: &Session, file: &str) -> Option<serde_json::Value> {
    s.library()["books"].as_array().unwrap().iter().find(|b| b["path"].as_str().unwrap().ends_with(file)).cloned()
}

#[test]
fn renaming_a_book_renames_its_file_and_title_and_keeps_its_note_and_never_replaces_another() {
    let shelf = Shelf::new("rename");
    let (root, notes) = (shelf.path(), shelf.0.join("app-notes"));
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.notes.dir = Some(notes);
        app.set_library_root(Some(&root));
    });
    let note = shelf.0.join("_Notes/Plato - The Republic.md");
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    std::fs::write(&note, "my note").unwrap();
    let old = book(&s, "The Republic.pdf").unwrap()["path"].as_str().unwrap().to_owned();
    let ask = |name: &str| serde_json::json!({ "book": old, "name": name }).to_string();

    std::fs::write(shelf.0.join("Plato - Taken.pdf"), b"another book").unwrap();
    assert!(s.h.set_option("library_rename", &ask("Taken")).is_err());
    assert_eq!(std::fs::read(shelf.0.join("Plato - Taken.pdf")).unwrap(), b"another book");

    s.h.set_option("library_rename", &ask("Politeia: a new title")).unwrap();
    s.settle();
    let new = shelf.0.join("Plato - Politeia- a new title.pdf");
    assert!(new.is_file() && !std::path::Path::new(&old).exists());
    let renamed = book(&s, "Politeia- a new title.pdf").expect("the shelf shows the renamed book");
    assert_eq!(renamed["title"], "Politeia: a new title", "the PDF's own title says so too");

    // The note keeps its file, so links to it in Obsidian keep working, and still opens with the book.
    let path = new.to_string_lossy().into_owned();
    s.h.state_mut().open_recent(&path);
    s.settle();
    s.h.set_option("panel", "notes").unwrap();
    s.settle();
    assert_eq!(s.h.state().notes_state()["text"], "my note");
}

#[test]
fn a_book_shows_the_cover_chosen_until_it_is_taken_off_again() {
    let shelf = Shelf::new("cover");
    let (root, covers) = (shelf.path(), shelf.0.join("app-covers"));
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.library.own.dir = Some(covers);
        app.set_library_root(Some(&root));
    });
    let path = book(&s, "Dune.pdf").unwrap()["path"].as_str().unwrap().to_owned();
    let before = std::fs::read(&path).unwrap();
    let picture = shelf.0.join("wide.png");
    let pixels = craft_image_codecs::Image::from_u8(2000, 1000, craft_image_codecs::ChannelLayout::Rgba, vec![200; 2000 * 1000 * 4]).unwrap();
    let png = craft_image_codecs::encode(&pixels, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default()).unwrap();
    std::fs::write(&picture, png).unwrap();

    s.h.set_option("library_cover", &serde_json::json!({ "book": path, "picture": picture }).to_string()).unwrap();
    s.settle();
    assert_eq!(book(&s, "Dune.pdf").unwrap()["own_cover"], true);
    assert_eq!(std::fs::read(&path).unwrap(), before, "the book's file stays as it is");
    std::fs::remove_file(&picture).unwrap();
    assert!(s.h.state().library.own.get(&path).is_some_and(|c| shelf.0.join("app-covers").join(&c.file).is_file()), "the app has its own copy");

    std::fs::write(&picture, b"not a picture").unwrap();
    s.h.set_option("library_cover", &serde_json::json!({ "book": path, "picture": picture }).to_string()).unwrap();
    s.settle();
    assert_eq!(book(&s, "Dune.pdf").unwrap()["own_cover"], true, "a file that is no picture changes nothing");

    s.h.set_option("library_cover", &serde_json::json!({ "book": path }).to_string()).unwrap();
    assert_eq!(book(&s, "Dune.pdf").unwrap()["own_cover"], false);
}

#[test]
fn folding_a_section_hides_its_subfolders_and_the_places_can_be_hidden() {
    let shelf = Shelf::new("fold");
    let root = shelf.path();
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&root));
    });
    let list = |s: &Session, label: &str| {
        s.h.query_by_role_and_label(egui::accesskit::Role::List, "Library sections")
            .is_some_and(|l| l.query_by_role_and_label(egui::accesskit::Role::TreeItem, label).is_some())
    };
    assert!(list(&s, "Classics"));
    s.h.set_option("library_folded", r#"["Novels"]"#).unwrap();
    s.h.run_steps(2);
    assert!(list(&s, "Novels") && !list(&s, "Classics"));
    s.h.get_by_label("Hide the library folders").click();
    s.h.run_steps(3);
    assert!(!list(&s, "Novels"));
    s.h.get_by_label("Show the library folders").click();
    s.h.run_steps(3);
    assert!(list(&s, "Novels"));
}

#[test]
fn every_folder_opens_and_folds_away_at_once() {
    let shelf = Shelf::new("fold-all");
    let root = shelf.path();
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&root));
    });
    let nested = |s: &Session| s.h.query_by_role_and_label(egui::accesskit::Role::TreeItem, "Classics").is_some();
    s.h.get_by_label("Collapse all folders").click();
    s.h.run_steps(3);
    assert!(!nested(&s));
    s.h.get_by_label("Open all folders").click();
    s.h.run_steps(3);
    assert!(nested(&s));
}

#[test]
fn the_column_of_folders_is_dragged_wider_and_keeps_its_width() {
    let shelf = Shelf::new("width");
    let root = shelf.path();
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&root));
    });
    let edge = |s: &Session| s.h.get_by_role_and_label(egui::accesskit::Role::Splitter, "Width of the library folders").rect().center();
    let before = edge(&s);
    let to = before + egui::vec2(70.0, 0.0);
    s.h.hover_at(before);
    s.h.run_steps(1);
    s.h.drag_at(before);
    s.h.run_steps(1);
    s.h.hover_at(to);
    s.h.run_steps(2);
    s.h.drop_at(to);
    s.h.run_steps(3);
    assert!((edge(&s).x - to.x).abs() < 6.0, "the edge follows the pointer: {} for {}", edge(&s).x, to.x);
    let width = s.library()["side_width"].clone();
    let kept = s.h.state().settings_snapshot();
    let again = session(ScriptedFiles::new(), move |app| app.apply_settings(&kept));
    assert_eq!(again.library()["side_width"], width);
}

/// A shelf of many hundred books shows them, from the first one, though their titles come in and reorder them.
#[test]
fn a_shelf_of_many_hundred_books_shows_them() {
    let shelf = Shelf::new("many");
    let book = String::from_utf8(pdf_pages(1)).unwrap();
    let start: usize = book.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
    for i in 0..800 {
        // Named in one order and titled in the other, by an update after the end of the file.
        let info = format!("{book}900 0 obj\n<< /Title (Volume {:03}) >>\nendobj\n", 799 - i);
        let update = format!(
            "xref\n900 1\n{:010} 00000 n \ntrailer\n<< /Size 901 /Root 1 0 R /Info 900 0 R /Prev {start} >>\nstartxref\n{}\n%%EOF\n",
            book.len(),
            info.len()
        );
        std::fs::write(shelf.0.join(format!("Novels/{i:03}.pdf")), info + &update).unwrap();
    }
    let root = shelf.path();
    let mut s = session(ScriptedFiles::new(), move |app| {
        app.set_library_root(Some(&root));
    });
    for _ in 0..100 {
        if s.titles().iter().filter(|t| t.starts_with("Volume")).count() == 800 {
            break;
        }
        s.settle();
    }
    assert!(s.titles().iter().filter(|t| t.starts_with("Volume")).count() == 800, "every title is read");
    let first = s.titles().first().cloned().unwrap();
    s.h.get_by_label_contains(&first);
    assert!(s.h.query_by_label_contains("Volume 799").is_none(), "only the covers in view are built");
}
