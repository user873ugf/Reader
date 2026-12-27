//! The Paper view: templates that set a book's text again, tried on a real page before they touch the document.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_engine::Document;
use myapp_engine::paper_text::{Border, PaperText, SetPage};
use myapp_render::{ReadingColors, ReadingParams};
use myapp_ui_egui::MyAppApp;
use myapp_ui_egui::reading::ReadingProfile;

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
    let mut h = harness(|app| app.reading_profiles.push(template(|text| text.scale = 140.0)));
    use_template(&mut h);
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

/// A template of the test's own, called Mine.
fn template(change: impl FnOnce(&mut PaperText)) -> ReadingProfile {
    let mut text = PaperText::default();
    change(&mut text);
    let params = ReadingParams { text: [0x20; 3], background: [0xf0; 3], only_black: false, line_art: true };
    ReadingProfile { name: "Mine".into(), colors: ReadingColors { params: Some(params) }, typography: Some(text) }
}

fn use_template(h: &mut Harness<'static, MyAppApp>) {
    let id = myapp_ui_egui::reading::saved_id("Mine");
    h.state_mut().set_option(&egui::Context::default(), "reading_profile", &id).unwrap();
    wait(h, "the book is set again", |h| doc(h).paper().is_some());
}

/// A template restyles the lines of a page where they are: none takes a word from another, and larger type makes a
/// larger page.
#[test]
fn a_template_moves_no_word_to_another_line() {
    let mut h = harness(|app| app.reading_profiles.push(template(|text| (text.scale, text.leading) = (150.0, 130.0))));
    let size = doc(&h).info.pages[0].crop;
    use_template(&mut h);
    let page = first_page(&h);
    assert!(page.size[0] > size[2] - size[0] && page.size[1] > size[3] - size[1], "the page grows: {:?}", page.size);
    let mut before: Option<&myapp_engine::paper_text::Placed> = None;
    for word in &page.words {
        if let Some(last) = before {
            let same = |a: f32, b: f32| (a - b).abs() < 1.0;
            assert_eq!(same(last.from[0][3], word.from[0][3]), same(last.baseline, word.baseline), "{} and {}", last.text, word.text);
        }
        before = Some(word);
    }
}

/// Turns the wheel over the editor's controls until the `nth` control named `label` is well inside the window.
fn turn_to(h: &mut Harness<'static, MyAppApp>, label: &'static str, nth: usize) {
    for step in 0..40u8 {
        let y = h.query_all_by_label(label).nth(nth).unwrap().rect().center().y;
        if (240.0..800.0).contains(&y) {
            return;
        }
        // Over a slider or a number the wheel changes that, so the pointer looks for a place beside them.
        let x = h.query_all_by_label(label).nth(nth).unwrap().rect().left();
        h.hover_at(egui::pos2(x, 600.0 + f32::from(step % 5) * 9.0));
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, (600.0 - y).clamp(-200.0, 200.0)),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Unknown,
        });
        h.run_steps(8);
    }
    panic!("the wheel reaches {label} {nth}");
}

/// Every colour of a template can be made anew in the picker over the editor, one after the other.
#[test]
fn each_colour_of_a_template_takes_a_new_tone() {
    let mut h = harness(|app| {
        app.reading_profiles.push(template(|text| {
            text.link_color = Some([1; 3]);
            text.heading.color = Some([1; 3]);
            text.heading.background = Some([1; 3]);
            (text.heading.border, text.heading.border_color) = (Border::Box, Some([1; 3]));
        }));
    });
    use_template(&mut h);
    h.state_mut().set_option(&egui::Context::default(), "dialog", "paper_templates").unwrap();
    h.run_steps(4);
    // The page, the text and links first; then a part, what is behind it and its border.
    for (category, row) in
        [("Colours", 0), ("Colours", 1), ("Colours", 2), ("Parts of the page", 0), ("Parts of the page", 1), ("Parts of the page", 2)]
    {
        h.get_by_role_and_label(Role::RadioButton, category).click();
        h.run_steps(3);
        assert_eq!(h.query_all_by_label("Other colour…").count(), 3, "{category}");
        turn_to(&mut h, "Other colour…", row);
        h.query_all_by_label("Other colour…").nth(row).unwrap().click();
        h.run_steps(3);
        assert!(h.query_by_role_and_label(Role::TextInput, "Hex color").is_some(), "the picker of row {row} opens");
        h.get_by_role_and_label(Role::TextInput, "Hex color").click();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.get_by_role_and_label(Role::TextInput, "Hex color").type_text(&format!("1020{}0", row + if category == "Colours" { 0 } else { 3 }));
        h.run_steps(2);
        if row % 2 == 0 {
            h.key_press(egui::Key::Enter);
        } else {
            h.get_by_label("OK").click();
        }
        h.run_steps(3);
        assert!(h.query_by_role_and_label(Role::TextInput, "Hex color").is_none(), "the picker closes");
    }
    h.get_by_role_and_label(Role::RadioButton, "Template").click();
    h.run_steps(3);
    turn_to(&mut h, "Save changes", 0);
    h.get_by_label("Save changes").click();
    h.run_steps(3);
    let mine = &h.state().reading_profiles[0];
    let (params, text) = (mine.colors.params.unwrap(), mine.typography.as_ref().unwrap());
    let heading = &text.heading;
    let made = [Some(params.background), Some(params.text), text.link_color, heading.color, heading.background, heading.border_color];
    assert_eq!(made, std::array::from_fn(|row| Some([0x10, 0x20, row as u8 * 16])));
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

/// The wheel over the options of the window that edits the toolbar goes down its list.
#[test]
fn the_wheel_scrolls_the_options_of_edit_toolbar() {
    let mut h = harness(|_| {});
    h.state_mut().set_option(&egui::Context::default(), "dialog", "toolbar").unwrap();
    h.run_steps(4);
    let window = h.get_by(|n| n.role() == Role::Dialog).rect();
    let screen = h.ctx.content_rect();
    assert!((window.center() - screen.center()).length() < 12.0, "it opens in the middle: {window:?}");
    let last = |h: &Harness<'static, MyAppApp>| {
        h.query_all_by_role(Role::Button)
            .filter(|n| window.x_range().contains(n.rect().center().x))
            .map(|n| n.rect())
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap()
    };
    let before = last(&h);
    assert!(before.top() > window.bottom(), "there is more than the window shows");
    h.hover_at(egui::pos2(before.center().x, window.center().y));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -300.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run_steps(12);
    assert!(last(&h).top() < before.top() - 100.0, "{before:?} {:?}", last(&h));
}
