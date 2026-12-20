//! The page navigation panel: the view controls (page box, page stepping, history, zoom, fit, rotation, page display
//! and where the panel sits) for the active document, as a column at a side of the window or a bar across the page.

use craft::behavior::kurbo::Size;
use craft::behavior::{DockSide, IconId};
use craft::pages::PageDisplay;
use craft::theme::TypeRole;
use craft::ui::buttons::{IconButton, ToggleButton};
use craft::ui::contract::{Bind, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::Text;
use craft::ui::layout_components::Stack;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::env::{Overrides, ThemeScope, with_env};
use craft::ui::runtime::{env::Env, focus};
use craft::ui::text::{TextField, ZoomField, ZoomScale};
use egui::Ui;

use crate::MyAppApp;

/// How large the page navigation controls are (Settings › General › Page navigation size). The interface has no
/// control size above its standard one, so the controls are the standard size or smaller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavSize {
    /// Small controls in the interface's dense spacing.
    Small,
    /// The interface's own size.
    #[default]
    Normal,
}

impl NavSize {
    pub const ALL: [Self; 2] = [Self::Small, Self::Normal];

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Normal => "normal",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == name)
    }

    /// The bar's height against the normal one: the dense small control against the standard one.
    fn factor(self) -> f32 {
        match self {
            Self::Small => 0.75,
            Self::Normal => 1.0,
        }
    }
}

/// Shows `body` at the page navigation's size.
fn sized(size: NavSize, ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    match size {
        NavSize::Normal => body(ui),
        NavSize::Small => {
            let mut body = Some(body);
            Stack::new().theme(ThemeScope::new().density(craft::theme::Size::Compact)).show(ui, |ui, _| {
                if let Some(body) = body.take() {
                    with_env(ui, |o: &mut Overrides| o.size = Some(craft::theme::ControlSize::Sm), body);
                }
            });
        }
    }
}

/// The controls a column lists, top to bottom: the page box, the page position, four stepping buttons, the zoom field,
/// zoom in and out, full screen, fit, rotate, the page display menu and the row of placement buttons.
const COLUMN_CONTROLS: f32 = 14.0;

/// The body height of the bar across the page: one row of controls at `size` and the room around it.
pub(crate) fn bar_height(ui: &Ui, size: NavSize) -> f32 {
    let env = Env::of(ui);
    env.tokens.size.rail.button.max(env.tokens.size.control.md) * size.factor() + 2.0 * ui.spacing().item_spacing.y
}

/// The height a column of the controls `width` wide takes at `size`, for the dock to size its group.
pub(crate) fn column_height(ui: &Ui, _width: f32, size: NavSize) -> f32 {
    let env = Env::of(ui);
    let row = env.tokens.size.rail.button.max(env.tokens.size.control.md) * size.factor();
    COLUMN_CONTROLS * (row + ui.spacing().item_spacing.y) + env.tokens.typography.caption.size
}

/// Shows the controls as a column in the rail's footer, where a narrow window folds the page navigation panel.
pub(crate) fn show_column(app: &mut MyAppApp, ui: &mut Ui) {
    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| controls(app, ui, false));
}

/// Shows the page navigation panel in `rect`: a column when the panel is taller than wide (docked at a side), else a
/// row (docked above or below the page, or floating wide). Either scrolls when the room is short, so every control
/// stays reachable. Nothing without an active document or a current page to view.
/// A bar's controls start at its start, or sit in its middle when Settings › General › Centre the page navigation bar
/// is on.
pub(crate) fn show_in(app: &mut MyAppApp, ui: &mut Ui, rect: egui::Rect) {
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Center)));
    let size = app.navigation_size;
    if rect.width() > rect.height() {
        let centred = app.navigation_centred;
        let width_id = ui.make_persistent_id("page-navigation-bar-width");
        egui::ScrollArea::horizontal().id_salt("page-navigation-bar").auto_shrink([false, true]).show(&mut ui, |ui| {
            ui.horizontal_centered(|ui| {
                // The controls' width from the last pass sets the room before them that centres them.
                let last: f32 = ui.ctx().data(|d| d.get_temp(width_id)).unwrap_or(0.0);
                let room = if centred { ((rect.width() - last) / 2.0).max(0.0) } else { 0.0 };
                if room > 0.0 {
                    ui.add_space(room);
                }
                let start = ui.cursor().left();
                sized(size, ui, |ui| {
                    ui.horizontal_centered(|ui| controls(app, ui, true));
                });
                let width = ui.min_rect().right() - start;
                if (width - last).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(width_id, width));
                    ui.ctx().request_repaint();
                }
            });
        });
    } else {
        egui::ScrollArea::vertical().id_salt("page-navigation-column").auto_shrink([false, true]).show(&mut ui, |ui| {
            sized(size, ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| controls(app, ui, false));
            });
        });
    }
}

fn controls(app: &mut MyAppApp, ui: &mut Ui, top: bool) {
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let page_count = doc.info.pages.len();
    let labels: Vec<String> = doc.info.pages.iter().map(|p| p.label.clone()).collect();
    let on_left = crate::side_panels::navigation_place(&app.dock) == crate::side_panels::NavPlace::Left;
    let rail_on_right = app.rail_side == DockSide::End;
    let Some(view) = app.views.get_mut(index) else { return };
    let current = view.current();
    // Without a current page there is nothing to view or zoom.
    let Some(page) = doc.info.pages.get(current) else { return };
    let page_size = Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0)));

    if top {
        // Keep the way back in the visible start of the row even at a narrow window width.
        let icon = if rail_on_right { "panel_right" } else { "panel_left" };
        IconButton::command(IconId::new(icon), "view.rail.in_rail").show(ui);
    }

    let (field_size, caption_size) = {
        let env = Env::of(ui);
        // The page box takes the rail's whole width, as the zoom field does, so a four-digit page number fits.
        let width = if top { env.tokens.size.rail.button } else { ui.available_width() };
        (egui::vec2(width, env.tokens.size.control.md), env.tokens.typography.caption.size)
    };
    // Taken once, in the pass that shows the field, also while the field is not focused.
    let reselect = std::mem::take(&mut view.page_input_reselect);
    let input_id = view.page_input_id();
    let (field_rect, _) = ui.allocate_exact_size(field_size, egui::Sense::hover());
    let focus_page = ui.ctx().data_mut(|data| data.remove_temp::<bool>(input_id.with("rail-placement-focus"))).unwrap_or_default();
    let page_field =
        TextField::new("Current page", Bind::bound(&mut view.page_input)).id(input_id).centred().select_on_focus().select_all(reselect).submits();
    let page_field = if focus_page { page_field.request_focus(focus::FocusRequest::Take) } else { page_field };
    let edit = page_field.show_at(ui, field_rect);
    if !edit.events.is_empty() {
        view.page_input_draft = true;
    }
    if edit.submitted {
        let typed = view.page_input.clone();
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
        view.page_input = view.current_page_label(labels.get(view.current()).map(String::as_str));
    }

    let label = labels.get(current).map_or("", String::as_str);
    // Out of range (an empty document) reads "Page 0 of 0", never past the end.
    let shown = if current < page_count { current + 1 } else { page_count };
    let of = crate::i18n::fmt(crate::i18n::t("Page {p} of {n}"), &[("p", &shown.to_string()), ("n", &page_count.to_string())]);
    let position = super::page_position(current, page_count, label);
    // "1488/1500" has no space to wrap at and is wider than the rail: it breaks after the slash instead.
    let one_line =
        ui.fonts_mut(|fonts| fonts.layout_no_wrap(position.clone(), egui::FontId::proportional(caption_size), egui::Color32::PLACEHOLDER).size().x);
    if top {
        Text::new(position).role(TypeRole::Caption).tooltip(of).show(ui);
    } else {
        let position = if one_line > ui.available_width() { position.replacen('/', "/\n", 1) } else { position };
        ui.vertical_centered(|ui| Text::new(position).role(TypeRole::Caption).tooltip(of).show(ui));
    }

    IconButton::command(IconId::new("chevron_left"), "view.previous_view").show(ui);
    IconButton::command(IconId::new("chevron_right"), "view.next_view").show(ui);
    IconButton::command(IconId::new("chevron_up"), "view.previous_page").show(ui);
    IconButton::command(IconId::new("chevron_down"), "view.next_page").show(ui);

    // The percent suffix and three digits need the rail's full width, not an icon button's width.
    // In a row the field takes a fixed width, not what is left.
    let zoom_width = if top { field_size.x * 1.75 } else { ui.available_width() };
    let zoom_size = egui::vec2(zoom_width, field_size.y);
    let (zoom_rect, _) = ui.allocate_exact_size(zoom_size, egui::Sense::hover());
    let field = ZoomField::new("Zoom", view.canvas_view(), page_size).scale(ZoomScale::Points).show_at(ui, zoom_rect);
    if let Some(edited) = field.view.committed() {
        view.apply_canvas_view(edited);
    }

    IconButton::command(IconId::new("zoom_in"), "view.zoom.in").show(ui);
    IconButton::command(IconId::new("zoom_out"), "view.zoom.out").show(ui);
    ToggleButton::command("view.full_screen").icon(IconId::new("monitor")).icon_only().show(ui);
    IconButton::command(IconId::new("maximize_2"), "view.fit_toggle").label(crate::commands::control_label("view.fit_toggle")).show(ui);
    IconButton::command(IconId::new("rotate_cw"), "view.rotate.cw").show(ui);

    // The rows' marks come from the commands' checked state (the catalog), not from here.
    let display_icon = if view.view.display == PageDisplay::Single { "file-text" } else { "columns-2" };
    let display = IconButton::new(IconId::new(display_icon)).label("Page display").popup(PopupKind::Menu).show(ui);
    Menu::new("Page display").opened_by(&display.response, Trigger::Press).show(ui, |ui, _| {
        for command in [
            "view.layout.single",
            "view.layout.two_up",
            "view.continuous",
            "view.page_gaps",
            "view.layout.cover",
            "view.fit_width_scrolling",
            "view.fit_one_page",
            "view.zoom.actual_size",
            "view.zoom.page_level",
            "view.fit_visible",
            "view.read_mode",
            "view.full_screen",
        ] {
            MenuItem::command(command).show(ui);
        }
    });

    if !top {
        // Share one footer row so the additional action does not crowd the scrollable rail buttons.
        let (icon, side_command) = if on_left { ("panel_right", "view.navigation.right") } else { ("panel_left", "view.navigation.left") };
        let row_height = Env::of(ui).tokens.size.control.md;
        let (row, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_height), egui::Sense::hover());
        let left = egui::Rect::from_min_max(row.min, egui::pos2(row.center().x, row.bottom()));
        let right = egui::Rect::from_min_max(egui::pos2(row.center().x, row.top()), row.max);
        IconButton::command(IconId::new(icon), side_command).show_at(ui, left);
        IconButton::command(IconId::new("rows-3"), "view.navigation.top").show_at(ui, right);
    }
}
