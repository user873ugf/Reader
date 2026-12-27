//! The new side of Splitscreen before anything is open in it: what may be opened there.

use craft::behavior::IconId;
use craft::theme::TypeRole;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Props as _, Show as _};
use craft::ui::display::{Icon, Shade, Text};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Env;
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use crate::MyAppApp;

/// A choice's width at most, and its height.
const CARD: egui::Vec2 = vec2(380.0, 62.0);
const GAP: f32 = 10.0;

#[derive(Clone, Copy)]
enum Choice {
    Again,
    Library,
    File,
}

impl Choice {
    const ALL: [Choice; 3] = [Choice::Again, Choice::Library, Choice::File];

    /// Its icon, its name and what it does.
    fn face(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Choice::Again => ("copy-plus", tl!("Open this book again"), tl!("The same book on both sides, each at its own page.")),
            Choice::Library => ("library", tl!("Choose a book from the Library"), tl!("The book you choose there opens on this side.")),
            Choice::File => ("folder_open", tl!("Open a file from this computer"), tl!("A PDF, a picture or another document.")),
        }
    }
}

fn tone([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The empty side: its choices in the middle, and a button in the corner that goes back to one side.
pub(super) fn show(app: &mut MyAppApp, ui: &mut Ui) {
    let room = ui.max_rect();
    let color = Env::of(ui).tokens.color;
    ui.painter().rect_filled(room, 0.0, tone(color.surface.canvas.0));
    let corner = Rect::from_min_max(pos2(room.right() - 40.0, room.top() + 6.0), pos2(room.right() - 8.0, room.top() + 40.0));
    let mut end = ui.new_child(egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::right_to_left(egui::Align::Min)).id_salt("end"));
    if IconButton::new(IconId::new("close")).label(tl!("Close Splitscreen")).show(&mut end).clicked() {
        app.unsplit();
        return;
    }
    let width = CARD.x.min(room.width() - 32.0).max(120.0);
    let tall = 64.0 + Choice::ALL.len() as f32 * (CARD.y + GAP);
    let top = (room.center().y - tall / 2.0).max(room.top() + 40.0);
    let column = Rect::from_min_max(pos2(room.center().x - width / 2.0, top), pos2(room.center().x + width / 2.0, room.bottom()));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(column).id_salt("choices"));
    let ui = &mut ui;
    ui.spacing_mut().item_spacing.y = GAP;
    ui.vertical_centered(|ui| {
        Text::new(tl!("What do you want on this side?")).role(TypeRole::Title).show(ui);
        Text::new(tl!("The other side stays as it is.")).shade(Shade::Muted).show(ui);
    });
    let mut picked = None;
    for choice in Choice::ALL {
        if card(ui, choice.face(), width) {
            picked = Some(choice);
        }
    }
    match picked {
        Some(Choice::Again) => app.show_again_beside(),
        // The Library takes the window; the book opened from it comes to this side.
        Some(Choice::Library) => {
            app.active = None;
            app.combine_tab.focused = false;
        }
        Some(Choice::File) => app.open_dialog(),
        None => {}
    }
}

/// One choice, a button as wide as the column; whether it was pressed.
fn card(ui: &mut Ui, (icon, label, about): (&'static str, &str, &str), width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, CARD.y), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let color = Env::of(ui).tokens.color;
    let (raised, hover) = (tone(color.surface.raised.0), tone(color.state.hover.0));
    let edge = if response.has_focus() { color.line.focus } else { color.line.border };
    let ground = if response.hovered() || response.has_focus() { hover } else { raised };
    ui.painter().rect(rect, CornerRadius::same(10), ground, Stroke::new(1.0, tone(edge.0)), StrokeKind::Inside);
    let spot = Rect::from_center_size(pos2(rect.left() + 30.0, rect.center().y), vec2(20.0, 20.0));
    let mut place = ui.new_child(egui::UiBuilder::new().max_rect(spot).id_salt(icon));
    Icon::new(IconSpec::svg(IconId::new(icon))).show(&mut place);
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::FontId::new(body.size * 0.88, body.family.clone());
    let room = rect.width() - 74.0;
    let name = ui.painter().layout(label.to_owned(), body, tone(color.text.normal.0), room);
    let help = ui.painter().layout(about.to_owned(), small, tone(color.text.muted.0), room);
    let top = rect.center().y - (name.size().y + 3.0 + help.size().y) / 2.0;
    let below = top + name.size().y + 3.0;
    let ink = tone(color.text.normal.0);
    ui.painter().galley(pos2(rect.left() + 58.0, top), name, ink);
    ui.painter().galley(pos2(rect.left() + 58.0, below), help, ink);
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}
