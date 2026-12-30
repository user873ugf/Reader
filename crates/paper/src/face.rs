//! The typefaces text is set in, and how wide they set it.

use std::collections::HashMap;
use std::sync::Arc;

use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, GlyphId, MetadataProvider};

/// One style of a typeface.
pub struct Face {
    pub bytes: Arc<Vec<u8>>,
    pub family: String,
    /// Its characters' glyphs and advances, in thousandths of the size.
    glyphs: HashMap<char, (GlyphId, f32)>,
    /// How far it reaches above the baseline and below it, in thousandths of the size.
    pub ascent: f32,
    pub descent: f32,
}

impl Face {
    /// Reads a font file. `None` when it is no font or can't go into a page.
    pub fn new(family: &str, bytes: Arc<Vec<u8>>) -> Option<Face> {
        myapp_fonts::embedding::validate(&bytes).ok()?;
        let font = FontRef::new(&bytes).ok()?;
        let m = font.metrics(Size::unscaled(), LocationRef::default());
        let scale = 1000.0 / f32::from(m.units_per_em.max(1));
        let advances = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let glyphs = font
            .charmap()
            .mappings()
            .filter(|(_, glyph)| glyph.to_u32() > 0)
            .filter_map(|(code, glyph)| Some((char::from_u32(code)?, (glyph, advances.advance_width(glyph)? * scale))))
            .collect();
        let (ascent, descent) = (m.ascent * scale, -m.descent * scale);
        Some(Face { family: family.to_owned(), glyphs, ascent, descent, bytes })
    }

    pub fn glyph(&self, c: char) -> Option<GlyphId> {
        self.glyphs.get(&c).map(|(glyph, _)| *glyph)
    }

    /// Whether it draws all of `text`.
    pub fn draws(&self, text: &str) -> bool {
        text.chars().all(|c| self.glyphs.contains_key(&c))
    }

    /// The width of `text` at `size`.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        text.chars().filter_map(|c| self.glyphs.get(&c)).map(|(_, advance)| advance).sum::<f32>() * size / 1000.0
    }
}

/// The font at `index` of a collection as a file of its own; a file that is no collection as it is.
pub fn alone(bytes: &[u8], index: u32) -> Option<Vec<u8>> {
    if !bytes.starts_with(b"ttcf") {
        return (index == 0).then(|| bytes.to_vec());
    }
    let long = |at: usize| bytes.get(at..at.checked_add(4)?).map(|b| b.iter().fold(0usize, |n, b| n << 8 | usize::from(*b)));
    if index as usize >= long(8)? {
        return None;
    }
    let start = long((index as usize).checked_mul(4)?.checked_add(12)?)?;
    let count = long(start.checked_add(4)?)? >> 16;
    let mut out = bytes.get(start..start.checked_add(12)?)?.to_vec();
    let mut body = Vec::new();
    for table in 0..count {
        let at = start.checked_add(12 + table * 16)?;
        let (offset, length) = (long(at.checked_add(8)?)?, long(at.checked_add(12)?)?);
        out.extend(bytes.get(at..at.checked_add(8)?)?);
        out.extend(u32::try_from(12 + count * 16 + body.len()).ok()?.to_be_bytes());
        out.extend(u32::try_from(length).ok()?.to_be_bytes());
        body.extend(bytes.get(offset..offset.checked_add(length)?)?);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    out.extend(body);
    Some(out)
}

/// The family that stands for the typeface of programs and other fixed-width text.
pub const MONO: &str = "@mono";

/// The family that stands for the typeface nearest to the book's own.
pub const BOOK: &str = "@book";

/// The faces a template is set in.
#[derive(Default)]
pub struct Faces {
    list: Vec<Face>,
    /// By family, weight and whether it slants.
    by_style: HashMap<(String, u16, bool), usize>,
}

impl Faces {
    /// The app's own typeface, which every text falls back on.
    pub fn own() -> Faces {
        let mut faces = Faces::default();
        for bold in [false, true] {
            for face in myapp_fonts::document_latin_fonts(bold) {
                faces.add("", if bold { 700 } else { 400 }, false, Arc::new(face.bytes.to_vec()));
            }
        }
        faces
    }

    /// Adds a style of `family` from its font file; whether it can be used.
    pub fn add(&mut self, family: &str, weight: u16, italic: bool, bytes: Arc<Vec<u8>>) -> bool {
        let key = (family.to_owned(), weight, italic);
        if let Some(at) = self.list.iter().position(|f| Arc::ptr_eq(&f.bytes, &bytes) || *f.bytes == *bytes) {
            self.by_style.insert(key, at);
            return true;
        }
        let Some(face) = Face::new(if family.is_empty() { "Inter" } else { family }, bytes) else { return false };
        self.by_style.insert(key, self.list.len());
        self.list.push(face);
        true
    }

    pub fn list(&self) -> &[Face] {
        &self.list
    }

    /// Whether a style of `family` is there.
    pub fn has(&self, family: &str) -> bool {
        self.by_style.keys().any(|(name, ..)| name == family)
    }

    /// The face nearest to a style of `family` that draws `text`: one that slants as asked first, then the nearest weight; the
    /// app's own when the family lacks a character. `None` when neither draws it.
    pub fn choose(&self, family: &str, weight: u16, italic: bool, text: &str) -> Option<usize> {
        let nearest = |family: &str| {
            let styles = self.by_style.iter().filter(|((name, ..), at)| name == family && self.list.get(**at).is_some_and(|f| f.draws(text)));
            styles.min_by_key(|((_, w, slants), at)| (w.abs_diff(weight) / 150, *slants != italic, w.abs_diff(weight), **at)).map(|(_, at)| *at)
        };
        nearest(family).or_else(|| nearest(""))
    }
}
