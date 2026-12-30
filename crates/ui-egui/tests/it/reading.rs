//! Reading profiles (named reading colours, remembered per file) and the reflow view (the text in one column, in the
//! reader's font and size).

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_render::ReadingColors;
use myapp_ui_egui::MyAppApp;
use myapp_ui_egui::reading::ReadingProfile;

fn harness(setup: impl FnOnce(&mut MyAppApp) + 'static) -> Harness<'static, MyAppApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        setup(&mut app);
        app
    });
    h.run_steps(4);
    h
}

fn open(app: &mut MyAppApp, path: &str) {
    app.open_bytes(&egui::Context::default(), "book.pdf", Some(path.to_owned()), crate::split_view::fixture(3)).expect("opens");
}

fn shown_colors(h: &Harness<'static, MyAppApp>) -> Option<ReadingColors> {
    let (_, id) = h.state().active_ids()?;
    h.state().session.reading_colors(id)
}

fn menu_row(h: &mut Harness<'static, MyAppApp>, path: &[&str]) {
    crate::support::open_menu(h, path[0]);
    for label in &path[1..] {
        h.get_by(|n| n.label().as_deref() == Some(*label) && !matches!(n.role(), Role::Label | Role::Button)).click();
        h.run_steps(3);
    }
}

/// View ▸ Reflow text shows the document's text in one column from the page being read, A+ makes it larger, and
/// Show pages goes back to the pages at the page the text was at.
#[test]
fn the_reflow_view_shows_the_text_and_goes_back_to_its_page() {
    let mut h = harness(|app| open(app, "/books/a.pdf"));
    let index = h.state().active.unwrap();
    h.state_mut().views[index].go_to_page(1);
    h.run_steps(3);
    menu_row(&mut h, &["View", "Reflow text"]);
    h.run_steps(4);
    let (text, top_page) = h.state().reflow_state().expect("the reflow view shows");
    for page in ["Page 1", "Page 2", "Page 3"] {
        assert!(text.contains(page), "{page} is in the text: {text}");
    }
    assert_eq!(top_page, 1, "the view opens at the page being read");
    assert!(h.query_all_by_label("Page 2").next().is_some(), "the reflowed text is on screen");
    let before = h.state().reflow_style.size;
    h.get_by_label("Larger text").click();
    h.run_steps(3);
    assert!(h.state().reflow_style.size > before, "A+ makes the text larger");
    h.get_by_label("Show pages").click();
    h.run_steps(3);
    assert!(h.state().reflow_state().is_none(), "the pages show again");
    assert_eq!(h.state().views[index].current(), 1, "at the page the text was at");
}

/// A profile picked for one file is remembered for it: it opens in that profile again, and another file opens in the
/// default profile.
#[test]
fn a_reading_profile_picked_for_a_file_comes_back_with_it() {
    let mut h = harness(|app| open(app, "/books/a.pdf"));
    assert_eq!(shown_colors(&h), Some(ReadingColors::default()), "the default profile is Off");
    menu_row(&mut h, &["View", "Paper", "Night"]);
    let night = shown_colors(&h).expect("a document");
    assert!(night.params.is_some_and(|p| p.background != [255, 255, 255]), "Night darkens the page");
    let saved = h.state().settings_snapshot();
    let mut again = harness(move |app| {
        app.apply_settings(&saved);
        open(app, "/books/a.pdf");
    });
    again.run_steps(2);
    assert_eq!(shown_colors(&again), Some(night), "the file opens in its profile again");
    let ctx = again.ctx.clone();
    again.state_mut().open_bytes(&ctx, "other.pdf", Some("/books/b.pdf".into()), crate::split_view::fixture(1)).unwrap();
    again.run_steps(2);
    assert_eq!(shown_colors(&again), Some(ReadingColors::default()), "another file opens in the default profile");
}

/// Settings ▸ Reading saves custom colours as a named profile, which the default-profile row and View ▸ Reading
/// profile then list.
#[test]
fn custom_colours_save_as_a_named_profile() {
    let mut h = harness(|app| {
        open(app, "/books/a.pdf");
        app.set_option(&egui::Context::default(), "dialog", "preferences").unwrap();
    });
    crate::support::settings_tab(&mut h, "Paper");
    h.get_by_role_and_label(Role::ComboBox, "Paper theme").click();
    h.run_steps(3);
    h.get_all_by_label("Custom").last().expect("the Custom option").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Name of the new theme").scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Name of the new theme").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Name of the new theme").type_text("Evening");
    h.run_steps(3);
    h.get_by_label("Save the custom colours as a theme").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Save the custom colours as a theme").click();
    h.run_steps(3);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let custom = h.state().reading_colors;
    assert_eq!(h.state().reading_profiles, vec![ReadingProfile { name: "Evening".into(), colors: custom, typography: None }]);
    crate::support::open_menu(&mut h, "View");
    h.get_by(|n| n.label().as_deref() == Some("Paper") && n.role() == Role::MenuItem).click();
    h.run_steps(3);
    assert!(h.query_by_label("Evening").is_some(), "View ▸ Paper lists it");
}

/// Changing a colour in Settings leaves the panels where the person arranged them. Every change used to put the
/// panels back on the edges Settings lists; a layout without one edge for them was refused, and that refusal stopped
/// every later change in the window from applying.
#[test]
fn a_colour_change_in_settings_leaves_the_panels_as_arranged() {
    let mut h = harness(|app| {
        open(app, "/books/a.pdf");
        myapp_ui_egui::side_panels::command(app, &serde_json::json!({"panel": "comments", "open": true})).unwrap();
        app.set_option(&egui::Context::default(), "dialog", "preferences").unwrap();
    });
    let before = h.state().settings_snapshot().panels;
    crate::support::settings_tab(&mut h, "Paper");
    h.get_by_role_and_label(Role::ComboBox, "Paper theme").click();
    h.run_steps(3);
    h.get_all_by_label("Sepia").last().expect("the Sepia option").click();
    h.run_steps(3);
    assert_ne!(shown_colors(&h), Some(ReadingColors::default()), "the colours apply");
    assert_eq!(h.state().settings_snapshot().panels, before, "the panels stay as they were");
}

/// A row of the bar's Paper menu shows the open document in that profile, and marks it as the one chosen.
#[test]
fn the_paper_menu_shows_the_document_in_the_profile_pressed() {
    let mut h = harness(|app| open(app, "/books/a.pdf"));
    for name in ["Sepia", "Night"] {
        let before = shown_colors(&h);
        h.get_by_role_and_label(Role::Button, "Paper").click();
        h.run_steps(4);
        h.get_by(|n| n.label().as_deref() == Some(name) && n.role() != Role::Label).click();
        h.run_steps(4);
        assert_ne!(shown_colors(&h), before, "{name} changes the page's colours");
    }
}
