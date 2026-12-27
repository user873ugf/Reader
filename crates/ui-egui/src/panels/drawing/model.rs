//! The layers of a document's drawings, page by page, and the edits that arrange them. The front layer comes first, as the
//! panel lists them; the file keeps them from the back to the front.

use std::collections::HashSet;

use myapp_engine::{Edit, LayerChange};
use myapp_render::{Annotation, DocInfo};

use crate::comments::is_drawing;

/// A row of the Drawing panel.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LayerKey {
    Page(usize),
    /// A group of a page, by name.
    Group(usize, String),
    /// The drawing at (page, index).
    Layer(usize, usize),
}

impl LayerKey {
    pub(crate) fn page(&self) -> usize {
        match self {
            LayerKey::Page(page) | LayerKey::Group(page, _) | LayerKey::Layer(page, _) => *page,
        }
    }
}

/// Where a layer goes among its page's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Front,
    Forward,
    Backward,
    Back,
}

/// The drawings of one page, the front one first, those of a group together where its front one is.
#[derive(Clone, Debug)]
pub(crate) struct PageLayers<'a> {
    pub(crate) page: usize,
    pub(crate) layers: Vec<&'a Annotation>,
}

/// A row as the panel shows it.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) key: LayerKey,
    pub(crate) depth: usize,
    pub(crate) open: bool,
}

/// The layers of the document's pages that have any.
pub(crate) fn pages(info: &DocInfo) -> Vec<PageLayers<'_>> {
    let mut found: Vec<&Annotation> = info.annotations.iter().filter(|a| is_drawing(a)).collect();
    found.sort_by_key(|a| (a.page, std::cmp::Reverse(a.index)));
    found
        .chunk_by(|a, b| a.page == b.page)
        .filter_map(|page| {
            let mut layers: Vec<&Annotation> = Vec::with_capacity(page.len());
            let mut placed: HashSet<&str> = HashSet::new();
            for a in page {
                match a.layer_group.as_deref() {
                    None => layers.push(a),
                    Some(group) if placed.insert(group) => {
                        layers.extend(page.iter().filter(|other| other.layer_group.as_deref() == Some(group)));
                    }
                    Some(_) => {}
                }
            }
            Some(PageLayers { page: page.first()?.page, layers })
        })
        .collect()
}

/// The rows of `pages`, without what is under the rows in `folded`.
pub(crate) fn rows(pages: &[PageLayers<'_>], folded: &HashSet<LayerKey>) -> Vec<Row> {
    let mut rows = Vec::new();
    for page in pages {
        let key = LayerKey::Page(page.page);
        let open = !folded.contains(&key);
        rows.push(Row { key, depth: 0, open });
        if !open {
            continue;
        }
        for run in page.layers.chunk_by(|a, b| a.layer_group.is_some() && a.layer_group == b.layer_group) {
            let group = run.first().and_then(|a| a.layer_group.clone());
            let depth = if group.is_some() { 2 } else { 1 };
            let shown = group.is_none_or(|name| {
                let key = LayerKey::Group(page.page, name);
                let open = !folded.contains(&key);
                rows.push(Row { key, depth: 1, open });
                open
            });
            if shown {
                rows.extend(run.iter().map(|a| Row { key: LayerKey::Layer(a.page, a.index), depth, open: false }));
            }
        }
    }
    rows
}

impl<'a> PageLayers<'a> {
    /// The layers `key` stands for: itself, those of its group, or the page's.
    pub(crate) fn under(&self, key: &LayerKey) -> Vec<&'a Annotation> {
        let of = |a: &&&Annotation| match key {
            LayerKey::Page(page) => *page == a.page,
            LayerKey::Group(page, name) => *page == a.page && a.layer_group.as_ref() == Some(name),
            LayerKey::Layer(page, index) => (*page, *index) == (a.page, a.index),
        };
        self.layers.iter().filter(of).copied().collect()
    }

    fn position(&self, index: usize) -> Option<usize> {
        self.layers.iter().position(|a| a.index == index)
    }

    /// The edit that lists the page's layers in `order` (indices, the front one first); `None` when they are so already.
    fn ordered(&self, order: &[usize]) -> Option<Edit> {
        let back_first: Vec<usize> = order.iter().rev().copied().collect();
        (!back_first.is_sorted()).then_some(Edit::OrderAnnotations { page: self.page, order: back_first })
    }

    /// The edits that put `moved` before the layer now at `at` of the others, in the group `group` (`None` leaves them in
    /// theirs). The names of the groups go first: they name the layers by where they are before the move.
    fn put(&self, moved: &[&Annotation], at: usize, group: Option<Option<String>>) -> Vec<Edit> {
        let taken = |a: &&&Annotation| moved.iter().any(|m| m.index == a.index);
        let mut order: Vec<usize> = self.layers.iter().filter(|a| !taken(a)).map(|a| a.index).collect();
        let at = at.min(order.len());
        order.splice(at..at, moved.iter().map(|a| a.index));
        let regrouped = moved.iter().filter_map(|a| {
            let group = group.as_ref().filter(|group| **group != a.layer_group)?;
            Some(set_group(a, group.clone().unwrap_or_default()))
        });
        regrouped.chain(self.ordered(&order)).collect()
    }

    /// Brings `key` a step to the front or the back. A layer of a group moves inside it, and a group past its neighbour.
    pub(crate) fn step(&self, key: &LayerKey, step: Step) -> Vec<Edit> {
        let moved = self.under(key);
        let Some(first) = moved.first() else { return Vec::new() };
        // What it moves among: the layers of its group, or the page's layers and groups, each a run.
        let inside = matches!(key, LayerKey::Layer(..)).then_some(first.layer_group.as_ref()).flatten();
        let units: Vec<&[&Annotation]> = self
            .layers
            .chunk_by(|a, b| inside.is_none() && a.layer_group.is_some() && a.layer_group == b.layer_group)
            .filter(|unit| inside.is_none() || unit.iter().any(|a| a.layer_group.as_ref() == inside))
            .collect();
        let Some(from) = units.iter().position(|unit| unit.iter().any(|a| a.index == first.index)) else { return Vec::new() };
        let to = match step {
            Step::Front => 0,
            Step::Forward => from.saturating_sub(1),
            Step::Backward => (from + 1).min(units.len() - 1),
            Step::Back => units.len() - 1,
        };
        let start = units.first().and_then(|unit| self.position(unit.first()?.index)).unwrap_or(0);
        let before: usize = units.iter().enumerate().filter(|(n, _)| *n != from).take(to).map(|(_, unit)| unit.len()).sum();
        self.put(&moved, start + before, None)
    }

    /// Puts `keys` in a new group, at the place of the front one.
    pub(crate) fn group(&self, keys: &[LayerKey]) -> Vec<Edit> {
        let moved: Vec<&Annotation> = self.layers.iter().filter(|a| keys.contains(&LayerKey::Layer(a.page, a.index))).copied().collect();
        let Some(first) = moved.first() else { return Vec::new() };
        // In front of the whole group the front one is in, if any: a new group is never inside another.
        let front = match &first.layer_group {
            Some(group) => self.layers.iter().position(|a| a.layer_group.as_ref() == Some(group)),
            None => self.position(first.index),
        };
        let used = |name: &str| self.layers.iter().any(|a| a.layer_group.as_deref() == Some(name));
        let name = (1..=self.layers.len() + 1).map(|n| crate::i18n::fmt(tl!("Group {n}"), &[("n", &n.to_string())])).find(|name| !used(name));
        self.put(&moved, front.unwrap_or(0), Some(name))
    }

    /// Takes the layers of `keys` out of their groups; a layer alone lands in front of the group it leaves.
    pub(crate) fn ungroup(&self, keys: &[LayerKey]) -> Vec<Edit> {
        let mut edits = Vec::new();
        for key in keys {
            match key {
                LayerKey::Group(..) => edits.extend(self.under(key).into_iter().map(|a| set_group(a, String::new()))),
                LayerKey::Layer(_, index) => {
                    let grouped = self.under(key).into_iter().find_map(|a| a.layer_group.clone().map(|group| (a, group)));
                    if let Some((a, group)) = grouped {
                        let front = self.layers.iter().position(|a| a.layer_group.as_ref() == Some(&group)).unwrap_or(0);
                        // Several at once keep their order: only one alone needs a place outside.
                        let alone = keys.len() == 1 && self.layers.iter().any(|b| b.index != *index && b.layer_group.as_ref() == Some(&group));
                        if alone {
                            edits.extend(self.put(&[a], front, Some(None)));
                        } else {
                            edits.push(set_group(a, String::new()));
                        }
                    }
                }
                LayerKey::Page(_) => {}
            }
        }
        edits
    }
}

/// Where a drop of `keys` at position `to` of `rows` (counted without them), under `parent`, puts them: the edits, or `None`
/// where they cannot go (another page, a group inside a group).
pub(crate) fn dropped(pages: &[PageLayers<'_>], rows: &[Row], keys: &[LayerKey], to: usize, parent: Option<&LayerKey>) -> Option<Vec<Edit>> {
    let page = keys.first()?.page();
    let layers = pages.iter().find(|p| p.page == page)?;
    let movable = |key: &LayerKey| key.page() == page && !matches!(key, LayerKey::Page(_));
    let nested = matches!(parent, Some(LayerKey::Group(..))) && keys.iter().any(|key| matches!(key, LayerKey::Group(..)));
    if nested || !keys.iter().all(movable) {
        return None;
    }
    let moved: Vec<&Annotation> =
        layers.layers.iter().filter(|a| keys.iter().any(|key| layers.under(key).iter().any(|m| m.index == a.index))).copied().collect();
    let is_moved = |a: &Annotation| moved.iter().any(|m| m.index == a.index);
    // The row it lands under, past the rows of a moved group.
    let above = rows.iter().filter(|row| !keys.contains(&row.key)).take(to);
    let above = above.filter(|row| !matches!(&row.key, LayerKey::Layer(..)) || !layers.under(&row.key).iter().any(|a| is_moved(a))).last()?;
    if above.key.page() != page {
        return None;
    }
    let others: Vec<&&Annotation> = layers.layers.iter().filter(|a| !is_moved(a)).collect();
    let past = |key: &LayerKey| {
        let under = layers.under(key);
        others.iter().rposition(|a| under.iter().any(|b| b.index == a.index)).map_or(0, |at| at + 1)
    };
    let group = match parent {
        Some(LayerKey::Group(_, name)) => Some(name.clone()),
        _ => None,
    };
    let at = match &above.key {
        LayerKey::Page(_) => 0,
        // Just inside an open group, or past a closed one.
        LayerKey::Group(_, name) if group.as_ref() == Some(name) => {
            let first = |a: &&&Annotation| a.layer_group.as_ref() == Some(name);
            others.iter().position(first).unwrap_or(others.len())
        }
        LayerKey::Group(..) => past(&above.key),
        // Under a layer of a group, but out of it: past the whole group.
        LayerKey::Layer(_, index) => match layers.layers.iter().find(|a| a.index == *index).and_then(|a| a.layer_group.clone()) {
            Some(own) if group.as_ref() != Some(&own) => past(&LayerKey::Group(page, own)),
            _ => past(&above.key),
        },
    };
    let whole_group = keys.iter().any(|key| matches!(key, LayerKey::Group(..)));
    Some(layers.put(&moved, at, (!whole_group).then_some(group)))
}

fn set_group(a: &Annotation, group: String) -> Edit {
    Edit::SetAnnotationLayer { page: a.page, index: a.index, change: LayerChange { group: Some(group), ..Default::default() } }
}

/// The edits that hide or show `layers`.
pub(crate) fn hide(layers: &[&Annotation], hidden: bool) -> Vec<Edit> {
    let change = LayerChange { hidden: Some(hidden), ..Default::default() };
    let other = layers.iter().filter(|a| a.hidden != hidden);
    other.map(|a| Edit::SetAnnotationLayer { page: a.page, index: a.index, change: change.clone() }).collect()
}

/// The edits that lock or unlock `layers`.
pub(crate) fn lock(layers: &[&Annotation], locked: bool) -> Vec<Edit> {
    layers.iter().filter(|a| a.locked != locked).map(|a| Edit::LockAnnotation { page: a.page, index: a.index, locked }).collect()
}

/// The edits that name `key`: a layer, or all of a group's.
pub(crate) fn rename(layers: &[&Annotation], key: &LayerKey, name: &str) -> Vec<Edit> {
    let name = name.trim().to_owned();
    match key {
        LayerKey::Group(..) if !name.is_empty() => layers.iter().map(|a| set_group(a, name.clone())).collect(),
        LayerKey::Layer(page, index) => {
            let change = LayerChange { name: Some(name), ..Default::default() };
            vec![Edit::SetAnnotationLayer { page: *page, index: *index, change }]
        }
        _ => Vec::new(),
    }
}

/// The edits that copy `layers`, each copy just in front of its own: the front ones first, so the others keep their places.
pub(crate) fn duplicate(layers: &[&Annotation]) -> Vec<Edit> {
    /// How far a copy lands from the original, in page units.
    const AWAY: f64 = 10.0;
    let mut keys: Vec<(usize, usize)> = layers.iter().map(|a| (a.page, a.index)).collect();
    keys.sort_unstable_by(|a, b| b.cmp(a));
    keys.into_iter().map(|(page, index)| Edit::DuplicateAnnotation { page, index, by: [AWAY, -AWAY] }).collect()
}

/// The edits that delete `layers`, without the locked ones: the last ones first, so the others keep their places.
pub(crate) fn delete(layers: &[&Annotation]) -> Vec<Edit> {
    let mut keys: Vec<(usize, usize)> = layers.iter().filter(|a| !a.locked).map(|a| (a.page, a.index)).collect();
    keys.sort_unstable_by(|a, b| b.cmp(a));
    keys.into_iter().map(|(page, index)| Edit::DeleteAnnotation { page, index }).collect()
}

/// `edits` as one undo step.
pub(crate) fn one_step(label: &'static str, mut edits: Vec<Edit>) -> Option<Edit> {
    match edits.len() {
        0 | 1 => edits.pop(),
        _ => Some(Edit::Batch { label: label.to_owned(), edits }),
    }
}

/// Where the drawings in `keys` are once `edit` ran: a new order moves them, and a copy takes the selection from its own.
/// `None` for an edit that arranges no layers.
pub(crate) fn after(edit: &Edit, keys: &[(usize, usize)]) -> Option<Vec<(usize, usize)>> {
    let edits = match edit {
        Edit::Batch { edits, .. } => edits.as_slice(),
        one => std::slice::from_ref(one),
    };
    let arranges = |e: &Edit| matches!(e, Edit::OrderAnnotations { .. } | Edit::DuplicateAnnotation { .. } | Edit::SetAnnotationLayer { .. });
    if edits.is_empty() || !edits.iter().all(arranges) {
        return None;
    }
    let mut keys = keys.to_vec();
    let mut copies: Vec<(usize, usize)> = Vec::new();
    for edit in edits {
        match edit {
            Edit::OrderAnnotations { page, order } => {
                let mut places = order.clone();
                places.sort_unstable();
                for key in keys.iter_mut().filter(|key| key.0 == *page) {
                    if let Some(place) = order.iter().position(|from| *from == key.1).and_then(|at| places.get(at)) {
                        key.1 = *place;
                    }
                }
            }
            Edit::DuplicateAnnotation { page, index, .. } => {
                copies.iter_mut().filter(|copy| copy.0 == *page && copy.1 > *index).for_each(|copy| copy.1 += 1);
                copies.push((*page, *index + 1));
            }
            _ => {}
        }
    }
    Some(if copies.is_empty() { keys } else { copies })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(index: usize, group: Option<&str>) -> Annotation {
        Annotation { subtype: "Square".into(), index, layer_group: group.map(str::to_owned), ..Default::default() }
    }

    fn info(layers: &[(usize, Option<&str>)]) -> DocInfo {
        DocInfo { annotations: layers.iter().map(|(index, group)| layer(*index, *group)).collect(), ..Default::default() }
    }

    /// The layers after `edits`, the front one first, as (index before the edits, group).
    fn run(info: &DocInfo, edits: &[Edit]) -> Vec<(usize, Option<String>)> {
        let mut list: Vec<Annotation> = info.annotations.clone();
        let mut order: Vec<usize> = (0..list.len()).collect();
        for edit in edits {
            match edit {
                Edit::SetAnnotationLayer { index, change, .. } => {
                    if let Some(group) = &change.group {
                        list[*index].layer_group = (!group.is_empty()).then(|| group.clone());
                    }
                }
                Edit::OrderAnnotations { order: to, .. } => order = to.clone(),
                other => panic!("{other:?}"),
            }
        }
        order.into_iter().rev().map(|i| (i, list[i].layer_group.clone())).collect()
    }

    fn order(layers: &[(usize, Option<String>)]) -> Vec<usize> {
        layers.iter().map(|(index, _)| *index).collect()
    }

    fn row_of(rows: &[Row], key: &LayerKey) -> usize {
        rows.iter().position(|row| row.key == *key).unwrap()
    }

    const THREE: [(usize, Option<&str>); 3] = [(0, None), (1, None), (2, None)];

    #[test]
    fn a_layer_steps_to_the_front_and_back() {
        let info = info(&THREE);
        let pages = pages(&info);
        for (step, want) in [(Step::Front, [0, 2, 1]), (Step::Forward, [2, 0, 1]), (Step::Backward, [2, 1, 0]), (Step::Back, [2, 1, 0])] {
            assert_eq!(order(&run(&info, &pages[0].step(&LayerKey::Layer(0, 0), step))), want, "{step:?}");
        }
    }

    #[test]
    fn a_group_moves_whole_and_its_layers_stay_inside_it() {
        let info = info(&[(0, None), (1, Some("A")), (2, Some("A")), (3, None)]);
        let pages = pages(&info);
        let group = LayerKey::Group(0, "A".into());
        assert_eq!(order(&run(&info, &pages[0].step(&group, Step::Front))), [2, 1, 3, 0]);
        assert_eq!(order(&run(&info, &pages[0].step(&group, Step::Back))), [3, 0, 2, 1]);
        let inside = run(&info, &pages[0].step(&LayerKey::Layer(0, 1), Step::Front));
        assert_eq!(order(&inside), [3, 1, 2, 0], "to the front of its group");
    }

    #[test]
    fn grouping_brings_the_layers_together_and_ungrouping_lets_them_go() {
        let three = info(&THREE);
        let pages = pages(&three);
        let grouped = run(&three, &pages[0].group(&[LayerKey::Layer(0, 0), LayerKey::Layer(0, 2)]));
        assert_eq!(order(&grouped), [2, 0, 1]);
        assert!(grouped[0].1.is_some() && grouped[0].1 == grouped[1].1 && grouped[2].1.is_none(), "{grouped:?}");

        let grouped = info(&[(0, Some("A")), (1, Some("A")), (2, None)]);
        let pages = super::pages(&grouped);
        let alone = run(&grouped, &pages[0].ungroup(&[LayerKey::Layer(0, 0)]));
        assert_eq!(alone, [(2, None), (0, None), (1, Some("A".into()))], "in front of the group it leaves");
        let all = run(&grouped, &pages[0].ungroup(&[LayerKey::Group(0, "A".into())]));
        assert!(all.iter().all(|(_, group)| group.is_none()));
    }

    #[test]
    fn a_drop_lands_where_its_mark_is_and_joins_the_group_there() {
        let info = info(&[(0, None), (1, Some("A")), (2, Some("A")), (3, None)]);
        let pages = pages(&info);
        let rows = rows(&pages, &HashSet::new());
        let (page, group) = (LayerKey::Page(0), LayerKey::Group(0, "A".into()));
        // The front layer, dropped under the last one of the group: its own row is counted out.
        let front = [LayerKey::Layer(0, 3)];
        let to = row_of(&rows, &LayerKey::Layer(0, 1));
        let joined = run(&info, &dropped(&pages, &rows, &front, to, Some(&group)).unwrap());
        assert_eq!(joined, [(2, Some("A".into())), (1, Some("A".into())), (3, Some("A".into())), (0, None)]);
        let past = run(&info, &dropped(&pages, &rows, &front, to, Some(&page)).unwrap());
        assert_eq!(past, [(2, Some("A".into())), (1, Some("A".into())), (3, None), (0, None)]);
        // A group goes whole, and not into itself or another one.
        let moved = run(&info, &dropped(&pages, &rows, std::slice::from_ref(&group), 1, Some(&page)).unwrap());
        assert_eq!(order(&moved), [2, 1, 3, 0]);
        assert!(dropped(&pages, &rows, std::slice::from_ref(&group), 2, Some(&group)).is_none());
    }

    #[test]
    fn a_folded_group_takes_a_drop_past_all_its_layers() {
        let info = info(&[(0, None), (1, Some("A")), (2, Some("A")), (3, None)]);
        let pages = pages(&info);
        let group = LayerKey::Group(0, "A".into());
        let rows = rows(&pages, &HashSet::from([group.clone()]));
        let to = row_of(&rows, &group);
        let past = run(&info, &dropped(&pages, &rows, &[LayerKey::Layer(0, 3)], to, Some(&LayerKey::Page(0))).unwrap());
        assert_eq!(order(&past), [2, 1, 3, 0]);
    }

    #[test]
    fn the_selection_follows_a_new_order_and_goes_to_the_copies() {
        let ordered = Edit::OrderAnnotations { page: 0, order: vec![4, 1, 2] };
        assert_eq!(after(&ordered, &[(0, 4), (0, 1), (0, 3), (1, 4)]), Some(vec![(0, 1), (0, 2), (0, 3), (1, 4)]));
        let info = info(&THREE);
        let copies = one_step("", duplicate(&[&info.annotations[0], &info.annotations[2]])).unwrap();
        let mut now = after(&copies, &[(0, 0), (0, 2)]).unwrap();
        now.sort_unstable();
        assert_eq!(now, [(0, 1), (0, 4)], "the copies, each just in front of its own");
        assert_eq!(after(&Edit::DeleteAnnotation { page: 0, index: 0 }, &[(0, 1)]), None);
    }
}
