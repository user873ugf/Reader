//! The start side of the library page: every book, the recent files, the library's sections, the pinned folders and the
//! pinned tools, over Open and Settings. A narrow window shows the places as one choice above the page instead.

use craft::behavior::{DisplayOrder, IconId, ItemSource, Selection};
use craft::theme::variant::Variant;
use craft::ui::buttons::Button;
use craft::ui::contract::{ActivateOn, Bind, CollectionEvent, Entry, Props as _, SelectMode, Show as _, ShowCollection as _};
use craft::ui::list::{List, ListRow, RowEvent, TrailingFace, TrailingPart};
use craft::ui::pickers::Select;
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use myapp_engine::catalog::{self, ToolGroup};

use super::folders_ui::{folder_name, location};
use crate::MyAppApp;
use crate::library::{PINNED_PREFIX, RECENT};

/// The width of the column, in points.
const WIDTH: f32 = 240.0;
/// Below this page width the places are a choice above the page.
const COLUMN_FROM: f32 = 640.0;
/// The room around the page and the column's content.
const MARGIN: i8 = 12;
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
    detail: Option<String>,
    depth: usize,
}

/// The places: every book, the recent files, the library's sections in tree order, then the pinned folders.
fn rows(app: &MyAppApp) -> Vec<Row> {
    let count = |n: usize| crate::i18n::trn(crate::i18n::current(), n as u64, "{n} book", "{n} books");
    let place = |section: String, icon, label: &str, detail, depth| Row { section: Some(section), icon, label: label.to_owned(), detail, depth };
    let mut rows = Vec::new();
    if app.library.root.is_some() {
        let total = app.library.shelf.as_ref().map_or(0, |s| s.books.len());
        rows.push(place(String::new(), Some("library"), tl!("All books"), Some(count(total)), 0));
    }
    if app.recent_limit > 0 {
        rows.push(place(RECENT.to_owned(), Some("clock"), tl!("Recent"), None, 0));
    }
    for s in app.library.sections() {
        rows.push(place(s.rel.clone(), Some("folder"), &s.name, Some(count(s.books)), s.depth.saturating_sub(1)));
    }
    if !app.pinned.folders.is_empty() {
        rows.push(Row { section: None, icon: None, label: tl!("Folders").to_string(), detail: None, depth: 0 });
        for folder in &app.pinned.folders {
            rows.push(place(format!("{PINNED_PREFIX}{folder}"), Some("folder"), &folder_name(folder), Some(location(folder)), 0));
        }
    }
    if cfg!(not(target_arch = "wasm32")) {
        rows.push(Row { section: None, icon: Some("folder-plus"), label: tl!("Pin a folder…").to_string(), detail: None, depth: 0 });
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
            if let Some(icon) = row.icon {
                list_row = list_row.icon(IconSpec::svg(IconId::new(icon)));
            }
            match &row.detail {
                Some(detail) => list_row.detail(detail.clone()),
                None => list_row,
            }
        });
    let mut picked = selection.lead.filter(|at| Some(*at) != chosen);
    for event in out.events {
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
    let tokens = Env::of(ui).tokens.color;
    let (column, main) = room.split_left_right_at_x(room.left() + WIDTH);
    let ink = |[r, g, b, a]: [u8; 4]| egui::Color32::from_rgba_unmultiplied(r, g, b, a);
    ui.painter().rect_filled(column, 0.0, ink(tokens.surface.panel.0));
    ui.painter().vline(column.right(), column.y_range(), egui::Stroke::new(1.0, ink(tokens.line.divider.0)));
    let inside = column.shrink(f32::from(MARGIN));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inside).layout(egui::Layout::bottom_up(egui::Align::Min)).id_salt("home-side"), |ui| {
        // Bottom up: the last button is drawn first, and the lists take the room left above.
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let foot = egui::vec2(inside.width(), ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(foot, egui::Layout::left_to_right(egui::Align::Center), |ui| open_and_settings(app, ui));
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                egui::ScrollArea::vertical().id_salt("library-sections").auto_shrink([false, false]).show(ui, |ui| {
                    places(app, ui);
                    ui.add_space(8.0);
                    tools(app, ui);
                });
            });
        });
    });
    let main = main.shrink(f32::from(MARGIN));
    ui.scope_builder(egui::UiBuilder::new().max_rect(main).layout(egui::Layout::top_down(egui::Align::Min)).id_salt("home-main"), |ui| page(app, ui));
}
