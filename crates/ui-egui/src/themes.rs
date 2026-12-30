//! MyApp's own interface themes: four quiet neutral sets, [`BASES`], that wear any of the [`ACCENTS`]; the cool-toned sets
//! of earlier versions, [`PALETTES`]; and the person's own themes made from a background, a text and an accent colour.
//! Settings ▸ Appearance picks one light and one dark theme; the window wears the light one in light mode and the dark one
//! in dark mode.
//!
//! The colours are set here, not derived by the framework, and each set keeps body, secondary and accent text at
//! 4.5:1 or more against every surface it sits on (a test checks it).

use std::sync::{Arc, Mutex};

use craft::theme::ThemeDef;

/// One theme's colours: the framework's colour tokens, for one mode.
struct Palette {
    /// The id the settings keep.
    id: &'static str,
    /// A dark theme; otherwise light.
    dark: bool,
    /// The accent hue the framework derives the tokens this list leaves out from.
    accent: &'static str,
    /// The grey family the framework derives the tokens this list leaves out from.
    neutral: &'static str,
    tokens: [(&'static str, &'static str); 19],
}

/// The light theme a fresh install shows.
pub const DEFAULT_LIGHT: &str = "white";
/// The dark theme a fresh install shows.
pub const DEFAULT_DARK: &str = "gray";
/// The themes a fresh install of an earlier version showed, light and dark.
pub const EARLIER_DEFAULTS: (&str, &str) = ("gelo", "meia-noite");
/// The accent choice that leaves each theme its own accent.
pub const OWN_ACCENT: &str = "theme";

/// The accent without a colour: light gray on the dark themes, dark gray on the light ones.
const NEUTRAL_ACCENT: &str = "neutral";
/// [`NEUTRAL_ACCENT`] on a light theme.
const NEUTRAL_ON_LIGHT: [u8; 3] = [0x3c, 0x3f, 0x45];

/// The id prefix of a theme the person made.
pub const CUSTOM_PREFIX: &str = "custom:";
/// The most themes the person can keep.
pub const MAX_CUSTOM: usize = 30;
/// The longest theme name.
pub const MAX_NAME_CHARS: usize = 40;
/// The contrast every text colour keeps against the surfaces it sits on (WCAG AA).
const MIN_CONTRAST: f32 = 4.5;

/// A theme the person made: a name, light or dark, and three colours the rest of the theme is worked out from.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CustomTheme {
    pub name: String,
    /// A dark theme; otherwise light.
    pub dark: bool,
    /// The window's and the panels' colour.
    pub background: [u8; 3],
    /// The text's colour.
    pub text: [u8; 3],
    /// The colour of buttons, selections and focus rings.
    pub accent: [u8; 3],
}

impl CustomTheme {
    /// The id the settings keep for it.
    pub fn id(&self) -> String {
        format!("{CUSTOM_PREFIX}{}", self.name)
    }

    /// A starting point for a new theme of the kind `dark` asks for.
    pub fn starter(dark: bool) -> Self {
        if dark {
            Self { name: String::new(), dark, background: [0x1b, 0x1f, 0x27], text: [0xe6, 0xe8, 0xee], accent: [0x6a, 0xa8, 0xff] }
        } else {
            Self { name: String::new(), dark, background: [0xfa, 0xf7, 0xf0], text: [0x22, 0x22, 0x22], accent: [0x2f, 0x6f, 0xeb] }
        }
    }
}

/// A neutral theme that wears the accent the person picks. The arrangement of greys and the accent hues follow roszena's
/// themes, with its author credited in `docs/contributors.md`; the texts and lines that were hard to read there are
/// moved until they read (see [`base_json`]).
struct Base {
    id: &'static str,
    dark: bool,
    /// The accent the theme wears by itself, an [`ACCENTS`] id.
    accent: &'static str,
    /// The window behind the panels.
    window: [u8; 3],
    /// The room around the pages.
    canvas: [u8; 3],
    /// The bars and the columns.
    panel: [u8; 3],
    /// Menus and popovers.
    raised: [u8; 3],
    hover: [u8; 3],
    pressed: [u8; 3],
    text: [u8; 3],
    muted: [u8; 3],
    faint: [u8; 3],
}

/// The neutral themes, light first.
const BASES: [Base; 4] = [
    Base {
        id: "white",
        dark: false,
        accent: NEUTRAL_ACCENT,
        window: [0xf4, 0xf6, 0xf9],
        canvas: [0xf4, 0xf6, 0xf9],
        panel: [0xff, 0xff, 0xff],
        raised: [0xff, 0xff, 0xff],
        hover: [0xf0, 0xf2, 0xf6],
        pressed: [0xe8, 0xec, 0xf2],
        text: [0x16, 0x1b, 0x24],
        muted: [0x52, 0x5c, 0x6b],
        faint: [0x8b, 0x95, 0xa3],
    },
    Base {
        id: "gray",
        dark: true,
        accent: NEUTRAL_ACCENT,
        window: [0x18, 0x18, 0x18],
        canvas: [0x12, 0x12, 0x12],
        panel: [0x1e, 0x1e, 0x1e],
        raised: [0x23, 0x23, 0x23],
        hover: [0x27, 0x27, 0x27],
        pressed: [0x2d, 0x2d, 0x2d],
        text: [0xd2, 0xd2, 0xd2],
        muted: [0x9a, 0x9a, 0x9a],
        faint: [0x71, 0x71, 0x71],
    },
    Base {
        id: "graphite",
        dark: true,
        accent: NEUTRAL_ACCENT,
        window: [0x11, 0x11, 0x11],
        canvas: [0x0b, 0x0b, 0x0b],
        panel: [0x17, 0x17, 0x17],
        raised: [0x1d, 0x1d, 0x1d],
        hover: [0x24, 0x24, 0x24],
        pressed: [0x2c, 0x2c, 0x2c],
        text: [0xd2, 0xd2, 0xd2],
        muted: [0x98, 0x98, 0x98],
        faint: [0x6b, 0x6b, 0x6b],
    },
    Base {
        id: "nk",
        dark: true,
        accent: "amber",
        window: [0x1c, 0x1c, 0x1c],
        canvas: [0x2e, 0x2e, 0x2e],
        panel: [0x26, 0x26, 0x26],
        raised: [0x2e, 0x2e, 0x2e],
        hover: [0x36, 0x36, 0x36],
        pressed: [0x3e, 0x3e, 0x3e],
        text: [0xc4, 0xc4, 0xc4],
        muted: [0x80, 0x80, 0x80],
        faint: [0x80, 0x80, 0x80],
    },
];

/// The accents the neutral themes wear: the id the settings keep and the colour.
const ACCENTS: [(&str, [u8; 3]); 12] = [
    (NEUTRAL_ACCENT, [0xc6, 0xc6, 0xc6]),
    ("oxblood", [0x98, 0x34, 0x34]),
    ("amber", [0xe7, 0x82, 0x0d]),
    ("rust", [0xc2, 0x41, 0x0c]),
    ("ochre", [0xb7, 0x79, 0x1f]),
    ("moss", [0x3f, 0x7d, 0x4e]),
    ("teal", [0x2f, 0x7d, 0x7a]),
    ("cobalt", [0x3b, 0x63, 0xc4]),
    ("blue", [0x7a, 0xa2, 0xff]),
    ("violet", [0x6d, 0x4f, 0xc2]),
    ("plum", [0xb5, 0x42, 0x7a]),
    ("slate", [0x5b, 0x64, 0x72]),
];

/// Status hues, the same in every theme.
const STATUS: [(&str, &str); 4] = [("bad", "#ff6259"), ("good", "#3fd6b8"), ("info", "#4b8bf5"), ("warn", "#ffc14d")];

/// The themes of earlier versions, light first. Light panels and raised surfaces stay white, as the page's paper is: the page view lays the
/// panel colour over it in places, and the cool tint lives in the window background, the canvas, the lines and the accent.
const PALETTES: [Palette; 9] = [
    Palette {
        id: "gelo",
        dark: false,
        accent: "#2f6feb",
        neutral: "#1a2230",
        tokens: [
            ("surface.background", "#e9ecf1"),
            ("surface.canvas", "#f4f7fb"),
            ("surface.chrome", "#f9fbfd"),
            ("surface.panel", "#ffffff"),
            ("surface.raised", "#ffffff"),
            ("surface.sunken", "#ffffff"),
            ("line.border", "#d6dde7"),
            ("line.divider", "#e6eaf0"),
            ("line.focus", "#2f6feb"),
            ("state.hover", "#edf3fc"),
            ("state.pressed", "#e1eafb"),
            ("state.selected", "#dde7fa"),
            ("accent.solid", "#2f6feb"),
            ("accent.soft", "#e1eafb"),
            ("accent.text", "#2b61c9"),
            ("text.normal", "#1a2230"),
            ("text.muted", "#606671"),
            ("text.faint", "#616872"),
            ("text.on_accent", "#ffffff"),
        ],
    },
    Palette {
        id: "ardosia-clara",
        dark: false,
        accent: "#4a5d78",
        neutral: "#1c2330",
        tokens: [
            ("surface.background", "#e4e7eb"),
            ("surface.canvas", "#eef1f5"),
            ("surface.chrome", "#f6f7fa"),
            ("surface.panel", "#ffffff"),
            ("surface.raised", "#ffffff"),
            ("surface.sunken", "#ffffff"),
            ("line.border", "#d6d8de"),
            ("line.divider", "#e4e6ea"),
            ("line.focus", "#4a5d78"),
            ("state.hover", "#eceef2"),
            ("state.pressed", "#e1e5ea"),
            ("state.selected", "#dee1e8"),
            ("accent.solid", "#4a5d78"),
            ("accent.soft", "#e1e5ea"),
            ("accent.text", "#4a5d78"),
            ("text.normal", "#1c2330"),
            ("text.muted", "#5e636d"),
            ("text.faint", "#5e646e"),
            ("text.on_accent", "#ffffff"),
        ],
    },
    Palette {
        id: "nevoa",
        dark: false,
        accent: "#1f8a8a",
        neutral: "#16292b",
        tokens: [
            ("surface.background", "#e3ecec"),
            ("surface.canvas", "#eef6f6"),
            ("surface.chrome", "#f6fafa"),
            ("surface.panel", "#ffffff"),
            ("surface.raised", "#ffffff"),
            ("surface.sunken", "#ffffff"),
            ("line.border", "#d3dede"),
            ("line.divider", "#e2eaea"),
            ("line.focus", "#1d8282"),
            ("state.hover", "#e9f3f3"),
            ("state.pressed", "#dceded"),
            ("state.selected", "#d8eaea"),
            ("accent.solid", "#1d8282"),
            ("accent.soft", "#dceded"),
            ("accent.text", "#1d7171"),
            ("text.normal", "#16292b"),
            ("text.muted", "#5a6869"),
            ("text.faint", "#5a696a"),
            ("text.on_accent", "#ffffff"),
        ],
    },
    Palette {
        id: "papel-frio",
        dark: false,
        accent: "#3c4048",
        neutral: "#1e2024",
        tokens: [
            ("surface.background", "#e7e8e8"),
            ("surface.canvas", "#f2f3f2"),
            ("surface.chrome", "#f8f8f8"),
            ("surface.panel", "#ffffff"),
            ("surface.raised", "#ffffff"),
            ("surface.sunken", "#ffffff"),
            ("line.border", "#d7d7d8"),
            ("line.divider", "#e5e6e6"),
            ("line.focus", "#3c4048"),
            ("state.hover", "#ededed"),
            ("state.pressed", "#e1e2e3"),
            ("state.selected", "#dededf"),
            ("accent.solid", "#3c4048"),
            ("accent.soft", "#e1e2e3"),
            ("accent.text", "#3c4048"),
            ("text.normal", "#1e2024"),
            ("text.muted", "#606164"),
            ("text.faint", "#606165"),
            ("text.on_accent", "#ffffff"),
        ],
    },
    Palette {
        id: "meia-noite",
        dark: true,
        accent: "#4c8dff",
        neutral: "#1c2431",
        tokens: [
            ("surface.background", "#0d1420"),
            ("surface.canvas", "#0f1724"),
            ("surface.chrome", "#1c2431"),
            ("surface.panel", "#1c2431"),
            ("surface.raised", "#242c39"),
            ("surface.sunken", "#0e1622"),
            ("line.border", "#354053"),
            ("line.divider", "#2b3545"),
            ("line.focus", "#4c8dff"),
            ("state.hover", "#212e46"),
            ("state.pressed", "#243654"),
            ("state.selected", "#283d62"),
            ("accent.solid", "#4c8dff"),
            ("accent.soft", "#26395a"),
            ("accent.text", "#7aaafc"),
            ("text.normal", "#e6ecf5"),
            ("text.muted", "#a5acb6"),
            ("text.faint", "#a2a9b3"),
            ("text.on_accent", "#0d1420"),
        ],
    },
    Palette {
        id: "ardosia",
        dark: true,
        accent: "#7c93b8",
        neutral: "#272f3c",
        tokens: [
            ("surface.background", "#181f2a"),
            ("surface.canvas", "#1b2330"),
            ("surface.chrome", "#272f3c"),
            ("surface.panel", "#272f3c"),
            ("surface.raised", "#2f3743"),
            ("surface.sunken", "#19212d"),
            ("line.border", "#414a57"),
            ("line.divider", "#363f4c"),
            ("line.focus", "#7c93b8"),
            ("state.hover", "#303948"),
            ("state.pressed", "#354051"),
            ("state.selected", "#3b475a"),
            ("accent.solid", "#7c93b8"),
            ("accent.soft", "#384355"),
            ("accent.text", "#a8b7d0"),
            ("text.normal", "#e4e9f0"),
            ("text.muted", "#b2b7bf"),
            ("text.faint", "#afb5be"),
            ("text.on_accent", "#181f2a"),
        ],
    },
    Palette {
        id: "grafite",
        dark: true,
        accent: "#a9b1bd",
        neutral: "#28292c",
        tokens: [
            ("surface.background", "#191a1c"),
            ("surface.canvas", "#1c1d20"),
            ("surface.chrome", "#28292c"),
            ("surface.panel", "#28292c"),
            ("surface.raised", "#303234"),
            ("surface.sunken", "#1a1b1e"),
            ("line.border", "#45464a"),
            ("line.divider", "#393a3e"),
            ("line.focus", "#a9b1bd"),
            ("state.hover", "#35373a"),
            ("state.pressed", "#3e4045"),
            ("state.selected", "#474a4f"),
            ("accent.solid", "#a9b1bd"),
            ("accent.soft", "#424449"),
            ("accent.text", "#b4bbc6"),
            ("text.normal", "#e8eaed"),
            ("text.muted", "#babbbe"),
            ("text.faint", "#b7b9bc"),
            ("text.on_accent", "#191a1c"),
        ],
    },
    Palette {
        id: "oceano",
        dark: true,
        accent: "#2bb3b1",
        neutral: "#1b2e34",
        tokens: [
            ("surface.background", "#0c1e23"),
            ("surface.canvas", "#0e2228"),
            ("surface.chrome", "#1b2e34"),
            ("surface.panel", "#1b2e34"),
            ("surface.raised", "#23373c"),
            ("surface.sunken", "#0d2026"),
            ("line.border", "#324b50"),
            ("line.divider", "#283f45"),
            ("line.focus", "#2bb3b1"),
            ("state.hover", "#1d3b40"),
            ("state.pressed", "#1e4549"),
            ("state.selected", "#1f4e52"),
            ("accent.solid", "#2bb3b1"),
            ("accent.soft", "#1e494d"),
            ("accent.text", "#66c7c5"),
            ("text.normal", "#e2f1f1"),
            ("text.muted", "#aababc"),
            ("text.faint", "#a8b9ba"),
            ("text.on_accent", "#0c1e23"),
        ],
    },
    Palette {
        id: "indigo",
        dark: true,
        accent: "#7a86ff",
        neutral: "#23263a",
        tokens: [
            ("surface.background", "#131728"),
            ("surface.canvas", "#161a2e"),
            ("surface.chrome", "#23263a"),
            ("surface.panel", "#23263a"),
            ("surface.raised", "#2b2f42"),
            ("surface.sunken", "#15182b"),
            ("line.border", "#3e415b"),
            ("line.divider", "#33364d"),
            ("line.focus", "#7a86ff"),
            ("state.hover", "#2c304e"),
            ("state.pressed", "#32365b"),
            ("state.selected", "#383d69"),
            ("accent.solid", "#7a86ff"),
            ("accent.soft", "#343961"),
            ("accent.text", "#9fa7fc"),
            ("text.normal", "#e7e8f7"),
            ("text.muted", "#acaebf"),
            ("text.faint", "#aaabbc"),
            ("text.on_accent", "#131728"),
        ],
    },
];

/// The name the settings show for MyApp's theme `id`, in the interface language; `None` for an id no theme has.
pub fn name(id: &str) -> Option<&'static str> {
    name_of(id)
}

fn name_of(id: &str) -> Option<&'static str> {
    Some(match id {
        "white" => tl!("White"),
        "gray" => tl!("Gray"),
        "graphite" => tl!("Graphite"),
        "nk" => "Nk",
        "gelo" => tl!("Ice"),
        "ardosia-clara" => tl!("Light slate"),
        "nevoa" => tl!("Mist"),
        "papel-frio" => tl!("Cool paper"),
        "meia-noite" => tl!("Midnight"),
        "ardosia" => tl!("Slate"),
        "grafite" => tl!("Cool graphite"),
        "oceano" => tl!("Ocean"),
        "indigo" => tl!("Indigo"),
        _ => return None,
    })
}

/// The name the settings show for accent `id`, in the interface language; `None` for an id no accent has.
fn accent_name(id: &str) -> Option<&'static str> {
    Some(match id {
        OWN_ACCENT => tl!("The theme's own"),
        NEUTRAL_ACCENT => tl!("No colour"),
        "oxblood" => tl!("Oxblood"),
        "amber" => tl!("Amber"),
        "rust" => tl!("Rust red"),
        "ochre" => tl!("Ochre"),
        "moss" => tl!("Moss"),
        "teal" => tl!("Teal"),
        "cobalt" => tl!("Cobalt"),
        "blue" => tl!("Blue"),
        "violet" => tl!("Violet"),
        "plum" => tl!("Plum"),
        "slate" => tl!("Slate"),
        _ => return None,
    })
}

/// The accents for a choice: id and name, the theme's own first.
pub fn accents() -> impl Iterator<Item = (&'static str, &'static str)> {
    std::iter::once(OWN_ACCENT).chain(ACCENTS.iter().map(|(id, _)| *id)).filter_map(|id| Some((id, accent_name(id)?)))
}

/// `id` when it names an accent, else the choice of the theme's own.
pub fn known_accent(id: &str) -> &'static str {
    ACCENTS.iter().map(|(known, _)| *known).find(|known| *known == id).unwrap_or(OWN_ACCENT)
}

/// The ids of the light themes (`dark` false) or the dark ones, in the order the settings list them: the neutral ones,
/// then those of earlier versions.
pub fn ids(dark: bool) -> impl Iterator<Item = &'static str> {
    let earlier = PALETTES.iter().filter(move |p| p.dark == dark).map(|p| p.id);
    BASES.iter().filter(move |b| b.dark == dark).map(|b| b.id).chain(earlier)
}

/// `id` when it names a theme of that kind (light or dark), one of MyApp's or one of `custom`, else the default one.
pub fn known(id: &str, dark: bool, custom: &[CustomTheme]) -> String {
    if let Some(found) = ids(dark).find(|known| *known == id) {
        return found.to_owned();
    }
    if custom.iter().any(|t| t.dark == dark && t.id() == id) {
        return id.to_owned();
    }
    (if dark { DEFAULT_DARK } else { DEFAULT_LIGHT }).to_owned()
}

/// The themes of one kind (light or dark) for a choice: id and name, MyApp's first (those of earlier versions marked so),
/// then the person's own.
pub fn entries(dark: bool, custom: &[CustomTheme]) -> Vec<(String, String)> {
    ids(dark)
        .filter_map(|id| {
            let name = name(id)?;
            let earlier = PALETTES.iter().any(|p| p.id == id);
            let label = if earlier { crate::i18n::fmt(tl!("{name} (earlier theme)"), &[("name", name)]) } else { name.to_owned() };
            Some((id.to_owned(), label))
        })
        .chain(custom.iter().filter(|t| t.dark == dark).map(|t| (t.id(), t.name.clone())))
        .collect()
}

/// A theme name made usable: trimmed, without control characters, and at most [`MAX_NAME_CHARS`] long.
pub fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect::<String>().trim().to_owned()
}

/// Why `theme` can't be saved beside `saved`, or `None` when it can: a name is needed and must be new, and every text
/// colour must read at 4.5:1 on every surface once the theme is worked out.
pub fn refused(saved: &[CustomTheme], theme: &CustomTheme) -> Option<&'static str> {
    let name = clean_name(&theme.name);
    if name.is_empty() {
        return Some(tl!("Type a name for the theme."));
    }
    if saved.len() >= MAX_CUSTOM {
        return Some(tl!("There are already 30 themes. Delete one first."));
    }
    let taken = |other: &str| other.eq_ignore_ascii_case(&name);
    if saved.iter().any(|t| taken(&t.name)) || ids(false).chain(ids(true)).filter_map(name_of).any(taken) {
        return Some(tl!("A theme has this name already."));
    }
    if !readable(theme) {
        return Some(tl!("The text is hard to read on this background. Pick colours with more contrast."));
    }
    None
}

/// Whether every text colour of `theme`, as the framework works it out, reads at 4.5:1 on every surface.
pub fn readable(theme: &CustomTheme) -> bool {
    use craft::theme::{Appearance, Contrast, Mode};
    let Some(def) = build_custom(theme) else { return false };
    let mode = if theme.dark { Mode::Dark } else { Mode::Light };
    let appearance =
        Appearance { mode, contrast: Contrast::Standard, size: Default::default(), text_size: Default::default(), reduced_motion: false };
    let c = craft::theme::resolve(&def, appearance, None).tokens.color;
    let surfaces = [c.surface.background, c.surface.canvas, c.surface.panel, c.surface.raised, c.state.hover, c.state.selected];
    [c.text.normal, c.text.muted, c.text.faint, c.accent.text]
        .into_iter()
        .all(|text| surfaces.into_iter().all(|surface| contrast(text, surface) >= MIN_CONTRAST))
        && contrast(c.text.on_accent, c.accent.solid) >= MIN_CONTRAST
}

/// The contrast ratio of two colours (WCAG).
fn contrast(a: craft::theme::color::Rgba, b: craft::theme::color::Rgba) -> f32 {
    fn lum(c: craft::theme::color::Rgba) -> f32 {
        let [r, g, b, _] = c.0;
        let lin = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.039_28 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// `a` moved `t` of the way to `b`.
fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round().clamp(0.0, 255.0) as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// The colours of a theme the person made, as the theme format writes them: the panels in its background, the window
/// behind them a shade towards the text, hover and selection shades of the background, and secondary text as far
/// towards the background as still reads on all of them. The framework works out the rest from the seeds.
fn custom_json(t: &CustomTheme) -> serde_json::Value {
    let window = mix(t.background, t.text, 0.06);
    let hover = mix(t.background, t.text, 0.06);
    let selected = mix(t.background, t.accent, 0.2);
    let pressed = mix(t.background, t.accent, 0.14);
    let surfaces = [t.background, window, hover, selected, pressed];
    // The faintest mix of the text towards the background that keeps 4.5:1 on every surface, at most `limit` of the way.
    let secondary = |limit: f32| {
        (0..=20)
            .map(|step| limit * (1.0 - step as f32 / 20.0))
            .map(|share| mix(t.text, t.background, share))
            .find(|c| surfaces.iter().all(|s| contrast_rgb(*c, *s) >= MIN_CONTRAST + 0.1))
            .unwrap_or(t.text)
    };
    serde_json::json!({
        "seeds": { "accent": hex(t.accent), "neutral": hex(t.text) },
        "surface.background": hex(window),
        "surface.canvas": hex(window),
        "surface.chrome": hex(t.background),
        "surface.panel": hex(t.background),
        "surface.raised": hex(t.background),
        "surface.sunken": hex(t.background),
        "state.hover": hex(hover),
        "state.pressed": hex(pressed),
        "state.selected": hex(selected),
        "accent.solid": hex(t.accent),
        "accent.soft": hex(pressed),
        "line.focus": hex(t.accent),
        "text.normal": hex(t.text),
        "text.muted": hex(secondary(0.3)),
        "text.faint": hex(secondary(0.4)),
    })
}

fn contrast_rgb(a: [u8; 3], b: [u8; 3]) -> f32 {
    contrast(craft::theme::color::Rgba([a[0], a[1], a[2], 255]), craft::theme::color::Rgba([b[0], b[1], b[2], 255]))
}

/// A theme that wears `t` in both modes, to check it.
fn build_custom(t: &CustomTheme) -> Option<ThemeDef> {
    let mode = custom_json(t);
    build_from("custom", (t.accent, mode.clone()), mode)
}

/// `colour` moved towards `end` only as far as it takes to stand `least`:1 against every one of `surfaces`.
fn readable_on(colour: [u8; 3], end: [u8; 3], surfaces: &[[u8; 3]], least: f32) -> [u8; 3] {
    (0..=40).map(|step| mix(colour, end, step as f32 / 40.0)).find(|c| surfaces.iter().all(|s| contrast_rgb(*c, *s) >= least)).unwrap_or(end)
}

/// The colours of the neutral theme `b` wearing `accent`, as the theme format writes them. Text keeps 4.5:1 and the accent's
/// lines 3:1 on every surface: a colour short of that is moved towards the text's end of the scale.
fn base_json(b: &Base, accent: [u8; 3]) -> serde_json::Value {
    const LINE_CONTRAST: f32 = 3.0;
    let end = if b.dark { [0xff; 3] } else { [0; 3] };
    // The lines stay close to the surfaces they part: the surfaces' own shades do most of it.
    let quiet = |t: f32| hex(mix(b.panel, if b.dark { end } else { b.text }, t));
    // An accent without a colour is as light as the text: far less of it marks a choice.
    let colourless = accent.iter().max() == accent.iter().min() || accent == NEUTRAL_ON_LIGHT;
    let (selected, soft, edge) = match (b.dark, colourless) {
        (true, true) => (0.11, 0.14, 0.2),
        (true, false) => (0.24, 0.3, 0.42),
        (false, true) => (0.08, 0.1, 0.18),
        (false, false) => (0.12, 0.16, 0.3),
    };
    let edge = hex(mix(b.panel, accent, edge));
    let selected = mix(b.panel, accent, selected);
    let soft = mix(b.panel, accent, soft);
    let surfaces = [b.window, b.canvas, b.panel, b.raised, b.hover, b.pressed, selected, soft];
    let text = |colour| hex(readable_on(colour, end, &surfaces, MIN_CONTRAST + 0.1));
    let (white, black) = ([0xff; 3], [0x12; 3]);
    let on_accent = if contrast_rgb(white, accent) >= contrast_rgb(black, accent) { white } else { black };
    let solid = readable_on(accent, if on_accent == white { [0; 3] } else { [0xff; 3] }, &[on_accent], MIN_CONTRAST + 0.1);
    serde_json::json!({
        "seeds": { "accent": hex(accent), "neutral": hex(b.text) },
        "surface.background": hex(b.window),
        "surface.canvas": hex(b.canvas),
        "surface.chrome": hex(b.panel),
        "surface.panel": hex(b.panel),
        "surface.raised": hex(b.raised),
        "surface.sunken": hex(if b.dark { b.window } else { b.panel }),
        "line.border": quiet(0.08),
        "line.divider": quiet(0.045),
        "line.control_edge": quiet(0.1),
        "line.frame": quiet(0.045),
        "accent.border": edge,
        "line.focus": hex(readable_on(accent, end, &surfaces, LINE_CONTRAST + 0.1)),
        "state.hover": hex(b.hover),
        "state.pressed": hex(b.pressed),
        "state.selected": hex(selected),
        "accent.solid": hex(solid),
        "accent.soft": hex(soft),
        "accent.text": text(accent),
        "text.normal": hex(b.text),
        "text.muted": text(b.muted),
        "text.faint": text(b.faint),
        "text.on_accent": hex(on_accent),
    })
}

/// The accent the neutral theme `b` wears with `accent` chosen.
fn accent_of(b: &Base, accent: &str) -> [u8; 3] {
    let find = |id: &str| ACCENTS.iter().find(|(known, _)| *known == id).map(|(_, colour)| *colour);
    let chosen = if find(accent).is_some() { accent } else { b.accent };
    if chosen == NEUTRAL_ACCENT && !b.dark {
        return NEUTRAL_ON_LIGHT;
    }
    find(chosen).unwrap_or(ACCENTS[0].1)
}

/// The colours of one mode as the theme format writes them.
fn mode_json(p: &Palette) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("seeds".into(), serde_json::json!({ "accent": p.accent, "neutral": p.neutral }));
    for (token, colour) in p.tokens {
        map.insert(token.into(), colour.into());
    }
    serde_json::Value::Object(map)
}

/// `#rrggbb` as bytes; black for anything else.
fn rgb(hex: &str) -> [u8; 3] {
    let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0);
    [byte(1), byte(3), byte(5)]
}

/// A theme from the light and the dark mode's colours; `key` makes its id.
fn build_from(key: &str, (accent, mut light): ([u8; 3], serde_json::Value), mut dark: serde_json::Value) -> Option<ThemeDef> {
    // The frames' headers are drawn on the background's colour: on the panels' own, a header is part of its panel.
    for mode in [&mut light, &mut dark] {
        if let Some(panel) = mode.get("surface.panel").cloned() {
            mode["surface.background"] = panel;
        }
    }
    let status: serde_json::Map<_, _> = STATUS.iter().map(|(k, v)| ((*k).to_string(), serde_json::Value::from(*v))).collect();
    let neutral = light.pointer("/seeds/neutral").cloned().unwrap_or_else(|| "#202020".into());
    let file = serde_json::json!({
        "schema": "craft-design-theme",
        "schema_version": 1,
        "id": format!("myapp.{key}"),
        "name": key,
        "version": 1,
        "variants": "both",
        "contrast_intent": "standard",
        "seeds": { "accent": hex(accent), "neutral": neutral, "status": status },
        "shape": null,
        "light": light,
        "dark": dark,
    });
    let bytes = serde_json::to_vec(&file).ok()?;
    match craft::theme::format::parse(&bytes) {
        Ok(parsed) => Some(parsed.theme),
        Err(e) => {
            log::warn!("theme {key} could not be built: {e:?}");
            None
        }
    }
}

/// The accent and the colours of the theme `id`, one of MyApp's wearing `accent` or one of `custom`.
fn colours_of(id: &str, accent: &str, custom: &[CustomTheme]) -> Option<([u8; 3], serde_json::Value)> {
    if let Some(base) = BASES.iter().find(|b| b.id == id) {
        let accent = accent_of(base, accent);
        return Some((accent, base_json(base, accent)));
    }
    if let Some(palette) = PALETTES.iter().find(|p| p.id == id) {
        return Some((rgb(palette.accent), mode_json(palette)));
    }
    custom.iter().find(|t| t.id() == id).map(|t| (t.accent, custom_json(t)))
}

/// The colours a small picture of a theme is drawn in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Swatch {
    pub window: [u8; 3],
    pub panel: [u8; 3],
    pub raised: [u8; 3],
    pub line: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub accent: [u8; 3],
}

/// The colours of the theme `id` with `accent` chosen; `None` for an id no theme has.
pub(crate) fn swatch(id: &str, accent: &str, custom: &[CustomTheme]) -> Option<Swatch> {
    let (accent, colours) = colours_of(id, accent, custom)?;
    let window = rgb(colours.get("surface.background")?.as_str()?);
    let colour = |token: &str, usually| colours.get(token).and_then(serde_json::Value::as_str).filter(|c| c.len() == 7).map_or(usually, rgb);
    let panel = colour("surface.panel", window);
    let text = colour("text.normal", if is_dark(window) { [0xff; 3] } else { [0; 3] });
    Some(Swatch {
        window,
        panel,
        raised: colour("surface.raised", panel),
        line: mix(panel, text, 0.12),
        text,
        muted: colour("text.muted", mix(text, window, 0.4)),
        accent: colour("accent.solid", accent),
    })
}

fn is_dark(colour: [u8; 3]) -> bool {
    colour.iter().map(|c| u32::from(*c)).sum::<u32>() < 384
}

/// The colour of accent `id`, `None` for the theme's own.
pub(crate) fn accent_colour(id: &str) -> Option<[u8; 3]> {
    ACCENTS.iter().find(|(known, _)| *known == id).map(|(_, colour)| *colour)
}

/// The theme the window wears with `light` and `dark` chosen, either of them MyApp's or one of `custom`, and the accent
/// `accent` on the neutral ones: unknown ids stand for the defaults. `None` only if the pairing could not be built.
pub fn theme(light: &str, dark: &str, accent: &str, custom: &[CustomTheme]) -> Option<Arc<ThemeDef>> {
    static LAST: Kept = Mutex::new(None);
    kept(&LAST, light, dark, accent, custom, false)
}

/// [`theme`] for the library's shelf: the books lie on the page itself, with no card behind them.
pub(crate) fn shelf_theme(light: &str, dark: &str, accent: &str, custom: &[CustomTheme]) -> Option<Arc<ThemeDef>> {
    static LAST: Kept = Mutex::new(None);
    kept(&LAST, light, dark, accent, custom, true)
}

/// A pairing's choices: light, dark, accent and the person's own themes.
type Chosen = (String, String, String, Vec<CustomTheme>);
/// The pairing built last. The window asks every frame: a pairing is built once and kept while it is chosen.
type Kept = Mutex<Option<(Chosen, Arc<ThemeDef>)>>;

fn kept(last: &Kept, light: &str, dark: &str, accent: &str, custom: &[CustomTheme], shelf: bool) -> Option<Arc<ThemeDef>> {
    let mut last = last.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(((l, d, a, own), def)) = last.as_ref()
        && (l.as_str(), d.as_str(), a.as_str(), own.as_slice()) == (light, dark, accent, custom)
    {
        return Some(Arc::clone(def));
    }
    let (light_id, dark_id) = (known(light, false, custom), known(dark, true, custom));
    let (mut light_mode, mut dark_mode) = (colours_of(&light_id, accent, custom)?, colours_of(&dark_id, accent, custom)?);
    if shelf {
        for (_, mode) in [&mut light_mode, &mut dark_mode] {
            if let Some(page) = mode.get("surface.background").cloned() {
                for token in ["surface.raised", "surface.sunken", "line.border", "line.frame"] {
                    mode[token] = page.clone();
                }
            }
        }
    }
    let own = [&light_id, &dark_id].into_iter().any(|id| id.starts_with(CUSTOM_PREFIX));
    let key = if own { "custom".to_owned() } else { format!("{light_id}.{dark_id}.{}", known_accent(accent)) };
    let key = if shelf { format!("shelf.{key}") } else { key };
    let def = Arc::new(build_from(&key, light_mode, dark_mode.1)?);
    *last = Some(((light.to_owned(), dark.to_owned(), accent.to_owned(), custom.to_vec()), Arc::clone(&def)));
    Some(def)
}

#[cfg(test)]
mod tests {
    use super::*;
    use craft::theme::{Appearance, Contrast, Mode};

    /// Each pairing builds, and in both modes its text reads at 4.5:1 on every surface: what the framework resolves,
    /// not only the colours written above.
    #[test]
    fn every_pairing_builds_and_its_text_reads_on_every_surface() {
        let mut choices: Vec<(&str, &str, &str)> = ids(false).flat_map(|light| ids(true).map(move |dark| (light, dark, OWN_ACCENT))).collect();
        for (accent, _) in ACCENTS {
            choices.extend([("white", "gray", accent), ("white", "graphite", accent), ("white", "nk", accent)]);
        }
        for (light, dark, accent) in choices {
            let def = &*theme(light, dark, accent, &[]).expect("every pairing builds");
            for mode in [Mode::Light, Mode::Dark] {
                let appearance =
                    Appearance { mode, contrast: Contrast::Standard, size: Default::default(), text_size: Default::default(), reduced_motion: false };
                let c = craft::theme::resolve(def, appearance, None).tokens.color;
                let surfaces = [c.surface.background, c.surface.canvas, c.surface.panel, c.surface.raised, c.state.hover, c.state.selected];
                for (what, text) in [("normal", c.text.normal), ("muted", c.text.muted), ("faint", c.text.faint), ("accent", c.accent.text)] {
                    for surface in surfaces {
                        let ratio = contrast(text, surface);
                        assert!(ratio >= 4.5, "{light}/{dark}/{accent} {mode:?}: {what} text at {ratio:.2}:1");
                    }
                }
                // The earlier themes keep the lines they had.
                if !dark_or_light_is_earlier(light, dark, mode) {
                    for surface in surfaces {
                        let ratio = contrast(c.line.focus, surface);
                        assert!(ratio >= 3.0, "{light}/{dark}/{accent} {mode:?}: accent lines at {ratio:.2}:1");
                    }
                }
                let on_accent = contrast(c.text.on_accent, c.accent.solid);
                assert!(on_accent >= 4.5, "{light}/{dark}/{accent} {mode:?}: text on the accent at {on_accent:.2}:1");
            }
        }
    }

    fn dark_or_light_is_earlier(light: &str, dark: &str, mode: Mode) -> bool {
        let id = if mode == Mode::Light { light } else { dark };
        PALETTES.iter().any(|p| p.id == id)
    }

    /// The light choice shows in light mode and the dark one in dark mode.
    #[test]
    fn each_mode_wears_its_own_choice() {
        let def = theme("nevoa", "oceano", OWN_ACCENT, &[]).expect("builds");
        let bg = |mode| {
            let appearance =
                Appearance { mode, contrast: Contrast::Standard, size: Default::default(), text_size: Default::default(), reduced_motion: false };
            craft::theme::resolve(&def, appearance, None).tokens.color.surface.canvas
        };
        let other = theme("gelo", "indigo", OWN_ACCENT, &[]).expect("builds");
        let other_bg = |mode| {
            let appearance =
                Appearance { mode, contrast: Contrast::Standard, size: Default::default(), text_size: Default::default(), reduced_motion: false };
            craft::theme::resolve(&other, appearance, None).tokens.color.surface.canvas
        };
        assert_ne!(bg(Mode::Light), other_bg(Mode::Light), "the light choice changes light mode");
        assert_ne!(bg(Mode::Dark), other_bg(Mode::Dark), "the dark choice changes dark mode");
        assert_eq!(
            theme("unknown", "also-unknown", OWN_ACCENT, &[]).map(|d| d.id.clone()),
            theme(DEFAULT_LIGHT, DEFAULT_DARK, OWN_ACCENT, &[]).map(|d| d.id.clone())
        );
    }

    /// A theme the person made is worn in its mode, and colours that would be hard to read are refused.
    #[test]
    fn a_custom_theme_is_worn_and_unreadable_colours_are_refused() {
        for dark in [false, true] {
            assert_eq!(refused(&[], &CustomTheme { name: "Mine".into(), ..CustomTheme::starter(dark) }), None, "the starting colours read well");
        }
        let mine = CustomTheme { name: "Forest".into(), ..CustomTheme::starter(true) };
        let mine = CustomTheme { background: [0x10, 0x2a, 0x1c], text: [0xe8, 0xf0, 0xe0], accent: [0x7c, 0xd9, 0x9a], ..mine };
        assert_eq!(refused(&[], &mine), None, "a readable theme can be saved");
        let saved = [mine.clone()];
        assert_eq!(known(&mine.id(), true, &saved), mine.id());
        assert_eq!(known(&mine.id(), false, &saved), DEFAULT_LIGHT, "a dark theme is not a light one");
        let def = theme(DEFAULT_LIGHT, &mine.id(), OWN_ACCENT, &saved).expect("builds");
        let appearance =
            |mode| Appearance { mode, contrast: Contrast::Standard, size: Default::default(), text_size: Default::default(), reduced_motion: false };
        let panel = craft::theme::resolve(&def, appearance(Mode::Dark), None).tokens.color.surface.panel;
        assert_eq!([panel.0[0], panel.0[1], panel.0[2]], mine.background, "dark mode wears the person's background");
        let stock = theme(DEFAULT_LIGHT, DEFAULT_DARK, OWN_ACCENT, &[]).expect("builds");
        assert_eq!(
            craft::theme::resolve(&def, appearance(Mode::Light), None).tokens.color.surface.panel,
            craft::theme::resolve(&stock, appearance(Mode::Light), None).tokens.color.surface.panel,
            "light mode keeps its own theme"
        );
        let grey = CustomTheme { name: "Fog".into(), background: [0x80, 0x80, 0x80], text: [0x90, 0x90, 0x90], ..mine.clone() };
        assert!(refused(&saved, &grey).is_some(), "grey on grey is refused");
        assert!(refused(&saved, &CustomTheme { name: "forest".into(), ..mine.clone() }).is_some(), "the name is taken");
        assert!(refused(&saved, &CustomTheme { name: "Ice".into(), ..mine }).is_some(), "MyApp's names are taken");
    }
}
