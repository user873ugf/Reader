//! The colours of the text marks, over the page while a tool that marks text is in hand: a row of dots, one press from any
//! of them, and *Other colour…* for the rest. The colours are the person's own (Settings › Highlights and comments).

use craft::behavior::IconId;
use craft::behavior::overlay::Align;
use craft::ui::buttons::IconButton;
use craft::ui::canvas_controls::TaskBar;
use craft::ui::contract::{Props as _, Show as _};
use craft::ui::runtime::requests::ColorRequest;
use egui::{Rect, Ui};

use crate::QuickTool;
use crate::comments::{CommentPrefs, CommentTool, colour_dot, colour_name, mark_bytes, mark_rgb};

/// What was asked of the bar.
pub(super) enum Asked {
    Colour([u8; 3]),
    /// A colour of the picker's.
    Other(ColorRequest),
}

/// The tool whose marks take the bar's colours.
pub(super) fn marking(tool: QuickTool) -> Option<CommentTool> {
    match tool {
        QuickTool::Comment(tool) if tool.markup().is_some() || matches!(tool, CommentTool::FreehandHighlight | CommentTool::Ink) => Some(tool),
        _ => None,
    }
}

/// The dots of `marks`, the one like `now` ringed; the one pressed.
pub(super) fn dots(ui: &mut Ui, marks: &[[u8; 3]], now: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let mut pressed = None;
    for mark in marks {
        if colour_dot(ui, &colour_name(*mark), *mark, now == Some(*mark)) {
            pressed = Some(*mark);
        }
    }
    pressed
}

/// The bar for `tool` at the top of `area`.
pub(super) fn show(ui: &mut Ui, area: Rect, tool: CommentTool, prefs: &CommentPrefs) -> Option<Asked> {
    let now = mark_bytes(prefs.style(tool).color);
    let mut asked = None;
    ui.push_id("mark-colours", |ui| {
        TaskBar::at_edge(tl!("Colour of the marks"), Align::Center).compact(true).show(ui, area.shrink2(egui::vec2(6.0, 12.0)), |ui, _| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if let Some(mark) = dots(ui, &prefs.marks, Some(now)) {
                asked = Some(Asked::Colour(mark));
            }
            // A colour that is not one of the dots shows too, so the one in use is always in sight.
            if !prefs.marks.contains(&now) {
                _ = colour_dot(ui, &colour_name(now), now, true);
            }
            if IconButton::new(IconId::new("palette")).label(tl!("Other colour…")).show(ui).clicked() {
                let color = crate::comments::to_srgba(mark_rgb(now));
                asked = Some(Asked::Other(ColorRequest::new("mark.colour", color)));
            }
        });
    });
    asked
}
