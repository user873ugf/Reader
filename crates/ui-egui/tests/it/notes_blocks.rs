//! The place, the size, the code, the equations, the search and the pages of a note, as they are used.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use crate::notes::{Session, Shelf, click_at, note_rect, press, session, text};
use crate::support::AppHarness as _;

fn note(name: &str, words: &str) -> (Shelf, Session) {
    let shelf = Shelf::new(name);
    let mut s = session(&shelf);
    s.h.set_option("note_text", words).unwrap();
    s.settle();
    (shelf, s)
}

fn right_click(s: &mut Session, at: egui::Pos2) {
    s.h.hover_at(at);
    s.h.run_steps(2);
    for pressed in [true, false] {
        s.h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        s.h.run_steps(2);
    }
    s.h.run_steps(2);
}

fn choose(s: &mut Session, row: &str) {
    s.h.get_by_role_and_label(Role::MenuItem, row).click();
    s.h.run_steps(4);
}

/// A right-click on a block offers where it stands, and a choice is for every block that is chosen.
#[test]
fn a_right_click_aligns_the_blocks_chosen() {
    let (_shelf, mut s) = note("menu-align", "one\n\n```\nlet a = 1;\n```\n\nlast");
    let words = note_rect(&s);
    // Every block, from the margin.
    let from = egui::pos2(words.right() + 20.0, words.top() + 2.0);
    s.h.hover_at(from);
    s.h.run_steps(1);
    s.h.drag_at(from);
    s.h.run_steps(1);
    s.h.hover_at(egui::pos2(words.left() + 20.0, words.bottom() + 40.0));
    s.h.run_steps(3);
    s.h.drop_at(egui::pos2(words.left() + 20.0, words.bottom() + 40.0));
    s.h.run_steps(3);
    assert!(s.h.query_by_label("5 blocks chosen").is_some());
    right_click(&mut s, words.left_top() + egui::vec2(20.0, 8.0));
    choose(&mut s, "Centre");
    let centred = |words: &str| format!("<span style=\"display:block;text-align:center\">{words}</span>");
    let all = text(&s);
    assert!(all.starts_with(&centred("one")) && all.contains("\n``` align=center") && all.ends_with(&centred("last")), "{all}");
    // One alone, once the others are let go.
    s.h.key_press(egui::Key::Escape);
    s.h.run_steps(3);
    right_click(&mut s, words.center_top() + egui::vec2(0.0, 8.0));
    choose(&mut s, "Align right");
    let one = text(&s);
    assert_eq!((one.matches("right").count(), one.matches("center").count()), (1, 2), "{one}");
}

/// The menu is of the block that was pressed, though the press puts the caret in the folded code above it and unfolds that.
#[test]
fn a_right_click_under_folded_code_is_for_the_block_pressed() {
    let lines = (0..12).map(|n| format!("let line_{n} = {n};\n")).collect::<String>();
    let (_shelf, mut s) = note("menu-folded", "");
    s.h.get_by_role_and_label(Role::MultilineTextInput, "Note").focus();
    s.h.run_steps(2);
    s.h.event(egui::Event::PasteImage(std::sync::Arc::new(egui::ColorImage::filled([200, 160], egui::Color32::RED))));
    s.h.run_steps(4);
    let picture = text(&s);
    s.h.set_option("note_text", &format!("```rust size=300x90\n{lines}```\n\n{}\n\nafter", picture.trim())).unwrap();
    s.settle();
    s.h.run_steps(6);
    // The caret leaves the code, which folds.
    let end = note_rect(&s).center_bottom() - egui::vec2(0.0, 6.0);
    click_at(&mut s.h, end);
    s.h.run_steps(4);
    s.h.get_by(|n| n.role() == Role::Button && n.label().is_some_and(|l| l.contains("more lines")));
    let code = s.h.get_by_label("Language of the code: Rust").rect();
    let words = note_rect(&s);
    right_click(&mut s, egui::pos2(words.left() + 60.0, code.top() + 190.0));
    assert!(s.h.query_by_role_and_label(Role::MenuItem, "Language of the code…").is_none(), "not the code's menu");
    choose(&mut s, "Centre");
    let all = text(&s);
    let line = all.lines().find(|l| l.starts_with("![")).expect("the picture");
    assert!(line.contains("center"), "{all}");
}

/// An edge of a block of code is dragged to a size the note keeps, with the lines it hides one press away.
#[test]
fn the_edges_of_a_block_are_dragged() {
    let lines = (0..12).map(|n| format!("let line_{n} = {n};\n")).collect::<String>();
    let (_shelf, mut s) = note("edges", &format!("```rust\n{lines}```\n\nafter"));
    let block = s.h.get_by_label("Language of the code: Rust").rect();
    let words = note_rect(&s);
    let mut drag = |from: egui::Pos2, by: egui::Vec2| {
        s.h.hover_at(from);
        s.h.run_steps(3);
        s.h.drag_at(from);
        s.h.run_steps(2);
        for part in [0.3, 0.7, 1.0] {
            s.h.hover_at(from + by * part);
            s.h.run_steps(2);
        }
        s.h.drop_at(from + by);
        s.h.run_steps(4);
    };
    drag(egui::pos2(words.right(), block.bottom() + 60.0), egui::vec2(-150.0, 0.0));
    let narrow = text(&s);
    assert!(narrow.starts_with("```rust size="), "{narrow}");
    assert!(s.h.get_by_label("Language of the code: Rust").rect().right() < block.right() - 100.0, "it is narrower");
    s.h.set_option("note_frame", "1 300x100").unwrap();
    s.h.run_steps(4);
    let more = s.h.get_by(|n| n.role() == Role::Button && n.label().is_some_and(|l| l.contains("more lines"))).rect().center();
    click_at(&mut s.h, more);
    s.h.run_steps(4);
    s.h.get_by_role_and_label(Role::Button, "Show fewer lines");
    s.h.set_option("note_frame", "1 own").unwrap();
    assert!(text(&s).starts_with("```rust\n"));
    assert!(s.h.set_option("note_frame", "3 200").is_err(), "words have no size of their own");
}

/// The language of code is told from the code, and another is chosen from the list by typing a part of its name.
#[test]
fn the_language_of_code_is_told_and_chosen() {
    let code = "#include <stdio.h>\n\nint main(void) {\n    printf(\"%d\\n\", 1);\n    return 0;\n}";
    let (_shelf, mut s) = note("language", &format!("```\n{code}\n```"));
    let name = s.h.get_by_role_and_label(Role::Button, "Language of the code: C").rect().center();
    click_at(&mut s.h, name);
    s.h.run_steps(4);
    s.h.event(egui::Event::Text("objective-c+".into()));
    s.h.run_steps(3);
    s.h.key_press(egui::Key::Enter);
    s.h.run_steps(4);
    s.h.get_by_role_and_label(Role::Button, "Language of the code: Objective-C++");
    s.h.set_option("note_code_language", "1 auto").unwrap();
    assert_eq!(text(&s), format!("```\n{code}\n```"));
}

/// Backspace at the start of code leaves the marks around it whole, and takes away a block with nothing in it.
#[test]
fn the_keys_leave_the_marks_around_code() {
    let (_shelf, mut s) = note("fences", "```\nab\n```");
    let code = s.h.get_by_label("Language of the code: Plain text").rect();
    let first = egui::pos2(note_rect(&s).left() + 18.0, code.bottom() + 12.0);
    click_at(&mut s.h, first);
    s.h.run_steps(3);
    s.h.key_press(egui::Key::Home);
    s.h.run_steps(2);
    s.h.key_press(egui::Key::Backspace);
    s.h.run_steps(3);
    assert_eq!(text(&s), "```\nab\n```");
    for _ in 0..2 {
        s.h.key_press(egui::Key::Delete);
        s.h.run_steps(2);
    }
    assert_eq!(text(&s), "```\n\n```");
    s.h.key_press(egui::Key::Backspace);
    s.h.run_steps(3);
    assert!(!text(&s).contains('`'), "{}", text(&s));
}

/// A press on an equation opens its LaTeX, and what is typed there is the note's.
#[test]
fn a_press_on_an_equation_opens_its_latex() {
    let (_shelf, mut s) = note("equation", "Before\n\n$$\nx^2\n$$");
    let drawn = s.h.get_by(|n| n.role() == Role::Button && n.label().is_some_and(|l| l.starts_with("Equation:"))).rect().center();
    click_at(&mut s.h, drawn);
    s.h.run_steps(4);
    s.h.event(egui::Event::Text("+1".into()));
    s.h.run_steps(3);
    assert_eq!(text(&s), "Before\n\n$$\nx^2+1\n$$");
    // Among the words, from the keys: the letter between its signs is chosen, to be typed over.
    s.h.set_option("note_text", "").unwrap();
    s.settle();
    let first = note_rect(&s).left_top() + egui::vec2(20.0, 8.0);
    click_at(&mut s.h, first);
    s.h.run_steps(3);
    s.h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::E);
    s.h.run_steps(3);
    s.h.event(egui::Event::Text("y".into()));
    s.h.run_steps(3);
    assert_eq!(text(&s), "$y$");
}

/// Ctrl+F looks in the note while it is what the person uses, and in the book while the book is.
#[test]
fn the_keys_find_in_the_note_or_in_the_book() {
    let (_shelf, mut s) = note("find", "one\n\ntwo **one**\n\n| a | b |\n| --- | --- |\n| one | c |");
    let words = note_rect(&s);
    click_at(&mut s.h, words.left_top() + egui::vec2(60.0, 8.0));
    s.h.run_steps(3);
    s.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    s.h.run_steps(4);
    let app = s.h.state();
    assert!(app.views[app.active.unwrap()].find.is_none(), "the book's search stays shut");
    s.h.event(egui::Event::Text("one".into()));
    s.h.run_steps(8);
    assert_eq!((&s.notes()["find"]["matches"], &s.notes()["find"]["query"]), (&3.into(), &"one".into()));
    let at = s.notes()["find"]["current"].as_u64().unwrap();
    s.h.key_press(egui::Key::Enter);
    s.h.run_steps(4);
    assert_ne!(s.notes()["find"]["current"].as_u64(), Some(at), "Enter goes to the next");
    // As the book's: the first empties the field.
    for _ in 0..2 {
        s.h.key_press(egui::Key::Escape);
        s.h.run_steps(4);
    }
    assert!(s.notes()["find"].is_null(), "Escape shuts it");
    // The book, once it is what was pressed.
    click_at(&mut s.h, egui::pos2(250.0, 500.0));
    s.h.run_steps(4);
    s.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    s.h.run_steps(4);
    let app = s.h.state();
    assert!(app.views[app.active.unwrap()].find.is_some() && s.notes()["find"].is_null());
}

/// A page is added while the note is divided into pages, with the caret on it; a note that runs on offers none.
#[test]
fn a_new_page_is_added_only_to_a_note_in_pages() {
    let (_shelf, mut s) = note("new-page", "one");
    let pages = |s: &Session| s.notes()["pages"].as_array().map_or(0, Vec::len);
    if s.notes()["style"]["breaks"] == false {
        press(&mut s, "Divide into pages");
    }
    let before = pages(&s).max(1);
    let first = note_rect(&s).left_top() + egui::vec2(10.0, 8.0);
    click_at(&mut s.h, first);
    s.h.run_steps(3);
    press(&mut s, "New page");
    s.h.run_steps(4);
    assert_eq!(pages(&s), before + 1);
    s.h.event(egui::Event::Text("two".into()));
    s.h.run_steps(4);
    assert!(text(&s).starts_with("one\n<div") && text(&s).trim_end().ends_with("two"), "{}", text(&s));
    press(&mut s, "New page");
    press(&mut s, "New page");
    assert_eq!(pages(&s), before + 3, "an empty page counts");
    press(&mut s, "Divide into pages");
    assert!(s.h.query_by_role_and_label(Role::Button, "New page").is_none());
    let was = text(&s);
    assert!(s.h.set_option("note_new_page", "1").is_err() && s.h.set_option("note_block", "page_break").is_err());
    assert_eq!(text(&s), was);
}
