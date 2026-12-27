//! The library's shelf: the covers of the section or pinned folder chosen on the library page, with their search, order
//! and size, under "Continue reading".

use std::collections::HashMap;

use craft::behavior::{IconId, keyed};
use craft::i18n::AgeStyle;
use craft::theme::variant::{Tone, Variant};
use craft::ui::buttons::Button;
use craft::ui::contract::{
    ActivateOn, Bind, CollectionEvent, Entry, Gap, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing,
};
use craft::ui::layout_components::Stack;
use craft::ui::list::ThumbAspect;
use craft::ui::menu::Menu;
use craft::ui::notices::Notice;
use craft::ui::pickers::Select;
use craft::ui::primitives::textures::{Priority, ThumbPaint, ThumbRequest, Thumbnails};
use craft::ui::runtime::env::{Env, ThemeScope};
use craft::ui::sections::{HeaderStrength, Section};
use craft::ui::style::DataColor;
use craft::ui::text::TextField;
use craft::ui::tile_grid::TileGroup;
use craft::ui::tile_grid::{GridZoom, ThumbnailSlider, Tile, TileGrid, TileZoom};

use super::covers::{self, Covers};
use super::{Book, MAX_SEARCH_CHARS, PINNED_PREFIX, Sort};
use crate::MyAppApp;
use crate::panels::human_size;

/// The most recent files "Continue reading" shows.
const CONTINUE_MAX: usize = 8;
/// A cover's shape until its first page has been measured: a book page.
const BOOK_ASPECT: f32 = 0.7;

/// `template` in the interface language with its `{name}`s filled.
fn fmt(template: &str, args: &[(&str, &str)]) -> String {
    crate::i18n::fmt(tl!(template), args)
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
    let tile = pictures.put(tile, book.key, app.library.own.get(&book.path).map(|c| c.aspect).or(meta.map(|m| m.aspect)).unwrap_or(0.0));
    match progress {
        Some(p) if p > 0.0 => tile.range((0.0, p)),
        _ => tile,
    }
}

/// What the shelf asks for on a book, by its path.
enum Ask {
    Open(String),
    Rename(String),
    Cover(String),
    OwnPage(String),
    Reveal(String),
}

/// The rows of a book's context menu.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Row {
    Open,
    Rename,
    Cover,
    OwnPage,
    Reveal,
}

/// A tile of the shelf's grid, or the heading of a run of them. A book being read is there twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Spot {
    Heading(bool),
    Reading(u64),
    Book(u64),
    /// The tile at a place, of those being read or of the shelf, whichever book is there.
    Place(usize, bool),
}

/// The covers of the books being read, then those of `books`, at the size `zoom` holds; returns what was asked of a book: a
/// click opens it, a right-click offers the rest. The grid scrolls itself and builds only the covers in view, so a library
/// of thousands costs as little as a small one.
fn book_grid(app: &MyAppApp, ui: &mut egui::Ui, reading: &[Book], books: &[Book], zoom: &mut f64, pictures: Pictures<'_>) -> Option<Ask> {
    // The books lie on the page: no card behind a cover.
    let mut scope = ThemeScope::new();
    if let Some(theme) = crate::themes::shelf_theme(&app.light_theme, &app.dark_theme, &app.accent, &app.custom_themes) {
        scope = scope.theme(theme);
    }
    Stack::new().sizing(Sizing::Fill).theme(scope).show(ui, |ui, _| shelf_grid(app, ui, reading, books, zoom, pictures)).inner.flatten()
}

fn shelf_grid(app: &MyAppApp, ui: &mut egui::Ui, reading: &[Book], books: &[Book], zoom: &mut f64, pictures: Pictures<'_>) -> Option<Ask> {
    let env = Env::of(ui);
    // The grid keeps the tile at its top in place, wherever a new order takes it. While titles are still being read the
    // books change places all the time, so the tiles go by their place then, and the shelf stays at its beginning.
    let settling = books.iter().any(|b| !app.library.meta.contains_key(&b.key));
    let tile = |(at, b): (usize, &'_ Book), read: bool| match (settling, read) {
        (true, _) => Spot::Place(at, read),
        (false, true) => Spot::Reading(b.key),
        (false, false) => Spot::Book(b.key),
    };
    let first = reading.iter().enumerate().map(|(at, b)| (tile((at, b), true), b));
    let tiles: Vec<(Spot, &Book)> = first.chain(books.iter().enumerate().map(|(at, b)| (tile((at, b), false), b))).collect();
    let at: HashMap<Spot, &Book> = tiles.iter().copied().collect();
    let groups = if reading.is_empty() {
        Vec::new()
    } else {
        vec![
            TileGroup::new(Spot::Heading(true), 0, reading.len(), tl!("Continue reading")),
            TileGroup::new(Spot::Heading(false), reading.len(), books.len(), tl!("Books")),
        ]
    };
    let out = TileGrid::<Spot>::new(tl!("Books").to_string())
        .card()
        .regular_card_padding()
        .aspect(BOOK_ASPECT)
        .detail_line()
        .zoom(GridZoom::Bound(Bind::bound(zoom), TileZoom::Ladder))
        .groups(&groups)
        .sizing(Sizing::Fill)
        .select(SelectMode::Single)
        .activate(ActivateOn::Click)
        .show_items(ui, &keyed(&tiles, |(spot, _)| *spot), &mut |key, _| match at.get(key) {
            Some(book) => book_tile(app, book, pictures, &env),
            None => Tile::new(String::new()),
        });
    let path_of = |spot: Spot| at.get(&spot).map(|b| b.path.clone());
    // The menu stays with the book it was opened on, though another may have taken its place since.
    let menu_id = ui.scope_id().with("book-menu");
    let kept = ui.data(|d| d.get_temp::<(Spot, String)>(menu_id));
    let asked = out.response.menu.as_ref().and_then(|request| match kept {
        Some((spot, path)) if spot == request.key => Some((spot, path)),
        _ => path_of(request.key).map(|path| (request.key, path)),
    });
    match &asked {
        Some(asked) => {
            ui.data_mut(|d| d.insert_temp(menu_id, asked.clone()));
        }
        None => ui.data_mut(|d| d.remove::<(Spot, String)>(menu_id)),
    }
    if let Some((_, path)) = asked {
        let mut rows = vec![
            Entry::new(Row::Open, tl!("Open")).icon(IconId::new("book-open")),
            Entry::new(Row::Rename, tl!("Rename…")).icon(IconId::new("pencil")),
            Entry::new(Row::Cover, tl!("Change cover…")).icon(IconId::new("image")),
        ];
        if app.library.own.get(&path).is_some() {
            rows.push(Entry::new(Row::OwnPage, tl!("Use the first page as cover")).icon(IconId::new("file")));
        }
        rows.push(Entry::new(Row::Reveal, tl!("Show in folder")).icon(IconId::new("folder_open")));
        if let Some(row) = Menu::context(tl!("Book"), &out.response.response).pick(ui, &rows).picked {
            return Some(match row {
                Row::Open => Ask::Open(path),
                Row::Rename => Ask::Rename(path),
                Row::Cover => Ask::Cover(path),
                Row::OwnPage => Ask::OwnPage(path),
                Row::Reveal => Ask::Reveal(path),
            });
        }
    }
    out.response.events.into_iter().find_map(|event| match event {
        CollectionEvent::Activate(key) => path_of(key).map(Ask::Open),
        _ => None,
    })
}

/// The shelf's heading: the section's name and its count, with the search, the order and the covers' size.
fn shelf_header(app: &mut MyAppApp, ui: &mut egui::Ui, shown: usize) {
    let title = shelf_title(app);
    ui.horizontal_wrapped(|ui| {
        if app.library.side_hidden {
            crate::home::side::hide_button(app, ui);
        }
        craft::ui::display::Text::new(title).role(craft::theme::TypeRole::Heading).show(ui);
        craft::ui::display::Text::new(crate::i18n::trn(crate::i18n::current(), shown as u64, "{n} book", "{n} books"))
            .shade(craft::ui::display::Shade::Faint)
            .show(ui);
        ui.add_space(12.0);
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

/// The buttons of a pinned folder's shelf: where it is on the computer, and taking it off the list.
fn folder_actions(app: &mut MyAppApp, ui: &mut egui::Ui, folder: &str) {
    ui.horizontal_wrapped(|ui| {
        let ghost =
            |label: &'static str, icon: &'static str| Button::new(label.to_string()).id_salt(icon).variant(Variant::GHOST).icon(IconId::new(icon));
        if ghost(tl!("Show in folder"), "folder_open").show(ui).clicks > 0 {
            crate::menus::tab_context::reveal_on_jobs(app, std::path::PathBuf::from(folder));
        }
        if ghost(tl!("Unpin folder"), "pin-off").show(ui).clicks > 0 {
            app.unpin_folder(folder);
        }
    });
}

/// Why the shelf shows no books, or `None` when it has some.
fn empty_shelf(app: &MyAppApp, books: usize) -> Option<(Tone, &'static str)> {
    let folder = app.library.section.strip_prefix(PINNED_PREFIX).map(|f| app.pinned.listing(f));
    let (read, unavailable) = match folder {
        Some(listing) => (listing.is_some(), listing.is_some_and(|l| l.unavailable)),
        None => (app.library.shelf.is_some(), app.library.shelf.as_ref().is_some_and(|s| s.unavailable)),
    };
    if unavailable {
        return Some((Tone::Warn, tl!("The library folder can't be read right now. Check that its drive is connected.")));
    }
    if !read {
        return Some((Tone::Neutral, tl!("Reading the library folder…")));
    }
    if books > 0 {
        return None;
    }
    let searching = !app.library.search.trim().is_empty();
    Some((Tone::Neutral, if searching { tl!("No books match the search.") } else { tl!("No PDFs here yet.") }))
}

/// The covers of the section chosen; every book's page starts with the books being read.
pub(crate) fn shelf(app: &mut MyAppApp, ui: &mut egui::Ui) {
    let mut ask: Option<Ask> = None;
    let shelf = app.shelf_shown();
    let searching = !app.library.search.trim().is_empty();
    let recent: Vec<Book> =
        if app.library.section.is_empty() && !searching { app.recent_books().into_iter().take(CONTINUE_MAX).collect() } else { Vec::new() };
    let mut files: HashMap<u64, String> = shelf.iter().map(|b| (b.key, b.path.clone())).collect();
    files.extend(recent.iter().map(|b| (b.key, b.path.clone())));
    let own = files.iter().filter_map(|(key, path)| Some((*key, app.library.own.picture(path)?))).collect();
    let source = Covers { files, own, cache: app.library.covers_dir() };
    let thumbs = covers::thumbnails(ui.ctx());
    let pictures = Pictures { thumbs: &thumbs, source: &source };

    shelf_header(app, ui, shelf.len());
    if let Some(folder) = app.library.section.strip_prefix(PINNED_PREFIX).map(str::to_owned) {
        folder_actions(app, ui, &folder);
    }
    ui.add_space(8.0);
    if let Some((tone, why)) = empty_shelf(app, shelf.len()) {
        let _ = Notice::new(tone, why.to_string()).show(ui);
    } else {
        let mut zoom = app.library.zoom;
        ask = book_grid(app, ui, &recent, &shelf, &mut zoom, pictures);
        app.library.zoom = zoom;
    }
    match ask {
        Some(Ask::Open(path)) => app.open_recent(&path),
        Some(Ask::Rename(path)) => app.start_book_rename(ui.ctx(), &path),
        Some(Ask::Cover(path)) => app.choose_cover(&path),
        Some(Ask::OwnPage(path)) => {
            if let Err(problem) = app.set_cover(&path, None) {
                app.notify(problem);
            }
        }
        Some(Ask::Reveal(path)) => crate::menus::tab_context::reveal_on_jobs(app, std::path::PathBuf::from(path)),
        None => {}
    }
}

/// Without a library: the offer to choose its folder. Returns whether it was taken.
pub(crate) fn offer(ui: &mut egui::Ui) -> bool {
    let mut chosen = false;
    let _ = Section::fixed(tl!("Library").to_string()).strength(HeaderStrength::Heading).quiet_header().header_gap(Gap::Section).show(ui, |ui, _| {
        ui.horizontal_wrapped(|ui| {
            craft::ui::display::Text::new(tl!("Show the PDFs of a folder as a library, with covers, sections and reading progress.")).show(ui);
            chosen = Button::new(tl!("Choose library folder…").to_string())
                .id_salt("library-choose")
                .variant(Variant::PRIMARY)
                .icon(IconId::new("folder"))
                .show(ui)
                .clicks
                > 0;
        });
    });
    chosen
}
