//! The start side of the library page: every book, the recent files, the library's sections, the pinned folders and the
//! pinned tools, over Open and Settings. A narrow window shows the places as one choice above the page instead.

use craft::behavior::{DisplayOrder, IconId, ItemSource, Selection};
use craft::theme::variant::Variant;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{ActivateOn, Bind, CollectionEvent, Entry, Props as _, SelectMode, Show as _, ShowCollection as _};
use craft::ui::display::Text;
use craft::ui::list::{List, ListRow, RowEvent, TrailingFace, TrailingPart};
use craft::ui::pickers::Select;
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use myapp_engine::catalog::{self, ToolGroup};

use super::folders_ui::{folder_name, location};
use crate::MyAppApp;
use crate::library::{PINNED_PREFIX, RECENT};

/// The width of the column until its edge is dragged, in points.
pub(crate) const WIDTH: f32 = 224.0;
/// The widths its edge can be dragged to.
pub(crate) const WIDTHS: std::ops::RangeInclusive<f32> = 160.0..=560.0;
/// The room the shelf keeps beside the column.
const SHELF_LEAST: f32 = 280.0;
/// How far one arrow key moves the edge.
const EDGE_STEP: f32 = 16.0;
/// Below this page width the places are a choice above the page.
const COLUMN_FROM: f32 = 640.0;
/// The room around the page and the column's content.
const MARGIN: i8 = 12;
/// The room around the shelf.
const PAGE_MARGIN: f32 = 24.0;
/// The part of a tool's row that takes it off the list.
const UNPIN: TrailingPart = TrailingPart::new(0);

/// Rows keyed by their position.
struct Indexed(usize);

impl DisplayOrder<usize> for Indexed {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0).then_some(*key)
    }
}

impl ItemSource<usize> for Indexed {}

/// A row of the places.
struct Row {
    /// The section it shows (`Library::section`); `None` for a heading and for Pin a folder.
    section: Option<String>,
    icon: Option<&'static str>,
    label: String,
    /// The books in it.
    count: Option<usize>,
    /// Where a pinned folder is, shown on hover.
    place: Option<String>,
    depth: usize,
    /// It has subfolders, shown (`true`) or folded away.
    group: Option<bool>,
}

impl Row {
    fn new(section: Option<String>, icon: Option<&'static str>, label: &str) -> Self {
        Self { section, icon, label: label.to_owned(), count: None, place: None, depth: 0, group: None }
    }
}

/// The places: every book, the recent files, the library's sections in tree order, then the pinned folders. The subfolders
/// of a folded section are left out.
fn rows(app: &MyAppApp) -> Vec<Row> {
    let mut rows = Vec::new();
    if app.library.root.is_some() {
        let total = app.library.shelf.as_ref().map_or(0, |s| s.books.len());
        rows.push(Row { count: Some(total), ..Row::new(Some(String::new()), Some("library"), tl!("All books")) });
    }
    if app.recent_limit > 0 {
        rows.push(Row::new(Some(RECENT.to_owned()), Some("clock"), tl!("Recent")));
    }
    let sections = app.library.sections();
    let mut hidden_below: Option<usize> = None;
    for (at, s) in sections.iter().enumerate() {
        if hidden_below.is_some_and(|depth| s.depth > depth) {
            continue;
        }
        hidden_below = None;
        let parent = sections.get(at + 1).is_some_and(|next| next.depth > s.depth);
        let folded = parent && app.library.folded.contains(&s.rel);
        if folded {
            hidden_below = Some(s.depth);
        }
        rows.push(Row {
            count: Some(s.books),
            depth: s.depth.saturating_sub(1),
            group: parent.then_some(!folded),
            ..Row::new(Some(s.rel.clone()), Some("folder"), &s.name)
        });
    }
    if !app.pinned.folders.is_empty() {
        rows.push(Row::new(None, None, tl!("Folders")));
        for folder in &app.pinned.folders {
            let row = Row::new(Some(format!("{PINNED_PREFIX}{folder}")), Some("folder"), &folder_name(folder));
            rows.push(Row { place: Some(location(folder)), ..row });
        }
    }
    if cfg!(not(target_arch = "wasm32")) {
        rows.push(Row::new(None, Some("folder-plus"), tl!("Pin a folder…")));
    }
    rows
}

/// The places as a list whose chosen row is what the page shows.
fn places(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let rows = rows(app);
    if rows.is_empty() {
        return;
    }
    let chosen = rows.iter().position(|r| r.section.as_deref() == Some(app.home_section()));
    let mut selection = chosen.map_or_else(Selection::default, Selection::single);
    let out = List::<usize>::new(tl!("Library sections").to_string())
        .natural_height(true)
        .select(SelectMode::Single)
        .activate(ActivateOn::Click)
        .selection(Bind::bound(&mut selection))
        .show_items(ui, &Indexed(rows.len()), &mut |at, _| {
            let Some(row) = rows.get(*at) else { return ListRow::new(String::new()) };
            if row.icon.is_none() {
                return ListRow::new(row.label.clone()).section_heading();
            }
            let mut list_row = ListRow::new(row.label.clone()).depth(row.depth);
            if let Some(open) = row.group {
                list_row = list_row.group(open);
            }
            if let Some(icon) = row.icon {
                list_row = list_row.icon(IconSpec::svg(IconId::new(icon)));
            }
            if let Some(n) = row.count {
                let name = crate::i18n::trn(crate::i18n::current(), n as u64, "{n} book", "{n} books");
                list_row = list_row.trailing_named(n.to_string(), name);
            }
            match &row.place {
                Some(place) => list_row.tooltip(place.clone()),
                None => list_row,
            }
        });
    let mut picked = selection.lead.filter(|at| Some(*at) != chosen);
    for event in out.events {
        if let CollectionEvent::Open(change) = &event
            && let Some(section) = rows.get(change.key).and_then(|r| r.section.clone())
        {
            fold(app, &section, !change.open);
        }
        if let CollectionEvent::Activate(at) = event {
            picked = Some(at);
            if rows.get(at).is_some_and(|r| r.section.is_none() && r.icon.is_some()) {
                app.pin_folder_dialog();
            }
        }
    }
    if let Some(section) = picked.and_then(|at| rows.get(at)).and_then(|r| r.section.clone()) {
        app.library.section = section;
    }
}

/// Folds the subfolders of `section` away, or shows them. A place that goes out of sight hands the shelf to its folded
/// parent, so the list always marks what the shelf shows.
fn fold(app: &mut MyAppApp, section: &str, folded: bool) {
    if folded {
        app.library.folded.insert(section.to_owned());
        if app.library.section.starts_with(&format!("{section}/")) {
            section.clone_into(&mut app.library.section);
        }
    } else {
        app.library.folded.remove(section);
    }
}

/// The button that hides the column of places, or brings it back.
pub(crate) fn hide_button(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let label = if app.library.side_hidden { tl!("Show the library folders") } else { tl!("Hide the library folders") };
    if IconButton::new(IconId::new("panel-left")).label(label).show(ui).clicked() {
        app.toggle_library_side();
    }
}

/// The buttons that open every folder of the column with its subfolders, and fold them all away.
fn fold_buttons(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let parents = app.library.parents();
    if parents.is_empty() {
        return;
    }
    let (all, none) = (app.library.folded.is_superset(&parents), app.library.folded.is_disjoint(&parents));
    if IconButton::new(IconId::new("chevrons-up")).label(tl!("Collapse all folders")).enabled(!all).show(ui).clicked() {
        app.fold_all_sections(true);
    }
    if IconButton::new(IconId::new("chevrons-down")).label(tl!("Open all folders")).enabled(!none).show(ui).clicked() {
        app.fold_all_sections(false);
    }
}

/// The column's edge: a drag, or the arrow keys on it, sets the column's width; a double click brings the usual one back.
fn edge(app: &mut MyAppApp, ui: &mut egui::Ui, column: egui::Rect, most: f32) {
    let grab = egui::Rect::from_center_size(column.right_center(), egui::vec2(8.0, column.height()));
    let response = ui.interact(grab, ui.scope_id().with("library-edge"), egui::Sense::click_and_drag());
    let mut width = column.width();
    if response.dragged()
        && let Some(at) = response.interact_pointer_pos()
    {
        width = at.x - column.left();
    }
    if response.has_focus() {
        let arrows = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        let step = ui.input_mut(|i| {
            let mut pressed = |key| f32::from(u8::from(i.consume_key(egui::Modifiers::NONE, key)));
            pressed(egui::Key::ArrowRight) - pressed(egui::Key::ArrowLeft)
        });
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, arrows));
        width += step * EDGE_STEP;
    }
    if response.double_clicked() {
        width = WIDTH;
    }
    let width = width.clamp(*WIDTHS.start(), most);
    if (width - column.width()).abs() > f32::EPSILON {
        app.library.side_width = width;
        ui.ctx().request_repaint();
    }
    response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(width), tl!("Width of the library folders")));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_role(egui::accesskit::Role::Splitter));
    let response = response.on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
    if response.hovered() || response.dragged() || response.has_focus() {
        let line = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
        ui.painter().vline(column.right(), column.y_range(), line);
    }
}

/// The pinned tools: a click opens a tool, and its pin takes it off the list. The last row pins another.
fn tools(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let groups: Vec<&'static ToolGroup> = app.pinned_tools.iter().filter_map(|id| catalog::group(id)).collect();
    // The first row is the heading, and the last one pins a tool.
    let out = List::<usize>::new(tl!("Pinned Tools").to_string()).natural_height(true).activate(ActivateOn::Click).show_items(
        ui,
        &Indexed(groups.len() + 2),
        &mut |at, _| match at.checked_sub(1).and_then(|i| groups.get(i)) {
            Some(g) => ListRow::new(tl!(g.label).to_string()).icon(IconSpec::svg(IconId::new(g.icon))).trailing_part_revealed(
                UNPIN,
                TrailingFace::Icon(IconSpec::svg(IconId::new("pin-off"))),
                tl!("Unpin from Home").to_string(),
            ),
            None if *at == 0 => ListRow::new(tl!("Pinned Tools").to_string()).section_heading(),
            None => ListRow::new(tl!("Pin a tool…").to_string()).icon(IconSpec::svg(IconId::new("pin"))),
        },
    );
    for event in out.events {
        let (at, unpin) = match event {
            CollectionEvent::Activate(at) => (at, false),
            CollectionEvent::Item(at, RowEvent::Trailing { .. }) => (at, true),
            _ => continue,
        };
        if let Some(g) = at.checked_sub(1).and_then(|i| groups.get(i)) {
            if unpin {
                app.unpin_tool(g.id);
            } else {
                app.select_tool(ui.ctx(), g.id);
            }
        } else if at > groups.len() {
            app.open_pin_tools();
        }
    }
}

/// A quiet button of the column's foot.
fn quiet(ui: &mut egui::Ui, label: &'static str, icon: &'static str) -> bool {
    Button::new(label.to_string()).id_salt(("home-side", icon)).variant(Variant::GHOST).icon(IconId::new(icon)).show(ui).clicks > 0
}

fn open_and_settings(app: &mut MyAppApp, ui: &mut egui::Ui) {
    if quiet(ui, tl!("Open…"), "folder_open") {
        app.open_dialog();
    }
    if quiet(ui, tl!("Settings"), "settings") {
        app.execute(ui.ctx(), "app.preferences");
    }
}

/// Draws `page` with the start side beside it, or with the places above it in a narrow window.
pub(super) fn beside(app: &mut MyAppApp, ui: &mut egui::Ui, page: impl FnOnce(&mut MyAppApp, &mut egui::Ui)) {
    let room = ui.available_rect_before_wrap();
    if room.width() < COLUMN_FROM {
        let rows: Vec<Row> = rows(app).into_iter().filter(|r| r.section.is_some()).collect();
        let entries: Vec<Entry<String>> = rows.iter().map(|r| Entry::new(r.section.clone().unwrap_or_default(), r.label.clone())).collect();
        egui::Frame::new().inner_margin(MARGIN).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if !entries.is_empty() {
                    let mut section = app.home_section().to_owned();
                    Select::new(tl!("Library sections"), Bind::bound(&mut section), &entries).show(ui);
                    if section != app.home_section() {
                        app.library.section = section;
                    }
                }
                open_and_settings(app, ui);
            });
            page(app, ui);
        });
        return;
    }
    if app.library.side_hidden {
        ui.scope_builder(egui::UiBuilder::new().max_rect(room.shrink(PAGE_MARGIN)).id_salt("home-main"), |ui| {
            // The shelf has the button beside its title.
            if app.home_section() == RECENT {
                hide_button(app, ui);
                ui.add_space(8.0);
            }
            page(app, ui);
        });
        return;
    }
    let tokens = Env::of(ui).tokens.color;
    let most = (room.width() - SHELF_LEAST).clamp(*WIDTHS.start(), *WIDTHS.end());
    let (column, main) = room.split_left_right_at_x(room.left() + app.library.side_width.clamp(*WIDTHS.start(), most));
    let ink = |[r, g, b, a]: [u8; 4]| egui::Color32::from_rgba_unmultiplied(r, g, b, a);
    ui.painter().rect_filled(column, 0.0, ink(tokens.surface.panel.0));
    let inside = column.shrink(f32::from(MARGIN));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inside).layout(egui::Layout::bottom_up(egui::Align::Min)).id_salt("home-side"), |ui| {
        // Bottom up: the last button is drawn first, and the lists take the room left above.
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let foot = egui::vec2(inside.width(), ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(foot, egui::Layout::left_to_right(egui::Align::Center), |ui| open_and_settings(app, ui));
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                let head = egui::vec2(inside.width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(head, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    hide_button(app, ui);
                    fold_buttons(app, ui);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        Text::new(tl!("Library").to_string()).role(craft::theme::TypeRole::BodyStrong).show(ui);
                    });
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().id_salt("library-sections").auto_shrink([false, false]).show(ui, |ui| {
                    places(app, ui);
                    ui.add_space(8.0);
                    tools(app, ui);
                });
            });
        });
    });
    edge(app, ui, column, most);
    let main = main.shrink(PAGE_MARGIN);
    ui.scope_builder(egui::UiBuilder::new().max_rect(main).layout(egui::Layout::top_down(egui::Align::Min)).id_salt("home-main"), |ui| page(app, ui));
}
