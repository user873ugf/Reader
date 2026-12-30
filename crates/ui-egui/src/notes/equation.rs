//! Equations of a note, written in LaTeX and drawn as they are printed: letters at their sizes and places, and the rules,
//! roots and tall brackets as lines. What is drawn is ordinary letters and lines, so an exported page has them too.

use std::sync::Arc;

use craft_math::math::{ColJc, FracKind, LimLoc, MClass, MNode, MRun, MScr, MSty, ScriptKind, is_integral, is_nary_char, math_alnum, math_class};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Galley, Pos2, Shape, Stroke, Ui, Vec2, pos2, vec2};

use crate::typeface::Typeface;

/// The longest equation drawn; a longer one shows as it is written.
const LONGEST: usize = 4000;
/// How deep one structure can stand in another.
const DEEPEST: usize = 48;
/// How large a letter above or below another is, and the least one gets.
const SCRIPT: f32 = 0.72;
const LEAST: f32 = 0.5;

/// Typefaces made for equations, as computers have them.
const FACES: [&str; 6] = ["Cambria Math", "STIX Two Math", "Latin Modern Math", "TeX Gyre Termes Math", "DejaVu Math TeX Gyre", "Noto Sans Math"];

/// The typeface equations are set in beside words in `words`: one made for them where the computer has it.
pub(super) fn face(ctx: &egui::Context, words: Typeface) -> Typeface {
    let installed = crate::typeface::installed(ctx);
    let found = FACES.into_iter().find(|name| installed.as_ref().is_some_and(|all| all.iter().any(|one| one == name)));
    let own = found.map(|name| Typeface::named(name).ready(ctx)).filter(|face| *face != Typeface::OWN);
    own.unwrap_or(words)
}

/// What an equation is drawn with.
#[derive(Clone, Copy)]
pub(super) struct Pen {
    pub face: Typeface,
    /// The words beside it, for the words in it.
    pub words: Typeface,
    pub size: f32,
    pub ink: Color32,
}

#[derive(Clone)]
enum Item {
    /// Letters, whose baseline is this far down in them.
    Letters(Vec2, f32, Arc<Galley>),
    Line(Vec<Vec2>, f32),
    Dot(Vec2, f32),
}

/// An equation, or a part of one, around the start of its baseline.
#[derive(Clone, Default)]
pub(super) struct Equation {
    pub width: f32,
    /// How far it goes over its baseline, and under it.
    pub over: f32,
    pub under: f32,
    items: Vec<Item>,
}

impl Equation {
    pub fn height(&self) -> f32 {
        self.over + self.under
    }

    /// Puts `other` in at `at` from this one's start; its place counts in the size.
    fn put(&mut self, at: Vec2, other: Equation) {
        self.width = self.width.max(at.x + other.width);
        self.over = self.over.max(other.over - at.y);
        self.under = self.under.max(other.under + at.y);
        self.items.extend(other.items.into_iter().map(|item| match item {
            Item::Letters(p, down, galley) => Item::Letters(p + at, down, galley),
            Item::Line(points, width) => Item::Line(points.into_iter().map(|p| p + at).collect(), width),
            Item::Dot(p, r) => Item::Dot(p + at, r),
        }));
    }

    fn line(&mut self, points: Vec<Vec2>, width: f32) {
        for p in &points {
            self.over = self.over.max(width * 0.5 - p.y);
            self.under = self.under.max(width * 0.5 + p.y);
        }
        self.items.push(Item::Line(points, width));
    }

    /// Draws it with the start of its baseline at `at`.
    pub fn paint(&self, painter: &egui::Painter, at: Pos2, ink: Color32) {
        for item in &self.items {
            match item {
                Item::Letters(p, down, galley) => painter.galley(at + *p - vec2(0.0, *down), galley.clone(), ink),
                Item::Line(points, width) if points.len() == 2 => {
                    _ = painter.line_segment([at + points[0], at + points[1]], Stroke::new(*width, ink));
                }
                Item::Line(points, width) => _ = painter.add(Shape::line(points.iter().map(|p| at + *p).collect(), Stroke::new(*width, ink))),
                Item::Dot(p, r) => _ = painter.circle_filled(at + *p, *r, ink),
            }
        }
    }
}

/// The equation `latex` in at most `room`: letters shrink until it fits. `display`: one that stands by itself. `None` for one
/// too long to draw, or with nothing in it.
pub(super) fn laid(ui: &Ui, latex: &str, pen: Pen, display: bool, room: f32) -> Option<Equation> {
    if latex.len() > LONGEST || latex.trim().is_empty() {
        return None;
    }
    let nodes = craft_math::math_latex::parse_latex(latex);
    let set = |size: f32| Setter { ui, pen: Pen { size, ..pen } }.list(&nodes, How { size, display, script: false, deep: 0 });
    let whole = set(pen.size);
    if whole.width <= room || whole.width <= 0.0 {
        return Some(whole).filter(|e| e.width > 0.0);
    }
    Some(set((pen.size * room / whole.width * 0.99).max(3.0)))
}

/// How a part of an equation is set.
#[derive(Clone, Copy)]
struct How {
    size: f32,
    display: bool,
    script: bool,
    deep: usize,
}

impl How {
    fn deeper(self) -> Self {
        Self { deep: self.deep + 1, ..self }
    }
}

/// A part with its class, which says the room beside it.
struct Atom {
    class: MClass,
    set: Equation,
}

struct Setter<'a> {
    ui: &'a Ui,
    pen: Pen,
}

/// The room between two parts, in eighteenths of the letters' size, as printers have it.
fn between(left: MClass, right: MClass, script: bool) -> f32 {
    use MClass::{Bin, Close, Inner, Op, Open, Ord, Punct, Rel};
    match (left, right) {
        (Open, _) | (_, Close | Punct) => 0.0,
        (Ord | Close | Inner, Op) | (Op, Ord | Op | Inner) => 3.0,
        (Rel, Rel) => 0.0,
        _ if script => 0.0,
        (Rel, _) | (_, Rel) => 5.0,
        (Bin, _) | (_, Bin) => 4.0,
        (Punct, _) | (Inner, Ord | Open | Inner) | (Ord | Close, Inner) => 3.0,
        _ => 0.0,
    }
}

/// The points of a curve from `a` to `d` drawn towards `b` and `c`.
fn curve([a, b, c, d]: [Vec2; 4]) -> Vec<Vec2> {
    (0..=14)
        .map(|n| {
            let t = n as f32 / 14.0;
            let u = 1.0 - t;
            a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
        })
        .collect()
}

impl Setter<'_> {
    /// `text` in one look.
    fn letters(&self, text: &str, size: f32, (face, bold, italic): (Typeface, bool, bool)) -> Equation {
        let slanted = italic && face.has_italic();
        let format = TextFormat {
            font_id: FontId::new(size, face.family(bold, slanted)),
            color: self.pen.ink,
            italics: italic && !slanted,
            ..Default::default()
        };
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.wrap.max_width = f32::INFINITY;
        let galley = self.ui.fonts_mut(|f| f.layout_job(job));
        let mut out = Equation { width: galley.size().x, ..Default::default() };
        let mut baseline = None;
        for placed in &galley.rows {
            for glyph in &placed.glyphs {
                let base = placed.pos.y + glyph.pos.y;
                baseline = baseline.or(Some(base));
                if glyph.uv_rect.size.y > 0.0 {
                    let top = glyph.uv_rect.offset.y;
                    out.over = out.over.max(-top);
                    out.under = out.under.max(top + glyph.uv_rect.size.y);
                }
            }
        }
        out.items.push(Item::Letters(Vec2::ZERO, baseline.unwrap_or(0.0), galley));
        out
    }

    fn sign(&self, c: char, size: f32) -> Equation {
        self.letters(c.encode_utf8(&mut [0; 4]), size, (self.pen.face, false, false))
    }

    /// How far over the baseline the middle of a fraction's rule is.
    fn axis(&self, size: f32) -> f32 {
        let minus = self.sign('−', size);
        if minus.over > 0.0 { (minus.over - minus.under) * 0.5 } else { size * 0.26 }
    }

    fn rule(&self, size: f32) -> f32 {
        (size * 0.055).max(0.5)
    }

    fn list(&self, nodes: &[MNode], how: How) -> Equation {
        if how.deep > DEEPEST {
            return Equation::default();
        }
        let mut atoms = Vec::new();
        for node in nodes {
            self.atoms(node, how, &mut atoms);
        }
        // A sign with nothing to its left or right to join is no operation: the minus of −1.
        for n in 0..atoms.len() {
            if atoms[n].class == MClass::Bin {
                use MClass::{Bin, Close, Op, Open, Punct, Rel};
                let before = n.checked_sub(1).map(|b| atoms[b].class);
                let after = atoms.get(n + 1).map(|a| a.class);
                if matches!(before, None | Some(Bin | Op | Rel | Open | Punct)) || matches!(after, None | Some(Rel | Close | Punct)) {
                    atoms[n].class = MClass::Ord;
                }
            }
        }
        let mut out = Equation::default();
        let mut last = None;
        let mut x = 0.0;
        for atom in atoms {
            x += last.map_or(0.0, |l| between(l, atom.class, how.script)) / 18.0 * how.size;
            last = Some(atom.class);
            let width = atom.set.width;
            out.put(vec2(x, 0.0), atom.set);
            x += width;
        }
        out.width = x;
        out
    }

    fn atoms(&self, node: &MNode, how: How, out: &mut Vec<Atom>) {
        let size = how.size;
        let mut one = |class, set| out.push(Atom { class, set });
        match node {
            MNode::Run(run) => self.run(run, how, out),
            MNode::Frac { kind, num, den } => {
                let set = self.fraction(*kind, num, den, how);
                one(MClass::Inner, set);
            }
            MNode::Script { kind, base, sub, sup } => {
                let big = matches!(base.as_slice(), [MNode::Run(r)] if r.text.chars().count() == 1 && r.text.chars().all(is_nary_char));
                if big && let [MNode::Run(run)] = base.as_slice() {
                    let sign = run.text.chars().next().unwrap_or('∑');
                    let set = self.operator(sign, None, (sub, sup), how);
                    return one(MClass::Op, set);
                }
                let mut parts = Vec::new();
                for node in base {
                    self.atoms(node, how.deeper(), &mut parts);
                }
                let class = match parts.as_slice() {
                    [one] => one.class,
                    _ => MClass::Ord,
                };
                let set = self.scripts(self.list(base, how.deeper()), (sub, sup), *kind == ScriptKind::Pre, how);
                one(class, set);
            }
            MNode::Rad { deg, deg_hide, e } => {
                let set = self.root(if *deg_hide { &[] } else { deg }, e, how);
                one(MClass::Ord, set);
            }
            MNode::Nary { chr, lim_loc, sub, sup, sub_hide, sup_hide, e, .. } => {
                let none = Vec::new();
                let (sub, sup) = (if *sub_hide { &none } else { sub }, if *sup_hide { &none } else { sup });
                let set = self.operator(*chr, *lim_loc, (sub, sup), how);
                one(MClass::Op, set);
                for node in e {
                    self.atoms(node, how.deeper(), out);
                }
            }
            MNode::Delim { beg, end, sep, elems, .. } => {
                let set = self.fenced((*beg, *end, *sep), elems, how);
                one(MClass::Inner, set);
            }
            MNode::Func { name, e } => {
                let set = self.list(name, how.deeper());
                one(MClass::Op, set);
                for node in e {
                    self.atoms(node, how.deeper(), out);
                }
            }
            MNode::Lim { upper, e, lim } => {
                let base = self.list(e, how.deeper());
                let none = Vec::new();
                let set = if how.display {
                    self.stacked(base, if *upper { (&none, lim) } else { (lim, &none) }, how)
                } else {
                    self.scripts(base, if *upper { (&none, lim) } else { (lim, &none) }, false, how)
                };
                one(MClass::Op, set);
            }
            MNode::Acc { chr, e } => {
                let set = self.accent(*chr, e, how);
                one(MClass::Ord, set);
            }
            MNode::Bar { top, e } => {
                let mut set = self.list(e, how.deeper());
                let y = if *top { -set.over - size * 0.12 } else { set.under + size * 0.12 };
                set.line(vec![vec2(0.0, y), vec2(set.width, y)], self.rule(size));
                one(MClass::Ord, set);
            }
            MNode::BorderBox { hide, strike, e } => {
                let inner = self.list(e, how.deeper());
                let pad = size * 0.25;
                let mut set = Equation::default();
                let (w, top, bottom) = (inner.width + 2.0 * pad, -inner.over - pad, inner.under + pad);
                set.put(vec2(pad, 0.0), inner);
                set.width = w;
                let sides = [
                    [vec2(0.0, top), vec2(w, top)],
                    [vec2(0.0, bottom), vec2(w, bottom)],
                    [vec2(0.0, top), vec2(0.0, bottom)],
                    [vec2(w, top), vec2(w, bottom)],
                ];
                let mid = (top + bottom) * 0.5;
                let strikes = [
                    [vec2(0.0, mid), vec2(w, mid)],
                    [vec2(w * 0.5, top), vec2(w * 0.5, bottom)],
                    [vec2(0.0, bottom), vec2(w, top)],
                    [vec2(0.0, top), vec2(w, bottom)],
                ];
                for side in sides.into_iter().zip(hide).filter(|(_, hidden)| !**hidden).map(|(side, _)| side) {
                    set.line(side.to_vec(), self.rule(size));
                }
                for line in strikes.into_iter().zip(strike).filter(|(_, on)| **on).map(|(line, _)| line) {
                    set.line(line.to_vec(), self.rule(size));
                }
                one(MClass::Ord, set);
            }
            MNode::Boxed { e } => {
                let set = self.list(e, how.deeper());
                one(MClass::Ord, set);
            }
            MNode::GroupChr { chr, top, e } => {
                let mut set = self.list(e, how.deeper());
                let (w, h) = (set.width, size * 0.22);
                let y = if *top { -set.over - size * 0.1 } else { set.under + size * 0.1 };
                let up = if *top { -1.0 } else { 1.0 };
                match chr {
                    '⏞' | '⏟' | '︷' | '︸' => {
                        for (from, to) in [(0.0, w * 0.5), (w, w * 0.5)] {
                            let bend = (to - from) * 0.12;
                            let points = [vec2(from, y), vec2(from, y + up * h), vec2(to - bend * 4.0, y), vec2(to - bend, y + up * h * 0.5)];
                            let mut points = curve(points);
                            points.push(vec2(to, y + up * h));
                            set.line(points, self.rule(size));
                        }
                    }
                    _ => {
                        let y = y + up * h * 0.5;
                        set.line(vec![vec2(0.0, y), vec2(w, y)], self.rule(size));
                        let head = size * 0.14;
                        let mut arrow = |x: f32, to: f32| {
                            set.line(vec![vec2(x - to * head, y - head), vec2(x, y), vec2(x - to * head, y + head)], self.rule(size))
                        };
                        if matches!(chr, '→' | '⇒' | '↔' | '⇔' | '\u{20D7}') {
                            arrow(w, 1.0);
                        }
                        if matches!(chr, '←' | '⇐' | '↔' | '⇔') {
                            arrow(0.0, -1.0);
                        }
                    }
                }
                one(MClass::Ord, set);
            }
            MNode::EqArr { rows } => {
                let set = self.aligned(rows, how);
                one(MClass::Ord, set);
            }
            MNode::Matrix { rows, col_jc } => {
                let inner = How { display: false, ..how.deeper() };
                let cells = rows.iter().map(|row| row.iter().map(|cell| self.list(cell, inner)).collect()).collect();
                let set = self.grid(cells, |n| col_jc.get(n).copied().unwrap_or_default(), |_| size, how);
                one(MClass::Inner, set);
            }
            MNode::Phant { show, zero_wid, zero_asc, zero_desc, e } => {
                let mut set = self.list(e, how.deeper());
                if !show {
                    set.items.clear();
                }
                set.width *= f32::from(u8::from(!zero_wid));
                set.over *= f32::from(u8::from(!zero_asc));
                set.under *= f32::from(u8::from(!zero_desc));
                one(MClass::Ord, set);
            }
        }
    }

    /// Letters and signs in a row: numbers and names stay together, every other character is a part of its own.
    fn run(&self, run: &MRun, how: How, out: &mut Vec<Atom>) {
        let size = how.size;
        let bold = matches!(run.sty, Some(MSty::Bold | MSty::BoldItalic));
        if run.nor {
            let set = self.letters(&run.text, size, (self.pen.words, bold, false));
            return out.push(Atom { class: MClass::Ord, set });
        }
        let mut plain = String::new();
        let flush = |plain: &mut String, out: &mut Vec<Atom>| {
            if !plain.is_empty() {
                let set = self.letters(plain, size, (self.pen.face, bold, false));
                // sin, log and the like stand apart from what they are of.
                let name = plain.chars().count() > 1 && plain.chars().all(char::is_alphabetic);
                out.push(Atom { class: if name { MClass::Op } else { MClass::Ord }, set });
                plain.clear();
            }
        };
        for c in run.text.chars() {
            let upright = matches!(run.sty, Some(MSty::Plain | MSty::Bold)) || run.scr != MScr::Roman;
            if run.scr == MScr::Roman && !bold && (c.is_ascii_digit() || c == '.' || (upright && c.is_alphabetic())) {
                plain.push(c);
                continue;
            }
            flush(&mut plain, out);
            let blank = match c {
                ' ' | '\u{A0}' => Some(0.25),
                '\u{2003}' => Some(1.0),
                '\u{2002}' => Some(0.5),
                '\u{2004}' | '\u{2005}' => Some(5.0 / 18.0),
                '\u{205F}' => Some(4.0 / 18.0),
                '\u{2009}' | '\u{2006}' => Some(3.0 / 18.0),
                '\u{200A}' => Some(1.0 / 18.0),
                '\u{200B}' | '\u{2061}'..='\u{2064}' => Some(0.0),
                '&' => Some(0.0),
                _ => None,
            };
            if let Some(wide) = blank {
                out.push(Atom { class: MClass::Ord, set: Equation { width: wide * size, ..Default::default() } });
                continue;
            }
            let c = match c {
                '-' => '−',
                '*' => '∗',
                c => c,
            };
            if is_nary_char(c) && !run.lit {
                out.push(Atom { class: MClass::Op, set: self.big(c, how) });
                continue;
            }
            // Letters lean, but for the large Greek ones.
            let leans = !upright && c.is_alphabetic() && !('\u{391}'..='\u{3A9}').contains(&c);
            let own = math_alnum(c, bold, leans, run.scr);
            let has = own != c && self.ui.fonts_mut(|f| f.has_glyph(&FontId::new(size, self.pen.face.family(false, false)), own));
            let mut set = if has { self.sign(own, size) } else { self.letters(c.encode_utf8(&mut [0; 4]), size, (self.pen.face, bold, leans)) };
            if leans && !has {
                set.width += size * 0.03;
            }
            out.push(Atom { class: if c.is_alphabetic() { MClass::Ord } else { math_class(c) }, set });
        }
        flush(&mut plain, out);
    }

    /// The letters over and under others: smaller.
    fn small(&self, how: How) -> How {
        How { size: (how.size * SCRIPT).max(self.pen.size * LEAST), display: false, script: true, deep: how.deep + 1 }
    }

    fn fraction(&self, kind: FracKind, num: &[MNode], den: &[MNode], how: How) -> Equation {
        let size = how.size;
        if kind == FracKind::Linear || kind == FracKind::Skewed {
            let mut set = self.list(num, how.deeper());
            let slash = self.sign('/', size);
            set.put(vec2(set.width, 0.0), slash);
            let den = self.list(den, how.deeper());
            set.put(vec2(set.width, 0.0), den);
            return set;
        }
        let part = if how.display { How { display: false, ..how.deeper() } } else { self.small(how) };
        let (num, den) = (self.list(num, part), self.list(den, part));
        let (axis, rule) = (self.axis(size), self.rule(size));
        let gap = rule * 0.5 + size * if how.display { 0.16 } else { 0.09 };
        let edge = size * 0.1;
        let width = num.width.max(den.width) + 2.0 * edge;
        let mut set = Equation::default();
        let up = axis + gap + num.under.max(0.0);
        let down = gap - axis + den.over;
        set.put(vec2((width - num.width) * 0.5, -up), num);
        set.put(vec2((width - den.width) * 0.5, down), den);
        if kind == FracKind::Bar {
            set.line(vec![vec2(edge * 0.4, -axis), vec2(width - edge * 0.4, -axis)], rule);
        }
        set.width = width;
        set
    }

    fn scripts(&self, base: Equation, (sub, sup): (&[MNode], &[MNode]), before: bool, how: How) -> Equation {
        let size = how.size;
        let small = self.small(how);
        let (sub, sup) = (self.list(sub, small), self.list(sup, small));
        let has = |part: &Equation| part.width > 0.0;
        // What is written over a letter starts at the same height over all of them, and at the corner of what is taller.
        let mut up = (base.over - small.size * 0.42).max(size * 0.38).max(sup.under + size * 0.18);
        let down = (base.under + small.size * 0.12).max(size * 0.18).max(sub.over - size * 0.5);
        if has(&sub) && has(&sup) {
            let gap = up - sup.under + down - sub.over;
            up += (size * 0.12 - gap).max(0.0);
        }
        let wide = sub.width.max(sup.width);
        let mut set = Equation::default();
        if before {
            set.put(vec2(wide - sup.width, -up), sup);
            set.put(vec2(wide - sub.width, down), sub);
            set.put(vec2(wide, 0.0), base);
            return set;
        }
        let at = base.width + size * 0.03;
        set.put(Vec2::ZERO, base);
        if has(&sup) {
            set.put(vec2(at, -up), sup);
        }
        if has(&sub) {
            set.put(vec2(at, down), sub);
        }
        set.width += size * 0.05;
        set
    }

    /// A large sign such as ∑, in the middle of the line.
    fn big(&self, sign: char, how: How) -> Equation {
        let tall = match (how.display, is_integral(sign)) {
            (true, true) => 1.9,
            (true, false) => 1.5,
            (false, true) => 1.25,
            (false, false) => 1.08,
        };
        let sign = self.sign(sign, how.size * tall);
        let middle = (sign.over - sign.under) * 0.5;
        let mut set = Equation::default();
        set.put(vec2(0.0, middle - self.axis(how.size)), sign);
        set
    }

    fn operator(&self, sign: char, place: Option<LimLoc>, (sub, sup): (&[MNode], &[MNode]), how: How) -> Equation {
        let base = self.big(sign, how);
        let over = match place {
            Some(place) => place == LimLoc::UndOvr && how.display,
            None => how.display && !is_integral(sign),
        };
        if over { self.stacked(base, (sub, sup), how) } else { self.scripts(base, (sub, sup), false, how) }
    }

    /// `base` with what is written right under and over it.
    fn stacked(&self, base: Equation, (sub, sup): (&[MNode], &[MNode]), how: How) -> Equation {
        let small = self.small(how);
        let (sub, sup) = (self.list(sub, small), self.list(sup, small));
        let width = base.width.max(sub.width).max(sup.width);
        let gap = how.size * 0.14;
        let (top, bottom) = (base.over, base.under);
        let mut set = Equation::default();
        set.put(vec2((width - base.width) * 0.5, 0.0), base);
        if sup.width > 0.0 {
            set.put(vec2((width - sup.width) * 0.5, -(top + gap + sup.under)), sup);
        }
        if sub.width > 0.0 {
            set.put(vec2((width - sub.width) * 0.5, bottom + gap + sub.over), sub);
        }
        set.width = width;
        set
    }

    fn root(&self, degree: &[MNode], e: &[MNode], how: How) -> Equation {
        let size = how.size;
        let inner = self.list(e, how.deeper());
        let rule = self.rule(size);
        let top = -(inner.over.max(size * 0.5) + size * 0.14);
        let bottom = inner.under.max(size * 0.05);
        let high = bottom - top;
        let hook = size * 0.5;
        let small = self.small(self.small(how));
        let degree = self.list(degree, small);
        let lead = (degree.width - hook * 0.45).max(0.0);
        let mut set = Equation::default();
        let from = bottom - (high * 0.5).min(size * 0.62);
        let points = vec![
            vec2(lead, from + size * 0.05),
            vec2(lead + hook * 0.28, from),
            vec2(lead + hook * 0.58, bottom),
            vec2(lead + hook, top),
            vec2(lead + hook + inner.width + size * 0.12, top),
        ];
        set.line(points, rule);
        if degree.width > 0.0 {
            set.put(vec2(lead + hook * 0.45 - degree.width, from - size * 0.1 - degree.under), degree);
        }
        let width = lead + hook + inner.width + size * 0.12;
        set.put(vec2(lead + hook + size * 0.06, 0.0), inner);
        set.width = width;
        set
    }

    /// The bracket `sign` around something `over` and `under` the baseline.
    fn bracket(&self, sign: char, (over, under): (f32, f32), size: f32, script: bool) -> Equation {
        let usual = self.sign(sign, size);
        let axis = self.axis(size);
        // As far over the middle of the line as under it.
        let half = (over - axis).max(under + axis) + size * 0.04;
        if script || half * 2.0 <= usual.height() * 1.22 {
            return usual;
        }
        let (top, bottom, mid) = (-axis - half, -axis + half, -axis);
        let w = size * (0.24 + 0.05 * (half / size).min(3.0));
        let rule = self.rule(size) * 1.25;
        let pad = size * 0.08;
        let mirrored = matches!(sign, ')' | ']' | '}' | '⟩' | '⌉' | '⌋' | '〉');
        let x = |x: f32| pad + if mirrored { w - x } else { x };
        let lines: Vec<Vec<Vec2>> = match sign {
            '(' | ')' => {
                let mut all = curve([vec2(x(w), top), vec2(x(w * 0.35), top + half * 0.35), vec2(x(0.0), mid - half * 0.4), vec2(x(0.0), mid)]);
                all.extend(curve([vec2(x(0.0), mid), vec2(x(0.0), mid + half * 0.4), vec2(x(w * 0.35), bottom - half * 0.35), vec2(x(w), bottom)]));
                vec![all]
            }
            '[' | ']' => vec![vec![vec2(x(w * 0.8), top), vec2(x(w * 0.2), top), vec2(x(w * 0.2), bottom), vec2(x(w * 0.8), bottom)]],
            '⌈' | '⌉' => vec![vec![vec2(x(w * 0.8), top), vec2(x(w * 0.2), top), vec2(x(w * 0.2), bottom)]],
            '⌊' | '⌋' => vec![vec![vec2(x(w * 0.2), top), vec2(x(w * 0.2), bottom), vec2(x(w * 0.8), bottom)]],
            '⟨' | '⟩' | '〈' | '〉' => vec![vec![vec2(x(w * 0.8), top), vec2(x(w * 0.1), mid), vec2(x(w * 0.8), bottom)]],
            '{' | '}' => {
                let (stem, bend) = (x(w * 0.5), (half * 0.35).min(size * 0.3));
                let mut all = curve([vec2(x(w), top), vec2(stem, top), vec2(stem, top + bend * 0.4), vec2(stem, top + bend)]);
                all.extend(curve([vec2(stem, mid - bend), vec2(stem, mid - bend * 0.3), vec2(stem, mid), vec2(x(0.0), mid)]));
                all.extend(curve([vec2(x(0.0), mid), vec2(stem, mid), vec2(stem, mid + bend * 0.3), vec2(stem, mid + bend)]));
                all.extend(curve([vec2(stem, bottom - bend), vec2(stem, bottom - bend * 0.4), vec2(stem, bottom), vec2(x(w), bottom)]));
                vec![all]
            }
            '|' | '∣' => vec![vec![vec2(pad, top), vec2(pad, bottom)]],
            '‖' | '∥' => vec![vec![vec2(pad, top), vec2(pad, bottom)], vec![vec2(pad + size * 0.18, top), vec2(pad + size * 0.18, bottom)]],
            '/' => vec![vec![vec2(pad + w, top), vec2(pad, bottom)]],
            '\\' => vec![vec![vec2(pad, top), vec2(pad + w, bottom)]],
            _ => return usual,
        };
        let mut set = Equation::default();
        for line in lines {
            set.line(line, rule);
        }
        let wide = match sign {
            '|' | '∣' => 0.0,
            '‖' | '∥' => size * 0.18,
            _ => w,
        };
        set.width = wide + 2.0 * pad;
        set
    }

    fn fenced(&self, (beg, end, sep): (Option<char>, Option<char>, Option<char>), elems: &[Vec<MNode>], how: How) -> Equation {
        let parts: Vec<Equation> = elems.iter().map(|e| self.list(e, how.deeper())).collect();
        let reach = parts.iter().fold((0.0f32, 0.0f32), |(o, u), p| (o.max(p.over), u.max(p.under)));
        let sign = |c: char| self.bracket(c, reach, how.size, false);
        let mut set = Equation::default();
        if let Some(beg) = beg {
            set.put(Vec2::ZERO, sign(beg));
        }
        let count = parts.len();
        for (n, part) in parts.into_iter().enumerate() {
            set.put(vec2(set.width, 0.0), part);
            if n + 1 < count {
                let between = sign(sep.unwrap_or('|'));
                set.put(vec2(set.width + how.size * 0.1, 0.0), between);
                set.width += how.size * 0.1;
            }
        }
        if let Some(end) = end {
            set.put(vec2(set.width, 0.0), sign(end));
        }
        set
    }

    fn accent(&self, chr: char, e: &[MNode], how: How) -> Equation {
        let size = how.size;
        let mut set = self.list(e, how.deeper());
        let (w, y) = (set.width, -set.over - size * 0.08);
        let rule = self.rule(size);
        let (mid, high) = (w * 0.5 + size * 0.04, size * 0.14);
        let half = (w * 0.4).clamp(size * 0.14, size * 0.6);
        match chr {
            '\u{302}' | '^' | 'ˆ' => set.line(vec![vec2(mid - half, y), vec2(mid, y - high), vec2(mid + half, y)], rule),
            '\u{30C}' | 'ˇ' => set.line(vec![vec2(mid - half, y - high), vec2(mid, y), vec2(mid + half, y - high)], rule),
            '\u{303}' | '~' | '˜' => {
                let h = high * 0.9;
                set.line(
                    curve([vec2(mid - half, y), vec2(mid - half * 0.3, y - 2.2 * h), vec2(mid + half * 0.3, y + 1.2 * h), vec2(mid + half, y - h)]),
                    rule,
                );
            }
            '\u{304}' | '\u{305}' | '¯' | '‾' => set.line(vec![vec2(size * 0.04, y - high * 0.3), vec2(w, y - high * 0.3)], rule),
            '\u{301}' | '´' => set.line(vec![vec2(mid - size * 0.05, y), vec2(mid + size * 0.1, y - high)], rule),
            '\u{300}' | '`' => set.line(vec![vec2(mid + size * 0.05, y), vec2(mid - size * 0.1, y - high)], rule),
            '\u{306}' | '˘' => {
                set.line(
                    curve([
                        vec2(mid - half, y - high),
                        vec2(mid - half * 0.6, y + high * 0.2),
                        vec2(mid + half * 0.6, y + high * 0.2),
                        vec2(mid + half, y - high),
                    ]),
                    rule,
                );
            }
            '\u{307}' | '\u{308}' | '\u{20DB}' | '˙' | '¨' => {
                let dots: &[f32] = match chr {
                    '\u{307}' | '˙' => &[0.0],
                    '\u{308}' | '¨' => &[-0.13, 0.13],
                    _ => &[-0.22, 0.0, 0.22],
                };
                let r = size * 0.055;
                for dx in dots {
                    set.items.push(Item::Dot(vec2(mid + dx * size, y - r), r));
                }
                set.over = set.over.max(-y + 2.0 * r);
            }
            '\u{20D7}' | '→' | '\u{20D6}' | '←' => {
                let (from, to) = (mid - half.max(size * 0.22), mid + half.max(size * 0.22));
                let (y, head) = (y - high * 0.5, size * 0.09);
                set.line(vec![vec2(from, y), vec2(to, y)], rule);
                let (tip, back) = if matches!(chr, '\u{20D7}' | '→') { (to, -head) } else { (from, head) };
                set.line(vec![vec2(tip + back, y - head), vec2(tip, y), vec2(tip + back, y + head)], rule);
            }
            _ => {
                let sign = self.sign(chr, size);
                let at = vec2(mid - sign.width * 0.5, y - sign.under);
                set.put(at, sign);
            }
        }
        set.width = w;
        set
    }

    /// Rows of an equation that line up at their `&`.
    fn aligned(&self, rows: &[Vec<MNode>], how: How) -> Equation {
        let mut cells: Vec<Vec<Equation>> = Vec::new();
        for row in rows {
            let mut columns: Vec<Vec<MNode>> = vec![Vec::new()];
            for node in row {
                match node {
                    MNode::Run(run) if !run.nor && run.text.contains(['&', '#']) => {
                        for (n, piece) in run.text.split(['&', '#']).enumerate() {
                            if n > 0 {
                                columns.push(Vec::new());
                            }
                            if let Some(last) = columns.last_mut().filter(|_| !piece.is_empty()) {
                                last.push(MNode::Run(MRun { text: piece.to_owned(), ..run.clone() }));
                            }
                        }
                    }
                    node => {
                        if let Some(last) = columns.last_mut() {
                            last.push(node.clone());
                        }
                    }
                }
            }
            cells.push(columns.iter().map(|c| self.list(c, how.deeper())).collect());
        }
        let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
        let place = |n: usize| match n % 2 {
            _ if columns == 1 => ColJc::Center,
            0 => ColJc::Right,
            _ => ColJc::Left,
        };
        // The two halves of an equation are close; the next one of the row stands apart.
        self.grid(cells, place, |n| if n % 2 == 0 { how.size * 0.28 } else { how.size * 1.6 }, how)
    }

    /// Cells in rows and columns, their middle on the line. `gap` is the room after column n.
    fn grid(&self, rows: Vec<Vec<Equation>>, place: impl Fn(usize) -> ColJc, gap: impl Fn(usize) -> f32, how: How) -> Equation {
        let size = how.size;
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        let widths: Vec<f32> = (0..columns).map(|c| rows.iter().filter_map(|r| r.get(c)).map(|e| e.width).fold(0.0, f32::max)).collect();
        let reach = |row: &[Equation]| row.iter().fold((size * 0.72, size * 0.24), |(o, u), e| (f32::max(o, e.over), f32::max(u, e.under)));
        let apart = size * 0.32;
        let total = rows.iter().map(|r| reach(r)).map(|(o, u)| o + u).sum::<f32>() + apart * rows.len().saturating_sub(1) as f32;
        let mut y = -self.axis(size) - total * 0.5;
        let mut set = Equation::default();
        let mut wide = 0.0f32;
        for row in rows {
            let (over, under) = reach(&row);
            y += over;
            let mut x = 0.0;
            for (c, cell) in row.into_iter().enumerate() {
                let free = widths[c] - cell.width;
                let left = match place(c) {
                    ColJc::Left => 0.0,
                    ColJc::Center => free * 0.5,
                    ColJc::Right => free,
                };
                set.put(vec2(x + left, y), cell);
                x += widths[c];
                wide = wide.max(x);
                x += gap(c);
            }
            y += under + apart;
        }
        set.width = wide;
        set
    }
}

/// A character as many bytes long as `c` that never shows and that no line is broken after.
fn stand_in(c: char) -> char {
    match c.len_utf8() {
        1 => 'a',
        2 => 'é',
        3 => 'ᴀ',
        _ => '𝐀',
    }
}

/// `text` as the letters an equation takes the place of: as many characters, of the same lengths.
pub(super) fn stood_in(text: &str) -> String {
    text.chars().map(stand_in).collect()
}

/// Where the middle of a row is over the baseline of its words in `font`, whose lines are `row` high.
pub(super) fn baseline(ui: &Ui, font: &FontId, row: f32) -> f32 {
    let format = TextFormat { font_id: font.clone(), line_height: Some(row), ..Default::default() };
    let galley = ui.fonts_mut(|f| f.layout_job(LayoutJob::single_section("x".to_owned(), format)));
    let row = galley.rows.first().map(|r| (r.pos.y + r.size.y * 0.5, r.glyphs.first().map(|g| r.pos.y + g.pos.y)));
    row.and_then(|(mid, base)| Some(base? - mid)).unwrap_or(font.size * 0.32)
}

/// The place of an equation whose words' row is `row`: the start of its baseline.
pub(super) fn on_row(row: egui::Rect, baseline: f32) -> Pos2 {
    pos2(row.left(), row.center().y + baseline)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(latex: &str, display: bool, room: f32) -> Option<Equation> {
        let ctx = egui::Context::default();
        let mut out = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let pen = Pen { face: Typeface::OWN, words: Typeface::OWN, size: 20.0, ink: Color32::BLACK };
            out = laid(ui, latex, pen, display, room);
        })
        .textures_delta
        .clear();
        out
    }

    fn free(latex: &str) -> Equation {
        set(latex, true, f32::INFINITY).unwrap()
    }

    /// What is written over a letter goes higher, under it lower, and the parts of a fraction both.
    #[test]
    fn an_equation_has_its_parts_where_they_belong() {
        let x = free("x");
        assert!(free("x^2").over > x.over && free("x^2").under <= x.under + 1.0);
        assert!(free("x_i").under > x.under);
        let half = free(r"\frac{x}{y}");
        assert!(half.over > x.over && half.under > x.under && half.width < free("x+y").width);
        assert!(free(r"\sqrt{x}").width > x.width);
        assert!(free(r"\sum_{i=1}^{n} i").height() > free("i").height() * 2.0);
        assert!(free(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}").height() > x.height() * 2.0);
        assert!(free(r"\left( \frac{a}{b} \right)").over >= free(r"\frac{a}{b}").over);
        assert!(free("a+b").width > free("ab").width, "a sign stands apart from the letters");
    }

    #[test]
    fn an_equation_too_wide_is_made_smaller() {
        let long = r"a+b+c+d+e+f+g+h+i+j+k+l+m+n";
        assert!(free(long).width > 100.0);
        assert!(set(long, true, 100.0).unwrap().width <= 100.5);
    }

    /// Whatever is typed is set, however odd or unfinished.
    #[test]
    fn unfinished_equations_are_set_too() {
        for latex in
            [r"\frac{", r"x^", r"_", r"\left(", r"\begin{matrix} a & ", r"}{", r"\nosuch{x}", r"\hat{", "é漢🙂", r"\\", "&&", "#", r"\text{a b}"]
        {
            _ = set(latex, true, 50.0);
            _ = set(latex, false, 50.0);
        }
        let deep = r"\sqrt{".repeat(400);
        _ = set(&deep, true, 50.0);
        assert!(set("  ", true, 50.0).is_none());
        assert_eq!(stood_in("$é漢🙂$").len(), "$é漢🙂$".len());
    }
}
