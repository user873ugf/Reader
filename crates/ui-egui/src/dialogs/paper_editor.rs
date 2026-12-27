//! The Paper template editor: how the text of a book's pages is set, beside a real page of the open book set that way.
//! Nothing outside the window changes until Apply or Save. A press on a paragraph of the preview corrects what it is taken
//! for (a heading, a header, a note…), for it alone or for all set like it.

pub(crate) mod controls;

use std::sync::Arc;

use craft::color_ui::ui::ColorPickerDialog;
use craft::host::queue::{JobQueue, Priority};
use craft::theme::color::Srgba;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Props as _, SaveKey, Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, DialogHost, DialogOutput};
use craft::ui::display::{Shade, Text};
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Env;
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::sections::{DialogRole, FooterButton};
use egui::{Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use myapp_engine::DocId;
use myapp_engine::paper::{Naming, Paper, PaperPage, PaperSource};
use myapp_engine::paper_text::{Align, BOOK, Content, Fix, PaperText, Reason, Role, Sheet};
use myapp_render::{PageRenderer, ReadingColors, ReadingParams, RenderConfig, RenderRequest};

use crate::MyAppApp;
use crate::reading::{self, LookOf};

/// The size the window opens at, and the least it takes.
const WINDOW_SIZE: egui::Vec2 = vec2(1080.0, 780.0);
const WINDOW_MIN_SIZE: egui::Vec2 = vec2(700.0, 440.0);
/// The width of the controls.
const CONTROLS: f32 = 372.0;
/// Pixels to a point in the preview's picture.
const SHARPNESS: f32 = 2.0;

type Rgb8 = [u8; 3];

/// What the preview shows, and what is asked of it.
#[derive(Clone, PartialEq)]
struct Asked {
    page: usize,
    /// How the text is set; `None` for the page as the book has it.
    paper: Option<Paper>,
    colors: ReadingColors,
}

/// A page set for the preview.
struct Drawn {
    asked: Asked,
    picture: Option<egui::ColorImage>,
    sheet: Option<Sheet>,
    page: PaperPage,
    missing: Vec<String>,
    source: Option<Arc<PaperSource>>,
    problem: Option<String>,
}

/// The template editor while it is open.
pub(crate) struct PaperEditor {
    /// It only shows the templates, one at a time on the page, and changes none.
    preview: bool,
    /// The colour picker, run inside this window: over the main one it would fight this window for the pointer.
    host: DialogHost,
    /// The template leaves the text as the book has it.
    plain: bool,
    /// The page shown when no book is open.
    sample: Option<Arc<Vec<u8>>>,
    /// The saved template being changed; `None` for a new one.
    saved: Option<String>,
    /// The template chosen in the list.
    chosen: String,
    name: String,
    ink: Rgb8,
    paper: Rgb8,
    text: PaperText,
    fixes: Vec<Fix>,
    /// The part whose look the lower controls set.
    part: Role,
    doc: Option<DocId>,
    page: usize,
    pages: usize,
    source: Option<Arc<PaperSource>>,
    drawn: Option<Drawn>,
    texture: Option<egui::TextureHandle>,
    jobs: JobQueue<(), Drawn>,
    /// The paragraph pressed in the preview, and whether a new part goes for all set like it.
    picked: Option<usize>,
    all_alike: bool,
    /// The paragraph whose own look the lower controls set, by its key in `fixes`.
    alone: Option<String>,
    problem: Option<String>,
}

/// What the window asks of the app after a pass.
#[derive(Default)]
struct Asks {
    colour: Option<ColorRequest>,
    save: bool,
    delete: bool,
    choose: Option<String>,
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Title => tl!("Chapter title"),
        Role::Heading => tl!("Heading"),
        Role::Subheading => tl!("Subheading"),
        Role::Body => tl!("Body text"),
        Role::Quote => tl!("Quotation"),
        Role::List => tl!("List"),
        Role::Caption => tl!("Caption"),
        Role::Table => tl!("Table"),
        Role::Code => tl!("Program code"),
        Role::Contents => tl!("Table of contents"),
        Role::Break => tl!("Break between sections"),
        Role::Note => tl!("Footnotes"),
        Role::Header => tl!("Page header"),
        Role::Footer => tl!("Page footer"),
        Role::PageNumber => tl!("Page number"),
        Role::Original => tl!("As the book has it"),
    }
}

fn align_name(align: Align) -> &'static str {
    match align {
        Align::Book => tl!("As in the book"),
        Align::Left => tl!("Left"),
        Align::Center => tl!("Center"),
        Align::Right => tl!("Right"),
        Align::Justify => tl!("Justified"),
        Align::Outside => tl!("Outer side"),
        Align::Inside => tl!("Inner side"),
    }
}

/// Why a page keeps its own layout.
fn why_kept(reason: Reason) -> &'static str {
    match reason {
        Reason::NoText => tl!("This page has no text to set: a picture, or a scan. Recognise its text first with Scan & OCR."),
        Reason::Behind => tl!("This page keeps its own type: its text is part of a drawing."),
        Reason::Script => tl!("This page keeps its own type: it is mostly formulas or special characters."),
        Reason::Turned => tl!("This page keeps its own type: it is turned."),
        Reason::Unread => tl!("This page keeps its own type: its text can't be read whole."),
    }
}

pub(crate) fn rgb8(c: Srgba) -> Rgb8 {
    [c.r, c.g, c.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

impl PaperEditor {
    fn colors(&self) -> ReadingColors {
        ReadingColors { params: Some(ReadingParams { text: self.ink, background: self.paper, only_black: false, line_art: true }) }
    }

    fn look(&self) -> LookOf {
        let colors = if self.preview && self.chosen == "off" { ReadingColors::default() } else { self.colors() };
        (colors, (!self.plain).then(|| self.text.clone().clamped()))
    }

    /// Whether the preview is being drawn.
    pub(crate) fn pending(&self) -> bool {
        self.jobs.contains(&())
    }

    /// Whether it only shows the templates.
    pub(crate) fn previews(&self) -> bool {
        self.preview
    }

    /// Starts from `look`, the one of the template `id`.
    fn start_from(&mut self, id: &str, name: &str, (colors, text): LookOf, saved: bool) {
        self.chosen = id.to_owned();
        self.saved = saved.then(|| name.to_owned());
        self.name = if saved { name.to_owned() } else { crate::i18n::fmt(tl!("My {name}"), &[("name", name)]) };
        (self.ink, self.paper) = colors.params.map_or(([0; 3], [255; 3]), |p| (p.text, p.background));
        self.plain = text.is_none();
        self.text = text.unwrap_or_else(|| PaperText { face: BOOK.to_owned(), ..PaperText::default() });
        self.problem = None;
    }

    /// Takes what the job drew, and asks for the page as it is now set.
    fn draw(&mut self, app: &MyAppApp, ctx: &egui::Context) {
        while let Some(done) = self.jobs.try_recv() {
            let mut drawn = done.result;
            if drawn.source.is_some() {
                self.source = drawn.source.take();
            }
            if let Some(picture) = drawn.picture.take() {
                self.texture = Some(ctx.load_texture("paper-preview", picture, egui::TextureOptions::LINEAR));
            }
            self.drawn = Some(drawn);
        }
        let (colors, text) = self.look();
        let asked = Asked { page: self.page, paper: text.map(|text| Paper { text, fixes: self.fixes.clone() }), colors };
        if self.jobs.contains(&()) || self.drawn.as_ref().is_some_and(|d| d.asked == asked) {
            return;
        }
        let doc = self.doc.and_then(|id| app.session.get(id)).map(|doc| (doc.display.clone(), doc.password.clone(), doc.naming()));
        let Some((bytes, password, naming)) = doc.or_else(|| Some((self.sample.clone()?, None, Naming::default()))) else { return };
        let source = self.source.clone();
        self.jobs.submit((), Priority::VISIBLE, move |_| preview(asked, source, (bytes, password.as_deref(), naming)));
    }

    /// The page as it is set, with a frame around the paragraph under the pointer and the one chosen.
    fn page(&mut self, ui: &mut Ui) {
        if self.doc.is_none() {
            Text::new(tl!("A sample page. Open a book to see one of its own pages set this way.")).shade(Shade::Muted).show(ui);
        }
        ui.horizontal(|ui| {
            if Button::new(tl!("Previous page")).enabled(self.page > 0).show(ui).clicks > 0 {
                self.page -= 1;
                self.picked = None;
            }
            Text::new(crate::i18n::fmt(tl!("Page {n} of {count}"), &[("n", &(self.page + 1).to_string()), ("count", &self.pages.to_string())]))
                .show(ui);
            if Button::new(tl!("Next page")).enabled(self.page + 1 < self.pages).show(ui).clicks > 0 {
                self.page += 1;
                self.picked = None;
            }
        });
        let Some(drawn) = &self.drawn else {
            Text::new(tl!("Setting the page…")).show(ui);
            return;
        };
        let note = match (&drawn.problem, &drawn.page) {
            (Some(problem), _) => problem.clone(),
            (None, Err(_)) if self.plain => tl!("This theme changes the colours alone.").to_owned(),
            (None, Err(reason)) => why_kept(*reason).to_owned(),
            (None, Ok(set)) => match set.limited {
                Some(share) => {
                    crate::i18n::fmt(tl!("The text is at {n}% here, so the page keeps its size."), &[("n", &(share * 100.0).round().to_string())])
                }
                None if self.preview => String::new(),
                None => tl!("Press a paragraph to say what it is, or to give it a look of its own.").to_owned(),
            },
        };
        Text::new(note).shade(Shade::Muted).show(ui);
        if !drawn.missing.is_empty() {
            Text::new(tl!("This typeface can't be used in a page; Inter is shown instead.")).show(ui);
        }
        if !self.preview {
            self.pick_part(ui);
        }
        let (Some(texture), Some(drawn)) = (&self.texture, &self.drawn) else { return };
        let (room, size) = (ui.available_size(), texture.size_vec2());
        let fit = (room.x / size.x).min((room.y - 4.0) / size.y).clamp(0.05, 1.0);
        let (area, _) = ui.allocate_exact_size(vec2(room.x, size.y * fit), Sense::hover());
        let rect = Rect::from_center_size(area.center(), size * fit);
        ui.painter().image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
        let tokens = &Env::of(ui).tokens;
        let [r, g, b, a] = tokens.color.accent.solid.0;
        let accent = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
        ui.painter().rect_stroke(rect, 0.0, ui.visuals().widgets.noninteractive.bg_stroke, StrokeKind::Outside);
        let (Ok(set), Some(sheet), false) = (&drawn.page, &drawn.sheet, self.preview) else { return };
        let scale = rect.width() / set.size[0].max(1.0);
        for (at, place) in &set.blocks {
            let Some(block) = sheet.blocks.get(*at) else { continue };
            let Content::Text(paragraph) = &block.content else { continue };
            let on_screen = Rect::from_min_max(rect.min + vec2(place[0], place[1]) * scale, rect.min + vec2(place[2], place[3]) * scale).expand(2.0);
            let start: String = paragraph.text().chars().take(60).collect();
            let response = ui.interact(on_screen, ui.scope_id().with(("paragraph", *at)), Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {start}", role_name(block.role))));
            let chosen = self.picked == Some(*at);
            if chosen || response.hovered() || response.has_focus() {
                let width = if chosen { 1.5 } else { 1.0 };
                ui.painter().rect_stroke(on_screen, 2.0, Stroke::new(width, accent), StrokeKind::Outside);
            }
            if response.clicked() {
                self.picked = Some(*at);
                self.part = if Role::STYLED.contains(&block.role) { block.role } else { Role::Body };
                self.alone = self.fixes.iter().any(|f| f.key == block.own && f.look.is_some()).then(|| block.own.clone());
            }
        }
    }

    /// What the chosen paragraph is taken for, and a way to correct it.
    fn pick_part(&mut self, ui: &mut Ui) {
        let sheet = self.drawn.as_ref().filter(|d| d.asked.page == self.page).and_then(|d| d.sheet.as_ref());
        let Some(block) = self.picked.and_then(|at| sheet?.blocks.get(at)) else { return };
        let mut role = block.role;
        let entries: Vec<Entry<Role>> = Role::STYLED.iter().map(|r| Entry::new(*r, role_name(*r))).collect();
        ui.horizontal_wrapped(|ui| {
            Text::new(tl!("This is:")).show(ui);
            Select::new(tl!("What the paragraph is"), Bind::bound(&mut role), &entries).id_salt("picked").show(ui);
            Checkbox::new(Bind::bound(&mut self.all_alike)).label(tl!("And all set like it in the book")).show(ui);
        });
        let own = block.own.clone();
        let mut alone = self.alone.as_ref() == Some(&own);
        Checkbox::new(Bind::bound(&mut alone)).label(tl!("Give this paragraph a look of its own")).show(ui);
        let like = block.like.clone();
        if role != block.role {
            let key = if self.all_alike { like } else { own.clone() };
            // What was said of this one alone gives way to what is said of all like it.
            self.fixes.retain(|f| f.key != key && f.key != own);
            self.fixes.push(Fix { key, role, look: None });
            (self.part, self.alone) = (role, None);
        } else if alone && self.alone.is_none() {
            // It starts from the look it has.
            let look = self.text.look(role).clone();
            self.fixes.retain(|f| f.key != own);
            self.fixes.push(Fix { key: own.clone(), role, look: Some(look) });
            self.alone = Some(own);
        } else if !alone && self.alone.take().is_some() {
            self.fixes.retain(|f| f.key != own);
        }
        if self.fixes.len() > reading::MAX_FIXES {
            self.fixes.remove(0);
        }
        if !self.fixes.is_empty() && Button::new(tl!("Undo every correction in this book")).show(ui).clicks > 0 {
            self.fixes.clear();
            self.alone = None;
        }
    }
}

/// Sets and draws the page `asked`, reading the document first when `source` doesn't hold it.
fn preview(asked: Asked, source: Option<Arc<PaperSource>>, (bytes, password, naming): (Arc<Vec<u8>>, Option<&str>, Naming)) -> Drawn {
    let failed = |asked: Asked, problem: String| Drawn {
        asked,
        picture: None,
        sheet: None,
        page: Err(Reason::Unread),
        missing: Vec::new(),
        source: None,
        problem: Some(problem),
    };
    let Some(paper) = &asked.paper else {
        let config = RenderConfig { password: password.map(Arc::from), reading_colors: asked.colors, ..Default::default() };
        let (picture, problem) = drawn_page(bytes, config, asked.page);
        return Drawn { picture, problem, page: Err(Reason::Unread), ..failed(asked, String::new()) };
    };
    let source = match source.map_or_else(|| PaperSource::read(bytes, password, naming).map(Arc::new), Ok) {
        Ok(source) => source,
        Err(e) => return failed(asked, e),
    };
    let set = match source.preview(asked.page, paper, asked.colors) {
        Ok(set) => set,
        Err(e) => return failed(asked, e),
    };
    let own_colors = Arc::new(set.page.is_ok().then_some(asked.page).into_iter().collect());
    let config = RenderConfig { password: password.map(Arc::from), reading_colors: asked.colors, own_colors, ..Default::default() };
    let (picture, problem) = drawn_page(set.bytes, config, asked.page);
    Drawn { asked, picture, sheet: set.sheet, page: set.page, missing: set.missing, source: Some(source), problem }
}

/// Page `page` of `bytes` as a picture, or why there is none.
fn drawn_page(bytes: Arc<Vec<u8>>, config: RenderConfig, page: usize) -> (Option<egui::ColorImage>, Option<String>) {
    let out = PageRenderer::new(bytes, config.on_screen()).render(RenderRequest { page, scale: SHARPNESS, ..Default::default() });
    let size = [out.width as usize, out.height as usize];
    let picture = (out.error.is_none() && size[0] * size[1] > 0).then(|| egui::ColorImage::from_rgba_premultiplied(size, &out.rgba));
    (picture, out.error)
}

impl MyAppApp {
    /// Opens the template editor on the look the active document has.
    pub(crate) fn open_paper_editor(&mut self) {
        self.open_paper_window(false, None);
    }

    /// Shows a page of the open book in the template `id`, or in the one the book has, beside the list of all.
    pub(crate) fn preview_template(&mut self, id: Option<&str>) {
        self.open_paper_window(true, id);
    }

    fn open_paper_window(&mut self, preview: bool, asked: Option<&str>) {
        if self.paper_editor.is_some() {
            return;
        }
        let active = self.active_ids();
        let look = self.active_look().filter(|(_, text)| preview || text.is_some());
        let id = look.as_ref().and_then(|(c, t)| reading::id_of(&self.reading_profiles, *c, t.as_ref())).unwrap_or_else(|| "book-night".into());
        let id = asked.map_or(id, str::to_owned);
        let doc = active.and_then(|(_, id)| self.session.get(id));
        let path = doc.and_then(|d| d.path.clone());
        let mut editor = PaperEditor {
            preview,
            host: DialogHost::new(),
            plain: false,
            sample: if doc.is_none() { super::paper_preview::sample() } else { None },
            saved: None,
            chosen: String::new(),
            name: String::new(),
            ink: [0; 3],
            paper: [255; 3],
            text: PaperText::default(),
            fixes: path.and_then(|p| self.remembered_profiles.fixes.get(&p).cloned()).unwrap_or_default(),
            part: Role::Heading,
            doc: doc.map(|d| d.id),
            page: active.and_then(|(index, _)| self.views.get(index)).map_or(0, |v| v.current()),
            pages: doc.map_or(1, |d| d.info.pages.len()),
            source: None,
            drawn: None,
            texture: None,
            jobs: crate::app::queue(&self.host, &self.wake, "myapp-paper-preview"),
            picked: None,
            all_alike: true,
            alone: None,
            problem: None,
        };
        self.start_editor_from(&mut editor, &id);
        self.paper_editor = Some(editor);
    }

    fn start_editor_from(&self, editor: &mut PaperEditor, id: &str) {
        let Some((id, label, look)) = reading::looks(&self.reading_profiles).into_iter().find(|(i, ..)| i == id) else { return };
        let saved = self.reading_profiles.iter().any(|p| reading::saved_id(&p.name) == id);
        editor.start_from(&id, &label, look, saved);
    }

    /// Shows the template editor for this pass while it is open, and does what it asks.
    pub(crate) fn show_paper_editor(&mut self, ui: &mut Ui) {
        let Some(mut editor) = self.paper_editor.take() else { return };
        editor.draw(self, ui.ctx());
        if editor.preview {
            self.show_paper_preview(ui, editor);
            return;
        }
        let listed: Vec<(String, String)> =
            reading::looks(&self.reading_profiles).into_iter().filter(|(id, ..)| id != "off").map(|(id, label, _)| (id, label)).collect();
        let mut asks = Asks::default();
        let mut open = true;
        let picking = !editor.host.is_empty();
        let buttons = vec![
            FooterButton::new(tl!("Cancel"), DialogRole::Cancel),
            FooterButton::new(tl!("Apply to this book"), DialogRole::Accept).enabled(editor.doc.is_some() && !picking),
        ];
        let shown = Dialog::new(tl!("Paper templates"))
            .resizable(true)
            .overlay(|overlay| overlay.size(WINDOW_SIZE).min_size(WINDOW_MIN_SIZE).body_scroll(false))
            .escape_keeps_typing(true)
            .viewport()
            .remember(SaveKey::new("myapp.paper-templates"))
            .opened(Bind::bound(&mut open))
            .buttons(buttons)
            .show(ui, |ui, _| {
                let room = ui.available_size();
                // The controls hold still while the picker is open over them.
                ui.add_enabled_ui(!picking, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.set_min_height(room.y);
                        ui.allocate_ui_with_layout(vec2(CONTROLS.min(room.x * 0.5), room.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                            egui::ScrollArea::vertical().id_salt("paper-controls").auto_shrink([false, false]).show(ui, |ui| {
                                ui.set_max_width(ui.available_width() - 14.0);
                                editor.controls(ui, &listed, &mut asks);
                            });
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| editor.page(ui));
                    });
                });
                editor.host.run(ui);
            });
        let DialogOutput { closed, picked, .. } = shown.output;
        let (apply, closed) = (picked == Some(1), closed.is_some() && !picking);
        while let Some((answer, _)) = editor.host.take_keyed::<ColorPickerDialog>() {
            if let Some(answer) = answer.ok() {
                self.recent_colours.remember(crate::comments::to_rgb(answer.picked.color));
                editor.take_colour(&answer.key, rgb8(answer.picked.color));
            }
        }
        if let Some(request) = asks.colour {
            _ = editor.host.open_unless_open(ColorPickerDialog::from_request(request));
        }
        if let Some(id) = asks.choose {
            self.start_editor_from(&mut editor, &id);
        }
        if asks.delete
            && let Some(name) = editor.saved.take()
        {
            self.delete_reading_profile(&name);
            self.save_settings();
            self.start_editor_from(&mut editor, "book-night");
        }
        if asks.save || apply {
            match self.keep_template(&editor, asks.save) {
                Ok(id) => {
                    if apply {
                        self.apply_template(&editor, id);
                        self.save_settings();
                        return;
                    }
                    if let Some(id) = id {
                        self.start_editor_from(&mut editor, &id);
                    }
                    self.save_settings();
                }
                Err(problem) => {
                    editor.problem = Some(problem);
                    self.paper_editor = Some(editor);
                    return;
                }
            }
        }
        if !closed {
            self.paper_editor = Some(editor);
        }
    }

    /// The preview's window: every template as a picture, and a page of the book in the one chosen.
    fn show_paper_preview(&mut self, ui: &mut Ui, mut editor: PaperEditor) {
        let looks = reading::looks(&self.reading_profiles);
        let (mut open, mut choose) = (true, None);
        let buttons = vec![
            FooterButton::new(tl!("Close"), DialogRole::Cancel),
            FooterButton::new(tl!("Use this theme"), DialogRole::Accept).enabled(editor.doc.is_some()),
        ];
        let shown = Dialog::new(tl!("Preview the Paper themes"))
            .resizable(true)
            .overlay(|overlay| overlay.size(WINDOW_SIZE).min_size(WINDOW_MIN_SIZE).body_scroll(false))
            .viewport()
            .remember(SaveKey::new("myapp.paper-preview"))
            .opened(Bind::bound(&mut open))
            .buttons(buttons)
            .show(ui, |ui, _| {
                let room = ui.available_size();
                ui.horizontal_top(|ui| {
                    ui.set_min_height(room.y);
                    ui.allocate_ui_with_layout(vec2(CONTROLS.min(room.x * 0.5), room.y), egui::Layout::top_down(egui::Align::Min), |ui| {
                        egui::ScrollArea::vertical().id_salt("paper-themes").auto_shrink([false, false]).show(ui, |ui| {
                            ui.set_max_width(ui.available_width() - 14.0);
                            choose = super::paper_preview::cards(ui, &looks, &editor.chosen);
                        });
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| editor.page(ui));
                });
            });
        let DialogOutput { closed, picked, .. } = shown.output;
        if let Some(id) = choose {
            self.start_editor_from(&mut editor, &id);
        }
        if picked == Some(1) {
            if let Err(problem) = self.use_reading_profile(&editor.chosen) {
                self.notify(problem);
            }
            self.save_settings();
        } else if closed.is_none() {
            self.paper_editor = Some(editor);
        }
    }

    /// Saves the template as the editor has it: always when `asked`, else only when it is a saved one or no template looks
    /// that way yet. Returns its id.
    fn keep_template(&mut self, editor: &PaperEditor, asked: bool) -> Result<Option<String>, String> {
        let look = editor.look();
        if let Some(old) = &editor.saved {
            self.change_reading_profile(old, &editor.name, look)?;
            return Ok(Some(reading::saved_id(&reading::clean_name(&editor.name))));
        }
        if !asked && let Some(id) = reading::id_of(&self.reading_profiles, look.0, look.1.as_ref()) {
            return Ok(Some(id));
        }
        self.save_reading_profile(&editor.name, look)?;
        Ok(Some(reading::saved_id(&reading::clean_name(&editor.name))))
    }

    fn apply_template(&mut self, editor: &PaperEditor, id: Option<String>) {
        let Some(doc) = editor.doc else { return };
        if let Some(path) = self.session.get(doc).and_then(|d| d.path.clone()) {
            if let Some(id) = id {
                self.remembered_profiles.remember(&path, &id);
            }
            if editor.fixes.is_empty() {
                self.remembered_profiles.fixes.remove(&path);
            } else {
                self.remembered_profiles.fixes.insert(path, editor.fixes.clone());
            }
        }
        self.show_look(doc, editor.look());
    }
}
