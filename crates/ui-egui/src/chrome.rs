//! Window composition: the title bar, the page bar, the icon rail and the columns around the page area.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::menu::ThemeChoice;
use craft::theme::ModeChoice;
use craft::ui::buttons::{CommandSearch, IconButton};
use craft::ui::contract::{Bind, Gap, Outcome as _, Props as _, Show as _, ShowContainer as _};
use craft::ui::layout_components::Stack;
use craft::ui::menu::{HelpEntry, Menu, MenuItem};
use craft::ui::patterns::panels::CommandPalette;
use craft::ui::popover::DropVeil;
use craft::ui::runtime::env::{Env, WindowKey};
use craft::ui::shell::{AppShell, Slot, TitleBar};
use myapp_engine::catalog::{Availability, TOOL_GROUPS};

use crate::panes::Place;
use crate::{MyAppApp, side_panels};

pub(crate) mod doc_tabs;
pub(crate) mod functions;
mod page_bar;
mod rail;

pub(crate) const HOME_ICON: &str = "library";

/// Compose the window: the title bar, the page bar, the icon rail, and the columns with the pages between them.
///
/// The shell carries out every screen-mode change; the mode it ends the pass with goes back to the
/// app, which does the presentation work in one place.
pub(crate) fn shell(app: &mut MyAppApp, ui: &mut egui::Ui) {
    // Production's dialogs end with their buttons: no close x in the title row.
    craft::ui::dialog::set_close_button(ui.ctx(), false);
    let hidden = app.hidden_interface();
    let page_bar = app.active.is_some()
        && app.columns.is_open(side_panels::PanelId::Navigation)
        && !hidden.window_ui
        && !(app.mode == crate::Mode::AllTools && app.all_tools_full);
    let [left, right] = [functions::Bar::Left, functions::Bar::Right].map(|bar| rail::visible(app, bar));
    let out = AppShell::new(WindowKey::main())
        .toast_alignment(egui::Align2::CENTER_BOTTOM)
        .screen_mode(Bind::given(app.screen_mode))
        // A presentation shows the page and nothing else, so no reveal brings the bars back.
        .allow_reveal(false)
        // macOS with a right-to-left system language puts the traffic lights at the right: the title bar mirrors
        // with them, Home beside the lights and the tabs reading from the right (production 4448ee940).
        .title_follows_lights(true)
        .title_bar(|ui, _, app: &mut MyAppApp| title_bar(app, ui))
        .top(Slot::new("page-bar").visible(page_bar).label(tl!("Page bar")), |ui, _, app: &mut MyAppApp| page_bar::show(app, ui))
        .start(Slot::new("rail").visible(left).label(tl!("Icon rail")), |ui, _, app: &mut MyAppApp| rail::show(app, ui, functions::Bar::Left))
        .end(Slot::new("rail-end").visible(right).label(tl!("Right icon rail")), |ui, _, app: &mut MyAppApp| {
            rail::show(app, ui, functions::Bar::Right);
        })
        .body(|ui, _, app: &mut MyAppApp| window_body(app, ui))
        .show(ui, app);
    // PLAN: assumed `set_screen_mode(&mut self, ScreenMode)` (pdf-shell-w8)
    app.set_screen_mode(out.screen_mode);
}

/// The columns and the pages, under the veil that shows files held over the window. Files dropped on the window open as
/// documents; the Combine files tab takes its own through its veil.
fn window_body(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let mut dropped = None;
    let pages = side_panels::panel_shows(app, crate::RightPanel::Pages)
        && !app.modal_open()
        && !app.palette_open
        && !app.full_screen_document()
        && !app.hidden_interface().window_ui
        && !(app.mode == crate::Mode::AllTools && app.all_tools_full);
    let positional = app.active_ids().is_some_and(|(index, id)| {
        app.session.get(id).is_some_and(|doc| {
            doc.allows_assembly() && app.views.get(index).is_some_and(|view| view.organize || (pages && doc.read_only_reason.is_none()))
        })
    });
    let veil = DropVeil::new(tl!("Drop to open the files"));
    // Pages thumbnails need a position too, before the window fallback can open the files.
    let veil = if positional { veil.positional() } else { veil };
    let _ = veil.show_with_files(ui, |ui, files| {
        if let Some(files) = files {
            dropped = Some(files.files.clone());
        }
        side_panels::dock(app, ui);
    });
    if app.palette_open {
        let entries = palette_entries(app, &ui.ctx().clone());
        CommandPalette::new(tl!("Find tools and commands"), &entries, Bind::bound(&mut app.palette_open)).show(ui);
    }
    if let Some(files) = dropped
        && !app.combine_showing()
    {
        // While the page grid shows, it takes files dropped anywhere in the window: one let go off the grid goes
        // in after the last page, as there is no gap under the pointer to say where.
        let grid = app.active_ids().filter(|(_, id)| app.session.get(*id).is_some_and(|doc| doc.allows_assembly())).map(|(index, _)| index);
        match grid.and_then(|index| app.views.get_mut(index)).filter(|view| view.organize) {
            Some(view) => view.dropped_files = Some((usize::MAX, files)),
            None => {
                let ctx = ui.ctx().clone();
                app.open_dropped(&ctx, files);
            }
        }
    }
}

/// The window width from which the title bar has room for the search field.
const SEARCH_FIELD_FROM: f32 = 900.0;

/// The title bar: the Menu, the library, the document tabs and Open, then the command search, the theme and Settings.
/// The window's caption buttons are the bar's own.
fn title_bar(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let (theme_icon, theme_label) = match app.theme_preference {
        ModeChoice::System => ("monitor", tl!("Use system setting")),
        ModeChoice::Light => ("sun", tl!("Light gray")),
        ModeChoice::Dark => ("moon", tl!("Dark gray")),
    };
    // The button names the choice it shows; a click steps to the next one.
    let theme_label = format!("{}: {theme_label}", tl!("Display theme"));
    let hidden = app.hidden_interface();
    let menus = app.native_menu.is_none() && !hidden.menubar;
    // The search is a field with room for it, else its icon.
    let search_field = ui.available_width() >= SEARCH_FIELD_FROM;
    let out = TitleBar::new()
        .trailing(|ui, _| {
            if !hidden.toolbar {
                if search_field {
                    CommandSearch::new("view.palette", tl!("Find tools and commands")).show(ui);
                } else {
                    IconButton::command(IconId::new("search"), "view.palette").label(tl!("Find tools and commands")).show(ui);
                }
            }
            IconButton::command(IconId::new("circle-help"), "help.shortcuts").show(ui);
            let theme_button = IconButton::command(IconId::new(theme_icon), ThemeChoice::NextMode.command()).label(theme_label.clone()).show(ui);
            let opener = theme_button.response().clone();
            Menu::context(tl!("Appearance"), &opener).show(ui, |ui, _| {
                let appearance = CommandRef::with_params("app.preferences", serde_json::json!({ "tab": "appearance" }));
                MenuItem::command(appearance).label(tl!("Appearance settings…")).show(ui);
            });
            IconButton::command(IconId::new("settings"), "app.preferences").show(ui);
        })
        .show(ui, |ui, _| {
            if menus {
                // The menu bar has no text line of its own for the row to centre, so it takes the room above it here.
                let tokens = &Env::of(ui).tokens;
                let above = (tokens.size.bar.title - tokens.size.control.md) / 2.0;
                Stack::new().gap(Gap::None).show(ui, |ui, _| {
                    ui.add_space(above);
                    app.menu_bar_ui(ui);
                });
            }
            let home = app.active.is_none() && !app.combine_showing();
            if IconButton::new(IconId::new(HOME_ICON)).label(tl!("Library")).selected(home).show(ui).clicked() {
                app.active = None;
                app.combine_tab.focused = false;
            }
            doc_tabs::strip(app, ui, Place::Main);
        })
        .output;
    if out.close_requested {
        app.request_quit(&ctx);
    }
}

/// What the palette searches: the menus' commands, each ready tool group, and the catalogue items
/// that are not commands of their own.
fn palette_entries(app: &MyAppApp, ctx: &egui::Context) -> Vec<HelpEntry> {
    let mut entries = app.menu_bar(ctx).help_entries(crate::menus::shell_target(ctx), &crate::menus::layout_options());
    for group in TOOL_GROUPS {
        if group.availability == Availability::Ready {
            let select = CommandRef::with_params("tool.group", serde_json::json!({ "group": group.id }));
            entries.push(HelpEntry::new(select, tl!(group.label)).with_path([tl!("Tool")]));
        }
        for section in group.sections {
            for item in section.items {
                if item.availability == Availability::Ready && myapp_engine::commands::command(item.command).is_none() {
                    entries.push(HelpEntry::new(item.command, tl!(item.label)).with_path([tl!(group.label)]));
                }
            }
        }
    }
    entries
}

/// What the page bar shows after the page box: the page count, or, when the current page's label is
/// not its physical number (front matter numbered i, ii, …), its position as "3/180" (#2834).
fn page_position(current: usize, count: usize, label: &str) -> String {
    let number = current.saturating_add(1).to_string();
    if label.is_empty() || label == number || current >= count { count.to_string() } else { format!("{number}/{count}") }
}

#[cfg(test)]
mod page_position_tests {
    use super::page_position;

    #[test]
    fn position_shows_only_when_the_label_is_not_the_page_number() {
        assert_eq!(page_position(0, 180, "i"), "1/180");
        assert_eq!(page_position(2, 180, "1"), "3/180");
        assert_eq!(page_position(2, 180, "3"), "180");
        assert_eq!(page_position(2, 180, ""), "180");
        assert_eq!(page_position(0, 0, "i"), "0");
        assert_eq!(page_position(usize::MAX, 3, "x"), "3");
    }
}
