//! What the reader chose: the look of each part of a page.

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
    /// Text smaller than the body: notes and captions.
    Note,
    Header,
    Footer,
    PageNumber,
    /// Shown as the page draws it, moved but not set anew: a formula, a table, a drawing.
    Original,
}

impl Role {
    pub const ALL: [Role; 9] =
        [Role::Title, Role::Heading, Role::Subheading, Role::Body, Role::Note, Role::Header, Role::Footer, Role::PageNumber, Role::Original];

    /// The roles that have a [`Look`], in the order of [`PaperText::look`].
    pub const STYLED: [Role; 8] =
        [Role::Title, Role::Heading, Role::Subheading, Role::Body, Role::Note, Role::Header, Role::Footer, Role::PageNumber];

    pub fn id(self) -> &'static str {
        match self {
            Role::Title => "title",
            Role::Heading => "heading",
            Role::Subheading => "subheading",
            Role::Body => "body",
            Role::Note => "note",
            Role::Header => "header",
            Role::Footer => "footer",
            Role::PageNumber => "page-number",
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
}

impl Align {
    pub const ALL: [Align; 5] = [Align::Book, Align::Left, Align::Center, Align::Right, Align::Justify];

    pub fn id(self) -> &'static str {
        match self {
            Align::Book => "book",
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "justify",
        }
    }

    pub fn parse(id: &str) -> Option<Align> {
        Align::ALL.into_iter().find(|a| a.id() == id)
    }
}

/// The look of one part of the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// The family of its typeface; empty for the template's.
    pub face: String,
    /// Its size, in hundredths of the size the book sets its text in: a template fits books of any size.
    pub size: f32,
    /// Its colour; the template's text colour without one.
    pub color: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
    /// Left out of the page.
    pub hidden: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { face: String::new(), size: 100.0, color: None, bold: false, italic: false, align: Align::Book, hidden: false }
    }
}

/// The sizes a look takes, in hundredths of the size of the book's text.
pub const SIZES: std::ops::RangeInclusive<f32> = 50.0..=300.0;
/// The margins a page takes, in points.
pub const MARGINS: std::ops::RangeInclusive<f32> = 0.0..=200.0;

/// How a template sets the text of a book.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperText {
    /// The family of the typeface; empty for the app's own.
    pub face: String,
    pub title: Look,
    pub heading: Look,
    pub subheading: Look,
    pub body: Look,
    pub note: Look,
    pub header: Look,
    pub footer: Look,
    pub page_number: Look,
    /// The distance between lines, as a multiple of the size.
    pub line: f32,
    /// Room added to each space between words, in hundredths of the size.
    pub word: f32,
    /// Room between paragraphs, in hundredths of the size.
    pub paragraph: f32,
    /// The indent of a paragraph's first line, in hundredths of the size.
    pub indent: f32,
    /// Top, right, bottom and left margins in points; `None` for the book's own.
    pub margins: Option<[f32; 4]>,
}

impl Default for PaperText {
    fn default() -> Self {
        let look = |size: f32| Look { size, ..Look::default() };
        PaperText {
            face: String::new(),
            title: Look { bold: true, ..look(180.0) },
            heading: Look { bold: true, ..look(140.0) },
            subheading: Look { bold: true, ..look(115.0) },
            body: look(100.0),
            note: look(84.0),
            header: look(78.0),
            footer: look(78.0),
            page_number: look(78.0),
            line: 1.35,
            word: 0.0,
            paragraph: 0.0,
            indent: 150.0,
            margins: None,
        }
    }
}

impl PaperText {
    pub const LINES: std::ops::RangeInclusive<f32> = 1.0..=2.5;
    pub const WORDS: std::ops::RangeInclusive<f32> = -10.0..=60.0;
    pub const PARAGRAPHS: std::ops::RangeInclusive<f32> = 0.0..=200.0;
    pub const INDENTS: std::ops::RangeInclusive<f32> = 0.0..=400.0;

    /// The look of `role`; what stays as the page draws it has the body's.
    pub fn look(&self, role: Role) -> &Look {
        match role {
            Role::Title => &self.title,
            Role::Heading => &self.heading,
            Role::Subheading => &self.subheading,
            Role::Body | Role::Original => &self.body,
            Role::Note => &self.note,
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
            Role::Body | Role::Original => &mut self.body,
            Role::Note => &mut self.note,
            Role::Header => &mut self.header,
            Role::Footer => &mut self.footer,
            Role::PageNumber => &mut self.page_number,
        }
    }

    /// The families it uses, the app's own as an empty name.
    pub fn families(&self) -> Vec<&str> {
        let mut out = vec![self.face.as_str()];
        for role in Role::STYLED {
            let face = self.look(role).face.as_str();
            if !face.is_empty() && !out.contains(&face) {
                out.push(face);
            }
        }
        out
    }

    /// Its values brought into their ranges, as a settings file may hold any.
    #[must_use]
    pub fn clamped(mut self) -> Self {
        let within =
            |v: f32, range: std::ops::RangeInclusive<f32>, usual: f32| if v.is_finite() { v.clamp(*range.start(), *range.end()) } else { usual };
        let usual = PaperText::default();
        for role in Role::STYLED {
            let size = usual.look(role).size;
            let look = self.look_mut(role);
            look.size = within(look.size, SIZES, size);
        }
        self.line = within(self.line, Self::LINES, usual.line);
        self.word = within(self.word, Self::WORDS, usual.word);
        self.paragraph = within(self.paragraph, Self::PARAGRAPHS, usual.paragraph);
        self.indent = within(self.indent, Self::INDENTS, usual.indent);
        self.margins = self.margins.map(|m| m.map(|v| within(v, MARGINS, 54.0)));
        self
    }
}

/// A part the reader corrected: paragraphs like this one, or this one alone, play `role`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fix {
    /// The paragraph's [`Block::like`](crate::Block::like), or its [`Block::own`](crate::Block::own) for it alone.
    pub key: String,
    pub role: Role,
}
