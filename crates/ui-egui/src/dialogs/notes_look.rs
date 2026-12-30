//! The look of notes: the colours, the type, each kind of block and the page a note is exported to, beside the pages the
//! open note makes that way. Nothing outside the window changes until Apply; a look can be saved as a template.

use std::sync::Arc;

use craft::color_ui::ui::ColorPickerDialog;
use craft::host::queue::{JobQueue, Priority};
use craft::theme::ControlSize;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, DialogHost, DialogOutput};
use craft::ui::display::{Shade, Text};
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::text::TextField;
use egui::{Rect, Sense, StrokeKind, Ui, pos2, vec2};
use myapp_render::{PageRenderer, RenderConfig, RenderRequest};

use super::paper_editor::controls::{INKS, PAPERS, colours, own_colour};
use super::preferences::look::typeface_select;
use super::studio::{self, Section, chips, choice, group, row, slider, toggle, wide};
use crate::MyAppApp;
use crate::notes::print::{self, Asked};
use crate::notes::style::{
    Around, MAX_TEMPLATE_NAME, MAX_TEMPLATES, NoteAlign, NoteBorder, NotePart, NoteTemplate, NoteWeight, PAGES, PageNumbers, PartLook, templates,
};
use crate::notes::{Notes, NotesStyle};

/// Pixels to a point in the preview's pictures.
const SHARPNESS: f32 = 1.6;

type Rgb8 = [u8; 3];

/// The pages of a note as they are exported, one of them drawn.
struct Drawn {
    key: (u64, usize),
    bytes: Arc<Vec<u8>>,
    pages: usize,
    picture: Option<egui::ColorImage>,
    problem: Option<String>,
}

/// What the options of the window are filed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoteSection {
    Template,
    Colours,
    Text,
    Page,
    Blocks,
    Screen,
}

fn sections() -> [Section<NoteSection>; 6] {
    let of = |id, label, icon, about| Section { id, label, icon, about };
    [
        of(NoteSection::Template, tl!("Template"), "layout-template", tl!("Start from a ready look, then name and save your own.")),
        of(NoteSection::Colours, tl!("Colours"), "palette", tl!("The colours of the page, of what is around it, and of the words.")),
        of(NoteSection::Text, tl!("Text"), "type", tl!("The type of all notes. The size of the words is on the note's toolbar.")),
        of(NoteSection::Page, tl!("Page"), "file-text", tl!("The sheet a note is written on and exported to: its size, margins and number.")),
        of(NoteSection::Blocks, tl!("Blocks"), "layers", tl!("The look of one kind of block alone: a heading, a quote, a list.")),
        of(NoteSection::Screen, tl!("On screen"), "panel-right", tl!("How the note sits in its panel. It changes nothing in the exported file.")),
    ]
}

/// The window while it is open.
pub(crate) struct NotesLook {
    /// The colour picker, run inside this window.
    host: DialogHost,
    style: NotesStyle,
    /// The colour of what is chosen in a note.
    selection: Option<Rgb8>,
    name: String,
    /// The category of options shown.
    section: NoteSection,
    part: NotePart,
    /// The page shown.
    page: usize,
    drawn: Option<Drawn>,
    texture: Option<egui::TextureHandle>,
    jobs: JobQueue<(), Drawn>,
    problem: Option<String>,
}

fn sample() -> String {
    let long = tl!(
        "A paragraph of a note is as wide as the page leaves it, and its lines are as far apart as you set them. What you write here goes to the PDF just as you see it."
    );
    let mut text = format!(
        "# {}\n{long} {long}\n\n## {}\n- {}\n- {}\n- [x] {}\n\n> {}\n\n> [!note] {}\n> {}\n\n",
        tl!("Heading 1"),
        tl!("Heading 2"),
        tl!("Bulleted list"),
        tl!("Bulleted list"),
        tl!("To-do list"),
        tl!("Quote"),
        tl!("Callout box"),
        tl!("An ordinary line with **bold**, *italic* and ==marked== words.")
    );
    text.push_str(&format!(
        "| {} | {} |\n| --- | --- |\n| 1 | 2 |\n\n```\nfn main() {{}}\n```\n\n### {}\n{long}\n",
        tl!("Table"),
        tl!("Text"),
        tl!("Heading 3")
    ));
    text
}

/// Lays the note out again unless `made` holds it, and draws its page.
fn preview(asked: &Asked, (key, page): (u64, usize), made: Option<Arc<Vec<u8>>>) -> Drawn {
    let failed = |problem: String| Drawn { key: (key, page), bytes: Arc::default(), pages: 1, picture: None, problem: Some(problem) };
    let bytes = match made.map_or_else(|| print::pdf(asked), Ok) {
        Ok(bytes) => bytes,
        Err(problem) => return failed(problem),
    };
    let mut renderer = PageRenderer::new(bytes.clone(), RenderConfig::default().on_screen());
    let pages = renderer.page_count().max(1);
    let out = renderer.render(RenderRequest { page: page.min(pages - 1), scale: SHARPNESS, ..Default::default() });
    let size = [out.width as usize, out.height as usize];
    let picture = (out.error.is_none() && size[0] * size[1] > 0).then(|| egui::ColorImage::from_rgba_premultiplied(size, &out.rgba));
    Drawn { key: (key, page), bytes, pages, picture, problem: out.error }
}

impl NotesLook {
    /// Whether the preview is being drawn.
    pub(crate) fn pending(&self) -> bool {
        self.jobs.contains(&())
    }

    /// Takes what the job drew, and asks for the page as it is now.
    fn draw(&mut self, app: &MyAppApp, ctx: &egui::Context) {
        while let Some(done) = self.jobs.try_recv() {
            let mut drawn = done.result;
            if let Some(picture) = drawn.picture.take() {
                self.texture = Some(ctx.load_texture("note-preview", picture, egui::TextureOptions::LINEAR));
            }
            self.page = self.page.min(drawn.pages - 1);
            self.drawn = Some(drawn);
        }
        let style = self.style.clamped().ready(ctx);
        // Until a typeface's files are read the page would show another.
        let key = (style.key(), self.page);
        if self.jobs.contains(&()) || self.drawn.as_ref().is_some_and(|d| d.key == key) {
            return;
        }
        let open = app.notes.open.as_ref().filter(|o| o.ready() && !o.text.trim().is_empty());
        let text = open.map_or_else(sample, |o| o.text.clone());
        let title = open.and_then(|o| Some(o.file.as_deref()?.file_stem()?.to_string_lossy().into_owned()));
        let asked = Asked {
            text,
            title: title.unwrap_or_else(|| tl!("The note's name").to_owned()),
            style,
            file: open.and_then(|o| o.file.clone()),
            page: app.page_inks(),
            citations: app.notes.export_citations,
            fonts: ctx.fonts(|fonts| fonts.definitions().clone()),
        };
        let made = self.drawn.as_ref().filter(|d| d.key.0 == key.0 && d.problem.is_none()).map(|d| d.bytes.clone());
        self.jobs.submit((), Priority::VISIBLE, move |_| preview(&asked, key, made));
    }

    /// The note's exported page, and the note on screen around it.
    fn pages(&mut self, ui: &mut Ui) {
        let count = self.drawn.as_ref().map_or(1, |d| d.pages);
        ui.horizontal(|ui| {
            if Button::new(tl!("Previous page")).enabled(self.page > 0).show(ui).clicks > 0 {
                self.page -= 1;
            }
            let at = [("n", &*(self.page + 1).to_string()), ("count", &*count.to_string())];
            Text::new(crate::i18n::fmt(tl!("Page {n} of {count}"), &at)).show(ui);
            if Button::new(tl!("Next page")).enabled(self.page + 1 < count).show(ui).clicks > 0 {
                self.page += 1;
            }
        });
        Text::new(tl!("The page as it is exported to PDF.")).shade(Shade::Muted).show(ui);
        if let Some(problem) = self.drawn.as_ref().and_then(|d| d.problem.clone()) {
            Text::new(problem).show(ui);
        }
        let Some(texture) = &self.texture else {
            Text::new(tl!("Setting the page…")).show(ui);
            return;
        };
        let (room, size) = (ui.available_size(), texture.size_vec2());
        let fit = (room.x / size.x).min((room.y - 4.0) / size.y).clamp(0.05, 1.0);
        let (area, _) = ui.allocate_exact_size(vec2(room.x, size.y * fit), Sense::hover());
        let rect = Rect::from_center_size(area.center(), size * fit);
        ui.painter().image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), egui::Color32::WHITE);
        ui.painter().rect_stroke(rect, 0.0, ui.visuals().widgets.noninteractive.bg_stroke, StrokeKind::Outside);
    }

    /// Takes a colour the picker was confirmed with, for the row of colours `key`.
    fn take_colour(&mut self, key: &str, colour: Rgb8) {
        let look = self.style.looks.of_mut(self.part);
        match key {
            "note.sheet" => self.style.sheet = Some(colour),
            "note.around" => self.style.around_color = colour,
            "note.frame" => self.style.frame_color = Some(colour),
            "note.ink" => self.style.ink = Some(colour),
            "note.link" => self.style.link = Some(colour),
            "note.quote" => self.style.quote = Some(colour),
            "note.selection" => self.selection = Some(colour),
            "note.back" => look.background = Some(colour),
            "note.border" => look.border_color = Some(colour),
            _ => look.color = Some(colour),
        }
    }

    /// The options of the category chosen.
    fn controls(&mut self, ui: &mut Ui, saved: &[NoteTemplate], ask: &mut Option<ColorRequest>) -> Option<Kept> {
        match self.section {
            NoteSection::Template => return self.template(ui, saved),
            NoteSection::Colours => self.colour_controls(ui, ask),
            NoteSection::Text => self.text_controls(ui),
            NoteSection::Page => self.page_controls(ui),
            NoteSection::Blocks => self.part_controls(ui, ask),
            NoteSection::Screen => self.screen_controls(ui),
        }
        None
    }

    fn template(&mut self, ui: &mut Ui, saved: &[NoteTemplate]) -> Option<Kept> {
        let mut kept = None;
        group(ui, tl!("Your template"), |ui| {
            row(ui, (tl!("Name"), tl!("What the notes' menu of looks calls it.")), |ui| {
                TextField::new(tl!("Name"), Bind::bound(&mut self.name)).limit(MAX_TEMPLATE_NAME).size(ControlSize::Sm).show(ui)
            });
            wide(ui, (tl!("Keep this look"), tl!("Saved under its name, for any note.")), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if Button::new(tl!("Save as a template")).size(ControlSize::Sm).show(ui).clicks > 0 {
                        kept = Some(Kept::Save);
                    }
                    if saved.iter().any(|t| t.name == self.name.trim()) && Button::new(tl!("Delete")).size(ControlSize::Sm).show(ui).clicks > 0 {
                        kept = Some(Kept::Delete);
                    }
                });
            });
            if let Some(problem) = &self.problem {
                Text::new(problem.clone()).show(ui);
            }
        });
        group(ui, tl!("Start from"), |ui| {
            let all: Vec<NoteTemplate> = templates(saved).collect();
            let size = self.style.size;
            // The size of the words is the note's own: a template leaves it.
            let same = |t: &NoteTemplate| t.style.with_size(size) == self.style;
            let now = all.iter().position(same);
            let entries: Vec<(usize, &str)> = all.iter().enumerate().map(|(at, t)| (at, &*t.name)).collect();
            let mut chosen = now.unwrap_or(usize::MAX);
            chips(ui, tl!("Template"), &mut chosen, &entries);
            if Some(chosen) != now
                && let Some(template) = all.get(chosen)
            {
                self.style = template.style.with_size(size);
                self.name.clone_from(&template.name);
                self.problem = None;
            }
        });
        kept
    }

    /// The colours of the page the note is written on, of what is around it, and of its words.
    fn colour_controls(&mut self, ui: &mut Ui, ask: &mut Option<ColorRequest>) {
        let style = &mut self.style;
        group(ui, tl!("Page and background"), |ui| {
            let line = (tl!("The page in the theme's colour"), tl!("Colour of the page you write on"), "note.sheet");
            own_colour(ui, line, &mut style.sheet, PAPERS[1].1, &PAPERS, ask);
            let says = (tl!("Around the page"), tl!("The same colour as the page, a little apart from it, or one of your own."));
            choice(ui, "note-around", says, &mut style.around, &Around::ALL.map(|a| (a, a.label())));
            if style.around == Around::Own
                && let Some(c) = colours(ui, tl!("Colour around the page"), Some(style.around_color), "note.around", &PAPERS, ask)
            {
                style.around_color = c;
            }
            toggle(ui, tl!("A thin line around the page"), &mut style.frame);
            if style.frame {
                let line = (tl!("The line in a colour that suits the page"), tl!("Colour of the line"), "note.frame");
                own_colour(ui, line, &mut style.frame_color, INKS[3].1, &INKS, ask);
            }
        });
        group(ui, tl!("Words"), |ui| {
            let line = (tl!("Text in the theme's colour"), tl!("Colour of the text"), "note.ink");
            own_colour(ui, line, &mut style.ink, INKS[1].1, &INKS, ask);
            let line = (tl!("Links in the theme's colour"), tl!("Colour of links"), "note.link");
            own_colour(ui, line, &mut style.link, INKS[6].1, &INKS, ask);
            let line = (tl!("Quotes in a colour that suits the theme"), tl!("Colour of quotes"), "note.quote");
            own_colour(ui, line, &mut style.quote, INKS[6].1, &INKS, ask);
            let line = (tl!("What you choose in the theme's colour"), tl!("Colour of what you choose"), "note.selection");
            own_colour(ui, line, &mut self.selection, INKS[7].1, &INKS, ask);
        });
    }

    /// What holds for all text.
    fn text_controls(&mut self, ui: &mut Ui) {
        let style = &mut self.style;
        group(ui, tl!("Letters"), |ui| {
            if let Some(face) = typeface_select(ui, "note-look-face", tl!("Typeface"), tl!("The interface's typeface"), style.face) {
                style.face = face;
            }
            toggle(ui, tl!("Typewriter font"), &mut style.mono);
            slider(ui, "note-letter", tl!("Space between letters"), &mut style.letter, NotesStyle::LETTERS, (0.5, 1, "%"));
            slider(ui, "note-word", tl!("Space between words"), &mut style.word, NotesStyle::WORDS, (1.0, 0, "%"));
        });
        group(ui, tl!("Lines and paragraphs"), |ui| {
            slider(ui, "note-line", tl!("Line spacing"), &mut style.spacing, NotesStyle::SPACINGS, (0.05, 2, ""));
            slider(ui, "note-para", tl!("Space between paragraphs"), &mut style.paragraph, NotesStyle::PARAGRAPHS, (5.0, 0, "%"));
            slider(ui, "note-indent", tl!("First line indent"), &mut style.indent, NotesStyle::INDENTS, (10.0, 0, "%"));
        });
    }

    /// The look of one kind of block.
    fn part_controls(&mut self, ui: &mut Ui, ask: &mut Option<ColorRequest>) {
        chips(ui, tl!("Kind of block"), &mut self.part, &NotePart::ALL.map(|p| (p, p.label())));
        let part = self.part;
        let look = self.style.looks.of_mut(part);
        ui.push_id(("note-part-look", part), |ui| part_look(ui, part, look, ask));
        ui.add_space(8.0);
        if *look != PartLook::default() && Button::new(tl!("Its usual look again")).size(ControlSize::Sm).show(ui).clicks > 0 {
            *look = PartLook::default();
        }
    }

    /// The sheet of a note, on screen and in the exported file.
    fn page_controls(&mut self, ui: &mut Ui) {
        let style = &mut self.style;
        group(ui, tl!("Sheet"), |ui| {
            let says = (tl!("Divide the note into pages"), tl!("Sheets with a gap between them, as in the exported file. Off, the note runs on."));
            toggle(ui, says, &mut style.breaks);
            let known = PAGES.iter().find(|(_, size)| *size == style.page).map(|(name, _)| *name);
            let mut size = known.unwrap_or("custom");
            let mut all: Vec<(&'static str, &'static str)> = PAGES.iter().map(|(name, _)| (*name, *name)).collect();
            all.push(("custom", tl!("Another size")));
            choice(ui, "note-page", tl!("Page size"), &mut size, &all);
            if Some(size) != known {
                match PAGES.iter().find(|(name, _)| *name == size) {
                    Some((_, page)) => style.page = *page,
                    None if known.is_some() => style.page = style.page.map(|v| v.round() + 1.0),
                    None => {}
                }
            }
            if size == "custom" {
                let [w, h] = &mut style.page;
                slider(ui, "note-page-w", tl!("Page width"), w, NotesStyle::PAGE_SIDES, (1.0, 0, "pt"));
                slider(ui, "note-page-h", tl!("Page height"), h, NotesStyle::PAGE_SIDES, (1.0, 0, "pt"));
            }
        });
        group(ui, tl!("Margins"), |ui| {
            let names = [tl!("Top margin"), tl!("Right margin"), tl!("Bottom margin"), tl!("Left margin")];
            for ((value, label), key) in style.page_margins.iter_mut().zip(names).zip(["note-mt", "note-mr", "note-mb", "note-ml"]) {
                slider(ui, key, label, value, NotesStyle::PAGE_MARGINS, (2.0, 0, "pt"));
            }
        });
        group(ui, tl!("Number and title"), |ui| {
            let places = [
                (PageNumbers::None, tl!("None")),
                (PageNumbers::BottomCenter, tl!("Bottom, in the middle")),
                (PageNumbers::BottomRight, tl!("Bottom, at the right")),
                (PageNumbers::TopRight, tl!("Top, at the right")),
            ];
            choice(ui, "note-numbers", tl!("Page numbers"), &mut style.numbers, &places);
            let says = (tl!("Start with the note's name"), tl!("The exported file opens with it as a title."));
            toggle(ui, says, &mut style.page_title);
            let says = (tl!("White paper and dark text"), tl!("The exported file for printing, whatever the colours on screen."));
            toggle(ui, says, &mut style.white_paper);
        });
    }

    /// What only the note on screen has, while it is not divided into pages.
    fn screen_controls(&mut self, ui: &mut Ui) {
        let style = &mut self.style;
        group(ui, tl!("A note that runs on"), |ui| {
            let mut margin = style.margin * 100.0;
            let says = (tl!("Margin at each side"), tl!("Its share of the panel's width."));
            slider(ui, "note-margin", says, &mut margin, 0.0..=NotesStyle::MARGINS.end() * 100.0, (1.0, 0, "%"));
            style.margin = margin / 100.0;
            slider(ui, "note-width", tl!("Widest line"), &mut style.width, NotesStyle::WIDTHS, (10.0, 0, ""));
            let mut lines = style.page_lines;
            toggle(ui, tl!("Lines as wide as on the exported page"), &mut lines);
            if lines && (!style.page_lines || style.width != style.page_width()) {
                style.width = style.page_width();
            }
            style.page_lines = lines;
        });
    }
}

/// The look of one kind of block: its type, colours, spacing, alignment and border.
fn part_look(ui: &mut Ui, part: NotePart, look: &mut PartLook, ask: &mut Option<ColorRequest>) {
    group(ui, part.label(), |ui| {
        if let Some(face) = typeface_select(ui, "face", tl!("Typeface of this part"), tl!("As the text"), look.face) {
            look.face = face;
        }
        let says = (tl!("Size of this part"), tl!("Its share of the size on the toolbar."));
        slider(ui, "size", says, &mut look.scale, PartLook::SCALES, (5.0, 0, "%"));
        let weights = [(NoteWeight::Usual, tl!("Usual")), (NoteWeight::Regular, tl!("Regular")), (NoteWeight::Bold, tl!("Bold"))];
        choice(ui, "weight", tl!("Weight"), &mut look.weight, &weights);
        toggle(ui, tl!("Italic"), &mut look.italic);
        toggle(ui, tl!("Underline"), &mut look.underline);
        let aligns = [
            (NoteAlign::Left, tl!("Left")),
            (NoteAlign::Center, tl!("Center")),
            (NoteAlign::Right, tl!("Right")),
            (NoteAlign::Justify, tl!("Justified")),
        ];
        choice(ui, "align", tl!("Alignment"), &mut look.align, &aligns);
    });
    group(ui, tl!("Colours and border"), |ui| {
        own_colour(ui, (tl!("The colour of the text"), tl!("Colour of this part"), "note.part"), &mut look.color, INKS[7].1, &INKS, ask);
        own_colour(ui, (tl!("No background"), tl!("Colour behind it"), "note.back"), &mut look.background, PAPERS[3].1, &PAPERS, ask);
        let borders = [
            (NoteBorder::None, tl!("None")),
            (NoteBorder::Box, tl!("All around")),
            (NoteBorder::Left, tl!("On the left")),
            (NoteBorder::Above, tl!("Above")),
            (NoteBorder::Below, tl!("Below")),
        ];
        choice(ui, "border", tl!("Border"), &mut look.border, &borders);
        if look.border != NoteBorder::None {
            let line = (tl!("The border in a colour that suits the page"), tl!("Colour of the border"), "note.border");
            own_colour(ui, line, &mut look.border_color, INKS[3].1, &INKS, ask);
        }
    });
    group(ui, tl!("Spacing"), |ui| {
        slider(ui, "letter", tl!("Space between letters"), &mut look.letter, PartLook::LETTERS, (0.5, 1, "%"));
        slider(ui, "line", tl!("Line spacing"), &mut look.leading, PartLook::LEADINGS, (5.0, 0, "%"));
        slider(ui, "before", tl!("Space before"), &mut look.before, PartLook::ROOMS, (5.0, 0, "%"));
        slider(ui, "after", tl!("Space after"), &mut look.after, PartLook::ROOMS, (5.0, 0, "%"));
        slider(ui, "inset", tl!("Indent from the left"), &mut look.inset, PartLook::ROOMS, (10.0, 0, "%"));
    });
}

/// What is asked for the template named in the window.
enum Kept {
    Save,
    Delete,
}

impl Notes {
    /// Keeps `style` as the template `name`, in place of the person's own of that name.
    pub(crate) fn keep_template(&mut self, name: &str, style: NotesStyle) -> Result<(), String> {
        let name: String = name.trim().chars().take(MAX_TEMPLATE_NAME).collect();
        if name.is_empty() {
            return Err(tl!("Give the template a name first.").to_owned());
        }
        if templates(&[]).any(|t| t.name == name) {
            return Err(tl!("That is the name of one of MyApp's templates. Choose another.").to_owned());
        }
        let style = style.clamped();
        if let Some(kept) = self.templates.iter_mut().find(|t| t.name == name) {
            kept.style = style;
        } else if self.templates.len() >= MAX_TEMPLATES {
            return Err(tl!("There are too many templates. Delete one first.").to_owned());
        } else {
            self.templates.push(NoteTemplate { name, style });
        }
        Ok(())
    }
}

impl MyAppApp {
    /// Opens the window that sets how notes look, on the look they have.
    pub(crate) fn open_notes_look(&mut self) {
        if self.notes_look.is_some() {
            return;
        }
        let name = self.notes.templates.iter().find(|t| t.style == self.notes.style).map(|t| t.name.clone());
        self.notes_look = Some(NotesLook {
            host: DialogHost::new(),
            style: self.notes.style,
            selection: self.notes.selection,
            name: name.unwrap_or_else(|| tl!("My notes").to_owned()),
            section: NoteSection::Template,
            part: NotePart::Heading1,
            page: 0,
            drawn: None,
            texture: None,
            jobs: crate::app::queue(&self.host, &self.wake, "myapp-note-preview"),
            problem: None,
        });
    }

    /// Shows that window for this pass while it is open, and does what it asks.
    pub(crate) fn show_notes_look(&mut self, ui: &mut Ui) {
        let Some(mut editor) = self.notes_look.take() else { return };
        editor.draw(self, ui.ctx());
        let (mut open, mut ask, mut kept) = (true, None, None);
        let picking = !editor.host.is_empty();
        let buttons = vec![
            FooterButton::new(tl!("Cancel"), DialogRole::Cancel),
            FooterButton::new(tl!("Apply to notes"), DialogRole::Accept).enabled(!picking),
        ];
        let saved = &self.notes.templates;
        let ctx = ui.ctx().clone();
        let shown = Dialog::new(tl!("Look of notes"))
            .resizable(true)
            .overlay(|overlay| studio::sized(overlay, &ctx, studio::WINDOW).body_scroll(false))
            .escape_keeps_typing(true)
            .opened(Bind::bound(&mut open))
            .buttons(buttons)
            .show(ui, |ui, _| {
                // The controls hold still while the picker is open over them.
                ui.add_enabled_ui(!picking, |ui| {
                    let options = |ui: &mut Ui, editor: &mut NotesLook| kept = editor.controls(ui, saved, &mut ask);
                    let preview = |ui: &mut Ui, editor: &mut NotesLook| editor.pages(ui);
                    let name = ("note", tl!("Note options"));
                    studio::columns(ui, name, &sections(), &mut editor, |e| &mut e.section, (options, preview));
                });
                editor.host.run(ui);
            });
        let DialogOutput { closed, picked, .. } = shown.output;
        while let Some((answer, _)) = editor.host.take_keyed::<ColorPickerDialog>() {
            if let Some(answer) = answer.ok() {
                let colour = crate::comments::to_rgb(answer.picked.color);
                self.recent_colours.remember(colour);
                editor.take_colour(&answer.key, super::paper_editor::rgb8(answer.picked.color));
            }
        }
        if let Some(request) = ask {
            _ = editor.host.open_unless_open(ColorPickerDialog::from_request(request));
        }
        match kept {
            Some(Kept::Save) => {
                editor.problem = self.notes.keep_template(&editor.name, editor.style).err();
                editor.style = editor.style.clamped();
                self.save_settings();
            }
            Some(Kept::Delete) => {
                let name = editor.name.trim().to_owned();
                self.notes.templates.retain(|t| t.name != name);
                self.save_settings();
            }
            None => {}
        }
        if picked == Some(1) {
            self.notes.style = editor.style.clamped();
            self.notes.selection = editor.selection;
            self.save_settings();
        } else if closed.is_none() || picking {
            self.notes_look = Some(editor);
        }
    }
}
