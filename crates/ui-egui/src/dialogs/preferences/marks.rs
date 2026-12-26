//! Settings › Highlights and comments: the colours the highlighter offers, and how new marks, lines and shapes look, each
//! beside a sample of it. What is changed here holds at once.

use craft::behavior::IconId;
use craft::ui::buttons::IconButton;
use craft::ui::display::Shade;
use craft::ui::form::SliderField;
use craft::ui::pickers::Select;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2};

use super::*;
use crate::comments::{self, CommentPrefs, CommentTool, MAX_LINE_WIDTH, MAX_MARKS};

/// The tools whose look is set here: all but the ones that leave a plain icon or nothing.
fn looks() -> impl Iterator<Item = CommentTool> {
    comments::GROUPS.into_iter().flatten().copied().filter(|tool| !matches!(tool, CommentTool::Eraser | CommentTool::Attach | CommentTool::Caret))
}

fn ink([r, g, b]: [u8; 3], opacity: f64) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (opacity.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A white slip of paper with words on it, and `mark` drawn on them: under the words for a highlighter, else over them.
fn slip(ui: &mut Ui, size: egui::Vec2, words: &str, over: bool, mark: impl FnOnce(&egui::Painter, Rect)) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::WHITE);
    painter.rect_stroke(rect, 6.0, ui.visuals().widgets.noninteractive.bg_stroke, StrokeKind::Inside);
    let galley = painter.layout_no_wrap(words.to_owned(), FontId::proportional(15.0), Color32::from_gray(25));
    let at = Align2::CENTER_CENTER.anchor_size(rect.center(), galley.size());
    if over {
        painter.galley(at.min, galley, Color32::BLACK);
        mark(&painter, at);
    } else {
        mark(&painter, at);
        painter.galley(at.min, galley, Color32::BLACK);
    }
    response
}

/// How `tool` marks the words at `at`, as its style says.
fn drawn(painter: &egui::Painter, at: Rect, tool: CommentTool, prefs: &CommentPrefs) {
    let style = prefs.style(tool);
    let color = ink(comments::mark_bytes(style.color), style.opacity);
    let stroke = Stroke::new((style.width as f32).clamp(1.0, 18.0), color);
    let shape = at.expand2(vec2(16.0, 9.0));
    let fill = style.fill.map_or(Color32::TRANSPARENT, |fill| ink(comments::mark_bytes(fill), style.fill_opacity.unwrap_or(style.opacity)));
    let wave = |rows: f32, height: f32, y: f32| -> Vec<Pos2> {
        let steps = 60;
        let at_step = |i: i32| pos2(at.left() + at.width() * i as f32 / steps as f32, y + (i as f32 * rows).sin() * height);
        (0..=steps).map(at_step).collect()
    };
    match tool {
        CommentTool::Highlight => _ = painter.rect_filled(at.expand2(vec2(2.0, 1.0)), 0.0, color),
        CommentTool::FreehandHighlight => _ = painter.add(Shape::line(wave(0.12, 1.5, at.center().y), stroke)),
        CommentTool::Underline => _ = painter.hline(at.x_range(), at.bottom(), Stroke::new(1.5, color)),
        CommentTool::StrikeOut | CommentTool::ReplaceText => _ = painter.hline(at.x_range(), at.center().y + 1.0, Stroke::new(1.5, color)),
        CommentTool::Squiggly => _ = painter.add(Shape::line(wave(1.2, 1.6, at.bottom() + 1.0), Stroke::new(1.3, color))),
        CommentTool::Ink => _ = painter.add(Shape::line(wave(0.33, 9.0, at.center().y), stroke)),
        CommentTool::Line | CommentTool::PolyLine => _ = painter.line_segment([shape.left_bottom(), shape.right_top()], stroke),
        CommentTool::Arrow => painter.arrow(shape.left_bottom(), shape.right_top() - shape.left_bottom(), stroke),
        CommentTool::Oval => {
            let around = egui::epaint::EllipseShape { center: shape.center(), radius: shape.size() / 2.0, fill, stroke, angle: 0.0 };
            _ = painter.add(around);
        }
        CommentTool::Note => _ = painter.rect_filled(Rect::from_center_size(shape.left_top() + vec2(4.0, 6.0), vec2(16.0, 14.0)), 3.0, color),
        CommentTool::Cloud => _ = painter.rect(shape, 14.0, fill, stroke, StrokeKind::Middle),
        _ => _ = painter.rect(shape, 0.0, fill, stroke, StrokeKind::Middle),
    }
}

impl Prefs<'_> {
    /// The colours the highlighter offers, each on a slip of paper: a press changes it, the button beside it takes it away.
    pub(super) fn mark_colours(&mut self, ui: &mut Ui) {
        Text::new(tl!("Highlight colours")).role(TypeRole::BodyStrong).show(ui);
        Text::new(tl!("They show over the page while you mark text, and beside the words you select. Press one to change it."))
            .shade(Shade::Muted)
            .show(ui);
        let marks = self.app.comment_prefs.marks.clone();
        let (mut pick, mut gone) = (None, None);
        // Each slip with its button, as many to a row as the page has room for.
        let in_row = ((ui.available_width() / 146.0) as usize).max(1);
        for (row, slips) in marks.chunks(in_row).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 8.0);
                for (nth, mark) in slips.iter().enumerate() {
                    let at = row * in_row + nth;
                    ui.push_id(("mark", at), |ui| {
                        let name = comments::colour_name(*mark);
                        let label = i18n::fmt(tl!("Change the highlight colour {colour}"), &[("colour", &name)]);
                        let paint = |painter: &egui::Painter, at: Rect| _ = painter.rect_filled(at.expand2(vec2(5.0, 2.0)), 0.0, ink(*mark, 1.0));
                        let response = slip(ui, vec2(104.0, 36.0), &name, false, paint).on_hover_text(&label);
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                        if response.has_focus() {
                            ui.painter().rect_stroke(response.rect, 6.0, ui.visuals().selection.stroke, StrokeKind::Outside);
                        }
                        if response.clicked() {
                            pick = Some(at);
                        }
                        let label = i18n::fmt(tl!("Take the highlight colour {colour} away"), &[("colour", &name)]);
                        if IconButton::new(IconId::new("trash-2")).label(label).enabled(marks.len() > 1).show(ui).clicked() {
                            gone = Some(at);
                        }
                    });
                }
            });
        }
        if let Some(at) = gone {
            let mut kept = marks.clone();
            kept.remove(at);
            self.app.comment_prefs.set_marks(kept);
        }
        let add = Button::new(tl!("Add a highlight colour…")).enabled(marks.len() < MAX_MARKS);
        if add.show(ui).clicks > 0 {
            pick = Some(marks.len());
        }
        if let Some(at) = pick {
            let now = marks.get(at).copied().unwrap_or([255, 220, 90]);
            self.pick = Some(ColorRequest::new(format!("{MARK}{at}"), comments::to_srgba(comments::mark_rgb(now))));
        }
    }

    /// The answer of the colour picker for the highlight colour `at`; past the last one it is a new colour.
    pub(super) fn set_mark(&mut self, at: usize, colour: [u8; 3]) {
        let mut marks = self.app.comment_prefs.marks.clone();
        match marks.get_mut(at) {
            Some(mark) => *mark = colour,
            None => marks.push(colour),
        }
        self.app.comment_prefs.set_marks(marks);
    }

    /// How the comments each tool makes look: the tool, its colour, opacity and thickness, and a sample.
    pub(super) fn mark_looks(&mut self, ui: &mut Ui) {
        Text::new(tl!("Look of new marks and shapes")).role(TypeRole::BodyStrong).show(ui);
        let id = egui::Id::unique("myapp.settings.mark-look");
        let mut tool = ui.data(|data| data.get_temp::<CommentTool>(id)).unwrap_or(CommentTool::Highlight);
        let entries: Vec<Entry<CommentTool>> = looks().map(|tool| Entry::new(tool, tl!(tool.label()).to_owned())).collect();
        ui.horizontal(|ui| {
            Text::new(tl!("Tool")).show(ui);
            Select::new(tl!("Tool"), Bind::bound(&mut tool), &entries).id_salt("mark-tool").show(ui);
        });
        ui.data_mut(|data| data.insert_temp(id, tool));
        let prefs = &self.app.comment_prefs.clone();
        let under = matches!(tool, CommentTool::Highlight | CommentTool::FreehandHighlight);
        let width = ui.available_width().min(420.0);
        _ = slip(ui, vec2(width, 74.0), tl!("What the book says"), !under, |painter, at| drawn(painter, at, tool, prefs));
        let style = prefs.style(tool);
        let now = comments::mark_bytes(style.color);
        ui.horizontal_wrapped(|ui| {
            Text::new(tl!("Colour")).show(ui);
            let offered = if tool.markup().is_some() || under { prefs.marks.clone() } else { comments::swatch_bytes() };
            let mut chosen = None;
            for colour in &offered {
                if comments::colour_dot(ui, &comments::colour_name(*colour), *colour, *colour == now) {
                    chosen = Some(*colour);
                }
            }
            if !offered.contains(&now) {
                _ = comments::colour_dot(ui, &comments::colour_name(now), now, true);
            }
            if IconButton::new(IconId::new("palette")).label(tl!("Other colour…")).show(ui).clicked() {
                self.pick = Some(ColorRequest::new(format!("{LOOK}{}", tool.command()), comments::to_srgba(style.color)));
            }
            if let Some(colour) = chosen {
                self.app.comment_prefs.set_color(tool, comments::mark_rgb(colour));
            }
        });
        let mut opacity = (style.opacity * 100.0).round();
        let before = opacity;
        SliderField::new(tl!("Opacity"), Bind::bound(&mut opacity), 10.0..=100.0).id_salt("mark-opacity").step(5.0).unit("%").show(ui);
        if opacity != before {
            self.app.comment_prefs.set_opacity(tool, opacity / 100.0);
            self.app.comment_prefs.set_part_opacity(tool, None, None);
        }
        if tool.has_width() {
            let mut width = style.width;
            let range = tool.min_width()..=MAX_LINE_WIDTH;
            SliderField::new(tl!("Line thickness"), Bind::bound(&mut width), range).id_salt("mark-width").step(0.5).unit("pt").show(ui);
            if width != style.width {
                self.app.comment_prefs.set_width(tool, width);
            }
        }
        // Room for the last slider's track, which stands under its own row.
        ui.add_space(16.0);
    }

    /// Puts the highlight colours and every tool's look back.
    pub(super) fn reset_marks(&mut self) {
        let fresh = CommentPrefs::default();
        let mine = &mut self.app.comment_prefs;
        mine.set_marks(fresh.marks.clone());
        mine.pinned = fresh.pinned;
        for (tool, style) in fresh.styles() {
            mine.set_style(tool, style.clone());
        }
    }
}
