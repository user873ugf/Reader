use craft::ui::buttons::Button;
use craft::ui::contract::overlay::{Dismiss, Outside};
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _, clicked};
use craft::ui::display::Text;
use craft::ui::layout_components::{Row, Stack};
use craft::ui::popover::Popover;
use craft::ui::text::TextField;

use super::bridge::new_comment;
use super::geometry::{drawn_text_box_rect, page_rotation, text_box_rect};
use super::state::{ComposerKind, PageCx};
use super::{CommentPrefs, CommentTool, DocInfo, DocView, Edit, LineEnding, Rect, Shape};

/// The lines of the card's field: it keeps them, so its buttons stay inside the window near the bottom of the page.
const ROWS: usize = 3;

/// What the card did this pass.
#[derive(Default)]
struct Typed {
    /// The text to put on the page.
    text: Option<String>,
    cancelled: bool,
}

/// The floating card a text box's or a callout's words are typed in. Returns the edit to apply.
pub(crate) fn composer(ui: &mut egui::Ui, view: &mut DocView, info: &DocInfo, prefs: &CommentPrefs) -> Option<Edit> {
    let c = view.session.comments.composer.as_ref()?;
    let page = c.page;
    // Scrolled away: keep the draft until the page is back.
    let xf = view.page_xform(page)?;
    let cx = PageCx { page, xf: &xf, info, prefs, allowed: true, hidden: false };
    let mut anchor = cx.to_screen(c.at);
    let viewport = view.viewport_rect();
    let typewriter_edit = matches!(c.kind, ComposerKind::Edit(index) if info.annotations.iter().any(|a|
        a.page == page && a.index == index && a.subtype == "FreeText" && a.intent.as_deref() == Some("FreeTextTypeWriter")
    ));
    let c = view.session.comments.composer.as_mut()?;
    // Its text box scrolled out of the document: keep the draft until it is back, rather than
    // pushing the card into the window over the mode bar and toolbar (#4021). An edited text box
    // that is only partly scrolled away keeps its card, at the nearest point inside the document.
    if !viewport.contains(anchor) {
        if matches!(c.kind, ComposerKind::Edit(index) if edited_in_view(&cx, index, viewport)) {
            anchor = anchor.clamp(viewport.min, viewport.max);
        } else {
            return None;
        }
    }
    let editing = matches!(c.kind, ComposerKind::Edit(_));
    let title = match c.kind {
        ComposerKind::TextBox { .. } => tl!("Text box"),
        ComposerKind::Callout { .. } => tl!("Callout"),
        ComposerKind::Edit(_) => tl!("Edit text"),
    };
    let typed = card(ui, anchor, title, &mut c.text, editing);
    if typed.cancelled {
        view.session.comments.composer = None;
        return None;
    }
    let text = typed.text?;
    // Typewriter text keeps the blank lines at its end.
    let text = if typewriter_edit { text } else { text.trim_end().to_owned() };
    let c = view.session.comments.composer.take()?;
    match c.kind {
        ComposerKind::Edit(index) => {
            info.annotations.iter().any(|a| a.page == page && a.index == index).then_some(Edit::SetAnnotationContents { page, index, text })
        }
        ComposerKind::TextBox { size } => {
            view.session.comments.tool_done = true;
            let rotation = page_rotation(info, page);
            let border = prefs.style(CommentTool::TextBox).width;
            let font_size = prefs.font_size(CommentTool::TextBox).unwrap_or(12.0);
            let rect = match (size, info.pages.get(page)) {
                (Some(size), Some(p)) => drawn_text_box_rect(p, c.at, size, &text, font_size, border),
                _ => text_box_rect(c.at, &text, font_size, rotation),
            };
            Some(new_comment(page, prefs, CommentTool::TextBox, Shape::TextBox { rect, font_size }, text))
        }
        ComposerKind::Callout { point } => {
            view.session.comments.tool_done = true;
            // A callout's leader and box stay in user-space axes (its appearance isn't turned).
            let font_size = prefs.font_size(CommentTool::Callout).unwrap_or(10.0);
            let rect = text_box_rect(c.at, &text, font_size, 0);
            let knee = myapp_engine::callout_knee(rect, point);
            Some(new_comment(page, prefs, CommentTool::Callout, Shape::Callout { rect, knee, point, font_size, ending: LineEnding::OpenArrow }, text))
        }
    }
}

/// The card at `anchor` over `draft`. A new text needs words; an edited one may be left empty.
fn card(ui: &mut egui::Ui, anchor: egui::Pos2, title: &'static str, draft: &mut String, editing: bool) -> Typed {
    let mut typed = Typed::default();
    let mut open = true;
    // A press outside keeps what is typed.
    let popover = Popover::new(title, Bind::bound(&mut open))
        .at_point(anchor)
        .initial_focus(craft::ui::runtime::focus::Initial::Default)
        .overlay(|overlay| overlay.dismiss(Dismiss::new().outside(Outside::Keep)));
    let shown = popover.show(ui, |ui, _| {
        Stack::new().show(ui, |ui, _| {
            Text::new(title).role(craft::theme::TypeRole::BodyStrong).show(ui);
            let hint = tl!("Type text");
            let field = TextField::new(hint, Bind::bound(&mut *draft)).lines(ROWS).max_lines(ROWS).placeholder(hint).submits().default_stop();
            // The caret goes after the words an edit opens with, so typing adds to them.
            let field = if editing { field.keep_caret_on_open() } else { field }.show(ui);
            typed.cancelled |= field.escaped;
            let ready = editing || !draft.trim().is_empty();
            // Cmd/Ctrl+Enter is the button; plain Enter adds a line.
            let mut done = field.submitted && field.submit_mods.cmd;
            Row::new().show(ui, |ui, _| {
                done |= clicked(&Button::new(if editing { tl!("Save") } else { tl!("Add to page") }).enabled(ready).show(ui));
                typed.cancelled |= clicked(&Button::new(tl!("Cancel")).show(ui));
            });
            if done && ready {
                typed.text = Some(draft.clone());
            }
        });
    });
    let closed = !open || shown.output.closed.is_some();
    typed.cancelled = typed.text.is_none() && (typed.cancelled || closed);
    typed
}

/// Whether comment `index` on the composer's page is at least partly inside `viewport`, as drawn.
pub(crate) fn edited_in_view(cx: &PageCx<'_>, index: usize, viewport: Rect) -> bool {
    cx.info.annotations.iter().any(|a| a.page == cx.page && a.index == index && viewport.intersects(cx.screen_rect(a)))
}
