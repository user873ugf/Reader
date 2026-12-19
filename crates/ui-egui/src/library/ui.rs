//! Home with a library: the library's sections and the pinned folders on the start side, and beside them "Continue
//! reading", the pinned tools and the shelf of the section chosen.

use std::cell::RefCell;
use std::collections::HashMap;

use craft::behavior::{DisplayOrder, IconId, ItemSource, Selection, keyed};
use craft::i18n::AgeStyle;
use craft::theme::variant::{Tone, Variant};
use craft::ui::buttons::Button;
use craft::ui::contract::{
    ActivateOn, Bind, CollectionEvent, Entry, Gap, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _,
};
use craft::ui::list::{List, ListRow, ThumbAspect};
use craft::ui::notices::Notice;
use craft::ui::pickers::Select;
use craft::ui::primitives::textures::{Priority, ThumbPaint, ThumbRequest, Thumbnails};
use craft::ui::runtime::env::Env;
use craft::ui::sections::{HeaderStrength, Section};
use craft::ui::style::DataColor;
use craft::ui::text::TextField;
use craft::ui::tile_grid::{GridZoom, ThumbnailSlider, Tile, TileGrid, TileZoom};
use myapp_engine::catalog::{self, ToolGroup};

use super::covers::{self, Covers};
use super::{Book, MAX_SEARCH_CHARS, PINNED_PREFIX, Sort};
use crate::MyAppApp;
use crate::home::Asked;
use crate::panels::human_size;

/// The width of the sections column, in points.
const SECTIONS_WIDTH: f32 = 230.0;
/// The most recent files "Continue reading" shows.
const CONTINUE_MAX: usize = 8;
/// The size "Continue reading" shows its covers at, on the card size.
const CONTINUE_ZOOM: f64 = 0.8;
/// A cover's shape until its first page has been measured: a book page.
const BOOK_ASPECT: f32 = 0.7;

/// `template` in the interface language with its `{name}`s filled.
fn fmt(template: &str, args: &[(&str, &str)]) -> String {
    crate::i18n::fmt(tl!(template), args)
}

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

/// A row of the sections column.
struct Row {
    /// The section it shows (`Library::section`); empty for a heading.
    section: Option<String>,
    label: String,
    detail: Option<String>,
    depth: usize,
}

/// The rows of the sections column: every book, the sections in tree order, then the pinned folders.
fn rows(app: &MyAppApp) -> Vec<Row> {
    let total = app.library.shelf.as_ref().map_or(0, |s| s.books.len());
    let count = |n: usize| crate::i18n::trn(crate::i18n::current(), n as u64, "{n} book", "{n} books");
    let mut rows = vec![Row { section: Some(String::new()), label: tl!("All books").to_string(), detail: Some(count(total)), depth: 0 }];
    for s in app.library.sections() {
        rows.push(Row { section: Some(s.rel.clone()), label: s.name.clone(), detail: Some(count(s.books)), depth: s.depth.saturating_sub(1) });
    }
    if !app.pinned.folders.is_empty() {
        rows.push(Row { section: None, label: tl!("Folders").to_string(), detail: None, depth: 0 });
        for folder in &app.pinned.folders {
            rows.push(Row {
                section: Some(format!("{PINNED_PREFIX}{folder}")),
                label: crate::home::folders_ui::folder_name(folder),
                detail: Some(crate::home::folders_ui::location(folder)),
                depth: 0,
            });
        }
    }
    rows
}

/// The sections column: a list whose chosen row is the section the shelf shows.
fn sections(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let rows = rows(app);
    let chosen = rows.iter().position(|r| r.section.as_deref() == Some(app.library.section.as_str()));
    let mut selection = chosen.map_or_else(Selection::default, Selection::single);
    let out = List::<usize>::new(tl!("Library sections").to_string())
        .natural_height(true)
        .select(SelectMode::Single)
        .activate(ActivateOn::Click)
        .selection(Bind::bound(&mut selection))
        .show_items(ui, &Indexed(rows.len()), &mut |at, _| {
            let Some(row) = rows.get(*at) else { return ListRow::new(String::new()) };
            if row.section.is_none() {
                return ListRow::new(row.label.clone()).section_heading();
            }
            let list_row = ListRow::new(row.label.clone()).depth(row.depth);
            match &row.detail {
                Some(detail) => list_row.detail(detail.clone()),
                None => list_row,
            }
        });
    let mut picked = selection.lead.filter(|at| Some(*at) != chosen);
    for event in out.events {
        if let CollectionEvent::Activate(at) = event {
            picked = Some(at);
        }
    }
    if let Some(section) = picked.and_then(|at| rows.get(at)).and_then(|r| r.section.clone()) {
        app.library.section = section;
    }
}

/// How a cover is painted: the covers' store and where each book's file is.
#[derive(Clone, Copy)]
struct Pictures<'a> {
    thumbs: &'a Thumbnails<u64>,
    source: &'a Covers,
}

impl<'a> Pictures<'a> {
    /// `tile` with `book`'s cover, `aspect` wide over high.
    fn put(self, tile: Tile<'a>, key: u64, aspect: f32) -> Tile<'a> {
        let aspect = if aspect.is_finite() && aspect > 0.05 && aspect < 20.0 { aspect } else { BOOK_ASPECT };
        let shape = ThumbAspect::new((aspect * 1000.0).round().clamp(1.0, 65_000.0) as u16, 1000);
        tile.thumb(shape, move |cx, rect| {
            let ctx = cx.painter.ctx().clone();
            let request = ThumbRequest::for_cell(rect.width().max(rect.height()), cx.painter.pixels_per_point());
            let state = self.thumbs.state(&ctx, self.source, &key, &request, Priority::VISIBLE);
            // A page is white paper in either theme.
            self.thumbs.paint(cx, rect, &state, &ThumbPaint::default().paper(DataColor::new(egui::Color32::WHITE)));
        })
    }
}

/// What a book's tile says: its title, its author, and on hover its pages, size and when it was last read.
fn book_tile<'a>(app: &MyAppApp, book: &Book, pictures: Pictures<'a>, env: &Env) -> Tile<'a> {
    let (title, author) = app.library.title_author(book);
    let meta = app.library.meta.get(&book.key);
    let mut about: Vec<String> = Vec::new();
    if let Some(m) = meta.filter(|m| m.pages > 0) {
        about.push(crate::i18n::trn(crate::i18n::current(), m.pages as u64, "{n} page", "{n} pages"));
    }
    about.push(human_size(usize::try_from(book.size).unwrap_or(usize::MAX)));
    let progress = app.progress(book);
    match (app.last_read(&book.path), progress) {
        (Some((page, _)), _) => about.push(fmt("Read up to page {page}", &[("page", &(page + 1).to_string())])),
        (None, _) => about.push(tl!("Not read yet").to_string()),
    }
    if let Some(modified) = book.modified {
        about.push(fmt("Added {when}", &[("when", &env.relative_age(modified, AgeStyle::Short))]));
    }
    let shown_author = if author.is_empty() { tl!("Unknown author").to_string() } else { author.clone() };
    let tip = format!("{title}\n{shown_author}\n{}", about.join(" · "));
    let mut name = format!("{title}, {shown_author}");
    if let Some(p) = progress {
        name.push_str(&format!(", {}", fmt("{n}% read", &[("n", &((p * 100.0).round() as u32).to_string())])));
    }
    let tile = Tile::new(title).detail(shown_author).tooltip(tip).accessible_name(name);
    let tile = pictures.put(tile, book.key, meta.map_or(0.0, |m| m.aspect));
    match progress {
        Some(p) if p > 0.0 => tile.range((0.0, p)),
        _ => tile,
    }
}

/// A grid of `books`' covers named `name`; returns the book clicked.
fn book_grid(app: &MyAppApp, ui: &mut egui::Ui, name: &str, books: &[Book], zoom: GridZoom<'_>, pictures: Pictures<'_>) -> Option<String> {
    let env = Env::of(ui);
    let out = TileGrid::<u64>::new(name.to_string())
        .card()
        .detail_line()
        .zoom(zoom)
        .select(SelectMode::Single)
        .activate(ActivateOn::Click)
        .natural_height(true)
        .show_items(ui, &keyed(books, |b| b.key), &mut |key, _| match books.iter().find(|b| b.key == *key) {
            Some(book) => book_tile(app, book, pictures, &env),
            None => Tile::new(String::new()),
        });
    out.response.events.into_iter().find_map(|event| match event {
        CollectionEvent::Activate(key) => books.iter().find(|b| b.key == key).map(|b| b.path.clone()),
        _ => None,
    })
}

/// The shelf's heading: the section's name and its count, with the search, the order and the covers' size.
fn shelf_header(app: &mut MyAppApp, ui: &mut egui::Ui, shown: usize) {
    let title = shelf_title(app);
    ui.horizontal_wrapped(|ui| {
        craft::ui::display::Text::new(title).role(craft::theme::TypeRole::Heading).show(ui);
        craft::ui::display::Text::new(crate::i18n::trn(crate::i18n::current(), shown as u64, "{n} book", "{n} books"))
            .shade(craft::ui::display::Shade::Faint)
            .show(ui);
    });
    ui.horizontal_wrapped(|ui| {
        TextField::new(tl!("Search the library").to_string(), Bind::bound(&mut app.library.search))
            .placeholder(tl!("Search by title or author").to_string())
            .limit(MAX_SEARCH_CHARS)
            .show(ui);
        let entries: Vec<Entry<String>> = Sort::ALL.iter().map(|s| Entry::new(s.id().to_owned(), s.label())).collect();
        let mut sort = app.library.sort.id().to_owned();
        Select::new(tl!("Sort by"), Bind::bound(&mut sort), &entries).show(ui);
        if let Some(sort) = Sort::parse(&sort) {
            app.library.sort = sort;
        }
        ThumbnailSlider::new(tl!("Cover size").to_string(), Bind::bound(&mut app.library.zoom), TileZoom::Ladder).show(ui);
    });
}

/// The name of the section the shelf shows.
fn shelf_title(app: &MyAppApp) -> String {
    let section = &app.library.section;
    if section.is_empty() {
        return tl!("All books").to_string();
    }
    if let Some(folder) = section.strip_prefix(PINNED_PREFIX) {
        return crate::home::folders_ui::folder_name(folder);
    }
    app.library.sections().iter().find(|s| s.rel == *section).map_or_else(|| section.clone(), |s| s.name.clone())
}

/// Home with a library folder.
pub fn show(app: &mut MyAppApp, ui: &mut egui::Ui) {
    app.refresh_library(ui.input(|i| i.time));
    let asked = RefCell::new(Vec::new());
    let mut open: Option<String> = None;

    let shelf = app.shelf_shown();
    let recent: Vec<Book> = app.recent_books().into_iter().take(CONTINUE_MAX).collect();
    let mut files: HashMap<u64, String> = shelf.iter().map(|b| (b.key, b.path.clone())).collect();
    files.extend(recent.iter().map(|b| (b.key, b.path.clone())));
    let source = Covers { files, cache: app.library.covers_dir() };
    let thumbs = covers::thumbnails(ui.ctx());
    let pictures = Pictures { thumbs: &thumbs, source: &source };
    let pinned_tools: Vec<&'static ToolGroup> = app.pinned_tools.iter().filter_map(|id| catalog::group(id)).collect();

    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(SECTIONS_WIDTH, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(SECTIONS_WIDTH);
            egui::ScrollArea::vertical().id_salt("library-sections").auto_shrink([false, false]).show(ui, |ui| {
                sections(app, ui);
                ui.add_space(8.0);
                if Button::new(tl!("Pin a folder…").to_string())
                    .id_salt("library-pin-folder")
                    .variant(Variant::GHOST)
                    .icon(IconId::new("pin"))
                    .show(ui)
                    .clicks
                    > 0
                {
                    app.pin_folder_dialog();
                }
            });
        });
        ui.separator();
        // The main column is laid out top-down, inside the row that puts it beside the sections.
        let width = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical().id_salt("library-main").auto_shrink([false, false]).show(ui, |ui| {
                if !recent.is_empty() {
                    let _ = Section::fixed(tl!("Continue reading").to_string())
                        .strength(HeaderStrength::Heading)
                        .quiet_header()
                        .header_gap(Gap::Section)
                        .show(ui, |ui, _| {
                            open = open.take().or(book_grid(app, ui, tl!("Continue reading"), &recent, GridZoom::Fixed(CONTINUE_ZOOM), pictures));
                        });
                }
                crate::home::pinned_tools_section(ui, &pinned_tools, &asked);
                ui.add_space(12.0);
                shelf_header(app, ui, shelf.len());
                ui.add_space(8.0);
                let unavailable = app.library.shelf.as_ref().is_some_and(|s| s.unavailable);
                if unavailable && !app.library.section.starts_with(PINNED_PREFIX) {
                    let _ =
                        Notice::new(Tone::Warn, tl!("The library folder can't be read right now. Check that its drive is connected.").to_string())
                            .show(ui);
                } else if app.library.shelf.is_none() && !app.library.section.starts_with(PINNED_PREFIX) {
                    let _ = Notice::new(Tone::Neutral, tl!("Reading the library folder…").to_string()).show(ui);
                } else if shelf.is_empty() {
                    let empty = if app.library.search.trim().is_empty() { tl!("No PDFs here yet.") } else { tl!("No books match the search.") };
                    let _ = Notice::new(Tone::Neutral, empty.to_string()).show(ui);
                } else {
                    let mut zoom = app.library.zoom;
                    open =
                        open.take().or(book_grid(app, ui, tl!("Books"), &shelf, GridZoom::Bound(Bind::bound(&mut zoom), TileZoom::Ladder), pictures));
                    app.library.zoom = zoom;
                }
            });
        });
    });

    if let Some(path) = open {
        app.open_recent(&path);
    }
    crate::home::run_asked(app, ui.ctx(), asked.into_inner());
}

/// On Home without a library: the offer to choose a library folder.
pub(crate) fn offer(ui: &mut egui::Ui, asked: &RefCell<Vec<Asked>>) {
    let _ = Section::fixed(tl!("Library").to_string()).strength(HeaderStrength::Heading).quiet_header().header_gap(Gap::Section).show(ui, |ui, _| {
        ui.horizontal_wrapped(|ui| {
            craft::ui::display::Text::new(tl!("Show the PDFs of a folder as a library, with covers, sections and reading progress.")).show(ui);
            if Button::new(tl!("Choose library folder…").to_string())
                .id_salt("library-choose")
                .variant(Variant::PRIMARY)
                .icon(IconId::new("folder"))
                .show(ui)
                .clicks
                > 0
            {
                asked.borrow_mut().push(Asked::ChooseLibrary);
            }
        });
    });
}
