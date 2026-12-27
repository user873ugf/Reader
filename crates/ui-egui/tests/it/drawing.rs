//! The Drawing panel: the drawings of each page as layers, shown, locked, renamed, grouped, ordered and recoloured from
//! the list, and no sign of the comments a PDF may carry.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use myapp_render::Annotation;
use myapp_ui_egui::MyAppApp;

use crate::support::AppHarness as _;

/// Two pages: a square under a circle and a sticky note on the first, a line on the second.
const PAGES: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [5 0 R 6 0 R 7 0 R] >> endobj
4 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Annots [8 0 R] >> endobj
5 0 obj << /Type /Annot /Subtype /Square /Rect [20 20 120 100] /C [1 0 0] /BS << /W 2 >> >> endobj
6 0 obj << /Type /Annot /Subtype /Circle /Rect [80 60 180 140] /C [0 0 1] /BS << /W 2 >> >> endobj
7 0 obj << /Type /Annot /Subtype /Text /Rect [250 150 270 170] /T (Ana) /Contents (Is this right?) >> endobj
8 0 obj << /Type /Annot /Subtype /Line /Rect [20 20 120 60] /L [20 20 120 60] /C [0 0.5 0] >> endobj
trailer << /Root 1 0 R >>
%%EOF";

type H = Harness<'static, MyAppApp>;

fn harness() -> H {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            let ctx = egui::Context::default();
            app.set_option(&ctx, "language", "en").unwrap();
            app.open_bytes(&ctx, "drawings.pdf", None, PAGES.to_vec()).expect("opens");
            app.set_option(&ctx, "panel", "comments").unwrap();
            app
        }
    });
    h.run_steps(6);
    h
}

fn drawings(h: &H) -> Vec<Annotation> {
    let app = h.state();
    let mut all = app.session.get(app.views[0].id).unwrap().info.annotations.clone();
    all.sort_by_key(|a| (a.page, a.index));
    all
}

fn selected(h: &H) -> Vec<(usize, usize)> {
    let mut keys = h.state().views[0].session.comments.selection();
    keys.sort_unstable();
    keys
}

fn row<'a>(h: &'a H, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(Role::TreeItem, label)
}

/// The layers in the list, from the front one down.
fn listed(h: &H) -> Vec<String> {
    let mut rows: Vec<(f32, String)> = h
        .query_all_by_role(Role::TreeItem)
        .filter_map(|n| Some((n.rect().top(), n.accesskit_node().label()?)))
        .filter(|(_, label)| ["Rectangle", "Oval", "Line", "Page 1", "Page 2"].contains(&label.as_str()))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, label)| label).collect()
}

#[test]
fn the_layers_are_listed_by_page_with_the_front_one_first_and_no_comments() {
    let h = harness();
    assert_eq!(listed(&h), ["Page 1", "Oval", "Rectangle", "Page 2", "Line"]);
    assert!(h.query_by_label_contains("Is this right?").is_none(), "a sticky note of another program is not shown");
    assert!(h.query_by_label_contains("Ana").is_none(), "nor its author");
    assert!(drawings(&h).iter().any(|a| a.contents.as_deref() == Some("Is this right?")), "and it stays in the document");
}

#[test]
fn a_layer_chosen_in_the_list_is_selected_on_the_page_and_the_other_way_round() {
    let mut h = harness();
    row(&h, "Rectangle").click();
    h.run_steps(3);
    assert_eq!(selected(&h), [(0, 0)]);
    h.set_option("comment", "1:2").unwrap();
    h.run_steps(3);
    assert!(row(&h, "Oval").accesskit_node().is_selected().unwrap_or_default());
    // A page's row takes the view there.
    row(&h, "Page 2").click();
    h.run_steps(20);
    assert_eq!(h.state().views[0].current(), 1);
}

#[test]
fn arranging_a_layer_from_its_menu_changes_the_order_and_keeps_it_selected() {
    let mut h = harness();
    row(&h, "Rectangle").click();
    h.run_steps(3);
    row(&h, "Rectangle").click_secondary();
    h.run_steps(3);
    h.get_by_role_and_label(Role::MenuItem, "Arrange").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::MenuItem, "Bring to front").click();
    h.run_steps(4);
    assert_eq!(listed(&h)[..3], ["Page 1", "Rectangle", "Oval"]);
    let first: Vec<String> = drawings(&h).into_iter().filter(|a| a.page == 0 && a.subtype != "Text").map(|a| a.subtype).collect();
    assert_eq!(first, ["Circle", "Square"], "the file draws the square last");
    assert_eq!(selected(&h), [(0, 1)], "the square is still the one selected");
}

#[test]
fn hiding_and_locking_a_layer_keep_it_from_the_page() {
    let mut h = harness();
    for (label, on) in [("Hide", true), ("Show", false)] {
        row(&h, "Oval").click_secondary();
        h.run_steps(3);
        h.get_by_role_and_label(Role::MenuItem, label).click();
        h.run_steps(4);
        assert_eq!(drawings(&h)[1].hidden, on, "{label}");
        assert!(listed(&h).contains(&"Oval".to_owned()), "a hidden layer stays in the list");
    }
    row(&h, "Oval").click_secondary();
    h.run_steps(3);
    h.get_by_role_and_label(Role::MenuItem, "Lock").click();
    h.run_steps(4);
    assert!(drawings(&h)[1].locked);
    row(&h, "Oval").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Drawing");
    h.key_press(egui::Key::Delete);
    h.run_steps(4);
    assert!(drawings(&h).iter().any(|a| a.subtype == "Circle"), "a locked layer is not deleted");
}

#[test]
fn layers_are_grouped_and_duplicated_and_undone_in_one_step() {
    let mut h = harness();
    row(&h, "Oval").click();
    h.run_steps(3);
    row(&h, "Rectangle").click_modifiers(egui::Modifiers::COMMAND);
    h.run_steps(3);
    assert_eq!(selected(&h), [(0, 0), (0, 1)]);
    h.get_by_role_and_label(Role::Button, "Group layers").click();
    h.run_steps(4);
    let groups: Vec<Option<String>> = drawings(&h).into_iter().filter(|a| a.page == 0 && a.subtype != "Text").map(|a| a.layer_group).collect();
    assert!(groups.iter().all(|g| g.is_some() && *g == groups[0]), "{groups:?}");
    let name = groups[0].clone().unwrap();
    row(&h, &name);

    h.get_by_role_and_label(Role::Button, "Duplicate layers").click();
    h.run_steps(4);
    assert_eq!(drawings(&h).iter().filter(|a| a.page == 0 && a.subtype != "Text").count(), 4);
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert_eq!(drawings(&h).iter().filter(|a| a.page == 0 && a.subtype != "Text").count(), 2, "one step takes both copies back");
    assert!(h.execute("edit.undo"));
    h.run_steps(4);
    assert!(drawings(&h).iter().all(|a| a.layer_group.is_none()));
}

#[test]
fn the_button_over_the_list_deletes_the_selected_layer() {
    let mut h = harness();
    row(&h, "Rectangle").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Delete layers").click();
    h.run_steps(4);
    assert_eq!(listed(&h), ["Page 1", "Oval", "Page 2", "Line"]);
}
