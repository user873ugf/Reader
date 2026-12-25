//! The page bar, one line above the document: its name, the page and zoom controls in the middle, and the buttons of the
//! functions the person keeps there ([`Arrangement`](super::functions::Arrangement)).
//!
//! Every button fits at every window width: on a narrower bar the labels go first, then the last buttons move into the
//! "More" menu at the end.

use craft::behavior::IconId;
use craft::behavior::kurbo::Size;
use craft::theme::TypeRole;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Bind, Props as _, Show as _};
use craft::ui::display::{Elide, Text};
use craft::ui::runtime::{env::Env, focus};
use craft::ui::text::{TextField, ZoomField, ZoomScale};
use egui::Ui;

use super::functions::{self, Face};
use crate::MyAppApp;

/// The page box's width: room for a four-digit number.
const PAGE_FIELD: f32 = 48.0;
/// The zoom field's: three digits and the percent sign.
const ZOOM_FIELD: f32 = 66.0;
/// The room of the page count after the page box.
const POSITION: f32 = 40.0;
/// Previous and next page, zoom out and in.
const PAGING_BUTTONS: f32 = 4.0;
/// The room the document's name keeps while the buttons show their labels.
const TITLE: f32 = 140.0;

/// Shows the bar for the active document; nothing without one.
pub(super) fn show(app: &mut MyAppApp, ui: &mut Ui) {
    let Some((index, id)) = app.active_ids() else { return };
    let title = crate::canvas::tab_label(app, index).unwrap_or_default();
    let has_pages = app.session.get(id).is_some_and(|doc| !doc.info.pages.is_empty());
    let (side, margin, gap) = {
        let env = Env::of(ui);
        (env.tokens.size.control.md, env.tokens.space.pad.regular, env.tokens.space.gap.tight)
    };
    let bar = ui.max_rect().shrink2(egui::vec2(margin, 0.0));
    // A document that hides the tool bars keeps its page and zoom controls.
    let items = if app.hidden_interface().toolbar { Vec::new() } else { app.columns.arrangement.top.clone() };
    let paging = if has_pages { PAGING_BUTTONS * side + PAGE_FIELD + ZOOM_FIELD + POSITION + 7.0 * gap } else { 0.0 };
    let line = egui::Layout::left_to_right(egui::Align::Center);
    let labels: f32 = items.iter().map(|item| functions::labelled_width(ui, *item) + gap).sum();
    let step = side + gap;
    // The page controls stand in the middle of the bar while the buttons leave them the room, else as near it as they fit.
    let half = (bar.width() - paging) / 2.0;
    let labelled = labels + margin <= half && half >= TITLE;
    let room = if labelled { half } else { half.max(bar.width() - paging - TITLE.min(bar.width() * 0.12)) };
    let fit = (room / step).floor().max(0.0) as usize;
    let shown = if labelled || fit >= items.len() { items.len() } else { fit.saturating_sub(1) };
    let buttons = match (labelled, shown < items.len()) {
        (true, _) => labels,
        (false, more) => (shown + usize::from(more)) as f32 * step,
    };
    let paging_left = (bar.center().x - paging / 2.0).min(bar.right() - buttons - margin - paging).max(bar.left());

    let title_rect = egui::Rect::from_min_max(bar.min, egui::pos2((paging_left - margin).max(bar.left()), bar.bottom()));
    if title_rect.width() > side {
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("page-bar-title").max_rect(title_rect).layout(line));
        Text::new(title).role(TypeRole::Label).elide(Elide::End).show(&mut ui);
    }
    if has_pages {
        let rect = egui::Rect::from_x_y_ranges(paging_left..=paging_left + paging, bar.y_range());
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("page-bar-paging").max_rect(rect).layout(line));
        ui.spacing_mut().item_spacing.x = gap;
        paging_controls(app, &mut ui, side);
    }
    let rect = bar.with_min_x((bar.right() - buttons).max(bar.left()));
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("page-bar-buttons").max_rect(rect).layout(line));
    ui.spacing_mut().item_spacing.x = gap;
    let face = if labelled { Face::Labelled } else { Face::Icon };
    let (kept, dropped) = items.split_at(shown);
    for item in kept {
        functions::button(app, &mut ui, *item, face);
    }
    if !dropped.is_empty() {
        functions::overflow(app, &mut ui, dropped);
    }
}

/// Previous page, the page box and the page count, next page; zoom out, the zoom box, zoom in.
fn paging_controls(app: &mut MyAppApp, ui: &mut Ui, side: f32) {
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let page_count = doc.info.pages.len();
    let Some(view) = app.views.get_mut(index) else { return };
    let current = view.current();
    // Without a current page there is nothing to view or zoom.
    let Some(page) = doc.info.pages.get(current) else { return };
    let page_size = Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0)));

    IconButton::command(IconId::new("chevron_left"), "view.previous_page").show(ui);
    // Taken once, in the pass that shows the field, also while the field is not focused.
    let reselect = std::mem::take(&mut view.page_input_reselect);
    let input_id = view.page_input_id();
    let (field_rect, _) = ui.allocate_exact_size(egui::vec2(PAGE_FIELD, side), egui::Sense::hover());
    let edit = TextField::new("Current page", Bind::bound(&mut view.page_input))
        .id(input_id)
        .centred()
        .select_on_focus()
        .select_all(reselect)
        .submits()
        .show_at(ui, field_rect);
    if !edit.events.is_empty() {
        view.page_input_draft = true;
    }
    if edit.submitted {
        let typed = view.page_input.clone();
        let labels: Vec<String> = doc.info.pages.iter().map(|p| p.label.clone()).collect();
        view.go_to_typed(&typed, &labels);
        view.page_input_draft = false;
    }
    if edit.escaped {
        view.page_input_draft = false;
    }
    // Navigation updates the box, never text being typed into it: the field keeps the focus after Enter, and its
    // focus is on its text part, which counts as the field.
    if !(view.page_input_draft && focus::is_focused(ui.ctx(), edit.response.id)) {
        view.page_input_draft = false;
        view.page_input = view.current_page_label(doc.info.pages.get(view.current()).map(|p| p.label.as_str()));
    }

    // Out of range (an empty document) reads "Page 0 of 0", never past the end.
    let shown = if current < page_count { current + 1 } else { page_count };
    let of = crate::i18n::fmt(crate::i18n::t("Page {p} of {n}"), &[("p", &shown.to_string()), ("n", &page_count.to_string())]);
    let position = super::page_position(current, page_count, &page.label);
    Text::new(position).role(TypeRole::Caption).tooltip(of).show(ui);
    IconButton::command(IconId::new("chevron_right"), "view.next_page").show(ui);

    IconButton::command(IconId::new("minus"), "view.zoom.out").show(ui);
    let (zoom_rect, _) = ui.allocate_exact_size(egui::vec2(ZOOM_FIELD, side), egui::Sense::hover());
    let field = ZoomField::new("Zoom", view.canvas_view(), page_size).scale(ZoomScale::Points).show_at(ui, zoom_rect);
    if let Some(edited) = field.view.committed() {
        view.apply_canvas_view(edited);
    }
    IconButton::command(IconId::new("plus"), "view.zoom.in").show(ui);
}
