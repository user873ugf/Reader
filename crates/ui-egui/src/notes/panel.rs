//! The Notes side panel: the open book's note, written as Markdown that shows its formatting while you type, with a
//! toolbar, a "/" menu of blocks, and a reading view.

use std::path::Path;

use craft::behavior::IconId;
use craft::host::PickRequest;
use craft::theme::variant::Tone;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::{Shade, Text};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::notices::Notice;
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Color32, Rect, Stroke, Ui, vec2};

use super::editor::{Ask, Editor};
use super::markdown::{self, Block, Edited, Look, Wrap};
use super::sheets::Paper;
use super::style::{NoteAlign, NotePart, NoteTemplate, PRINT};
use super::{MAX_PICTURE_BYTES, NotesStyle};
use crate::MyAppApp;

/// The sizes the toolbar offers for words, points of the screen.
const SIZES: [u16; 15] = [10, 11, 12, 13, 14, 15, 16, 18, 20, 24, 28, 32, 40, 48, 64];

/// The largest video a note's "Video" block copies.
const MAX_VIDEO_BYTES: u64 = 2 << 30;

/// The editor's egui id.
pub(super) fn editor_id() -> egui::Id {
    egui::Id::unique("myapp.notes.editor")
}

/// Whether `focused` is the note: its words, its title, or blocks chosen in its margin.
pub(super) fn has_keys(focused: egui::Id) -> bool {
    [editor_id(), title_id(), super::pick::picked_id()].contains(&focused)
}

/// The colours the note is drawn in, from the theme's.
#[derive(Clone, Copy, Hash)]
pub(super) struct Inks {
    pub text: Color32,
    pub faint: Color32,
    pub link: Color32,
    /// The words of a quote and a citation.
    pub quote: Color32,
    pub cite: super::cite_look::Tone,
    pub code_bg: Color32,
    /// What is under the note.
    pub paper: Color32,
    pub hover: Color32,
    pub popup: Color32,
    pub edge: Color32,
}

/// `ink`, or black or white where it can't be read on `ground`.
fn readable(ink: Color32, ground: Color32) -> Color32 {
    let sure = if ground.intensity() > 0.45 { Color32::from_gray(0x16) } else { Color32::from_gray(0xf0) };
    super::cite_look::legible(ink, sure, ground)
}

impl Inks {
    /// The colours of a note about a book whose pages show in the colours `page`.
    pub fn of(ui: &Ui, style: &NotesStyle, page: Option<super::cite_look::PageInks>) -> Self {
        let env = craft::ui::runtime::env::Env::of(ui);
        let c = &env.tokens.color;
        let ink = |[r, g, b, a]: [u8; 4]| Color32::from_rgba_unmultiplied(r, g, b, a);
        let own = [c.text.normal.0, c.text.muted.0, c.accent.solid.0, c.surface.canvas.0].map(ink);
        let made = Self::made(style, own, page);
        // What floats over a page in colours of its own wears them too.
        if style.sheet.is_some() || style.ink.is_some() { made } else { Self { popup: ink(c.surface.raised.0), ..made } }
    }

    /// The colours of a note on paper: dark on white where the style says so or has none of its own.
    pub fn for_print(style: &NotesStyle, page: Option<super::cite_look::PageInks>) -> Self {
        let own = [Color32::from_gray(0x1c), Color32::from_gray(0x6a), Color32::from_rgb(0x2f, 0x5c, 0x84), Color32::WHITE];
        let mut style = *style;
        if style.white_paper {
            (style.ink, style.link, style.sheet) = (None, None, None);
        }
        Self::made(&style, own, page)
    }

    /// The colours of `style`, with those of the theme (words, faint words, links, paper) where it has none.
    fn made(style: &NotesStyle, [text, faint, link, paper]: [Color32; 4], page: Option<super::cite_look::PageInks>) -> Self {
        let solid = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        let ground = style.sheet.map_or(paper, solid);
        let text = style.ink.map_or_else(|| readable(text, ground), solid);
        let faint = if style.sheet.is_some() || style.ink.is_some() { ground.lerp_to_gamma(text, 0.6) } else { faint };
        let link = style.link.map_or_else(|| if style.sheet.is_some() { readable(link, ground) } else { link }, solid);
        // On a dark ground the words are light.
        let dark = text.intensity() > 0.5;
        let quote = match style.quote {
            Some(quote) => solid(quote),
            None if dark => Color32::from_rgb(0x9c, 0xbf, 0xdd),
            None => Color32::from_rgb(0x2f, 0x5c, 0x84),
        };
        Self {
            text,
            faint,
            link,
            quote,
            cite: super::cite_look::Tone::of(style, [text, faint, ground], link, quote, page),
            code_bg: text.gamma_multiply(0.07),
            paper: ground,
            hover: text.gamma_multiply(0.10),
            popup: ground,
            edge: text.gamma_multiply(0.16),
        }
    }

    /// The colour around the page.
    pub fn around(self, style: &NotesStyle) -> Color32 {
        match style.around {
            super::style::Around::Same => self.paper,
            super::style::Around::Slight => {
                self.paper.lerp_to_gamma(if self.paper.intensity() > 0.25 { Color32::BLACK } else { Color32::WHITE }, 0.06)
            }
            super::style::Around::Own => {
                let [r, g, b] = style.around_color;
                Color32::from_rgb(r, g, b)
            }
        }
    }

    /// The frame of a sheet that floats over the note.
    pub fn sheet(self, ui: &Ui) -> egui::Frame {
        egui::Frame::popup(ui.style())
            .fill(self.popup)
            .stroke(Stroke::new(1.0, self.edge))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(6.0)
    }
}

/// A few lines of a note in `style`, for the settings: a heading, a paragraph and a citation.
pub(crate) fn sample(ui: &mut Ui, style: &NotesStyle, page: Option<super::cite_look::PageInks>) {
    let mut text = format!(
        "## {}\n{}\n\n> [!quote] [{}](book.pdf#page=1)\n> *“{}”*",
        tl!("A chapter's notes"),
        tl!("An ordinary line with **bold**, *italic* and ==marked== words."),
        tl!("The book, p. 1"),
        tl!("What the book says, in its own words.")
    );
    let (mut state, mut embeds) = (super::editor::State::default(), super::embeds::Embeds::default());
    let inks = Inks::of(ui, style, page);
    // A page of settings has no bottom, and the editor fills the height it is given.
    let size = egui::vec2(ui.available_width(), style.size * style.spacing * 8.0 + 40.0);
    ui.allocate_ui(size, |ui| {
        egui::Frame::new().fill(inks.paper).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            Editor {
                text: &mut text,
                style,
                file: None,
                reading: true,
                page,
                state: &mut state,
                embeds: &mut embeds,
                chosen: None,
                search: None,
                scale: 1.0,
                paper: None,
                printing: None,
            }
            .show(ui);
        });
    });
}

/// What the panel asked for this pass, done once it has been drawn.
#[derive(Default)]
struct Asked {
    /// The note's new text and selection.
    edit: Option<Edited>,
    note: Option<Ask>,
    /// The note is read, or written.
    reading: Option<bool>,
    /// Put this block at the caret.
    insert: Option<Block>,
    /// Export the note in this format (a save picker first).
    export: Option<super::export::Format>,
    citations: Option<bool>,
    /// Show the note in this look, or open the window that sets one.
    look: Option<NotesStyle>,
    looks: bool,
    zoom: Option<f32>,
    /// Begin a new page after the block the caret is in.
    page: bool,
    /// Open or shut the find bar.
    find: Option<bool>,
    /// Show the note's file in the file manager.
    reveal: bool,
}

/// The selection of the editor as egui keeps it (anchor, caret, in chars).
pub(super) fn selection(ctx: &egui::Context) -> Option<(usize, usize)> {
    let state = TextEditState::load(ctx, editor_id())?;
    let range = state.cursor.char_range()?;
    Some((range.secondary.index.0, range.primary.index.0))
}

/// Puts the editor's selection at `anchor`..`caret` and gives it the keys.
pub(super) fn select(ctx: &egui::Context, anchor: usize, caret: usize) {
    let mut state = TextEditState::load(ctx, editor_id()).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(anchor), CCursor::new(caret))));
    state.store(ctx, editor_id());
    ctx.memory_mut(|m| m.request_focus(editor_id()));
}

/// How the caret's line is and looks: its kind, its look at the caret, its own size and its alignment.
struct Here {
    line: markdown::Line,
    look: Look,
    /// The size of its block, points of the screen, before a size of its own.
    base: f32,
    align: NoteAlign,
    /// The alignment its block has when the line has none of its own.
    usual: NoteAlign,
}

impl Here {
    fn of(text: &str, caret: usize, style: &NotesStyle) -> Self {
        let at = markdown::byte_of(text, caret);
        let range = markdown::line_around(text, at);
        let line = &text[range.clone()];
        let kind = markdown::classify(line);
        let part = match &kind {
            markdown::Line::Heading(level) => NotePart::heading(*level),
            markdown::Line::Bullet { .. } | markdown::Line::Numbered { .. } | markdown::Line::Task { .. } => NotePart::List,
            markdown::Line::Quote => NotePart::Quote,
            markdown::Line::Callout => NotePart::Callout,
            _ => NotePart::Text,
        };
        let look = markdown::look_at(line, at - range.start);
        let own = style.looks.of(part);
        let align = markdown::aligned(line).map_or(own.align, |a| a.align);
        Self { look, base: style.size * part.size() * own.scale / 100.0, align, usual: own.align, line: kind }
    }

    fn size(&self) -> f32 {
        (self.base * f32::from(self.look.size.unwrap_or(100)) / 100.0).round()
    }
}

/// Words of `size` points where the selection is, or the whole note's when nothing, or all of it, is selected.
fn sized(text: &str, (anchor, caret): (usize, usize), here: &Here, style: &NotesStyle, size: f32, asked: &mut Asked) {
    let all = anchor.abs_diff(caret) >= text.chars().count();
    if anchor == caret || all {
        let kept = if here.base > 0.0 { size * style.size / here.base } else { size };
        asked.look = Some(style.with_size(kept.clamp(*NotesStyle::SIZES.start(), *NotesStyle::SIZES.end())));
    } else {
        let part = (size / here.base.max(1.0) * 100.0).round().clamp(10.0, 1000.0);
        asked.edit = Some(markdown::wrap(text, anchor, caret, Wrap::Size(part as u16)));
    }
}

/// The toolbar of the note being written: its headings, the size and the look of the words, their alignment, and lists.
fn toolbar(ui: &mut Ui, text: &str, style: &NotesStyle, inks: Inks, asked: &mut Asked) {
    let end = text.chars().count();
    let (anchor, caret) = selection(ui.ctx()).map_or((end, end), |(a, c)| (a.min(end), c.min(end)));
    let here = Here::of(text, caret, style);
    let palette_id = egui::Id::unique("myapp.notes.colours");
    let open = ui.ctx().data(|d| d.get_temp::<bool>(palette_id)).unwrap_or(false);
    ui.horizontal_wrapped(|ui| {
        for (label, painted, block, level) in
            [("Heading 1", "H1", Block::Heading1, 1), ("Heading 2", "H2", Block::Heading2, 2), ("Heading 3", "H3", Block::Heading3, 3)]
        {
            let on = here.line == markdown::Line::Heading(level);
            if Button::new(tl!(label).to_string()).painted(painted.to_string()).selected(on).id_salt(block.id()).show(ui).clicks > 0 {
                asked.edit = Some(markdown::toggle_line(text, anchor, caret, block));
            }
        }
        ui.separator();
        let now = here.size();
        let picker = Button::new(tl!("Size of the selected words, or of the whole note")).painted(format!("{now:.0}")).id_salt("font-size").show(ui);
        Menu::new(tl!("Font size")).opened_by(&picker.response, Trigger::Press).show(ui, |ui, _| {
            for size in SIZES {
                if MenuItem::new(size.to_string()).selected((f32::from(size) - now).abs() < 0.5).show(ui).ran {
                    sized(text, (anchor, caret), &here, style, f32::from(size), asked);
                }
            }
        });
        for (label, painted, step) in [("Smaller words", "A−", -1.0), ("Larger words", "A+", 1.0)] {
            if Button::new(tl!(label).to_string()).painted(painted.to_string()).id_salt(painted).show(ui).clicks > 0 {
                sized(text, (anchor, caret), &here, style, (now + step).clamp(6.0, 96.0), asked);
            }
        }
        ui.separator();
        for (icon, label, wrap, on) in [
            ("text_bold", "Bold", Wrap::Bold, here.look.bold && here.look.heading == 0),
            ("text_italic", "Italic", Wrap::Italic, here.look.italic),
            ("text_underline", "Underline", Wrap::Underline, here.look.underline),
            ("text_strikethrough", "Strikethrough", Wrap::Strike, here.look.strike && !here.look.done),
            ("highlighter", "Highlight", Wrap::Highlight, here.look.highlight),
            ("code-xml", "Code", Wrap::Code, here.look.code),
            ("text_superscript", "Inline equation", Wrap::Math, here.look.math),
            ("link", "Link", Wrap::Link, here.look.link),
        ] {
            if IconButton::new(IconId::new(icon)).label(tl!(label)).selected(on).show(ui).clicked() {
                asked.edit = Some(markdown::wrap(text, anchor, caret, wrap));
            }
        }
        if IconButton::new(IconId::new("palette")).label(tl!("Text colour")).selected(open).show(ui).clicked() {
            ui.ctx().data_mut(|d| d.insert_temp(palette_id, !open));
        }
        ui.separator();
        for (icon, label, align) in [
            ("align_left", "Align left", NoteAlign::Left),
            ("align_center", "Centre", NoteAlign::Center),
            ("align_right", "Align right", NoteAlign::Right),
            ("align_justify", "Justify", NoteAlign::Justify),
        ] {
            if IconButton::new(IconId::new(icon)).label(tl!(label)).selected(here.align == align).show(ui).clicked() {
                asked.edit = Some(markdown::align(text, anchor, caret, (align != here.usual).then_some(align)));
            }
        }
        ui.separator();
        for (icon, label, block, on) in [
            ("list", "Bulleted list", Block::Bullets, matches!(here.line, markdown::Line::Bullet { .. })),
            ("list_numbered", "Numbered list", Block::Numbers, matches!(here.line, markdown::Line::Numbered { .. })),
            ("list-checks", "To-do list", Block::Tasks, matches!(here.line, markdown::Line::Task { .. })),
            ("message-square-quote", "Quote", Block::Quote, matches!(here.line, markdown::Line::Quote)),
        ] {
            if IconButton::new(IconId::new(icon)).label(tl!(label)).selected(on).show(ui).clicked() {
                asked.edit = Some(markdown::toggle_line(text, anchor, caret, block));
            }
        }
    });
    if open && let Some(tint) = super::editor::tint_rows(ui, inks) {
        asked.edit = Some(tint.map_or_else(|| markdown::untinted(text, anchor, caret), |tint| markdown::wrap(text, anchor, caret, tint)));
        ui.ctx().data_mut(|d| d.insert_temp(palette_id, false));
    }
}

/// The size of the picture `file` in its own pixels.
pub(super) fn picture_size(file: &Path) -> Option<[f32; 2]> {
    let bytes = std::fs::read(file).ok().filter(|b| b.len() as u64 <= MAX_PICTURE_BYTES)?;
    let (w, h) = myapp_engine::image_dimensions(&bytes).filter(|(w, h)| *w > 0 && *h > 0)?;
    Some([w as f32, h as f32])
}

/// A picture of the note, `file`, in at most `room`; a picture that can't be read says so.
/// It is `wide` when it was made so, and stands as `align` says. Returns where it is.
pub(super) fn picture(ui: &mut Ui, file: &Path, room: egui::Vec2, wide: Option<f32>, align: Option<NoteAlign>) -> Option<Rect> {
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
            let most = wide.map_or(1.0, |wide| wide / size.x);
            let size = size * (room / size).min_elem().min(most);
            let at = Rect::from_min_size(ui.cursor().min + vec2(super::frame::inset(align, size.x, room.x), 0.0), size);
            ui.put(at, egui::Image::new((texture.id(), size)));
            Some(at)
        }
        None => {
            Text::new(crate::i18n::fmt(
                tl!("The picture {name} can't be shown."),
                &[("name", &file.file_name().unwrap_or_default().to_string_lossy())],
            ))
            .shade(Shade::Faint)
            .show(ui);
            None
        }
    }
}

/// Copies `from`, a picture or a video of at most `most` bytes, into the note's own folder (beside the note) and returns its
/// Markdown.
fn copy_file(note: &Path, from: &Path, most: u64) -> Result<String, String> {
    let size = std::fs::metadata(from).map_err(|e| e.to_string())?.len();
    if size > most {
        return Err(tl!("That file is too large for a note.").to_owned());
    }
    keep_beside(note, &from.file_name().unwrap_or_default().to_string_lossy(), |target| std::fs::copy(from, target).map(|_| ()))
}

/// Has `write` make a file called `name`, or nearly, in the note's own folder, and returns its Markdown.
fn keep_beside(note: &Path, name: &str, write: impl FnOnce(&Path) -> std::io::Result<()>) -> Result<String, String> {
    let stem = note.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let folder_name = format!("{stem} files");
    let folder = note.with_file_name(&folder_name);
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut target = folder.join(name);
    let mut n = 2;
    while target.exists() {
        let p = Path::new(name);
        let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        target = folder.join(format!("{} {n}{ext}", p.file_stem().unwrap_or_default().to_string_lossy()));
        n += 1;
    }
    write(&target).map_err(|e| e.to_string())?;
    let file = target.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let encode = |s: &str| s.replace('%', "%25").replace(' ', "%20").replace('(', "%28").replace(')', "%29");
    Ok(format!("![{}]({}/{})", Path::new(&file).file_stem().unwrap_or_default().to_string_lossy(), encode(&folder_name), encode(&file)))
}

impl MyAppApp {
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

    /// Asks for a picture or a video, copies it beside the note and puts it at char `caret`, on a line of its own.
    fn insert_file(&mut self, caret: usize, block: Block) {
        let request = if block == Block::Video {
            PickRequest::open("note-video")
                .title(tl!("Insert a video").to_string())
                .filter(tl!("Videos"), &["mp4", "webm", "mov", "m4v", "ogv", "mkv"])
        } else {
            PickRequest::open("note-picture")
                .title(tl!("Insert a picture").to_string())
                .filter(tl!("Pictures"), &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff"])
        };
        self.pick_first(request, None, move |app, ctx, from| {
            let Some(note) = app.notes.open.as_ref().and_then(|o| o.file.clone()) else { return };
            match copy_file(&note, &from, if block == Block::Video { MAX_VIDEO_BYTES } else { MAX_PICTURE_BYTES }) {
                Ok(md) => {
                    let now = ctx.input(|i| i.time);
                    if let Some(open) = app.notes.open.as_mut() {
                        let edit = super::cite::placed(&open.text, Some(caret), &md);
                        open.apply(edit, now);
                    }
                }
                Err(problem) => app.notify(problem),
            }
        });
    }

    /// Does what the note asked for.
    fn note_asked(&mut self, ctx: &egui::Context, ask: Ask) {
        let now = ctx.input(|i| i.time);
        match ask {
            Ask::Edit(edit) => {
                if let Some(open) = self.notes.open.as_mut() {
                    open.apply(edit, now);
                }
                self.note_changed(now);
            }
            Ask::Blocks(edit, picked) => {
                if !picked.is_empty() {
                    ctx.memory_mut(|m| m.request_focus(super::pick::picked_id()));
                }
                self.notes.editor.pick(picked, &edit.text);
                if let Some(open) = self.notes.open.as_mut() {
                    open.text = edit.text;
                }
                self.note_changed(now);
            }
            Ask::Text(text) => {
                if let Some(open) = self.notes.open.as_mut() {
                    open.text = text;
                }
                self.note_changed(now);
            }
            Ask::Cite(target, words) => self.go_to_citation(target, words, now),
            Ask::Address(address) => match myapp_engine::links::document_url(&address) {
                Ok(address) => self.open_url(&address),
                Err(problem) => self.notify(problem.to_string()),
            },
            Ask::File(name) => {
                let folder = self.notes.open.as_ref().and_then(|o| o.file.as_deref()).and_then(Path::parent).map(Path::to_path_buf);
                let file = super::embeds::file_of(&name, folder.as_deref()).filter(|f| f.is_file());
                match file.or_else(|| super::embeds::file_of(&format!("{name}.md"), folder.as_deref()).filter(|f| f.is_file())) {
                    Some(file) => crate::menus::tab_context::reveal_on_jobs(self, file),
                    None => self.notify_fmt("{name} was not found beside the note.", &[("name", &name)]),
                }
            }
            Ask::Paste(picture) => {
                let Some(open) = self.notes.open.as_mut() else { return };
                let Some(note) = open.file.clone() else { return };
                let [w, h] = picture.size.map(|n| u32::try_from(n).unwrap_or(0));
                let pixels: Vec<u8> = picture.pixels.iter().flat_map(Color32::to_srgba_unmultiplied).collect();
                let png = myapp_engine::export::encode_png(w, h, &pixels).ok().filter(|png| png.len() as u64 <= MAX_PICTURE_BYTES);
                let Some(png) = png else {
                    self.notify(tl!("That file is too large for a note."));
                    return;
                };
                match keep_beside(&note, &format!("{}.png", tl!("Pasted picture")), |target| std::fs::write(target, &png)) {
                    Ok(md) => {
                        let edit = super::cite::placed(&open.text, open.caret, &md);
                        open.apply(edit, now);
                        self.note_changed(now);
                    }
                    Err(problem) => self.notify(problem),
                }
            }
            Ask::Pick { text, at, block } => {
                if let Some(open) = self.notes.open.as_mut() {
                    open.apply(Edited { text, anchor: at, caret: at }, now);
                }
                self.note_changed(now);
                self.insert_file(at, block);
            }
        }
    }
}

/// The room around the page of a note that shows its edges.
const SHEET_GAP: f32 = 12.0;
/// The least of its size a sheet of paper is shown at to fit in the panel; a narrower panel scrolls sideways.
const SMALLEST_SHEET: f32 = 0.6;

/// The Notes panel's body for the active book.
pub(crate) fn show(app: &mut MyAppApp, ui: &mut Ui) {
    let now = ui.input(|i| i.time);
    app.notes_tick(now);
    let Some(open) = app.notes.open.as_ref() else {
        let _ = Notice::new(Tone::Neutral, tl!("Open a document to write notes about it.").to_string()).show(ui);
        return;
    };
    if let Some(problem) = open.problem.clone().or_else(|| app.notes.embeds.problem.clone()) {
        let _ = Notice::new(Tone::Warn, problem).show(ui);
    }
    if !open.ready() {
        if open.problem.is_none() {
            Text::new(tl!("Opening the note…")).shade(Shade::Faint).show(ui);
        }
        return;
    }
    let ctx = ui.ctx().clone();
    if ui.is_enabled() {
        super::editor::caret_keys(&ctx);
        app.notes.embeds.drawn = true;
    }
    let mut asked = Asked::default();
    header(app, ui, &mut asked);
    let own = app.notes.style.ready(ui.ctx());
    app.keep_note_fonts(&ctx);
    if ui.is_enabled() {
        app.notes.zoom_from(ui);
    }
    let reading = app.notes.reading;
    let page = app.page_inks();
    if !reading && let Some(open) = app.notes.open.as_ref() {
        toolbar(ui, &open.text, &app.notes.style, Inks::of(ui, &own, page), &mut asked);
    }
    let all = ui.available_rect_before_wrap();
    // Sheets are as large as on paper at 100%, or as the panel has room for.
    let sheet = own.page[0] / PRINT;
    let fit = if own.breaks { ((all.width() - 2.0 * SHEET_GAP) / sheet).clamp(SMALLEST_SHEET, 1.0) } else { 1.0 };
    let scale = app.notes.zoom * fit;
    let style = own.zoomed(scale);
    let mut paper = own.breaks.then(|| Paper::of(&own, scale));
    let mut state = std::mem::take(&mut app.notes.editor);
    let mut title = app.notes.title.take();
    let mut search = app.notes.search.take();
    if ui.is_enabled() {
        let pressed = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten());
        let whole = ui.max_rect();
        let used = pressed.map_or(app.notes.used.is_some(), |at| whole.contains(at));
        app.notes.used = used.then(|| ctx.cumulative_pass_nr());
    }
    let mut named = None;
    let inks = Inks::of(ui, &style, page);
    let chosen = app.notes.selection.map(|[r, g, b]| Color32::from_rgb(r, g, b).gamma_multiply(0.35));
    if style.sheet.is_some() || style.has_sheet() {
        ui.painter().rect_filled(all, 0.0, inks.around(&style));
    }
    let scroll = if paper.is_some() { egui::ScrollArea::both() } else { egui::ScrollArea::vertical() };
    scroll.id_salt("notes-scroll").auto_shrink([false, false]).show(ui, |ui| {
        let Some(open) = app.notes.open.as_mut() else { return };
        // The page of the note: some room above, less than at its sides, then its title, then its text in a column in the
        // middle, or on sheets of paper.
        let room = ui.available_width();
        let (left, width) = match &paper {
            Some(paper) => {
                ui.set_min_width(paper.size.x + 2.0 * SHEET_GAP);
                (((room - paper.size.x) * 0.5).max(SHEET_GAP) + paper.margins[3], paper.words())
            }
            None => super::editor::column(room, &style),
        };
        let (under, corner) = (ui.painter().add(egui::Shape::Noop), ui.cursor().min);
        match &paper {
            Some(paper) => ui.add_space(SHEET_GAP + if own.page_title { paper.margins[0] } else { 0.0 }),
            None => ui.add_space((ui.clip_rect().height() * 0.04).min(36.0).min(left * 0.75) + if style.has_sheet() { SHEET_GAP } else { 0.0 }),
        }
        let top = ui.cursor().top();
        named = title_field(ui, open, &style, (left, width), reading, &mut title);
        ui.add_space(style.size * 0.8);
        if let Some(paper) = &mut paper {
            if own.page_title {
                paper.down = ui.cursor().top() - top;
            } else {
                ui.add_space(paper.margins[0]);
            }
        }
        if let Some((anchor, caret)) = open.select.take() {
            select(&ctx, anchor, caret);
        }
        let origin = egui::pos2(corner.x + left, ui.cursor().top());
        let mut editor = Editor {
            text: &mut open.text,
            style: &style,
            file: open.file.as_deref(),
            reading,
            page,
            state: &mut state,
            embeds: &mut app.notes.embeds,
            chosen,
            search: search.as_mut(),
            scale,
            paper,
            printing: None,
        };
        let out = editor.show_in(ui, (left, width));
        if out.changed {
            open.changed_at = Some(now);
        }
        asked.note = out.ask;
        if !reading && let Some((_, caret)) = selection(&ctx) {
            open.caret = Some(caret);
        }
        if let Some(paper) = &paper {
            let sheets = (0..out.sheets).map(|nth| egui::Shape::rect_filled(paper.sheet(origin, nth), 0.0, inks.paper));
            ui.painter().set(under, egui::Shape::Vec(sheets.collect()));
            ui.add_space(SHEET_GAP);
        } else if style.has_sheet() {
            let room = super::editor::GUTTER + 4.0;
            let bottom = ui.min_rect().bottom().max(ui.clip_rect().bottom() - SHEET_GAP);
            let rect = Rect::from_min_max(corner + vec2(left - room, SHEET_GAP), egui::pos2(corner.x + left + width + room, bottom));
            let line = if style.frame {
                Stroke::new(1.0, style.frame_color.map_or(inks.edge, |[r, g, b]| Color32::from_rgb(r, g, b)))
            } else {
                Stroke::NONE
            };
            ui.painter().set(under, egui::Shape::Rect(egui::epaint::RectShape::new(rect, 6.0, inks.paper, line, egui::StrokeKind::Inside)));
            ui.add_space(SHEET_GAP);
        }
    });
    if ui.is_enabled() && search.as_mut().is_some_and(|search| search.bar(ui, all)) {
        // The keys go back to the words.
        search = None;
        if !reading {
            ctx.memory_mut(|m| m.request_focus(editor_id()));
        }
    }
    app.notes.search = search;
    app.notes.editor = state;
    app.notes.title = title;
    if let Some(name) = named {
        app.rename_note(&name);
    }
    act(app, &ctx, asked);
}

/// The title's egui id.
pub(super) fn title_id() -> egui::Id {
    egui::Id::unique("myapp.notes.title")
}

/// The note's title, which is its file's name: typed over like any text, and taken with Enter or by leaving it. Returns the
/// new name.
fn title_field(
    ui: &mut Ui,
    open: &mut super::OpenNote,
    style: &NotesStyle,
    (left, width): (f32, f32),
    reading: bool,
    draft: &mut Option<String>,
) -> Option<String> {
    let file = open.file.as_deref()?;
    let name = file.file_stem()?.to_string_lossy().into_owned();
    let mut typed = draft.clone().unwrap_or_else(|| name.clone());
    let format = super::page::format_in(style, Inks::of(ui, style, None), &Look::default(), NotePart::Title);
    let align = match style.looks.title.align {
        NoteAlign::Center => egui::Align::Center,
        NoteAlign::Right => egui::Align::RIGHT,
        NoteAlign::Left | NoteAlign::Justify => egui::Align::LEFT,
    };
    let had_focus = ui.memory(|m| m.has_focus(title_id()));
    let (enter, escape) = if had_focus && ui.is_enabled() {
        ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
    } else {
        (false, false)
    };
    let at = Rect::from_min_size(ui.cursor().min + vec2(left, 0.0), vec2(width, ui.available_height()));
    let mut column = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt("note-title"));
    // Several lines, as a book's name can be long; a break typed or pasted in is a space.
    let field = egui::TextEdit::multiline(&mut typed)
        .id(title_id())
        .interactive(!reading && ui.is_enabled())
        .font(format.font_id.clone())
        .text_color(format.color)
        .align(egui::Align2([align, egui::Align::TOP]))
        .hint_text(tl!("The note's name"))
        .char_limit(120)
        .desired_width(width)
        .desired_rows(1)
        .frame(egui::Frame::NONE);
    let response = column.add(field).on_hover_text(file.to_string_lossy());
    ui.advance_cursor_after_rect(column.min_rect());
    super::editor::keep_focus(ui, title_id(), had_focus);
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(tl!("The note's name")));
    if response.changed() {
        *draft = Some(typed.replace(['\n', '\r'], " "));
    }
    let taken = enter || (ui.is_enabled() && had_focus && !ui.memory(|m| m.has_focus(title_id())));
    if escape {
        *draft = None;
        ui.memory_mut(|m| m.surrender_focus(title_id()));
        return None;
    }
    if enter {
        // The keys go on to the note.
        open.select = Some((0, 0));
    }
    let new = taken.then(|| draft.take()).flatten()?;
    let new = new.trim();
    (!new.is_empty() && new != name).then(|| new.to_owned())
}

/// The panel's first line: whether the note is written or read, and at its right end the pages, the zoom, the look, the note's
/// file and whether it is saved.
fn header(app: &MyAppApp, ui: &mut Ui, asked: &mut Asked) {
    let Some(open) = app.notes.open.as_ref() else { return };
    ui.horizontal(|ui| {
        for (icon, label, reading) in [("pencil", tl!("Edit"), false), ("book-open", tl!("Read"), true)] {
            if IconButton::new(IconId::new(icon)).label(label).selected(app.notes.reading == reading).show(ui).clicked() {
                asked.reading = Some(reading);
            }
        }
        if !app.notes.reading {
            let insert = IconButton::new(IconId::new("plus")).label(tl!("Insert a block")).popup(PopupKind::Menu).show(ui);
            Menu::new(tl!("Insert a block")).opened_by(&insert.response, Trigger::Press).show(ui, |ui, _| {
                for block in Block::ALL.into_iter().filter(|b| app.notes.style.breaks || *b != Block::PageBreak) {
                    if MenuItem::new(tl!(block.label())).icon(IconId::new(block.icon())).show(ui).ran {
                        asked.insert = Some(block);
                    }
                }
            });
        }
        // Sheets are only there to be added to when the note is divided into them.
        if !app.notes.reading && app.notes.style.breaks && IconButton::new(IconId::new("file-plus-2")).label(tl!("New page")).show(ui).clicked() {
            asked.page = true;
        }
        let finding = app.notes.search.is_some();
        if IconButton::new(IconId::new("search")).label(tl!("Find in this note")).selected(finding).show(ui).clicked() {
            asked.find = Some(!finding);
        }
        if app.notes.left.is_some() {
            Button::command("notes.back").show(ui);
        }
        // From the right end inwards.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Whether the note is written; its name is its title, below.
            if let Some(file) = open.file.as_deref() {
                let name = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let (shown, more) = if open.unsaved() {
                    (tl!("Saving…"), file.to_string_lossy().into_owned())
                } else if file.exists() {
                    (tl!("Saved"), file.to_string_lossy().into_owned())
                } else {
                    (tl!("Empty"), crate::i18n::fmt(tl!("{name} is created when you write the first words."), &[("name", &name)]))
                };
                Text::new(shown).shade(Shade::Faint).tooltip(more).show(ui);
            }
            file_menu(app, open, ui, asked);
            let looks = IconButton::new(IconId::new("palette")).label(tl!("Look of notes")).popup(PopupKind::Menu).show(ui);
            Menu::new(tl!("Look of notes")).opened_by(&looks.response, Trigger::Press).show(ui, |ui, _| {
                if MenuItem::new(tl!("Colours, type and page…")).icon(IconId::new("adjustments")).show(ui).ran {
                    asked.looks = true;
                }
                for NoteTemplate { name, style } in super::style::templates(&app.notes.templates) {
                    // The words keep the size the toolbar gave them.
                    let style = style.with_size(app.notes.style.size);
                    if MenuItem::new(name).selected(style == app.notes.style).show(ui).ran {
                        asked.look = Some(style);
                    }
                }
            });
            let zoom = crate::i18n::fmt(tl!("{n}%"), &[("n", &(app.notes.zoom * 100.0).round().to_string())]);
            let zoom = Button::new(tl!("Zoom of the note")).painted(zoom).show(ui);
            Menu::new(tl!("Zoom of the note")).opened_by(&zoom.response, Trigger::Press).show(ui, |ui, _| {
                for step in [0.5_f32, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
                    if MenuItem::new(format!("{}%", (step * 100.0).round())).selected((step - app.notes.zoom).abs() < 0.005).show(ui).ran {
                        asked.zoom = Some(step);
                    }
                }
            });
            let divided = app.notes.style.breaks;
            if IconButton::new(IconId::new("files")).label(tl!("Divide into pages")).selected(divided).show(ui).clicked() {
                let mut style = app.notes.style;
                style.breaks = !divided;
                asked.look = Some(style);
            }
        });
    });
}

/// The menu of the note's file: where it is, and its exports.
fn file_menu(app: &MyAppApp, open: &super::OpenNote, ui: &mut Ui, asked: &mut Asked) {
    let more = IconButton::new(IconId::new("more")).label(tl!("The note's file")).popup(PopupKind::Menu).show(ui);
    Menu::new(tl!("The note's file")).opened_by(&more.response, Trigger::Press).show(ui, |ui, _| {
        if open.file.as_deref().is_some_and(Path::exists) && MenuItem::new(tl!("Show the note file in its folder")).show(ui).ran {
            asked.reveal = true;
        }
        for format in super::export::Format::ALL {
            if MenuItem::new(crate::i18n::fmt(tl!("Export as {format}"), &[("format", tl!(format.label()))])).show(ui).ran {
                asked.export = Some(format);
            }
        }
        let label = if app.notes.export_citations { tl!("Leave quotes out of exports") } else { tl!("Take quotes along in exports") };
        if MenuItem::new(label.to_string()).show(ui).ran {
            asked.citations = Some(!app.notes.export_citations);
        }
    });
}

/// Does what the panel was asked for.
fn act(app: &mut MyAppApp, ctx: &egui::Context, asked: Asked) {
    let now = ctx.input(|i| i.time);
    if let Some(reading) = asked.reading {
        app.notes.reading = reading;
    }
    if let Some(block) = asked.insert
        && let Some(open) = app.notes.open.as_mut()
    {
        let caret = open.caret.unwrap_or(usize::MAX).min(open.text.chars().count());
        if matches!(block, Block::Picture | Block::Video) {
            app.insert_file(caret, block);
        } else if super::editor::takes_link(block) {
            select(ctx, caret, caret);
            app.notes.editor.ask_link(block);
        } else {
            let edit = markdown::insert_block(&open.text, caret, None, block);
            open.apply(edit, now);
        }
    }
    if asked.page
        && let Some(open) = app.notes.open.as_mut()
    {
        let edit = super::blocks::new_page(&open.text, open.caret);
        open.apply(edit, now);
        app.notes.editor.reveal = true;
        app.note_changed(now);
    }
    match asked.find {
        Some(true) => app.notes.open_find(),
        Some(false) => app.notes.search = None,
        None => {}
    }
    if let Some(edit) = asked.edit {
        app.note_asked(ctx, Ask::Edit(edit));
    }
    if let Some(ask) = asked.note {
        app.note_asked(ctx, ask);
    }
    if let Some(style) = asked.look {
        if style.size != app.notes.style.size {
            // The toolbar gave the note its size: the keys go back to the words.
            ctx.memory_mut(|m| m.request_focus(editor_id()));
        }
        app.notes.style = style;
    }
    if asked.looks {
        app.open_notes_look();
    }
    if let Some(zoom) = asked.zoom {
        app.notes.zoom = zoom;
    }
    if let Some(citations) = asked.citations {
        app.notes.export_citations = citations;
    }
    if asked.reveal
        && let Some(file) = app.notes.open.as_ref().and_then(|o| o.file.clone())
    {
        crate::menus::tab_context::reveal_on_jobs(app, file);
    }
    if let Some(format) = asked.export {
        app.pick_note_export(format);
    }
}
