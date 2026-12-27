//! What the reader chose: the look of each part of a page. Every value starts from the book's own, so a template changes only
//! what it names.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

/// The part a paragraph plays on its page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Title,
    Heading,
    Subheading,
    #[default]
    Body,
    Quote,
    List,
    /// Text smaller than the body at the foot of a page: a note.
    Note,
    /// The text under a figure or over a table.
    Caption,
    Table,
    /// A program, or what a computer prints.
    Code,
    /// A line of a table of contents.
    Contents,
    Header,
    Footer,
    PageNumber,
    /// The mark between two sections.
    Break,
    /// Shown as the page draws it, moved but not set anew: a formula, a drawing.
    Original,
}

impl Role {
    pub const ALL: [Role; 16] = [
        Role::Title,
        Role::Heading,
        Role::Subheading,
        Role::Body,
        Role::Quote,
        Role::List,
        Role::Note,
        Role::Caption,
        Role::Table,
        Role::Code,
        Role::Contents,
        Role::Header,
        Role::Footer,
        Role::PageNumber,
        Role::Break,
        Role::Original,
    ];

    /// The roles that have a [`Look`] of their own.
    pub const STYLED: [Role; 14] = [
        Role::Title,
        Role::Heading,
        Role::Subheading,
        Role::Body,
        Role::Quote,
        Role::List,
        Role::Note,
        Role::Caption,
        Role::Table,
        Role::Code,
        Role::Contents,
        Role::Header,
        Role::Footer,
        Role::PageNumber,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Role::Title => "title",
            Role::Heading => "heading",
            Role::Subheading => "subheading",
            Role::Body => "body",
            Role::Quote => "quote",
            Role::List => "list",
            Role::Note => "note",
            Role::Caption => "caption",
            Role::Table => "table",
            Role::Code => "code",
            Role::Contents => "contents",
            Role::Header => "header",
            Role::Footer => "footer",
            Role::PageNumber => "page-number",
            Role::Break => "break",
            Role::Original => "original",
        }
    }

    pub fn parse(id: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.id() == id)
    }

    /// It stands in the page's margin, apart from the text.
    pub fn in_margin(self) -> bool {
        matches!(self, Role::Header | Role::Footer | Role::PageNumber)
    }

    pub fn is_heading(self) -> bool {
        matches!(self, Role::Title | Role::Heading | Role::Subheading)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Align {
    /// As the book sets it.
    #[default]
    Book,
    Left,
    Center,
    Right,
    Justify,
    /// Towards the outer edge of an open book: right on odd pages, left on even ones.
    Outside,
    /// Towards the fold.
    Inside,
}

impl Align {
    pub const ALL: [Align; 7] = [Align::Book, Align::Left, Align::Center, Align::Right, Align::Justify, Align::Outside, Align::Inside];

    pub fn id(self) -> &'static str {
        match self {
            Align::Book => "book",
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "justify",
            Align::Outside => "outside",
            Align::Inside => "inside",
        }
    }

    pub fn parse(id: &str) -> Option<Align> {
        Align::ALL.into_iter().find(|a| a.id() == id)
    }

    /// The side it means on a page, odd ones being on the right of an open book.
    #[must_use]
    pub(crate) fn on(self, odd: bool) -> Align {
        match self {
            Align::Outside if odd => Align::Right,
            Align::Inside if !odd => Align::Right,
            Align::Outside | Align::Inside => Align::Left,
            align => align,
        }
    }
}

/// The letters a part is set in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Case {
    #[default]
    Book,
    Capitals,
    SmallCapitals,
}

/// The line drawn around a part, or along one side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Border {
    #[default]
    None,
    Box,
    Left,
    Above,
    Below,
}

/// The look of one part of the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// The family of its typeface; empty for the template's.
    pub face: String,
    /// Its size, in hundredths of the size the book gives it.
    pub scale: f32,
    /// How heavy it is, 300 to 900; 0 as the book has it.
    pub weight: u16,
    pub italic: bool,
    pub underline: bool,
    pub case: Case,
    /// Its colour; the template's text colour without one.
    pub color: Option<[u8; 3]>,
    pub align: Align,
    /// Room added between letters and between words, in hundredths of the size.
    pub letter: f32,
    pub word: f32,
    /// The distance between its lines, in hundredths of the book's.
    pub leading: f32,
    /// Room added before and after it, and at its left, in hundredths of the size.
    pub before: f32,
    pub after: f32,
    pub inset: f32,
    /// The colour behind it.
    pub background: Option<[u8; 3]>,
    pub border: Border,
    /// The border's colour; the text's without one.
    pub border_color: Option<[u8; 3]>,
    /// Left out of the page.
    pub hidden: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            face: String::new(),
            scale: 100.0,
            weight: 0,
            italic: false,
            underline: false,
            case: Case::Book,
            color: None,
            align: Align::Book,
            letter: 0.0,
            word: 0.0,
            leading: 100.0,
            before: 0.0,
            after: 0.0,
            inset: 0.0,
            background: None,
            border: Border::None,
            border_color: None,
            hidden: false,
        }
    }
}

/// The sizes text takes, in hundredths of the book's.
pub const SIZES: RangeInclusive<f32> = 50.0..=300.0;
/// The margins a page takes, in points.
pub const MARGINS: RangeInclusive<f32> = 0.0..=200.0;

impl Look {
    pub const LETTERS: RangeInclusive<f32> = -8.0..=40.0;
    pub const WORDS: RangeInclusive<f32> = -10.0..=100.0;
    pub const LEADINGS: RangeInclusive<f32> = 80.0..=250.0;
    pub const ROOMS: RangeInclusive<f32> = 0.0..=400.0;

    #[must_use]
    fn clamped(mut self) -> Self {
        self.scale = within(self.scale, &SIZES, 100.0);
        self.weight = if self.weight == 0 { 0 } else { self.weight.clamp(300, 900) };
        self.letter = within(self.letter, &Self::LETTERS, 0.0);
        self.word = within(self.word, &Self::WORDS, 0.0);
        self.leading = within(self.leading, &Self::LEADINGS, 100.0);
        for room in [&mut self.before, &mut self.after, &mut self.inset] {
            *room = within(*room, &Self::ROOMS, 0.0);
        }
        self
    }
}

fn within(v: f32, range: &RangeInclusive<f32>, usual: f32) -> f32 {
    if v.is_finite() { v.clamp(*range.start(), *range.end()) } else { usual }
}

/// What gives way when the text grows past the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Fit {
    /// The page grows with its text.
    #[default]
    Grow,
    /// The page keeps its size: the margins narrow first, then the text stops growing.
    Keep,
}

/// How a page's number is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NumberStyle {
    #[default]
    Book,
    Arabic,
    Roman,
    RomanCapitals,
    /// `3 / 200`.
    OfAll,
    /// Between dashes.
    Dashes,
}

/// Where the page's number stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NumberPlace {
    #[default]
    Book,
    Top,
    Bottom,
}

/// What the page's header says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeaderText {
    #[default]
    Book,
    Title,
    Chapter,
    /// The title on even pages and the chapter on odd ones, as books do.
    TitleAndChapter,
}

/// The mark between two sections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ornament {
    #[default]
    Book,
    Stars,
    Dots,
    Line,
    Diamond,
    /// The room stays, without a mark.
    Blank,
}

impl Ornament {
    pub(crate) fn text(self) -> Option<&'static str> {
        match self {
            Ornament::Book => None,
            Ornament::Stars => Some("* * *"),
            Ornament::Dots => Some("• • •"),
            Ornament::Line => Some("———"),
            Ornament::Diamond => Some("◆"),
            Ornament::Blank => Some(""),
        }
    }
}

/// How a template sets the text of a book.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperText {
    /// The family of the typeface: empty for the app's own, [`BOOK`](crate::BOOK) for the one nearest to the book's.
    pub face: String,
    /// The size of all text, in hundredths of the book's.
    pub scale: f32,
    /// The weight of all text, 0 as the book has it; and all of it in italics.
    pub weight: u16,
    pub italic: bool,
    pub title: Look,
    pub heading: Look,
    pub subheading: Look,
    pub body: Look,
    pub quote: Look,
    pub list: Look,
    pub note: Look,
    pub caption: Look,
    pub table: Look,
    pub code: Look,
    pub contents: Look,
    pub header: Look,
    pub footer: Look,
    pub page_number: Look,
    /// The distance between lines, in hundredths of the book's.
    pub leading: f32,
    /// Room added between letters and between words, in hundredths of the size.
    pub letter: f32,
    pub word: f32,
    /// Room added between paragraphs, in hundredths of the size.
    pub paragraph: f32,
    /// The indent of a paragraph's first line, in hundredths of the size; `None` for the book's.
    pub indent: Option<f32>,
    /// Top, right, bottom and left margins in points; `None` for the book's own.
    pub margins: Option<[f32; 4]>,
    /// The left and right margins change places on even pages, as in a bound book.
    pub facing: bool,
    pub fit: Fit,
    /// The size of every page in points; `None` for the book's.
    pub page: Option<[f32; 2]>,
    /// Words the book prints in a colour keep it.
    pub keep_colors: bool,
    pub link_color: Option<[u8; 3]>,
    pub link_underline: bool,
    /// The lines a chapter's first letter is tall; 0 for as many as in the book, 1 for none.
    pub drop_cap: u8,
    pub ornament: Ornament,
    pub number: NumberStyle,
    pub number_place: NumberPlace,
    /// Pages the book leaves without a number get one.
    pub number_all: bool,
    pub header_text: HeaderText,
}

impl Default for PaperText {
    fn default() -> Self {
        PaperText {
            face: String::new(),
            scale: 100.0,
            weight: 0,
            italic: false,
            title: Look::default(),
            heading: Look::default(),
            subheading: Look::default(),
            body: Look::default(),
            quote: Look::default(),
            list: Look::default(),
            note: Look::default(),
            caption: Look::default(),
            table: Look::default(),
            code: Look::default(),
            contents: Look::default(),
            header: Look::default(),
            footer: Look::default(),
            page_number: Look::default(),
            leading: 100.0,
            letter: 0.0,
            word: 0.0,
            paragraph: 0.0,
            indent: None,
            margins: None,
            facing: false,
            fit: Fit::Grow,
            page: None,
            keep_colors: false,
            link_color: None,
            link_underline: false,
            drop_cap: 0,
            ornament: Ornament::Book,
            number: NumberStyle::Book,
            number_place: NumberPlace::Book,
            number_all: false,
            header_text: HeaderText::Book,
        }
    }
}

impl PaperText {
    pub const PARAGRAPHS: RangeInclusive<f32> = 0.0..=300.0;
    pub const INDENTS: RangeInclusive<f32> = 0.0..=400.0;
    /// The sides a page takes, in points.
    pub const PAGES: RangeInclusive<f32> = 144.0..=1700.0;
    pub const DROP_CAPS: RangeInclusive<u8> = 0..=4;

    /// The look of `role`; what stays as the page draws it has the body's.
    pub fn look(&self, role: Role) -> &Look {
        match role {
            Role::Title => &self.title,
            Role::Heading => &self.heading,
            Role::Subheading => &self.subheading,
            Role::Body | Role::Break | Role::Original => &self.body,
            Role::Quote => &self.quote,
            Role::List => &self.list,
            Role::Note => &self.note,
            Role::Caption => &self.caption,
            Role::Table => &self.table,
            Role::Code => &self.code,
            Role::Contents => &self.contents,
            Role::Header => &self.header,
            Role::Footer => &self.footer,
            Role::PageNumber => &self.page_number,
        }
    }

    pub fn look_mut(&mut self, role: Role) -> &mut Look {
        match role {
            Role::Title => &mut self.title,
            Role::Heading => &mut self.heading,
            Role::Subheading => &mut self.subheading,
            Role::Body | Role::Break | Role::Original => &mut self.body,
            Role::Quote => &mut self.quote,
            Role::List => &mut self.list,
            Role::Note => &mut self.note,
            Role::Caption => &mut self.caption,
            Role::Table => &mut self.table,
            Role::Code => &mut self.code,
            Role::Contents => &mut self.contents,
            Role::Header => &mut self.header,
            Role::Footer => &mut self.footer,
            Role::PageNumber => &mut self.page_number,
        }
    }

    /// The families it uses, the app's own as an empty name; `fixes` are the looks of paragraphs of their own.
    pub fn families<'a>(&'a self, fixes: &'a [Fix]) -> Vec<&'a str> {
        let mut out = vec![self.face.as_str()];
        let looks = Role::STYLED.iter().map(|role| self.look(*role)).chain(fixes.iter().filter_map(|f| f.look.as_ref()));
        for look in looks {
            let face = look.face.as_str();
            if !face.is_empty() && !out.contains(&face) {
                out.push(face);
            }
        }
        out
    }

    /// Its values brought into their ranges, as a settings file may hold any.
    #[must_use]
    pub fn clamped(mut self) -> Self {
        for role in Role::STYLED {
            let look = self.look_mut(role);
            *look = std::mem::take(look).clamped();
        }
        self.scale = within(self.scale, &SIZES, 100.0);
        self.weight = if self.weight == 0 { 0 } else { self.weight.clamp(300, 900) };
        self.leading = within(self.leading, &Look::LEADINGS, 100.0);
        self.letter = within(self.letter, &Look::LETTERS, 0.0);
        self.word = within(self.word, &Look::WORDS, 0.0);
        self.paragraph = within(self.paragraph, &Self::PARAGRAPHS, 0.0);
        self.indent = self.indent.map(|v| within(v, &Self::INDENTS, 150.0));
        self.margins = self.margins.map(|m| m.map(|v| within(v, &MARGINS, 54.0)));
        self.page = self.page.map(|p| p.map(|v| within(v, &Self::PAGES, 595.0)));
        self.drop_cap = self.drop_cap.min(*Self::DROP_CAPS.end());
        self
    }
}

/// A part the reader corrected: paragraphs like this one, or this one alone, play `role`, or have a look of their own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fix {
    /// The paragraph's [`Block::like`](crate::Block::like), or its [`Block::own`](crate::Block::own) for it alone.
    pub key: String,
    pub role: Role,
    /// Its own look, in place of its part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
}

impl Fix {
    /// Its values brought into their ranges.
    #[must_use]
    pub fn clamped(mut self) -> Self {
        self.look = self.look.map(Look::clamped);
        self
    }
}
