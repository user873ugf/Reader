//! The Paper view: templates that set a book's text again, tried on a real page before they touch the document.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_engine::Document;
use myapp_engine::paper_text::SetPage;
use myapp_ui_egui::MyAppApp;

fn book() -> Vec<u8> {
    let lines = [
        "The harbour lay still under a slate sky, and no",
        "one on the quay had said a word since the boat",
        "came in with its nets empty for the third time.",
        "An old man mended rope by the wall, and hoped.",
    ];
    let page = |n: usize| {
        let text: String = (0..12).map(|i| format!("BT /F1 10 Tf 30 {} Td ({}) Tj ET\n", 320 - i * 13, lines[i % 4])).collect();
        format!("BT /F1 16 Tf 30 350 Td (Part {}) Tj ET\n{text}", ["one", "two", "three"][n])
    };
    crate::split_view::document(&[page(0), page(1), page(2)])
}

fn harness(setup: impl FnOnce(&mut MyAppApp) + 'static) -> Harness<'static, MyAppApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        setup(&mut app);
        app.open_bytes(&egui::Context::default(), "book.pdf", Some("/books/a.pdf".into()), book()).expect("opens");
        app
    });
    h.run_steps(4);
    h
}

fn doc<'a>(h: &'a Harness<'static, MyAppApp>) -> &'a Document {
    let (_, id) = h.state().active_ids().unwrap();
    h.state().session.get(id).unwrap()
}

/// Runs frames until `done`, or fails: the pages are set on a job.
fn wait(h: &mut Harness<'static, MyAppApp>, what: &str, done: impl Fn(&Harness<'static, MyAppApp>) -> bool) {
    let start = Instant::now();
    while !done(h) {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(10));
        h.run_steps(2);
    }
}

fn first_page(h: &Harness<'static, MyAppApp>) -> Arc<SetPage> {
    doc(h).paper().and_then(|c| c.pages().first()?.as_ref().ok().cloned()).expect("the first page is set again")
}

#[test]
fn a_template_shows_in_the_preview_alone_until_it_is_applied() {
    let mut h = harness(|_| {});
    h.state_mut().set_option(&egui::Context::default(), "dialog", "paper_templates").unwrap();
    wait(&mut h, "the preview shows the page's paragraphs", |h| {
        h.query_all_by(|n| n.label().is_some_and(|l| l.contains("Part one"))).next().is_some()
    });
    assert!(doc(&h).paper_wanted().is_none(), "the document is as it was");
    // A press on a paragraph says what it is taken for.
    h.query_all_by(|n| n.label().is_some_and(|l| l.contains("Part one"))).next().unwrap().click();
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::ComboBox, "What the paragraph is").is_some());
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(doc(&h).paper_wanted().is_none() && h.state().reading_profiles.is_empty(), "Cancel leaves everything as it was");

    h.state_mut().set_option(&egui::Context::default(), "dialog", "paper_templates").unwrap();
    h.run_steps(3);
    h.get_by_label("Apply to this book").click();
    wait(&mut h, "the book is set again", |h| doc(h).paper().is_some());
    assert!(!Arc::ptr_eq(doc(&h).shown(), &doc(&h).display), "the pages show the copy");
    assert!(!doc(&h).dirty, "the book itself has no change to save");

    let saved = h.state().settings_snapshot();
    let mut again = harness(move |app| app.apply_settings(&saved));
    wait(&mut again, "the book opens in its template again", |h| doc(h).paper().is_some());
}

/// What is marked on the pages as they show lands on the same words of the book.
#[test]
fn words_chosen_in_the_paper_view_are_found_in_the_book() {
    let mut h = harness(|_| {});
    h.state_mut().set_option(&egui::Context::default(), "reading_profile", "book").unwrap();
    wait(&mut h, "the book is set again", |h| doc(h).paper().is_some());
    let page = first_page(&h);
    let moved = page.words.iter().find(|w| w.text == "mended" && (w.to[1] - w.from[0][1]).abs() > 3.0).expect("a word in another place");
    let info = &doc(&h).info.pages[0];
    let (left, top) = (f64::from(info.crop[0]), f64::from(info.crop[3]));
    let quad = |r: [f32; 4]| {
        let [x0, y0, x1, y1] = r.map(f64::from);
        [left + x0, top - y0, left + x1, top - y0, left + x0, top - y1, left + x1, top - y1]
    };
    let found = doc(&h).paper().unwrap().original_quads(info, 0, vec![quad(moved.to)]);
    let ys: Vec<f64> = found.iter().flat_map(|q| q.iter().skip(1).step_by(2)).copied().collect();
    let expected = moved.from[0].map(f64::from);
    let (high, low) = (ys.iter().copied().fold(f64::MIN, f64::max), ys.iter().copied().fold(f64::MAX, f64::min));
    assert!((top - high - expected[1]).abs() < 3.0 && (top - low - expected[3]).abs() < 3.0, "{found:?} is at {expected:?}");
}

/// The eye at the end of a row of the Paper menu shows a page in that template, and the book changes only once it is used.
#[test]
fn the_eye_of_a_paper_row_previews_it_and_changes_nothing() {
    let mut h = harness(|_| {});
    h.get_by_role_and_label(Role::Button, "Paper").click();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Preview Sepia").click();
    h.run_steps(4);
    assert!(h.query_by_label("Use this theme").is_some(), "the preview opens");
    assert!(h.query_by_label("Paper templates…").is_none(), "and the menu closes");
    assert!(doc(&h).paper_wanted().is_none(), "the book is as it was");
    wait(&mut h, "the preview is drawn", |h| h.query_all_by_label("Setting the page…").next().is_none());
    h.get_by_role_and_label(Role::Button, "Use this theme").click();
    wait(&mut h, "the book is set again", |h| doc(h).paper().is_some());
}
