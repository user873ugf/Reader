//! Notes beside a book: the Notes panel opens the active book's note, typing is written to a Markdown file in the
//! library's notes folder a moment later, the note comes back when the book opens again, lists continue on Enter,
//! and Settings › Notes keeps the editor's look.

use std::path::PathBuf;
use std::sync::Arc;

use craft::host::{ManualJobs, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_ui_egui::MyAppApp;

use crate::support::AppHarness as _;
use crate::support::fixtures::pdf_pages;

/// A library folder under the temp dir with `Essays/Plato.pdf`, removed when dropped.
struct Shelf(PathBuf);

impl Shelf {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("myapp-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Essays")).unwrap();
        std::fs::write(dir.join("Essays/Plato.pdf"), pdf_pages(2)).unwrap();
        Self(dir)
    }

    fn book(&self) -> String {
        self.0.join("Essays/Plato.pdf").to_string_lossy().into_owned()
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
    fn settle(&mut self) {
        for _ in 0..4 {
            self.h.run_steps(2);
            self.jobs.run_all();
        }
        self.h.run_steps(2);
    }

    fn notes(&self) -> serde_json::Value {
        self.h.state().notes_state()
    }

    /// Runs frames until the typing pause has passed, then the write.
    fn wait_for_save(&mut self) {
        for _ in 0..12 {
            self.h.run_steps(10);
            self.jobs.run_all();
            if self.notes()["saved"] == true {
                return;
            }
        }
    }
}

/// The app with the shelf as its library and its book open in the Notes panel.
fn session(shelf: &Shelf) -> Session {
    let jobs = Arc::new(ManualJobs::new());
    let host_jobs = jobs.clone();
    let root = shelf.0.to_string_lossy().into_owned();
    let book = shelf.book();
    let h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::support::test_app(crate::support::host_with(host_jobs, Arc::new(ScriptedFiles::new())));
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.set_library_root(Some(&root));
        app.open_path(&book);
        app
    });
    let mut s = Session { h, jobs };
    s.settle();
    s.h.set_option("panel", "notes").unwrap();
    s.settle();
    s
}

#[test]
fn a_note_is_written_beside_the_library_and_comes_back_with_the_book() {
    let shelf = Shelf::new("keep");
    let before = std::fs::read(shelf.book()).unwrap();
    let mut s = session(&shelf);
    assert_eq!(s.notes()["text"], "", "a book without a note starts with an empty one");
    s.h.set_option("note_text", "# Republic\n\nJustice is **harmony**.").unwrap();
    s.wait_for_save();
    let file = shelf.0.join("_Notes/Essays/Plato.md");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Republic\n\nJustice is **harmony**.");
    assert_eq!(std::fs::read(shelf.book()).unwrap(), before, "the book itself is never changed");
    drop(s);

    let s = session(&shelf);
    assert_eq!(s.notes()["text"], "# Republic\n\nJustice is **harmony**.");
    assert!(s.notes()["file"].as_str().is_some_and(|f| f.ends_with("Plato.md")));
}

#[test]
fn enter_in_a_list_starts_the_next_item() {
    let shelf = Shelf::new("list");
    let mut s = session(&shelf);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").focus();
    s.h.run_steps(2);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").type_text("- milk");
    s.h.run_steps(4);
    s.h.key_press(egui::Key::Enter);
    s.h.run_steps(4);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").type_text("eggs");
    s.h.run_steps(4);
    assert_eq!(s.notes()["text"], "- milk\n- eggs");
}

#[test]
fn a_block_from_the_menu_goes_on_a_line_of_its_own() {
    let shelf = Shelf::new("block");
    let mut s = session(&shelf);
    s.h.set_option("note_text", "Some words").unwrap();
    s.h.set_option("note_block", "tasks").unwrap();
    let text = s.notes()["text"].as_str().unwrap().to_owned();
    assert!(text.starts_with("Some words\n"), "the words stay as they were: {text:?}");
    assert!(text.lines().last().is_some_and(|l| l.starts_with("- [ ] ")), "a task line follows: {text:?}");
    assert!(s.h.set_option("note_block", "spreadsheet").is_err());
}

#[test]
fn settings_change_how_notes_look_and_keep_it() {
    let shelf = Shelf::new("look");
    let mut s = session(&shelf);
    let size = s.notes()["style"]["size"].as_f64().unwrap();
    s.h.set_option("note_size", &format!("{}", size + 3.0)).unwrap();
    assert!(s.h.set_option("note_size", "200").is_err(), "a size out of range is refused");
    s.h.set_option("note_reading", "true").unwrap();
    let saved = s.h.state().settings_snapshot();
    drop(s);
    let mut s = session(&shelf);
    s.h.state_mut().apply_settings(&saved);
    assert!(s.notes()["style"]["size"].as_f64().unwrap() > size);
    assert_eq!(s.notes()["reading"], true);

    s.h.set_option("dialog", "preferences").unwrap();
    s.h.run_steps(3);
    crate::support::settings_tab(&mut s.h, "Library");
    s.h.get_by_role_and_label(Role::SpinButton, "Widest line (pt)");
}
