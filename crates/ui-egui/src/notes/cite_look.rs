//! How a citation looks in a note: its shape and where its colours come from. Settings › Notes chooses both; the file is
//! the same whatever is chosen.

use egui::Color32;

use super::NotesStyle;

/// The shape of a citation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CiteLook {
    /// A tinted card with a bar at its side.
    #[default]
    Card,
    /// A bar at its side alone.
    Line,
    /// A thin frame around it.
    Frame,
    /// A large quotation mark beside it.
    Marks,
    /// Its words marked as with a highlighter.
    Marker,
}

impl CiteLook {
    pub const ALL: [Self; 5] = [Self::Card, Self::Line, Self::Frame, Self::Marks, Self::Marker];

    pub fn id(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Line => "line",
            Self::Frame => "frame",
            Self::Marks => "marks",
            Self::Marker => "marker",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Card => tl!("Card"),
            Self::Line => tl!("Side line"),
            Self::Frame => tl!("Frame"),
            Self::Marks => tl!("Quotation mark"),
            Self::Marker => tl!("Marker"),
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|look| look.id() == id)
    }
}

/// Where a citation's colours come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CiteInk {
    /// The app's theme.
    #[default]
    Theme,
    /// The theme's accent.
    Accent,
    /// The Paper theme the book's pages are shown in.
    Page,
}

impl CiteInk {
    pub const ALL: [Self; 3] = [Self::Theme, Self::Accent, Self::Page];

    pub fn id(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::Accent => "accent",
            Self::Page => "page",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Theme => tl!("The app's theme"),
            Self::Accent => tl!("The accent colour"),
            Self::Page => tl!("The book's Paper theme"),
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|ink| ink.id() == id)
    }
}

/// The colours of the page a note is about: its paper, its words and its headings.
pub type PageInks = [Color32; 3];

/// A citation's colours.
#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub(super) struct Tone {
    /// What is behind it, for the shapes that have a ground.
    pub ground: Color32,
    /// The bar, the frame, the quotation mark and the marker.
    pub tint: Color32,
    pub words: Color32,
    pub title: Color32,
}

fn relative_luminance(c: Color32) -> f32 {
    let linear = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `ink`, moved towards `sure` until it reads on `ground`.
pub(super) fn legible(ink: Color32, sure: Color32, ground: Color32) -> Color32 {
    (0..=10).map(|step| ink.lerp_to_gamma(sure, step as f32 / 10.0)).find(|c| contrast(*c, ground) >= 4.5).unwrap_or(sure)
}

impl Tone {
    /// The colours of a citation in `style`, on a note of `text` on `paper` with the accent `link` and the usual colour of
    /// quotes `quote`; `page` is the book's.
    pub fn of(style: &NotesStyle, [text, faint, paper]: [Color32; 3], link: Color32, quote: Color32, page: Option<PageInks>) -> Self {
        let own = |tint: Color32| paper.lerp_to_gamma(tint, 0.12);
        let grounded = matches!(style.cite, CiteLook::Card | CiteLook::Frame);
        match (style.cite_ink, page) {
            (CiteInk::Page, Some([sheet, words, heading])) if grounded => {
                Self { ground: sheet, tint: heading, words: legible(words, words, sheet), title: legible(heading, words, sheet) }
            }
            (CiteInk::Page, Some([_, _, heading])) => {
                let tint = legible(heading, text, paper);
                Self { ground: paper, tint, words: text, title: tint }
            }
            (CiteInk::Accent, _) => Self { ground: own(link), tint: link, words: text, title: legible(link, text, own(link)) },
            _ => Self { ground: own(quote), tint: quote, words: legible(quote, text, own(quote)), title: legible(faint, text, own(quote)) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever the theme and the page, a citation's words and title can be read on what is under them.
    #[test]
    fn every_look_can_be_read_on_its_ground() {
        let (white, black) = (Color32::WHITE, Color32::BLACK);
        let grey = |v: u8| Color32::from_gray(v);
        let pages = [None, Some([white, black, black]), Some([Color32::from_rgb(0xee, 0xdd, 0xba), Color32::from_rgb(0x4a, 0x35, 0x24), grey(0x90)])];
        for [text, faint, paper] in [[grey(0xdd), grey(0x88), grey(0x1a)], [grey(0x20), grey(0x90), white]] {
            for (cite, cite_ink) in CiteLook::ALL.into_iter().flat_map(|look| CiteInk::ALL.map(|ink| (look, ink))) {
                for page in pages {
                    let mut style = NotesStyle::default();
                    (style.cite, style.cite_ink) = (cite, cite_ink);
                    let tone = Tone::of(&style, [text, faint, paper], grey(0x7a), Color32::from_rgb(0x5a, 0x80, 0xa0), page);
                    for ink in [tone.words, tone.title] {
                        assert!(contrast(ink, tone.ground) >= 4.5, "{cite:?} {cite_ink:?} {page:?}: {tone:?}");
                    }
                }
            }
        }
    }
}
