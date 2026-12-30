//! What a Paper template looks like: small pictures of a page in each, for the lists that offer them, and a sample page for
//! when no book is open. The page of the open book in a template is drawn by [`super::paper_editor`].

use std::sync::Arc;

use craft::theme::Variant;
use craft::ui::buttons::Button;
use craft::ui::contract::{Props as _, Show as _};
use egui::{Color32, FontId, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use myapp_engine::Session;
use myapp_engine::paper_text::{Align, PaperText};

use crate::reading::LookOf;

/// The size of a template's picture.
pub(crate) const PICTURE: egui::Vec2 = vec2(92.0, 118.0);

/// The width of a card, for its name under the picture.
const CARD: f32 = PICTURE.x + 44.0;

fn ink([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// The page and text colours of `look`, and its headings' colour.
pub(crate) fn inks((colors, text): &LookOf) -> (Color32, Color32, Color32) {
    let (words, paper) = colors.params.map_or(([0; 3], [255; 3]), |p| (p.text, p.background));
    let heading = text.as_ref().and_then(|t| t.heading.color).unwrap_or(words);
    (ink(paper), ink(words), ink(heading))
}

/// A page in `look`, small: its title, a paragraph and a heading, standing as the template sets them.
pub(crate) fn picture(ui: &Ui, rect: Rect, look: &LookOf, chosen: bool) {
    let (paper, words, heading) = inks(look);
    let usual = PaperText::default();
    let text = look.1.as_ref().unwrap_or(&usual);
    let painter = ui.painter_at(rect.expand(3.0));
    painter.rect_filled(rect, 3.0, paper);
    let page = rect.shrink2(rect.size() * vec2(0.13, 0.1));
    let centred = text.title.align == Align::Center;
    let at = if centred { page.center_top() } else { page.left_top() };
    let anchor = if centred { egui::Align2::CENTER_TOP } else { egui::Align2::LEFT_TOP };
    painter.text(at, anchor, "Aa", FontId::proportional(rect.height() * 0.17), heading);
    let step = page.height() * 0.078 * text.leading / 100.0;
    let (mut y, bottom) = (page.top() + rect.height() * 0.25, page.bottom());
    let (indent, gap) = (page.width() * 0.12 * (text.indent.unwrap_or(150.0) / 150.0).min(1.5), step * text.paragraph / 100.0);
    // The share of the line each one fills; the first of a paragraph starts with its indent.
    for (nth, share) in [1.0, 0.94, 1.0, 0.6, 1.0, 0.97, 0.9, 0.5].into_iter().enumerate() {
        if nth == 4 {
            y += step * 0.6 + gap;
            painter.hline(page.left()..=page.left() + page.width() * 0.45, y, Stroke::new(2.0, heading));
            y += step * 1.3;
        }
        if y > bottom {
            break;
        }
        let share = if text.body.align == Align::Justify && share > 0.8 { 1.0 } else { share };
        let from = page.left() + if nth % 4 == 0 { indent } else { 0.0 };
        painter.hline(from..=page.left() + page.width() * share, y, Stroke::new(1.2, words.gamma_multiply(0.8)));
        y += step;
    }
    let [r, g, b, a] = craft::ui::runtime::env::Env::of(ui).tokens.color.accent.solid.0;
    let edge = if chosen { Stroke::new(2.0, Color32::from_rgba_unmultiplied(r, g, b, a)) } else { ui.visuals().widgets.noninteractive.bg_stroke };
    painter.rect_stroke(rect, 3.0, edge, StrokeKind::Outside);
}

/// The templates as pictures with their names under them; the id of the one pressed.
pub(crate) fn cards(ui: &mut Ui, looks: &[(String, String, LookOf)], chosen: &str) -> Option<String> {
    let mut pressed = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(14.0, 10.0);
        for (id, name, look) in looks {
            ui.allocate_ui(vec2(CARD, PICTURE.y + 34.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(CARD);
                    let (rect, shown) = ui.allocate_exact_size(PICTURE, Sense::click());
                    picture(ui, rect, look, id == chosen);
                    // The button under the picture is the card's control for the keyboard and a screen reader.
                    let button = Button::new(name.clone()).variant(Variant::GHOST).selected(id == chosen).id_salt(("template", id));
                    if button.show(ui).clicks > 0 || shown.clicked() {
                        pressed = Some(id.clone());
                    }
                });
            });
        }
    });
    pressed
}

/// The chip of a template in a menu's row, its letters in its colours.
pub(crate) fn chip(ui: &Ui, center: egui::Pos2, look: &LookOf) {
    let (paper, words, _) = inks(look);
    let rect = Rect::from_center_size(center, vec2(26.0, 17.0));
    ui.painter().rect_filled(rect, 4.0, paper);
    ui.painter().rect_stroke(rect, 4.0, ui.visuals().widgets.noninteractive.bg_stroke, StrokeKind::Inside);
    ui.painter().text(pos2(center.x, center.y), egui::Align2::CENTER_CENTER, "Aa", FontId::proportional(11.0), words);
}

/// A page to show a template on when no book is open.
pub(crate) fn sample() -> Option<Arc<Vec<u8>>> {
    let lines = [
        "The harbour lay still under a slate sky, and no one on the quay had said a word since the",
        "boat came in with its nets empty for the third time. An old man mended rope by the wall.",
        "He had seen worse years, he said, and better ones, and could no longer tell them apart.",
        "What stayed with him were the mornings, when the water was as flat as a table.",
    ];
    let paragraph = lines.join("\n");
    let text = format!("The harbour\n\n{paragraph}\n\n{paragraph}\n\nThe second winter\n\n{paragraph}\n\n{paragraph}");
    Session::new().create_from_text("Sample", &text).ok()
}
