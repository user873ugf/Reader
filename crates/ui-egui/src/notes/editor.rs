//! The note as blocks: what is written shows formatted as it is typed, and each block has a handle to drag it, turn it into
//! another kind, repeat it or take it out. "/" puts a new block in, selected words get a bar of formats, tables are filled in
//! place, and a citation goes back to its book. Under all of it is one text, the Markdown file, so words are selected,
//! copied and undone across blocks as in any text.

use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use craft::behavior::IconId;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::menu::{Menu, MenuItem};
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Align2, Color32, CornerRadius, Rect, Response, Sense, Shape, Stroke, Ui, pos2, vec2};

use super::NotesStyle;
use super::blocks::{self, Embed, Kind};
use super::cite::Target;
use super::cite_look::{CiteLook, PageInks};
use super::embeds::{self, Embeds, WebPage};
use super::markdown::{self, Block, Edited, Wrap};
use super::page::{self, Drawing, Page, PartAt};
use super::panel::{Inks, editor_id, select, selection, title_id};
use super::pick;
use super::sheets::{self, Paper};
use super::style::NoteBorder;

/// The room beside the page for the blocks' handles.
pub(super) const GUTTER: f32 = 40.0;
/// The side of a handle.
const HANDLE: f32 = 18.0;
/// The colours words can take, and the colours behind them.
const TINTS: [([u8; 3], &str); 8] = [
    ([0x9b, 0x9b, 0x9b], "Grey"),
    ([0xb0, 0x7d, 0x5a], "Brown"),
    ([0xd9, 0x82, 0x3b], "Orange"),
    ([0xc9, 0xa2, 0x27], "Yellow"),
    ([0x4f, 0x9d, 0x69], "Green"),
    ([0x4f, 0x8f, 0xc9], "Blue"),
    ([0x9a, 0x6d, 0xd0], "Purple"),
    ([0xd0, 0x5c, 0x5c], "Red"),
];
/// The kinds a block can be turned into.
const TURNS: [Block; 13] = [
    Block::Text,
    Block::Heading1,
    Block::Heading2,
    Block::Heading3,
    Block::Bullets,
    Block::Numbers,
    Block::Tasks,
    Block::Quote,
    Block::Callout,
    Block::Toggle,
    Block::Code,
    Block::Formula,
    Block::Divider,
];

/// Where the note's text stands in a panel `room` wide: from its left edge, and its width. The room at both sides is the
/// same, with place for the handles.
pub(super) fn column(room: f32, style: &NotesStyle) -> (f32, f32) {
    // A page that shows its edges has some of the ground beside it.
    let gutter = if style.has_sheet() { GUTTER + 18.0 } else { GUTTER };
    let margin = (room * style.margin).max(gutter);
    // Lines as the exported page has them are as wide as its own, when they fit.
    let widest = room - 2.0 * gutter;
    let width = if style.page_lines { widest.min(style.width) } else { (room - 2.0 * margin).min(style.width) }.max(80.0);
    (((room - width) * 0.5).max(gutter), width)
}

/// A cell of a table being typed in.
#[derive(Clone, Debug)]
struct Cell {
    /// The table's block, and the cell.
    part: usize,
    row: usize,
    column: usize,
    typed: String,
    /// It takes the keys in the next pass.
    fresh: bool,
}

/// A link being asked for: what it is put in the note as.
pub(crate) struct LinkCard {
    block: Block,
    typed: String,
    /// It takes the keys in the next pass.
    fresh: bool,
}

/// What the editor keeps between passes.
#[derive(Default)]
pub(crate) struct State {
    /// The note it was last drawn for.
    note: Option<PathBuf>,
    heights: HashMap<u64, f32>,
    /// The byte the page was last laid out around: it stays while the pointer is down, so nothing moves under a drag.
    lit: Option<usize>,
    /// The caret as of the last pass.
    caret: Option<usize>,
    /// The block whose menu is open.
    menu: Option<usize>,
    pub(super) drag: Option<usize>,
    /// The keys were used after the mouse last moved: the handles go with the caret, not with a mouse at rest.
    typing: bool,
    /// Where the mouse was when it last moved.
    mouse: Option<egui::Pos2>,
    /// The chosen row of the "/" menu, and what was typed when it was chosen.
    slash: (usize, String),
    /// The "/" (char) whose menu Escape shut.
    slash_shut: Option<usize>,
    /// The arrows moved in the "/" menu this pass.
    stepped: bool,
    /// The caret was moved left with the keys this pass.
    left: bool,
    /// Where the bar of formats was drawn.
    bar: Option<Rect>,
    tints: bool,
    link: Option<LinkCard>,
    cell: Option<Cell>,
    page: Option<(u64, Arc<Page>)>,
    /// The blocks chosen in the margin, and the text they are blocks of.
    pub(super) picked: BTreeSet<usize>,
    pub(super) picked_in: u64,
    /// Where a drag over the margin began, from the page's corner, and what was chosen before it.
    pub(super) marquee: Option<(egui::Vec2, BTreeSet<usize>)>,
    /// The rows of each table, down from its own top.
    pub(super) rows: HashMap<usize, Vec<f32>>,
    /// Where each exported page starts in the text (bytes), as last worked out.
    pub(super) breaks: Vec<usize>,
    /// Where the menu of a block was asked for with a press on the block itself.
    menu_at: Option<egui::Pos2>,
    /// The block the right button went down on. The caret goes there too and may unfold a block above, so by the time the
    /// button is up the pointer can be over another one.
    pressed_on: Option<usize>,
    /// The block whose edge is being dragged.
    pub(super) sizing: Option<super::size::Sizing>,
    /// The blocks that show all their lines whatever height they were given.
    open: BTreeSet<usize>,
    /// Where what a block shows was drawn this pass.
    shown: Option<Rect>,
    /// The caret was put somewhere that may be out of sight: it is brought into it.
    pub(super) reveal: bool,
    pub(super) language: Option<super::language::LanguageCard>,
    pub(super) language_at: Option<Rect>,
}

impl State {
    /// How high what each block shows was drawn.
    pub(super) fn heights(&self) -> HashMap<u64, f32> {
        self.heights.clone()
    }

    /// Asks for the address of `block`: a picture, a video or a page on the web.
    pub(super) fn ask_link(&mut self, block: Block) {
        self.link = Some(LinkCard { block, typed: String::new(), fresh: true });
    }

    /// The note's file is `file` now: its undo history stays.
    pub(crate) fn renamed(&mut self, file: &Path) {
        self.note = Some(file.to_path_buf());
    }
}

/// What the note asks the app for, done once the panel is drawn.
#[derive(Debug)]
pub(super) enum Ask {
    /// The note's new text and selection.
    Edit(Edited),
    /// The text changed in place, and the caret stays.
    Text(String),
    Cite(Target, String),
    Address(String),
    /// A note or file the text links to.
    File(String),
    /// Blocks chosen in the margin were changed: the note's new text, and the blocks chosen now.
    Blocks(Edited, BTreeSet<usize>),
    /// Pick a picture or a video for char `at` of the note, whose text is `text` now.
    Pick {
        text: String,
        at: usize,
        block: Block,
    },
    /// Keep this picture beside the note and put it at the caret.
    Paste(Arc<egui::ColorImage>),
}

/// Whether `block` is made of an address, which a small card asks for.
pub(super) fn takes_link(block: Block) -> bool {
    matches!(block, Block::PictureLink | Block::YouTube | Block::Embed)
}

/// What `address` is written as in the note, asked for as `block`; `None` for what is no address.
pub(super) fn embedded(address: &str, block: Block) -> Option<String> {
    let address = address.trim();
    let address = if embeds::is_address(address) { address.to_owned() } else { format!("https://{address}") };
    let host = address.split("://").nth(1)?.split(['/', '?', '#']).next()?;
    if !host.contains('.') || address.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let address = address.replace('"', "%22").replace('<', "%3C").replace('>', "%3E").replace('(', "%28").replace(')', "%29");
    let shown = format!("![]({address})");
    let known =
        blocks::youtube_id(&address).is_some() || matches!(blocks::embed(&format!("![[{address}]]")), Some(Embed::Picture(_) | Embed::Video(_)));
    Some(match block {
        Block::YouTube if blocks::youtube_id(&address).is_none() => return None,
        Block::Embed if !known => format!("<iframe src=\"{}\"></iframe>", address.replace('&', "&amp;")),
        _ => shown,
    })
}

/// The colours of [`TINTS`] for the words and for what is behind them, and one that takes both off.
pub(super) fn tint_rows(ui: &mut Ui, inks: Inks) -> Option<Option<Wrap>> {
    let mut picked = None;
    for behind in [false, true] {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (rgb, name) in TINTS {
                let colour = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                let template = if behind { tl!("{colour} background") } else { tl!("{colour} text") };
                let label = crate::i18n::fmt(template, &[("colour", tl!(name))]);
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                let fill = if behind { colour.gamma_multiply(0.45) } else { inks.code_bg };
                ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
                let ink = if behind { inks.text } else { colour };
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, "A", egui::FontId::proportional(14.0), ink);
                if response.hovered() || response.has_focus() {
                    ui.painter().rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0, inks.text), egui::StrokeKind::Inside);
                }
                if response.on_hover_text(label).clicked() {
                    picked = Some(Some(if behind { Wrap::Back(rgb) } else { Wrap::Color(rgb) }));
                }
            }
        });
    }
    if Button::new(tl!("No colour").to_string()).id_salt("no-colour").show(ui).clicks > 0 {
        picked = Some(None);
    }
    picked
}

/// The note, drawn for editing, or for reading alone.
pub(super) struct Editor<'a> {
    pub text: &'a mut String,
    pub style: &'a NotesStyle,
    pub file: Option<&'a Path>,
    pub reading: bool,
    /// The colours of the book's page.
    pub page: Option<PageInks>,
    pub state: &'a mut State,
    pub embeds: &'a mut Embeds,
    /// The colour of blocks chosen in the margin and of words selected; the theme's when none.
    pub chosen: Option<Color32>,
    /// The sheets it is divided into; none for one that runs on.
    pub paper: Option<Paper>,
    /// How much larger than on paper the note shows: the sizes its blocks have are for paper.
    pub scale: f32,
    /// The search in the note, while its bar is open.
    pub search: Option<&'a mut super::find::NoteFind>,
    /// The note is laid out for paper, in these colours: its pictures are only given their place.
    pub printing: Option<(Inks, &'a mut Vec<(Rect, PathBuf)>)>,
}

/// What a pass of the editor brings back.
#[derive(Default)]
pub(super) struct Out {
    pub changed: bool,
    pub ask: Option<Ask>,
    /// How many sheets it takes, when it is divided into sheets.
    pub sheets: usize,
}

/// A small button painted on the page: a plain egui one, as it lies among the text.
fn chip(ui: &mut Ui, rect: Rect, id: egui::Id, label: &str, painted: &str, inks: Inks) -> Response {
    let response = ui.interact(rect, id, over_text());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().rect_filled(rect, CornerRadius::same(4), inks.hover);
    }
    let ink = if lit { inks.text } else { inks.faint };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, painted, egui::FontId::proportional(rect.height() * 0.8), ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(label)
}

/// The keys that move a caret.
const CARET_KEYS: [egui::Key; 8] = [
    egui::Key::ArrowUp,
    egui::Key::ArrowDown,
    egui::Key::ArrowLeft,
    egui::Key::ArrowRight,
    egui::Key::PageUp,
    egui::Key::PageDown,
    egui::Key::Home,
    egui::Key::End,
];

/// The keys that, with Ctrl (Command on a Mac), make a note larger, smaller, and its usual size again.
const ZOOM_KEYS: [egui::Key; 4] = [egui::Key::Plus, egui::Key::Equals, egui::Key::Minus, egui::Key::Num0];

fn held_keys() -> egui::Id {
    egui::Id::unique("myapp.notes.caret-keys")
}

/// Before the pass: the caret keys pressed while the note has the keyboard are the note's. The framework gives an arrow no
/// component of its own takes to the page beside it, so they are put aside here and [`caret_keys`] hands them over.
pub(crate) fn hold_caret_keys(ctx: &egui::Context, raw: &mut egui::RawInput) {
    let Some(focused) = ctx.memory(|m| m.focused()) else { return };
    let cell = ctx.data(|d| d.get_temp::<egui::Id>(cell_field()));
    if focused != editor_id()
        && focused != super::pick::picked_id()
        && focused != title_id()
        && focused != link_field()
        && focused != super::language::language_field()
        && Some(focused) != cell
    {
        return;
    }
    let mut held = Vec::new();
    // Blocks chosen in the margin take every key: they are no text field, which the framework would leave them to.
    let picked = focused == super::pick::picked_id();
    raw.events.retain(|event| {
        let caret = match event {
            egui::Event::Key { key, pressed: true, modifiers, .. } => {
                picked || CARET_KEYS.contains(key) || (modifiers.command && ZOOM_KEYS.contains(key))
            }
            egui::Event::Copy | egui::Event::Cut => picked,
            // A picture pasted while writing goes into the note, not onto the book's page.
            egui::Event::PasteImage(_) => focused == editor_id(),
            _ => false,
        };
        if caret {
            held.push(event.clone());
        }
        !caret
    });
    if !held.is_empty() {
        ctx.data_mut(|d| d.insert_temp(held_keys(), held));
    }
}

/// The caret keys put aside for this pass, back among its events.
pub(super) fn caret_keys(ctx: &egui::Context) {
    if let Some(held) = ctx.data_mut(|d| d.remove_temp::<Vec<egui::Event>>(held_keys())) {
        ctx.input_mut(|i| i.events.extend(held));
    }
}

/// Where the id of the table cell being typed in is kept, for [`hold_caret_keys`].
fn cell_field() -> egui::Id {
    egui::Id::unique("myapp.notes.cell-field")
}

/// The field a link to put in the note is typed in.
fn link_field() -> egui::Id {
    egui::Id::unique("myapp.notes.link-field")
}

/// What a control over the words senses: a drag too, which would else reach the words under it and move the caret there.
pub(super) fn over_text() -> Sense {
    Sense::click_and_drag()
}

/// Leaves the keys with the field `id` that `had` them, in a pass that draws it disabled.
pub(super) fn keep_focus(ui: &Ui, id: egui::Id, had: bool) {
    if had && !ui.is_enabled() {
        let layer = ui.layer_id();
        ui.ctx().memory_mut(|m| {
            m.interested_in_focus(id, layer);
            m.request_focus(id);
        });
    }
}

/// The six dots of a block's handle.
fn grip_dots(ui: &Ui, rect: Rect, ink: Color32) {
    let c = rect.center();
    for x in [-2.5, 2.5] {
        for y in [-5.0, 0.0, 5.0] {
            ui.painter().circle_filled(c + vec2(x, y), 1.3, ink);
        }
    }
}

/// The strips under a table and beside it that add a row (0) or a column (1); the one pressed.
fn more_of(ui: &mut Ui, table: Rect, index: usize, inks: Inks) -> Option<i32> {
    let below = Rect::from_min_size(table.left_bottom() + vec2(0.0, 2.0), vec2(table.width(), 14.0));
    let beside = Rect::from_min_size(table.right_top() + vec2(2.0, 0.0), vec2(14.0, table.height()));
    let near = ui.rect_contains_pointer(Rect::from_min_max(table.min, beside.right_bottom() + vec2(0.0, 16.0)));
    let mut pressed = None;
    for (rect, label, what) in [(below, tl!("Add a row"), 0), (beside, tl!("Add a column"), 1)] {
        let id = editor_id().with(("table-more", index, what));
        if near || ui.memory(|m| m.has_focus(id)) {
            ui.painter().rect_filled(rect, CornerRadius::same(3), inks.code_bg);
            let response = chip(ui, rect, id, label, "", inks);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "+", egui::FontId::proportional(12.0), inks.faint);
            if response.clicked() {
                pressed = Some(what);
            }
        }
    }
    pressed
}

/// How wide the columns of `table` are in `room`, each as its widest words, which `wide` tells for a text and whether it is in
/// the first row. Drawn out over the room unless it is `loose`.
fn column_widths(table: &blocks::Table, room: f32, loose: bool, wide: impl Fn(&str, bool) -> f32) -> Vec<f32> {
    let widest = |c: usize| table.rows.iter().enumerate().map(|(r, row)| row.get(c).map_or(0.0, |t| wide(t, r == 0))).fold(0.0, f32::max);
    let widths = (0..table.columns().max(1)).map(|c| (widest(c) + 18.0).clamp(56.0, room.max(56.0)));
    let sum: f32 = widths.clone().sum();
    let scale = match room / sum {
        fits if fits > 1.0 && loose => 1.0,
        fits => fits.min(1.6),
    };
    widths.map(|w| w * scale).collect()
}

/// The words of a cell, and the equations among them, from `corner`.
fn cell_words(ui: &Ui, corner: egui::Pos2, galley: Arc<egui::Galley>, maths: &[page::MathAt], inks: Inks) {
    for math in maths {
        let row = galley.pos_from_cursor(CCursor { index: math.at.into(), prefer_next_row: true }).translate(corner.to_vec2());
        math.drawn.paint(ui.painter(), super::equation::on_row(row, math.down), math.ink);
    }
    ui.painter().galley(corner, galley, inks.text);
}

/// The menu of a cell: where its table, which stands as `now`, is to stand, and which row or column to add (0, 1) or take out
/// (2, 3).
fn table_menu(ui: &mut Ui, cell: &Response, now: Option<super::style::NoteAlign>) -> (Option<super::style::NoteAlign>, Option<i32>) {
    let (mut to, mut picked) = (None, None);
    Menu::context(tl!("Table"), cell).show(ui, |ui, _| {
        for (icon, label, align) in super::size::ALIGNS.into_iter().take(3) {
            if MenuItem::new(tl!(label)).icon(IconId::new(icon)).selected(now == Some(align)).show(ui).ran {
                to = Some(align);
            }
        }
        for (label, what) in [(tl!("Insert row below"), 0), (tl!("Insert column after"), 1), (tl!("Delete row"), 2), (tl!("Delete column"), 3)] {
            if MenuItem::new(label.to_string()).show(ui).ran {
                picked = Some(what);
            }
        }
    });
    (to, picked)
}

/// A triangle that points right (shut) or down (open).
fn fold_mark(ui: &Ui, at: egui::Pos2, open: bool, ink: Color32) {
    let r = 3.5;
    let points = if open {
        vec![at + vec2(-r, -r * 0.6), at + vec2(r, -r * 0.6), at + vec2(0.0, r * 0.8)]
    } else {
        vec![at + vec2(-r * 0.6, -r), at + vec2(r * 0.8, 0.0), at + vec2(-r * 0.6, r)]
    };
    ui.painter().add(Shape::convex_polygon(points, ink, Stroke::NONE));
}

/// Before Backspace or Delete takes a character at byte `at` of `text`: past what `hidden` says never shows in a line, so the
/// key takes the character on its other side.
fn step_over(ctx: &egui::Context, text: &str, at: usize, hidden: impl Fn(&str) -> Vec<Range<usize>>) {
    for (key, back) in [(egui::Key::Backspace, true), (egui::Key::Delete, false)] {
        if ctx.input(|i| i.key_pressed(key)) {
            let line = markdown::line_around(text, at);
            let tags = hidden(&text[line.clone()]);
            let mut to = at - line.start;
            let past = |to: usize| tags.iter().find(|t| if back { t.end == to } else { t.start == to }).filter(|t| !t.is_empty());
            while let Some(tag) = past(to) {
                to = if back { tag.start } else { tag.end };
            }
            if to != at - line.start {
                let to = markdown::char_of(text, line.start + to);
                select(ctx, to, to);
            }
        }
    }
}

/// The picture pasted into the note this pass.
fn pasted_picture(ctx: &egui::Context) -> Option<Arc<egui::ColorImage>> {
    if !ctx.memory(|m| m.has_focus(editor_id())) {
        return None;
    }
    let mut picture = None;
    ctx.input_mut(|i| {
        i.events.retain(|event| match event {
            egui::Event::PasteImage(image) => {
                picture = Some(image.clone());
                false
            }
            _ => true,
        });
    });
    picture
}

/// `text` laid out as `drawing` says, on the sheets of `paper` when it is divided into some.
fn laid_out(ui: &Ui, text: &str, drawing: &Drawing<'_>, rows: &HashMap<usize, Vec<f32>>, paper: Option<Paper>) -> Page {
    let page = page::compose(ui, text, drawing);
    match paper {
        Some(paper) => sheets::divide(page, text, rows, &paper),
        None => page,
    }
}

impl Editor<'_> {
    pub fn show(mut self, ui: &mut Ui) -> Out {
        let at = column(ui.available_width(), self.style);
        self.show_in(ui, at)
    }

    /// The page as it was last laid out.
    pub fn laid(&self) -> Option<Arc<Page>> {
        self.state.page.as_ref().map(|(_, page)| page.clone())
    }

    /// [`Self::show`] with the words in a column `left` of the panel's edge and `width` wide.
    pub fn show_in(&mut self, ui: &mut Ui, (left, width): (f32, f32)) -> Out {
        let ctx = ui.ctx().clone();
        let inks = self.printing.as_ref().map_or_else(|| Inks::of(ui, self.style, self.page), |(inks, _)| *inks);
        let mut out = Out::default();
        if self.state.note.as_deref() != self.file {
            // Another note: its own undo history, and no caret yet.
            *self.state = State { note: self.file.map(Path::to_path_buf), ..State::default() };
            let mut kept = TextEditState::load(&ctx, editor_id()).unwrap_or_default();
            kept.clear_undoer();
            kept.cursor.set_char_range(None);
            kept.store(&ctx, editor_id());
        }
        // The panel is also drawn to be measured, disabled: that pass takes no keys and floats nothing.
        let writing = !self.reading && ui.is_enabled();
        if writing {
            self.state.left = ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft));
            self.state.stepped = false;
            self.follow(&ctx);
        }
        let full = ui.available_rect_before_wrap();
        if writing && let Some(edit) = self.block_keys(ui) {
            out.ask = Some(edit);
        }
        if writing && let Some(picture) = pasted_picture(&ctx) {
            out.ask = Some(Ask::Paste(picture));
        }
        if writing && let Some(edit) = self.keys(&ctx) {
            self.text.clone_from(&edit.text);
            select(&ctx, edit.anchor, edit.caret);
            out.ask = Some(Ask::Edit(edit));
        }
        let slash = if writing { self.slash_menu(&ctx) } else { None };
        let focused = ctx.memory(|m| m.has_focus(editor_id()));
        let range = selection(&ctx).filter(|_| focused);
        if !ctx.input(|i| i.pointer.any_down()) || self.state.lit.is_none() {
            self.state.lit = range.filter(|(a, c)| a == c && !self.reading).map(|(_, c)| markdown::byte_of(self.text, c));
        }
        let page = self.page(ui, inks, width);
        let origin = pos2(full.left() + left, full.top());
        let chosen = self.chosen.unwrap_or_else(|| inks.text.gamma_multiply(0.16));
        if writing {
            self.margins(ui, &page, origin, width);
        }
        // The grounds of boxes lie under the words.
        let ground: Vec<_> = (0..page.parts.len() + 4).map(|_| ui.painter().add(Shape::Noop)).collect();
        self.look_at(ui, &page, origin, inks, range.map(|(_, caret)| caret));
        let before = out.ask.is_none().then(|| self.text.clone());
        let had_focus = focused;
        let response = {
            let rect = Rect::from_min_size(origin, vec2(width, page.size().y.max(self.style.size * 2.0)));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt("note-page"));
            child.visuals_mut().selection.bg_fill = chosen;
            let laid = page.galley.clone();
            let before = self.text.clone();
            let (style, state, paper) = (self.style, &*self.state, self.paper);
            let (scale, math) = (self.scale, self.math_face(ui));
            let fresh = |ui: &Ui, text: &str| {
                let caret = state.lit.map(|c| markdown::byte_of(text, markdown::char_of(&before, c.min(before.len()))));
                let sizing = state.sizing.map(|s| (s.part, s.frame));
                let (heights, open) = (&state.heights, &state.open);
                let drawing = Drawing { style, inks, width, caret, heights, printing: false, scale, math, open, sizing };
                laid_out(ui, text, &drawing, &state.rows, paper).galley
            };
            let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, _: f32| {
                if buf.as_str() == before { laid.clone() } else { fresh(ui, buf.as_str()) }
            };
            // As the first words will stand: in their type, in the middle of their line.
            let row = page.lines.first().map(super::page::LineAt::row);
            let hint = egui::RichText::new(tl!("Write your notes here. Type / for headings, lists, tables and more."));
            let hint = hint.font(page::font(self.style, &markdown::Look::default())).line_height(row);
            if self.printing.is_some() {
                for line in page.lines.iter().filter(|l| l.bottom - l.top > 0.5) {
                    child.painter().galley(origin + vec2(line.left + line.shift, line.top), line.laid.clone(), inks.text);
                }
                child.allocate_rect(rect, Sense::hover())
            } else if self.reading {
                let mut shown = self.text.as_str();
                egui::TextEdit::multiline(&mut shown)
                    // The settings show a sample of a note while a note may be open.
                    .id(ui.scope_id().with("note-reading"))
                    .desired_width(width)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter)
                    .show(&mut child)
                    .response
                    .response
            } else {
                let shown = egui::TextEdit::multiline(self.text)
                    .id(editor_id())
                    // A pass that only measures the panel types nothing.
                    .interactive(ui.is_enabled())
                    .hint_text(hint)
                    .desired_width(width)
                    .desired_rows(8)
                    .frame(egui::Frame::NONE)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(&mut child);
                out.changed = shown.response.changed();
                shown.response.response
            }
        };
        if self.printing.is_some() {
            self.dress_all(ui, &page, (origin, width), &ground, inks);
            return out;
        }
        ctx.accesskit_node_builder(response.id, |node| node.set_label(tl!("Note")));
        // A pass that only measures the panel shows it disabled, and egui drops the focus of a disabled widget: the editor
        // keeps the focus it had, as the framework's own text fields do.
        keep_focus(ui, editor_id(), had_focus);
        // Room under the last block, where a click goes on writing.
        let tail = match self.paper {
            Some(paper) => {
                out.sheets = page.starts.len().max(1);
                let below = origin.y + page.parts.last().map_or(0.0, |p| p.bottom);
                Rect::from_min_max(pos2(origin.x, below), pos2(origin.x + width, paper.sheet(origin, out.sheets - 1).bottom()))
            }
            None => {
                let bottom = origin.y + page.size().y;
                Rect::from_min_size(pos2(full.left(), bottom), vec2(full.width(), (full.bottom() - bottom).max(self.style.size * 6.0)))
            }
        };
        ui.allocate_rect(Rect::from_min_max(full.min, pos2(full.right(), tail.bottom().max(full.top()))), Sense::hover());
        if out.changed {
            ctx.request_repaint();
            // What the blocks have beside their words is drawn for the page as it is now, so nothing blinks or stands
            // where the words were.
            let shorter = before.as_ref().is_some_and(|before| self.text.len() < before.len());
            if let Some(before) = before {
                self.state.lit = self.state.lit.map(|c| markdown::byte_of(self.text, markdown::char_of(&before, c.min(before.len()))));
                let page = self.page(ui, inks, width);
                self.dress_all(ui, &page, (origin, width), &ground, inks);
                if let Some(paper) = self.paper {
                    out.sheets = page.starts.len().max(1);
                    sheets::between(ui, &paper, out.sheets, origin, self.style, inks);
                }
                if writing {
                    out.ask = self.handles(ui, &page, origin, width, inks);
                }
            }
            self.typed(&ctx, &mut out);
            if out.ask.is_none()
                && shorter
                && let Some((_, caret)) = selection(&ctx)
            {
                out.ask = markdown::mended(self.text, caret).map(Ask::Edit);
            }
            return out;
        }
        if !self.reading && ui.interact(tail, editor_id().with("tail"), Sense::click()).clicked() {
            let last_is_text = page.parts.last().is_none_or(|p| matches!(p.part.kind, Kind::Blank | Kind::Text));
            let mut text = self.text.clone();
            if !last_is_text {
                text.push('\n');
            }
            let end = text.chars().count();
            if last_is_text {
                select(&ctx, end, end);
            } else {
                out.ask = Some(Ask::Edit(Edited { text, anchor: end, caret: end }));
            }
        }
        if let Some(ask) = self.dress_all(ui, &page, (origin, width), &ground, inks) {
            out.ask = Some(ask);
        }
        self.tint_picked(ui, &page, origin, width, chosen);
        if let Some(paper) = self.paper {
            sheets::between(ui, &paper, out.sheets, origin, self.style, inks);
        }
        if writing {
            if let Some(ask) = self.handles(ui, &page, origin, width, inks) {
                out.ask = Some(ask);
            }
            if let Some(ask) = self.floating(ui, &page, origin, inks, slash) {
                out.ask = Some(ask);
            }
        }
        self.links(ui, &page, origin, &response, &mut out);
        self.snap(&ctx, &page);
        out
    }

    /// Brings into sight what was asked for, and marks what is looked for in the note.
    fn look_at(&mut self, ui: &Ui, page: &Page, origin: egui::Pos2, inks: Inks, caret: Option<usize>) {
        if !ui.is_enabled() {
            return;
        }
        if let Some(caret) = caret.filter(|_| self.state.reveal) {
            self.state.reveal = false;
            let at = page.galley.pos_from_cursor(CCursor::new(caret)).translate(origin.to_vec2());
            ui.scroll_to_rect(at, Some(egui::Align::Center));
        }
        if let Some(search) = self.search.as_deref_mut() {
            search.refresh(self.text, caret);
            search.paint(ui, page, self.text, origin, inks);
        }
    }

    /// What floats over the note while it is written: the bar of formats, the cards and the "/" menu.
    fn floating(&mut self, ui: &mut Ui, page: &Page, origin: egui::Pos2, inks: Inks, slash: Option<(Range<usize>, Vec<Block>)>) -> Option<Ask> {
        let mut ask = self.bar(ui, page, origin, inks);
        ask = self.link_card(ui, page, origin, inks).or(ask);
        ask = self.language_card(ui, inks).or(ask);
        self.formula_card(ui, page, origin, inks);
        if let Some((range, blocks)) = slash {
            ask = self.slash_rows(ui, page, origin, range, &blocks, inks).or(ask);
        }
        ask
    }

    /// [`Self::dress`] for every block in sight.
    fn dress_all(
        &mut self,
        ui: &mut Ui,
        page: &Page,
        (origin, width): (egui::Pos2, f32),
        ground: &[egui::layers::ShapeIdx],
        inks: Inks,
    ) -> Option<Ask> {
        let clip = ui.clip_rect();
        let mut asked = None;
        for (index, (part, under)) in page.parts.iter().zip(ground).enumerate() {
            let (left, right) = (part.inset, part.inset + part.width.min(width));
            let rect = Rect::from_min_max(origin + vec2(left, part.top), origin + vec2(right, part.bottom));
            if rect.expand(40.0).intersects(clip) {
                self.state.shown = None;
                asked = self.dress(ui, page, index, rect, *under, inks).or(asked);
                if self.printing.is_none()
                    && !self.reading
                    && let Some(at) = self.state.shown.take()
                {
                    asked = self.edges(ui, page, index, at, inks).or(asked);
                }
            }
        }
        for math in &page.maths {
            let row = page.galley.pos_from_cursor(CCursor { index: math.at.into(), prefer_next_row: true }).translate(origin.to_vec2());
            if row.expand(math.drawn.height()).intersects(clip) || self.printing.is_some() {
                math.drawn.paint(ui.painter(), super::equation::on_row(row, math.down), math.ink);
            }
        }
        asked
    }

    /// What the note's equations are set in; it is looked for once a note has one.
    fn math_face(&self, ui: &Ui) -> crate::typeface::Typeface {
        if self.text.contains('$') { super::equation::face(ui.ctx(), self.style.face) } else { self.style.face }
    }

    /// The equation the caret is in, drawn under its line as it is typed.
    fn formula_card(&self, ui: &Ui, page: &Page, origin: egui::Pos2, inks: Inks) {
        let ctx = ui.ctx();
        let Some((anchor, caret)) = selection(ctx).filter(|_| ctx.memory(|m| m.has_focus(editor_id()))) else { return };
        let at = markdown::byte_of(self.text, caret);
        let part = page.parts.iter().find(|p| (p.part.range.start..=p.part.range.end).contains(&at));
        if part.is_none_or(|p| p.gap.is_some() || matches!(p.part.kind, Kind::Code { .. } | Kind::Html | Kind::Properties)) {
            return;
        }
        let line = markdown::line_around(self.text, at);
        let source = &self.text[line.clone()];
        let spans = markdown::spans(source);
        let here = |s: &&markdown::Span| s.look.math && (s.range.start..=s.range.end).contains(&(at - line.start));
        let Some(math) = spans.iter().find(here) else { return };
        let anchor = markdown::byte_of(self.text, anchor);
        if !(line.start + math.range.start..=line.start + math.range.end).contains(&anchor) {
            return;
        }
        let pen = super::equation::Pen { face: self.math_face(ui), words: self.style.face, size: self.style.size * 1.15, ink: inks.text };
        let Some(drawn) = super::equation::laid(ui, &source[math.range.clone()], pen, false, 420.0) else { return };
        let first = markdown::char_of(self.text, line.start + math.range.start);
        let under = page.galley.pos_from_cursor(CCursor::new(first)).translate(origin.to_vec2());
        egui::Area::new(egui::Id::unique("myapp.notes.formula-card"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .fixed_pos(under.left_bottom() + vec2(-8.0, 6.0))
            .constrain_to(ctx.content_rect())
            .show(ctx, |ui| {
                inks.sheet(ui).show(ui, |ui| {
                    let rect = ui.allocate_exact_size(vec2(drawn.width, drawn.height()), Sense::hover()).0;
                    drawn.paint(ui.painter(), rect.left_top() + vec2(0.0, drawn.over), inks.text);
                });
            });
    }

    /// The page for the text as it is, kept while nothing about it changes.
    fn page(&mut self, ui: &Ui, inks: Inks, width: f32) -> Arc<Page> {
        let mut hasher = std::hash::DefaultHasher::new();
        self.text.hash(&mut hasher);
        // Only the caret's line matters to the layout.
        let line = self.state.lit.map(|c| markdown::line_around(self.text, c.min(self.text.len())));
        line.hash(&mut hasher);
        for n in [width, ui.pixels_per_point()] {
            n.to_bits().hash(&mut hasher);
        }
        self.style.key().hash(&mut hasher);
        inks.hash(&mut hasher);
        self.scale.to_bits().hash(&mut hasher);
        let (math, sizing) = (self.math_face(ui), self.state.sizing.map(|s| (s.part, s.frame)));
        math.hash(&mut hasher);
        self.state.open.hash(&mut hasher);
        format!("{sizing:?}").hash(&mut hasher);
        let mut heights: Vec<(u64, u32)> = self.state.heights.iter().map(|(k, h)| (*k, h.to_bits())).collect();
        heights.sort_unstable();
        heights.hash(&mut hasher);
        if let Some(paper) = self.paper {
            paper.key().hash(&mut hasher);
            let mut rows: Vec<(usize, Vec<u32>)> = self.state.rows.iter().map(|(k, rows)| (*k, rows.iter().map(|y| y.to_bits()).collect())).collect();
            rows.sort_unstable();
            rows.hash(&mut hasher);
        }
        let key = hasher.finish();
        if let Some((kept, page)) = &self.state.page
            && *kept == key
        {
            return page.clone();
        }
        let caret = self.state.lit.map(|c| c.min(self.text.len()));
        let printing = self.printing.is_some();
        let (heights, open) = (&self.state.heights, &self.state.open);
        let drawing = Drawing { style: self.style, inks, width, caret, heights, printing, scale: self.scale, math, open, sizing };
        let page = Arc::new(laid_out(ui, self.text, &drawing, &self.state.rows, self.paper));
        self.state.breaks.clone_from(&page.starts);
        self.state.page = Some((key, page.clone()));
        page
    }

    /// After typing: the address of a video or a picture pasted alone on a line becomes that.
    fn typed(&mut self, ctx: &egui::Context, out: &mut Out) {
        let pasted = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        let Some((anchor, caret)) = selection(ctx).filter(|_| pasted) else { return };
        let at = markdown::byte_of(self.text, caret);
        let line = markdown::line_around(self.text, at);
        let address = self.text[line.clone()].trim();
        let shows = |address: &str| {
            let known = matches!(blocks::embed(&format!("![[{address}]]")), Some(Embed::YouTube(_) | Embed::Picture(_) | Embed::Video(_)));
            embedded(address, Block::Embed).filter(|_| embeds::is_address(address) && known)
        };
        if anchor == caret
            && let Some(source) = shows(address)
        {
            let new = format!("{source}\n");
            let mut text = self.text.clone();
            let after = text[line.end..].starts_with('\n');
            text.replace_range(line.clone(), if after { new.trim_end() } else { &new });
            let caret = line.start + new.len();
            out.ask = Some(Ask::Edit(markdown::edited(text.clone(), caret.min(text.len()), caret.min(text.len()))));
        }
    }

    /// Keys the editor reads before egui's text edit does.
    fn keys(&mut self, ctx: &egui::Context) -> Option<Edited> {
        use egui::{Key, Modifiers};
        if !ctx.memory(|m| m.has_focus(editor_id())) {
            return None;
        }
        let (anchor, caret) = selection(ctx)?;
        let source = self.text.clone();
        let text = source.as_str();
        let pressed = |modifiers: Modifiers, key: Key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        let command = Modifiers::COMMAND;
        if pressed(command | Modifiers::SHIFT, Key::X) {
            return Some(markdown::wrap(text, anchor, caret, Wrap::Strike));
        }
        if pressed(command | Modifiers::SHIFT, Key::E) {
            return Some(markdown::wrap(text, anchor, caret, Wrap::Math));
        }
        if pressed(command | Modifiers::SHIFT, Key::H) {
            return Some(markdown::wrap(text, anchor, caret, Wrap::Highlight));
        }
        for (key, wrap) in [(Key::B, Wrap::Bold), (Key::I, Wrap::Italic), (Key::U, Wrap::Underline), (Key::K, Wrap::Link), (Key::E, Wrap::Code)] {
            if pressed(command, key) {
                return Some(markdown::wrap(text, anchor, caret, wrap));
            }
        }
        let parts = blocks::parts(text);
        let at = markdown::byte_of(text, caret);
        let index = blocks::part_of(&parts, at);
        if pressed(command, Key::A) {
            // The block first; the whole note when the block is chosen already.
            let words = parts.get(index).map(|p| blocks::words_of(text, p)).unwrap_or_default();
            let block = markdown::char_of(text, words.start)..markdown::char_of(text, words.end);
            let whole = block.is_empty() || (anchor.min(caret) <= block.start && anchor.max(caret) >= block.end);
            let range = if whole { 0..text.chars().count() } else { block };
            select(ctx, range.start, range.end);
            return None;
        }
        if pressed(command, Key::Slash) {
            self.state.menu = Some(index);
            return None;
        }
        if pressed(command, Key::D) {
            return blocks::duplicated(text, index);
        }
        for (key, down) in [(Key::ArrowUp, false), (Key::ArrowDown, true)] {
            if pressed(Modifiers::ALT | Modifiers::SHIFT, key) {
                return blocks::nudged(text, index, down);
            }
        }
        if self.slash_keys(ctx) {
            return None;
        }
        let kind = parts.get(index).map(|p| &p.kind);
        let words = !matches!(kind, Some(Kind::Code { .. } | Kind::Html | Kind::Table | Kind::Formula | Kind::Properties));
        if anchor == caret && matches!(kind, Some(Kind::Html | Kind::Formula)) {
            step_over(ctx, text, at, |line| super::frame::comment(line).map(|(at, _)| at).into_iter().collect());
        }
        if anchor == caret
            && matches!(kind, Some(Kind::Code { live: false, .. }))
            && let Some(part) = parts.get(index)
        {
            // The marks around code don't show: the keys never run its lines into them, and take an empty block away whole.
            let lines = &text[part.range.clone()];
            let first = lines.find('\n').map(|n| part.range.start + n + 1);
            let last = lines.rfind('\n').map(|n| part.range.start + n);
            let back = first == Some(at) && ctx.input(|i| i.key_pressed(Key::Backspace));
            if back || (last == Some(at) && ctx.input(|i| i.key_pressed(Key::Delete))) {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key: Key::Backspace | Key::Delete, pressed: true, .. })));
                return if back && blocks::inside(lines).trim().is_empty() { blocks::deleted(text, index) } else { None };
            }
        }
        if anchor == caret && words {
            if ctx.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none()) {
                let line = markdown::line_around(text, at);
                let lead = markdown::line_marks(&text[line.clone()]);
                let lead = markdown::words_in(&text[line.clone()]).start.max(lead);
                // At the start of a heading, the new line goes above it.
                let heading = matches!(kind, Some(Kind::Heading(_))) && at == line.start + lead && line.end > at;
                let edit = if heading {
                    let mut text = text.to_owned();
                    text.insert(line.start, '\n');
                    Some(markdown::edited(text, at + 1, at + 1))
                } else {
                    blocks::entered(text, anchor, caret)
                };
                if edit.is_some() {
                    pressed(Modifiers::NONE, Key::Enter);
                    return edit;
                }
            }
            if ctx.input(|i| i.key_pressed(Key::Backspace) && i.modifiers.is_none())
                && let Some(edit) = blocks::unmarked(text, anchor, caret)
            {
                pressed(Modifiers::NONE, Key::Backspace);
                return Some(edit);
            }
            step_over(ctx, text, at, markdown::hidden_tags);
            for (modifiers, deeper) in [(Modifiers::SHIFT, false), (Modifiers::NONE, true)] {
                if ctx.input(|i| i.key_pressed(Key::Tab) && i.modifiers == modifiers)
                    && let Some(edit) = blocks::shifted(text, caret, deeper)
                {
                    pressed(modifiers, Key::Tab);
                    return Some(edit);
                }
            }
        }
        None
    }

    /// The "/" menu's rows for the caret, unless Escape shut it for this "/".
    fn slash_menu(&mut self, ctx: &egui::Context) -> Option<(Range<usize>, Vec<Block>)> {
        if !ctx.memory(|m| m.has_focus(editor_id())) {
            return None;
        }
        let (anchor, caret) = selection(ctx).filter(|(a, c)| a == c)?;
        let _ = anchor;
        let at = markdown::byte_of(self.text, caret);
        let parts = blocks::parts(self.text);
        if parts.get(blocks::part_of(&parts, at)).is_some_and(|p| matches!(p.kind, Kind::Code { .. } | Kind::Html | Kind::Properties)) {
            return None;
        }
        let (range, query) = markdown::slash_query(self.text, caret)?;
        if self.state.slash_shut == Some(range.start) {
            return None;
        }
        self.state.slash_shut = None;
        if self.state.slash.1 != query {
            self.state.slash = (0, query.clone());
        }
        let mut blocks = markdown::matching_blocks(&query, |b| tl!(b.label()).to_string());
        // A note that runs on has no pages to begin.
        blocks.retain(|b| self.style.breaks || *b != Block::PageBreak);
        (!blocks.is_empty()).then_some((range, blocks))
    }

    /// The arrows and Escape in the "/" menu. Enter's pick is made in [`Self::slash_rows`]. Whether a menu is open.
    fn slash_keys(&mut self, ctx: &egui::Context) -> bool {
        let Some((range, blocks)) = self.slash_menu(ctx) else { return false };
        let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let count = blocks.len();
        let was = self.state.slash.0;
        if pressed(egui::Key::ArrowDown) {
            self.state.slash.0 = (self.state.slash.0 + 1) % count;
        }
        if pressed(egui::Key::ArrowUp) {
            self.state.slash.0 = (self.state.slash.0 + count - 1) % count;
        }
        self.state.stepped = self.state.slash.0 != was;
        if pressed(egui::Key::Escape) {
            self.state.slash_shut = Some(range.start);
        }
        if pressed(egui::Key::Enter) || pressed(egui::Key::Tab) {
            ctx.data_mut(|d| d.insert_temp(slash_pick(), true));
        }
        true
    }

    /// `block` put in at the caret in place of the chars `range`.
    fn put(&mut self, range: Range<usize>, block: Block) -> Ask {
        if takes_link(block) {
            let mut text = self.text.clone();
            text.replace_range(markdown::byte_of(&text, range.start)..markdown::byte_of(&text, range.end), "");
            self.state.ask_link(block);
            return Ask::Edit(Edited { text, anchor: range.start, caret: range.start });
        }
        if matches!(block, Block::Picture | Block::Video) {
            let mut text = self.text.clone();
            text.replace_range(markdown::byte_of(&text, range.start)..markdown::byte_of(&text, range.end), "");
            return Ask::Pick { text, at: range.start, block };
        }
        Ask::Edit(markdown::insert_block(self.text, range.end, Some(range), block))
    }

    fn slash_rows(&mut self, ui: &mut Ui, page: &Page, origin: egui::Pos2, range: Range<usize>, blocks: &[Block], inks: Inks) -> Option<Ask> {
        let ctx = ui.ctx().clone();
        let chosen = self.state.slash.0.min(blocks.len() - 1);
        if ctx.data_mut(|d| d.remove_temp::<bool>(slash_pick())).is_some() {
            return Some(self.put(range, blocks[chosen]));
        }
        let at = page.galley.pos_from_cursor(CCursor::new(range.start)).translate(origin.to_vec2());
        let mut picked = None;
        let row = 26.0;
        egui::Area::new(egui::Id::unique("myapp.notes.slash-menu")).order(egui::Order::Foreground).fixed_pos(at.left_bottom() + vec2(0.0, 4.0)).show(
            &ctx,
            |ui| {
                inks.sheet(ui).show(ui, |ui| {
                    ui.set_width(210.0);
                    egui::ScrollArea::vertical().max_height(row * 9.0).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (nth, block) in blocks.iter().enumerate() {
                            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), row), Sense::click());
                            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::MenuItem, true, nth == chosen, tl!(block.label())));
                            if nth == chosen || response.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(5), inks.hover);
                            }
                            if nth == chosen && self.state.stepped {
                                response.scroll_to_me(None);
                            }
                            let icon = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(16.0, 16.0));
                            craft::ui::display::Icon::new(craft::ui::primitives::IconSpec::svg(IconId::new(block.icon())))
                                .show(&mut ui.new_child(egui::UiBuilder::new().max_rect(icon).id_salt(("block-icon", nth))));
                            ui.painter().text(
                                pos2(rect.left() + 34.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                tl!(block.label()),
                                egui::FontId::proportional(13.5),
                                inks.text,
                            );
                            if response.clicked() {
                                picked = Some(*block);
                            }
                        }
                    });
                });
            },
        );
        picked.map(|block| self.put(range, block))
    }

    /// The card that asks for the address of a picture, a video or a page to put in the note.
    fn link_card(&mut self, ui: &mut Ui, page: &Page, origin: egui::Pos2, inks: Inks) -> Option<Ask> {
        let card = self.state.link.as_mut()?;
        let ctx = ui.ctx().clone();
        let caret = selection(&ctx).map_or(usize::MAX, |(_, c)| c).min(self.text.chars().count());
        let at = page.galley.pos_from_cursor(CCursor::new(caret)).translate(origin.to_vec2());
        let clip = ui.clip_rect();
        let fresh = std::mem::take(&mut card.fresh);
        let had = ctx.memory(|m| m.has_focus(link_field()));
        let (enter, escape) = ctx.input_mut(|i| {
            let mut pressed = |key| had && i.consume_key(egui::Modifiers::NONE, key);
            (pressed(egui::Key::Enter), pressed(egui::Key::Escape))
        });
        let block = card.block;
        let (mut put, mut shut) = (enter, escape);
        let hint = match block {
            Block::YouTube => tl!("Paste the address of a YouTube video"),
            Block::PictureLink => tl!("Paste the address of a picture"),
            _ => tl!("Paste the address of a page, a picture or a video"),
        };
        let shown = egui::Area::new(egui::Id::unique("myapp.notes.link-card"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(at.left().min(clip.right() - 360.0).max(clip.left() + 4.0), (at.bottom() + 6.0).clamp(clip.top(), clip.bottom() - 60.0)))
            .constrain_to(ctx.content_rect())
            .show(&ctx, |ui| {
                inks.sheet(ui).show(ui, |ui| {
                    ui.set_width(330.0);
                    ui.label(egui::RichText::new(tl!(block.label())).color(inks.text).size(13.0));
                    ui.horizontal(|ui| {
                        let field = egui::TextEdit::singleline(&mut card.typed).id(link_field()).hint_text(hint).desired_width(230.0);
                        let field = ui.add(field);
                        ui.ctx().accesskit_node_builder(field.id, |node| node.set_label(hint));
                        put |= Button::new(tl!("Add").to_string()).id_salt("add-link").show(ui).clicks > 0;
                        shut |= IconButton::new(IconId::new("close")).label(tl!("Close")).show(ui).clicked();
                    });
                    let wrong = !card.typed.trim().is_empty() && embedded(&card.typed, block).is_none();
                    if wrong {
                        let words =
                            if block == Block::YouTube { tl!("That is not a YouTube video's address.") } else { tl!("That is not an address.") };
                        ui.label(egui::RichText::new(words).color(inks.faint).size(12.0));
                    }
                });
            });
        if fresh {
            ctx.memory_mut(|m| m.request_focus(link_field()));
            ctx.request_repaint();
        } else if shown.response.clicked_elsewhere() {
            shut = true;
        }
        if shut {
            self.state.link = None;
            select(&ctx, caret, caret);
            return None;
        }
        let source = embedded(&card.typed, block).filter(|_| put)?;
        self.state.link = None;
        if let Some(plays) = blocks::embed(&source).and_then(|embed| embeds::page_of(&embed, None)).filter(|_| self.embeds.host.is_some()) {
            // It shows at once: the person has just asked for it.
            self.embeds.play(&source, plays);
        }
        Some(Ask::Edit(super::cite::placed(self.text, Some(caret), &source)))
    }

    /// Draws what block `index` has beside its words, and what it shows in their place.
    fn dress(&mut self, ui: &mut Ui, page: &Page, index: usize, rect: Rect, under: egui::layers::ShapeIdx, inks: Inks) -> Option<Ask> {
        let part = page.parts.get(index)?;
        let source = self.text.get(part.part.range.clone())?.to_owned();
        let size = self.style.size;
        let top = rect.top() - part.top;
        let left = rect.left();
        let row = size * self.style.spacing;
        let look = page::look_of(self.style, &part.part.kind, part.cites);
        let own = !matches!(part.part.kind, Kind::Blank) && !part.cites;
        if own && let Some([r, g, b]) = look.background {
            ui.painter().set(under, Shape::rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(r, g, b)));
        }
        if own && look.border != NoteBorder::None {
            let ink = look.border_color.map_or(inks.edge.gamma_multiply(2.0), |[r, g, b]| Color32::from_rgb(r, g, b));
            let line = Stroke::new(1.0, ink);
            _ = match look.border {
                NoteBorder::Box => ui.painter().rect_stroke(rect, CornerRadius::same(6), line, egui::StrokeKind::Inside),
                NoteBorder::Left => ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(3.0, rect.height())), CornerRadius::same(2), ink),
                NoteBorder::Above => ui.painter().hline(rect.x_range(), rect.top(), line),
                _ => ui.painter().hline(rect.x_range(), rect.bottom(), line),
            };
        }
        let mark = look.color.map_or(inks.text, |[r, g, b]| Color32::from_rgb(r, g, b));
        let line_mid =
            |n: usize| page.lines.get(part.lines.start + n).map(|l| top + l.top + (row * 0.5).min((l.bottom - l.top) * 0.5).max(row * 0.5));
        match &part.part.kind {
            Kind::Bullet => {
                let line = page.lines.get(part.lines.start)?;
                let depth = blocks::indent(&source) / 2;
                let at = pos2(left + line.left - size * 0.75, line_mid(0)?);
                if depth.is_multiple_of(2) {
                    ui.painter().circle_filled(at, size * 0.16, mark);
                } else {
                    ui.painter().circle_stroke(at, size * 0.16, Stroke::new(1.0, mark));
                }
            }
            Kind::Numbered(number) => {
                let line = page.lines.get(part.lines.start)?;
                let at = pos2(left + line.left - size * 0.4, line_mid(0)?);
                ui.painter().text(at, Align2::RIGHT_CENTER, format!("{number}."), egui::FontId::proportional(size), inks.faint);
            }
            Kind::Task(done) => {
                let line = page.lines.get(part.lines.start)?;
                let side = size * 0.95;
                let square = Rect::from_center_size(pos2(left + line.left - size * 0.95, line_mid(0)?), vec2(side, side));
                let words = source.get(line.lead..).unwrap_or_default();
                let response = ui.interact(square.expand(3.0), editor_id().with(("task", index)), over_text());
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *done, words));
                let ink = if response.hovered() || response.has_focus() { inks.text } else { inks.faint };
                if *done {
                    ui.painter().rect_filled(square, CornerRadius::same(4), inks.faint);
                    let c = square.center();
                    let tick = vec![c + vec2(-side * 0.25, 0.0), c + vec2(-side * 0.05, side * 0.2), c + vec2(side * 0.28, -side * 0.2)];
                    ui.painter().add(Shape::line(tick, Stroke::new(1.8, inks.paper)));
                } else {
                    ui.painter().rect_stroke(square, CornerRadius::same(4), Stroke::new(1.3, ink), egui::StrokeKind::Inside);
                }
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    let line_no = self.text[..part.part.range.start].matches('\n').count();
                    return markdown::toggle_task(self.text, line_no).map(Ask::Text);
                }
            }
            Kind::Quote if look.border == NoteBorder::None => {
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                    CornerRadius::same(2),
                    inks.quote.gamma_multiply(0.7),
                );
            }
            Kind::Callout { name, folded } => return self.boxed(ui, page, index, (rect, under), inks, (name, *folded)),
            Kind::Code { live: false, .. } => {
                if look.background.is_none() {
                    ui.painter().set(under, Shape::rect_filled(rect, CornerRadius::same(6), inks.code_bg));
                }
                self.language_name(ui, part, index, rect, inks);
                self.rest_of(ui, part, index, rect, inks);
                self.state.shown = Some(rect);
            }
            Kind::Html => {
                if look.background.is_none() {
                    ui.painter().set(under, Shape::rect_filled(rect, CornerRadius::same(6), inks.code_bg));
                }
                self.rest_of(ui, part, index, rect, inks);
                self.state.shown = Some(rect);
                if !self.reading {
                    let at = Rect::from_min_size(rect.right_top() + vec2(-112.0, 4.0), vec2(106.0, 18.0));
                    let label = tl!("Show as a page");
                    let button = ui.interact(at, editor_id().with(("as-page", index)), over_text());
                    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
                    let ink = if button.hovered() || button.has_focus() { inks.text } else { inks.faint };
                    ui.painter().text(at.right_center(), Align2::RIGHT_CENTER, label, egui::FontId::proportional(11.5), ink);
                    if button.clicked() {
                        let mut text = self.text.clone();
                        let live = format!("```html live\n{}\n```", super::frame::bare(&source));
                        let kind = Kind::Code { language: "html".to_owned(), live: true };
                        text.replace_range(part.part.range.clone(), &super::frame::with(&live, &kind, &part.frame).unwrap_or(live));
                        return Some(Ask::Text(text));
                    }
                }
            }
            _ => {
                let gap = part.gap?;
                if part.live && matches!(part.part.kind, Kind::Table | Kind::Divider | Kind::PageBreak) {
                    return None;
                }
                let at = Rect::from_min_size(pos2(left, top + gap), vec2(rect.width(), f32::INFINITY));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt(("note-shown", index)));
                let ask = self.shown(&mut child, page, index, &source, inks);
                // The room the sheets put in a table is not its own.
                let height = child.min_rect().height() - page.apart.get(&index).and_then(|rows| rows.last()).copied().unwrap_or(0.0);
                let key = page::shown_key(&source, rect.width());
                if self.state.heights.get(&key).is_none_or(|h| (h - height).abs() > 0.5) {
                    if self.state.heights.len() > 4096 {
                        self.state.heights.clear();
                    }
                    self.state.heights.insert(key, height);
                    ui.ctx().request_repaint();
                }
                return ask;
            }
        }
        None
    }

    /// Under code its height cuts: how many lines more there are, which a press shows; and one that hides them again.
    fn rest_of(&mut self, ui: &Ui, part: &PartAt, index: usize, rect: Rect, inks: Inks) {
        let opened = self.state.open.contains(&index) && part.frame.height.is_some() && !part.live;
        if self.printing.is_some() || (part.rest == 0 && !opened) {
            return;
        }
        let label =
            if opened { tl!("Show fewer lines").to_owned() } else { crate::i18n::fmt(tl!("Show {n} more lines"), &[("n", &part.rest.to_string())]) };
        let font = egui::FontId::proportional((self.style.size * 0.8).max(8.0));
        let galley = ui.fonts_mut(|f| f.layout_no_wrap(label.clone(), font, inks.link));
        let at = Align2::LEFT_BOTTOM.anchor_size(rect.left_bottom() + vec2(self.style.size * 1.1, -4.0), galley.size());
        let button = ui.interact(at.expand(3.0), editor_id().with(("rest", index)), over_text());
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if button.hovered() || button.has_focus() {
            ui.painter().rect_filled(button.rect, CornerRadius::same(4), inks.hover);
        }
        ui.painter().galley(at.min, galley, inks.link);
        if button.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !self.state.open.remove(&index) {
            self.state.open.insert(index);
        }
    }

    /// A box: its ground, its bar, its title and its fold. A citation is one, and a click anywhere on it goes to its words.
    fn boxed(
        &self,
        ui: &Ui,
        page: &Page,
        index: usize,
        (rect, under): (Rect, egui::layers::ShapeIdx),
        inks: Inks,
        (name, folded): (&str, Option<bool>),
    ) -> Option<Ask> {
        let part = page.parts.get(index)?;
        let source = self.text.get(part.part.range.clone())?;
        let tint = if part.cites { inks.cite.tint } else { page::box_colour(name, inks) };
        let size = self.style.size;
        let bar = Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
        let fill = |ground: Color32| Shape::rect_filled(rect, CornerRadius::same(6), ground);
        let look = page::look_of(self.style, &part.part.kind, part.cites);
        match self.style.cite {
            _ if !part.cites => {
                if look.background.is_none() {
                    ui.painter().set(under, fill(tint.gamma_multiply(0.10)));
                }
                if look.border == NoteBorder::None {
                    ui.painter().rect_filled(bar, CornerRadius::same(2), tint);
                }
            }
            CiteLook::Card => {
                ui.painter().set(under, fill(inks.cite.ground));
                ui.painter().rect_filled(bar, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, tint);
            }
            CiteLook::Frame => {
                ui.painter().set(under, fill(inks.cite.ground));
                ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, tint), egui::StrokeKind::Inside);
            }
            CiteLook::Line => {
                ui.painter().rect_filled(bar, CornerRadius::same(2), tint);
            }
            CiteLook::Marks => {
                let font = page::font(self.style, &markdown::Look { bold: true, ..Default::default() });
                let font = egui::FontId::new(size * 3.4, font.family);
                ui.painter().text(rect.left_top() + vec2(size * 0.3, 0.0), Align2::LEFT_TOP, "“", font, tint);
            }
            CiteLook::Marker => {}
        }
        let first = page.lines.get(part.lines.start)?;
        let title = first.range.end > first.range.start + first.lead;
        let y = rect.top() + first.top - part.top + (first.bottom - first.top).min(size * self.style.spacing) * 0.5;
        if !title {
            // A box with no title is named by its kind, as Obsidian does.
            let mut shown = name.to_owned();
            if let Some(first) = shown.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            let (at, align) = match part.frame.align {
                Some(super::style::NoteAlign::Center) => (pos2(rect.center().x, y), Align2::CENTER_CENTER),
                Some(super::style::NoteAlign::Right) => (pos2(rect.right() - size * 0.9, y), Align2::RIGHT_CENTER),
                _ => (pos2(rect.left() + first.left, y), Align2::LEFT_CENTER),
            };
            ui.painter().text(at, align, shown, page::font(self.style, &markdown::Look { bold: true, ..Default::default() }), tint);
        }
        if self.printing.is_some() {
            return None;
        }
        if let Some(shut) = folded {
            let at = Rect::from_center_size(pos2(rect.right() - 16.0, y), vec2(22.0, 22.0));
            let label = if shut { tl!("Open the box") } else { tl!("Fold the box") };
            let response = ui.interact(at, editor_id().with(("fold", index)), over_text());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            fold_mark(ui, at.center(), !shut, if response.hovered() || response.has_focus() { inks.text } else { inks.faint });
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                return blocks::folded(self.text, index).map(Ask::Text);
            }
        }
        if part.cites && !part.live {
            let target = source.split('\n').next().and_then(super::cite::first_target)?;
            let response = ui.interact(rect, editor_id().with(("citation", index)), over_text());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, tl!("Go to the quoted words in the book")));
            if response.hovered() || response.has_focus() {
                ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, tint.gamma_multiply(0.6)), egui::StrokeKind::Inside);
                ui.painter().text(rect.right_bottom() - vec2(8.0, 6.0), Align2::RIGHT_BOTTOM, "↗", egui::FontId::proportional(size), tint);
            }
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if response.clicked() {
                return Some(Ask::Cite(target, super::cite::words(source)));
            }
        }
        None
    }

    /// What a block shows in place of its words.
    fn shown(&mut self, ui: &mut Ui, page: &Page, index: usize, source: &str, inks: Inks) -> Option<Ask> {
        let part = page.parts.get(index)?;
        let width = ui.max_rect().width();
        let folder = self.file.and_then(Path::parent);
        match &part.part.kind {
            Kind::Divider => {
                let rect = ui.allocate_exact_size(vec2(width, self.style.size), Sense::hover()).0;
                ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, inks.edge));
                None
            }
            Kind::PageBreak => {
                let rect = ui.allocate_exact_size(vec2(width, self.style.size), Sense::hover()).0;
                let font = egui::FontId::proportional(self.style.size * 0.75);
                let words = ui.painter().text(rect.center(), Align2::CENTER_CENTER, tl!("Page break"), font, inks.faint);
                let line = Stroke::new(1.0, inks.faint);
                for (from, to) in [(rect.left(), words.left() - 8.0), (words.right() + 8.0, rect.right())] {
                    ui.painter().extend(Shape::dashed_line(&[pos2(from, rect.center().y), pos2(to, rect.center().y)], line, 4.0, 4.0));
                }
                None
            }
            Kind::Formula => {
                let latex = blocks::inside(source);
                let size = self.style.size;
                let pen = super::equation::Pen { face: self.math_face(ui), words: self.style.face, size: size * 1.2, ink: inks.text };
                let label = format!("{}: {}", tl!("Equation"), craft_math::latex_text::latex_to_linear(&latex));
                let drawn = super::equation::laid(ui, &latex, pen, true, width);
                let (rect, response) = if let Some(drawn) = drawn {
                    let (rect, response) = ui.allocate_exact_size(vec2(width, drawn.height() + size * 0.8), self.over_formula());
                    // In the middle of the page unless the note says otherwise.
                    let align = part.frame.align.or(Some(super::style::NoteAlign::Center));
                    let left = rect.left() + super::frame::inset(align, drawn.width, width);
                    drawn.paint(ui.painter(), pos2(left, rect.top() + size * 0.4 + drawn.over), inks.text);
                    (rect, response)
                } else {
                    let hint = if latex.trim().is_empty() { tl!("An empty equation: write it in LaTeX") } else { latex.as_str() };
                    let galley = ui.fonts_mut(|f| f.layout(hint.to_owned(), egui::FontId::proportional(size), inks.faint, width));
                    let (rect, response) = ui.allocate_exact_size(vec2(width, galley.size().y + size * 0.6), self.over_formula());
                    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, inks.faint);
                    (rect, response)
                };
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                if self.reading || self.printing.is_some() || part.live {
                    return None;
                }
                if response.hovered() || response.has_focus() {
                    ui.painter().rect_filled(rect, CornerRadius::same(6), inks.hover.gamma_multiply(0.5));
                }
                // A press opens it, the caret at the end of what is written.
                response.on_hover_cursor(egui::CursorIcon::Text).clicked().then(|| {
                    let start = part.part.range.start;
                    let end = start + super::frame::bare(source).trim_end().trim_end_matches("$$").trim_end().len();
                    let caret = markdown::char_of(self.text, end.max(start + 2));
                    Ask::Edit(Edited { text: self.text.clone(), anchor: caret, caret })
                })
            }
            Kind::Table => self.table(ui, part, index, (source, page.apart.get(&index).map_or(&[], Vec::as_slice)), inks),
            Kind::Embed(Embed::Picture(target)) if !embeds::is_address(target) => {
                let file = embeds::file_of(target, folder)?;
                if let Some((_, pictures)) = &mut self.printing {
                    // The picture goes in as its file; here it takes its place, never taller than a page.
                    let [w, h] = super::panel::picture_size(&file).unwrap_or([1.0, 0.0]);
                    let tallest = (self.style.page[1] - self.style.page_margins[0] - self.style.page_margins[2]) / super::style::PRINT - 4.0;
                    let wide = part.frame.width.unwrap_or(w).min(width);
                    let scale = (wide / w).min(tallest / h.max(1.0));
                    let size = vec2(w, h) * scale;
                    let rect = ui.allocate_exact_size(vec2(width, size.y), Sense::hover()).0;
                    let at = rect.min + vec2(super::frame::inset(part.frame.align, size.x, width), 0.0);
                    pictures.push((Rect::from_min_size(at, size), file));
                } else {
                    let room = vec2(width, self.paper.map_or(f32::INFINITY, |p| p.tall() - 4.0));
                    let wide = part.frame.width.map(|w| w * self.scale);
                    self.state.shown = super::panel::picture(ui, &file, room, wide, part.frame.align);
                }
                None
            }
            Kind::Embed(embed) => {
                let (icon, name) = match embed {
                    Embed::Picture(t) => ("image", format!("{} {t}", tl!("Picture on the web:"))),
                    Embed::Video(t) => ("film", file_name(t)),
                    Embed::Audio(t) => ("film", file_name(t)),
                    Embed::YouTube(_) => ("film", tl!("YouTube video").to_owned()),
                    Embed::Web(t) => ("code-xml", t.clone()),
                    Embed::File(t) => ("file", file_name(t)),
                };
                if self.printing.is_some() {
                    let words = embeds::address_of(embed).unwrap_or(name);
                    let galley = ui.fonts_mut(|f| f.layout(words, egui::FontId::proportional(self.style.size), inks.link, width));
                    let rect = ui.allocate_exact_size(galley.size(), Sense::hover()).0;
                    ui.painter().galley(rect.min, galley, inks.link);
                    return None;
                }
                self.player(ui, (source, part.frame), (icon, &name), embeds::page_of(embed, folder), Some(embed), inks)
            }
            Kind::Code { live: true, .. } if self.printing.is_some() => {
                // What runs can't be printed: its place says so.
                ui.label(egui::RichText::new(tl!("Interactive HTML")).size(self.style.size).color(inks.faint));
                None
            }
            Kind::Code { live: true, .. } => {
                let key = editor_id().with(("online", source));
                let online = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
                let play = WebPage::Html { source: blocks::inside(source), online };
                self.player(ui, (source, part.frame), ("code-xml", tl!("Interactive HTML")), Some(play), None, inks)
            }
            _ => None,
        }
    }

    /// What an equation of its own senses: a press while the note is written.
    fn over_formula(&self) -> Sense {
        if self.reading || self.printing.is_some() { Sense::hover() } else { over_text() }
    }

    /// A card for something that plays: its name, a button that plays it here, and one for the person's own browser. While
    /// it plays, the room under the card is the player's.
    fn player(
        &mut self,
        ui: &mut Ui,
        (source, frame): (&str, super::frame::Frame),
        (icon, name): (&'static str, &str),
        plays: Option<WebPage>,
        embed: Option<&Embed>,
        inks: Inks,
    ) -> Option<Ask> {
        let mut ask = None;
        let room = ui.max_rect().width();
        let width = frame.width.map_or(room, |w| (w * self.scale).min(room));
        let at = Rect::from_min_size(ui.max_rect().min + vec2(super::frame::inset(frame.align, width, room), 0.0), vec2(width, f32::INFINITY));
        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt("player"));
        let high = frame.height.map(|h| h * self.scale);
        let playing = self.embeds.plays(source);
        let html = matches!(plays, Some(WebPage::Html { .. }));
        let card = egui::Frame::new().fill(inks.code_bg).corner_radius(CornerRadius::same(8)).inner_margin(8.0).show(&mut inner, |ui| {
            let top = ui.cursor().top();
            ui.set_width(width - 16.0);
            ui.horizontal_wrapped(|ui| {
                craft::ui::display::Icon::new(craft::ui::primitives::IconSpec::svg(IconId::new(icon))).show(ui);
                ui.add(egui::Label::new(egui::RichText::new(name).color(inks.text).size(13.0)).truncate());
            });
            ui.horizontal_wrapped(|ui| {
                if let Some(page) = plays.filter(|_| self.embeds.host.is_some()) {
                    let label = if playing { tl!("Stop") } else { tl!("Play here") };
                    let label = match (embed, playing) {
                        (_, false) if html => tl!("Open here"),
                        (Some(Embed::Web(_) | Embed::Picture(_)), false) => tl!("Show here"),
                        (Some(Embed::Web(_) | Embed::Picture(_)), true) => tl!("Hide"),
                        _ => label,
                    };
                    if Button::new(label.to_string()).id_salt("play").show(ui).clicks > 0 {
                        if playing {
                            self.embeds.stop();
                        } else {
                            self.embeds.play(source, page);
                        }
                    }
                }
                if let Some(address) = embed.and_then(embeds::address_of) {
                    if Button::new(tl!("Open in the browser").to_string()).id_salt("browser").show(ui).clicks > 0 {
                        ask = Some(Ask::Address(address));
                    }
                } else if let Some(Embed::Video(t) | Embed::Audio(t) | Embed::File(t)) = embed
                    && Button::new(tl!("Show in folder").to_string()).id_salt("folder").show(ui).clicks > 0
                {
                    ask = Some(Ask::File(t.clone()));
                }
                if html {
                    let key = editor_id().with(("online", source));
                    let mut online = ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false);
                    let check = craft::ui::choice::Checkbox::new(Bind::bound(&mut online)).label(tl!("Let it use the internet"));
                    if check.id_salt("online").show(ui).value().is_some() {
                        ui.data_mut(|d| d.insert_temp(key, online));
                        self.embeds.stop();
                    }
                }
            });
            if self.embeds.host.is_none() && (html || !matches!(embed, Some(Embed::File(_)))) {
                ui.label(egui::RichText::new(tl!("Playing inside the note needs the Windows or macOS app.")).color(inks.faint).size(12.0));
            }
            if playing {
                let sound = matches!(embed, Some(Embed::Audio(_)));
                let height = if sound {
                    64.0
                } else if html {
                    420.0
                } else {
                    (width - 16.0) * 9.0 / 16.0
                };
                // What it was made high is all of the card.
                let height = high.map_or(height, |high| (high - 8.0 - (ui.cursor().top() - top) - 8.0).max(60.0));
                // On a sheet, it stays whole.
                let height = height.min(self.paper.map_or(f32::INFINITY, |paper| (paper.tall() - 90.0).max(60.0)));
                let rect = ui.allocate_exact_size(vec2(width - 16.0, height), Sense::hover()).0;
                ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
                // A web view can't be cut at the panel's edge: it shows while it is whole inside it.
                if ui.clip_rect().contains_rect(rect) {
                    self.embeds.placed = Some(rect);
                }
            } else if let Some(high) = high {
                ui.add_space((high - 16.0 - (ui.cursor().top() - top)).max(0.0));
            }
        });
        let card = card.response.rect;
        ui.allocate_rect(Rect::from_min_size(ui.max_rect().min, vec2(room, card.height())), Sense::hover());
        self.state.shown = Some(card);
        ask
    }

    /// A table as a grid whose cells are typed in, with a row and a column more at its edges. `apart` is the room the sheets
    /// put over each row.
    fn table(&mut self, ui: &mut Ui, part: &PartAt, index: usize, (source, apart): (&str, &[f32]), inks: Inks) -> Option<Ask> {
        let mut table = blocks::Table::read(source);
        let columns = table.columns().max(1);
        let size = self.style.size;
        let edges = if self.reading { 0.0 } else { 16.0 };
        let room = (ui.max_rect().width() - edges).max(60.0);
        let math = self.math_face(ui);
        let words = |ui: &Ui, text: &str, header: bool, width: f32| {
            let text = if header && !text.is_empty() { format!("**{text}**") } else { text.to_owned() };
            let drawing = Drawing {
                style: self.style,
                inks,
                width,
                caret: None,
                heights: &self.state.heights,
                printing: false,
                scale: self.scale,
                math,
                open: &self.state.open,
                sizing: None,
            };
            page::cell(ui, &drawing, &text, width)
        };
        // One put in the middle or at the right is as wide as its words: across the whole page it has nowhere to go.
        let loose = !matches!(part.frame.align, None | Some(super::style::NoteAlign::Left));
        let widths = column_widths(&table, room, loose, |text, header| words(ui, text, header, f32::INFINITY).0.size().x);
        let total: f32 = widths.iter().sum();
        let origin = ui.max_rect().min + vec2(super::frame::inset(part.frame.align, total, room), 0.0);
        let mut done = None;
        let mut next: Option<(usize, usize)> = None;
        let mut edit_table = None;
        let mut aligned = None;
        let hits = self.search.as_ref().map(|search| search.cells(self.text, &part.part.range)).unwrap_or_default();
        let mut y = origin.y;
        let mut tops = Vec::with_capacity(table.rows.len());
        for (r, row) in table.rows.iter().enumerate() {
            let galleys: Vec<_> =
                widths.iter().enumerate().map(|(c, w)| words(ui, row.get(c).map_or("", String::as_str), r == 0, (w - 16.0).max(10.0))).collect();
            let height = galleys.iter().map(|(g, _)| g.size().y).fold(size * self.style.spacing, f32::max) + 8.0;
            let above = apart.get(r).copied().unwrap_or(0.0);
            if r == 0 && !table.rule.is_empty() && self.style.looks.table.background.is_none() {
                ui.painter().rect_filled(Rect::from_min_size(pos2(origin.x, y), vec2(total, height)), CornerRadius::ZERO, inks.code_bg);
            }
            tops.push(y - origin.y);
            let mut x = origin.x;
            for (c, (galley, maths)) in galleys.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(x, y + above), vec2(widths[c], height));
                x += widths[c];
                ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.0, inks.edge), egui::StrokeKind::Middle);
                let typing = self.state.cell.as_ref().is_some_and(|cell| (cell.part, cell.row, cell.column) == (index, r, c));
                let name =
                    crate::i18n::fmt(tl!("Cell, row {row}, column {column}"), &[("row", &(r + 1).to_string()), ("column", &(c + 1).to_string())]);
                if typing && let Some(cell) = self.state.cell.as_mut() {
                    let id = editor_id().with(("cell", index, r, c));
                    let had = ui.memory(|m| m.has_focus(id));
                    ui.data_mut(|d| d.insert_temp(cell_field(), id));
                    let fresh = if ui.is_enabled() { std::mem::take(&mut cell.fresh) } else { cell.fresh };
                    if fresh {
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                    // Read before the field does, which would leave it.
                    let (tab, back, enter) = if ui.is_enabled() {
                        ui.input_mut(|i| {
                            let back = i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
                            (i.consume_key(egui::Modifiers::NONE, egui::Key::Tab), back, i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                        })
                    } else {
                        (false, false, false)
                    };
                    let field = egui::TextEdit::singleline(&mut cell.typed)
                        .id(id)
                        .interactive(ui.is_enabled())
                        .font(page::font(self.style, &markdown::Look { bold: r == 0, ..Default::default() }))
                        .frame(egui::Frame::NONE)
                        .desired_width(rect.width() - 12.0)
                        .lock_focus(true);
                    let shown = ui.put(rect.shrink2(vec2(6.0, 2.0)), field);
                    keep_focus(ui, id, had);
                    ui.ctx().accesskit_node_builder(id, |node| node.set_label(name));
                    ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.5, inks.link), egui::StrokeKind::Inside);
                    if shown.changed() {
                        done = Some((r, c, cell.typed.clone()));
                    }
                    if back {
                        next = Some(if c > 0 { (r, c - 1) } else { (r.saturating_sub(1), if r > 0 { columns - 1 } else { 0 }) });
                    } else if tab {
                        next = Some(if c + 1 < columns { (r, c + 1) } else { (r + 1, 0) });
                    } else if enter {
                        next = Some((r + 1, c));
                    } else if !fresh && !shown.has_focus() && ui.is_enabled() {
                        self.state.cell = None;
                    }
                    continue;
                }
                for (_, now) in hits.iter().filter(|(at, _)| *at == (r, c)) {
                    super::find::tint(ui, rect.shrink(1.0), *now, inks);
                }
                cell_words(ui, rect.min + vec2(8.0, 4.0), galley, &maths, inks);
                if self.reading {
                    continue;
                }
                let response = ui.interact(rect, editor_id().with(("cell-of", index, r, c)), over_text());
                let shown = row.get(c).cloned().unwrap_or_default();
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Cell, true, format!("{name}: {shown}")));
                if response.has_focus() {
                    ui.painter().rect_stroke(rect, CornerRadius::ZERO, Stroke::new(1.5, inks.link), egui::StrokeKind::Inside);
                }
                if response.clicked() {
                    self.state.cell = Some(Cell { part: index, row: r, column: c, typed: shown, fresh: true });
                }
                let (to, what) = table_menu(ui, &response, part.frame.align);
                if let Some(to) = to {
                    aligned = super::frame::align(self.text, &BTreeSet::from([index]), to, room);
                }
                edit_table = what.map(|what| (what, r, c)).or(edit_table);
            }
            y += height;
        }
        self.state.rows.insert(index, tops);
        y += apart.last().copied().unwrap_or(0.0);
        let mut changed = false;
        if let Some((r, c, typed)) = done {
            table.set(r, c, &typed);
            changed = true;
        }
        if let Some((r, c)) = next {
            if r >= table.rows.len() {
                table.add_row(r);
                changed = true;
            }
            let typed = table.rows.get(r).and_then(|row| row.get(c)).cloned().unwrap_or_default();
            self.state.cell = Some(Cell { part: index, row: r, column: c, typed, fresh: true });
            ui.ctx().request_repaint();
        }
        if !self.reading {
            let grown = Rect::from_min_max(origin, pos2(origin.x + total, y));
            edit_table = more_of(ui, grown, index, inks).map(|what| (what, table.rows.len() - 1, columns - 1)).or(edit_table);
            y += 16.0;
        }
        if let Some((what, r, c)) = edit_table {
            match what {
                0 => table.add_row(r),
                1 => table.add_column(c),
                2 => table.remove_row(r),
                _ => table.remove_column(c),
            }
            self.state.cell = None;
            changed = true;
        }
        ui.allocate_rect(Rect::from_min_max(ui.max_rect().min, pos2(origin.x + total, y)), Sense::hover());
        if let Some(text) = aligned {
            return Some(Ask::Text(text));
        }
        changed.then(|| {
            let mut text = self.text.clone();
            text.replace_range(part.part.range.clone(), &table.write());
            Ask::Text(text)
        })
    }

    /// Notes whether the keys or the mouse were used last: the handles go with that one.
    fn follow(&mut self, ctx: &egui::Context) {
        use egui::Event;
        let has_keys = ctx.memory(|m| m.has_focus(editor_id()) || m.has_focus(pick::picked_id()));
        let (typed, pressed, mouse) = ctx.input(|i| {
            let typed = i
                .events
                .iter()
                .any(|e| matches!(e, Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_)) || matches!(e, Event::Key { pressed: true, .. }));
            (typed, i.pointer.any_pressed(), i.pointer.latest_pos())
        });
        let moved = pressed || (mouse.is_some() && mouse != self.state.mouse);
        self.state.mouse = mouse.or(self.state.mouse);
        if typed && has_keys {
            self.state.typing = true;
        } else if moved {
            self.state.typing = false;
        }
    }

    /// The block the keys act on: the first one chosen, or the caret's.
    fn block_of_keys(&self, ctx: &egui::Context, page: &Page) -> Option<usize> {
        if let Some(first) = self.state.picked.first() {
            return Some(*first);
        }
        let (_, caret) = selection(ctx).filter(|_| ctx.memory(|m| m.has_focus(editor_id())))?;
        let at = markdown::byte_of(self.text, caret);
        page.parts.iter().position(|p| (p.part.range.start..=p.part.range.end).contains(&at))
    }

    /// The handles beside the block being typed in, or the one under the mouse once that moves: "+" puts a block after it, the
    /// dots choose it with a click, drag it, and open its menu with a right-click.
    fn handles(&mut self, ui: &mut Ui, page: &Page, origin: egui::Pos2, width: f32, inks: Inks) -> Option<Ask> {
        let band = Rect::from_min_max(pos2(origin.x - GUTTER, origin.y), pos2(origin.x + width, origin.y + page.size().y + 4.0));
        let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|p| band.contains(*p) && ui.clip_rect().contains(*p));
        let over_page = pointer.filter(|p| ui.ctx().layer_id_at(*p).is_none_or(|l| l == ui.layer_id()));
        let of_keys = self.block_of_keys(ui.ctx(), page);
        self.press_for_menu(ui, page, over_page, origin);
        let index = self
            .state
            .drag
            .or(self.state.menu)
            .or_else(|| of_keys.filter(|_| self.state.typing))
            .or_else(|| over_page.and_then(|p| page.part_near(p.y - origin.y)))
            .or(of_keys)?;
        let part = page.parts.get(index)?;
        let line = page.lines.get(part.lines.start)?;
        let row = line.row().max(HANDLE);
        let y = origin.y + line.top + row.min(part.bottom - part.top) * 0.5;
        let slot = |n: f32| Rect::from_center_size(pos2(origin.x - GUTTER + 10.0 + n * HANDLE, y), vec2(HANDLE - 2.0, HANDLE + 2.0));
        let mut ask = None;
        if chip(ui, slot(0.0), editor_id().with("add-block"), tl!("Add a block below"), "+", inks).clicked() {
            let mut text = self.text.clone();
            let blank = part.part.kind == Kind::Blank;
            let at = part.part.range.end;
            text.insert_str(at, if blank { "/" } else { "\n/" });
            let caret = at + if blank { 1 } else { 2 };
            self.state.slash_shut = None;
            ask = Some(Ask::Edit(markdown::edited(text, caret, caret)));
        }
        let grip = ui.interact(slot(1.0), editor_id().with("grip"), Sense::click_and_drag());
        let label = tl!("Block: click to choose, drag to move, right-click for more");
        grip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let lit = grip.hovered() || grip.has_focus() || self.state.menu.is_some();
        if lit {
            ui.painter().rect_filled(grip.rect, CornerRadius::same(4), inks.hover);
        }
        grip_dots(ui, grip.rect, if lit { inks.text } else { inks.faint });
        if grip.drag_started() {
            self.state.drag = Some(index);
        }
        if grip.clicked() {
            let mut picked = BTreeSet::from([index]);
            if ui.input(|i| i.modifiers.shift || i.modifiers.command) {
                picked = &self.state.picked ^ &picked;
            }
            self.choose(ui, picked);
        }
        let grip = grip.on_hover_cursor(egui::CursorIcon::Grab);
        if let Some(from) = self.state.drag {
            if let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                let to = page.slot_near(at.y - origin.y);
                let line = page.parts.get(to).map_or(page.size().y, |p| p.top);
                ui.painter().hline(origin.x..=origin.x + width, origin.y + line, Stroke::new(2.0, inks.link));
                if let Some(moving) = page.parts.get(from) {
                    let rect = Rect::from_min_max(pos2(origin.x, origin.y + moving.top), pos2(origin.x + width, origin.y + moving.bottom));
                    ui.painter().rect_filled(rect, CornerRadius::same(4), inks.hover.gamma_multiply(0.6));
                }
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                if !ui.input(|i| i.pointer.any_down()) {
                    self.state.drag = None;
                    if self.state.picked.contains(&from) && self.state.picked.len() > 1 {
                        return blocks::moved_all(self.text, &self.state.picked, to).map(|(edit, now)| Ask::Blocks(edit, now)).or(ask);
                    }
                    return blocks::moved(self.text, from, to).map(Ask::Edit).or(ask);
                }
            } else {
                self.state.drag = None;
            }
        }
        self.block_menu(ui, &grip, page, index).or(ask)
    }

    /// A right-click on a block opens its menu there. The cells of a table have one of their own.
    fn press_for_menu(&mut self, ui: &Ui, page: &Page, over_page: Option<egui::Pos2>, origin: egui::Pos2) {
        let Some(at) = over_page.filter(|at| at.x >= origin.x - 4.0) else { return };
        let (down, up) = ui.input(|i| (i.pointer.button_pressed(egui::PointerButton::Secondary), i.pointer.secondary_clicked()));
        if down {
            self.state.pressed_on = page.part_at(at.y - origin.y);
        }
        if !up {
            return;
        }
        let on = self.state.pressed_on.take().or_else(|| page.part_at(at.y - origin.y));
        let Some((index, part)) = on.and_then(|n| Some((n, page.parts.get(n)?))) else { return };
        if part.part.kind != Kind::Table || part.live {
            (self.state.menu, self.state.menu_at) = (Some(index), Some(at));
        }
    }

    /// The menu of block `index`, hung from its handle, or from where it was asked for.
    fn block_menu(&mut self, ui: &mut Ui, grip: &Response, page: &Page, index: usize) -> Option<Ask> {
        let was = self.state.menu.is_some();
        let by_keys = grip.has_focus() && ui.input(|i| i.modifiers.shift && i.key_pressed(egui::Key::F10));
        if grip.secondary_clicked() || by_keys {
            self.state.menu_at = None;
        }
        let mut open = was || grip.secondary_clicked() || by_keys;
        let part = page.parts.get(index)?;
        let kind = &part.part.kind;
        let turns = blocks::can_turn(kind);
        let mut ask = None;
        let menu = Menu::new(tl!("Block").to_string()).opened_by(grip, Trigger::Context);
        let menu = match self.state.menu_at {
            Some(at) => menu.anchor(craft::ui::contract::overlay::Anchor::Point(at)),
            None => menu,
        };
        menu.open(Bind::bound(&mut open)).show(ui, |ui, _| {
            if let Some(aligned) = self.align_rows(ui, page, index) {
                ask = Some(aligned);
            }
            if let Some(sized) = self.size_rows(ui, page, index) {
                ask = Some(sized);
            }
            if matches!(kind, Kind::Code { live: false, .. })
                && MenuItem::new(tl!("Language of the code…")).icon(IconId::new("languages")).show(ui).ran
            {
                self.state.language = Some(super::language::LanguageCard::of(index));
            }
            if turns {
                Menu::submenu_row(ui, tl!("Turn into"), |ui, _| {
                    for block in TURNS {
                        if MenuItem::new(tl!(block.label())).icon(IconId::new(block.icon())).show(ui).ran {
                            ask = blocks::turned(self.text, index, block).map(Ask::Edit);
                        }
                    }
                });
            }
            if (part.cites || part.gap.is_some()) && MenuItem::new(tl!("Edit its text")).icon(IconId::new("pencil")).show(ui).ran {
                let caret = markdown::char_of(self.text, part.part.range.end);
                ask = Some(Ask::Edit(Edited { text: self.text.clone(), anchor: caret, caret }));
            }
            for (label, icon, what) in [
                (tl!("Duplicate"), "copy", 0),
                (tl!("Move up"), "chevrons-up", 1),
                (tl!("Move down"), "chevrons-down", 2),
                (tl!("Delete"), "trash", 3),
            ] {
                if MenuItem::new(label.to_string()).icon(IconId::new(icon)).show(ui).ran {
                    let picked = &self.state.picked;
                    if picked.contains(&index) && picked.len() > 1 {
                        ask = self.of_all(what);
                        continue;
                    }
                    ask = match what {
                        0 => blocks::duplicated(self.text, index),
                        1 => blocks::nudged(self.text, index, false),
                        2 => blocks::nudged(self.text, index, true),
                        _ => blocks::deleted(self.text, index),
                    }
                    .map(Ask::Edit);
                }
            }
        });
        if open && !was && !self.state.picked.contains(&index) {
            // What the menu acts on shows as chosen.
            self.state.pick(BTreeSet::from([index]), self.text);
        } else if was && !open && ask.is_none() && !self.state.picked.is_empty() {
            self.choose(ui, self.state.picked.clone());
        }
        self.state.menu = open.then_some(index);
        if !open {
            self.state.menu_at = None;
        }
        ask
    }

    /// The bar of formats over selected words.
    fn bar(&mut self, ui: &mut Ui, page: &Page, origin: egui::Pos2, inks: Inks) -> Option<Ask> {
        let ctx = ui.ctx().clone();
        let (anchor, caret) = selection(&ctx).filter(|(a, c)| a != c)?;
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let on_bar = self.state.bar.zip(pointer).is_some_and(|(bar, p)| bar.expand(6.0).contains(p));
        let focused = ctx.memory(|m| m.has_focus(editor_id()));
        if !(focused || on_bar) || (ctx.input(|i| i.pointer.any_down()) && !on_bar) {
            if !focused {
                self.state.bar = None;
            }
            return None;
        }
        let first = page.galley.pos_from_cursor(CCursor::new(anchor.min(caret))).translate(origin.to_vec2());
        let clip = ui.clip_rect();
        if !clip.intersects(first) {
            return None;
        }
        let height = self.state.bar.map_or(40.0, |b| b.height());
        let mut at = pos2(first.left() - 20.0, first.top() - height - 6.0);
        if at.y < clip.top() {
            let last = page.galley.pos_from_cursor(CCursor::new(anchor.max(caret))).translate(origin.to_vec2());
            at.y = last.bottom() + 6.0;
        }
        let mut wrap = None;
        let mut clear = false;
        let shown = egui::Area::new(egui::Id::unique("myapp.notes.format-bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .constrain_to(clip.expand2(vec2(200.0, 0.0)).intersect(ctx.content_rect()))
            .show(&ctx, |ui| {
                inks.sheet(ui).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (icon, label, format) in [
                            ("text_bold", tl!("Bold"), Wrap::Bold),
                            ("text_italic", tl!("Italic"), Wrap::Italic),
                            ("text_underline", tl!("Underline"), Wrap::Underline),
                            ("text_strikethrough", tl!("Strikethrough"), Wrap::Strike),
                            ("highlighter", tl!("Highlight"), Wrap::Highlight),
                            ("code-xml", tl!("Code"), Wrap::Code),
                            ("text_superscript", tl!("Inline equation"), Wrap::Math),
                            ("link", tl!("Link"), Wrap::Link),
                        ] {
                            if IconButton::new(IconId::new(icon)).label(label).show(ui).clicked() {
                                wrap = Some(format);
                            }
                        }
                        if IconButton::new(IconId::new("palette")).label(tl!("Colours")).show(ui).clicked() {
                            self.state.tints = !self.state.tints;
                        }
                    });
                    if self.state.tints {
                        match tint_rows(ui, inks) {
                            Some(Some(tint)) => wrap = Some(tint),
                            Some(None) => clear = true,
                            None => {}
                        }
                    }
                });
            });
        self.state.bar = Some(shown.response.rect);
        if clear {
            return Some(Ask::Edit(markdown::untinted(self.text, anchor, caret)));
        }
        wrap.map(|format| Ask::Edit(markdown::wrap(self.text, anchor, caret, format)))
    }

    /// A click on a link opens it: right away while reading, with Ctrl (Command on a Mac) held while writing.
    fn links(&mut self, ui: &Ui, page: &Page, origin: egui::Pos2, response: &Response, out: &mut Out) {
        if out.ask.is_some() || !response.contains_pointer() {
            return;
        }
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let go = self.reading || ui.input(|i| i.modifiers.command);
        if !go {
            return;
        }
        let local = at - origin;
        let cursor = page.galley.cursor_from_pos(local);
        let near = page.galley.pos_from_cursor(cursor);
        if (near.center().x - local.x).abs() > self.style.size || !(near.top()..=near.bottom()).contains(&local.y) {
            return;
        }
        let byte = markdown::byte_of(self.text, cursor.index.0);
        let Some(link) = markdown::link_under(self.text, byte) else { return };
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if !response.clicked() {
            return;
        }
        out.ask = Some(match link {
            markdown::LinkTo::Address(address) => match super::cite::target(&address) {
                Some(target) => Ask::Cite(target, String::new()),
                None if embeds::is_address(&address) || address.starts_with("mailto:") => Ask::Address(address),
                None => Ask::File(address),
            },
            markdown::LinkTo::Note(name) => Ask::File(name),
        });
    }

    /// Keeps the caret off the marks of a line, which don't show: it goes to the line's words, or, stepping left from them,
    /// to the end of the line above.
    fn snap(&mut self, ctx: &egui::Context, page: &Page) {
        let Some((anchor, caret)) = selection(ctx) else { return };
        let before = self.state.caret.replace(caret);
        if anchor != caret || before == Some(caret) {
            return;
        }
        ctx.request_repaint();
        let at = markdown::byte_of(self.text, caret);
        let Some(line) = page.line_at(at) else { return };
        // The address after a citation's source doesn't show either: the caret steps over it.
        let source = page.parts.iter().find(|p| p.cites && page.lines.get(p.lines.start).is_some_and(|l| l.range == line.range));
        if let Some(shown) = source.and_then(|_| self.text[line.range.clone()].find("](")).map(|end| line.range.start + end)
            && at > shown
            && at < line.range.end
        {
            let (shown, end) = (markdown::char_of(self.text, shown), markdown::char_of(self.text, line.range.end));
            let to = if before.is_some_and(|b| b >= end) { shown } else { end };
            self.move_caret(ctx, to);
            return;
        }
        let source = &self.text[line.range.clone()];
        let bare = page.parts.iter().any(|p| {
            let here = page.lines.get(p.lines.clone()).is_some_and(|lines| lines.iter().any(|l| l.range == line.range));
            here && matches!(p.part.kind, Kind::Code { .. } | Kind::Html | Kind::Properties)
        });
        if !bare && let Some(end) = markdown::aligned(source).map(|a| line.range.start + a.end).filter(|end| at > *end) {
            // Past the words of an aligned line is its tag's end: a step to the right goes on to the next line.
            let end = markdown::char_of(self.text, end);
            let next = page.lines.iter().find(|l| l.range.start > line.range.end).map(|l| markdown::char_of(self.text, l.range.start + l.lead));
            let to = next.filter(|_| before == Some(end) && caret == end + 1).unwrap_or(end);
            self.move_caret(ctx, to);
            return;
        }
        let words = line.range.start + line.lead;
        if at >= words {
            let tag = markdown::hidden_tags(source).into_iter().find(|t| t.contains(&(at - line.range.start)) && t.start < at - line.range.start);
            if let Some(tag) = tag.filter(|_| !bare) {
                let [from, to] = [tag.start, tag.end].map(|n| markdown::char_of(self.text, line.range.start + n));
                self.move_caret(ctx, if before.is_some_and(|b| b >= to) { from } else { to });
            }
            return;
        }
        let words_char = markdown::char_of(self.text, words);
        let left = before == Some(words_char) && self.state.left && line.range.start > 0;
        let to = if left { markdown::char_of(self.text, line.range.start - 1) } else { words_char };
        self.move_caret(ctx, to);
    }

    fn move_caret(&mut self, ctx: &egui::Context, to: usize) {
        self.state.caret = Some(to);
        let mut kept = TextEditState::load(ctx, editor_id()).unwrap_or_default();
        kept.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(to))));
        kept.store(ctx, editor_id());
    }
}

fn slash_pick() -> egui::Id {
    egui::Id::unique("myapp.notes.slash-pick")
}

fn file_name(target: &str) -> String {
    let path = markdown::decode_target(target);
    path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned()
}
