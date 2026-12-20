//! The Notes side panel: the open book's note, written as Markdown that shows its formatting while you type, with a
//! toolbar, a "/" menu of blocks, and a reading view that hides the marks.

use std::path::{Path, PathBuf};

use craft::behavior::IconId;
use craft::host::PickRequest;
use craft::theme::variant::Tone;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::{Shade, Text};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::notices::Notice;
use egui::text::{ByteIndex, CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::text_edit::TextEditState;
use egui::{Color32, FontFamily, FontId, Stroke, Ui};

use super::markdown::{self, Block, Look, Wrap};
use super::{MAX_PICTURE_BYTES, NotesStyle};
use crate::MyAppApp;

/// The highlight's colour (a marker's yellow) and the text colours the toolbar offers.
const HIGHLIGHT: Color32 = Color32::from_rgba_premultiplied(120, 105, 0, 90);
const TEXT_COLOURS: [([u8; 3], &str); 6] = [
    ([0xd1, 0x24, 0x2f], "Red"),
    ([0xc2, 0x5e, 0x00], "Orange"),
    ([0x1a, 0x7f, 0x37], "Green"),
    ([0x09, 0x69, 0xda], "Blue"),
    ([0x82, 0x50, 0xdf], "Purple"),
    ([0x6e, 0x77, 0x81], "Grey"),
];

/// The editor's egui id.
fn editor_id() -> egui::Id {
    egui::Id::unique("myapp.notes.editor")
}

/// The colours the note is drawn in, from the theme's.
#[derive(Clone, Copy)]
struct Inks {
    text: Color32,
    faint: Color32,
    accent: Color32,
    code_bg: Color32,
    popup: Color32,
    edge: Color32,
}

impl Inks {
    fn of(ui: &Ui) -> Self {
        let env = craft::ui::runtime::env::Env::of(ui);
        let c = &env.tokens.color;
        let ink = |[r, g, b, a]: [u8; 4]| Color32::from_rgba_unmultiplied(r, g, b, a);
        Self {
            text: ink(c.text.normal.0),
            faint: ink(c.text.muted.0),
            accent: ink(c.accent.solid.0),
            code_bg: ink(c.surface.canvas.0),
            popup: ink(c.surface.raised.0),
            edge: ink(c.line.control_edge.0),
        }
    }
}

/// The font of `look` at `style`'s size.
fn font(style: &NotesStyle, look: &Look) -> FontId {
    let scale = match look.heading {
        1 => 1.7,
        2 => 1.4,
        3 => 1.2,
        _ => 1.0,
    };
    let family = if look.code || style.mono {
        FontFamily::Monospace
    } else if look.bold || look.heading > 0 {
        FontFamily::Name(craft::ui::fonts::SEMIBOLD.into())
    } else {
        FontFamily::Proportional
    };
    FontId::new(style.size * scale, family)
}

/// The format of a stretch that looks like `look`.
fn format(style: &NotesStyle, inks: Inks, look: &Look) -> TextFormat {
    let font_id = font(style, look);
    let mut color = if look.mark && !look.bullet {
        inks.faint
    } else if look.bullet || look.link {
        inks.accent
    } else if look.done || look.quote {
        inks.faint.lerp_to_gamma(inks.text, 0.5)
    } else {
        inks.text
    };
    if let Some([r, g, b]) = look.color {
        color = Color32::from_rgb(r, g, b);
    }
    let line = Stroke::new(1.0, color);
    TextFormat {
        line_height: Some(style.size * style.spacing * if look.heading > 0 { 1.25 } else { 1.0 }),
        font_id,
        color,
        italics: look.italic,
        underline: if look.underline || look.link { line } else { Stroke::NONE },
        strikethrough: if look.strike { line } else { Stroke::NONE },
        background: if look.highlight {
            HIGHLIGHT
        } else if look.code {
            inks.code_bg
        } else {
            Color32::TRANSPARENT
        },
        ..Default::default()
    }
}

/// `text` laid out with its formatting, wrapped at `width`.
fn layout(text: &str, style: &NotesStyle, inks: Inks, width: f32, hide_marks: bool) -> LayoutJob {
    let mut job = LayoutJob { text: text.to_owned(), ..Default::default() };
    job.wrap.max_width = width;
    if text.len() > markdown::MAX_STYLED_BYTES {
        job.sections.push(egui::text::LayoutSection {
            leading_space: 0.0,
            byte_range: ByteIndex(0)..ByteIndex(text.len()),
            format: format(style, inks, &Look::default()),
        });
        return job;
    }
    if hide_marks {
        // The reading view leaves the marks out; a list's bullet or number stays.
        let mut shown = LayoutJob::default();
        shown.wrap.max_width = width;
        for span in markdown::spans(text).into_iter().filter(|span| !span.look.mark || span.look.bullet) {
            shown.append(&text[span.range.clone()], 0.0, format(style, inks, &span.look));
        }
        return shown;
    }
    for span in markdown::spans(text) {
        job.sections.push(egui::text::LayoutSection {
            leading_space: 0.0,
            byte_range: ByteIndex(span.range.start)..ByteIndex(span.range.end),
            format: format(style, inks, &span.look),
        });
    }
    job
}

/// What the panel asked for this pass, done once it has been drawn.
#[derive(Default)]
struct Asked {
    /// The note's new text and selection.
    edit: Option<markdown::Edited>,
    picture: bool,
    reading: Option<bool>,
    /// Export the note in this format (a save picker first).
    export: Option<super::export::Format>,
    citations: Option<bool>,
    /// A citation's page link was clicked: go to that page (0-based).
    page: Option<usize>,
    /// Show the note's file in the file manager.
    reveal: bool,
}

/// The selection of the editor as egui keeps it (anchor, caret, in chars).
fn selection(ctx: &egui::Context) -> Option<(usize, usize)> {
    let state = TextEditState::load(ctx, editor_id())?;
    let range = state.cursor.char_range()?;
    Some((range.secondary.index.0, range.primary.index.0))
}

/// Puts the editor's selection at `anchor`..`caret` and gives it the keys.
fn select(ctx: &egui::Context, anchor: usize, caret: usize) {
    let mut state = TextEditState::load(ctx, editor_id()).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(anchor), CCursor::new(caret))));
    state.store(ctx, editor_id());
    ctx.memory_mut(|m| m.request_focus(editor_id()));
}

/// The toolbar: headings, inline formats, lists and blocks, a link and a picture.
fn toolbar(ui: &mut Ui, text: &str, asked: &mut Asked) {
    let (anchor, caret) = selection(ui.ctx()).unwrap_or_else(|| {
        let end = text.chars().count();
        (end, end)
    });
    ui.horizontal_wrapped(|ui| {
        let mut line = |ui: &mut Ui, label: &'static str, painted: &'static str, block: Block| {
            if Button::new(tl!(label).to_string()).painted(painted.to_string()).id_salt(block.id()).show(ui).clicks > 0 {
                asked.edit = Some(markdown::toggle_line(text, caret, block));
            }
        };
        line(ui, "Heading 1", "H1", Block::Heading1);
        line(ui, "Heading 2", "H2", Block::Heading2);
        line(ui, "Heading 3", "H3", Block::Heading3);
        ui.separator();
        let mut inline = |ui: &mut Ui, icon: IconId, label: &'static str, wrap: Wrap| {
            if IconButton::new(icon).label(tl!(label)).show(ui).clicked() {
                asked.edit = Some(markdown::wrap(text, anchor, caret, wrap));
            }
        };
        inline(ui, IconId::new("text_bold"), "Bold", Wrap::Bold);
        inline(ui, IconId::new("text_italic"), "Italic", Wrap::Italic);
        inline(ui, IconId::new("text_underline"), "Underline", Wrap::Underline);
        inline(ui, IconId::new("text_strikethrough"), "Strikethrough", Wrap::Strike);
        inline(ui, IconId::new("highlighter"), "Highlight", Wrap::Highlight);
        inline(ui, IconId::new("code-xml"), "Code", Wrap::Code);
        inline(ui, IconId::new("link"), "Link", Wrap::Link);
        let palette_id = egui::Id::unique("myapp.notes.colours");
        let open = ui.ctx().data(|d| d.get_temp::<bool>(palette_id)).unwrap_or(false);
        if IconButton::new(IconId::new("palette")).label(tl!("Text colour")).show(ui).clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(palette_id, !open));
        }
        if open {
            for (rgb, name) in TEXT_COLOURS {
                if Button::new(tl!(name).to_string()).id_salt(name).show(ui).clicks > 0 {
                    asked.edit = Some(markdown::wrap(text, anchor, caret, Wrap::Color(rgb)));
                    ui.ctx().data_mut(|d| d.insert_temp(palette_id, false));
                }
            }
        }
        ui.separator();
        let mut block = |ui: &mut Ui, icon: IconId, label: &'static str, block: Block| {
            if IconButton::new(icon).label(tl!(label)).show(ui).clicked() {
                asked.edit = Some(if matches!(block, Block::Bullets | Block::Numbers | Block::Tasks | Block::Quote) {
                    markdown::toggle_line(text, caret, block)
                } else {
                    markdown::insert_block(text, caret, None, block)
                });
            }
        };
        block(ui, IconId::new("list"), "Bulleted list", Block::Bullets);
        block(ui, IconId::new("list_numbered"), "Numbered list", Block::Numbers);
        block(ui, IconId::new("list-checks"), "To-do list", Block::Tasks);
        block(ui, IconId::new("message-square-quote"), "Quote", Block::Quote);
        block(ui, IconId::new("info"), "Callout box", Block::Callout);
        block(ui, IconId::new("square-terminal"), "Code block", Block::Code);
        block(ui, IconId::new("rows-3"), "Table", Block::Table);
        block(ui, IconId::new("minus"), "Divider", Block::Divider);
        if IconButton::new(IconId::new("image-plus")).label(tl!("Insert picture…")).show(ui).clicked() {
            asked.picture = true;
        }
    });
}

/// Keys the editor reads before egui's text edit: Ctrl/⌘+B, I, U and K, Enter continuing a list, and Enter or Escape in
/// the "/" menu.
fn keys(ctx: &egui::Context, text: &str, menu: Option<&(std::ops::Range<usize>, Vec<Block>)>) -> Option<markdown::Edited> {
    if !ctx.memory(|m| m.has_focus(editor_id())) {
        return None;
    }
    let (anchor, caret) = selection(ctx)?;
    let command = egui::Modifiers::COMMAND;
    for (key, wrap) in [(egui::Key::B, Wrap::Bold), (egui::Key::I, Wrap::Italic), (egui::Key::U, Wrap::Underline), (egui::Key::K, Wrap::Link)] {
        if ctx.input_mut(|i| i.consume_key(command, key)) {
            return Some(markdown::wrap(text, anchor, caret, wrap));
        }
    }
    if let Some((range, blocks)) = menu {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            // The "/" stays as typed; the menu closes until the next one.
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("myapp.notes.menu-shut"), range.start));
            return None;
        }
        if let Some(first) = blocks.first()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
        {
            return Some(markdown::insert_block(text, caret, Some(range.clone()), *first));
        }
    }
    if anchor == caret
        && ctx.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.is_none())
        && let Some(edit) = markdown::continue_list(text, caret)
    {
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        return Some(edit);
    }
    None
}

/// The "/" menu's blocks for the caret, unless Escape shut it for this "/".
fn menu_for(ctx: &egui::Context, text: &str) -> Option<(std::ops::Range<usize>, Vec<Block>)> {
    if !ctx.memory(|m| m.has_focus(editor_id())) {
        return None;
    }
    let (anchor, caret) = selection(ctx)?;
    if anchor != caret {
        return None;
    }
    let (range, query) = markdown::slash_query(text, caret)?;
    if ctx.data(|d| d.get_temp::<usize>(egui::Id::unique("myapp.notes.menu-shut"))) == Some(range.start) {
        return None;
    }
    let blocks = markdown::matching_blocks(&query, |b| tl!(b.label()).to_string());
    (!blocks.is_empty()).then_some((range, blocks))
}

/// The editor: the note's Markdown with its formatting, wrapped at the style's width.
fn editor(
    ui: &mut Ui,
    text: &mut String,
    style: &NotesStyle,
    menu: Option<&(std::ops::Range<usize>, Vec<Block>)>,
) -> (bool, Option<markdown::Edited>) {
    let inks = Inks::of(ui);
    let width = ui.available_width().min(style.width);
    let mut layouter =
        |ui: &Ui, buf: &dyn egui::TextBuffer, wrap: f32| ui.fonts_mut(|f| f.layout_job(layout(buf.as_str(), style, inks, wrap, false)));
    let had_focus = ui.ctx().memory(|m| m.has_focus(editor_id()));
    let out = egui::TextEdit::multiline(text)
        .id(editor_id())
        .hint_text(tl!("Write your notes here. Type / for headings, lists, tables and more."))
        .desired_width(width)
        .desired_rows(16)
        // The note sits on the panel itself, in the theme's colours.
        .frame(egui::Frame::NONE)
        .lock_focus(true)
        .layouter(&mut layouter)
        .show(ui);
    // A pass that only measures the panel shows it disabled, and egui drops the focus of a disabled widget: the editor
    // keeps the focus it had, as the framework's own text fields do.
    if had_focus && !ui.is_enabled() {
        let layer = ui.layer_id();
        ui.ctx().memory_mut(|m| {
            m.interested_in_focus(editor_id(), layer);
            m.request_focus(editor_id());
        });
    }
    // Named "Note" for screen readers; the hint is only shown while the note is empty.
    ui.ctx().accesskit_node_builder(out.response.id, |node| node.set_label(tl!("Note")));
    let mut picked = None;
    if let Some((range, blocks)) = menu
        && let Some(cursor) = out.cursor_range
    {
        let at = out.galley.pos_from_cursor(cursor.primary).translate(out.galley_pos.to_vec2());
        egui::Area::new(egui::Id::unique("myapp.notes.slash-menu")).order(egui::Order::Foreground).fixed_pos(at.left_bottom()).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).fill(inks.popup).stroke(Stroke::new(1.0, inks.edge)).show(ui, |ui| {
                ui.set_min_width(180.0);
                for block in blocks {
                    // Plain egui buttons: the popup is an egui area of its own, outside the panel's framework body.
                    let row = egui::Button::new(egui::RichText::new(tl!(block.label())).color(inks.text)).frame(false);
                    if ui.add_sized([ui.available_width(), 0.0], row).clicked() {
                        picked = Some(markdown::insert_block(text, range.end, Some(range.clone()), *block));
                    }
                }
            });
        });
    }
    (out.response.changed(), picked)
}

/// The reading view: the note's formatting with its marks hidden; a task's box checks it, a picture shows.
/// The note shown without its marks: ticking a to-do gives the new text, clicking a citation's page link its page.
fn reading(ui: &mut Ui, text: &str, style: &NotesStyle, folder: Option<&Path>) -> (Option<String>, Option<usize>) {
    let mut page = None;
    let inks = Inks::of(ui);
    let width = ui.available_width().min(style.width);
    let mut toggled = None;
    let kinds = markdown::lines(text);
    let all: Vec<&str> = text.split('\n').collect();
    for (index, (line, kind)) in all.iter().copied().zip(&kinds).enumerate() {
        match kind {
            markdown::Line::Fence => continue,
            markdown::Line::TableRow => {
                // A table shows once, at its first row, as a grid; its `| --- |` row only marks the header.
                if index == 0 || !matches!(kinds.get(index - 1), Some(markdown::Line::TableRow)) {
                    let rows = all[index..].iter().zip(&kinds[index..]).take_while(|(_, k)| matches!(k, markdown::Line::TableRow)).map(|(l, _)| *l);
                    table(ui, rows, style, inks, index);
                }
                continue;
            }
            markdown::Line::Rule => {
                ui.separator();
                continue;
            }
            markdown::Line::Task { done, indent } => {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(*indent as f32 * style.size * 0.4);
                    let mut on = *done;
                    let rest = line.trim_start().get(6..).unwrap_or("");
                    if Checkbox::new(Bind::bound(&mut on)).label(rest.to_owned()).id_salt(("note-task", index)).show(ui).value().is_some() {
                        toggled = markdown::toggle_task(text, index);
                    }
                });
                continue;
            }
            _ => {}
        }
        if let Some(target) = markdown::pictures(line).first()
            && let Some(file) = folder.map(|f| f.join(markdown::decode_target(target)))
        {
            picture(ui, &file, width);
            continue;
        }
        // A callout's `[!NOTE]` tag only names its kind.
        let shown = if matches!(kind, markdown::Line::Callout) { callout_text(line) } else { line.to_owned() };
        let job = layout(&shown, style, inks, width, true);
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        // A line with a citation's page link goes to that page when clicked.
        let linked = super::export::linked_page(line);
        let sense = if linked.is_some() { egui::Sense::click() } else { egui::Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, galley.size().y.max(style.size * 0.6)), sense);
        if let Some(target) = linked {
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, tl!("Go to the quoted page")));
            if response.clicked() {
                page = Some(target);
            }
        }
        if matches!(kind, markdown::Line::Quote | markdown::Line::Callout) {
            ui.painter().line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(3.0, inks.accent));
        }
        if matches!(kind, markdown::Line::Code) {
            ui.painter().rect_filled(rect, 0.0, inks.code_bg);
        }
        ui.painter().galley(rect.left_top(), galley, inks.text);
    }
    (toggled, page)
}

/// A callout line without its `[!KIND]` tag: `> [!NOTE] Text` reads `> Text`.
fn callout_text(line: &str) -> String {
    match (line.find("[!"), line.find(']')) {
        (Some(open), Some(close)) if close > open => format!("{}{}", &line[..open], line[close + 1..].trim_start()),
        _ => line.to_owned(),
    }
}

/// The cells of a table row: `| a | b |` gives `a` and `b`.
fn cells(row: &str) -> Vec<&str> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = row.strip_suffix('|').unwrap_or(row);
    row.split('|').map(str::trim).collect()
}

/// A table's rows as a grid; the row of dashes under the header is left out and the header is bold.
fn table<'a>(ui: &mut Ui, rows: impl Iterator<Item = &'a str>, style: &NotesStyle, inks: Inks, first: usize) {
    let rows: Vec<Vec<&str>> = rows.map(cells).collect();
    let rule = |row: &Vec<&str>| row.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')));
    let header = rows.get(1).is_some_and(rule);
    egui::Grid::new(egui::Id::unique(("myapp.notes.table", first))).striped(true).spacing(egui::vec2(style.size, style.size * 0.4)).show(ui, |ui| {
        for (at, row) in rows.iter().enumerate().filter(|(_, row)| !rule(row)) {
            for cell in row {
                let text = if header && at == 0 { format!("**{cell}**") } else { (*cell).to_owned() };
                let galley = ui.fonts_mut(|f| f.layout_job(layout(&text, style, inks, f32::INFINITY, true)));
                let rect = ui.allocate_exact_size(galley.size(), egui::Sense::hover()).0;
                ui.painter().galley(rect.left_top(), galley, inks.text);
            }
            ui.end_row();
        }
    });
}

/// A picture of the note, `file`, at most `width` wide; a picture that can't be read says so.
fn picture(ui: &mut Ui, file: &Path, width: f32) {
    let id = egui::Id::unique(("myapp.notes.picture", file));
    let texture: Option<Option<egui::TextureHandle>> = ui.data(|d| d.get_temp(id));
    let texture = texture.unwrap_or_else(|| {
        let loaded = std::fs::read(file)
            .ok()
            .filter(|b| b.len() as u64 <= MAX_PICTURE_BYTES)
            .and_then(|bytes| craft_image_codecs::decode(&bytes).ok())
            .and_then(|image| {
                let size = [usize::try_from(image.width()).ok()?, usize::try_from(image.height()).ok()?];
                (size[0] > 0 && size[1] > 0 && size[0] <= 8192 && size[1] <= 8192).then(|| {
                    ui.ctx().load_texture(
                        id.value().to_string(),
                        egui::ColorImage::from_rgba_unmultiplied(size, &image.to_rgba8()),
                        Default::default(),
                    )
                })
            });
        ui.data_mut(|d| d.insert_temp(id, loaded.clone()));
        loaded
    });
    match texture {
        Some(texture) => {
            let size = texture.size_vec2();
            let scale = (width / size.x).min(1.0);
            ui.add(egui::Image::new((texture.id(), size * scale)));
        }
        None => {
            Text::new(crate::i18n::fmt(
                tl!("The picture {name} can't be shown."),
                &[("name", &file.file_name().unwrap_or_default().to_string_lossy())],
            ))
            .shade(Shade::Faint)
            .show(ui);
        }
    }
}

/// Copies picture `from` into the note's pictures folder (beside the note) and returns its Markdown.
fn copy_picture(note: &Path, from: &Path) -> Result<String, String> {
    let size = std::fs::metadata(from).map_err(|e| e.to_string())?.len();
    if size > MAX_PICTURE_BYTES {
        return Err(tl!("That picture is too large for a note.").to_owned());
    }
    let stem = note.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let folder_name = format!("{stem} files");
    let folder = note.with_file_name(&folder_name);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut target = folder.join(&name);
    let mut n = 2;
    while target.exists() {
        let p = Path::new(&name);
        let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        target = folder.join(format!("{} {n}{ext}", p.file_stem().unwrap_or_default().to_string_lossy()));
        n += 1;
    }
    std::fs::copy(from, &target).map_err(|e| e.to_string())?;
    let file = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let encode = |s: &str| s.replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29");
    Ok(format!("![{}]({}/{})", Path::new(&file).file_stem().unwrap_or_default().to_string_lossy(), encode(&folder_name), encode(&file)))
}

impl MyAppApp {
    /// "Insert picture…": a picture copied beside the note and put at the caret.
    /// Asks where to write the open note as `format`, then writes it there.
    fn pick_note_export(&mut self, format: super::export::Format) {
        let ext = format.extension();
        let stem = self
            .notes
            .open
            .as_ref()
            .and_then(|o| o.file.as_deref())
            .and_then(Path::file_stem)
            .map_or_else(|| "Note".to_owned(), |s| s.to_string_lossy().into_owned());
        let request =
            PickRequest::save("note-export").file_name(format!("{stem}.{ext}")).suggested_extension(ext).filter(tl!(format.label()), &[ext]);
        self.pick_first(request, None, move |app, _, path| match app.export_note(&path, format) {
            Ok(()) => app.notify(crate::i18n::fmt(tl!("The note was exported to {file}."), &[("file", &path.to_string_lossy())])),
            Err(problem) => app.notify(problem),
        });
    }

    fn insert_picture(&mut self, caret: usize) {
        let request = PickRequest::open("note-picture")
            .title(tl!("Insert a picture").to_string())
            .filter(tl!("Pictures"), &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff"]);
        self.pick_first(request, None, move |app, ctx, from| {
            let Some(note) = app.notes.open.as_ref().and_then(|o| o.file.clone()) else { return };
            match copy_picture(&note, &from) {
                Ok(md) => {
                    if let Some(open) = app.notes.open.as_mut() {
                        let at = markdown::byte_of(&open.text, caret.min(open.text.chars().count()));
                        let piece = if at == 0 || open.text[..at].ends_with('\n') { format!("{md}\n") } else { format!("\n{md}\n") };
                        open.text.insert_str(at, &piece);
                    }
                    app.note_changed(ctx.input(|i| i.time));
                }
                Err(problem) => app.notify(problem),
            }
        });
    }
}

/// The Notes panel's body for the active book.
pub(crate) fn show(app: &mut MyAppApp, ui: &mut Ui) {
    let now = ui.input(|i| i.time);
    app.notes_tick(now);
    let Some(open) = app.notes.open.as_ref() else {
        let _ = Notice::new(Tone::Neutral, tl!("Open a document to write notes about it.").to_string()).show(ui);
        return;
    };
    if let Some(problem) = open.problem.clone() {
        let _ = Notice::new(Tone::Warn, problem).show(ui);
    }
    if !open.ready() {
        if open.problem.is_none() {
            Text::new(tl!("Opening the note…")).shade(Shade::Faint).show(ui);
        }
        return;
    }
    let mut asked = Asked::default();
    let reading_now = app.notes.reading;
    ui.horizontal(|ui| {
        if Button::new(tl!("Edit").to_string()).id_salt("notes-edit").selected(!reading_now).show(ui).clicks > 0 {
            asked.reading = Some(false);
        }
        if Button::new(tl!("Read").to_string()).id_salt("notes-read").selected(reading_now).show(ui).clicks > 0 {
            asked.reading = Some(true);
        }
        let status = if open.unsaved() { tl!("Saving…") } else { tl!("Saved") };
        Text::new(status).shade(Shade::Faint).show(ui);
        let export = IconButton::new(IconId::new("file-down")).label(tl!("Export note")).popup(PopupKind::Menu).show(ui);
        Menu::new(tl!("Export note")).opened_by(&export.response, Trigger::Press).show(ui, |ui, _| {
            for format in super::export::Format::ALL {
                if MenuItem::new(tl!(format.label())).show(ui).ran {
                    asked.export = Some(format);
                }
            }
        });
        let mut citations = app.notes.export_citations;
        if Checkbox::new(Bind::bound(&mut citations)).label(tl!("Quotes in export")).id_salt("notes-citations").show(ui).value().is_some() {
            asked.citations = Some(citations);
        }
    });
    // Where the note is kept, so the person sees it belongs to this book and can find the file.
    if let Some(file) = open.file.as_deref() {
        let name = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        ui.horizontal_wrapped(|ui| {
            if file.exists() {
                let shown = crate::i18n::fmt(tl!("Note file: {name}"), &[("name", &name)]);
                Text::new(shown).shade(Shade::Faint).tooltip(file.to_string_lossy().into_owned()).show(ui);
                if IconButton::new(IconId::new("folder")).label(tl!("Show the note file in its folder")).show(ui).clicked() {
                    asked.reveal = true;
                }
            } else {
                let shown = crate::i18n::fmt(tl!("{name} is created when you write the first words."), &[("name", &name)]);
                Text::new(shown).shade(Shade::Faint).tooltip(file.to_string_lossy().into_owned()).show(ui);
            }
        });
    }
    let style = app.notes.style;
    let folder: Option<PathBuf> = open.file.as_ref().and_then(|f| f.parent().map(Path::to_path_buf));
    if !reading_now {
        toolbar(ui, &open.text, &mut asked);
    }
    ui.separator();
    let ctx = ui.ctx().clone();
    egui::ScrollArea::vertical().id_salt("notes-scroll").auto_shrink([false, false]).show(ui, |ui| {
        let Some(open) = app.notes.open.as_mut() else { return };
        if reading_now {
            let (toggled, page) = reading(ui, &open.text, &style, folder.as_deref());
            if let Some(text) = toggled {
                asked.edit = Some(markdown::Edited { text, anchor: 0, caret: 0 });
            }
            asked.page = page;
            return;
        }
        let mut menu = menu_for(&ctx, &open.text);
        if let Some(edit) = keys(&ctx, &open.text, menu.as_ref()) {
            // Applied before the editor shows, so it keeps its focus (a widget missing for a frame loses it).
            open.text.clone_from(&edit.text);
            select(&ctx, edit.anchor, edit.caret);
            menu = menu_for(&ctx, &open.text);
            asked.edit = Some(edit);
        }
        let (changed, picked) = editor(ui, &mut open.text, &style, menu.as_ref());
        if let Some(edit) = picked {
            asked.edit = Some(edit);
        } else if changed {
            open.changed_at = Some(now);
        }
    });
    if let Some(reading) = asked.reading {
        app.notes.reading = reading;
    }
    if let Some(edit) = asked.edit {
        if let Some(open) = app.notes.open.as_mut() {
            open.text = edit.text;
        }
        app.note_changed(now);
        if !app.notes.reading {
            select(&ctx, edit.anchor, edit.caret);
        }
    }
    if let Some(citations) = asked.citations {
        app.notes.export_citations = citations;
    }
    if let Some(page) = asked.page
        && let Some(index) = app.active
        && let Some(view) = app.views.get_mut(index)
    {
        view.go_to_page(page);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if asked.reveal
        && let Some(file) = app.notes.open.as_ref().and_then(|o| o.file.clone())
    {
        crate::menus::tab_context::reveal_on_jobs(app, file);
    }
    if let Some(format) = asked.export {
        app.pick_note_export(format);
    }
    if asked.picture {
        let caret = selection(&ctx).map_or(usize::MAX, |(_, c)| c);
        app.insert_picture(caret);
    }
}
