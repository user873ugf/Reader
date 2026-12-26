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
        app.notes.dir = Some(PathBuf::from(&root).join("_index"));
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
    assert!(s.h.query_by_label_contains("Plato.md is created when you write").is_some(), "the panel says where the note will be");
    s.h.set_option("note_text", "# Republic\n\nJustice is **harmony**.").unwrap();
    s.wait_for_save();
    let file = shelf.0.join("_Notes/Essays/Plato.md");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Republic\n\nJustice is **harmony**.");
    assert_eq!(std::fs::read(shelf.book()).unwrap(), before, "the book itself is never changed");
    s.h.run_steps(2);
    let title = s.h.get_by_role_and_label(Role::MultilineTextInput, "The note's name").value();
    assert_eq!(title.as_deref(), Some("Plato"), "the title is the name of the note's file");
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
    crate::support::settings_tab(&mut s.h, "Notes");
    s.h.get_by_role_and_label(Role::SpinButton, "Widest line (pt)");
}

/// Text selected on a page goes into the note as a quote linked to its page; the note then goes out as Markdown, a web
/// page, Word and PDF, with its quotes or without them.
#[test]
fn a_quoted_passage_links_its_page_and_the_note_exports() {
    let shelf = Shelf::new("quote");
    let mut s = session(&shelf);
    s.h.set_option("note_text", "# Fox\n\nMy own thought.").unwrap();
    s.h.set_option("page", "2").unwrap();
    s.settle();
    s.h.set_option("select-text", "2:4-8").unwrap();
    s.settle();
    s.h.set_option("note_quote", "").unwrap();
    s.settle();
    let text = s.notes()["text"].as_str().unwrap().to_owned();
    assert!(text.starts_with("# Fox\n\nMy own thought."), "the note keeps what it had: {text:?}");
    let quote: Vec<&str> = text.lines().filter(|l| l.starts_with("> ")).collect();
    assert!(quote.iter().any(|l| l.contains("quick")), "the selected words are quoted: {text:?}");
    assert!(quote.iter().any(|l| l.contains("/Essays/Plato.pdf#page=2")), "the quote links to its page: {text:?}");

    let out = shelf.0.join("out");
    std::fs::create_dir_all(&out).unwrap();
    for name in ["note.md", "note.html", "note.docx", "note.pdf"] {
        s.h.set_option("note_export", &out.join(name).to_string_lossy()).unwrap();
        assert!(std::fs::metadata(out.join(name)).is_ok_and(|m| m.len() > 0), "{name} is written");
    }
    let md = std::fs::read_to_string(out.join("note.md")).unwrap();
    assert!(md.contains("quick") && md.contains("p. 2") && !md.contains("#page="), "the citation reads as its page: {md:?}");
    let html = std::fs::read_to_string(out.join("note.html")).unwrap();
    assert!(html.contains("<h1>Fox</h1>") && html.contains("<blockquote>"));
    assert!(std::fs::read(out.join("note.pdf")).unwrap().starts_with(b"%PDF"));

    s.h.set_option("note_citations", "false").unwrap();
    s.h.set_option("note_export", &out.join("bare.md").to_string_lossy()).unwrap();
    let bare = std::fs::read_to_string(out.join("bare.md")).unwrap();
    assert!(bare.contains("My own thought.") && !bare.contains("quick"), "without citations the quote stays out: {bare:?}");
    assert!(s.h.set_option("note_export", &out.join("note.txt").to_string_lossy()).is_err(), "an unknown format is refused");
}

/// With text selected, the Edit menu's Quote in note runs; without, it is off.
#[test]
fn quote_in_note_needs_selected_text() {
    let shelf = Shelf::new("quote-command");
    let mut s = session(&shelf);
    assert!(s.h.set_option("note_quote", "").is_err(), "nothing selected, nothing to quote");
    s.h.set_option("select-text", "1:4-8").unwrap();
    s.settle();
    assert!(s.h.execute("notes.quote"));
    s.settle();
    assert!(s.notes()["text"].as_str().is_some_and(|t| t.contains("#page=1&at=")));
}

/// A citation goes back to the very words it quotes, in the book it quotes them from, also when that book is closed; and
/// Back from quote returns to where the person was reading.
#[test]
fn a_citation_goes_back_to_its_words_and_back_again() {
    let shelf = Shelf::new("cite");
    let other = shelf.0.join("Essays/Kant.pdf");
    std::fs::write(&other, pdf_pages(3)).unwrap();
    let mut s = session(&shelf);
    s.h.set_option("select-text", "2:4-8").unwrap();
    s.settle();
    let picked = selected(&s);
    s.h.set_option("note_quote", "").unwrap();
    s.settle();
    let cited = s.notes()["text"].as_str().unwrap().to_owned();
    s.h.set_option("select-text", "1:0-2").unwrap();
    s.h.set_option("page", "1").unwrap();
    s.settle();

    s.h.get_by_role_and_label(Role::Link, "Go to the quoted words in the book").click();
    s.settle();
    assert_eq!(selected(&s), picked);
    assert_eq!(s.h.state().views[0].current(), 1);
    assert!(s.h.execute("notes.back"));
    s.settle();
    assert_eq!(s.h.state().views[0].current(), 0);

    // From another book's note, with the cited book closed.
    s.wait_for_save();
    s.h.state_mut().open_path(&other.to_string_lossy());
    s.settle();
    s.h.set_option("note_text", &cited).unwrap();
    s.h.state_mut().views.remove(0);
    s.h.state_mut().active = Some(0);
    s.settle();
    s.h.set_option("note_follow", "1").unwrap();
    s.settle();
    s.settle();
    assert_eq!(s.h.state().views.len(), 2, "the book opened again");
    assert_eq!(selected(&s), picked);

    // Words that are no longer where the link says are looked for in the whole book.
    s.h.set_option("note_text", &cited.replace("#page=2&at=4-8", "#page=1&at=0-1")).unwrap();
    s.h.set_option("note_follow", "1").unwrap();
    s.settle();
    s.settle();
    assert_eq!(selected(&s), picked);
}

/// The words selected on the active book's page.
fn selected(s: &Session) -> String {
    let app = s.h.state();
    app.views[app.active.unwrap()].selected_text().unwrap_or_default()
}

/// The words of the note show without their marks, and the block's own handle changes it, keeping the file Markdown.
#[test]
fn a_blocks_handle_turns_it_and_moves_it() {
    let shelf = Shelf::new("handle");
    let mut s = session(&shelf);
    s.h.set_option("note_text", "Plan\n- one\n- two").unwrap();
    s.h.run_steps(3);
    let note = s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").rect();
    s.h.hover_at(note.left_top() + egui::vec2(20.0, 8.0));
    s.h.run_steps(2);
    s.h.get_by_label("Block: drag to move, click for more").click();
    s.h.run_steps(3);
    s.h.get_by_role_and_label(Role::MenuItem, "Move down").click();
    s.h.run_steps(3);
    assert_eq!(s.notes()["text"], "- one\nPlan\n- two");
}

/// "/" opens the menu of blocks where the caret is, the arrows choose and Enter puts the block in its place.
#[test]
fn the_slash_menu_is_chosen_from_with_the_keys() {
    let shelf = Shelf::new("slash");
    let mut s = session(&shelf);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").focus();
    s.h.run_steps(2);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").type_text("/head");
    s.h.run_steps(3);
    s.h.key_press(egui::Key::ArrowDown);
    s.h.run_steps(2);
    s.h.key_press(egui::Key::Enter);
    s.h.run_steps(3);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").type_text("Part");
    s.h.run_steps(3);
    assert_eq!(s.notes()["text"], "## Part");
}

/// A table is filled in cell by cell, and Tab past its last cell gives it a row.
#[test]
fn a_table_is_typed_in_its_cells() {
    let shelf = Shelf::new("table");
    let mut s = session(&shelf);
    s.h.set_option("note_text", "Before\n\n| a | b |\n| :-- | --- |\n| 1 | 2 |\n\nAfter").unwrap();
    s.h.run_steps(4);
    s.h.get_by_role_and_label(Role::Cell, "Cell, row 2, column 2: 2").click();
    s.h.run_steps(3);
    s.h.event(egui::Event::Text("3|".to_owned()));
    s.h.run_steps(3);
    s.h.key_press(egui::Key::Tab);
    s.h.run_steps(3);
    s.h.event(egui::Event::Text("new".to_owned()));
    s.h.run_steps(3);
    assert_eq!(s.notes()["text"], "Before\n\n| a | b |\n| :-- | --- |\n| 1 | 23\\| |\n| new |  |\n\nAfter");
}

/// The arrows move the caret while the note has the keyboard, and not the page beside it.
#[test]
fn the_arrows_move_the_notes_caret() {
    let shelf = Shelf::new("arrows");
    let mut s = session(&shelf);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").focus();
    s.h.run_steps(2);
    s.h.event(egui::Event::Text("abc".into()));
    s.h.run_steps(3);
    s.h.key_press(egui::Key::ArrowLeft);
    s.h.run_steps(3);
    s.h.event(egui::Event::Text("x".into()));
    s.h.run_steps(3);
    assert_eq!(s.notes()["text"], "abxc");
}

/// A new note takes half of the window, and its title is its file's name: typing another renames the file, and never puts
/// it over another note.
#[test]
fn the_title_of_a_note_is_its_files_name() {
    let shelf = Shelf::new("title");
    let mut s = session(&shelf);
    let half = s.h.state().views[0].viewport_rect().width();
    assert!(half < s.h.ctx.content_rect().width() * 0.6, "the book leaves the note half of the window: {half}");
    s.h.state_mut().set_option(&egui::Context::default(), "note_text", "What Plato says").unwrap();
    s.wait_for_save();
    let old = PathBuf::from(s.notes()["file"].as_str().unwrap());
    let folder = old.parent().unwrap().to_path_buf();
    std::fs::write(folder.join("Taken.md"), "another note").unwrap();
    let rename = |s: &mut Session, name: &str| {
        s.h.get_by_role_and_label(Role::MultilineTextInput, "The note's name").focus();
        s.h.run_steps(2);
        s.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        s.h.event(egui::Event::Text(name.into()));
        s.h.run_steps(2);
        s.h.key_press(egui::Key::Enter);
        s.settle();
    };
    rename(&mut s, "Taken");
    assert_eq!(std::fs::read_to_string(folder.join("Taken.md")).unwrap(), "another note", "another note is never replaced");
    assert!(old.exists() && s.notes()["problem"].is_string(), "and the note says why it keeps its name");
    rename(&mut s, "Plato, first reading");
    let new = folder.join("Plato, first reading.md");
    assert_eq!(std::fs::read_to_string(&new).unwrap(), "What Plato says");
    assert!(!old.exists(), "the old name is gone");
    let mut again = session(&shelf);
    again.settle();
    assert_eq!(again.notes()["text"], "What Plato says", "the book finds its note under the new name");
}
