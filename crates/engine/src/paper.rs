//! The Paper view of an open document: a copy of it, in memory only, whose pages are restyled in the reader's own
//! typefaces, sizes, spacing, margins and colours ([`myapp_paper`]), every line where the book has it. The viewer draws the copy, so what is selected, found
//! and read aloud is what shows; comments and links keep the places the file gives them, and are carried over to where
//! their words went.
//!
//! The copy is made by a [`PaperJob`] away from the window, page by page: a page that reads the same is not set twice.

use std::collections::BTreeSet;
use std::sync::Arc;

use myapp_cos::{SaveOptions, write_full, write_incremental};
use myapp_paper::{BOOK, Book, Faces, Fix, MONO, PaperText, Reason, Rect, SetPage, Setting, Sheet};
use myapp_render::{DocInfo, PageInfo, ReadingColors};

use crate::{DocId, Document, Session};

/// How a document's pages are set.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paper {
    pub text: PaperText,
    /// The parts the reader corrected.
    pub fixes: Vec<Fix>,
}

/// What a book is called and where its chapters start, for headers that say so.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Naming {
    pub title: String,
    /// The page each chapter starts on, from 0, and its name, in the order of the pages.
    pub chapters: Vec<(usize, String)>,
}

impl Naming {
    pub fn of(info: &DocInfo, name: &str) -> Self {
        let title = info.title.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(name.trim_end_matches(".pdf"));
        let mut chapters: Vec<(usize, String)> = info.outline.iter().filter_map(|item| Some((item.page?, item.title.trim().to_owned()))).collect();
        chapters.sort_by_key(|(page, _)| *page);
        Naming { title: title.to_owned(), chapters }
    }

    fn setting(&self, page: usize, pages: usize) -> Setting<'_> {
        let chapter = self.chapters.iter().rev().find(|(start, _)| *start <= page).map_or("", |(_, name)| name.as_str());
        Setting { page, pages, title: &self.title, chapter }
    }
}

/// A page as the view has it: set again, or why it stays as it is.
pub type PaperPage = Result<Arc<SetPage>, Reason>;

/// A document's Paper view.
#[derive(Default)]
pub(crate) struct PaperView {
    wanted: Option<Arc<Paper>>,
    /// The page's own layout shows, for a tool that works on it.
    paused: bool,
    built: Option<Arc<PaperCopy>>,
    /// Which jobs' results still count.
    serial: u64,
}

/// What a [`PaperJob`] made.
pub struct PaperCopy {
    bytes: Arc<Vec<u8>>,
    /// What it was made of.
    from: Arc<Vec<u8>>,
    paper: Arc<Paper>,
    colors: ReadingColors,
    pages: Vec<PaperPage>,
    /// What tells whether each page still reads the same.
    looks: Vec<Option<u64>>,
    /// The pages set again.
    set: Arc<BTreeSet<usize>>,
    book: Book,
    /// Families the computer lacks, or that can't be used in a page.
    missing: Vec<String>,
    /// Only the pages around one are done.
    partial: bool,
}

impl PaperCopy {
    pub fn pages(&self) -> &[PaperPage] {
        &self.pages
    }

    pub fn missing(&self) -> &[String] {
        &self.missing
    }

    pub fn partial(&self) -> bool {
        self.partial
    }

    /// How many pages stay as they are though they have text.
    pub fn kept(&self) -> usize {
        self.pages.iter().filter(|p| p.as_ref().is_err_and(|r| *r != Reason::NoText)).count()
    }

    /// `info` with the links and the marks on text where they show.
    pub fn info(&self, info: &DocInfo) -> DocInfo {
        let mut out = info.clone();
        for link in &mut out.links {
            carry(self, &info.pages, link.page, &mut link.rect, &mut link.quads);
        }
        let marks = ["Highlight", "Underline", "StrikeOut", "Squiggly"];
        for mark in &mut out.annotations {
            if marks.contains(&mark.subtype.as_str()) {
                carry(self, &info.pages, mark.page, &mut mark.rect, &mut mark.quads);
            } else if let (Some(page), Some(Ok(set))) = (info.pages.get(mark.page), self.pages.get(mark.page))
                && !set.map.is_still()
            {
                mark.rect = to_page(page, set.drawn(to_sheet(page, mark.rect)));
            }
        }
        for (page, set) in out.pages.iter_mut().zip(&self.pages) {
            if let Ok(set) = set {
                [page.width, page.height] = set.size;
                page.crop = [page.crop[0], page.crop[3] - set.size[1], page.crop[0] + set.size[0], page.crop[3]];
            }
        }
        out
    }

    /// Where the words in `quads`, on page `page` as it shows, stand in the page's own layout.
    pub fn original_quads(&self, info: &PageInfo, page: usize, quads: Vec<[f64; 8]>) -> Vec<[f64; 8]> {
        let Some(Ok(set)) = self.pages.get(page) else { return quads };
        quads
            .iter()
            .flat_map(|q| set.original(to_sheet(info, corners(&q.map(|v| v as f32)))))
            .map(|r| quad(to_page(info, r)).map(f64::from))
            .collect()
    }
}

fn carry(copy: &PaperCopy, pages: &[PageInfo], page: usize, rect: &mut [f32; 4], quads: &mut Vec<[f32; 8]>) {
    let (Some(info), Some(Ok(set))) = (pages.get(page), copy.pages.get(page)) else { return };
    let places = if quads.is_empty() { vec![*rect] } else { quads.iter().map(corners).collect::<Vec<_>>() };
    let shown: Vec<[f32; 4]> = places.into_iter().flat_map(|r| set.shown(to_sheet(info, r))).map(|r| to_page(info, r)).collect();
    // Words that show nowhere, as a hidden header's, leave nothing to press.
    *rect = shown.iter().copied().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).unwrap_or_default();
    *quads = shown.into_iter().map(quad).collect();
}

fn corners(q: &[f32; 8]) -> [f32; 4] {
    let (xs, ys) = ([q[0], q[2], q[4], q[6]], [q[1], q[3], q[5], q[7]]);
    let (least, most) = (|v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min), |v: [f32; 4]| v.into_iter().fold(f32::MIN, f32::max));
    [least(xs), least(ys), most(xs), most(ys)]
}

fn quad([x0, y0, x1, y1]: [f32; 4]) -> [f32; 8] {
    [x0, y1, x1, y1, x0, y0, x1, y0]
}

fn to_sheet(info: &PageInfo, r: [f32; 4]) -> Rect {
    [r[0] - info.crop[0], info.crop[3] - r[3], r[2] - info.crop[0], info.crop[3] - r[1]]
}

fn to_page(info: &PageInfo, r: Rect) -> [f32; 4] {
    [r[0] + info.crop[0], info.crop[3] - r[3], r[2] + info.crop[0], info.crop[3] - r[1]]
}

/// The family name that stands for a book's serif typeface.
pub const SERIF: &str = "@serif";
/// The one for an old book's lighter serif, a newspaper's narrow one, a sturdy one, an interface's, a wide clear one and a
/// typewriter's.
pub const OLD_STYLE: &str = "@old-style";
pub const NEWS: &str = "@news";
pub const SLAB: &str = "@slab";
pub const HUMANIST: &str = "@humanist";
pub const CLEAR: &str = "@clear";
pub const TYPEWRITER: &str = "@typewriter";

/// The families each of those names stands for, the first the computer has.
const STANDS_FOR: [(&str, &[&str]); 7] = [
    (SERIF, &["Georgia", "Times New Roman", "Liberation Serif", "Noto Serif", "Source Serif 4", "DejaVu Serif"]),
    (OLD_STYLE, &["Garamond", "EB Garamond", "Palatino Linotype", "Palatino", "Book Antiqua", "Georgia", "Liberation Serif", "DejaVu Serif"]),
    (NEWS, &["Times New Roman", "Times", "Liberation Serif", "Noto Serif", "DejaVu Serif"]),
    (SLAB, &["Rockwell", "Cambria", "Constantia", "Charter", "DejaVu Serif", "Liberation Serif"]),
    (HUMANIST, &["Segoe UI", "Calibri", "Helvetica Neue", "Noto Sans", "Liberation Sans", "DejaVu Sans"]),
    (CLEAR, &["Verdana", "Tahoma", "DejaVu Sans", "Noto Sans", "Liberation Sans"]),
    (TYPEWRITER, &["Consolas", "Menlo", "DejaVu Sans Mono", "Liberation Mono", "Courier New"]),
];

/// The typefaces words of programs are set in: the first the computer has.
const MONOS: [&str; 5] = ["Consolas", "Menlo", "DejaVu Sans Mono", "Liberation Mono", "Courier New"];

/// The faces of the families `text` uses, read from this computer, and the families that could not be used. With
/// `open_only`, a family without an open licence counts as one of those: a file that leaves the app may only hold fonts
/// that may be shared.
pub fn faces(paper: &Paper, book: &Book, open_only: bool) -> (Faces, Vec<String>) {
    let mut faces = Faces::own();
    let mut missing = Vec::new();
    for family in paper.text.families(&paper.fixes).into_iter().filter(|f| !f.is_empty()) {
        if family == BOOK {
            // Any computer has one near enough, so none is missing.
            _ = like(&book.font).iter().any(|real| add_family(&mut faces, BOOK, real, open_only));
            continue;
        }
        let found = match STANDS_FOR.iter().find(|(name, _)| *name == family) {
            Some((_, real)) => real.iter().any(|real| add_family(&mut faces, family, real, open_only)),
            None => add_family(&mut faces, family, family, open_only),
        };
        if !found {
            missing.push(family.to_owned());
        }
    }
    // Its absence is not told of: the words of programs then take the text's typeface.
    let _ = MONOS.iter().any(|real| add_family(&mut faces, MONO, real, open_only));
    (faces, missing)
}

/// The families nearest to the font named `font`: its own first, then those of its kind.
fn like(font: &str) -> Vec<String> {
    let name = font.rsplit('+').next().unwrap_or(font);
    let name = name.split(['-', ',']).next().unwrap_or(name).trim_end_matches("PSMT").trim_end_matches("MT").trim_end_matches("PS");
    // `TimesNewRoman` is the family `Times New Roman`.
    let mut spaced = String::new();
    for (at, c) in name.char_indices() {
        if at > 0 && c.is_uppercase() && spaced.ends_with(char::is_lowercase) {
            spaced.push(' ');
        }
        spaced.push(c);
    }
    let low = name.to_ascii_lowercase();
    let is = |names: &[&str]| names.iter().any(|n| low.contains(n));
    let kind = if is(&["courier", "mono", "consol", "typewriter", "cmtt"]) {
        TYPEWRITER
    } else if is(&["sans", "arial", "helvet", "calibri", "verdana", "segoe", "inter", "roboto", "gothic", "futura", "myriad", "univers", "cmss"]) {
        HUMANIST
    } else if is(&["garamond", "palat", "caslon", "minion", "sabon", "bembo"]) {
        OLD_STYLE
    } else {
        NEWS
    };
    let of_kind = STANDS_FOR.iter().find(|(name, _)| *name == kind).map_or(&[][..], |(_, real)| real);
    [name.to_owned(), spaced].into_iter().filter(|n| !n.is_empty()).chain(of_kind.iter().map(|n| (*n).to_owned())).collect()
}

#[cfg(target_arch = "wasm32")]
fn add_family(_faces: &mut Faces, _name: &str, _family: &str, _open_only: bool) -> bool {
    false
}

/// The weights a typeface can come in, as it is asked for them.
const WEIGHTS: [u16; 7] = [300, 400, 500, 600, 700, 800, 900];

/// Adds the styles of `family` under `name`.
#[cfg(not(target_arch = "wasm32"))]
fn add_family(faces: &mut Faces, name: &str, family: &str, open_only: bool) -> bool {
    let loaded = craft_font_catalog::Catalog::global().load_family(family);
    let usable: Vec<_> = loaded.iter().filter(|f| (90.0..=110.0).contains(&f.info.width) && f.info.variations.is_empty()).collect();
    for (weight, italic) in WEIGHTS.into_iter().flat_map(|w| [(w, false), (w, true)]) {
        let near = usable.iter().filter(|f| f.info.italic == italic && (f.info.weight - f32::from(weight)).abs() < 51.0);
        let Some(face) = near.min_by(|a, b| (a.info.weight - f32::from(weight)).abs().total_cmp(&(b.info.weight - f32::from(weight)).abs())) else {
            continue;
        };
        let Some(bytes) = myapp_paper::alone(&face.data.bytes, face.data.index) else { continue };
        if open_only && myapp_fonts::embedding::validate_document_input(&bytes).is_err() {
            continue;
        }
        faces.add(name, weight, italic, Arc::new(bytes));
    }
    faces.has(name)
}

/// The colours text is set in and on: the reading colours, or black on white.
fn ink_and_paper(colors: ReadingColors) -> ([u8; 3], [u8; 3]) {
    colors.params.map_or(([0; 3], [255; 3]), |p| (p.text, p.background))
}

/// The making of a document's Paper copy, to run away from the window.
pub struct PaperJob {
    bytes: Arc<Vec<u8>>,
    password: Option<Arc<str>>,
    paper: Arc<Paper>,
    colors: ReadingColors,
    before: Option<Arc<PaperCopy>>,
    /// Only the pages around this one.
    near: Option<usize>,
    naming: Naming,
    serial: u64,
}

/// A finished [`PaperJob`].
pub struct PaperDone {
    serial: u64,
    made: Result<Arc<PaperCopy>, String>,
}

/// How many pages on each side of the page being read are set first.
const NEAR: usize = 3;

impl PaperJob {
    /// Sets the pages around `page` only, for a first look at them.
    #[must_use]
    pub fn near(mut self, page: usize) -> Self {
        self.near = Some(page);
        self
    }

    pub fn run(self, cancelled: &dyn Fn() -> bool) -> PaperDone {
        let serial = self.serial;
        let made = crate::guard(|| self.make(false, cancelled)).unwrap_or_else(|_| Err("the pages could not be read".into()));
        PaperDone { serial, made: made.map(Arc::new) }
    }

    fn make(&self, open_only: bool, cancelled: &dyn Fn() -> bool) -> Result<PaperCopy, String> {
        let mut doc = myapp_cos::Document::open_with_password(self.bytes.clone(), self.password.as_deref()).map_err(|e| e.to_string())?;
        let count = myapp_model::pages(&doc).len();
        // What was set in the same way before is good for the pages that didn't change.
        let before = self.before.as_deref().filter(|b| b.paper == self.paper && !open_only);
        let book = before.map_or_else(|| Book::learn(&doc, 0), |b| b.book.clone());
        let (faces, missing) = faces(&self.paper, &book, open_only);
        let before = before.filter(|b| b.missing == missing);
        let (mut pages, mut looks) = (Vec::with_capacity(count), Vec::with_capacity(count));
        for page in 0..count {
            if cancelled() {
                return Err("stopped".into());
            }
            if self.near.is_some_and(|near| near.abs_diff(page) > NEAR) {
                pages.push(Err(Reason::NoText));
                looks.push(None);
                continue;
            }
            let look = myapp_paper::look_of(&doc, page);
            let same = before.filter(|b| look.is_some() && b.looks.get(page) == Some(&look)).and_then(|b| b.pages.get(page));
            pages.push(same.cloned().unwrap_or_else(|| {
                let sheet = Sheet::read(&doc, page, &book, &self.paper.fixes)?;
                myapp_paper::set(&sheet, &self.paper.text, &faces, self.naming.setting(page, count)).map(Arc::new)
            }));
            looks.push(look);
        }
        let (ink, paper) = ink_and_paper(self.colors);
        let set: Vec<(usize, Arc<SetPage>)> = pages.iter().enumerate().filter_map(|(at, p)| Some((at, p.as_ref().ok()?.clone()))).collect();
        let bytes = if set.is_empty() {
            self.bytes.clone()
        } else {
            let fonts = myapp_paper::embed(&mut doc, &faces, set.iter().map(|(_, p)| p.as_ref()))?;
            for (at, page) in &set {
                myapp_paper::rewrite(&mut doc, *at, page, &fonts, ink, paper)?;
            }
            let options = SaveOptions::default();
            Arc::new(if open_only { write_full(&doc, &options) } else { write_incremental(&doc, &options) }.map_err(|e| e.to_string())?)
        };
        let set = Arc::new(set.into_iter().map(|(at, _)| at).collect());
        let partial = self.near.is_some();
        Ok(PaperCopy { bytes, from: self.bytes.clone(), paper: self.paper.clone(), colors: self.colors, pages, looks, set, book, missing, partial })
    }

    /// The copy as a file to keep, and the families it leaves out because their licence doesn't let them be shared: their
    /// text is in the app's own typeface.
    pub fn file(&self, cancelled: &dyn Fn() -> bool) -> Result<(Vec<u8>, Vec<String>), String> {
        let copy = crate::guard(|| self.make(true, cancelled)).unwrap_or_else(|_| Err("the pages could not be read".into()))?;
        if copy.set.is_empty() {
            return Err("no page of this document can be set again".into());
        }
        Ok((copy.bytes.to_vec(), copy.missing))
    }
}

/// One page set as asked, for a preview: the copy that shows it, what it holds, and how it came out.
pub struct PaperPreview {
    pub bytes: Arc<Vec<u8>>,
    pub sheet: Option<Sheet>,
    pub page: PaperPage,
    pub missing: Vec<String>,
}

/// What previews are made from: a document read once.
pub struct PaperSource {
    doc: myapp_cos::Document,
    bytes: Arc<Vec<u8>>,
    book: Book,
    naming: Naming,
}

impl PaperSource {
    pub fn read(bytes: Arc<Vec<u8>>, password: Option<&str>, naming: Naming) -> Result<Self, String> {
        crate::guard(|| {
            let doc = myapp_cos::Document::open_with_password(bytes.clone(), password).map_err(|e| e.to_string())?;
            let book = Book::learn(&doc, 0);
            Ok(PaperSource { doc, bytes, book, naming })
        })
        .unwrap_or_else(|_| Err("the pages could not be read".into()))
    }

    /// Page `page` set as `paper` says in `colors`.
    pub fn preview(&self, page: usize, paper: &Paper, colors: ReadingColors) -> Result<PaperPreview, String> {
        crate::guard(|| {
            let (faces, missing) = faces(paper, &self.book, false);
            let setting = self.naming.setting(page, myapp_model::pages(&self.doc).len());
            let sheet = Sheet::read(&self.doc, page, &self.book, &paper.fixes);
            let set = sheet.as_ref().map_err(|r| *r).and_then(|s| myapp_paper::set(s, &paper.text, &faces, setting)).map(Arc::new);
            let bytes = match &set {
                Ok(set) => {
                    let mut doc = self.doc.clone();
                    let (ink, ground) = ink_and_paper(colors);
                    let fonts = myapp_paper::embed(&mut doc, &faces, [set.as_ref()])?;
                    myapp_paper::rewrite(&mut doc, page, set, &fonts, ink, ground)?;
                    Arc::new(write_incremental(&doc, &SaveOptions::default()).map_err(|e| e.to_string())?)
                }
                Err(_) => self.bytes.clone(),
            };
            Ok(PaperPreview { bytes, sheet: sheet.ok(), page: set, missing })
        })
        .unwrap_or_else(|_| Err("the page could not be read".into()))
    }
}

/// What a finished job changed on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaperChange {
    Nothing,
    /// The pages are drawn anew and their words stand where they stood.
    Drawing,
    /// Words moved: what was read of the pages is out of date.
    Words,
    Failed(String),
}

impl Document {
    /// The copy that shows, while the document is shown in one.
    pub fn paper(&self) -> Option<&Arc<PaperCopy>> {
        let view = &self.paper;
        let built = view.built.as_ref().filter(|_| view.wanted.is_some() && !view.paused)?;
        // Pages came or went: the copy's no longer line up with the document's.
        (built.pages.len() == self.info.pages.len()).then_some(built)
    }

    /// Whether page `page` was restyled so that its places moved, whether or not that shows.
    pub fn paper_moves(&self, page: usize) -> bool {
        self.paper.built.as_ref().and_then(|b| b.pages.get(page)).is_some_and(|p| p.as_ref().is_ok_and(|p| !p.map.is_still()))
    }

    /// How its pages are set, whether or not that shows yet.
    pub fn paper_wanted(&self) -> Option<&Arc<Paper>> {
        self.paper.wanted.as_ref()
    }

    /// Whether some pages were set already.
    pub fn paper_started(&self) -> bool {
        self.paper.built.is_some()
    }

    /// What the viewer draws: the Paper copy, or the document as it is.
    pub fn shown(&self) -> &Arc<Vec<u8>> {
        self.paper().map_or(&self.display, |copy| &copy.bytes)
    }

    /// The job that brings the Paper copy up to date; `None` when it is, or isn't wanted.
    pub fn paper_job(&self) -> Option<PaperJob> {
        let view = &self.paper;
        let paper = view.wanted.clone()?;
        let current =
            |b: &Arc<PaperCopy>| !b.partial && Arc::ptr_eq(&b.from, &self.display) && b.colors == self.config.reading_colors && b.paper == paper;
        if view.built.as_ref().is_some_and(current) {
            return None;
        }
        Some(self.job(self.display.clone(), paper))
    }

    /// The job that makes a file of the document as `paper` sets it.
    pub fn paper_file(&self, paper: Paper) -> PaperJob {
        self.job(self.bytes.clone(), Arc::new(paper))
    }

    /// What its headers can say.
    pub fn naming(&self) -> Naming {
        Naming::of(&self.info, &self.name)
    }

    fn job(&self, bytes: Arc<Vec<u8>>, paper: Arc<Paper>) -> PaperJob {
        let view = &self.paper;
        let (password, colors, before) = (self.config.password.clone(), self.config.reading_colors, view.built.clone());
        PaperJob { bytes, password, paper, colors, before, near: None, naming: self.naming(), serial: view.serial }
    }
}

impl Session {
    /// Shows the document as `paper` sets it, or as it is. The change shows once a [`Document::paper_job`] is done; the
    /// return to the document as it is at once: `true` when that dropped a copy that showed.
    pub fn set_paper(&mut self, id: DocId, paper: Option<Paper>) -> bool {
        let Some(doc) = self.docs.iter_mut().find(|d| d.id == id) else { return false };
        if doc.paper.wanted.as_deref() == paper.as_ref() {
            return false;
        }
        let shown = doc.paper().is_some();
        doc.paper.serial += 1;
        doc.paper.wanted = paper.map(Arc::new);
        if doc.paper.wanted.is_none() {
            doc.paper.built = None;
            return shown;
        }
        false
    }

    /// Shows the pages' own layout while a tool works on it. Returns whether the pages look different.
    pub fn pause_paper(&mut self, id: DocId, paused: bool) -> bool {
        let Some(doc) = self.docs.iter_mut().find(|d| d.id == id).filter(|d| d.paper.paused != paused) else { return false };
        let before = doc.paper().is_some();
        doc.paper.paused = paused;
        before != doc.paper().is_some()
    }

    /// Takes what a [`PaperJob`] made.
    pub fn finish_paper(&mut self, id: DocId, done: PaperDone) -> PaperChange {
        let Some(doc) = self.docs.iter_mut().find(|d| d.id == id).filter(|d| d.paper.serial == done.serial) else { return PaperChange::Nothing };
        let copy = match done.made {
            Ok(copy) => copy,
            Err(why) => return PaperChange::Failed(why),
        };
        let before = doc.paper().cloned();
        doc.paper.built = Some(copy.clone());
        match (before, doc.paper().is_some()) {
            (_, false) => PaperChange::Nothing,
            (Some(before), true) if before.pages == copy.pages => PaperChange::Drawing,
            (_, true) => PaperChange::Words,
        }
    }
}

/// The pages the renderer's reading colours leave alone.
pub(crate) fn own_colors(doc: &Document) -> Arc<BTreeSet<usize>> {
    doc.paper().map(|copy| copy.set.clone()).unwrap_or_default()
}
