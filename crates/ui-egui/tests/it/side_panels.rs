//! The columns beside the page: the left one of the icon rail's panels and the right one of Tools and Notes.

use crate::support::AppHarness as _;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_ui_egui::MyAppApp;

const FIXTURE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] >> endobj
trailer << /Root 1 0 R >>
%%EOF";

const WIDTH: f32 = 1400.0;
const NO_ATTACHMENTS: &str = "This document has no attachments.";

fn harness_sized(size: egui::Vec2, setup: impl FnOnce(&mut MyAppApp) + 'static) -> Harness<'static, MyAppApp> {
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "doc.pdf", None, FIXTURE.to_vec()).unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(6);
    h
}

fn harness(setup: impl FnOnce(&mut MyAppApp) + 'static) -> Harness<'static, MyAppApp> {
    harness_sized(egui::vec2(WIDTH, 900.0), setup)
}

/// The left rail's Page thumbnails button.
fn rail(h: &Harness<'static, MyAppApp>) -> egui::Rect {
    h.get_by_role_and_label(Role::Button, "Page thumbnails").rect()
}

/// The right rail's Bookmarks button.
fn right_rail(h: &Harness<'static, MyAppApp>) -> egui::Rect {
    h.get_by_role_and_label(Role::Button, "Bookmarks").rect()
}

fn side(h: &Harness<'static, MyAppApp>) -> egui::Rect {
    h.get_by_label(NO_ATTACHMENTS).rect()
}

/// The Tools panel's All tools header button.
fn tools(h: &Harness<'static, MyAppApp>) -> egui::Rect {
    h.get_by_label("Expand all tools").rect()
}

fn page(h: &Harness<'static, MyAppApp>) -> egui::Rect {
    h.state().views[0].viewport_rect()
}

/// The x of the divider between the left column and the page.
fn divider_x(h: &Harness<'static, MyAppApp>) -> f32 {
    let page = page(h).left();
    h.get_all_by_label("Resize panels")
        .map(|n| n.rect().center().x)
        .min_by(|a, b| (a - page).abs().total_cmp(&(b - page).abs()))
        .expect("the left column has a divider")
}

/// A first run opens on the page alone. The page thumbnails open on its left and the other panels on its right, one at a
/// time on each side, and closing them gives the page its room back.
#[test]
fn a_panel_opens_in_its_own_column_and_replaces_the_one_there() {
    let mut h = harness(|_| {});
    let alone = page(&h);
    assert!(rail(&h).right() <= alone.left() && right_rail(&h).left() >= alone.right(), "a rail on each side of the page");
    assert!(h.query_by_label("Resize panels").is_none(), "no column is open at first");
    h.set_option("panel", "pages").unwrap();
    h.set_option("left", "open").unwrap();
    h.run_steps(4);
    assert!(rail(&h).right() < page(&h).left() && page(&h).left() > alone.left(), "the thumbnails stand between the rail and the page");
    assert!(tools(&h).left() >= page(&h).right(), "Tools stands after the page");
    h.set_option("panel", "attachments").unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Expand all tools").is_none(), "Attachments took the place of Tools");
    assert!(side(&h).left() >= page(&h).right() && side(&h).right() <= right_rail(&h).left(), "between the page and the right rail");
    h.set_option("panel", "bookmarks").unwrap();
    h.run_steps(4);
    assert!(h.query_by_label(NO_ATTACHMENTS).is_none(), "Bookmarks took the place of Attachments");
    assert_eq!(h.get_all_by_label("Resize panels").count(), 2, "one column on each side");
    for panel in ["bookmarks", "pages"] {
        myapp_ui_egui::side_panels::command(h.state_mut(), &serde_json::json!({"panel": panel, "open": false})).unwrap();
    }
    h.run_steps(4);
    assert_eq!(page(&h), alone);
}

/// A window without room for the page and both columns shows the one opened last, and the other again once there is.
#[test]
fn a_narrow_window_shows_the_column_opened_last() {
    let mut h = harness(|_| {});
    h.set_option("panel", "pages").unwrap();
    h.set_option("panel", "attachments").unwrap();
    h.set_size(egui::vec2(760.0, 700.0));
    h.run_steps(6);
    h.get_by_label(NO_ATTACHMENTS);
    assert_eq!(h.get_all_by_label("Resize panels").count(), 1);
    h.set_size(egui::vec2(WIDTH, 900.0));
    h.run_steps(6);
    h.get_by_label(NO_ATTACHMENTS);
    assert_eq!(h.get_all_by_label("Resize panels").count(), 2);
}

/// The rail and the page bar hide from the View menu's commands, and a button at the page's edge brings each back.
#[test]
fn a_hidden_bar_leaves_a_button_that_brings_it_back() {
    let mut h = harness(|_| {});
    for (command, inside, back) in [("view.icon_rail", "Bookmarks", "Icon rail"), ("view.page_bar", "Current page", "Page bar")] {
        h.get_by_label(inside);
        crate::support::fire_menu(&mut h, command);
        h.run_steps(20);
        assert!(h.query_by_label(inside).is_none(), "{command} hides its bar");
        h.get_by_role_and_label(Role::Button, back).click();
        h.run_steps(20);
        h.get_by_label(inside);
        assert!(h.query_by_role_and_label(Role::Button, back).is_none());
    }
}

/// The page bar's buttons fold into its More menu as the window narrows; none is lost and the page number stays.
#[test]
fn the_page_bars_buttons_fold_into_more_in_a_narrow_window() {
    let mut h = harness(|_| {});
    let named = ["Notes", "Edit", "Save", "Tools"];
    for name in named {
        h.get_by_role_and_label(Role::Button, name);
    }
    h.set_size(egui::vec2(560.0, 700.0));
    h.run_steps(6);
    h.get_by_label("Current page");
    let bar: Vec<&str> = named.into_iter().filter(|name| h.query_by_role_and_label(Role::Button, name).is_some()).collect();
    assert!(bar.len() < named.len(), "the bar has no room for every button");
    h.get_by_role_and_label(Role::Button, "More").click();
    h.run_steps(4);
    for name in named.into_iter().filter(|name| !bar.contains(name)) {
        assert!(h.query_all_by_label(name).next().is_some(), "{name} is in the More menu");
    }
}

#[test]
fn read_mode_shows_the_side_panel_without_tools() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "panel", "attachments").unwrap());
    h.set_option("mode", "read").unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Expand all tools").is_none());
    assert!(side(&h).left() >= page(&h).right() && side(&h).right() <= right_rail(&h).left());
    // The rail closes and opens it there too.
    h.get_by_role_and_label(Role::Button, "Bookmarks").click();
    h.run_steps(4);
    assert!(h.query_by_label(NO_ATTACHMENTS).is_none());
    assert_eq!(crate::support::right(h.state()), Some(myapp_ui_egui::RightPanel::Bookmarks));
    h.get_by_role_and_label(Role::Button, "Bookmarks").click();
    h.run_steps(4);
    assert_eq!(crate::support::right(h.state()), None);
}

#[test]
fn a_dragged_width_is_remembered_across_restarts() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "panel", "attachments").unwrap());
    let before = divider_x(&h);
    let edge = egui::pos2(before, side(&h).center().y);
    h.hover_at(edge);
    h.run_steps(1);
    h.drag_at(edge);
    h.run_steps(1);
    for i in 1..=4 {
        h.hover_at(edge + egui::vec2(10.0 * i as f32, 0.0));
        h.run_steps(1);
    }
    h.drop_at(edge + egui::vec2(40.0, 0.0));
    h.run_steps(3);
    let dragged = divider_x(&h);
    assert!(dragged > before + 20.0, "dragging the divider towards the page widens the panel: {before} -> {dragged}");
    let snapshot = h.state().settings_snapshot();
    let restored = harness(move |app| app.apply_settings(&snapshot));
    let after = divider_x(&restored);
    assert!((after - dragged).abs() <= 1.0, "{dragged} -> {after}");
}

#[test]
fn their_keys_toggle_the_side_panel_and_the_tools_panel() {
    let mut h = harness(|app| {
        app.set_option(&egui::Context::default(), "panel_side", "attachments=left").unwrap();
        app.set_option(&egui::Context::default(), "left", "open").unwrap();
        app.set_option(&egui::Context::default(), "panel", "attachments").unwrap();
    });
    h.get_by_label(NO_ATTACHMENTS);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::K);
    h.run_steps(3);
    assert!(h.query_by_label(NO_ATTACHMENTS).is_none());
    // Ctrl+Shift+K again reopens the panel that was open, not the default.
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::K);
    h.run_steps(3);
    h.get_by_label(NO_ATTACHMENTS);
    assert!(tools(&h).left() > WIDTH / 2.0);
    // Ctrl+Shift+T closes Tools and leaves the side panel alone.
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::T);
    h.run_steps(3);
    assert!(h.query_by_label("Expand all tools").is_none());
    h.get_by_label(NO_ATTACHMENTS);
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::T);
    h.run_steps(3);
    h.get_by_label("Expand all tools");
}

/// The Open… button of the library page names the command by its `@id` row, in the interface
/// language (the way the menus do), not by the English command label (#8960).
#[test]
fn the_open_button_is_in_the_interface_language() {
    if crate::support::skip_without_catalogs("the_open_button_is_in_the_interface_language") {
        return;
    }
    let de = myapp_ui_egui::i18n::Lang::from_code("de").unwrap();
    let expected = {
        myapp_ui_egui::i18n::set_current(de);
        let expected = myapp_ui_egui::i18n::menu_label("file.open", "Open…");
        myapp_ui_egui::i18n::set_current(myapp_ui_egui::i18n::Lang::EN);
        expected
    };
    if expected == "Open…" {
        eprintln!("skipping: German has no @id row for file.open");
        return;
    }
    let mut h = harness(|_| {});
    h.set_option("home", "").unwrap();
    h.set_option("language", "de").unwrap();
    h.run_steps(2);
    assert!(h.query_all_by_label(&expected).next().is_some(), "the Open… button is in the interface language: {expected:?}");
    assert!(h.query_all_by_label("Open…").next().is_none(), "the Open… button is not in English when the translation exists");
}

/// #8526: the page bar's Edit button is the way into Edit a PDF and out of it, by click, key and accessibility action, and
/// after the × closes the panel the button opens it again.
#[test]
fn the_edit_button_opens_and_closes_the_edit_panel() {
    let mut h = harness(|_| {});
    let edit = |h: &mut Harness<'static, MyAppApp>, how: Option<egui::Key>, on: bool| {
        let button = h.get_by_role_and_label(Role::Button, "Edit");
        match how {
            Some(key) => {
                button.focus();
                h.run_steps(2);
                h.key_press(key);
            }
            None => button.click_accesskit(),
        }
        h.run_steps(4);
        assert_eq!(h.state().mode == myapp_ui_egui::Mode::Edit, on);
        assert_eq!(h.query_by_role_and_label(Role::Button, "Close Edit a PDF").is_some(), on);
    };
    for key in [Some(egui::Key::Enter), Some(egui::Key::Space), None] {
        edit(&mut h, key, true);
        edit(&mut h, key, false);
    }
    edit(&mut h, None, true);
    h.get_by_role_and_label(Role::Button, "Close Edit a PDF").click();
    h.run_steps(4);
    assert!(!h.state().left_open(), "the × closes the Edit a PDF panel");
    edit(&mut h, None, true);
}

/// With Edit open, Tools shows the list of tools and Edit comes back: neither button is left without effect.
#[test]
fn tools_and_edit_take_turns_from_the_page_bar() {
    let mut h = harness(|_| {});
    let press = |h: &mut Harness<'static, MyAppApp>, name: &str| {
        h.get_all_by_role_and_label(Role::Button, name).min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).expect(name).click();
        h.run_steps(6);
    };
    for _ in 0..2 {
        press(&mut h, "Edit");
        assert!(h.query_by_label("Expand all tools").is_none(), "Edit has the column");
        press(&mut h, "Tools");
        assert!(h.query_by_label("Expand all tools").is_some(), "Tools shows its list");
    }
}

/// With one menu of the page bar open, one press on another button opens that one's menu.
#[test]
fn one_press_goes_from_one_menu_of_the_page_bar_to_another() {
    let mut h = harness(|_| {});
    let press = |h: &mut Harness<'static, MyAppApp>, name: &str| {
        let at = h.get_by_role_and_label(Role::Button, name).rect().center();
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            h.step();
        }
        h.run_steps(6);
    };
    press(&mut h, "Paper");
    assert!(h.query_by_label("Paper templates…").is_some(), "Paper's menu opens");
    press(&mut h, "Layout");
    assert!(h.query_by_label("Paper templates…").is_none(), "Paper's menu closed");
    press(&mut h, "Paper");
    assert!(h.query_by_label("Paper templates…").is_some(), "one press was enough");
}

/// View ▸ Interface size makes everything larger and brings the usual size back.
#[test]
fn the_interface_grows_and_goes_back_to_its_usual_size() {
    let mut h = harness(|_| {});
    let run = |h: &mut Harness<'static, MyAppApp>, name: &str| {
        crate::support::open_menu(h, "View");
        for label in ["Interface size", name] {
            h.get_by(|n| n.label().as_deref() == Some(label) && n.role() != Role::Label).click();
            h.run_steps(3);
        }
        h.run_steps(3);
        h.ctx.pixels_per_point()
    };
    let usual = h.ctx.pixels_per_point();
    let larger = run(&mut h, "Larger interface");
    assert!(larger > usual);
    assert!(run(&mut h, "Smaller interface") < larger);
    assert_eq!(run(&mut h, "Usual interface size"), usual);
}

/// Settings ▸ Columns: a function stands on the bar it was given, and a panel opens on its side.
#[test]
fn functions_and_panels_go_where_settings_put_them() {
    let mut h = harness(|_| {});
    assert!(right_rail(&h).left() >= page(&h).right());
    h.set_option("bar_left", "bookmarks").unwrap();
    h.set_option("panel_side", "attachments=left").unwrap();
    h.set_option("panel", "attachments").unwrap();
    h.run_steps(6);
    assert!(right_rail(&h).right() <= page(&h).left(), "the button moved to the left");
    assert!(right_rail(&h).right() <= side(&h).left() && side(&h).right() <= page(&h).left(), "the panel opens between the bar and the page");
    let saved = h.state().settings_snapshot();
    let mut again = harness(move |app| app.apply_settings(&saved));
    again.run_steps(4);
    assert!(right_rail(&again).right() <= page(&again).left(), "the arrangement comes back");
}

/// Settings saved before the right rail existed open with it: as the first fixed layout saved them, as the version with
/// its own arrangement did, and with buttons the person had moved, which stay where they are.
#[test]
fn settings_of_an_earlier_version_open_with_both_rails() {
    let left = serde_json::json!(["bookmarks", "pages", "search", "comments", "more-panels", "quick-tools"]);
    let top = serde_json::json!(["focus", "notes", "layout", "split", "edit", "paper", "save", "file", "tools"]);
    let first = serde_json::json!({"left": "Comments", "right": "Notes", "left_width": 300.0, "right_width": null, "rail": true, "page_bar": true});
    let arranged = |left: &serde_json::Value, top: &serde_json::Value| {
        serde_json::json!({"left": "bookmarks", "right": null, "rail": true, "page_bar": true,
            "arrangement": {"left": left, "right": [], "top": top, "right_panels": ["notes", "tools"]}})
    };
    let moved = serde_json::json!(["quick-tools", "bookmarks", "pages", "search", "more-panels"]);
    let moved_top = serde_json::json!(["comments", "notes", "paper", "tools"]);
    for (case, columns) in [("first", first), ("usual", arranged(&left, &top)), ("moved", arranged(&moved, &moved_top))] {
        let mut settings = serde_json::to_value(crate::control::new_app().settings_snapshot()).unwrap();
        settings["panels"]["columns"] = columns;
        let settings: myapp_ui_egui::settings::MyAppSettings = serde_json::from_value(settings).unwrap();
        let h = harness(move |app| app.apply_settings(&settings));
        let page = page(&h);
        for name in ["Bookmarks", "Form fields", "Attachments", "Tags"] {
            let button = h.get_by_role_and_label(Role::Button, name).rect();
            assert!(button.left() >= page.right(), "{case}: {name} stands on the right rail");
        }
        assert!(rail(&h).right() <= page.left(), "{case}: the thumbnails stay on the left");
        assert!(h.query_by_role_and_label(Role::Button, "More panels").is_none(), "{case}");
        let comments = h.get_by_role_and_label(Role::Button, "Comments").rect();
        assert_eq!(comments.bottom() <= page.top(), case == "moved", "{case}: a button on the page bar stays there");
    }
}
