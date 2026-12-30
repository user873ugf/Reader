//! The page view's scroll bar: thin, over the page, and taking no room from it. Dragging it is checked in `viewer`.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_ui_egui::MyAppApp;

/// The app over six 300×200 pt pages, shown continuously at 300 %: 3600 pt of content in a 900 pt
/// window, so the vertical scroll bar is always on screen (and 900 < 1400 keeps the horizontal one off).
fn harness() -> Harness<'static, MyAppApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "pages.pdf", None, crate::support::fixtures::pdf_pages(6)).unwrap();
            app.set_option(&egui::Context::default(), "continuous", "on").unwrap();
            app.set_option(&egui::Context::default(), "zoom", "300").unwrap();
            app
        }
    });
    crate::support::settle(&mut h);
    h.run_steps(5);
    h
}

/// The vertical scroll bar's track, from the access tree: the bar's clickable rect, whose width is
/// the bar's drawn width.
fn vertical_bar(h: &Harness<'static, MyAppApp>) -> egui::Rect {
    h.get_by_role_and_label(egui::accesskit::Role::ScrollBar, "Vertical scroll bar").rect()
}

/// The bar stands thin over the page and takes no room from it.
#[test]
fn the_vertical_scroll_bar_stands_over_the_page() {
    let h = harness();
    let (track, view) = (vertical_bar(&h), h.state().views[0].viewport_rect());
    assert!(view.contains_rect(track), "{track:?} in {view:?}");
    assert!(track.width() < 14.0, "a thin bar: {track:?}");
}
