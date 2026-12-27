//! A note laid out on the pages it is exported to. It is drawn as the panel draws it, on a long sheet as wide as the page's
//! lines, away from the window, and cut between its lines into pages. The marks on screen show the same cuts.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use egui::epaint::text::{FontDefinitions, Galley, TextFormat};
use egui::{Color32, FontFamily, Pos2, Rect, Shape, StrokeKind, vec2};
use myapp_engine::sheets::{Band, Mark, Sheet, Sheets};

use super::NotesStyle;
use super::blocks::Kind;
use super::editor::{Editor, State};
use super::embeds::Embeds;
use super::markdown::Look;
use super::page::{self, Page};
use super::panel::Inks;
use super::style::{NoteAlign, NotePart, PRINT, PageNumbers};

/// Pixels to a point while a page is laid out: fine enough that places are true on paper.
const FINE: f32 = 4.0;
/// The longest sheet laid out, points of the screen.
const LONGEST: f32 = 2_000_000.0;

/// A note to lay out on pages.
#[derive(Clone)]
pub(crate) struct Asked {
    pub text: String,
    pub title: String,
    pub style: NotesStyle,
    pub file: Option<PathBuf>,
    /// The colours of the book's page.
    pub page: Option<super::cite_look::PageInks>,
    /// Quoted passages go along.
    pub citations: bool,
    pub fonts: FontDefinitions,
}

/// Something that stays whole on a page: a row of words, a row of a table, a picture.
struct Piece {
    top: f32,
    bottom: f32,
    /// Where it starts in the note (bytes).
    start: usize,
    /// The room above it, left out at the top of a page.
    lead: f32,
    /// A page may start with it.
    breaks: bool,
    /// A page must start with it.
    forced: bool,
    /// It is an empty line, which starts no page.
    blank: bool,
}

/// A page's stretches of the long sheet: from, to, and where the stretch goes on the page.
type Cut = Vec<(f32, f32, f32)>;

/// The note drawn on its long sheet.
struct Drawn {
    shapes: Vec<Shape>,
    pictures: Vec<(Rect, PathBuf)>,
    pieces: Vec<Piece>,
}

fn sheet_height(style: &NotesStyle) -> f32 {
    ((style.page[1] - style.page_margins[0] - style.page_margins[2]) / PRINT).max(60.0)
}

/// Draws the note once, its pictures and tables at their true heights.
fn draw(asked: &Asked) -> Drawn {
    let ctx = egui::Context::default();
    ctx.set_fonts(asked.fonts.clone());
    // The fonts are there from the first pass on.
    ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
    let style = asked.style.ready(&ctx);
    let width = style.page_width();
    let inks = Inks::for_print(&style, asked.page);
    let (mut state, mut embeds) = (State::default(), Embeds::default());
    let mut out = Drawn { shapes: Vec::new(), pictures: Vec::new(), pieces: Vec::new() };
    // What a block shows is measured by drawing it, and the page is laid out with its height in the next pass.
    for pass in 0..4 {
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, LONGEST))), ..Default::default() };
        if let Some(view) = input.viewports.get_mut(&input.viewport_id) {
            view.native_pixels_per_point = Some(FINE);
        }
        let before = state.heights();
        let mut pictures = Vec::new();
        let mut pieces = Vec::new();
        let mut full = ctx.run_ui(input, |ui| {
            pictures.clear();
            pieces.clear();
            let area = Rect::from_min_size(Pos2::ZERO, vec2(width, LONGEST));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area).id_salt("printed-note"));
            ui.set_clip_rect(area);
            let mut top = 0.0;
            if style.page_title && !asked.title.is_empty() {
                let look = Look::default();
                let format = page::format_in(&style, inks, &look, NotePart::Title);
                let mut job = egui::text::LayoutJob::single_section(asked.title.clone(), format);
                job.wrap.max_width = width;
                let align = style.looks.title.align;
                let (halign, at) = match align {
                    NoteAlign::Center => (egui::Align::Center, width * 0.5),
                    NoteAlign::Right => (egui::Align::RIGHT, width),
                    NoteAlign::Left | NoteAlign::Justify => (egui::Align::LEFT, 0.0),
                };
                job.halign = halign;
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                let height = galley.size().y;
                ui.painter().galley(egui::pos2(at, 0.0), galley, inks.text);
                pieces.push(Piece { top: 0.0, bottom: height, start: 0, lead: 0.0, breaks: true, forced: false, blank: false });
                top = height + style.size * 0.8;
            }
            ui.add_space(top);
            let mut text = asked.text.clone();
            let page = {
                let mut editor = Editor {
                    text: &mut text,
                    style: &style,
                    file: asked.file.as_deref(),
                    reading: true,
                    page: asked.page,
                    state: &mut state,
                    embeds: &mut embeds,
                    chosen: None,
                    printing: Some((inks, &mut pictures)),
                };
                // The words fill the sheet: the margins are the page's.
                editor.show_in(&mut ui, (0.0, width));
                editor.laid()
            };
            if let Some(page) = page {
                cut_up(&page, &state, (top, sheet_height(&style)), asked, &mut pieces);
            }
        });
        // Nothing is painted, so the letters drawn for the screen go nowhere.
        full.textures_delta.clear();
        out = Drawn { shapes: full.shapes.into_iter().map(|s| s.shape).collect(), pictures, pieces };
        if pass > 0 && state.heights() == before {
            break;
        }
    }
    out
}

/// The pieces of `page`, whose top is at `down` on the sheet; one taller than `tallest` is cut.
fn cut_up(page: &Page, state: &State, (down, tallest): (f32, f32), asked: &Asked, out: &mut Vec<Piece>) {
    let mut above = out.last().map_or(0.0, |p| p.bottom);
    let (mut forced, mut held) = (false, !out.is_empty());
    let mut chars = page.galley.rows.iter();
    let mut at = 0usize;
    let bytes: Vec<usize> = asked.text.char_indices().map(|(at, _)| at).chain([asked.text.len()]).collect();
    for (index, part) in page.parts.iter().enumerate() {
        // The rows of its lines, with the bytes they start at.
        let mut rows = Vec::new();
        for line in &page.lines[part.lines.clone()] {
            for placed in chars.by_ref().take(line.laid.rows.len()) {
                let start = bytes.get(at).copied().unwrap_or(asked.text.len());
                at += placed.glyphs.len() + usize::from(placed.ends_with_newline);
                if line.bottom - line.top > 0.5 {
                    rows.push((placed.pos.y, start));
                }
            }
        }
        if !asked.citations && part.cites {
            above = part.bottom + down;
            continue;
        }
        if part.part.kind == Kind::PageBreak {
            (forced, above) = (true, part.bottom + down);
            continue;
        }
        let first = part.part.range.start;
        let table = matches!(part.part.kind, Kind::Table);
        let tops: Vec<(f32, usize)> = if table {
            let tops = state.rows.get(&index).cloned().unwrap_or_default();
            let lines: Vec<usize> = asked.text[part.part.range.clone()].match_indices('\n').map(|(at, _)| first + at + 1).collect();
            tops.iter().enumerate().map(|(n, y)| (*y, if n == 0 { first } else { lines.get(n).copied().unwrap_or(first) })).collect()
        } else {
            rows.iter().map(|(y, start)| (y + down, *start)).collect()
        };
        let count = tops.len().max(1);
        let heading = matches!(part.part.kind, Kind::Heading(_));
        let (top, bottom) = (part.top + down, part.bottom + down);
        for n in 0..count {
            let from = if n == 0 { top } else { tops[n].0 };
            let to = tops.get(n + 1).map_or(bottom, |(y, _)| *y).max(from);
            // Two rows of a paragraph stay together at the foot of a page and at the head of the next; a heading stays with
            // what it is the heading of, and a table's first row with the second.
            let alone = n == 0 || if table { n > 1 } else { !heading && n > 1 && n + 1 < count };
            let mut piece = Piece {
                top: from,
                bottom: to,
                start: if n == 0 { first } else { tops[n].1 },
                lead: if n == 0 { (top - above).max(0.0) } else { 0.0 },
                breaks: alone && !(held && n == 0),
                forced: forced && n == 0,
                blank: matches!(part.part.kind, Kind::Blank),
            };
            forced &= n != 0;
            while piece.bottom - piece.top > tallest {
                let rest = piece.top + tallest;
                let last = Piece { top: rest, bottom: piece.bottom, lead: 0.0, breaks: true, forced: false, ..piece };
                piece.bottom = rest;
                out.push(piece);
                piece = last;
            }
            out.push(piece);
        }
        above = bottom;
        held = heading || (held && matches!(part.part.kind, Kind::Blank));
    }
}

/// Puts `pieces` on pages `height` high: the first piece and the cuts of each.
fn paged(pieces: &[Piece], height: f32) -> Vec<(usize, Cut)> {
    let mut pages: Vec<(usize, usize)> = Vec::new();
    let mut first = 0;
    let (mut n, mut y) = (0, 0.0);
    while n < pieces.len() {
        let piece = &pieces[n];
        let lead = if n == first { 0.0 } else { piece.lead };
        let needs = y + lead + piece.bottom - piece.top;
        if n > first && (piece.forced || (needs > height + 0.5 && !piece.blank)) {
            // The page ends before the last place it may.
            let end = if piece.forced { n } else { (first + 1..=n).rev().find(|k| pieces[*k].breaks).unwrap_or(n) };
            pages.push((first, end));
            // An empty line starts no page, not even after a page break; a second break after it does.
            let last = if piece.forced { pieces.len() } else { n + 1 };
            first = (end..last).find(|k| !pieces[*k].blank || (pieces[*k].forced && *k > end)).unwrap_or(n);
            (n, y) = (first, 0.0);
            continue;
        }
        y = needs;
        n += 1;
    }
    if first < pieces.len() || pages.is_empty() {
        pages.push((first, pieces.len()));
    }
    pages
        .into_iter()
        .map(|(first, end)| {
            let mut cut: Cut = Vec::new();
            let mut y = 0.0;
            for (nth, piece) in pieces[first..end].iter().enumerate() {
                y += if nth == 0 { 0.0 } else { piece.lead };
                let high = piece.bottom - piece.top;
                match cut.last_mut().filter(|last| (last.1 - piece.top).abs() < 0.05 && (last.2 + last.1 - last.0 - y).abs() < 0.05) {
                    Some(last) => last.1 = piece.bottom,
                    None => cut.push((piece.top, piece.bottom, y)),
                }
                y += high;
            }
            (first, cut)
        })
        .collect()
}

/// Where each page of the exported note starts in its text (bytes).
pub(crate) fn starts(asked: &Asked) -> Vec<usize> {
    let drawn = draw(asked);
    paged(&drawn.pieces, sheet_height(&asked.style)).iter().map(|(first, _)| drawn.pieces.get(*first).map_or(0, |p| p.start)).collect()
}

/// The typefaces a document draws with, as they are asked for.
struct Faces<'a> {
    fonts: &'a FontDefinitions,
    list: Vec<(String, Vec<u8>)>,
    /// Each font of the app by its name: its place in `list`, none for one that can't go into a document.
    known: HashMap<String, Option<usize>>,
    chars: BTreeMap<(FontFamily, char), Option<usize>>,
}

impl Faces<'_> {
    fn of(&mut self, family: &FontFamily, c: char) -> Option<usize> {
        if let Some(known) = self.chars.get(&(family.clone(), c)) {
            return *known;
        }
        let chain = self.fonts.families.get(family).cloned().unwrap_or_default();
        let found = chain.iter().find_map(|name| {
            let at = self.face(name)?;
            myapp_fonts::embedding::covers(&self.list.get(at)?.1, c.encode_utf8(&mut [0; 4])).then_some(at)
        });
        self.chars.insert((family.clone(), c), found);
        found
    }

    fn face(&mut self, name: &str) -> Option<usize> {
        if let Some(known) = self.known.get(name) {
            return *known;
        }
        let bytes = self.fonts.font_data.get(name).and_then(|data| myapp_engine::paper_text::alone(data.font.as_ref().as_ref(), data.index));
        let usable = bytes.filter(|bytes| myapp_fonts::embedding::validate(bytes).is_ok()).map(|bytes| {
            let plain: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).take(60).collect();
            self.list.push((if plain.is_empty() { "Face".to_owned() } else { plain }, bytes));
            self.list.len() - 1
        });
        self.known.insert(name.to_owned(), usable);
        usable
    }
}

/// A mark and the heights it spans on the long sheet.
type Placed = (f32, f32, Mark);

/// Letters of a row with one format and one font: those, each letter's place, where the run starts and ends, and its baseline.
type Run<'a> = (&'a TextFormat, Option<usize>, Vec<(char, f32)>, f32, f32, f32);

fn ink(c: Color32) -> [u8; 4] {
    c.to_srgba_unmultiplied()
}

/// The words of `galley` at `at`, as marks: what is behind them, each run of letters, and the lines under and through them.
fn words(galley: &Galley, at: Pos2, over: Option<Color32>, faces: &mut Faces<'_>, out: &mut Vec<Placed>) {
    let sections = &galley.job.sections;
    let (mut byte, mut section) = (0usize, 0usize);
    let print = |v: f32| v * PRINT;
    for placed in &galley.rows {
        let corner = at + placed.pos.to_vec2();
        let (top, bottom) = (corner.y, corner.y + placed.size.y);
        // The runs of the row: those with one format and one font.
        let mut runs: Vec<Run<'_>> = Vec::new();
        for glyph in &placed.glyphs {
            while sections.get(section).is_some_and(|s| byte >= s.byte_range.end.0) && section + 1 < sections.len() {
                section += 1;
            }
            byte += glyph.chr.len_utf8();
            let Some(format) = sections.get(section).map(|s| &s.format).filter(|f| f.font_id.size > 1.0) else { continue };
            let x = corner.x + glyph.pos.x;
            let face = faces.of(&format.font_id.family, glyph.chr);
            let (letter, end, baseline) = ((glyph.chr, print(x)), x + glyph.advance_width, corner.y + glyph.pos.y);
            match runs.last_mut().filter(|run| std::ptr::eq(run.0, format) && run.1 == face) {
                Some(run) => {
                    run.2.push(letter);
                    run.4 = end;
                }
                None => runs.push((format, face, vec![letter], x, end, baseline)),
            }
        }
        byte += usize::from(placed.ends_with_newline);
        for (format, _, _, from, to, baseline) in &runs {
            if format.background != Color32::TRANSPARENT {
                let size = format.font_id.size;
                let rect = [print(*from), print(baseline - size), print(*to), print(baseline + size * 0.28)];
                out.push((top, bottom, Mark::Fill { rect, radius: 0.0, ink: ink(format.background) }));
            }
        }
        for (format, face, glyphs, from, to, baseline) in runs {
            let size = format.font_id.size;
            let color = over.unwrap_or(format.color);
            if let Some(face) = face {
                let mark = Mark::Text { face, size: print(size), ink: ink(color), slanted: format.italics, baseline: print(baseline), glyphs };
                out.push((top, bottom, mark));
            }
            for (stroke, y) in [(format.underline, baseline + size * 0.14), (format.strikethrough, baseline - size * 0.3)] {
                if stroke.width > 0.0 {
                    let points = vec![[print(from), print(y)], [print(to), print(y)]];
                    out.push((top, bottom, Mark::Path { points, closed: false, width: print(stroke.width), ink: ink(stroke.color) }));
                }
            }
        }
    }
}

/// `shape` as marks on the long sheet.
fn marks(shape: &Shape, faces: &mut Faces<'_>, out: &mut Vec<Placed>) {
    let bounds = shape.visual_bounding_rect();
    let print = |p: Pos2| [p.x * PRINT, p.y * PRINT];
    let mut put = |mark: Mark| out.push((bounds.top(), bounds.bottom(), mark));
    match shape {
        Shape::Vec(all) => all.iter().for_each(|shape| marks(shape, faces, out)),
        Shape::Circle(circle) => {
            let (center, radius) = (print(circle.center), circle.radius * PRINT);
            if circle.fill != Color32::TRANSPARENT {
                put(Mark::Circle { center, radius, width: None, ink: ink(circle.fill) });
            }
            if circle.stroke.width > 0.0 {
                put(Mark::Circle { center, radius, width: Some(circle.stroke.width * PRINT), ink: ink(circle.stroke.color) });
            }
        }
        Shape::LineSegment { points, stroke } => {
            put(Mark::Path { points: points.map(print).to_vec(), closed: false, width: stroke.width * PRINT, ink: ink(stroke.color) });
        }
        Shape::Path(path) => {
            let points: Vec<[f32; 2]> = path.points.iter().map(|p| print(*p)).collect();
            if path.closed && path.fill != Color32::TRANSPARENT {
                put(Mark::Path { points: points.clone(), closed: true, width: 0.0, ink: ink(path.fill) });
            }
            if let egui::epaint::ColorMode::Solid(color) = &path.stroke.color
                && path.stroke.width > 0.0
            {
                put(Mark::Path { points, closed: false, width: path.stroke.width * PRINT, ink: ink(*color) });
            }
        }
        Shape::Rect(shape) => {
            let radius = f32::from(shape.corner_radius.nw) * PRINT;
            let boxed = |r: Rect| [r.left() * PRINT, r.top() * PRINT, r.right() * PRINT, r.bottom() * PRINT];
            if shape.fill != Color32::TRANSPARENT {
                put(Mark::Fill { rect: boxed(shape.rect), radius, ink: ink(shape.fill) });
            }
            if shape.stroke.width > 0.0 {
                let width = shape.stroke.width;
                let rect = if shape.stroke_kind == StrokeKind::Inside { shape.rect.shrink(width * 0.5) } else { shape.rect };
                put(Mark::Frame { rect: boxed(rect), radius, width: width * PRINT, ink: ink(shape.stroke.color) });
            }
        }
        Shape::Text(text) => {
            // The page's words carry their own colours; the few that don't take the shape's.
            words(&text.galley, text.pos, text.override_text_color, faces, out);
        }
        _ => {}
    }
}

/// The number of page `nth` (from 0) of `count` as `style` places it, drawn below or above the words.
fn number(style: &NotesStyle, nth: usize, faces: &mut Faces<'_>, color: Color32) -> Option<Band> {
    let [width, height] = style.page;
    let [top, right, bottom, _] = style.page_margins;
    let size = (style.size * 0.8 * PRINT).max(7.0);
    let text = (nth + 1).to_string();
    // A digit is about this wide in every face.
    let wide = size * 0.6;
    let long = wide * text.len() as f32;
    let (x, baseline) = match style.numbers {
        PageNumbers::None => return None,
        PageNumbers::BottomCenter => ((width - long) / 2.0, height - bottom * 0.45),
        PageNumbers::BottomRight => (width - right.max(12.0) - long, height - bottom * 0.45),
        PageNumbers::TopRight => (width - right.max(12.0) - long, (top * 0.6).max(size)),
    };
    let face = faces.of(&style.face.family(false, false), '0').or_else(|| faces.of(&FontFamily::Proportional, '0'))?;
    let glyphs = text.chars().enumerate().map(|(n, c)| (c, x + wide * n as f32)).collect();
    let mark = Mark::Text { face, size, ink: ink(color), slanted: false, baseline, glyphs };
    Some(Band { clip: [0.0, 0.0, width, height], down: 0.0, marks: vec![mark] })
}

/// The exported note, ready to be written as a PDF.
pub(crate) fn sheets(asked: &Asked) -> Sheets {
    let drawn = draw(asked);
    let style = &asked.style;
    let inks = Inks::for_print(style, asked.page);
    let mut faces = Faces { fonts: &asked.fonts, list: Vec::new(), known: HashMap::new(), chars: BTreeMap::new() };
    let mut placed: Vec<Placed> = Vec::new();
    for shape in &drawn.shapes {
        marks(shape, &mut faces, &mut placed);
    }
    let mut pictures = Vec::new();
    for (rect, file) in &drawn.pictures {
        let Ok(bytes) = std::fs::read(file) else { continue };
        // A picture the document can't take leaves its place empty rather than losing the note.
        if myapp_engine::image_dimensions(&bytes).is_none() {
            continue;
        }
        let at = [rect.left(), rect.top(), rect.right(), rect.bottom()].map(|v| v * PRINT);
        placed.push((rect.top(), rect.bottom(), Mark::Picture { rect: at, picture: pictures.len() }));
        pictures.push((file.to_string_lossy().into_owned(), bytes));
    }
    let [top, _, _, left] = style.page_margins;
    let paper = (inks.paper != Color32::WHITE).then(|| [inks.paper.r(), inks.paper.g(), inks.paper.b()]);
    let mut sheets = Vec::new();
    for (nth, (_, cut)) in paged(&drawn.pieces, sheet_height(style)).into_iter().enumerate() {
        let mut bands: Vec<Band> = cut
            .into_iter()
            .map(|(from, to, at)| Band {
                clip: [-left, from * PRINT, style.page[0], to * PRINT],
                down: top + (at - from) * PRINT,
                marks: placed.iter().filter(|(a, b, _)| *a < to - 0.1 && *b > from + 0.1).map(|(_, _, mark)| shifted(mark.clone(), left)).collect(),
            })
            .collect();
        bands.extend(number(style, nth, &mut faces, inks.faint));
        sheets.push(Sheet { size: style.page, paper, bands });
    }
    Sheets { title: asked.title.clone(), faces: faces.list, pictures, sheets }
}

/// `mark` moved right by the page's left margin.
fn shifted(mut mark: Mark, by: f32) -> Mark {
    match &mut mark {
        Mark::Fill { rect, .. } | Mark::Frame { rect, .. } | Mark::Picture { rect, .. } | Mark::Link { rect, .. } => {
            rect[0] += by;
            rect[2] += by;
        }
        Mark::Path { points, .. } => points.iter_mut().for_each(|p| p[0] += by),
        Mark::Circle { center, .. } => center[0] += by,
        Mark::Text { glyphs, .. } => glyphs.iter_mut().for_each(|(_, x)| *x += by),
    }
    mark
}

/// The pages of `asked` as a PDF file's bytes.
pub(crate) fn pdf(asked: &Asked) -> Result<Arc<Vec<u8>>, String> {
    myapp_engine::Session::new().create_from_sheets(&sheets(asked)).map_err(|e| e.to_string())
}
