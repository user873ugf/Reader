//! Reflow view: the document's text set as one flowing column, in the reader's own font, size, line spacing and
//! column width, coloured by the document's reading profile. A PDF fixes where each letter sits, so its pages can only
//! change colour; this view takes the text out of the pages (the export's reading order, headings and tables) so it
//! can change size without lines running into each other. Pictures sit where they were. Display only: the document
//! never changes. Scanned pages without text show nothing here until OCR gives them text.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Galley, Rect, Ui, vec2};
use myapp_engine::{DocId, Flow};

use craft::ui::contract::{Bind, Entry, Show as _};
use craft::ui::pickers::ComboBox;

use crate::MyAppApp;

/// The family name the serif face is installed under.
const SERIF: &str = "myapp-reflow-serif";

/// The smallest and largest text size, in points.
pub(crate) const MIN_SIZE: u8 = 10;
pub(crate) const MAX_SIZE: u8 = 40;

/// The typeface the reflowed text is set in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReflowFont {
    /// The interface's sans-serif face.
    #[default]
    Sans,
    /// A serif face installed on the computer (Georgia, Times New Roman, DejaVu Serif and the like), read when the
    /// view first needs it; the sans face stands in where the computer has none.
    Serif,
    /// The interface's monospaced face.
    Mono,
}

impl ReflowFont {
    pub(crate) const ALL: [Self; 3] = [Self::Sans, Self::Serif, Self::Mono];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Sans => "sans",
            Self::Serif => "serif",
            Self::Mono => "mono",
        }
    }

    pub(crate) fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.id() == id)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Sans => tl!("Sans-serif"),
            Self::Serif => tl!("Serif"),
            Self::Mono => tl!("Monospaced"),
        }
    }
}

/// How the reflowed text is set: the reader's choice, kept in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ReflowStyle {
    pub font: ReflowFont,
    /// Text size in points, [`MIN_SIZE`] to [`MAX_SIZE`].
    pub size: u8,
    /// Line spacing in hundredths of the text size (100 to 250).
    pub spacing: u16,
    /// The widest the column grows, in points; 0 fills the view.
    pub width: u16,
}

impl Default for ReflowStyle {
    fn default() -> Self {
        Self { font: ReflowFont::Sans, size: 18, spacing: 150, width: 720 }
    }
}

impl ReflowStyle {
    /// The style with every value in its range.
    pub(crate) fn clamped(self) -> Self {
        Self { font: self.font, size: self.size.clamp(MIN_SIZE, MAX_SIZE), spacing: self.spacing.clamp(100, 250), width: self.width.min(4000) }
    }
}

/// The line spacings offered: hundredths and label.
pub(crate) const SPACINGS: [(u16, &str); 5] = [(100, "1.0"), (125, "1.25"), (150, "1.5"), (175, "1.75"), (200, "2.0")];

/// The column widths offered: points and English label.
pub(crate) fn widths() -> [(u16, &'static str); 4] {
    [(520, tl!("Narrow")), (720, tl!("Medium")), (960, tl!("Wide")), (0, tl!("Fill the view"))]
}

/// One tab's reflow view: the text taken out of its document, and where the view is in it.
pub(crate) struct ReflowView {
    flow: Arc<Vec<Flow>>,
    /// The document's edit generation the text was taken at: an edit takes it again.
    generation: u64,
    /// The page whose start the next pass scrolls to.
    scroll_to: Option<usize>,
    /// The page at the top of the view in the last pass.
    pub(crate) top_page: usize,
    /// The scroll offset of the last pass: the top page follows the view only once the reader scrolls.
    offset: Option<f32>,
    laid: Option<Laid>,
    pictures: HashMap<usize, Option<egui::TextureHandle>>,
}

/// The parts set for one style, width and colour, top to bottom.
struct Laid {
    /// Style, column width, pixels per point, colours and the number of installed faces (a change of the fonts lays
    /// the text out again).
    key: (ReflowStyle, u32, u32, [u8; 8], usize),
    parts: Vec<Part>,
    height: f32,
}

struct Part {
    y: f32,
    height: f32,
    kind: PartKind,
}

enum PartKind {
    Text(Arc<Galley>),
    /// A page's start: its number line.
    Page(usize, Arc<Galley>),
    /// The picture at this index of the flow, drawn this size.
    Picture(usize, egui::Vec2),
}

impl ReflowView {
    fn new(flow: Vec<Flow>, generation: u64, page: usize) -> Self {
        Self { flow: Arc::new(flow), generation, scroll_to: Some(page), top_page: page, offset: None, laid: None, pictures: HashMap::new() }
    }

    /// How many paragraphs and tables the text has: none for pages without text.
    pub(crate) fn text_parts(&self) -> usize {
        self.flow.iter().filter(|f| matches!(f, Flow::Para { .. } | Flow::Table(_))).count()
    }

    /// The reflowed text as plain lines, for the automation interface: headings marked with `#`.
    pub(crate) fn plain_text(&self) -> String {
        let mut out = String::new();
        for part in self.flow.iter() {
            match part {
                Flow::Para { runs, level } => {
                    if *level > 0 {
                        out.push_str(&"#".repeat(usize::from(*level)));
                        out.push(' ');
                    }
                    runs.iter().for_each(|r| out.push_str(&r.text));
                    out.push('\n');
                }
                Flow::Table(rows) => rows.iter().for_each(|row| {
                    out.push_str(&row.join(" | "));
                    out.push('\n');
                }),
                Flow::Image { .. } | Flow::Page(_) => {}
            }
        }
        out
    }
}

impl MyAppApp {
    /// Whether the active tab shows its reflowed text.
    pub(crate) fn reflow_on(&self) -> bool {
        self.active.and_then(|i| self.views.get(i)).is_some_and(|v| v.reflow.is_some())
    }

    /// Shows the active tab's text reflowed, starting at its current page, or its pages again at the page the text was
    /// at. Says so when the document has no text to reflow.
    pub fn set_reflow(&mut self, on: bool) -> Result<(), String> {
        let Some(index) = self.active.filter(|&i| i < self.views.len()) else { return Err("open a document first".into()) };
        if !on {
            if let Some(reflow) = self.views[index].reflow.take() {
                self.views[index].go_to_page(reflow.top_page);
            }
            return Ok(());
        }
        if self.views[index].reflow.is_some() {
            return Ok(());
        }
        let id = self.views[index].id;
        let Some(doc) = self.session.get(id) else { return Err("the document is not open".into()) };
        let view = ReflowView::new(doc.reflow(), doc.edit_generation(), self.views[index].current());
        if view.text_parts() == 0 {
            self.notify(tl!("This document has no text to reflow. If it is scanned, recognize its text first (Scan & OCR)."));
        }
        self.views[index].reflow = Some(view);
        Ok(())
    }

    /// The active tab's reflowed text (headings marked with `#`) and the page at the top of the view, while the reflow
    /// view shows.
    pub fn reflow_state(&self) -> Option<(String, usize)> {
        let reflow = self.active.and_then(|i| self.views.get(i))?.reflow.as_ref()?;
        Some((reflow.plain_text(), reflow.top_page))
    }

    pub(crate) fn toggle_reflow(&mut self) {
        let on = !self.reflow_on();
        if let Err(e) = self.set_reflow(on) {
            self.notify(e);
        }
    }

    /// Changes the reflowed text's size by `steps` points, within its range.
    pub(crate) fn step_reflow_size(&mut self, steps: i16) {
        let size = (i16::from(self.reflow_style.size) + steps).clamp(i16::from(MIN_SIZE), i16::from(MAX_SIZE));
        self.reflow_style.size = u8::try_from(size).unwrap_or(self.reflow_style.size);
    }
}

/// A serif face installed on this computer, read once.
fn serif_face() -> Option<&'static Arc<[u8]>> {
    static FACE: OnceLock<Option<Arc<[u8]>>> = OnceLock::new();
    FACE.get_or_init(|| {
        #[cfg(target_arch = "wasm32")]
        let candidates: &[&str] = &[];
        #[cfg(target_os = "windows")]
        let candidates: &[&str] = &["C:\\Windows\\Fonts\\georgia.ttf", "C:\\Windows\\Fonts\\times.ttf", "C:\\Windows\\Fonts\\cambria.ttc"];
        #[cfg(target_os = "macos")]
        let candidates: &[&str] = &[
            "/System/Library/Fonts/Supplemental/Georgia.ttf",
            "/Library/Fonts/Georgia.ttf",
            "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
        ];
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_arch = "wasm32")))]
        let candidates: &[&str] = &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
            "/usr/share/fonts/TTF/DejaVuSerif.ttf",
            "/usr/share/fonts/dejavu/DejaVuSerif.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
            "/usr/share/fonts/liberation/LiberationSerif-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSerif-Regular.ttf",
            "/usr/share/fonts/noto/NotoSerif-Regular.ttf",
        ];
        candidates.iter().find_map(|path| std::fs::read(path).ok().filter(|bytes| bytes.len() > 1024).map(Arc::from))
    })
    .as_ref()
}

/// Whether this computer has a serif face for the view.
pub(crate) fn serif_available() -> bool {
    serif_face().is_some()
}

/// The family `font` sets text in. The sans family stands in for a serif face the computer lacks.
fn family(_ctx: &egui::Context, font: ReflowFont, bold: bool) -> FontFamily {
    match font {
        ReflowFont::Mono => FontFamily::Monospace,
        ReflowFont::Serif if serif_available() => FontFamily::Name(SERIF.into()),
        _ if bold => FontFamily::Name(craft::ui::fonts::SEMIBOLD.into()),
        _ => FontFamily::Proportional,
    }
}

/// Whether the serif face is installed, installing it when it is not: text set in it waits for the next pass, when
/// the fonts have it. True when the computer has no serif face, which the sans family stands in for.
fn serif_ready(ctx: &egui::Context) -> bool {
    let Some(face) = serif_face() else { return true };
    let family = FontFamily::Name(SERIF.into());
    if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
        return true;
    }
    use egui::epaint::text::{FontData, FontInsert, FontPriority, InsertFontFamily};
    ctx.add_font(FontInsert::new(SERIF, FontData::from_owned(face.to_vec()), vec![InsertFontFamily { family, priority: FontPriority::Highest }]));
    ctx.request_repaint();
    false
}

/// The text and paper colours: the document's reading profile, else the theme's.
fn colours(app: &MyAppApp, id: DocId, ui: &Ui) -> (Color32, Color32) {
    match app.session.reading_colors(id).and_then(|c| c.params) {
        Some(p) => (Color32::from_rgb(p.text[0], p.text[1], p.text[2]), Color32::from_rgb(p.background[0], p.background[1], p.background[2])),
        None => (ui.visuals().text_color(), ui.visuals().extreme_bg_color),
    }
}

/// Appends `text` in `format`, its letters the format's face lacks (a serif face read from the computer may have no
/// box-drawing or symbol letters) in the interface face, which falls back to every face the app has.
fn append_drawable(ctx: &egui::Context, job: &mut LayoutJob, text: &str, format: TextFormat) {
    if matches!(format.font_id.family, FontFamily::Proportional | FontFamily::Monospace) {
        job.append(text, 0.0, format);
        return;
    }
    let fallback = TextFormat { font_id: FontId::new(format.font_id.size, FontFamily::Proportional), ..format.clone() };
    let drawable = |c: char| c.is_whitespace() || ctx.fonts_mut(|f| f.has_glyph(&format.font_id, c));
    let mut start = 0;
    let mut own = true;
    for (i, c) in text.char_indices() {
        let here = drawable(c);
        if here != own && i > start {
            job.append(&text[start..i], 0.0, if own { format.clone() } else { fallback.clone() });
            start = i;
        }
        own = here;
    }
    if start < text.len() {
        job.append(&text[start..], 0.0, if own { format } else { fallback });
    }
}

/// Lays out the flow's parts for a column `width` points wide.
fn lay_out(ui: &Ui, flow: &[Flow], style: ReflowStyle, width: f32, ink: Color32) -> (Vec<Part>, f32) {
    let ctx = ui.ctx();
    let size = f32::from(style.size);
    let spacing = f32::from(style.spacing) / 100.0;
    let gap = size * 0.7;
    let weak = ink.gamma_multiply(0.55);
    let mut parts = Vec::new();
    let mut y = 0.0;
    let push = |parts: &mut Vec<Part>, y: &mut f32, kind: PartKind, height: f32, after: f32| {
        parts.push(Part { y: *y, height, kind });
        *y += height + after;
    };
    for (i, item) in flow.iter().enumerate() {
        match item {
            Flow::Page(n) => {
                let mut job = LayoutJob::simple_singleline(
                    crate::i18n::fmt(tl!("Page {n}"), &[("n", &(n + 1).to_string())]),
                    FontId::new((size * 0.7).max(9.0), FontFamily::Proportional),
                    weak,
                );
                job.halign = egui::Align::Center;
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                let height = galley.size().y;
                push(&mut parts, &mut y, PartKind::Page(*n, galley), height, gap);
            }
            Flow::Para { runs, level } => {
                let scale = match level {
                    1 => 1.6,
                    2 => 1.3,
                    _ => 1.0,
                };
                let mut job = LayoutJob::default();
                job.wrap.max_width = width;
                for run in runs {
                    let bold = run.bold || *level > 0;
                    let font = FontId::new(size * scale, family(ctx, style.font, bold));
                    let format = TextFormat {
                        font_id: font,
                        color: ink,
                        italics: run.italic,
                        line_height: Some(size * scale * spacing),
                        ..Default::default()
                    };
                    append_drawable(ctx, &mut job, &run.text, format);
                }
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                let height = galley.size().y;
                push(&mut parts, &mut y, PartKind::Text(galley), height, gap * if *level > 0 { 0.8 } else { 1.0 });
            }
            Flow::Table(rows) => {
                let mut job = LayoutJob::default();
                job.wrap.max_width = width;
                let format = TextFormat { font_id: FontId::new(size * 0.9, family(ctx, style.font, false)), color: ink, ..Default::default() };
                let text = rows.iter().map(|row| row.join("  ·  ")).collect::<Vec<_>>().join("\n");
                append_drawable(ctx, &mut job, &text, format);
                let galley = ctx.fonts_mut(|f| f.layout_job(job));
                let height = galley.size().y;
                push(&mut parts, &mut y, PartKind::Text(galley), height, gap);
            }
            Flow::Image { size: [w, h], .. } => {
                // A picture keeps its size on the page, narrowed to the column.
                let (w, h) = (*w as f32, *h as f32);
                if !(w.is_finite() && h.is_finite() && w > 1.0 && h > 1.0) {
                    continue;
                }
                let scale = (width / w).min(1.0);
                let drawn = vec2(w * scale, h * scale);
                push(&mut parts, &mut y, PartKind::Picture(i, drawn), drawn.y, gap);
            }
        }
    }
    (parts, y)
}

/// The picture at `index` of the flow as a texture, decoded once.
fn picture(view: &mut ReflowView, ctx: &egui::Context, index: usize) -> Option<egui::TextureHandle> {
    view.pictures
        .entry(index)
        .or_insert_with(|| {
            let Some(Flow::Image { bytes, .. }) = view.flow.get(index) else { return None };
            let image = craft_image_codecs::decode(bytes).ok()?;
            let size = [usize::try_from(image.width()).ok()?, usize::try_from(image.height()).ok()?];
            let colour = egui::ColorImage::from_rgba_unmultiplied(size, &image.to_rgba8());
            Some(ctx.load_texture(format!("myapp.reflow.picture.{index}"), colour, egui::TextureOptions::LINEAR))
        })
        .clone()
}

/// Draws tab `index`'s reflowed text in `rect`, with its bar of text controls on top.
pub(crate) fn show(app: &mut MyAppApp, index: usize, rect: Rect, ui: &mut Ui) {
    let Some(id) = app.views.get(index).map(|v| v.id) else { return };
    // An edit takes the text again, at the page the view was at.
    let generation = app.session.get(id).map(myapp_engine::Document::edit_generation);
    if let (Some(generation), Some(doc)) = (generation, app.session.get(id))
        && app.views[index].reflow.as_ref().is_some_and(|r| r.generation != generation)
    {
        let top = app.views[index].reflow.as_ref().map_or(0, |r| r.top_page);
        app.views[index].reflow = Some(ReflowView::new(doc.reflow(), generation, top));
    }
    let (ink, paper) = colours(app, id, ui);
    ui.painter().rect_filled(rect, 0.0, paper);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(8.0)).id_salt(("myapp.reflow", id)));
    let style = app.reflow_style.clamped();
    let room = ui.available_rect_before_wrap();
    // The column leaves room each side for the floating quick toolbar in the page area's margin.
    let margin = 64.0;
    let width = match style.width {
        0 => room.width() - 2.0 * margin,
        w => f32::from(w).min(room.width() - 2.0 * margin),
    }
    .max(120.0);
    // The bar of text controls starts where the column does.
    controls(app, &mut ui, ((room.width() - width) / 2.0).max(0.0));
    ui.add_space(6.0);
    let ppp = ui.ctx().pixels_per_point();
    let colour_key = [ink.r(), ink.g(), ink.b(), ink.a(), paper.r(), paper.g(), paper.b(), paper.a()];
    if style.font == ReflowFont::Serif && !serif_ready(ui.ctx()) {
        return;
    }
    let faces = ui.ctx().fonts(|f| f.definitions().font_data.len());
    let key = (style, width.round() as u32, (ppp * 100.0).round() as u32, colour_key, faces);
    let Some(view) = app.views[index].reflow.as_mut() else { return };
    if view.laid.as_ref().is_none_or(|laid| laid.key != key) {
        let (parts, height) = lay_out(&ui, &view.flow, style, width, ink);
        // A new layout keeps the reader on the page they were reading.
        view.scroll_to = view.scroll_to.or(Some(view.top_page));
        view.laid = Some(Laid { key, parts, height });
    }
    let target_page = view.scroll_to.take();
    let target = target_page.and_then(|page| {
        let laid = view.laid.as_ref()?;
        laid.parts.iter().find(|p| matches!(p.kind, PartKind::Page(n, _) if n == page)).map(|p| p.y)
    });
    if let Some(page) = target_page {
        // A jump is not a scroll by the reader: keep the page it went to
        // until the reader moves the view again.
        view.top_page = page;
        view.offset = None;
    }
    let mut area = egui::ScrollArea::vertical().id_salt(("myapp.reflow.scroll", id)).auto_shrink([false, false]);
    if let Some(y) = target {
        area = area.vertical_scroll_offset(y);
    }
    let ctx = ui.ctx().clone();
    area.show_viewport(&mut ui, |ui, viewport| {
        let Some(laid) = view.laid.as_ref() else { return };
        let left = ui.max_rect().left() + ((ui.max_rect().width() - width) / 2.0).max(0.0);
        let top = ui.max_rect().top();
        // Room under the text lets its last page scroll to the top too.
        ui.set_min_height(laid.height + viewport.height());
        let mut top_page = None;
        let mut pictures = Vec::new();
        for part in &laid.parts {
            if let PartKind::Page(n, _) = part.kind
                && part.y <= viewport.min.y + 1.0
            {
                top_page = Some(n);
            }
            if part.y + part.height < viewport.min.y || part.y > viewport.max.y {
                continue;
            }
            let at = Rect::from_min_size(egui::pos2(left, top + part.y), vec2(width, part.height));
            match &part.kind {
                PartKind::Text(galley) => {
                    ui.put(at, egui::Label::new(Arc::clone(galley)).selectable(true).wrap_mode(egui::TextWrapMode::Wrap));
                }
                PartKind::Page(_, galley) => {
                    ui.put(at, egui::Label::new(Arc::clone(galley)));
                }
                PartKind::Picture(i, size) => pictures.push((*i, Rect::from_min_size(at.min, *size))),
            }
        }
        for (i, at) in pictures {
            match picture(view, &ctx, i) {
                Some(texture) => {
                    ui.put(at, egui::Image::new(&texture).fit_to_exact_size(at.size()).alt_text(tl!("Picture from the page")));
                }
                None => {
                    ui.painter().rect_stroke(at, 2.0, egui::Stroke::new(1.0, ink.gamma_multiply(0.3)), egui::StrokeKind::Inside);
                }
            }
        }
        let scrolled = view.offset.is_some_and(|before| (before - viewport.min.y).abs() > 0.5);
        if scrolled && target.is_none() {
            view.top_page = top_page.unwrap_or(view.top_page);
        }
        view.offset = Some(viewport.min.y);
    });
}

/// The bar over the text: back to the pages, the text size and the typeface.
fn controls(app: &mut MyAppApp, ui: &mut Ui, indent: f32) {
    ui.horizontal(|ui| {
        ui.add_space(indent);
        if ui.button(tl!("Show pages")).on_hover_text(tl!("Leave the reflow view at the page you are reading")).clicked() {
            app.toggle_reflow();
        }
        ui.separator();
        let size = app.reflow_style.size;
        let smaller = ui.add_enabled(size > MIN_SIZE, egui::Button::new("A−")).on_hover_text(tl!("Smaller text"));
        smaller.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, size > MIN_SIZE, tl!("Smaller text")));
        if smaller.clicked() {
            app.step_reflow_size(-1);
        }
        ui.label(crate::i18n::fmt(tl!("{size} pt"), &[("size", &size.to_string())]));
        let larger = ui.add_enabled(size < MAX_SIZE, egui::Button::new("A+")).on_hover_text(tl!("Larger text"));
        larger.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, size < MAX_SIZE, tl!("Larger text")));
        if larger.clicked() {
            app.step_reflow_size(1);
        }
        ui.separator();
        let entries: Vec<Entry<String>> = ReflowFont::ALL.iter().map(|f| Entry::new(f.id().to_owned(), f.label())).collect();
        let mut value = app.reflow_style.font.id().to_owned();
        ComboBox::new(tl!("Typeface"), Bind::bound(&mut value), &entries).show(ui);
        let font = ReflowFont::parse(&value).unwrap_or(app.reflow_style.font);
        app.reflow_style.font = font;
        if font == ReflowFont::Serif && !serif_available() {
            ui.label(tl!("No serif font was found on this computer; the sans-serif one is used."));
        }
    });
}
