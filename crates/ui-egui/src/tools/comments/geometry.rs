use super::{Annotation, DocInfo, PageInfo};

pub(super) fn is_markup(subtype: &str) -> bool {
    matches!(subtype, "Highlight" | "Underline" | "StrikeOut" | "Squiggly")
}

/// Text markup lies on its text and doesn't move with a drag.
pub(super) fn on_text(a: &Annotation) -> bool {
    is_markup(&a.subtype)
}

/// Rectangles, ovals, text boxes, stamps and drawings (drawn signatures among them). A callout
/// resizes its text box ([`frame`]); one whose box can't be read (no `/RD`) only moves, since its
/// `/Rect` also holds its leader line.
pub(super) fn resizable(a: &Annotation) -> bool {
    matches!(a.subtype.as_str(), "Square" | "Circle" | "FreeText" | "Stamp" | "Ink")
        && (a.intent.as_deref() != Some("FreeTextCallout") || a.text_box.is_some())
}

/// Lines, connected lines, polygons, clouds and callouts: their ends, corners, or a callout's
/// arrow point and knee have handles of their own (measurements keep the points they measured,
/// and a locked comment its shape).
pub(super) fn reshapable(a: &Annotation) -> bool {
    (matches!(a.subtype.as_str(), "Line" | "PolyLine" | "Polygon") || is_callout(a))
        && !a.points.is_empty()
        && !a.locked
        && !a.intent.as_deref().is_some_and(|i| i.ends_with("Dimension"))
}

/// A callout whose text box and leader line MyApp can read.
pub(super) fn is_callout(a: &Annotation) -> bool {
    a.subtype == "FreeText" && a.text_box.is_some()
}

/// The rectangle a comment's selection frame and resize handles go around, in user space: a
/// callout's text box, otherwise where the comment is drawn on a page turned `rotation` degrees.
pub(super) fn frame(a: &Annotation, rotation: u16) -> [f32; 4] {
    a.text_box.unwrap_or_else(|| a.shown_rect(rotation))
}

/// A text box sized to its text (at most 300 pt wide), hanging from its top-left corner.
/// The box for `text` at `size` with its displayed top-left corner at `at`, on a page turned by
/// `rotation` (its `/Rotate`): on a quarter-turned page it is taller than wide in user space.
pub fn text_box_rect(at: [f64; 2], text: &str, size: f64, rotation: i64) -> [f64; 4] {
    sized_text_box_rect(at, text, size, rotation, 40.0)
}

/// [`text_box_rect`] without its 40 pt minimum width: the box of text a circle goes around.
pub fn snug_text_box_rect(at: [f64; 2], text: &str, size: f64, rotation: i64) -> [f64; 4] {
    sized_text_box_rect(at, text, size, rotation, 0.0)
}

fn sized_text_box_rect(at: [f64; 2], text: &str, size: f64, rotation: i64, min_width: f64) -> [f64; 4] {
    use myapp_engine::annot_text::{text_width, wrap};
    let pad = 2.0;
    let longest = text.lines().map(|l| text_width(l, size)).fold(0.0, f64::max);
    let w = (longest + 2.0 * pad + 4.0).clamp(min_width, 300.0);
    let lines = wrap(text, size, w - 2.0 * pad).len().max(1);
    let h = lines as f64 * size * 1.2 + 2.0 * pad + 2.0;
    myapp_engine::text_box_at(rotation, at, w, h).unwrap_or([at[0], at[1] - h, at[0] + w, at[1]])
}

/// The box dragged between user-space points `a` and `b`: its displayed top-left corner (user
/// space) and its displayed width and height. Measured in the page's view space, so the view's
/// own rotation and zoom (View > Rotate View) do not turn or scale it.
pub(super) fn drawn_box(page: &PageInfo, a: [f64; 2], b: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    let (a, b) = (page.user_to_view(a[0] as f32, a[1] as f32), page.user_to_view(b[0] as f32, b[1] as f32));
    let at = page.view_to_user(a[0].min(b[0]), a[1].min(b[1]));
    ([f64::from(at[0]), f64::from(at[1])], [f64::from((a[0] - b[0]).abs()), f64::from((a[1] - b[1]).abs())])
}

/// A text box dragged out `size` (displayed width and height) from its displayed top-left corner
/// `at`, with a border `border` wide: the text wraps to its width inside the border, as its
/// appearance lays it out. When the text needs more lines the box grows down, and moves up to stay
/// on the page; text that cannot fit even so keeps the drawn height and is clipped.
pub fn drawn_text_box_rect(page: &PageInfo, at: [f64; 2], size: [f64; 2], text: &str, font_size: f64, border: f64) -> [f64; 4] {
    use myapp_engine::annot_text::wrap;
    let pad = 2.0 + border.max(0.0);
    let [w, drawn] = size;
    let lines = wrap(text, font_size, (w - 2.0 * pad).max(1.0)).len().max(1);
    let needed = lines as f64 * font_size * 1.2 + 2.0 * pad + 2.0;
    let [vx, vy] = page.user_to_view(at[0] as f32, at[1] as f32).map(f64::from);
    let bottom = f64::from(page.height);
    let (top, h) = if needed <= drawn || needed > bottom { (vy, drawn) } else { (vy.min(bottom - needed).max(0.0), needed) };
    let at = page.view_to_user(vx as f32, top as f32).map(f64::from);
    myapp_engine::text_box_at(i64::from(page.rotation), at, w, h).unwrap_or([at[0], at[1] - h, at[0] + w, at[1]])
}

/// The `/Rotate` of `page` (0 when it is unknown).
pub(crate) fn page_rotation(info: &DocInfo, page: usize) -> i64 {
    info.pages.get(page).map_or(0, |p| i64::from(p.rotation))
}
