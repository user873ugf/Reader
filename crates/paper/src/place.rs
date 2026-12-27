//! Where a page's places go when its text takes more or less room: one scale across the page, one down it, so what stood side
//! by side still does.

use crate::Rect;

/// How the places of a page move: pairs of a place in the book and where it goes, in order, across and down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageMap {
    pub(crate) across: Vec<[f32; 2]>,
    pub(crate) down: Vec<[f32; 2]>,
}

/// Where `at` goes: between two pairs in proportion, past the last ones as far from them as it was.
fn along(pairs: &[[f32; 2]], at: f32, from: usize, to: usize) -> f32 {
    let (from, to) = (|p: &[f32; 2]| if from == 0 { p[0] } else { p[1] }, |p: &[f32; 2]| if to == 0 { p[0] } else { p[1] });
    let (Some(first), Some(last)) = (pairs.first(), pairs.last()) else { return at };
    if at <= from(first) {
        return to(first) + at - from(first);
    }
    if at >= from(last) {
        return to(last) + at - from(last);
    }
    let pair = pairs.windows(2).find_map(|w| w.get(1).zip(w.first()).filter(|(b, _)| at <= from(b)));
    let Some((b, a)) = pair else { return at };
    let room = from(b) - from(a);
    if room < 1e-3 { to(b) } else { to(a) + (to(b) - to(a)) * (at - from(a)) / room }
}

impl PageMap {
    /// Everything stays where it is.
    pub fn is_still(&self) -> bool {
        self.across.iter().chain(&self.down).all(|[a, b]| (a - b).abs() < 0.05)
    }

    /// Where a place of the book's page shows.
    pub fn shown(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [along(&self.across, x, 0, 1), along(&self.down, y, 0, 1)]
    }

    /// The place of the book's page that shows at a point.
    pub fn original(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [along(&self.across, x, 1, 0), along(&self.down, y, 1, 0)]
    }

    pub fn shown_rect(&self, r: Rect) -> Rect {
        let ([x0, y0], [x1, y1]) = (self.shown([r[0], r[1]]), self.shown([r[2], r[3]]));
        [x0, y0, x1, y1]
    }

    /// Makes every place it leads to `scale` times as far from the corner, and moves it by `by`.
    pub(crate) fn scaled(&mut self, scale: f32, by: [f32; 2]) {
        self.across.iter_mut().for_each(|p| p[1] = p[1] * scale + by[0]);
        self.down.iter_mut().for_each(|p| p[1] = p[1] * scale + by[1]);
    }
}

/// Something that takes room down the page: a line, by its baseline, or a stretch kept as it is.
pub(crate) struct Node {
    /// The block it belongs to, whose lines follow each other.
    pub block: usize,
    pub sides: [f32; 2],
    /// Where it starts and ends in the book.
    pub from: f32,
    pub to: f32,
    /// Its size, as a share of the one it has in the book.
    pub scale: f32,
    /// The distance between lines the book gives text of its size, and how much of it is asked for; none for a stretch.
    pub pitch: f32,
    pub line: f32,
    /// Room asked for before and after it.
    pub before: f32,
    pub after: f32,
}

/// How many strips the page is looked at in to find what stands over what.
const STRIPS: usize = 96;

/// Where each node starts: as far under what stands over it as the book has it, scaled by `usual` where no line of its own
/// is asked for. `top` is where the text starts, in the book and here.
pub(crate) fn flow(nodes: &[Node], width: f32, usual: f32, top: [f32; 2]) -> Vec<f32> {
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|a, b| nodes.get(*a).map_or(0.0, |n| n.from).total_cmp(&nodes.get(*b).map_or(0.0, |n| n.from)));
    let mut at = vec![0.0f32; nodes.len()];
    let mut over: [Option<usize>; STRIPS] = [None; STRIPS];
    let strips = |sides: [f32; 2]| {
        let strip = |x: f32| ((x / width.max(1.0) * STRIPS as f32).max(0.0) as usize).min(STRIPS - 1);
        strip(sides[0])..=strip(sides[1])
    };
    let mut least = f32::MIN;
    let same = |a: &usize, b: &usize| nodes.get(*b).map_or(0.0, |n| n.from) - nodes.get(*a).map_or(0.0, |n| n.from) < 0.6;
    for level in order.chunk_by(same) {
        // What stands on one line of the page in several columns stays on one line.
        let mut place = least;
        for node in level.iter().filter_map(|i| nodes.get(*i)) {
            let above = over.get(strips(node.sides)).into_iter().flatten().flatten();
            let mut seen = usize::MAX;
            let mut free = true;
            for index in above {
                if *index == seen {
                    continue;
                }
                seen = *index;
                free = false;
                let Some((other, start)) = nodes.get(*index).zip(at.get(*index)) else { continue };
                let end = start + (other.to - other.from) * other.scale;
                place = place.max(end + distance(other, node, usual));
            }
            if free {
                place = place.max(top[1] + (node.from - top[0]) * usual + node.before);
            }
        }
        for index in level {
            let Some(node) = nodes.get(*index) else { continue };
            if let Some(slot) = at.get_mut(*index) {
                *slot = place;
            }
            over.get_mut(strips(node.sides)).into_iter().flatten().for_each(|o| *o = Some(*index));
        }
        least = place;
    }
    at
}

/// How far `node` starts from the end of `other`, which stands over it.
fn distance(other: &Node, node: &Node, usual: f32) -> f32 {
    let room = node.from - other.to;
    if other.block == node.block {
        return room * node.scale * node.line;
    }
    let lines = room.min(node.pitch).max(0.0);
    let line = (node.scale * node.line).max(if other.pitch > 0.0 { (other.scale * other.line).min(usual * other.line) } else { 0.0 });
    (room - lines) * usual + lines * line + other.after + node.before
}
