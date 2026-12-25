//! The page bar, one line above the document: its name, the page and zoom controls, and the reading and work buttons.
//!
//! Every button fits at every window width: on a narrower bar the labels go first, then the buttons used least move into
//! the "More" menu at the end.

use craft::behavior::IconId;
use craft::behavior::kurbo::Size;
use craft::keymap::CommandRef;
use craft::theme::TypeRole;
use craft::theme::Variant;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Bind, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::{Elide, Text};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::{env::Env, focus};
use craft::ui::text::{TextField, ZoomField, ZoomScale};
use egui::Ui;

use crate::side_panels::PanelId;
use crate::{Mode, MyAppApp, RightPanel};

/// One of the buttons after the zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Focus,
    Notes,
    Layout,
    Split,
    Edit,
    Paper,
    Save,
    File,
    Tools,
}

/// The buttons in the order they stand.
const ITEMS: &[Item] = &[Item::Focus, Item::Notes, Item::Layout, Item::Split, Item::Edit, Item::Paper, Item::Save, Item::File, Item::Tools];
/// The order the buttons leave a bar without room for them: the ones used least first.
const LEAVE: [Item; 9] = [Item::Split, Item::File, Item::Paper, Item::Focus, Item::Layout, Item::Edit, Item::Save, Item::Notes, Item::Tools];

/// Layout's rows. `None` is a separator.
const LAYOUT: &[Option<&str>] = &[
    Some("view.layout.single"),
    Some("view.layout.two_up"),
    Some("view.layout.cover"),
    None,
    Some("view.continuous"),
    Some("view.page_gaps"),
    None,
    Some("view.fit_width_scrolling"),
    Some("view.fit_one_page"),
    Some("view.fit_visible"),
    Some("view.zoom.actual_size"),
    Some("view.zoom.page_level"),
    None,
    Some("view.rotate.cw"),
    Some("view.rotate.ccw"),
    None,
    Some(crate::menus::REFLOW),
];
const FOCUS: &[Option<&str>] = &[
    Some("view.read_mode"),
    Some("view.full_screen"),
    Some("view.full_screen_with_menu_bar"),
    None,
    Some(crate::menus::RAIL),
    Some(crate::menus::PAGE_BAR),
];
const FILE: &[Option<&str>] = &[
    Some("file.save_as"),
    Some("print.dialog"),
    Some("file.properties"),
    None,
    Some("page.organize"),
    Some("page.combine"),
    Some("optimize.reduce"),
    None,
    Some("file.close"),
];

impl Item {
    fn label(self) -> &'static str {
        match self {
            Self::Focus => tl!("Focus"),
            Self::Notes => tl!("Notes"),
            Self::Layout => tl!("Layout"),
            Self::Split => tl!("Split"),
            Self::Edit => tl!("Edit"),
            Self::Paper => tl!("Paper"),
            Self::Save => tl!("Save"),
            Self::File => tl!("File"),
            Self::Tools => tl!("Tools"),
        }
    }

    fn icon(self) -> IconId {
        IconId::new(match self {
            Self::Focus => "focus",
            Self::Notes => "notebook-pen",
            Self::Layout => "layout-template",
            Self::Split => "columns-2",
            Self::Edit => "pen-line",
            Self::Paper => "palette",
            Self::Save => "save",
            Self::File => "file-text",
            Self::Tools => "wrench",
        })
    }

    /// The rows of a button that opens a menu.
    fn rows(self) -> Option<&'static [Option<&'static str>]> {
        match self {
            Self::Focus => Some(FOCUS),
            Self::Layout => Some(LAYOUT),
            Self::File => Some(FILE),
            _ => None,
        }
    }

    /// Whether the button stands pressed, for one that turns something on and off.
    fn on(self, app: &MyAppApp) -> Option<bool> {
        match self {
            Self::Notes => Some(crate::side_panels::panel_shows(app, RightPanel::Notes)),
            Self::Split => Some(app.panes.split.is_some()),
            Self::Edit => Some(app.mode == Mode::Edit),
            Self::Tools => Some(app.left_open() && app.mode != Mode::Read),
            _ => None,
        }
    }

    /// The command a plain button runs.
    fn command(self) -> Option<CommandRef> {
        match self {
            Self::Notes => Some(CommandRef::with_params(crate::menus::PANEL, serde_json::json!({ "panel": "notes" }))),
            Self::Split => Some(CommandRef::new("view.split")),
            Self::Save => Some(CommandRef::new("file.save")),
            _ => None,
        }
    }
}

/// Shows the bar for the active document; nothing without one.
pub(super) fn show(app: &mut MyAppApp, ui: &mut Ui) {
    let Some((index, id)) = app.active_ids() else { return };
    let title = crate::canvas::tab_label(app, index).unwrap_or_default();
    let has_pages = app.session.get(id).is_some_and(|doc| !doc.info.pages.is_empty());
    let (side, gap) = {
        let env = Env::of(ui);
        (env.tokens.size.control.md, ui.spacing().item_spacing.x)
    };
    let margin = Env::of(ui).tokens.space.pad.regular;
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect().shrink2(egui::vec2(margin, 0.0))));
    let ui = &mut ui;
    let room = ui.available_width();
    // A document that hides the tool bars keeps its page and zoom controls.
    let items = if app.hidden_interface().toolbar { &[] } else { ITEMS };
    // The page and zoom controls keep their room; the title takes what the buttons leave, down to nothing.
    let paging = if has_pages { PAGING_BUTTONS * (side + gap) + PAGE_FIELD + ZOOM_FIELD + POSITION + 4.0 * gap } else { 0.0 };
    let labels: Vec<f32> = items.iter().map(|item| label_width(ui, item.label()) + gap).collect();
    let labelled = labels.iter().sum::<f32>() + TITLE + paging <= room;
    let step = side + gap;
    let fit = ((room - paging - TITLE.min(room * 0.12)) / step).floor().max(0.0) as usize;
    let stays = |item: Item| {
        let place = LEAVE.iter().position(|leaves| *leaves == item).unwrap_or(0);
        // The last place on a bar that drops any is the "More" button's.
        labelled || fit >= items.len() || place + fit > LEAVE.len()
    };
    let buttons: f32 =
        items.iter().zip(&labels).filter(|(item, _)| stays(**item)).map(|(_, width)| if labelled { *width } else { step }).sum::<f32>()
            + if items.iter().all(|item| stays(*item)) { 0.0 } else { step };
    ui.horizontal_centered(|ui| {
        let title_room = (room - paging - buttons - 3.0 * gap).max(0.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(title_room, side), egui::Sense::hover());
        if title_room > side {
            let mut title_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
            Text::new(title).role(TypeRole::Label).elide(Elide::End).show(&mut title_ui);
        }
        if has_pages {
            paging_controls(app, ui, side);
        }
        for item in items.iter().copied().filter(|item| stays(*item)) {
            button(app, ui, item, labelled);
        }
        if items.iter().any(|item| !stays(*item)) {
            more(app, ui, &stays);
        }
    });
}

/// The page box's width: room for a four-digit number.
const PAGE_FIELD: f32 = 56.0;
/// The zoom field's: three digits and the percent sign.
const ZOOM_FIELD: f32 = 72.0;
/// The room of the page count after the page box.
const POSITION: f32 = 44.0;
/// Previous and next page, zoom out and in.
const PAGING_BUTTONS: f32 = 4.0;
/// The room the document's name keeps while the buttons show their labels.
const TITLE: f32 = 140.0;

/// The width of a button showing `label` beside its icon.
fn label_width(ui: &Ui, label: &str) -> f32 {
    let (size, icon, pad) = {
        let env = Env::of(ui);
        (env.tokens.typography.body.size, env.tokens.size.icon.md, env.tokens.space.pad.regular)
    };
    ui.fonts_mut(|fonts| fonts.layout_no_wrap(label.to_owned(), egui::FontId::proportional(size), egui::Color32::PLACEHOLDER).size().x)
        + icon
        + 2.0 * pad
        + ui.spacing().item_spacing.x
}

/// One button; with `labelled` its name shows beside its icon.
fn button(app: &mut MyAppApp, ui: &mut Ui, item: Item, labelled: bool) {
    let on = item.on(app);
    let menu = item == Item::Paper || item.rows().is_some();
    let response = match item.command() {
        // A command's button shows its keys and greys with it.
        Some(command) if labelled => {
            Button::command(command).label(item.label()).icon(item.icon()).variant(Variant::GHOST).selected(on == Some(true)).show(ui).response
        }
        Some(command) => IconButton::command(item.icon(), command).label(item.label()).selected(on == Some(true)).show(ui).response,
        None => {
            let (response, clicked) = if labelled {
                let button = Button::new(item.label()).icon(item.icon()).variant(Variant::GHOST).selected(on == Some(true));
                let out = button.show(ui);
                (out.response, out.clicks > 0)
            } else {
                let button = IconButton::new(item.icon()).label(item.label()).selected(on == Some(true));
                let out = if menu { button.popup(PopupKind::Menu).show(ui) } else { button.show(ui) };
                let clicked = out.clicked();
                (out.response, clicked)
            };
            if clicked {
                press(app, ui, item);
            }
            response
        }
    };
    if menu {
        let profiles = if item == Item::Paper { crate::reading::all(&app.reading_profiles) } else { Vec::new() };
        Menu::new(item.label()).opened_by(&response, Trigger::Press).show(ui, |ui, _| rows(ui, item, &profiles));
    }
}

/// What a button without a command does.
fn press(app: &mut MyAppApp, ui: &Ui, item: Item) {
    let ctx = ui.ctx();
    match item {
        // Editing puts its tools in the right column, and takes them away with it.
        Item::Edit if app.mode == Mode::Edit && app.left_open() => {
            app.switch_mode(ctx, Mode::AllTools, true);
            app.set_left_open(false);
        }
        Item::Edit => app.switch_mode(ctx, Mode::Edit, true),
        // Read mode hides the tools: asking for them leaves it.
        Item::Tools if app.mode == Mode::Read => app.switch_mode(ctx, Mode::AllTools, true),
        Item::Tools => crate::side_panels::set_panel_visible(app, PanelId::Tools, !app.left_open()),
        _ => {}
    }
}

/// The rows of a button's menu.
fn rows(ui: &mut Ui, item: Item, profiles: &[(String, String, myapp_render::ReadingColors)]) {
    if item == Item::Paper {
        for (id, label, _) in profiles {
            let profile = CommandRef::with_params(crate::menus::READING_PROFILE, serde_json::json!({ "id": id }));
            MenuItem::command(profile).label(label.clone()).show(ui);
        }
        return;
    }
    for row in item.rows().unwrap_or_default() {
        match row {
            Some(command) => {
                MenuItem::command(*command).show(ui);
            }
            None => {
                ui.separator();
            }
        }
    }
}

/// The "More" menu: the buttons the bar has no room for, one with a menu as a submenu.
fn more(app: &mut MyAppApp, ui: &mut Ui, stays: &dyn Fn(Item) -> bool) {
    let button = IconButton::new(IconId::new("more")).label(tl!("More")).popup(PopupKind::Menu).show(ui);
    let profiles = crate::reading::all(&app.reading_profiles);
    let mut pressed = None;
    Menu::new(tl!("More")).opened_by(&button.response, Trigger::Press).show(ui, |ui, _| {
        for item in ITEMS.iter().copied().filter(|item| !stays(*item)) {
            if item == Item::Paper || item.rows().is_some() {
                Menu::submenu_row(ui, item.label(), |ui, _| rows(ui, item, &profiles));
            } else if let Some(command) = item.command() {
                MenuItem::command(command).label(item.label()).show(ui);
            } else if MenuItem::new(item.label()).show(ui).ran {
                pressed = Some(item);
            }
        }
    });
    if let Some(item) = pressed {
        press(app, ui, item);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_has_one_place_in_the_order_they_leave() {
        for item in ITEMS {
            assert_eq!(LEAVE.iter().filter(|leaves| *leaves == item).count(), 1, "{item:?}");
        }
    }
}
