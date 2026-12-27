//! The template editor's controls: the page, all of its text, its header and number, and the look of each part.

use craft::color_ui::ui::SwatchPalette;
use craft::theme::ControlSize;
use craft::theme::color::Srgba;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _};
use craft::ui::display::Text;
use craft::ui::pickers::Select;
use craft::ui::runtime::env::Label;
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::text::TextField;
use egui::Ui;
use myapp_engine::paper::SERIF;
use myapp_engine::paper_text::{
    Align, BOOK, Border, Case, Fit, HeaderText, Look, MARGINS, NumberPlace, NumberStyle, Ornament, PaperText, Role, SIZES,
};

use super::super::studio::{Says, Section, chips, choice, group, row, slider, toggle, wide};
use super::{Asks, PaperEditor, Rgb8, align_name, role_name};
use crate::reading;

pub(crate) const PAPERS: [(&str, Rgb8); 8] = [
    ("White", [0xff, 0xff, 0xff]),
    ("Ivory", [0xf6, 0xf1, 0xe6]),
    ("Sepia", [0xf4, 0xec, 0xd8]),
    ("Light gray", [0xe4, 0xe4, 0xe4]),
    ("Mist", [0xc1, 0xc4, 0xc9]),
    ("Dark gray", [0x2b, 0x2b, 0x2d]),
    ("Graphite", [0x1e, 0x1e, 0x1f]),
    ("Black", [0x00, 0x00, 0x00]),
];
pub(crate) const INKS: [(&str, Rgb8); 8] = [
    ("Black", [0x00, 0x00, 0x00]),
    ("Dark ink", [0x2a, 0x26, 0x22]),
    ("Brown", [0x5b, 0x46, 0x36]),
    ("Gray", [0x7a, 0x7a, 0x7a]),
    ("Light gray", [0xd6, 0xd3, 0xcd]),
    ("White", [0xff, 0xff, 0xff]),
    ("Blue", [0x4a, 0x7f, 0xb5]),
    ("Copper", [0xb8, 0x73, 0x4a]),
];

/// The sizes of page offered, in points.
const PAGES: [(&str, [f32; 2]); 8] = [
    ("A4", [595.28, 841.89]),
    ("A5", [419.53, 595.28]),
    ("Letter", [612.0, 792.0]),
    ("6 × 9 in", [432.0, 648.0]),
    ("5.5 × 8.5 in", [396.0, 612.0]),
    ("5 × 8 in", [360.0, 576.0]),
    ("7 × 10 in", [504.0, 720.0]),
    ("4.25 × 6.87 in", [306.0, 494.6]),
];

pub(crate) fn srgba(c: Rgb8) -> Srgba {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    Srgba::rgb(r, g, b)
}

/// A row of colours with the app's picker behind "Other colour…".
pub(crate) fn colours<'a>(
    ui: &mut Ui,
    says: impl Into<Says<'a>>,
    now: Option<Rgb8>,
    key: &str,
    swatches: &[(&'static str, Rgb8)],
    ask: &mut Option<ColorRequest>,
) -> Option<Rgb8> {
    let says = says.into();
    let label = Label::from(says.label.to_owned());
    wide(ui, says, |ui| palette(ui, label, now, key, swatches, ask))
}

fn palette(
    ui: &mut Ui,
    label: Label,
    now: Option<Rgb8>,
    key: &str,
    swatches: &[(&'static str, Rgb8)],
    ask: &mut Option<ColorRequest>,
) -> Option<Rgb8> {
    let named: Vec<(Label, Srgba)> = swatches.iter().map(|(name, c)| (Label::from(tl!(name).to_string()), srgba(*c))).collect();
    let mut value = now.map(srgba);
    let palette = SwatchPalette::optional(label, Bind::bound(&mut value), &named);
    let out = palette.other(key, tl!("Other colour…")).show(ui);
    if out.pick_color.is_some() {
        *ask = out.pick_color;
    }
    out.picked.map(super::rgb8)
}

/// A colour that can be left out: a switch, and the colours under it while it is off. `usual` is the one it starts from.
pub(crate) fn own_colour(
    ui: &mut Ui,
    (without, label, key): (&'static str, &'static str, &str),
    now: &mut Option<Rgb8>,
    usual: Rgb8,
    swatches: &[(&'static str, Rgb8)],
    ask: &mut Option<ColorRequest>,
) {
    let mut none = now.is_none();
    toggle(ui, without, &mut none);
    if none {
        *now = None;
        return;
    }
    now.get_or_insert(usual);
    if let Some(c) = colours(ui, label, *now, key, swatches, ask) {
        *now = Some(c);
    }
}

/// Chooses a typeface by its family's name; `own` are the entries that come first, by their names.
pub(crate) fn typeface(ui: &mut Ui, key: &str, label: &str, own: &[(&str, &str)], now: &mut String) {
    let mut entries: Vec<Entry<String>> = own.iter().map(|(value, name)| Entry::new((*value).to_owned(), (*name).to_owned())).collect();
    entries.push(Entry::new(SERIF.to_owned(), tl!("Book serif (Georgia or the nearest)").to_owned()));
    let listed = crate::typeface::installed(ui.ctx());
    entries.extend(listed.iter().flat_map(|names| names.iter()).map(|name| Entry::new(name.clone(), name.clone())));
    if !entries.iter().any(|e| e.value().is_some_and(|v| v == now)) {
        entries.push(Entry::new(now.clone(), now.clone()));
    }
    row(ui, label, |ui| {
        let select = Select::new(label.to_owned(), Bind::bound(now), &entries).id_salt(key).size(ControlSize::Sm);
        select.searchable().list_width(300.0).show(ui);
    });
}

fn alignment(ui: &mut Ui, key: &str, now: &mut Align, in_margin: bool) {
    let all: Vec<(Align, &'static str)> = Align::ALL
        .into_iter()
        .filter(|a| if in_margin { *a != Align::Justify } else { !matches!(a, Align::Outside | Align::Inside) })
        .map(|a| (a, align_name(a)))
        .collect();
    choice(ui, key, tl!("Alignment"), now, &all);
}

pub(crate) fn weight(ui: &mut Ui, key: &str, now: &mut u16) {
    let all = [
        (0, tl!("As in the book")),
        (300, tl!("Light")),
        (400, tl!("Regular")),
        (500, tl!("Medium")),
        (600, tl!("Semibold")),
        (700, tl!("Bold")),
        (900, tl!("Black weight")),
    ];
    choice(ui, key, tl!("Weight"), now, &all);
}

/// What the options of the window are filed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaperSection {
    Template,
    Colours,
    Page,
    Text,
    Spacing,
    Chapters,
    Margins,
    Parts,
}

/// The categories, in the order a book is dressed: the whole first, then each part.
pub(super) fn sections() -> [Section<PaperSection>; 8] {
    let of = |id, label, icon, about| Section { id, label, icon, about };
    [
        of(PaperSection::Template, tl!("Template"), "layout-template", tl!("Start from a ready look, then name and save your own.")),
        of(PaperSection::Colours, tl!("Colours"), "palette", tl!("The colours of the paper, of the words on it and of links.")),
        of(PaperSection::Page, tl!("Page"), "file-text", tl!("The size of the page and the empty room around its text.")),
        of(PaperSection::Text, tl!("Text"), "type", tl!("The type of the whole book. Every line keeps its words.")),
        of(
            PaperSection::Spacing,
            tl!("Spacing"),
            "rows-3",
            tl!("The room between letters, words, lines and paragraphs. 100% is as the book has it."),
        ),
        of(PaperSection::Chapters, tl!("Chapters"), "library", tl!("How a chapter starts and what stands between its sections.")),
        of(PaperSection::Margins, tl!("Header and page number"), "panel-top", tl!("What the top and the foot of each page say.")),
        of(
            PaperSection::Parts,
            tl!("Parts of the page"),
            "layers",
            tl!("The look of one kind of text alone. Press a paragraph of the page to go to its part."),
        ),
    ]
}

impl PaperEditor {
    /// Takes a colour the picker was confirmed with, for the row of colours `key`.
    pub(super) fn take_colour(&mut self, key: &str, colour: Rgb8) {
        match key {
            "paper.ground" => self.paper = colour,
            "paper.ink" => self.ink = colour,
            "paper.link" => self.text.link_color = Some(colour),
            "paper.back" => self.target().background = Some(colour),
            "paper.border" => self.target().border_color = Some(colour),
            _ => self.target().color = Some(colour),
        }
    }

    /// The look the lower controls set: the paragraph's own, or its part's.
    fn target(&mut self) -> &mut Look {
        let own = self.alone.as_ref().and_then(|key| self.fixes.iter_mut().find(|f| f.key == *key)).and_then(|f| f.look.as_mut());
        match own {
            Some(look) => look,
            None => self.text.look_mut(self.part),
        }
    }

    /// The options of the category chosen.
    pub(super) fn controls(&mut self, ui: &mut Ui, listed: &[super::Listed], asks: &mut Asks) {
        match self.section {
            PaperSection::Template => return self.template(ui, listed, asks),
            PaperSection::Colours => self.colour_controls(ui, asks),
            _ => {}
        }
        if self.section != PaperSection::Colours || self.plain {
            group(ui, "", |ui| {
                let mut keeps = !self.plain;
                let help = tl!("Off, the pages change colour and nothing else.");
                toggle(ui, (tl!("Restyle the text, not the colours alone"), help), &mut keeps);
                self.plain = !keeps;
            });
        }
        if self.plain {
            return;
        }
        match self.section {
            PaperSection::Page => self.page_controls(ui),
            PaperSection::Text => self.text_controls(ui),
            PaperSection::Spacing => self.spacing_controls(ui),
            PaperSection::Chapters => self.chapter_controls(ui),
            PaperSection::Margins => self.margin_controls(ui),
            PaperSection::Parts => self.part_controls(ui, asks),
            PaperSection::Template | PaperSection::Colours => {}
        }
    }

    fn template(&mut self, ui: &mut Ui, listed: &[super::Listed], asks: &mut Asks) {
        group(ui, tl!("Your template"), |ui| {
            row(ui, (tl!("Name"), tl!("What the Paper menu calls it.")), |ui| {
                TextField::new(tl!("Name"), Bind::bound(&mut self.name)).limit(reading::MAX_NAME_CHARS).size(ControlSize::Sm).show(ui)
            });
            let says = if self.saved.is_some() {
                (tl!("This template is yours"), tl!("Save changes keeps it as the page shows it now."))
            } else {
                (tl!("Not saved yet"), tl!("Save it to have it in the Paper menu for every book."))
            };
            wide(ui, says, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let save = if self.saved.is_some() { tl!("Save changes") } else { tl!("Save as new") };
                    asks.save |= Button::new(save).size(ControlSize::Sm).show(ui).clicks > 0;
                    if self.saved.is_some() {
                        if Button::new(tl!("Duplicate")).size(ControlSize::Sm).show(ui).clicks > 0 {
                            self.saved = None;
                            self.name = crate::i18n::fmt(tl!("{name} copy"), &[("name", &self.name)]);
                        }
                        asks.delete |= Button::new(tl!("Delete")).size(ControlSize::Sm).show(ui).clicks > 0;
                    }
                });
            });
            if let Some(problem) = &self.problem {
                Text::new(problem.clone()).show(ui);
            }
        });
        group(ui, tl!("Start from"), |ui| {
            ui.add_space(10.0);
            if let Some(id) = super::super::paper_preview::cards(ui, listed, &self.chosen) {
                asks.choose = Some(id);
            }
        });
    }

    fn colour_controls(&mut self, ui: &mut Ui, asks: &mut Asks) {
        group(ui, tl!("The whole page"), |ui| {
            if let Some(c) = colours(ui, tl!("Page background"), Some(self.paper), "paper.ground", &PAPERS, &mut asks.colour) {
                self.paper = c;
            }
            if let Some(c) = colours(ui, tl!("Text colour"), Some(self.ink), "paper.ink", &INKS, &mut asks.colour) {
                self.ink = c;
            }
        });
        if self.plain {
            return;
        }
        let text = &mut self.text;
        group(ui, tl!("Links and coloured words"), |ui| {
            let says = (tl!("Words printed in colour keep their colour"), tl!("Off, every word takes the colour of the text."));
            toggle(ui, says, &mut text.keep_colors);
            let row = (tl!("Links in the colour of the text"), tl!("Colour of links"), "paper.link");
            own_colour(ui, row, &mut text.link_color, INKS[6].1, &INKS, &mut asks.colour);
            toggle(ui, tl!("Underline links"), &mut text.link_underline);
        });
    }

    /// The page: its size and its margins.
    fn page_controls(&mut self, ui: &mut Ui) {
        let text = &mut self.text;
        group(ui, tl!("Size"), |ui| {
            let custom = text.page.is_some_and(|p| !PAGES.iter().any(|(_, size)| *size == p));
            let mut size = if custom { "custom" } else { text.page.and_then(|p| PAGES.iter().find(|(_, s)| *s == p)).map_or("", |(name, _)| *name) };
            let mut all = vec![("", tl!("The book's page size"))];
            all.extend(PAGES.iter().map(|(name, _)| (*name, *name)));
            all.push(("custom", tl!("Another size")));
            let before = size;
            choice(ui, "page-size", tl!("Page size"), &mut size, &all);
            if size != before {
                text.page = match size {
                    "" => None,
                    "custom" => Some(text.page.map_or([500.0, 700.0], |p| p.map(|v| v.round() + 1.0))),
                    name => PAGES.iter().find(|(n, _)| *n == name).map(|(_, s)| *s),
                };
            }
            if size == "custom"
                && let Some([w, h]) = &mut text.page
            {
                slider(ui, "page-w", tl!("Page width"), w, PaperText::PAGES, (1.0, 0, "pt"));
                slider(ui, "page-h", tl!("Page height"), h, PaperText::PAGES, (1.0, 0, "pt"));
            }
            if text.page.is_none() {
                let all = [(Fit::Grow, tl!("The page grows with it")), (Fit::Keep, tl!("The page keeps its size and the text stops at its edge"))];
                choice(ui, "fit", tl!("When the text gets larger"), &mut text.fit, &all);
            }
        });
        group(ui, tl!("Margins"), |ui| {
            let mut own = text.margins.is_none();
            toggle(ui, (tl!("The book's own margins"), tl!("Off, you set the room at each side.")), &mut own);
            if own {
                text.margins = None;
                return;
            }
            let names = if text.facing {
                [tl!("Top margin"), tl!("Outer margin"), tl!("Bottom margin"), tl!("Inner margin")]
            } else {
                [tl!("Top margin"), tl!("Right margin"), tl!("Bottom margin"), tl!("Left margin")]
            };
            let margins = text.margins.get_or_insert([54.0; 4]);
            for ((value, label), key) in margins.iter_mut().zip(names).zip(["mt", "mr", "mb", "ml"]) {
                slider(ui, key, label, value, MARGINS, (2.0, 0, "pt"));
            }
            toggle(ui, tl!("Inner and outer margins, as in a bound book"), &mut text.facing);
        });
    }

    /// The type of all text.
    fn text_controls(&mut self, ui: &mut Ui) {
        let text = &mut self.text;
        group(ui, tl!("Letters"), |ui| {
            let own = [(BOOK, tl!("Like the book's own")), ("", tl!("Inter (MyApp's own)"))];
            typeface(ui, "paper-face", tl!("Typeface"), &own, &mut text.face);
            slider(ui, "size", (tl!("Text size"), tl!("100% is the size in the book.")), &mut text.scale, SIZES, (1.0, 0, "%"));
            weight(ui, "paper-weight", &mut text.weight);
            toggle(ui, tl!("All in italics"), &mut text.italic);
        });
    }

    fn spacing_controls(&mut self, ui: &mut Ui) {
        let text = &mut self.text;
        group(ui, tl!("Lines and paragraphs"), |ui| {
            slider(ui, "line", tl!("Line spacing"), &mut text.leading, Look::LEADINGS, (1.0, 0, "%"));
            slider(ui, "para", tl!("Space between paragraphs"), &mut text.paragraph, PaperText::PARAGRAPHS, (5.0, 0, "%"));
            let mut own = text.indent.is_none();
            toggle(ui, tl!("First lines indented as in the book"), &mut own);
            if own {
                text.indent = None;
            } else {
                slider(ui, "indent", tl!("First line indent"), text.indent.get_or_insert(150.0), PaperText::INDENTS, (10.0, 0, "%"));
            }
        });
        group(ui, tl!("Letters and words"), |ui| {
            slider(ui, "letter", tl!("Space between letters"), &mut text.letter, Look::LETTERS, (0.5, 1, "%"));
            slider(ui, "word", tl!("Space between words"), &mut text.word, Look::WORDS, (1.0, 0, "%"));
        });
    }

    fn chapter_controls(&mut self, ui: &mut Ui) {
        let text = &mut self.text;
        group(ui, "", |ui| {
            let caps = [(0, tl!("As in the book")), (1, tl!("None")), (2, tl!("Two lines")), (3, tl!("Three lines")), (4, tl!("Four lines"))];
            choice(ui, "drop-cap", tl!("Large first letter of a chapter"), &mut text.drop_cap, &caps);
            let marks = [
                (Ornament::Book, tl!("As in the book")),
                (Ornament::Stars, "* * *"),
                (Ornament::Dots, "• • •"),
                (Ornament::Line, "———"),
                (Ornament::Diamond, "◆"),
                (Ornament::Blank, tl!("Only the space")),
            ];
            choice(ui, "ornament", tl!("Mark between sections"), &mut text.ornament, &marks);
        });
    }

    /// What the header and the page's number say, and where.
    fn margin_controls(&mut self, ui: &mut Ui) {
        let text = &mut self.text;
        group(ui, tl!("Page header"), |ui| {
            let says = [
                (HeaderText::Book, tl!("As in the book")),
                (HeaderText::Title, tl!("The book's title")),
                (HeaderText::Chapter, tl!("The chapter's name")),
                (HeaderText::TitleAndChapter, tl!("Title on even pages, chapter on odd ones")),
            ];
            choice(ui, "header-text", tl!("The header says"), &mut text.header_text, &says);
        });
        group(ui, tl!("Page number"), |ui| {
            let styles = [
                (NumberStyle::Book, tl!("As in the book")),
                (NumberStyle::Arabic, "1, 2, 3"),
                (NumberStyle::Roman, "i, ii, iii"),
                (NumberStyle::RomanCapitals, "I, II, III"),
                (NumberStyle::OfAll, "3 / 200"),
                (NumberStyle::Dashes, "– 3 –"),
            ];
            choice(ui, "number-style", tl!("Page numbers"), &mut text.number, &styles);
            let places = [
                (NumberPlace::Book, tl!("Where the book has it")),
                (NumberPlace::Top, tl!("Top of the page")),
                (NumberPlace::Bottom, tl!("Bottom of the page")),
            ];
            choice(ui, "number-place", tl!("Place of the number"), &mut text.number_place, &places);
            toggle(ui, tl!("Number the pages the book leaves without one"), &mut text.number_all);
        });
    }

    /// The look of one part, or of one paragraph alone.
    fn part_controls(&mut self, ui: &mut Ui, asks: &mut Asks) {
        if self.alone.is_some() {
            ui.add_space(8.0);
            Text::new(tl!("You are changing the paragraph chosen on the page, and it alone.")).show(ui);
        } else {
            let parts: Vec<(Role, &'static str)> = Role::STYLED.iter().map(|r| (*r, role_name(*r))).collect();
            chips(ui, tl!("Part"), &mut self.part, &parts);
        }
        let part = self.part;
        let alone = self.alone.is_some();
        let look = self.target();
        ui.push_id((part.id(), alone), |ui| part_look(ui, look, part, asks));
        ui.add_space(8.0);
        if *look != Look::default() && Button::new(tl!("As in the book again")).size(ControlSize::Sm).show(ui).clicks > 0 {
            *look = Look::default();
        }
    }
}

/// The look of one part: its type, colours, spacing, alignment and frame.
fn part_look(ui: &mut Ui, look: &mut Look, part: Role, asks: &mut Asks) {
    let in_margin = part.in_margin();
    group(ui, role_name(part), |ui| {
        let mut shown = !look.hidden;
        toggle(ui, tl!("Show it on the page"), &mut shown);
        look.hidden = !shown;
        let own = [("", tl!("As the text")), (BOOK, tl!("Like the book's own"))];
        typeface(ui, "part-face", tl!("Typeface of this part"), &own, &mut look.face);
        slider(ui, "part-size", tl!("Size of this part"), &mut look.scale, SIZES, (1.0, 0, "%"));
        weight(ui, "part-weight", &mut look.weight);
        toggle(ui, tl!("Italic"), &mut look.italic);
        toggle(ui, tl!("Underline"), &mut look.underline);
        let cases = [(Case::Book, tl!("As in the book")), (Case::Capitals, tl!("CAPITALS")), (Case::SmallCapitals, tl!("Small capitals"))];
        choice(ui, "part-case", tl!("Letters"), &mut look.case, &cases);
        alignment(ui, "part-align", &mut look.align, in_margin);
    });
    group(ui, tl!("Colours and border"), |ui| {
        let row = (tl!("The colour of the text"), tl!("Colour of this part"), "paper.part");
        own_colour(ui, row, &mut look.color, INKS[7].1, &INKS, &mut asks.colour);
        let row = (tl!("No background"), tl!("Colour behind it"), "paper.back");
        own_colour(ui, row, &mut look.background, PAPERS[3].1, &PAPERS, &mut asks.colour);
        let borders = [
            (Border::None, tl!("None")),
            (Border::Box, tl!("All around")),
            (Border::Left, tl!("On the left")),
            (Border::Above, tl!("Above")),
            (Border::Below, tl!("Below")),
        ];
        choice(ui, "part-border", tl!("Border"), &mut look.border, &borders);
        if look.border != Border::None {
            let row = (tl!("The border in the colour of the text"), tl!("Colour of the border"), "paper.border");
            own_colour(ui, row, &mut look.border_color, INKS[3].1, &INKS, &mut asks.colour);
        }
    });
    group(ui, tl!("Spacing"), |ui| {
        slider(ui, "part-letter", tl!("Space between letters"), &mut look.letter, Look::LETTERS, (0.5, 1, "%"));
        slider(ui, "part-word", tl!("Space between words"), &mut look.word, Look::WORDS, (1.0, 0, "%"));
        if !in_margin {
            slider(ui, "part-line", tl!("Line spacing"), &mut look.leading, Look::LEADINGS, (1.0, 0, "%"));
            slider(ui, "part-before", tl!("Space before"), &mut look.before, Look::ROOMS, (5.0, 0, "%"));
            slider(ui, "part-after", tl!("Space after"), &mut look.after, Look::ROOMS, (5.0, 0, "%"));
            slider(ui, "part-inset", tl!("Indent from the left"), &mut look.inset, Look::ROOMS, (10.0, 0, "%"));
        }
    });
}
