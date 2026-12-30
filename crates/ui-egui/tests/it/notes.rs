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
pub struct Shelf(PathBuf);

impl Shelf {
    pub fn new(name: &str) -> Self {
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

pub struct Session {
    pub h: Harness<'static, MyAppApp>,
    jobs: Arc<ManualJobs>,
}

impl Session {
    pub fn settle(&mut self) {
        for _ in 0..4 {
            self.h.run_steps(2);
            self.jobs.run_all();
        }
        self.h.run_steps(2);
    }

    pub fn notes(&self) -> serde_json::Value {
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
pub fn session(shelf: &Shelf) -> Session {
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
    assert!(s.h.query_by_label("Empty").is_some(), "the panel says that nothing is written yet");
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

/// The dots beside a block of the note.
const GRIP: &str = "Block: click to choose, drag to move, right-click for more";

/// Enter and the arrows take the handle along with the caret while the mouse rests, and the mouse takes it back.
#[test]
fn a_blocks_handle_goes_with_the_caret_and_then_with_the_mouse() {
    let shelf = Shelf::new("follow");
    let mut s = session(&shelf);
    s.h.set_option("note_text", "one").unwrap();
    s.h.run_steps(3);
    let note = s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").rect();
    let first = note.left_top() + egui::vec2(60.0, 8.0);
    click_at(&mut s.h, first);
    s.h.run_steps(3);
    let mut at = s.h.get_by_label(GRIP).rect().top();
    for _ in 0..3 {
        s.h.key_press(egui::Key::Enter);
        s.h.run_steps(1);
        // Beside the new block from the pass it is typed in, so it does not blink.
        s.h.get_by_label(GRIP);
        s.h.run_steps(3);
        let now = s.h.get_by_label(GRIP).rect().top();
        assert!(now > at, "the handle goes down to the new block");
        at = now;
    }
    s.h.key_press(egui::Key::ArrowUp);
    s.h.run_steps(3);
    let above = s.h.get_by_label(GRIP).rect().top();
    assert!(above < at);
    s.h.hover_at(first + egui::vec2(3.0, 0.0));
    s.h.run_steps(3);
    assert!(s.h.get_by_label(GRIP).rect().top() < above, "the mouse moved over the first block");
}

/// A click on the dots chooses the whole block, and only a right-click opens the menu.
#[test]
fn a_click_on_a_blocks_handle_chooses_the_block() {
    let shelf = Shelf::new("choose");
    let mut s = session(&shelf);
    s.h.set_option("note_text", "one\ntwo\nthree").unwrap();
    s.h.run_steps(3);
    let note = s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").rect();
    click_at(&mut s.h, note.left_top() + egui::vec2(20.0, 8.0));
    s.h.run_steps(3);
    let grip = s.h.get_by_label(GRIP).rect().center();
    click_at(&mut s.h, grip);
    s.h.run_steps(3);
    assert!(s.h.query_by_role_and_label(Role::MenuItem, "Delete").is_none());
    assert!(s.h.query_by_label("1 blocks chosen").is_some());
    s.h.get_by_label(GRIP).click_secondary();
    s.h.run_steps(3);
    s.h.get_by_role_and_label(Role::MenuItem, "Delete");
    s.h.key_press(egui::Key::Escape);
    s.h.run_steps(3);
    assert!(s.h.query_by_role_and_label(Role::MenuItem, "Delete").is_none());
    s.h.key_press(egui::Key::Delete);
    s.h.run_steps(3);
    assert_eq!(s.notes()["text"], "two\nthree", "the block stays chosen once the menu closes");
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
    s.h.get_by_label(GRIP).click_secondary();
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

/// Clicks at `at` with the mouse.
pub fn click_at(h: &mut Harness<'static, MyAppApp>, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(1);
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(1);
}

/// Ctrl+A takes the words of the block first and, pressed again, the whole note.
#[test]
fn select_all_takes_the_block_and_then_the_note() {
    let shelf = Shelf::new("all");
    let typed_over = |times: usize| {
        let mut s = session(&shelf);
        s.h.set_option("note_text", "First words\n\n## Second").unwrap();
        s.h.run_steps(3);
        let note = s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").rect();
        click_at(&mut s.h, note.left_top() + egui::vec2(30.0, 8.0));
        s.h.run_steps(3);
        for _ in 0..times {
            s.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            s.h.run_steps(3);
        }
        s.h.event(egui::Event::Text("New".into()));
        s.h.run_steps(3);
        s.notes()["text"].as_str().unwrap().to_owned()
    };
    assert_eq!(typed_over(1), "New\n\n## Second");
    assert_eq!(typed_over(2), "New");
}

/// A drag that starts in the margin chooses the blocks it goes over, which the keys then act on together.
#[test]
fn a_drag_in_the_margin_chooses_whole_blocks() {
    let shelf = Shelf::new("marquee");
    let mut s = session(&shelf);
    s.h.set_option("note_text", "one\ntwo\nthree\nfour").unwrap();
    s.h.run_steps(4);
    let note = s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").rect();
    let from = egui::pos2(note.right() + 20.0, note.top() + 2.0);
    s.h.hover_at(from);
    s.h.run_steps(1);
    s.h.drag_at(from);
    s.h.run_steps(1);
    let mut to = from - egui::vec2(60.0, 0.0);
    for _ in 0..40 {
        if s.h.query_by_label("2 blocks chosen").is_some() {
            break;
        }
        to.y += 2.0;
        s.h.hover_at(to);
        s.h.run_steps(2);
    }
    s.h.drop_at(to);
    s.h.run_steps(3);
    assert!(s.h.query_by_label("2 blocks chosen").is_some(), "the first two are chosen");
    s.h.key_press_modifiers(egui::Modifiers::ALT | egui::Modifiers::SHIFT, egui::Key::ArrowDown);
    s.h.run_steps(3);
    assert_eq!(s.notes()["text"], "three\none\ntwo\nfour", "they move together and stay chosen");
    s.h.key_press(egui::Key::Delete);
    s.h.run_steps(3);
    assert_eq!(s.notes()["text"], "three\nfour");
}

/// The sheets the note is divided into start where the pages of the exported PDF do, page breaks put in by hand included.
#[test]
fn the_sheets_are_the_pages_of_the_exported_pdf() {
    let shelf = Shelf::new("pages");
    let mut s = session(&shelf);
    let long = "Words of a note that fill its page. ".repeat(12);
    let text = format!("# First\n\n{long}\n\n<div style=\"page-break-after: always;\"></div>\n\n# Second\n\n{}", format!("{long}\n\n").repeat(30));
    s.h.set_option("note_text", &text).unwrap();
    for _ in 0..12 {
        s.h.run_steps(6);
        s.jobs.run_all();
    }
    let starts: Vec<usize> = s.notes()["pages"].as_array().unwrap().iter().map(|at| at.as_u64().unwrap() as usize).collect();
    let second = text.find("# Second").unwrap();
    assert_eq!(starts.get(1), Some(&second), "the page break starts the second page");
    let out = shelf.0.join("out.pdf");
    s.h.set_option("note_export", &out.to_string_lossy()).unwrap();
    let mut read = myapp_engine::Session::new();
    let id = read.open("out.pdf", None, std::fs::read(&out).unwrap().into(), None).unwrap();
    let doc = read.get(id).unwrap();
    assert_eq!(doc.info.pages.len(), starts.len());
    assert!(starts.len() > 2, "the rest fills more than a page");
}

/// The notes open at half the room, and the line between them and the book is dragged past it, to a note larger than
/// the book.
#[test]
fn the_notes_open_at_half_and_can_be_made_larger_than_the_book() {
    let shelf = Shelf::new("half");
    let mut s = session(&shelf);
    let book = |s: &Session| s.h.state().views[0].viewport_rect();
    let window = 1400.0;
    let share = |s: &Session| {
        let book = book(s);
        (window - book.right()) / (window - book.left())
    };
    assert!((share(&s) - 0.5).abs() < 0.05, "half each: {}", share(&s));
    let line = s.h.get_all_by_label("Resize panels").map(|n| n.rect().center()).min_by(|a, b| {
        let right = book(&s).right();
        (a.x - right).abs().total_cmp(&(b.x - right).abs())
    });
    let from = line.expect("a line between the book and the note");
    s.h.hover_at(from);
    s.h.run_steps(1);
    s.h.drag_at(from);
    s.h.run_steps(1);
    for step in 1..=5 {
        s.h.hover_at(from - egui::vec2(80.0 * step as f32, 0.0));
        s.h.run_steps(1);
    }
    s.h.drop_at(from - egui::vec2(400.0, 0.0));
    s.h.run_steps(3);
    assert!(share(&s) > 0.7, "the note is the larger: {}", share(&s));
    // The line stays under the pointer to the end of a drag, and back.
    assert!((book(&s).right() - (from.x - 400.0)).abs() < 8.0, "{} for {}", book(&s).right(), from.x - 400.0);
    let line = egui::pos2(book(&s).right() + 1.0, from.y);
    s.h.hover_at(line);
    s.h.run_steps(1);
    s.h.drag_at(line);
    s.h.run_steps(1);
    for step in 1..=20 {
        s.h.hover_at(line + egui::vec2(31.0 * step as f32, 0.0));
        s.h.run_steps(1);
    }
    s.h.drop_at(line + egui::vec2(620.0, 0.0));
    s.h.run_steps(3);
    assert!((book(&s).right() - (line.x + 620.0)).abs() < 8.0, "{} for {}", book(&s).right(), line.x + 620.0);
    assert!(share(&s) < 0.4, "the book is the larger: {}", share(&s));
    s.h.set_option("panel", "none").unwrap();
    s.settle();
    s.h.set_option("panel", "notes").unwrap();
    s.settle();
    assert!((share(&s) - 0.5).abs() < 0.05, "it opens at half again: {}", share(&s));
}

pub fn note_rect(s: &Session) -> egui::Rect {
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").rect()
}

pub fn press(s: &mut Session, label: &str) {
    s.h.get_by_role_and_label(Role::Button, label).click();
    s.h.run_steps(4);
}

pub fn text(s: &Session) -> String {
    s.notes()["text"].as_str().unwrap().to_owned()
}

/// Between two sheets there is room where nothing is typed: a press there gives the words no caret.
#[test]
fn nothing_is_typed_between_two_sheets() {
    let shelf = Shelf::new("between");
    let mut s = session(&shelf);
    let words = "Words of a note that fill its page. ".repeat(12);
    let long = format!("{words}\n\n").repeat(24);
    s.h.set_option("note_text", &long).unwrap();
    s.h.set_option("note_zoom", "0.5").unwrap();
    s.h.run_steps(6);
    let (first, words) = (s.h.get_by_role_and_label(Role::MultilineTextInput, "The note's name").rect().top(), note_rect(&s).width());
    // The sheet's height and margins go by its width.
    let page = &s.notes()["style"]["page"];
    let margins = &s.notes()["style"]["page_margins"];
    let n = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    let scale = words / (n(&page[0]) - n(&margins[1]) - n(&margins[3]));
    let end = first + (n(&page[1]) - n(&margins[0]) - n(&margins[2])) * scale;
    let x = note_rect(&s).center().x;
    for y in [end + 4.0, end + n(&margins[2]) * scale + 10.0, end + (n(&margins[2]) + n(&margins[0])) * scale + 14.0] {
        click_at(&mut s.h, egui::pos2(x, y));
        s.h.event(egui::Event::Text("typed".into()));
        s.h.run_steps(3);
        assert_eq!(text(&s), long, "a press at {y} reached the words");
    }
    click_at(&mut s.h, egui::pos2(x, end - 40.0));
    s.h.event(egui::Event::Text("typed".into()));
    s.h.run_steps(3);
    assert!(text(&s).contains("typed"), "the words above it are typed in");
}

/// The toolbar's button turns the sheets off, for a note that runs on, and on again, while writing and while reading.
#[test]
fn the_division_into_pages_is_turned_off_and_on() {
    let shelf = Shelf::new("divided");
    let mut s = session(&shelf);
    s.h.set_option("note_text", &"A line of the note.\n\n".repeat(80)).unwrap();
    s.h.run_steps(4);
    let sheets = |s: &Session| s.notes()["pages"].as_array().unwrap().len();
    assert!(sheets(&s) > 1);
    press(&mut s, "Divide into pages");
    assert_eq!(sheets(&s), 0, "the note runs on");
    press(&mut s, "Read");
    assert!(s.h.query_by_role_and_label(Role::Button, "Bold").is_none(), "reading has no formats");
    press(&mut s, "Divide into pages");
    assert!(sheets(&s) > 1);
}

/// The toolbar aligns the line of the caret, Enter goes on in the same alignment, and the marks it is kept with never show nor
/// take what is typed.
#[test]
fn a_line_is_aligned_from_the_toolbar() {
    let shelf = Shelf::new("aligned");
    let mut s = session(&shelf);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").focus();
    s.h.run_steps(2);
    s.h.event(egui::Event::Text("One".into()));
    s.h.run_steps(3);
    press(&mut s, "Centre");
    let centred = |words: &str| format!("<span style=\"display:block;text-align:center\">{words}</span>");
    assert_eq!(text(&s), centred("One"));
    s.h.event(egui::Event::Text(" more".into()));
    s.h.run_steps(3);
    s.h.key_press(egui::Key::Enter);
    s.h.run_steps(3);
    s.h.event(egui::Event::Text("Two".into()));
    s.h.run_steps(3);
    assert_eq!(text(&s), format!("{}\n{}", centred("One more"), centred("Two")));
    // A click past the end of the line writes in it too.
    let note = note_rect(&s);
    click_at(&mut s.h, note.right_top() + egui::vec2(-10.0, 8.0));
    s.h.run_steps(2);
    s.h.event(egui::Event::Text("!".into()));
    s.h.run_steps(3);
    assert_eq!(text(&s), format!("{}\n{}", centred("One more!"), centred("Two")));
    press(&mut s, "Align left");
    assert_eq!(text(&s), format!("One more!\n{}", centred("Two")));
}

/// The size on the toolbar is that of the selected words; with none selected, that of the whole note, and a template leaves it.
#[test]
fn the_size_of_the_words_is_set_on_the_toolbar() {
    let shelf = Shelf::new("sized");
    let mut s = session(&shelf);
    let size = |s: &Session| s.notes()["style"]["size"].as_f64().unwrap();
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").focus();
    s.h.run_steps(2);
    s.h.event(egui::Event::Text("One two".into()));
    s.h.run_steps(3);
    let before = size(&s);
    press(&mut s, "Larger words");
    assert!(size(&s) > before && text(&s) == "One two");
    s.h.set_option("note_template", "Compact").unwrap();
    assert!(size(&s) > before, "the look has no say in the size");
    for _ in 0..3 {
        s.h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowLeft);
        s.h.run_steps(2);
    }
    let (note, base) = (note_rect(&s).height(), size(&s));
    press(&mut s, "Larger words");
    let sized = text(&s);
    assert!(sized.starts_with("One <span style=\"font-size:1.") && sized.ends_with("em\">two</span>"), "{sized}");
    assert_eq!(size(&s), base, "the rest of the note keeps its size");
    assert!(note_rect(&s).height() >= note);
}

/// An address asked for by the "Embed a link" block becomes the video, the picture or the page it leads to.
#[test]
fn a_link_is_embedded_as_what_it_leads_to() {
    let shelf = Shelf::new("embedded");
    let mut s = session(&shelf);
    let mut embed = |address: &str| {
        s.h.set_option("note_text", "").unwrap();
        s.h.run_steps(3);
        press(&mut s, "Insert a block");
        s.h.get_by_role_and_label(Role::MenuItem, "Embed a link").click();
        s.h.run_steps(4);
        s.h.event(egui::Event::Text(address.into()));
        s.h.run_steps(3);
        s.h.key_press(egui::Key::Enter);
        s.h.run_steps(4);
        text(&s).trim().to_owned()
    };
    assert_eq!(embed("https://youtu.be/dQw4w9WgXcQ"), "![](https://youtu.be/dQw4w9WgXcQ)");
    assert_eq!(embed("https://example.org/harbour.png"), "![](https://example.org/harbour.png)");
    assert_eq!(embed("example.org/a?b=1"), "<iframe src=\"https://example.org/a?b=1\"></iframe>");
    assert_eq!(embed("not an address"), "", "words are no address");
}

/// A picture on the clipboard, a screenshot for one, is kept beside the note and shown in it.
#[test]
fn a_pasted_picture_goes_into_the_note() {
    let shelf = Shelf::new("pasted");
    let mut s = session(&shelf);
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").focus();
    s.h.run_steps(2);
    let picture = egui::ColorImage::filled([12, 8], egui::Color32::RED);
    s.h.event(egui::Event::PasteImage(Arc::new(picture)));
    s.h.run_steps(4);
    let md = text(&s);
    let name = md.trim().strip_prefix("![Pasted picture](").and_then(|rest| rest.strip_suffix(')')).expect("a picture in the note");
    let file = PathBuf::from(s.notes()["file"].as_str().unwrap()).with_file_name(name.replace("%20", " "));
    let kept = std::fs::read(&file).unwrap();
    assert_eq!(myapp_engine::image_dimensions(&kept), Some((12, 8)));
    assert_eq!(s.h.state().session.docs().iter().filter(|d| d.dirty).count(), 0, "the book is left alone");
}

/// A sheet bears its number, and the margins drawn between it and the next don't cover it.
#[test]
fn a_sheet_shows_its_number() {
    let shelf = Shelf::new("numbered");
    let mut s = session(&shelf);
    s.h.set_option("note_text", &"A line of the note.\n\n".repeat(80)).unwrap();
    s.h.set_option("note_zoom", "0.5").unwrap();
    s.h.run_steps(6);
    let words = note_rect(&s);
    let shapes = &s.h.output().shapes;
    let shown = shapes.iter().enumerate().any(|(nth, shape)| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "1" && words.x_range().contains(text.pos.x) => {
            let at = text.visual_bounding_rect().center();
            let covers = |over: &egui::epaint::ClippedShape| matches!(&over.shape, egui::Shape::Rect(r) if r.fill.is_opaque() && r.rect.contains(at));
            shape.clip_rect.contains(at) && !shapes[nth + 1..].iter().any(covers)
        }
        _ => false,
    });
    assert!(shown);
}

/// The words of a block, the colour over it when it is chosen and its handles have the same middle, in an empty note too.
#[test]
fn the_words_of_a_block_stand_in_its_middle() {
    let shelf = Shelf::new("middle");
    let mut s = session(&shelf);
    for (text, block) in [("", 0), ("One line", 0), ("One line\n# Heading\nAnother", 1), ("One line\n# Heading\nAnother", 2)] {
        s.h.set_option("note_text", text).unwrap();
        s.h.run_steps(4);
        // Down the note until the handles are at the block.
        let note = note_rect(&s);
        let mut tops = Vec::new();
        let mut at = note.top() + 2.0;
        while tops.len() <= block {
            s.h.hover_at(egui::pos2(note.left() + 40.0, at));
            s.h.run_steps(2);
            let top = s.h.get_by_label(GRIP).rect().top();
            if tops.last() != Some(&top) {
                tops.push(top);
            }
            at += 4.0;
            assert!(at < note.top() + 400.0, "block {block} of {text:?}");
        }
        let grip = s.h.get_by_label(GRIP).rect().center();
        click_at(&mut s.h, grip);
        s.h.run_steps(3);
        let chosen = s.h.get_by_label("1 blocks chosen").rect().center().y;
        assert!((chosen - grip.y).abs() < 1.5, "block {block} of {text:?}: the colour at {chosen}, the handles at {}", grip.y);
        if text.is_empty() {
            let hint = s.h.output().shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().starts_with("Write your notes") => Some(text.visual_bounding_rect().center().y),
                _ => None,
            });
            let hint = hint.expect("the hint shows");
            assert!((chosen - hint).abs() < 3.0, "the colour at {chosen}, the hint at {hint}");
        }
        s.h.key_press(egui::Key::Escape);
        s.h.run_steps(3);
    }
}
