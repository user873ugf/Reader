//! What a page draws, read for setting its text anew (the Paper view): its lines with the box of every word, and the boxes
//! of its line art, forms' contents included. Read-only.

use myapp_content::{Matrix, Op, parse};
use myapp_cos::{DecodeBudget, Dict, Document, ObjRef};

use crate::EditError;
use crate::text::{FormBudget, Read, TextLine, content_streams_within, form_call, joined};

/// At most this many boxes are returned, and as many saved states tracked, so a hostile page stays bounded.
pub const MAX_DRAWINGS: usize = 4096;

/// A line of a page's text, in user space.
#[derive(Clone, Debug, PartialEq)]
pub struct PageLine {
    pub text: String,
    pub rect: [f64; 4],
    /// The boxes of its words, in the order of `text`.
    pub words: Vec<[f64; 4]>,
    /// Where its baseline starts.
    pub baseline: [f64; 2],
    pub size: f64,
    /// The font's name in the page's resources, and its own, which can be empty.
    pub font: String,
    pub base_font: String,
    pub bold: bool,
    pub italic: bool,
    pub color: [f64; 3],
    /// Its counterclockwise angle in degrees.
    pub angle: f64,
    /// Its characters are known: its font maps them to Unicode.
    pub decodable: bool,
}

impl From<TextLine> for PageLine {
    fn from(line: TextLine) -> Self {
        PageLine {
            baseline: line.baseline(),
            angle: line.rotation(),
            rect: line.rect,
            size: line.size,
            bold: line.bold,
            // A font slanted by the page, for want of its own italics, reads as italics.
            italic: line.italic || line.slanted(),
            color: line.color,
            decodable: line.decodable,
            text: line.text,
            words: line.ink,
            font: line.font,
            base_font: line.base_font,
        }
    }
}

/// The lines page `page` (0-based) shows, those of the forms it draws included, in content order; and whether all of them
/// were read.
pub fn page_lines(doc: &Document, page: usize) -> Result<(Vec<PageLine>, bool), EditError> {
    let (lines, truncated) = crate::text::reading_lines(doc, page)?;
    Ok((lines.into_iter().map(PageLine::from).collect(), !truncated))
}

/// A path or shading a page paints.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawing {
    /// Its box in user space.
    pub rect: [f64; 4],
    /// It is only filled with white: ground the page paints under its text.
    pub white: bool,
}

struct Walk<'a> {
    doc: &'a Document,
    out: Vec<Drawing>,
    path: Vec<ObjRef>,
    budget: FormBudget,
}

/// The boxes of the paths and shadings page `page` (0-based) paints, those of the forms it draws included, in content
/// order: at most [`MAX_DRAWINGS`]. Clips are not applied, so a box can be larger than what shows.
pub fn page_drawings(doc: &Document, page: usize) -> Result<Vec<Drawing>, EditError> {
    let p = myapp_model::page_at(doc, page).ok_or(EditError::NoSuchPage(page))?;
    let resources = p.dict.get(b"Resources").map(|r| doc.resolve(r)).and_then(|r| r.as_dict().cloned()).unwrap_or_default();
    let mut decode = DecodeBudget::page();
    let streams = content_streams_within(doc, &p.dict, &mut decode)?;
    if streams.iter().any(|stream| stream.read != Read::Whole) {
        return Err(EditError::Invalid("the page's content could not be read whole".into()));
    }
    let ops = joined(&streams).parse().ops;
    let mut walk = Walk { doc, out: Vec::new(), path: Vec::new(), budget: FormBudget::new(decode) };
    walk.read(&ops, &resources, Matrix::IDENTITY);
    Ok(walk.out)
}

impl Walk<'_> {
    fn read(&mut self, ops: &[Op], resources: &Dict, mut ctm: Matrix) {
        let mut saved: Vec<Matrix> = Vec::new();
        let mut lost = 0usize;
        let mut path: Option<[f64; 4]> = None;
        // Whether the fill colour is white; it starts black.
        let mut white = false;
        let mut whites: Vec<bool> = Vec::new();
        for op in ops {
            if self.out.len() >= MAX_DRAWINGS {
                return;
            }
            let mut reach = |x: f64, y: f64| {
                let (x, y) = ctm.apply(x, y);
                if x.is_finite() && y.is_finite() {
                    let b = path.get_or_insert([x, y, x, y]);
                    *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
            };
            match op.op.as_slice() {
                b"q" if saved.len() < MAX_DRAWINGS => {
                    saved.push(ctm);
                    whites.push(white);
                }
                b"q" => lost = lost.saturating_add(1),
                b"Q" if lost > 0 => lost -= 1,
                b"Q" => {
                    ctm = saved.pop().unwrap_or(ctm);
                    white = whites.pop().unwrap_or(white);
                }
                b"g" => white = op.nums::<1>().is_some_and(|[g]| g > 0.985),
                b"rg" => white = op.nums::<3>().is_some_and(|c| c.iter().all(|v| *v > 0.985)),
                b"k" => white = op.nums::<4>().is_some_and(|c| c.iter().all(|v| *v < 0.015)),
                b"cs" => white = false,
                // Colours of three components are red, green and blue in the spaces in use; others stay unknown.
                b"sc" | b"scn" => {
                    white = op.nums::<3>().is_some_and(|c| c.iter().all(|v| *v > 0.985))
                        || op.operands.len() == 1 && op.nums::<1>().is_some_and(|[g]| g > 0.985)
                }
                b"cm" => {
                    if let Some(m) = Matrix::from_operands(&op.operands) {
                        ctm = m.then(&ctm);
                    }
                }
                b"m" | b"l" => {
                    if let Some([x, y]) = op.nums::<2>() {
                        reach(x, y);
                    }
                }
                b"c" => {
                    if let Some([a, b, c, d, x, y]) = op.nums::<6>() {
                        [(a, b), (c, d), (x, y)].into_iter().for_each(|(x, y)| reach(x, y));
                    }
                }
                b"v" | b"y" => {
                    if let Some([a, b, x, y]) = op.nums::<4>() {
                        [(a, b), (x, y)].into_iter().for_each(|(x, y)| reach(x, y));
                    }
                }
                b"re" => {
                    if let Some([x, y, w, h]) = op.nums::<4>() {
                        [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into_iter().for_each(|(x, y)| reach(x, y));
                    }
                }
                b"S" | b"s" => self.out.extend(path.take().map(|rect| Drawing { rect, white: false })),
                b"f" | b"F" | b"f*" => self.out.extend(path.take().map(|rect| Drawing { rect, white })),
                b"B" | b"B*" | b"b" | b"b*" => self.out.extend(path.take().map(|rect| Drawing { rect, white: false })),
                b"n" => path = None,
                b"Do" => {
                    let Some(name) = op.operands.first().and_then(|o| o.as_name()) else { continue };
                    let Some(form) = form_call(self.doc, resources, name, ctm, &self.path, &mut self.budget) else { continue };
                    let inner = parse(&form.data).ops;
                    let entered = form.obj.inspect(|r| self.path.push(*r)).is_some();
                    self.read(&inner, form.resources(resources), form.ctm);
                    if entered {
                        self.path.pop();
                    }
                }
                _ => {}
            }
        }
    }
}
