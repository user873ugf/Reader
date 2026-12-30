//! Pages drawn by the app itself, as a note is laid out on screen: words in their typefaces at the places they were set,
//! boxes, lines and pictures. Places are in points from the page's top left corner.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use myapp_cos::{Dict, Document, Object, PdfString};

use crate::{CreateError, MAX_SIDE, Pages, image_xobject, set_title};

/// A colour with how solid it is, 0 to 255.
pub type Ink = [u8; 4];

/// Something drawn on a sheet.
#[derive(Clone, Debug)]
pub enum Mark {
    /// A box `[x0, y0, x1, y1]` with corners rounded by `radius`.
    Fill {
        rect: [f32; 4],
        radius: f32,
        ink: Ink,
    },
    Frame {
        rect: [f32; 4],
        radius: f32,
        width: f32,
        ink: Ink,
    },
    /// A line through `points`, or, `closed`, the area inside them.
    Path {
        points: Vec<[f32; 2]>,
        closed: bool,
        width: f32,
        ink: Ink,
    },
    Circle {
        center: [f32; 2],
        radius: f32,
        width: Option<f32>,
        ink: Ink,
    },
    /// Characters of one typeface and colour on one line, each where it starts.
    Text {
        face: usize,
        size: f32,
        ink: Ink,
        slanted: bool,
        baseline: f32,
        glyphs: Vec<(char, f32)>,
    },
    Picture {
        rect: [f32; 4],
        picture: usize,
    },
    /// A press in `rect` opens `address`.
    Link {
        rect: [f32; 4],
        address: String,
    },
}

/// Marks shown inside `clip` alone, moved down by `down`.
#[derive(Clone, Debug, Default)]
pub struct Band {
    pub clip: [f32; 4],
    pub down: f32,
    pub marks: Vec<Mark>,
}

/// A page.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub size: [f32; 2],
    /// The colour of the paper; none leaves it to the reader's.
    pub paper: Option<[u8; 3]>,
    pub bands: Vec<Band>,
}

/// A document of sheets, and what they draw with.
#[derive(Clone, Debug, Default)]
pub struct Sheets {
    pub title: String,
    /// Each typeface's name and font file.
    pub faces: Vec<(String, Vec<u8>)>,
    /// Each picture's name and file.
    pub pictures: Vec<(String, Vec<u8>)>,
    pub sheets: Vec<Sheet>,
}

/// A typeface put in the document: its object, and each character's code and advance at size 1.
struct Embedded {
    font: Object,
    codes: BTreeMap<char, (u16, f64)>,
}

/// How far a slanted letter leans to the right for each point it is high.
const SLANT: f64 = 0.21;

fn embedded(doc: &mut Document, (family, bytes): &(String, Vec<u8>), used: &BTreeSet<char>) -> Option<Embedded> {
    use skrifa::MetadataProvider as _;
    let font = skrifa::FontRef::new(bytes).ok()?;
    let units = f64::from(font.metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default()).units_per_em.max(1));
    let advances = font.glyph_metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default());
    let glyphs: Vec<(char, skrifa::GlyphId)> =
        used.iter().filter_map(|c| Some((*c, font.charmap().map(*c).filter(|glyph| glyph.to_u32() > 0)?))).collect();
    if glyphs.is_empty() {
        return None;
    }
    let mapping: Vec<_> = glyphs.iter().map(|(c, glyph)| (c.to_string(), *glyph)).collect();
    let mut fonts = Dict::new();
    let name = myapp_fonts::embedding::embed_mapping(doc, &mut fonts, bytes, family, &mapping).ok()?;
    let codes =
        (1u16..).zip(&glyphs).map(|(code, (c, glyph))| (*c, (code, f64::from(advances.advance_width(*glyph).unwrap_or(0.0)) / units))).collect();
    Some(Embedded { font: fonts.get(name.as_bytes())?.clone(), codes })
}

/// The path of a box with rounded corners.
fn rounded(out: &mut String, [x0, y0, x1, y1]: [f64; 4], radius: f64) {
    let r = radius.min((x1 - x0).abs() / 2.0).min((y1 - y0).abs() / 2.0);
    if r < 0.05 {
        _ = writeln!(out, "{x0:.2} {y0:.2} {:.2} {:.2} re", x1 - x0, y1 - y0);
        return;
    }
    // How far a curve's handles reach to draw a quarter of a circle.
    let k = r * 0.4477;
    _ = writeln!(out, "{:.2} {y0:.2} m {:.2} {y0:.2} l", x0 + r, x1 - r);
    _ = writeln!(out, "{:.2} {y0:.2} {x1:.2} {:.2} {x1:.2} {:.2} c {x1:.2} {:.2} l", x1 - k, y0 + k, y0 + r, y1 - r);
    _ = writeln!(out, "{x1:.2} {:.2} {:.2} {y1:.2} {:.2} {y1:.2} c {:.2} {y1:.2} l", y1 - k, x1 - k, x1 - r, x0 + r);
    _ = writeln!(out, "{:.2} {y1:.2} {x0:.2} {:.2} {x0:.2} {:.2} c {x0:.2} {:.2} l", x0 + k, y1 - k, y1 - r, y0 + r);
    _ = writeln!(out, "{x0:.2} {:.2} {:.2} {y0:.2} {:.2} {y0:.2} c h", y0 + k, x0 + k, x0 + r);
}

/// A page's content while it is written.
struct Content<'a> {
    out: String,
    height: f64,
    down: f64,
    faces: &'a [Option<Embedded>],
    /// The opacities the page uses.
    solid: BTreeSet<u8>,
    links: Vec<([f64; 4], String)>,
}

impl Content<'_> {
    fn y(&self, y: f32) -> f64 {
        self.height - f64::from(y) - self.down
    }

    fn boxed(&self, [x0, y0, x1, y1]: [f32; 4]) -> [f64; 4] {
        [f64::from(x0), self.y(y1), f64::from(x1), self.y(y0)]
    }

    fn ink(&mut self, [r, g, b, a]: Ink) {
        let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.0);
        self.solid.insert(a);
        _ = writeln!(self.out, "/A{a} gs {r:.4} {g:.4} {b:.4} rg {r:.4} {g:.4} {b:.4} RG");
    }

    fn mark(&mut self, mark: &Mark) {
        match mark {
            Mark::Fill { rect, radius, ink } => {
                self.ink(*ink);
                let rect = self.boxed(*rect);
                rounded(&mut self.out, rect, f64::from(*radius));
                self.out.push_str("f\n");
            }
            Mark::Frame { rect, radius, width, ink } => {
                self.ink(*ink);
                _ = writeln!(self.out, "{width:.2} w");
                let rect = self.boxed(*rect);
                rounded(&mut self.out, rect, f64::from(*radius));
                self.out.push_str("S\n");
            }
            Mark::Path { points, closed, width, ink } => {
                self.ink(*ink);
                for (nth, [x, y]) in points.iter().enumerate() {
                    let step = if nth == 0 { "m" } else { "l" };
                    let y = self.y(*y);
                    _ = write!(self.out, "{x:.2} {y:.2} {step} ");
                }
                _ = if *closed { writeln!(self.out, "h f") } else { writeln!(self.out, "{width:.2} w 1 J 1 j S") };
            }
            Mark::Circle { center: [x, y], radius, width, ink } => {
                self.ink(*ink);
                let rect = self.boxed([x - radius, y - radius, x + radius, y + radius]);
                rounded(&mut self.out, rect, f64::from(*radius));
                _ = match width {
                    Some(width) => writeln!(self.out, "{width:.2} w S"),
                    None => writeln!(self.out, "f"),
                };
            }
            Mark::Text { face, size, ink, slanted, baseline, glyphs } => self.text((*face, *size, *slanted), *ink, *baseline, glyphs),
            Mark::Picture { rect, picture } => {
                let [x0, y0, x1, y1] = self.boxed(*rect);
                self.solid.insert(255);
                _ = writeln!(self.out, "q /A255 gs {:.2} 0 0 {:.2} {x0:.2} {y0:.2} cm /P{picture} Do Q", x1 - x0, y1 - y0);
            }
            Mark::Link { rect, address } => {
                let rect = self.boxed(*rect);
                self.links.push((rect, address.clone()));
            }
        }
    }

    fn text(&mut self, (face, size, slanted): (usize, f32, bool), ink: Ink, baseline: f32, glyphs: &[(char, f32)]) {
        let Some(font) = self.faces.get(face).and_then(Option::as_ref) else { return };
        let mut drawn = glyphs.iter().filter_map(|(c, x)| Some((font.codes.get(c)?, f64::from(*x))));
        let Some(((first, advance), x)) = drawn.next() else { return };
        self.ink(ink);
        let (size, y) = (f64::from(size), self.y(baseline));
        let lean = if slanted { SLANT } else { 0.0 };
        _ = write!(self.out, "BT /F{face} {size:.2} Tf 1 0 {lean} 1 {x:.2} {y:.2} Tm [<{first:04X}");
        // Each letter stands where the screen has it, whatever the font's own advances add up to.
        let mut at = x + advance * size;
        for ((code, advance), x) in drawn {
            let off = (at - x) / size * 1000.0;
            if off.abs() >= 1.0 {
                _ = write!(self.out, "> {off:.0} <");
                at = x;
            }
            _ = write!(self.out, "{code:04X}");
            at += advance * size;
        }
        self.out.push_str(">] TJ ET\n");
    }
}

/// The document `from` describes.
pub fn from_sheets(from: &Sheets) -> Result<Document, CreateError> {
    if from.sheets.is_empty() || from.sheets.len() > 10_000 {
        return Err(CreateError::Invalid("invalid page count".into()));
    }
    if from.sheets.iter().flat_map(|s| s.size).any(|side| !(3.0..=MAX_SIDE as f32).contains(&side)) {
        return Err(CreateError::Invalid("invalid page size".into()));
    }
    let mut doc = Document::new_empty();
    let mut used: Vec<BTreeSet<char>> = vec![BTreeSet::new(); from.faces.len()];
    for mark in from.sheets.iter().flat_map(|s| &s.bands).flat_map(|b| &b.marks) {
        if let Mark::Text { face, glyphs, .. } = mark
            && let Some(used) = used.get_mut(*face)
        {
            used.extend(glyphs.iter().map(|(c, _)| *c));
        }
    }
    let faces: Vec<Option<Embedded>> = from.faces.iter().zip(&used).map(|(face, used)| embedded(&mut doc, face, used)).collect();
    let mut pictures = Vec::with_capacity(from.pictures.len());
    for (name, bytes) in &from.pictures {
        pictures.push(image_xobject(&mut doc, name, bytes)?.0);
    }
    let mut fonts = Dict::new();
    for (nth, face) in faces.iter().enumerate() {
        if let Some(face) = face {
            fonts.set(format!("F{nth}").into_bytes(), face.font.clone());
        }
    }
    let mut tree = Pages::of(&doc)?;
    for sheet in &from.sheets {
        let [width, height] = sheet.size.map(f64::from);
        let mut content = Content { out: String::new(), height, down: 0.0, faces: &faces, solid: BTreeSet::new(), links: Vec::new() };
        if let Some([r, g, b]) = sheet.paper {
            content.ink([r, g, b, 255]);
            _ = writeln!(content.out, "0 0 {width:.2} {height:.2} re f");
        }
        for band in &sheet.bands {
            content.down = f64::from(band.down);
            let [x0, y0, x1, y1] = content.boxed(band.clip);
            _ = writeln!(content.out, "q {x0:.2} {y0:.2} {:.2} {:.2} re W n", x1 - x0, y1 - y0);
            band.marks.iter().for_each(|mark| content.mark(mark));
            content.out.push_str("Q\n");
        }
        let mut states = Dict::new();
        for a in &content.solid {
            let mut state = Dict::new();
            let share = Object::Real(f64::from(*a) / 255.0);
            state.set(b"ca".to_vec(), share.clone());
            state.set(b"CA".to_vec(), share);
            states.set(format!("A{a}").into_bytes(), Object::Dict(state));
        }
        let mut objects = Dict::new();
        for (nth, picture) in pictures.iter().enumerate() {
            objects.set(format!("P{nth}").into_bytes(), Object::Ref(*picture));
        }
        let mut resources = Dict::new();
        for (name, dict) in [(&b"Font"[..], fonts.clone()), (b"ExtGState", states), (b"XObject", objects)] {
            resources.set(name.to_vec(), Object::Dict(dict));
        }
        tree.add(&mut doc, width, height, resources, Some(content.out.into_bytes()));
        link(&mut doc, tree.kids.last(), &content.links)?;
    }
    tree.finish(&mut doc)?;
    set_title(&mut doc, &from.title);
    Ok(doc)
}

/// Puts `links` on the page `page`.
fn link(doc: &mut Document, page: Option<&Object>, links: &[([f64; 4], String)]) -> Result<(), CreateError> {
    let Some(Object::Ref(page)) = page.filter(|_| !links.is_empty()) else { return Ok(()) };
    let mut list = Vec::with_capacity(links.len());
    for (rect, address) in links {
        let mut action = Dict::new();
        action.set(b"S".to_vec(), Object::name("URI"));
        action.set(b"URI".to_vec(), PdfString::text(address));
        let mut note = Dict::new();
        note.set(b"Type".to_vec(), Object::name("Annot"));
        note.set(b"Subtype".to_vec(), Object::name("Link"));
        note.set(b"Rect".to_vec(), Object::Array(rect.iter().map(|v| Object::Real(*v)).collect()));
        note.set(b"Border".to_vec(), Object::Array(vec![0.into(), 0.into(), 0.into()]));
        note.set(b"A".to_vec(), Object::Dict(action));
        list.push(Object::Ref(doc.add(note)));
    }
    doc.update_dict(*page, |d| d.set(b"Annots".to_vec(), Object::Array(list))).map_err(|e| CreateError::Invalid(e.to_string()))
}
