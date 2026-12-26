//! The Paper template editor: how the text of a book's pages is set, beside a real page of the open book set that way.
//! Nothing outside the window changes until Apply or Save. A press on a paragraph of the preview corrects what it is taken
//! for (a heading, a header, a note…), for it alone or for all set like it.

use std::sync::Arc;

use craft::color_ui::ui::SwatchPalette;
use craft::host::queue::{JobQueue, Priority};
use craft::theme::TypeRole;
use craft::theme::color::Srgba;
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Props as _, SaveKey, Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, DialogOutput};
use craft::ui::display::{Shade, Text};
use craft::ui::form::SliderField;
use craft::ui::pickers::Select;
use craft::ui::runtime::env::{Env, Label};
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::text::TextField;
use egui::{Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use myapp_engine::DocId;
use myapp_engine::paper::{Paper, PaperPage, PaperSource, SERIF};
use myapp_engine::paper_text::{Align, Content, Fix, Look, MARGINS, PaperText, Reason, Role, SIZES, Sheet, Squeeze};
use myapp_render::{PageRenderer, ReadingColors, ReadingParams, RenderConfig, RenderRequest};

use crate::MyAppApp;
use crate::colour_picker::PickerHost;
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
    }
}

/// Why a page keeps its own layout.
fn why_kept(reason: Reason) -> &'static str {
    match reason {
        Reason::NoText => tl!("This page has no text to set: a picture, or a scan. Recognise its text first with Scan & OCR."),
        Reason::Columns => tl!("This page keeps its own layout: its text stands in columns."),
        Reason::Behind => tl!("This page keeps its own layout: its text is part of a drawing."),
        Reason::Script => tl!("This page keeps its own layout: it is mostly formulas or special characters."),
        Reason::Full => tl!("This page keeps its own layout: its text would not fit. Try a smaller size."),
        Reason::Turned => tl!("This page keeps its own layout: it is turned."),
        Reason::Unread => tl!("This page keeps its own layout: its text can't be read whole."),
    }
}

fn srgba(c: Rgb8) -> Srgba {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    Srgba::rgb(r, g, b)
}

fn rgb8(c: Srgba) -> Rgb8 {
    [c.r, c.g, c.b].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

const PAPERS: [(&str, Rgb8); 8] = [
    ("White", [0xff, 0xff, 0xff]),
    ("Ivory", [0xf6, 0xf1, 0xe6]),
    ("Sepia", [0xf4, 0xec, 0xd8]),
    ("Light gray", [0xe4, 0xe4, 0xe4]),
    ("Mist", [0xc1, 0xc4, 0xc9]),
    ("Dark gray", [0x2b, 0x2b, 0x2d]),
    ("Graphite", [0x1e, 0x1e, 0x1f]),
    ("Black", [0x00, 0x00, 0x00]),
];
const INKS: [(&str, Rgb8); 8] = [
    ("Black", [0x00, 0x00, 0x00]),
    ("Dark ink", [0x2a, 0x26, 0x22]),
    ("Brown", [0x5b, 0x46, 0x36]),
    ("Gray", [0x7a, 0x7a, 0x7a]),
    ("Light gray", [0xd6, 0xd3, 0xcd]),
    ("White", [0xff, 0xff, 0xff]),
    ("Blue", [0x4a, 0x7f, 0xb5]),
    ("Copper", [0xb8, 0x73, 0x4a]),
];

/// A row of colours with the app's picker behind "Other colour…".
fn colours(
    ui: &mut Ui,
    label: &str,
    now: Option<Rgb8>,
    key: &str,
    swatches: &[(&'static str, Rgb8)],
    ask: &mut Option<ColorRequest>,
) -> Option<Rgb8> {
    let named: Vec<(Label, Srgba)> = swatches.iter().map(|(name, c)| (Label::from(tl!(name).to_string()), srgba(*c))).collect();
    let mut value = now.map(srgba);
    Text::new(label.to_owned()).show(ui);
    let out = SwatchPalette::optional(Label::from(label.to_owned()), Bind::bound(&mut value), &named).other(key, tl!("Other colour…")).show(ui);
    if out.pick_color.is_some() {
        *ask = out.pick_color;
    }
    out.picked.map(rgb8)
}

/// A slider over a value kept as `f32`.
fn slider(ui: &mut Ui, key: &str, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, (step, decimals, unit): (f64, usize, &str)) {
    let mut now = f64::from(*value);
    let range = f64::from(*range.start())..=f64::from(*range.end());
    let field = SliderField::new(label.to_owned(), Bind::bound(&mut now), range).id_salt(key).step(step).typed_decimals(decimals);
    if unit.is_empty() {
        field.show(ui)
    } else {
        field.unit(unit.to_owned()).show(ui)
    };
    if (now - f64::from(*value)).abs() > 1e-4 {
        *value = now as f32;
    }
}

/// Chooses a typeface by its family's name; `own` is the entry of the empty name.
fn typeface(ui: &mut Ui, key: &str, label: &str, own: &str, now: &mut String) {
    let mut entries =
        vec![Entry::new(String::new(), own.to_owned()), Entry::new(SERIF.to_owned(), tl!("Book serif (Georgia or the nearest)").to_owned())];
    let listed = crate::typeface::installed(ui.ctx());
    entries.extend(listed.iter().flat_map(|names| names.iter()).map(|name| Entry::new(name.clone(), name.clone())));
    if !entries.iter().any(|e| e.value().is_some_and(|v| v == now)) {
        entries.push(Entry::new(now.clone(), now.clone()));
    }
    Text::new(label.to_owned()).show(ui);
    Select::new(label.to_owned(), Bind::bound(now), &entries).id_salt(key).searchable().list_width(300.0).show(ui);
}

fn alignment(ui: &mut Ui, key: &str, now: &mut Align) {
    let entries: Vec<Entry<Align>> = Align::ALL.iter().map(|a| Entry::new(*a, align_name(*a))).collect();
    Text::new(tl!("Alignment")).show(ui);
    Select::new(tl!("Alignment"), Bind::bound(now), &entries).id_salt(key).show(ui);
}

fn heading(ui: &mut Ui, text: &'static str) {
    ui.add_space(10.0);
    Text::new(text).role(TypeRole::BodyStrong).show(ui);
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
        self.plain = self.preview && text.is_none();
        self.text = text.unwrap_or_else(|| PaperText { face: SERIF.to_owned(), ..PaperText::default() });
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
        let doc = self.doc.and_then(|id| app.session.get(id)).map(|doc| (doc.display.clone(), doc.password.clone()));
        let Some((bytes, password)) = doc.or_else(|| Some((self.sample.clone()?, None))) else { return };
        let source = self.source.clone();
        self.jobs.submit((), Priority::VISIBLE, move |_| preview(asked, source, bytes, password.as_deref()));
    }

    /// The controls: the template, the page, the text, and each part's look.
    fn controls(&mut self, ui: &mut Ui, listed: &[(String, String)], asks: &mut Asks) {
        let entries: Vec<Entry<String>> = listed.iter().map(|(id, label)| Entry::new(id.clone(), label.clone())).collect();
        let mut chosen = self.chosen.clone();
        Text::new(tl!("Template")).role(TypeRole::BodyStrong).show(ui);
        Select::new(tl!("Template"), Bind::bound(&mut chosen), &entries).searchable().show(ui);
        if chosen != self.chosen {
            asks.choose = Some(chosen);
        }
        Text::new(tl!("Name")).show(ui);
        TextField::new(tl!("Name"), Bind::bound(&mut self.name)).limit(reading::MAX_NAME_CHARS).show(ui);
        ui.horizontal_wrapped(|ui| {
            let save = if self.saved.is_some() { tl!("Save changes") } else { tl!("Save as new") };
            asks.save |= Button::new(save).show(ui).clicks > 0;
            if self.saved.is_some() {
                if Button::new(tl!("Duplicate")).show(ui).clicks > 0 {
                    self.saved = None;
                    self.name = crate::i18n::fmt(tl!("{name} copy"), &[("name", &self.name)]);
                }
                asks.delete |= Button::new(tl!("Delete")).show(ui).clicks > 0;
            }
        });
        if let Some(problem) = &self.problem {
            Text::new(problem.clone()).show(ui);
        }

        heading(ui, tl!("Page"));
        if let Some(c) = colours(ui, tl!("Page background"), Some(self.paper), "paper.ground", &PAPERS, &mut asks.colour) {
            self.paper = c;
        }
        if let Some(c) = colours(ui, tl!("Text colour"), Some(self.ink), "paper.ink", &INKS, &mut asks.colour) {
            self.ink = c;
        }
        let mut own = self.text.margins.is_none();
        Checkbox::new(Bind::bound(&mut own)).label(tl!("The book's own margins")).show(ui);
        if own {
            self.text.margins = None;
        } else {
            let margins = self.text.margins.get_or_insert([54.0; 4]);
            for ((value, label), key) in margins
                .iter_mut()
                .zip([tl!("Top margin"), tl!("Right margin"), tl!("Bottom margin"), tl!("Left margin")])
                .zip(["mt", "mr", "mb", "ml"])
            {
                slider(ui, key, label, value, MARGINS, (2.0, 0, "pt"));
            }
        }

        heading(ui, tl!("Text"));
        typeface(ui, "paper-face", tl!("Typeface"), tl!("Inter (MyApp's own)"), &mut self.text.face);
        slider(ui, "size", tl!("Text size"), &mut self.text.body.size, SIZES, (1.0, 0, "%"));
        slider(ui, "line", tl!("Line spacing"), &mut self.text.line, PaperText::LINES, (0.05, 2, "×"));
        slider(ui, "word", tl!("Space between words"), &mut self.text.word, PaperText::WORDS, (1.0, 0, "%"));
        slider(ui, "para", tl!("Space between paragraphs"), &mut self.text.paragraph, PaperText::PARAGRAPHS, (5.0, 0, "%"));
        slider(ui, "indent", tl!("First line indent"), &mut self.text.indent, PaperText::INDENTS, (10.0, 0, "%"));
        alignment(ui, "body-align", &mut self.text.body.align);

        heading(ui, tl!("Parts of the page"));
        let parts: Vec<Entry<Role>> = Role::STYLED.iter().map(|r| Entry::new(*r, role_name(*r))).collect();
        Select::new(tl!("Part"), Bind::bound(&mut self.part), &parts).id_salt("part").show(ui);
        let part = self.part;
        let look = self.text.look_mut(part);
        let mut shown = !look.hidden;
        Checkbox::new(Bind::bound(&mut shown)).label(tl!("Show it on the page")).show(ui);
        look.hidden = !shown;
        ui.push_id(part.id(), |ui| part_look(ui, look, asks));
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
            (None, Ok(set)) => match set.squeeze {
                Squeeze::None if self.preview => String::new(),
                Squeeze::None => tl!("Press a paragraph to say what it is.").to_owned(),
                Squeeze::Spacing => tl!("Lines stand closer here, so the page keeps its text.").to_owned(),
                Squeeze::Margins => tl!("Lines and margins are smaller here, so the page keeps its text.").to_owned(),
                Squeeze::Type(share) => {
                    crate::i18n::fmt(tl!("The text is at {n}% here, so the page keeps its text."), &[("n", &(share * 100.0).round().to_string())])
                }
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
                self.part = block.role;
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
        if role != block.role {
            let key = if self.all_alike { block.like.clone() } else { block.own.clone() };
            // What was said of this one alone gives way to what is said of all like it.
            let own = block.own.clone();
            self.fixes.retain(|f| f.key != key && f.key != own);
            self.fixes.push(Fix { key, role });
            if self.fixes.len() > reading::MAX_FIXES {
                self.fixes.remove(0);
            }
            self.part = role;
        }
        if !self.fixes.is_empty() && Button::new(tl!("Undo every correction in this book")).show(ui).clicks > 0 {
            self.fixes.clear();
        }
    }
}

/// The look of one part: its typeface, size, weight, colour and alignment.
fn part_look(ui: &mut Ui, look: &mut Look, asks: &mut Asks) {
    typeface(ui, "part-face", tl!("Typeface of this part"), tl!("As the text"), &mut look.face);
    slider(ui, "part-size", tl!("Size of this part"), &mut look.size, SIZES, (1.0, 0, "%"));
    Checkbox::new(Bind::bound(&mut look.bold)).label(tl!("Bold")).show(ui);
    Checkbox::new(Bind::bound(&mut look.italic)).label(tl!("Italic")).show(ui);
    let mut own = look.color.is_none();
    Checkbox::new(Bind::bound(&mut own)).label(tl!("The colour of the text")).show(ui);
    if own {
        look.color = None;
    } else {
        look.color.get_or_insert(INKS[7].1);
        if let Some(c) = colours(ui, tl!("Colour of this part"), look.color, "paper.part", &INKS, &mut asks.colour) {
            look.color = Some(c);
        }
    }
    alignment(ui, "part-align", &mut look.align);
}

/// Sets and draws the page `asked`, reading the document first when `source` doesn't hold it.
fn preview(asked: Asked, source: Option<Arc<PaperSource>>, bytes: Arc<Vec<u8>>, password: Option<&str>) -> Drawn {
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
    let source = match source.map_or_else(|| PaperSource::read(bytes, password).map(Arc::new), Ok) {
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
        let buttons = vec![
            FooterButton::new(tl!("Cancel"), DialogRole::Cancel),
            FooterButton::new(tl!("Apply to this book"), DialogRole::Accept).enabled(editor.doc.is_some()),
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
        let DialogOutput { closed, picked, .. } = shown.output;
        let (apply, closed) = (picked == Some(1), closed.is_some());
        if let Some(request) = asks.colour {
            let key = request.key.clone();
            self.open_colour_picker(PickerHost::App, request, move |app, _, colour| {
                let Some(editor) = app.paper_editor.as_mut() else { return };
                let colour = rgb8(colour);
                match key.as_str() {
                    "paper.ground" => editor.paper = colour,
                    "paper.ink" => editor.ink = colour,
                    _ => {
                        let part = editor.part;
                        editor.text.look_mut(part).color = Some(colour);
                    }
                }
            });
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
