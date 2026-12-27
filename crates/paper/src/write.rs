//! Draws pages set anew on a copy of the document.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::hash::{Hash as _, Hasher as _};

use myapp_cos::{Dict, Document, ObjRef, Object, Stream};

use crate::{Faces, Kept, Rect, SetPage, holds, union};

/// The faces embedded in the copy: each one's font object and its characters' codes.
pub struct Fonts {
    faces: Vec<Option<(Object, BTreeMap<char, u16>)>>,
}

/// Embeds in `doc` the faces `pages` use, with the characters they set in each.
pub fn embed<'a>(doc: &mut Document, faces: &Faces, pages: impl IntoIterator<Item = &'a SetPage>) -> Result<Fonts, String> {
    let mut used: Vec<BTreeMap<char, u16>> = vec![BTreeMap::new(); faces.list().len()];
    for word in pages.into_iter().flat_map(|p| &p.words) {
        if let Some(chars) = used.get_mut(word.face) {
            chars.extend(word.text.chars().chain([' ']).map(|c| (c, 0)));
        }
    }
    let mut out = Vec::new();
    for (face, mut chars) in faces.list().iter().zip(used) {
        chars.retain(|c, _| face.glyph(*c).is_some());
        if chars.is_empty() {
            out.push(None);
            continue;
        }
        let mapping: Vec<_> = chars.keys().filter_map(|c| Some((c.to_string(), face.glyph(*c)?))).collect();
        for (code, slot) in (1u16..).zip(chars.values_mut()) {
            *slot = code;
        }
        // The resource name comes from a dictionary of its own: each page names the face for itself.
        let mut fonts = Dict::new();
        let name = myapp_fonts::embedding::embed_mapping(doc, &mut fonts, &face.bytes, &face.family, &mapping)?;
        out.push(fonts.get(name.as_bytes()).cloned().map(|font| (font, chars)));
    }
    Ok(Fonts { faces: out })
}

fn rgb(c: [u8; 3]) -> String {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    format!("{r:.4} {g:.4} {b:.4}")
}

/// Replaces page `page` (0-based) of the copy `doc` with `set`, in `ink` on `paper`. The stretches of the page kept as they
/// are come from its own content, on a ground of their own when the paper is dark; its links and comments follow their words.
pub fn rewrite(doc: &mut Document, page: usize, set: &SetPage, fonts: &Fonts, ink: [u8; 3], paper: [u8; 3]) -> Result<(), String> {
    let p = myapp_model::page_at(doc, page).ok_or("no such page")?;
    let crop = p.crop(doc);
    // Text is written in the page's own space, where y goes up.
    let up = |x: f32, y: f32| (f64::from(x) + crop[0], crop[3] - f64::from(y));
    // The page keeps its top left corner, so its places are read the same way whatever its size.
    let sized = [crop[0], crop[3] - f64::from(set.size[1]), crop[0] + f64::from(set.size[0]), crop[3]];
    let mut resources = Dict::new();
    let mut objects = Dict::new();
    if !set.originals.is_empty() {
        objects.set(b"O".to_vec(), Object::Ref(page_form(doc, &p, crop)?));
    }
    // A little past the page's edges, which must not show.
    let all = format!("{:.2} {:.2} {:.2} {:.2} re f", sized[0] - 9.0, sized[1] - 9.0, sized[2] - sized[0] + 18.0, sized[3] - sized[1] + 18.0);
    let draw = |out: &mut String, kept: &Kept| {
        let (from, to) = (kept.from, kept.to);
        let scale = f64::from((to[2] - to[0]) / (from[2] - from[0]).max(0.01));
        let (fx, fy) = up(from[0], from[3]);
        let (tx, ty) = up(to[0], to[3]);
        let (dx, dy) = (tx - fx * scale, ty - fy * scale);
        _ = writeln!(
            out,
            "q {tx:.3} {ty:.3} {:.3} {:.3} re W n {scale:.5} 0 0 {scale:.5} {dx:.3} {dy:.3} cm 0 g 0 G /O Do Q",
            to[2] - to[0],
            to[3] - to[1]
        );
    };
    let (pictures, drawn): (Vec<&Kept>, Vec<&Kept>) = set.originals.iter().partition(|k| k.picture);
    let mut out = String::new();
    if drawn.is_empty() {
        _ = writeln!(out, "q {} rg {all} Q", rgb(paper));
    } else {
        // Drawn black on white, then the whole page turned into the ink on the paper.
        _ = writeln!(out, "q 1 g {all} Q");
        drawn.iter().for_each(|kept| draw(&mut out, kept));
        recolour(&mut out, &all, ink, paper);
        resources.set(b"ExtGState".to_vec(), Object::Dict(blends()));
    }
    pictures.iter().for_each(|kept| draw(&mut out, kept));
    for shape in &set.shapes {
        let [x0, y0, x1, y1] = shape.rect;
        let ((x, y), color) = (up(x0, y1), rgb(shape.color.unwrap_or(ink)));
        _ = match shape.line {
            Some(line) => writeln!(out, "{color} RG {line:.3} w {x:.3} {y:.3} {:.3} {:.3} re S", x1 - x0, y1 - y0),
            None => writeln!(out, "{color} rg {x:.3} {y:.3} {:.3} {:.3} re f", x1 - x0, y1 - y0),
        };
    }
    resources.set(b"XObject".to_vec(), Object::Dict(objects));
    let mut named = Dict::new();
    for (i, font) in fonts.faces.iter().enumerate() {
        if let Some((font, _)) = font {
            named.set(format!("F{i}").into_bytes(), font.clone());
        }
    }
    resources.set(b"Font".to_vec(), Object::Dict(named));
    out.push_str("BT\n");
    let (mut state, mut fitted) = (None, (0f32.to_bits(), 1f32.to_bits()));
    for word in &set.words {
        let Some(Some((_, codes))) = fonts.faces.get(word.face) else { continue };
        let color = word.color.unwrap_or(ink);
        if state != Some((word.face, word.size.to_bits(), color)) {
            _ = writeln!(out, "/F{} {:.3} Tf {} rg", word.face, word.size, rgb(color));
            state = Some((word.face, word.size.to_bits(), color));
        }
        let now = (word.letter.to_bits(), word.stretch.to_bits());
        if fitted != now {
            // The room between letters is drawn as wide as they are.
            _ = writeln!(out, "{:.4} Tc {:.3} Tz", word.letter, word.stretch * 100.0);
            fitted = now;
        }
        let (x, y) = up(word.x, word.baseline);
        _ = write!(out, "1 0 0 1 {x:.3} {y:.3} Tm <");
        let space = word.space.map(|_| ' ');
        for code in word.text.chars().chain(space).filter_map(|c| codes.get(&c)) {
            _ = write!(out, "{code:04X}");
        }
        out.push_str("> Tj\n");
    }
    out.push_str("ET\n");
    let content = doc.add(Object::Stream(Stream::flate(Dict::new(), out.as_bytes())));
    let annotations = follow(doc, &p.dict, set, crop);
    let resized = (sized[1] - crop[1]).abs() > 0.05 || (sized[2] - crop[2]).abs() > 0.05;
    doc.update_dict(p.obj, |d| {
        if resized {
            d.set(b"MediaBox".to_vec(), numbers(&sized));
            for name in [&b"CropBox"[..], b"TrimBox", b"BleedBox", b"ArtBox"] {
                d.remove(name);
            }
            d.set(b"CropBox".to_vec(), numbers(&sized));
        }
        d.set(b"Contents".to_vec(), Object::Ref(content));
        d.set(b"Resources".to_vec(), Object::Dict(resources));
        d.remove(b"StructParents");
        if let Some(annotations) = annotations {
            d.set(b"Annots".to_vec(), annotations);
        }
    })
    .map_err(|e| e.to_string())
}

/// The graphics states [`recolour`] uses.
fn blends() -> Dict {
    let mut states = Dict::new();
    for (name, blend) in [("D", "Difference"), ("M", "Multiply"), ("S", "Screen")] {
        let mut state = Dict::new();
        state.set(b"BM".to_vec(), Object::name(blend));
        states.set(name.as_bytes().to_vec(), Object::Dict(state));
    }
    states
}

/// Turns what is drawn black on white in `all` into `ink` on `paper`: inverted first when the ink is the lighter, then
/// scaled between the two colours.
fn recolour(out: &mut String, all: &str, ink: [u8; 3], paper: [u8; 3]) {
    let light = |c: [u8; 3]| c.iter().map(|v| u32::from(*v)).sum::<u32>();
    let inverted = light(ink) > light(paper);
    let (white, black) = if inverted { (ink, paper) } else { (paper, ink) };
    let mut scale = [0u8; 3];
    for ((s, w), b) in scale.iter_mut().zip(white).zip(black) {
        let room = 255.0 - f32::from(b);
        *s = if room < 1.0 { 0 } else { (255.0 * (1.0 - (255.0 - f32::from(w)) / room)).clamp(0.0, 255.0).round() as u8 };
    }
    out.push_str("q\n");
    if inverted {
        _ = writeln!(out, "/D gs 1 g {all}");
    }
    _ = writeln!(out, "/M gs {} rg {all} /S gs {} rg {all}\nQ", rgb(scale), rgb(black));
}

/// The page's own content as a form, from which the stretches kept are drawn.
fn page_form(doc: &mut Document, page: &myapp_model::Page, crop: [f64; 4]) -> Result<ObjRef, String> {
    let mut data = Vec::new();
    if let Some(contents) = page.dict.get(b"Contents") {
        for part in myapp_cos::DecodeBudget::page().decode_contents(doc, contents) {
            data.extend(part.map_err(|e| e.to_string())?);
            data.push(b'\n');
        }
    }
    let mut dict = Dict::new();
    dict.set(b"Type".to_vec(), Object::name("XObject"));
    dict.set(b"Subtype".to_vec(), Object::name("Form"));
    dict.set(b"BBox".to_vec(), numbers(&crop));
    if let Some(resources) = page.dict.get(b"Resources") {
        dict.set(b"Resources".to_vec(), resources.clone());
    }
    Ok(doc.add(Object::Stream(Stream::flate(dict, &data))))
}

fn numbers(values: &[f64]) -> Object {
    Object::Array(values.iter().map(|v| Object::Real(*v)).collect())
}

/// What tells whether page `page` still reads the same: its own content and what that draws with. Comments don't count.
pub fn look_of(doc: &Document, page: usize) -> Option<u64> {
    let p = myapp_model::page_at(doc, page)?;
    let mut hash = std::hash::DefaultHasher::new();
    for part in myapp_cos::DecodeBudget::page().decode_contents(doc, p.dict.get(b"Contents")?) {
        part.ok()?.hash(&mut hash);
    }
    format!("{:?} {:?} {}", p.dict.get(b"Resources").map(|r| doc.resolve(r)), p.crop(doc), p.rotation(doc)).hash(&mut hash);
    Some(hash.finish())
}

impl SetPage {
    /// Where the words the page's own layout has in `from` stand here, one box for each line.
    pub fn shown(&self, from: Rect) -> Vec<Rect> {
        moved(self, from)
    }

    /// Where something drawn on the page in `from`, which marks no words, stands here.
    pub fn drawn(&self, from: Rect) -> Rect {
        self.map.shown_rect(from)
    }

    /// Where the words that stand in `to` here are in the page's own layout, one box for each line.
    pub fn original(&self, to: Rect) -> Vec<Rect> {
        let mut out: Vec<Rect> = Vec::new();
        for word in self.words.iter().filter(|w| holds(to, w.to)) {
            for from in &word.from {
                match out.last_mut().filter(|last| (last[3] - from[3]).abs() < word.size * 0.4 && from[0] >= last[0]) {
                    Some(last) => *last = union(*last, *from),
                    None => out.push(*from),
                }
            }
        }
        if out.is_empty() {
            out.extend(self.originals.iter().find(|k| holds(k.to, to)).map(|k| carried(to, k.to, k.from)));
        }
        out
    }
}

/// `r`, a box in `a`, at the same place in `b`.
fn carried(r: Rect, a: Rect, b: Rect) -> Rect {
    let scale = (b[2] - b[0]) / (a[2] - a[0]).max(0.01);
    [b[0] + (r[0] - a[0]) * scale, b[1] + (r[1] - a[1]) * scale, b[0] + (r[2] - a[0]) * scale, b[1] + (r[3] - a[1]) * scale]
}

/// The boxes of the words drawn in `from`, in their new place, one for each line.
fn moved(set: &SetPage, from: Rect) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    let hit = |r: &Rect| holds(from, *r) || holds(*r, from);
    for word in set.words.iter().filter(|w| w.from.iter().any(hit)) {
        match out.last_mut().filter(|last| (last[3] - word.to[3]).abs() < word.size * 0.4 && word.to[0] >= last[0]) {
            Some(last) => *last = union(*last, word.to),
            None => out.push(word.to),
        }
    }
    if out.is_empty() {
        out.extend(set.originals.iter().find(|k| holds(k.from, from)).map(|k| carried(from, k.from, k.to)));
    }
    out
}

/// The page's annotations with the links and the marks on text moved to where their words went. `None` when there are none.
fn follow(doc: &mut Document, page: &Dict, set: &SetPage, crop: [f64; 4]) -> Option<Object> {
    let list = doc.resolve(page.get(b"Annots")?).as_array()?.clone();
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let Some(mut annotation) = doc.dict(&entry) else { continue };
        let kind = annotation.name(b"Subtype").unwrap_or_default().to_vec();
        let marks = matches!(kind.as_slice(), b"Highlight" | b"Underline" | b"StrikeOut" | b"Squiggly");
        if !marks && kind != b"Link" {
            out.push(if set.map.is_still() { entry } else { drawn(doc, annotation, set, crop) });
            continue;
        }
        let read = |o: Option<&Object>| -> Vec<f64> {
            o.map(|o| doc.resolve(o))
                .and_then(|o| o.as_array().map(|a| a.iter().filter_map(|v| doc.resolve(v).as_f64()).collect()))
                .unwrap_or_default()
        };
        let quads: Vec<[f64; 4]> = {
            let quads = read(annotation.get(b"QuadPoints"));
            let corners = |q: &[f64]| {
                let (xs, ys) = (q.iter().step_by(2), q.iter().skip(1).step_by(2));
                [
                    xs.clone().copied().fold(f64::MAX, f64::min),
                    ys.clone().copied().fold(f64::MAX, f64::min),
                    xs.copied().fold(f64::MIN, f64::max),
                    ys.copied().fold(f64::MIN, f64::max),
                ]
            };
            if quads.len() >= 8 {
                quads.as_chunks::<8>().0.iter().map(|q| corners(q)).collect()
            } else {
                vec![corners(&read(annotation.get(b"Rect")))]
            }
        };
        let seen = |r: [f64; 4]| [(r[0] - crop[0]) as f32, (crop[3] - r[3]) as f32, (r[2] - crop[0]) as f32, (crop[3] - r[1]) as f32];
        let places: Vec<[f64; 4]> = quads
            .iter()
            .flat_map(|q| moved(set, seen(*q)))
            .map(|r| [f64::from(r[0]) + crop[0], crop[3] - f64::from(r[3]), f64::from(r[2]) + crop[0], crop[3] - f64::from(r[1])])
            .collect();
        let Some(whole) = places.iter().copied().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) else {
            // Its words are not on the page as it is set: a hidden header's, say.
            continue;
        };
        annotation.set(b"Rect".to_vec(), numbers(&whole));
        let points: Vec<f64> = places.iter().flat_map(|r| [r[0], r[3], r[2], r[3], r[0], r[1], r[2], r[1]]).collect();
        annotation.set(b"QuadPoints".to_vec(), numbers(&points));
        if marks {
            let color = read(annotation.get(b"C"));
            let color = match color.as_slice() {
                [g] => [*g; 3],
                [r, g, b] => [*r, *g, *b],
                _ => [1.0, 0.85, 0.2],
            };
            let look = appearance(doc, &kind, color, &places, whole);
            let mut states = Dict::new();
            states.set(b"N".to_vec(), Object::Ref(look));
            annotation.set(b"AP".to_vec(), Object::Dict(states));
            annotation.remove(b"AS");
        }
        out.push(Object::Ref(doc.add(Object::Dict(annotation))));
    }
    Some(Object::Array(out))
}

/// A drawing or a note on the page, in the place its own went to: its look is stretched into the new box.
fn drawn(doc: &mut Document, mut annotation: Dict, set: &SetPage, crop: [f64; 4]) -> Object {
    let rect = annotation.get(b"Rect").map(|r| doc.resolve(r)).and_then(|r| r.as_array().cloned()).unwrap_or_default();
    let rect: Vec<f64> = rect.iter().filter_map(|v| doc.resolve(v).as_f64()).collect();
    if let Ok([x0, y0, x1, y1]) = <[f64; 4]>::try_from(rect) {
        let seen = [(x0.min(x1) - crop[0]) as f32, (crop[3] - y0.max(y1)) as f32, (x0.max(x1) - crop[0]) as f32, (crop[3] - y0.min(y1)) as f32];
        let [a, b, c, d] = set.drawn(seen).map(f64::from);
        annotation.set(b"Rect".to_vec(), numbers(&[a + crop[0], crop[3] - d, c + crop[0], crop[3] - b]));
    }
    Object::Ref(doc.add(Object::Dict(annotation)))
}

/// Draws a mark on text over `places`.
fn appearance(doc: &mut Document, kind: &[u8], [r, g, b]: [f64; 3], places: &[[f64; 4]], whole: [f64; 4]) -> ObjRef {
    let mut out = String::from("/G gs\n");
    for [x0, y0, x1, y1] in places {
        let y = match kind {
            b"StrikeOut" => y0 + (y1 - y0) * 0.42,
            _ => y0 + (y1 - y0) * 0.08,
        };
        _ = match kind {
            b"Highlight" => writeln!(out, "{r:.3} {g:.3} {b:.3} rg {x0:.2} {y0:.2} {:.2} {:.2} re f", x1 - x0, y1 - y0),
            _ => writeln!(out, "{r:.3} {g:.3} {b:.3} RG 0.9 w {x0:.2} {y:.2} m {x1:.2} {y:.2} l S"),
        };
    }
    let mut state = Dict::new();
    if kind == b"Highlight" {
        // Over any paper, light or dark, the words under it stay readable.
        state.set(b"ca".to_vec(), Object::Real(0.38));
    }
    let mut states = Dict::new();
    states.set(b"G".to_vec(), Object::Dict(state));
    let mut resources = Dict::new();
    resources.set(b"ExtGState".to_vec(), Object::Dict(states));
    let mut dict = Dict::new();
    dict.set(b"Type".to_vec(), Object::name("XObject"));
    dict.set(b"Subtype".to_vec(), Object::name("Form"));
    dict.set(b"BBox".to_vec(), numbers(&whole));
    dict.set(b"Resources".to_vec(), Object::Dict(resources));
    doc.add(Object::Stream(Stream::flate(dict, out.as_bytes())))
}
