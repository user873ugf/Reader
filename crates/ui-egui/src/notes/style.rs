//! How a note looks: its text, each kind of block, the page it is written on and the page it is exported to. A template is
//! one of these under a name.

use std::ops::RangeInclusive;

use super::cite_look::{CiteInk, CiteLook};
use crate::typeface::Typeface;

type Rgb = [u8; 3];

/// Points of a printed page to a point of the screen at 100%.
pub const PRINT: f32 = 0.75;

/// The kinds of block that have a look of their own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NotePart {
    Title,
    Heading1,
    Heading2,
    Heading3,
    #[default]
    Text,
    List,
    Quote,
    Callout,
    Code,
    Table,
}

impl NotePart {
    pub const ALL: [Self; 10] =
        [Self::Title, Self::Heading1, Self::Heading2, Self::Heading3, Self::Text, Self::List, Self::Quote, Self::Callout, Self::Code, Self::Table];

    pub fn label(self) -> &'static str {
        match self {
            Self::Title => tl!("The note's name"),
            Self::Heading1 => tl!("Heading 1"),
            Self::Heading2 => tl!("Heading 2"),
            Self::Heading3 => tl!("Heading 3"),
            Self::Text => tl!("Text"),
            Self::List => tl!("List"),
            Self::Quote => tl!("Quote"),
            Self::Callout => tl!("Callout box"),
            Self::Code => tl!("Program code"),
            Self::Table => tl!("Table"),
        }
    }

    /// Its size beside the text's, before the look scales it.
    pub(super) fn size(self) -> f32 {
        match self {
            Self::Title | Self::Heading1 => 1.7,
            Self::Heading2 => 1.4,
            Self::Heading3 => 1.2,
            _ => 1.0,
        }
    }

    pub(super) fn is_heading(self) -> bool {
        matches!(self, Self::Title | Self::Heading1 | Self::Heading2 | Self::Heading3)
    }

    pub(super) fn heading(level: u8) -> Self {
        match level {
            1 => Self::Heading1,
            2 => Self::Heading2,
            _ => Self::Heading3,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteWeight {
    /// Headings bold, the rest regular.
    #[default]
    Usual,
    Regular,
    Bold,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

/// The lines around a block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteBorder {
    #[default]
    None,
    Box,
    Left,
    Above,
    Below,
}

/// The look of one kind of block. Sizes and spaces are in hundredths: of the usual size, and of the text's size.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PartLook {
    /// The note's own typeface when it has none.
    pub face: Typeface,
    pub scale: f32,
    pub weight: NoteWeight,
    pub italic: bool,
    pub underline: bool,
    pub color: Option<Rgb>,
    pub background: Option<Rgb>,
    pub border: NoteBorder,
    pub border_color: Option<Rgb>,
    pub align: NoteAlign,
    pub letter: f32,
    pub leading: f32,
    pub before: f32,
    pub after: f32,
    pub inset: f32,
}

impl Default for PartLook {
    fn default() -> Self {
        PartLook {
            face: Typeface::OWN,
            scale: 100.0,
            weight: NoteWeight::Usual,
            italic: false,
            underline: false,
            color: None,
            background: None,
            border: NoteBorder::None,
            border_color: None,
            align: NoteAlign::Left,
            letter: 0.0,
            leading: 100.0,
            before: 0.0,
            after: 0.0,
            inset: 0.0,
        }
    }
}

fn fit(v: f32, range: &RangeInclusive<f32>, or: f32) -> f32 {
    if v.is_finite() { v.clamp(*range.start(), *range.end()) } else { or }
}

impl PartLook {
    pub const SCALES: RangeInclusive<f32> = 50.0..=300.0;
    pub const LETTERS: RangeInclusive<f32> = -5.0..=30.0;
    pub const LEADINGS: RangeInclusive<f32> = 70.0..=250.0;
    pub const ROOMS: RangeInclusive<f32> = 0.0..=400.0;

    fn clamped(self) -> Self {
        PartLook {
            scale: fit(self.scale, &Self::SCALES, 100.0),
            letter: fit(self.letter, &Self::LETTERS, 0.0),
            leading: fit(self.leading, &Self::LEADINGS, 100.0),
            before: fit(self.before, &Self::ROOMS, 0.0),
            after: fit(self.after, &Self::ROOMS, 0.0),
            inset: fit(self.inset, &Self::ROOMS, 0.0),
            ..self
        }
    }

    /// Whether it stands in a box of its own, with room between its edge and its words.
    pub(super) fn is_framed(&self) -> bool {
        self.background.is_some() || self.border == NoteBorder::Box
    }
}

/// The look of each kind of block.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Looks {
    pub title: PartLook,
    pub heading1: PartLook,
    pub heading2: PartLook,
    pub heading3: PartLook,
    pub text: PartLook,
    pub list: PartLook,
    pub quote: PartLook,
    pub callout: PartLook,
    pub code: PartLook,
    pub table: PartLook,
}

impl Looks {
    fn all(&mut self) -> [&mut PartLook; 10] {
        [
            &mut self.title,
            &mut self.heading1,
            &mut self.heading2,
            &mut self.heading3,
            &mut self.text,
            &mut self.list,
            &mut self.quote,
            &mut self.callout,
            &mut self.code,
            &mut self.table,
        ]
    }

    pub fn of(&self, part: NotePart) -> &PartLook {
        match part {
            NotePart::Title => &self.title,
            NotePart::Heading1 => &self.heading1,
            NotePart::Heading2 => &self.heading2,
            NotePart::Heading3 => &self.heading3,
            NotePart::Text => &self.text,
            NotePart::List => &self.list,
            NotePart::Quote => &self.quote,
            NotePart::Callout => &self.callout,
            NotePart::Code => &self.code,
            NotePart::Table => &self.table,
        }
    }

    pub fn of_mut(&mut self, part: NotePart) -> &mut PartLook {
        match part {
            NotePart::Title => &mut self.title,
            NotePart::Heading1 => &mut self.heading1,
            NotePart::Heading2 => &mut self.heading2,
            NotePart::Heading3 => &mut self.heading3,
            NotePart::Text => &mut self.text,
            NotePart::List => &mut self.list,
            NotePart::Quote => &mut self.quote,
            NotePart::Callout => &mut self.callout,
            NotePart::Code => &mut self.code,
            NotePart::Table => &mut self.table,
        }
    }
}

/// The colour around the page the note is written on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Around {
    /// The page's own.
    #[default]
    Same,
    /// A little darker or lighter than the page.
    Slight,
    /// One of its own, [`NotesStyle::around_color`].
    Own,
}

impl Around {
    pub const ALL: [Self; 3] = [Self::Same, Self::Slight, Self::Own];

    pub fn id(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Slight => "slight",
            Self::Own => "own",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Same => tl!("The same as the page"),
            Self::Slight => tl!("A slight contrast"),
            Self::Own => tl!("Another colour"),
        }
    }
}

/// Where the exported pages are numbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PageNumbers {
    None,
    #[default]
    BottomCenter,
    BottomRight,
    TopRight,
}

/// The sizes of page offered for export, in points.
pub const PAGES: [(&str, [f32; 2]); 6] = [
    ("A4", [595.28, 841.89]),
    ("A5", [419.53, 595.28]),
    ("A3", [841.89, 1190.55]),
    ("Letter", [612.0, 792.0]),
    ("Legal", [612.0, 1008.0]),
    ("6 × 9 in", [432.0, 648.0]),
];

/// How a note looks, on screen and exported.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct NotesStyle {
    /// The text size, points of the screen.
    pub size: f32,
    /// The line height as a multiple of the size.
    pub spacing: f32,
    /// The widest a line of text grows, points; the panel's width when narrower.
    pub width: f32,
    /// The typeface, one installed on this computer or the interface's.
    pub face: Typeface,
    /// A typewriter (monospace) face in place of the interface's.
    pub mono: bool,
    /// The colour of a quote's words; `None` takes one that suits the theme.
    pub quote: Option<Rgb>,
    /// The room left free at each side of the text, as a share of the panel.
    pub margin: f32,
    /// How a citation looks, and where its colours come from.
    pub cite: CiteLook,
    pub cite_ink: CiteInk,
    /// Room added between letters and between words, and between blocks, in hundredths of the size.
    pub letter: f32,
    pub word: f32,
    pub paragraph: f32,
    /// How far the first line of a paragraph starts in, in hundredths of the size.
    pub indent: f32,
    /// The colours of the words, of links and of the page; the theme's when none.
    pub ink: Option<Rgb>,
    pub link: Option<Rgb>,
    pub sheet: Option<Rgb>,
    /// What is around the page.
    pub around: Around,
    pub around_color: Rgb,
    /// A thin line around the page.
    pub frame: bool,
    pub frame_color: Option<Rgb>,
    pub looks: Looks,
    /// The exported page and its margins (top, right, bottom, left), printed points.
    pub page: [f32; 2],
    pub page_margins: [f32; 4],
    pub numbers: PageNumbers,
    /// The first exported page starts with the note's name.
    pub page_title: bool,
    /// Exported on white paper with dark words, whatever the colours on screen.
    pub white_paper: bool,
    /// The note is divided into the sheets of its exported page, with room between them.
    pub breaks: bool,
    /// Lines on screen hold the same words as on the exported page.
    pub page_lines: bool,
    /// The version the settings were written by: absent before the margins of a note were made narrower; 2 since the
    /// note is divided into sheets.
    version: u8,
}

const VERSION: u8 = 2;
/// The margin notes had before version 1.
const EARLIER_MARGIN: f32 = 0.14;
/// The page's margins before version 2.
const EARLIER_PAGE_MARGINS: [f32; 4] = [56.0, 72.0, 56.0, 72.0];

impl Default for NotesStyle {
    fn default() -> Self {
        Self {
            size: 15.0,
            spacing: 1.35,
            width: 720.0,
            face: Typeface::OWN,
            mono: false,
            quote: None,
            margin: 0.09,
            cite: CiteLook::default(),
            cite_ink: CiteInk::default(),
            letter: 0.0,
            word: 0.0,
            paragraph: 15.0,
            indent: 0.0,
            ink: None,
            link: None,
            sheet: None,
            around: Around::Slight,
            around_color: [0x14, 0x14, 0x15],
            frame: false,
            frame_color: None,
            looks: Looks::default(),
            page: PAGES[0].1,
            page_margins: [72.0; 4],
            numbers: PageNumbers::default(),
            page_title: true,
            white_paper: true,
            breaks: true,
            page_lines: false,
            version: 0,
        }
    }
}

impl NotesStyle {
    pub const SIZES: RangeInclusive<f32> = 10.0..=28.0;
    pub const SPACINGS: RangeInclusive<f32> = 1.0..=2.2;
    pub const WIDTHS: RangeInclusive<f32> = 280.0..=1600.0;
    pub const MARGINS: RangeInclusive<f32> = 0.0..=0.3;
    pub const LETTERS: RangeInclusive<f32> = -5.0..=30.0;
    pub const WORDS: RangeInclusive<f32> = 0.0..=100.0;
    pub const PARAGRAPHS: RangeInclusive<f32> = 0.0..=200.0;
    pub const INDENTS: RangeInclusive<f32> = 0.0..=400.0;
    pub const PAGE_SIDES: RangeInclusive<f32> = 200.0..=2000.0;
    pub const PAGE_MARGINS: RangeInclusive<f32> = 0.0..=200.0;

    /// The style with words of `size`: the size is the note's own, and no template changes it.
    pub fn with_size(self, size: f32) -> Self {
        Self { size, ..self }
    }

    /// The style with every value in its range (settings are untrusted).
    pub fn clamped(self) -> Self {
        let d = Self::default();
        let margin = if self.version < 1 && (self.margin - EARLIER_MARGIN).abs() < 0.001 { d.margin } else { self.margin };
        let mut looks = self.looks;
        for look in looks.all() {
            *look = look.clamped();
        }
        // Before the note was divided into sheets, its page and what is around it had one colour, and less room at top and bottom.
        let earlier = self.version < 2;
        let around = if earlier && self.around == Around::Same { d.around } else { self.around };
        let margins = if earlier && self.page_margins == EARLIER_PAGE_MARGINS { d.page_margins } else { self.page_margins };
        let page = [0, 1].map(|i| fit(self.page[i], &Self::PAGE_SIDES, d.page[i]));
        // The margins leave room for words.
        let widest = |side: f32| 0.0..=(side * 0.4).min(*Self::PAGE_MARGINS.end());
        let page_margins = [0, 1, 2, 3].map(|i| fit(margins[i], &widest(page[1 - i % 2]), d.page_margins[i]));
        Self {
            size: fit(self.size, &Self::SIZES, d.size),
            spacing: fit(self.spacing, &Self::SPACINGS, d.spacing),
            width: fit(self.width, &Self::WIDTHS, d.width),
            margin: fit(margin, &Self::MARGINS, d.margin),
            letter: fit(self.letter, &Self::LETTERS, 0.0),
            word: fit(self.word, &Self::WORDS, 0.0),
            paragraph: fit(self.paragraph, &Self::PARAGRAPHS, d.paragraph),
            indent: fit(self.indent, &Self::INDENTS, 0.0),
            looks,
            page,
            page_margins,
            around,
            version: VERSION,
            ..self
        }
    }

    /// Whether the page shows its edges, on a ground of another colour or in a line of its own.
    pub(super) fn has_sheet(&self) -> bool {
        self.frame || self.around != Around::Same
    }

    /// The style with the values of `changes` in place of its own, however deep they are.
    pub(super) fn changed(self, changes: &serde_json::Value) -> Result<Self, String> {
        fn merge(into: &mut serde_json::Value, from: &serde_json::Value) -> Result<(), String> {
            let (Some(into), Some(from)) = (into.as_object_mut(), from.as_object()) else {
                return Err("note_style must be a JSON object".into());
            };
            for (key, value) in from {
                let own = into.get_mut(key).ok_or_else(|| format!("note_style: there is no {key}"))?;
                if own.is_object() {
                    merge(own, value)?;
                } else {
                    *own = value.clone();
                }
            }
            Ok(())
        }
        let mut all = serde_json::to_value(self).map_err(|e| e.to_string())?;
        merge(&mut all, changes)?;
        serde_json::from_value(all).map(Self::clamped).map_err(|e| format!("note_style: {e}"))
    }

    /// The style with its text `zoom` times as large, and all that goes by the text's size with it.
    pub fn zoomed(self, zoom: f32) -> Self {
        Self { size: self.size * zoom, width: self.width * zoom, ..self }
    }

    /// The width of the exported page's lines, points of the screen.
    pub fn page_width(&self) -> f32 {
        ((self.page[0] - self.page_margins[1] - self.page_margins[3]) / PRINT).max(60.0)
    }

    /// The style with the typefaces `ctx` can draw already; the others are being read.
    pub(crate) fn ready(mut self, ctx: &egui::Context) -> Self {
        self.face = self.face.ready(ctx);
        for look in self.looks.all() {
            look.face = look.face.ready(ctx);
        }
        self
    }

    /// What tells two styles apart when a note is laid out.
    pub(crate) fn key(&self) -> u64 {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::hash::DefaultHasher::new();
        format!("{self:?}").hash(&mut hasher);
        hasher.finish()
    }
}

/// A look saved under a name.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct NoteTemplate {
    pub name: String,
    pub style: NotesStyle,
}

/// The most templates kept.
pub const MAX_TEMPLATES: usize = 60;
/// The longest name of one.
pub const MAX_TEMPLATE_NAME: usize = 60;

/// The templates every copy of the app has: id, name and look.
pub fn built_in() -> [(&'static str, &'static str, NotesStyle); 6] {
    let plain = NotesStyle { version: VERSION, ..NotesStyle::default() };
    let serif = Typeface::named(if cfg!(windows) { "Georgia" } else { "DejaVu Serif" });
    let mut book = NotesStyle { face: serif, size: 16.0, spacing: 1.45, paragraph: 0.0, indent: 150.0, ..plain };
    book.looks.text.align = NoteAlign::Justify;
    book.looks.title.align = NoteAlign::Center;
    (book.looks.heading1.align, book.looks.heading1.before) = (NoteAlign::Center, 120.0);
    book.looks.heading1.weight = NoteWeight::Regular;
    let mut report = NotesStyle { size: 14.5, spacing: 1.45, paragraph: 45.0, numbers: PageNumbers::BottomRight, ..plain };
    report.looks.title.scale = 125.0;
    (report.looks.heading1.border, report.looks.heading1.after) = (NoteBorder::Below, 40.0);
    report.looks.heading2.before = 40.0;
    let mut compact = NotesStyle { size: 13.0, spacing: 1.2, paragraph: 8.0, page_margins: [42.0, 48.0, 42.0, 48.0], ..plain };
    for look in [&mut compact.looks.title, &mut compact.looks.heading1, &mut compact.looks.heading2] {
        look.scale = 85.0;
    }
    let mut sepia = NotesStyle {
        face: serif,
        size: 15.5,
        ink: Some([0x4a, 0x38, 0x2a]),
        link: Some([0x8a, 0x4f, 0x2a]),
        sheet: Some([0xf4, 0xec, 0xd8]),
        around: Around::Slight,
        quote: Some([0x7a, 0x55, 0x38]),
        white_paper: false,
        ..plain
    };
    sepia.looks.heading1.color = Some([0x8a, 0x4f, 0x2a]);
    let mut study = NotesStyle { paragraph: 30.0, ..plain };
    (study.looks.heading1.background, study.looks.heading1.color) = (Some([0x3a, 0x3a, 0x3d]), Some([0xf2, 0xf2, 0xf2]));
    (study.looks.heading2.border, study.looks.heading2.before) = (NoteBorder::Left, 30.0);
    [
        ("plain", tl!("Plain"), plain),
        ("book", tl!("Book page"), book),
        ("report", tl!("Report"), report),
        ("compact", tl!("Compact"), compact),
        ("sepia", tl!("Sepia notebook"), sepia),
        ("study", tl!("Study sheet"), study),
    ]
}

/// Every template: the app's, then those the person `saved`.
pub fn templates(saved: &[NoteTemplate]) -> impl Iterator<Item = NoteTemplate> {
    built_in().into_iter().map(|(_, name, style)| NoteTemplate { name: name.to_owned(), style }).chain(saved.iter().cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings written before the margins were made narrower take the new ones, but a margin the person chose stays.
    #[test]
    fn only_the_earlier_usual_margin_gives_way() {
        let read = |margin: f32| serde_json::from_value::<NotesStyle>(serde_json::json!({ "margin": margin })).unwrap().clamped();
        assert!(read(EARLIER_MARGIN).margin < EARLIER_MARGIN);
        assert!((read(0.2).margin - 0.2).abs() < 1e-6);
        let chosen = NotesStyle { margin: EARLIER_MARGIN, ..read(0.2) };
        assert_eq!(chosen.clamped().margin, EARLIER_MARGIN);
    }

    /// However the page and its margins are set, there is room for words between them.
    #[test]
    fn margins_leave_room_on_the_page() {
        let style = NotesStyle { page: [1.0, f32::NAN], page_margins: [9e9; 4], ..NotesStyle::default() }.clamped();
        let [top, right, bottom, left] = style.page_margins;
        assert!(left + right < style.page[0] && top + bottom < style.page[1], "{style:?}");
    }
}
