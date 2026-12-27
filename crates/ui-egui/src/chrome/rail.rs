//! The icon rails at the window's edges: the buttons of the functions the person keeps on each side
//! ([`Arrangement`](super::functions::Arrangement)), with the page's tools between them.

use craft::ui::contract::ShowContainer as _;
use craft::ui::layout_components::Stack;
use craft::ui::runtime::env::Env;
use egui::{Rect, Ui};

use super::functions::{self, Bar, Face, Function};
use crate::side_panels::PanelId;
use crate::{Mode, MyAppApp};

/// Whether the rail of `bar` has anything to show: buttons, or the page's tools.
pub(super) fn visible(app: &MyAppApp, bar: Bar) -> bool {
    // A document that hides the window's controls keeps the tools on its pages.
    app.active.is_some()
        && !(app.mode == Mode::AllTools && app.all_tools_full)
        && app.columns.is_open(PanelId::Toolbar)
        && app.columns.arrangement.list(bar).iter().any(|function| shows(app, *function))
}

fn shows(app: &MyAppApp, function: Function) -> bool {
    if function == Function::QuickTools {
        let organizing = app.active.and_then(|index| app.views.get(index)).is_some_and(|view| view.organize);
        !app.hotbar_hidden() && !organizing
    } else {
        !app.hidden_interface().window_ui
    }
}

/// Shows the rail of `bar` in the room of `ui`: the buttons before the page's tools from the top, the tools under a line
/// after them, and the buttons after the tools at the foot.
pub(super) fn show(app: &mut MyAppApp, ui: &mut Ui, bar: Bar) {
    let (button, gap, pad) = {
        let tokens = &Env::of(ui).tokens;
        (tokens.size.rail.button, tokens.space.gap.tight, tokens.space.pad.control)
    };
    let rect = ui.max_rect();
    let list: Vec<Function> = app.columns.arrangement.list(bar).iter().copied().filter(|function| shows(app, *function)).collect();
    let tools = list.iter().position(|function| *function == Function::QuickTools);
    let (above, below) = match tools {
        Some(at) => (&list[..at], &list[at + 1..]),
        None => (list.as_slice(), &[][..]),
    };
    let height = |count: usize| if count == 0 { 0.0 } else { count as f32 * (button + gap) - gap + 2.0 * pad };
    let top = Rect::from_min_size(rect.min, egui::vec2(rect.width(), height(above.len())));
    let foot = rect.with_min_y((rect.bottom() - height(below.len())).max(top.bottom()));
    buttons(app, ui, top, above, (button, gap, pad));
    buttons(app, ui, foot, below, (button, gap, pad));
    if tools.is_some() {
        let mut room = Rect::from_min_max(top.left_bottom(), foot.right_top());
        if !above.is_empty() {
            // The theme's divider barely shows on the rail's ground: its quieter ink is the line between the two groups.
            let color = ui.visuals().weak_text_color().gamma_multiply(0.6);
            ui.painter().hline(rect.center().x - button / 2.0..=rect.center().x + button / 2.0, room.top().round(), egui::Stroke::new(1.0, color));
            room.min.y += pad;
        }
        // The tools show through a view of their own, inside their padding: with less room than a button and its padding the
        // mark of the chosen tool would be cut at one side.
        let width = room.width().max(button + 2.0 * pad);
        let room = Rect::from_center_size(room.center(), egui::vec2(width, room.height() - 2.0 * gap));
        Stack::new().show_at(ui, room, |ui, _| crate::hotbar::show_rail(app, ui));
    }
}

/// The buttons of `functions` down the middle of `rect`.
fn buttons(app: &mut MyAppApp, ui: &mut Ui, rect: Rect, functions: &[Function], (button, gap, pad): (f32, f32, f32)) {
    if functions.is_empty() {
        return;
    }
    let room = Rect::from_center_size(rect.center(), egui::vec2(button, rect.height() - 2.0 * pad));
    let layout = egui::Layout::top_down(egui::Align::Center);
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("rail", functions.len(), rect.top() as i32)).max_rect(room).layout(layout));
    ui.spacing_mut().item_spacing.y = gap;
    for function in functions {
        functions::button(app, &mut ui, *function, Face::Icon);
    }
}
