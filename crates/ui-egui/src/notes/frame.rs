//! Where a block of a note stands across the page, and how large it is. The note stays Markdown other apps read: words keep
//! the alignment of their lines, a table that of its columns, a picture its width after its name as Obsidian writes it, a
//! block of code both after its language, and the others both in a comment behind them, which shows nowhere.

use std::collections::BTreeSet;
use std::ops::Range;

use super::blocks::{self, Embed, Kind, Part};
use super::markdown;
use super::style::NoteAlign;

/// The least a block can be made, points at 100%.
pub const SMALLEST: [f32; 2] = [60.0, 40.0];
/// The most, which no page is wide or tall enough for.
const LARGEST: f32 = 4000.0;
/// How much of the page a block that fills it gets when it is moved to the middle or to the right.
const APART: f32 = 0.6;

/// Where a block stands and how large it is, points at 100%; what it has none of its own is `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub align: Option<NoteAlign>,
    pub width: Option<f32>,
    pub height: Option<f32>,
}

/// Where a block keeps its frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Home {
    /// Its lines, each with a tag around its words.
    Lines,
    /// The row under a table's first.
    Rule,
    /// After the language of a block of code.
    Fence,
    /// In a comment behind it; its width, for `named`, after the picture's name.
    Comment { named: bool },
}

fn home(source: &str, kind: &Kind) -> Option<Home> {
    Some(match kind {
        Kind::Divider | Kind::PageBreak | Kind::Properties => return None,
        Kind::Table => Home::Rule,
        Kind::Code { .. } => Home::Fence,
        Kind::Embed(_) => Home::Comment { named: source.trim_start().starts_with("![") },
        Kind::Formula | Kind::Html => Home::Comment { named: false },
        _ => Home::Lines,
    })
}

/// Which sides of a block can be dragged: its width, and its height by itself.
pub fn sides(kind: &Kind) -> (bool, bool) {
    match kind {
        Kind::Code { .. } | Kind::Html | Kind::Embed(Embed::Web(_)) => (true, true),
        Kind::Embed(_) => (true, false),
        _ => (false, false),
    }
}

/// Whether a block of `kind` is as wide as the page until it is given a width.
fn fills(kind: &Kind) -> bool {
    matches!(kind, Kind::Code { .. } | Kind::Html | Kind::Embed(_)) && !matches!(kind, Kind::Embed(Embed::Picture(_)))
}

/// The alignments a block of `kind` can have.
pub fn alignments(kind: &Kind) -> &'static [NoteAlign] {
    match kind {
        Kind::Divider | Kind::PageBreak | Kind::Properties => &[],
        Kind::Table | Kind::Code { .. } | Kind::Embed(_) | Kind::Formula | Kind::Html => &[NoteAlign::Left, NoteAlign::Center, NoteAlign::Right],
        _ => &[NoteAlign::Left, NoteAlign::Center, NoteAlign::Right, NoteAlign::Justify],
    }
}

fn name_of(align: NoteAlign) -> &'static str {
    match align {
        NoteAlign::Left => "left",
        NoteAlign::Center => "center",
        NoteAlign::Right => "right",
        NoteAlign::Justify => "justify",
    }
}

/// The alignment called `name`.
pub fn named(name: &str) -> Option<NoteAlign> {
    [NoteAlign::Left, NoteAlign::Center, NoteAlign::Right, NoteAlign::Justify].into_iter().find(|a| name_of(*a) == name)
}

fn length(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|n| n.is_finite() && *n >= 1.0 && *n <= LARGEST)
}

/// `480x300`, `480` or `x300`.
fn size(text: &str) -> Option<Sides> {
    let (width, height) = text.split_once('x').unwrap_or((text, ""));
    let one = |t: &str| if t.trim().is_empty() { Some(None) } else { length(t).map(Some) };
    let size = [one(width)?, one(height)?];
    (size != [None; 2]).then_some(size)
}

fn size_text(width: Option<f32>, height: Option<f32>) -> Option<String> {
    let one = |n: Option<f32>| n.map(|n| format!("{:.0}", n.round())).unwrap_or_default();
    match (width, height) {
        (None, None) => None,
        (_, None) => Some(one(width)),
        _ => Some(format!("{}x{}", one(width), one(height))),
    }
}

/// The comment with a frame at the end of `line`: where it is, and what it says.
pub fn comment(line: &str) -> Option<(Range<usize>, Frame)> {
    let end = line.trim_end().len();
    let from = line[..end].rfind("<!--")?;
    let inner = line[from + 4..end].strip_suffix("-->")?;
    let mut frame = Frame::default();
    let mut any = false;
    for word in inner.split_whitespace() {
        any = true;
        match word.split_once(':')? {
            ("align", align) => frame.align = Some(named(align)?),
            ("size", text) => [frame.width, frame.height] = size(text)?,
            _ => return None,
        }
    }
    any.then_some((from..end, frame))
}

/// `line` without the comment that has its frame.
pub fn bare(line: &str) -> &str {
    comment(line).map_or(line, |(at, _)| line[..at.start].trim_end())
}

/// A width and a height, for a block that has them.
type Sides = [Option<f32>; 2];

/// The bytes after the name of the picture or video `line`, whose size is there: where they are, and the size.
fn picture_size(line: &str) -> Option<(Range<usize>, Option<Sides>)> {
    let lead = line.len() - line.trim_start().len();
    let rest = &line[lead..];
    let end = if let Some(inner) = rest.strip_prefix("![[") { lead + 3 + inner.find("]]")? } else { lead + 2 + markdown::link_at(rest)?.0 };
    let open = lead + if rest.starts_with("![[") { 3 } else { 2 };
    // Only the last part is a size: the name may have bars of its own.
    if let Some(bar) = line[open..end].rfind('|').map(|b| open + b)
        && let Some(size) = size(&line[bar + 1..end])
    {
        return Some((bar..end, Some(size)));
    }
    Some((end..end, None))
}

/// What the block `source` of `kind` says of where it stands and how large it is.
pub fn of(source: &str, kind: &Kind) -> Frame {
    let first = source.split('\n').next().unwrap_or_default();
    match home(source, kind) {
        None => Frame::default(),
        Some(Home::Lines) => {
            let mut aligns = source.split('\n').filter(|l| !l.trim().is_empty()).map(|l| markdown::aligned(l).map(|a| a.align));
            let align = aligns.next().flatten().filter(|first| aligns.all(|a| a == Some(*first)));
            Frame { align, ..Frame::default() }
        }
        Some(Home::Rule) => Frame { align: rule_align(source), ..Frame::default() },
        Some(Home::Fence) => {
            let mut frame = Frame::default();
            for (key, value) in first.split_whitespace().filter_map(|word| word.split_once('=')) {
                match key {
                    "align" => frame.align = named(value),
                    "size" => [frame.width, frame.height] = size(value).unwrap_or_default(),
                    _ => {}
                }
            }
            frame
        }
        Some(Home::Comment { named }) => {
            let mut frame = comment(source.split('\n').next_back().unwrap_or_default()).map(|(_, f)| f).unwrap_or_default();
            if named && let Some((_, Some([width, height]))) = picture_size(first) {
                (frame.width, frame.height) = (width, height);
            }
            frame
        }
    }
}

fn rule_align(source: &str) -> Option<NoteAlign> {
    let table = blocks::Table::read(source);
    let mut all = table.rule.iter().map(|cell| cell_align(cell));
    let first = all.next()??;
    all.all(|a| a == Some(first)).then_some(first)
}

/// The alignment `:---:` gives a column.
pub fn cell_align(rule: &str) -> Option<NoteAlign> {
    match (rule.starts_with(':'), rule.ends_with(':')) {
        (true, true) => Some(NoteAlign::Center),
        (false, true) => Some(NoteAlign::Right),
        (true, false) => Some(NoteAlign::Left),
        _ => None,
    }
}

/// The block `source` of `kind` with `frame`; `None` for one that takes none.
pub fn with(source: &str, kind: &Kind, frame: &Frame) -> Option<String> {
    let mut lines: Vec<String> = source.split('\n').map(str::to_owned).collect();
    let align = frame.align.map(name_of);
    match home(source, kind)? {
        Home::Lines => {
            return Some(markdown::align(source, 0, source.chars().count(), frame.align).text);
        }
        Home::Rule => {
            let mut table = blocks::Table::read(source);
            if table.rule.is_empty() {
                return None;
            }
            table.rule.resize(table.columns(), "---".to_owned());
            for cell in &mut table.rule {
                *cell = match frame.align {
                    None | Some(NoteAlign::Justify) => "---",
                    Some(NoteAlign::Left) => ":---",
                    Some(NoteAlign::Center) => ":---:",
                    Some(NoteAlign::Right) => "---:",
                }
                .to_owned();
            }
            return Some(table.write());
        }
        Home::Fence => {
            let first = lines.first_mut()?;
            let kept = first.split_whitespace().filter(|w| !(w.starts_with("align=") || w.starts_with("size="))).collect::<Vec<_>>().join(" ");
            let more = [align.map(|a| format!("align={a}")), size_text(frame.width, frame.height).map(|s| format!("size={s}"))];
            *first = std::iter::once(kept).chain(more.into_iter().flatten()).collect::<Vec<_>>().join(" ");
        }
        Home::Comment { named } => {
            let size = size_text(frame.width, frame.height);
            let last = lines.last_mut()?;
            *last = bare(last).to_owned();
            let mut said = align.map(|a| format!("align:{a}")).into_iter().collect::<Vec<_>>();
            if named {
                let first = lines.first_mut()?;
                let (at, _) = picture_size(first)?;
                first.replace_range(at, &size.map(|s| format!("|{s}")).unwrap_or_default());
            } else {
                said.extend(size.map(|s| format!("size:{s}")));
            }
            if !said.is_empty() {
                lines.last_mut()?.push_str(&format!(" <!-- {} -->", said.join(" ")));
            }
        }
    }
    Some(lines.join("\n"))
}

/// `text` with `change` made to the frames of the blocks `picked`; `None` when nothing changes.
fn changed(text: &str, picked: &BTreeSet<usize>, change: impl Fn(&Part, &mut Frame)) -> Option<String> {
    let parts = blocks::parts(text);
    let mut out = text.to_owned();
    for part in picked.iter().rev().filter_map(|n| parts.get(*n)) {
        let source = &text[part.range.clone()];
        let mut frame = of(source, &part.kind);
        change(part, &mut frame);
        if let Some(new) = with(source, &part.kind, &frame) {
            out.replace_range(part.range.clone(), &new);
        }
    }
    (out != text).then_some(out)
}

/// The blocks `picked` of `text` aligned `to`, on a page `width` points wide at 100%.
pub fn align(text: &str, picked: &BTreeSet<usize>, to: NoteAlign, width: f32) -> Option<String> {
    changed(text, picked, |part, frame| {
        // The empty lines between others stay as they are.
        if alignments(&part.kind).contains(&to) && (part.kind != Kind::Blank || picked.len() == 1) {
            frame.align = Some(to);
            // One as wide as the page stands nowhere but where it is.
            if to != NoteAlign::Left && fills(&part.kind) && frame.width.is_none_or(|w| w >= width - 1.0) {
                frame.width = Some((width * APART).max(SMALLEST[0]));
            }
        }
    })
}

/// The blocks `picked` of `text` given a size, points at 100%; `None` for their own.
pub fn resize(text: &str, picked: &BTreeSet<usize>, width: Option<f32>, height: Option<f32>) -> Option<String> {
    changed(text, picked, |part, frame| {
        let (wide, tall) = sides(&part.kind);
        if wide {
            frame.width = width.map(|w| w.clamp(SMALLEST[0], LARGEST));
            frame.height = height.filter(|_| tall).map(|h| h.clamp(SMALLEST[1], LARGEST));
        }
    })
}

/// The alignment the blocks `picked` all have of their own.
pub fn shared(text: &str, picked: &BTreeSet<usize>) -> Option<NoteAlign> {
    let parts = blocks::parts(text);
    let words = |p: &&Part| p.kind != Kind::Blank || picked.len() == 1;
    let mut all = picked.iter().filter_map(|n| parts.get(*n)).filter(words).map(|p| of(&text[p.range.clone()], &p.kind).align);
    let first = all.next()??;
    all.all(|a| a == Some(first)).then_some(first)
}

/// How far in something `width` wide stands on a page `room` wide.
pub fn inset(align: Option<NoteAlign>, width: f32, room: f32) -> f32 {
    let free = (room - width).max(0.0);
    match align {
        Some(NoteAlign::Center) => free * 0.5,
        Some(NoteAlign::Right) => free,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(source: &str) -> Kind {
        let parts = blocks::parts(source);
        assert_eq!(parts.len(), 1, "{source} is one block");
        parts[0].kind.clone()
    }

    /// Every kind of block keeps the alignment and the size it is given, is still the same block, and is as it was once
    /// they are taken off.
    #[test]
    fn every_block_keeps_its_place_and_its_size() {
        for source in [
            "Some words",
            "# A heading",
            "- An item",
            "- [x] Done",
            "> A quote\n> of two lines",
            "> [!note] A box\n> with words",
            "| a | b |\n| --- | --- |\n| 1 | 2 |",
            "```rust\nfn main() {}\n```",
            "```\nplain\n```",
            "```html live\n<p>hi</p>\n```",
            "![A name](files/a.png)",
            "![[a.png]]",
            "![[film.mp4]]",
            "![](https://youtu.be/abcdefghijk)",
            "<iframe src=\"https://example.org\"></iframe>",
            "<div>\n<p>hi</p>\n</div>",
            "$$\nx^2\n$$",
            "$$x^2$$",
        ] {
            let kind = one(source);
            let (wide, tall) = sides(&kind);
            for align in alignments(&kind) {
                let frame = Frame { align: Some(*align), width: wide.then_some(320.0), height: (wide && tall).then_some(200.0) };
                let new = with(source, &kind, &frame).unwrap();
                assert_eq!(of(&new, &one(&new)), frame, "{new}");
                assert_eq!(one(&new), kind, "{new} is still what it was");
                let back = with(&new, &kind, &Frame::default()).unwrap();
                assert_eq!(back, source, "from {new}");
            }
        }
    }

    /// A block as wide as the page is made narrower to stand in its middle; words are not, and a line between sections
    /// stays as it is.
    #[test]
    fn a_wide_block_leaves_room_to_be_moved() {
        let text = "Words\n---\n```\ncode\n```\n![a](b.png)";
        let all: BTreeSet<usize> = (0..4).collect();
        let new = align(text, &all, NoteAlign::Center, 500.0).unwrap();
        let parts = blocks::parts(&new);
        assert_eq!(parts.len(), 4);
        let frame = |n: usize| of(&new[parts[n].range.clone()], &parts[n].kind);
        assert_eq!([0, 2, 3].map(|n| frame(n).align), [Some(NoteAlign::Center); 3]);
        assert!(frame(2).width.is_some_and(|w| w < 500.0) && frame(3).width.is_none());
        assert_eq!(&new[parts[1].range.clone()], "---");
        assert_eq!(shared(&new, &BTreeSet::from([0, 2, 3])), Some(NoteAlign::Center));
    }

    #[test]
    fn a_comment_of_the_persons_own_is_no_frame() {
        assert_eq!(comment("![a](b.png) <!-- todo: ask -->"), None);
        assert_eq!(comment("![a](b.png) <!-- align:centre -->"), None);
        assert_eq!(size("axb"), None);
        assert_eq!(size("999999"), None);
    }
}
