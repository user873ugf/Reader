//! The toolbar editor: what stands on the toolbar and in what order, beside every tool of the app filed under what it is
//! for. The gear at the toolbar's foot opens it as a window, and Settings › Columns and toolbar has the same page. A change
//! shows on the toolbar at once.

use craft::behavior::IconId;
use craft::theme::{ControlSize, TypeRole, Variant};
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::Dialog;
use craft::ui::display::{Elide, Icon, Shade, Text};
use craft::ui::primitives::IconSpec;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::text::TextField;
use egui::{Rect, Sense, Ui, vec2};
use myapp_engine::commands::{COMMANDS, command};

use super::studio::{self, Section};
use crate::MyAppApp;
use crate::hotbar::{self, ToolButton};
use crate::i18n;

/// The width from which the two lists stand side by side.
const SIDE_BY_SIDE: f32 = 620.0;
const ROW: f32 = 28.0;

/// What a tool is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    Select,
    Marks,
    Draw,
    Notes,
    View,
    Edit,
    Pages,
    Sign,
    Forms,
    Protect,
    Scans,
    Measure,
    Files,
    Print,
    Access,
    Window,
}

impl Family {
    pub(crate) const ALL: [Family; 16] = [
        Self::Select,
        Self::Marks,
        Self::Draw,
        Self::Notes,
        Self::View,
        Self::Edit,
        Self::Pages,
        Self::Sign,
        Self::Forms,
        Self::Protect,
        Self::Scans,
        Self::Measure,
        Self::Files,
        Self::Print,
        Self::Access,
        Self::Window,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Select => tl!("Select and find"),
            Self::Marks => tl!("Highlight and mark"),
            Self::Draw => tl!("Draw and shapes"),
            Self::Notes => tl!("Notes and citations"),
            Self::View => tl!("View and navigation"),
            Self::Edit => tl!("Edit the document"),
            Self::Pages => tl!("Pages and bookmarks"),
            Self::Sign => tl!("Fill and sign"),
            Self::Forms => tl!("Forms"),
            Self::Protect => tl!("Redact and protect"),
            Self::Scans => tl!("Scans and text recognition"),
            Self::Measure => tl!("Measure"),
            Self::Files => tl!("Files and export"),
            Self::Print => tl!("Print production"),
            Self::Access => tl!("Accessibility"),
            Self::Window => tl!("Window and help"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Select => "text-select",
            Self::Marks => "highlighter",
            Self::Draw => "pen-line",
            Self::Notes => "notebook-pen",
            Self::View => "book-open",
            Self::Edit => "file-pen-line",
            Self::Pages => "files",
            Self::Sign => "signature",
            Self::Forms => "text-cursor-input",
            Self::Protect => "shield-check",
            Self::Scans => "scan-text",
            Self::Measure => "move-horizontal",
            Self::Files => "file-output",
            Self::Print => "printer",
            Self::Access => "accessibility",
            Self::Window => "settings-2",
        }
    }

    /// The family of the command `id`, by what it does rather than by the menu that lists it.
    pub(crate) fn of(id: &str) -> Family {
        match id {
            "view.select_tool" | "view.hand_tool" | "view.marquee_zoom" => Self::Select,
            "actions.optimize_scans" => Self::Scans,
            "edit.undo"
            | "edit.redo"
            | "edit.copy"
            | "edit.find"
            | "edit.advanced_search"
            | "edit.replace"
            | "edit.snapshot"
            | "edit.column_select"
            | "view.focus_page_input" => Self::Select,
            "comment.ink" | "comment.line" | "comment.arrow" | "comment.square" | "comment.circle" | "comment.polygon" | "comment.polyline"
            | "comment.cloud" | "comment.eraser" => Self::Draw,
            "comment.flatten" => Self::Files,
            "view.theme"
            | "view.theme.system"
            | "view.theme.light"
            | "view.theme.dark"
            | "view.palette"
            | "view.next_tab"
            | "view.previous_tab"
            | "view.side_panel"
            | "view.tools_pane"
            | "view.toggle_interface"
            | "app.preferences" => Self::Window,
            _ => match id.split('.').next().unwrap_or(id) {
                "comment" => Self::Marks,
                "notes" => Self::Notes,
                "view" => Self::View,
                "edit" => Self::Edit,
                "page" | "bookmark" => Self::Pages,
                "sign" => Self::Sign,
                "form" => Self::Forms,
                "redact" | "protect" => Self::Protect,
                "ocr" => Self::Scans,
                "measure" => Self::Measure,
                "prepress" | "standards" => Self::Print,
                "a11y" => Self::Access,
                "tools" | "help" => Self::Window,
                _ => Self::Files,
            },
        }
    }
}

/// What the page keeps between passes.
#[derive(Clone)]
struct Kept {
    search: String,
    family: Family,
}

impl Kept {
    fn id() -> egui::Id {
        egui::Id::unique("myapp.toolbar-editor")
    }

    fn load(ui: &Ui) -> Self {
        ui.data(|data| data.get_temp(Self::id())).unwrap_or(Kept { search: String::new(), family: Family::Marks })
    }

    fn save(self, ui: &Ui) {
        ui.data_mut(|data| data.insert_temp(Self::id(), self));
    }
}

/// The app and what the window keeps, lent to its columns in turn.
struct Window<'a> {
    app: &'a mut MyAppApp,
    kept: Kept,
}

/// The name of the command `id` in the interface's language.
fn name_of(id: &str) -> String {
    command(id).map_or_else(|| id.to_owned(), |spec| i18n::menu_label(spec.id, spec.label))
}

/// A row's icon, on the ground the toolbar's buttons have.
fn picture(ui: &mut Ui, id: &str) {
    let icon = command(id).map_or("ellipsis-vertical", |spec| spec.icon);
    ui.allocate_ui_with_layout(vec2(ROW, ROW), egui::Layout::centered_and_justified(egui::Direction::LeftToRight), |ui| {
        ui.painter().rect_filled(ui.max_rect().shrink(1.0), 5.0, ui.visuals().widgets.inactive.weak_bg_fill);
        Icon::new(IconSpec::svg(IconId::new(icon))).show(ui);
    });
}

/// A small button called `label` with `{name}` in it.
fn small(ui: &mut Ui, icon: &'static str, label: &str, name: &str, on: bool) -> bool {
    let label = i18n::fmt(label, &[("name", name)]);
    IconButton::new(IconId::new(icon)).label(label).enabled(on).show(ui).clicked()
}

impl MyAppApp {
    /// Opens the window that arranges the toolbar.
    pub(crate) fn open_toolbar_editor(&mut self) {
        self.toolbar_editor = true;
    }

    /// Shows the toolbar editor for this pass while it is open.
    pub(crate) fn show_toolbar_editor(&mut self, ui: &mut Ui) {
        if self.toolbar_editor && self.hotbar_hidden() {
            // The toolbar it arranges is out of sight, in full screen say.
            self.toolbar_editor = false;
        }
        if !self.toolbar_editor {
            return;
        }
        let mut open = true;
        let ctx = ui.ctx().clone();
        let shown = Dialog::new(tl!("Edit toolbar"))
            .resizable(true)
            .overlay(|overlay| studio::sized(overlay, &ctx, studio::WINDOW).body_scroll(false))
            .opened(Bind::bound(&mut open))
            .buttons(vec![FooterButton::new(tl!("Done"), DialogRole::Accept)])
            .show(ui, |ui, _| self.toolbar_window(ui));
        if shown.output.closed.is_some() || !open {
            self.toolbar_editor = false;
            self.save_settings();
        }
    }

    /// The window's three columns: what tools are for, the tools of the kind chosen, and the toolbar as it is.
    fn toolbar_window(&mut self, ui: &mut Ui) {
        let about = tl!("Add the tools you want at hand. The list beside this one is your toolbar, in its order.");
        let sections = Family::ALL.map(|id| Section { id, label: id.label(), icon: id.icon(), about });
        let mut window = Window { kept: Kept::load(ui), app: self };
        let before = window.kept.family;
        let options = |ui: &mut Ui, w: &mut Window<'_>| {
            if w.kept.family != before {
                w.kept.search.clear();
            }
            w.app.tools_of(ui, &mut w.kept);
        };
        let preview = |ui: &mut Ui, w: &mut Window<'_>| {
            ui.horizontal(|ui| {
                Text::new(tl!("On the toolbar")).role(TypeRole::Title).show(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let reset = Button::new(tl!("Put the usual toolbar back")).size(ControlSize::Sm).variant(Variant::GHOST);
                    if reset.enabled(!w.app.hotbar.is_usual()).show(ui).clicks > 0 {
                        w.app.hotbar.reset();
                    }
                });
            });
            Text::new(tl!("Drag a button by its handle, or use the arrows. Changes show on the toolbar at once.")).shade(Shade::Muted).show(ui);
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("on-the-toolbar").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                w.app.toolbar_rows(ui);
            });
        };
        studio::columns(ui, ("toolbar", tl!("What tools are for")), &sections, &mut window, |w| &mut w.kept.family, (options, preview));
        window.kept.save(ui);
    }

    /// The page that arranges the toolbar.
    pub(crate) fn toolbar_page(&mut self, ui: &mut Ui) {
        Text::new(tl!(
            "Choose the tools on the toolbar and their order. Drag a button by its handle, or use the arrows. Changes show on the toolbar at once."
        ))
        .shade(Shade::Muted)
        .show(ui);
        let reset = Button::new(tl!("Put the usual toolbar back")).enabled(!self.hotbar.is_usual());
        if reset.show(ui).clicks > 0 {
            self.hotbar.reset();
        }
        ui.add_space(8.0);
        let room = ui.available_width();
        if room < SIDE_BY_SIDE {
            self.on_the_toolbar(ui);
            ui.add_space(14.0);
            self.all_tools_list(ui);
            return;
        }
        let half = (room - 24.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            let list = |ui: &mut Ui, show: &mut dyn FnMut(&mut Ui)| {
                ui.allocate_ui_with_layout(vec2(half, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(half);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    show(ui);
                });
            };
            list(ui, &mut |ui| self.on_the_toolbar(ui));
            list(ui, &mut |ui| self.all_tools_list(ui));
        });
    }

    /// The toolbar's buttons in order, each with what moves it, draws a line after it and takes its tools off.
    fn on_the_toolbar(&mut self, ui: &mut Ui) {
        Text::new(tl!("On the toolbar")).role(TypeRole::Heading).show(ui);
        self.toolbar_rows(ui);
    }

    fn toolbar_rows(&mut self, ui: &mut Ui) {
        let listed = hotbar::buttons(&self.hotbar);
        if listed.is_empty() {
            Text::new(tl!("The toolbar is empty. Add tools from the list.")).show(ui);
        }
        let mut rows: Vec<Rect> = Vec::new();
        let mut held: Option<usize> = None;
        for (at, button) in listed.iter().enumerate() {
            let row = ui.push_id(("toolbar-button", &button.key), |ui| {
                let dragged = self.toolbar_row(ui, button, at, listed.len());
                if dragged {
                    held = Some(at);
                }
            });
            rows.push(row.response.rect);
        }
        // A button held by its handle takes the place of the one under the pointer.
        if let (Some(from), Some(pointer)) = (held, ui.input(|i| i.pointer.interact_pos()))
            && let Some(over) = rows.iter().position(|row| row.y_range().contains(pointer.y))
            && over != from
            && let (Some(button), Some(row), Some(own)) = (listed.get(from), rows.get(over), rows.get(from))
        {
            // Past the far half of a taller neighbour, so the two don't trade places back and forth.
            let past = if over > from { pointer.y > row.bottom() - own.height() } else { pointer.y < row.top() + own.height() };
            if past {
                self.hotbar.move_to(&button.key, over);
            }
        }
    }

    /// One button of the toolbar; whether its handle is held.
    fn toolbar_row(&mut self, ui: &mut Ui, button: &ToolButton, at: usize, count: usize) -> bool {
        let mut dragged = false;
        let first = button.tools.first().copied().unwrap_or_default();
        let grouped = button.tools.len() > 1;
        let name = if grouped {
            i18n::fmt(tl!("{name} and {count} more"), &[("name", &name_of(first)), ("count", &(button.tools.len() - 1).to_string())])
        } else {
            name_of(first)
        };
        ui.horizontal(|ui| {
            let (rect, handle) = ui.allocate_exact_size(vec2(14.0, ROW), Sense::drag());
            let handle = handle.on_hover_cursor(egui::CursorIcon::Grab);
            let ink = if handle.hovered() || handle.dragged() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
            for (x, y) in [(-2.5, -5.0), (2.5, -5.0), (-2.5, 0.0), (2.5, 0.0), (-2.5, 5.0), (2.5, 5.0)] {
                ui.painter().circle_filled(rect.center() + vec2(x, y), 1.3, ink);
            }
            dragged = handle.dragged();
            picture(ui, first);
            let buttons = 4.0 * (ROW + 4.0);
            ui.allocate_ui_with_layout(
                vec2((ui.available_width() - buttons).max(60.0), ROW),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(ui.available_width());
                    Text::new(name.clone()).elide(Elide::End).show(ui);
                },
            );
            if small(ui, "chevrons-up", tl!("Move {name} earlier"), &name, at > 0) {
                self.hotbar.move_to(&button.key, at.saturating_sub(1));
            }
            if small(ui, "chevrons-down", tl!("Move {name} later"), &name, at + 1 < count) {
                self.hotbar.move_to(&button.key, at + 1);
            }
            let line = i18n::fmt(tl!("Line after {name}"), &[("name", &name)]);
            if IconButton::new(IconId::new("rows-3")).label(line).selected(button.line).show(ui).clicked() {
                self.hotbar.set_line(&button.key, !button.line);
            }
            if !grouped && small(ui, "trash-2", tl!("Take {name} off the toolbar"), &name, true) {
                self.hotbar.remove(&button.key, first);
            }
        });
        // The tools that share the button, each to be taken off it or given a button of its own.
        for tool in button.tools.iter().filter(|_| grouped) {
            let name = name_of(tool);
            ui.push_id(tool, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(52.0);
                    picture(ui, tool);
                    let buttons = 2.0 * (ROW + 4.0);
                    let room = vec2((ui.available_width() - buttons).max(60.0), ROW);
                    ui.allocate_ui_with_layout(room, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_width(ui.available_width());
                        Text::new(name.clone()).shade(Shade::Muted).elide(Elide::End).show(ui);
                    });
                    let alone = self.hotbar.tools.iter().any(|id| id == tool);
                    if small(ui, "copy-plus", tl!("Give {name} a button of its own"), &name, !alone) {
                        self.hotbar.add_alone(tool);
                    }
                    if small(ui, "trash-2", tl!("Take {name} off the toolbar"), &name, true) {
                        self.hotbar.remove(&button.key, tool);
                    }
                });
            });
        }
        if button.line {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
            ui.painter().hline(rect.x_range(), rect.center().y, ui.visuals().widgets.noninteractive.bg_stroke);
        }
        dragged
    }

    /// Every tool, one family at a time, or the ones the search names.
    fn all_tools_list(&mut self, ui: &mut Ui) {
        let mut kept = Kept::load(ui);
        Text::new(tl!("All tools")).role(TypeRole::Heading).show(ui);
        if kept.search.trim().is_empty() {
            studio::chips(ui, tl!("What tools are for"), &mut kept.family, &Family::ALL.map(|family| (family, family.label())));
        }
        self.tools_of(ui, &mut kept);
        kept.save(ui);
    }

    /// The search, and the tools of the family chosen or the ones the search names in any.
    fn tools_of(&mut self, ui: &mut Ui, kept: &mut Kept) {
        TextField::search(tl!("Search the tools"), Bind::bound(&mut kept.search)).placeholder(tl!("Search the tools")).show(ui);
        let wanted = kept.search.trim().to_lowercase();
        ui.add_space(4.0);
        let family = kept.family;
        let mut any = false;
        for shown in Family::ALL.into_iter().filter(|f| !wanted.is_empty() || *f == family) {
            let tools: Vec<(&str, String)> = COMMANDS
                .iter()
                .filter(|spec| Family::of(spec.id) == shown)
                .map(|spec| (spec.id, name_of(spec.id)))
                .filter(|(id, name)| {
                    wanted.is_empty()
                        || name.to_lowercase().contains(&wanted)
                        || command(id).is_some_and(|spec| spec.label.to_lowercase().contains(&wanted))
                })
                .collect();
            if tools.is_empty() {
                continue;
            }
            any = true;
            ui.add_space(4.0);
            if !wanted.is_empty() {
                Text::new(shown.label()).role(TypeRole::BodyStrong).show(ui);
            }
            for (id, name) in tools {
                ui.push_id(("tool", id), |ui| self.tool_row(ui, id, &name));
            }
        }
        if !any {
            Text::new(tl!("No tool has that name.")).show(ui);
        }
    }

    /// One tool of the list, with its keys and the button that puts it on the toolbar or takes it off.
    fn tool_row(&mut self, ui: &mut Ui, id: &str, name: &str) {
        let has = self.hotbar.has(id);
        ui.horizontal(|ui| {
            picture(ui, id);
            let keys = crate::commands::chord_label(ui.ctx(), id).unwrap_or_default();
            // The keys' room, the button's and the gaps between them.
            let room = vec2((ui.available_width() - 88.0 - 84.0 - 12.0).max(80.0), ROW);
            ui.allocate_ui_with_layout(room, egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_width(ui.available_width());
                Text::new(name.to_owned()).elide(Elide::End).show(ui);
            });
            ui.allocate_ui_with_layout(vec2(88.0, ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_width(88.0);
                Text::new(keys).shade(Shade::Muted).show(ui);
            });
            let (label, face) =
                if has { (tl!("Take {name} off the toolbar"), tl!("Remove")) } else { (tl!("Add {name} to the toolbar"), tl!("Add")) };
            let label = i18n::fmt(label, &[("name", name)]);
            if Button::new(label)
                .painted(face)
                .size(ControlSize::Sm)
                .variant(if has { Variant::GHOST } else { Variant::SECONDARY })
                .id_salt("switch")
                .show(ui)
                .clicks
                > 0
            {
                if has {
                    self.hotbar.remove_everywhere(id);
                } else {
                    self.hotbar.add(id);
                }
            }
        });
    }
}
