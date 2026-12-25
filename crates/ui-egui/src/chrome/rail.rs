//! The icon rail at the window's left edge: the panels of the left column on top, the page's tools below them.

use std::num::NonZeroU8;

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::IconButton;
use craft::ui::contract::{PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::layout_components::Stack;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::env::Env;
use egui::Ui;

use crate::side_panels::{LEFT, PanelId, panel_shows, side_icon, side_label};
use crate::{Mode, MyAppApp, RightPanel};

/// The panels with a button of their own; the rest of [`LEFT`] are in the More menu.
const BUTTONS: usize = 4;
/// Their rows: one each, and the More menu's.
const ROWS: NonZeroU8 = NonZeroU8::MIN.saturating_add(BUTTONS as u8);

/// Whether the rail has anything to show: a document's panels, or its tools.
pub(super) fn visible(app: &MyAppApp) -> bool {
    app.active.is_some() && !(app.mode == Mode::AllTools && app.all_tools_full) && (tools(app) || panels(app)) && {
        // A document that hides the window's controls keeps the tools on its pages.
        app.columns.is_open(PanelId::Toolbar)
    }
}

fn panels(app: &MyAppApp) -> bool {
    !app.hidden_interface().window_ui
}

fn tools(app: &MyAppApp) -> bool {
    let organizing = app.active.and_then(|index| app.views.get(index)).is_some_and(|view| view.organize);
    !app.hotbar_hidden() && !organizing
}

fn command(panel: RightPanel) -> CommandRef {
    CommandRef::with_params(crate::menus::PANEL, serde_json::json!({ "panel": PanelId::from(panel).name() }))
}

/// Shows the rail in the room of `ui`.
pub(super) fn show(app: &mut MyAppApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Center)));
    let ui = &mut ui;
    if panels(app) {
        // An options bar on its side: its buttons take a toolbar's icon size and the arrow keys move along them.
        Bar::new(tl!("Panels"), BarKind::Options).rows(ROWS).show(ui, |ui, _| {
            for panel in LEFT.into_iter().take(BUTTONS).filter_map(PanelId::side) {
                let button = IconButton::command(IconId::new(side_icon(panel)), command(panel));
                button.label(side_label(panel)).selected(panel_shows(app, panel)).show(ui);
            }
            more(app, ui);
        });
        let [r, g, b, a] = Env::of(ui).tokens.color.line.divider.0;
        let line = egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(r, g, b, a));
        ui.painter().hline(rect.x_range(), ui.cursor().top(), line);
    }
    if tools(app) {
        // The tools take the rest of the window's height: they scroll in it and the rail's foot stays in view.
        let rest = rect.with_min_y(ui.cursor().top().min(rect.bottom()));
        Stack::new().show_at(ui, rest, |ui, _| crate::hotbar::show_rail(app, ui));
    }
}

/// The panels without a button of their own, with a mark on the ones the document has something for.
fn more(app: &MyAppApp, ui: &mut Ui) {
    // The Accessibility Checker is listed once the document has a report, and Compare while it shows; their commands
    // open them.
    let checked = app.active_ids().is_some_and(|(_, id)| app.a11y.report.as_ref().is_some_and(|(doc, _)| *doc == id));
    let listed: Vec<RightPanel> = LEFT
        .into_iter()
        .skip(BUTTONS)
        .filter_map(PanelId::side)
        .filter(|panel| match panel {
            RightPanel::Accessibility => checked || panel_shows(app, *panel),
            RightPanel::Compare => panel_shows(app, *panel),
            _ => true,
        })
        .collect();
    let open = listed.iter().any(|panel| panel_shows(app, *panel));
    let marked = listed.iter().any(|panel| crate::commands::catalog::has_content(app, *panel));
    let label = if marked { tl!("More panels, with content") } else { tl!("More panels") };
    let button = IconButton::new(IconId::new("more")).label(label).selected(open).popup(PopupKind::Menu).show(ui);
    if marked {
        let radius = ui.spacing().item_spacing.x.min(6.0) / 2.0;
        let at = button.response.rect.right_top() + egui::vec2(-2.0 * radius, 2.0 * radius);
        ui.painter().circle_filled(at, radius, ui.visuals().hyperlink_color);
    }
    Menu::new(tl!("More panels")).opened_by(&button.response, Trigger::Press).show(ui, |ui, _| {
        for panel in &listed {
            MenuItem::command(command(*panel)).label(side_label(*panel)).show(ui);
        }
    });
}
