//! The functions with a button on the page bar or an icon rail, and [`Arrangement`]: where each of them stands, in which
//! order, and on which side each panel opens. The person sets it in Settings ▸ Columns.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::theme::Variant;
use craft::ui::buttons::{Button, IconButton};
use craft::ui::contract::{Bind, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::overlay::CloseReason;
use egui::Ui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::side_panels::{LEFT, PanelId, Side, panel_shows, set_panel_visible, side_icon, side_label};
use crate::{Mode, MyAppApp, RightPanel};

/// Something with a button on the page bar or a rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Function {
    /// Opens and closes a panel of the columns.
    Panel(PanelId),
    /// The panels without a button of their own.
    MorePanels,
    /// The page's tools: select, highlight, draw and the rest of the person's tool list.
    QuickTools,
    /// The bar that finds words in the document.
    Find,
    Layout,
    Split,
    Edit,
    Paper,
    Save,
    File,
}

const PLAIN: [Function; 9] = [
    Function::MorePanels,
    Function::QuickTools,
    Function::Find,
    Function::Layout,
    Function::Split,
    Function::Edit,
    Function::Paper,
    Function::Save,
    Function::File,
];

/// Layout's rows. `None` is a separator.
const LAYOUT: &[Option<&str>] = &[
    Some("view.layout.single"),
    Some("view.layout.two_up"),
    Some("view.layout.cover"),
    None,
    Some("view.continuous"),
    Some("view.page_gaps"),
    None,
    Some("view.fit_width_scrolling"),
    Some("view.fit_one_page"),
    Some("view.fit_visible"),
    Some("view.zoom.actual_size"),
    Some("view.zoom.page_level"),
    None,
    Some("view.rotate.cw"),
    Some("view.rotate.ccw"),
    None,
    Some(crate::menus::REFLOW),
];
const FILE: &[Option<&str>] = &[
    Some("file.save_as"),
    Some("print.dialog"),
    Some("file.properties"),
    None,
    Some("page.organize"),
    Some("page.combine"),
    Some("optimize.reduce"),
    None,
    Some("file.close"),
];

impl Function {
    /// Every function, the panels first. The results of Advanced search open from its command: the search's button is
    /// [`Function::Find`]'s.
    pub(crate) fn all() -> impl Iterator<Item = Function> {
        LEFT.into_iter().filter(|panel| *panel != PanelId::Search).chain([PanelId::Notes, PanelId::Tools]).map(Function::Panel).chain(PLAIN)
    }

    /// The name settings and `ui.set` use.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Panel(panel) => panel.name(),
            Self::MorePanels => "more-panels",
            Self::QuickTools => "quick-tools",
            Self::Find => "search",
            Self::Layout => "layout",
            Self::Split => "split",
            Self::Edit => "edit",
            Self::Paper => "paper",
            Self::Save => "save",
            Self::File => "file",
        }
    }

    pub(crate) fn parse(id: &str) -> Option<Self> {
        Self::all().find(|function| function.id() == id)
    }

    /// The function's name, on its button and in Settings.
    pub(crate) fn label(self) -> String {
        match self {
            Self::Panel(PanelId::Tools) => tl!("Tools").to_owned(),
            Self::Panel(panel) => panel.side().map(side_label).unwrap_or_default(),
            Self::MorePanels => tl!("More panels").to_owned(),
            Self::QuickTools => tl!("Page tools").to_owned(),
            Self::Find => tl!("Search").to_owned(),
            Self::Layout => tl!("Layout").to_owned(),
            Self::Split => tl!("Splitscreen").to_owned(),
            Self::Edit => tl!("Edit").to_owned(),
            Self::Paper => tl!("Paper").to_owned(),
            Self::Save => tl!("Save").to_owned(),
            Self::File => tl!("File").to_owned(),
        }
    }

    pub(crate) fn icon(self) -> IconId {
        IconId::new(match self {
            Self::Panel(PanelId::Tools) => "wrench",
            Self::Panel(panel) => panel.side().map_or("panel-left", side_icon),
            Self::MorePanels => "more",
            Self::QuickTools => "pen-line",
            Self::Find => "search",
            Self::Layout => "layout-template",
            Self::Split => "columns-2",
            Self::Edit => "file-pen-line",
            Self::Paper => "palette",
            Self::Save => "save",
            Self::File => "file-text",
        })
    }

    /// The rows of a button that opens a menu of commands.
    fn rows(self) -> Option<&'static [Option<&'static str>]> {
        match self {
            Self::Layout => Some(LAYOUT),
            Self::File => Some(FILE),
            _ => None,
        }
    }

    pub(super) fn opens_menu(self) -> bool {
        matches!(self, Self::Paper | Self::MorePanels) || self.rows().is_some()
    }

    /// Whether the button stands pressed, for one that turns something on and off.
    fn on(self, app: &MyAppApp) -> bool {
        match self {
            // Editing shows its own tools in the Tools panel's place: they are Edit's, not Tools'.
            Self::Panel(PanelId::Tools) => app.left_open() && !matches!(app.mode, Mode::Read | Mode::Edit),
            Self::Panel(panel) => panel.side().is_some_and(|panel| panel_shows(app, panel)),
            Self::MorePanels => unlisted(app).into_iter().any(|panel| panel_shows(app, panel)),
            Self::Find => app.active.and_then(|index| app.views.get(index)).is_some_and(|view| view.find.as_ref().is_some_and(|find| !find.in_panel)),
            Self::Split => app.panes.split.is_some(),
            Self::Edit => app.mode == Mode::Edit,
            _ => false,
        }
    }

    /// The command a plain button runs; its button shows the command's keys and greys with it. A panel's button is not
    /// one: it stands beside others of the same command, and shows its own panel's state.
    fn command(self) -> Option<CommandRef> {
        match self {
            Self::Split => Some(CommandRef::new("view.split")),
            Self::Save => Some(CommandRef::new("file.save")),
            _ => None,
        }
    }
}

impl Serialize for Function {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self.id())
    }
}

/// Where the buttons stand and on which side the panels open. A function in no list has no button; the menus and the
/// command search keep it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Arrangement {
    /// The left rail's functions, from the top.
    #[serde(deserialize_with = "functions")]
    pub(crate) left: Vec<Function>,
    /// The right rail's functions, from the top.
    #[serde(deserialize_with = "functions")]
    pub(crate) right: Vec<Function>,
    /// The page bar's functions after the page and zoom controls.
    #[serde(deserialize_with = "functions")]
    pub(crate) top: Vec<Function>,
    /// The panels that open in the right column; the others open in the left one.
    #[serde(deserialize_with = "functions")]
    pub(crate) right_panels: Vec<Function>,
}

/// A saved list of functions: names no function has are left out, and anything but a list is an empty one.
fn functions<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Function>, D::Error> {
    let list = Value::deserialize(from)?;
    Ok(list.as_array().map(|list| list.iter().filter_map(Value::as_str).filter_map(Function::parse).collect()).unwrap_or_default())
}

impl Default for Arrangement {
    fn default() -> Self {
        use Function::*;
        Arrangement {
            left: vec![Panel(PanelId::Pages), Find, QuickTools],
            right: RIGHT.map(Panel).to_vec(),
            top: vec![Panel(PanelId::Notes), Layout, Split, Edit, Paper, Save, File, Panel(PanelId::Tools)],
            right_panels: RIGHT.into_iter().chain([PanelId::Accessibility, PanelId::Compare, PanelId::Notes, PanelId::Tools]).map(Panel).collect(),
        }
    }
}

/// The panels with a button on the right rail before the person arranges them.
const RIGHT: [PanelId; 7] =
    [PanelId::Bookmarks, PanelId::Comments, PanelId::Fields, PanelId::Layers, PanelId::Attachments, PanelId::Signatures, PanelId::Tags];

/// One of the places of [`Arrangement`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bar {
    Left,
    Top,
    Right,
}

impl Bar {
    pub(crate) fn parse(name: &str) -> Option<Bar> {
        match name {
            "left" => Some(Bar::Left),
            "top" => Some(Bar::Top),
            "right" => Some(Bar::Right),
            _ => None,
        }
    }
}

impl Arrangement {
    /// The arrangement with each function in one place only, its first; the page tools only stand on a rail.
    pub(crate) fn checked(mut self) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.top.retain(|function| *function != Function::QuickTools);
        for list in [&mut self.left, &mut self.top, &mut self.right] {
            list.retain(|function| seen.insert(*function));
        }
        let mut opens = std::collections::HashSet::new();
        self.right_panels.retain(|function| matches!(function, Function::Panel(_)) && opens.insert(*function));
        self
    }

    /// The arrangement in place of one an earlier version saved, which had its panels on the left: they and their buttons
    /// go to the right, those from the More panels menu too, and every other button stays where the person has it.
    pub(crate) fn with_two_rails(mut self) -> Self {
        let moves = |function: &Function| matches!(function, Function::Panel(panel) if RIGHT.contains(panel));
        self.left.retain(|function| !moves(function) && *function != Function::MorePanels);
        self.top.retain(|function| *function != Function::MorePanels);
        self.right.retain(|function| *function != Function::MorePanels);
        // A button on the page bar keeps its place, and `checked` leaves the second one out.
        self.right.extend(RIGHT.map(Function::Panel));
        self.right_panels.extend(Arrangement::default().right_panels);
        self.checked()
    }

    /// The column `panel` opens in. Search's results are beside the page tools' column, never over them.
    pub(crate) fn side_of(&self, panel: PanelId) -> Side {
        if panel == PanelId::Search {
            return Side::Right;
        }
        if self.right_panels.contains(&Function::Panel(panel)) { Side::Right } else { Side::Left }
    }

    pub(crate) fn list(&self, bar: Bar) -> &[Function] {
        match bar {
            Bar::Left => &self.left,
            Bar::Top => &self.top,
            Bar::Right => &self.right,
        }
    }

    /// The bar `function` stands on, `None` when it has no button.
    pub(crate) fn bar_of(&self, function: Function) -> Option<Bar> {
        [Bar::Left, Bar::Top, Bar::Right].into_iter().find(|bar| self.list(*bar).contains(&function))
    }

    /// Puts `function` on `bar` at `at` (the end when past it), or takes its button away with no bar.
    pub(crate) fn place(&mut self, function: Function, bar: Option<Bar>, at: usize) {
        for list in [&mut self.left, &mut self.top, &mut self.right] {
            list.retain(|other| *other != function);
        }
        let list = match bar {
            Some(Bar::Left) => &mut self.left,
            Some(Bar::Top) if function != Function::QuickTools => &mut self.top,
            Some(Bar::Right) => &mut self.right,
            _ => return,
        };
        list.insert(at.min(list.len()), function);
    }

    /// Moves `function` one place towards the start (`-1`) or the end (`1`) of its bar.
    pub(crate) fn nudge(&mut self, function: Function, by: i32) {
        let Some(bar) = self.bar_of(function) else { return };
        let Some(at) = self.list(bar).iter().position(|other| *other == function) else { return };
        let to = if by < 0 { at.saturating_sub(1) } else { at + 1 };
        self.place(function, Some(bar), to);
    }

    /// The column `panel` opens in from now on.
    pub(crate) fn open_on(&mut self, panel: PanelId, side: Side) {
        self.right_panels.retain(|function| *function != Function::Panel(panel));
        if side == Side::Right {
            self.right_panels.push(Function::Panel(panel));
        }
    }
}

/// The panels without a button of their own. The Accessibility Checker is listed once the document has a report, and
/// Compare while it shows; their commands open them.
fn unlisted(app: &MyAppApp) -> Vec<RightPanel> {
    let checked = app.active_ids().is_some_and(|(_, id)| app.a11y.report.as_ref().is_some_and(|(doc, _)| *doc == id));
    LEFT.into_iter()
        .chain([PanelId::Notes])
        .filter(|panel| *panel != PanelId::Search && app.columns.arrangement.bar_of(Function::Panel(*panel)).is_none())
        .filter_map(PanelId::side)
        .filter(|panel| match panel {
            RightPanel::Accessibility => checked || panel_shows(app, *panel),
            RightPanel::Compare => panel_shows(app, *panel),
            _ => true,
        })
        .collect()
}

/// How a function's button is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Face {
    Icon,
    Labelled,
}

/// The width of the button of `function` with its name.
pub(super) fn labelled_width(ui: &Ui, function: Function) -> f32 {
    let mut button = Button::new(function.label()).icon(function.icon()).variant(Variant::GHOST);
    button.measure_in(ui, craft::behavior::Proposal::Ideal).x.ceil()
}

/// The button of `function`, with the menu it opens.
pub(super) fn button(app: &mut MyAppApp, ui: &mut Ui, function: Function, face: Face) {
    let on = function.on(app);
    let more = (function == Function::MorePanels).then(|| unlisted(app));
    let marked = more.as_ref().is_some_and(|more| more.iter().any(|panel| crate::commands::catalog::has_content(app, *panel)));
    let label = if marked { tl!("More panels, with content").to_owned() } else { function.label() };
    let menu = function.opens_menu();
    let (response, clicked) = match (function.command(), face) {
        (Some(command), Face::Labelled) => {
            let button = Button::command(command).label(label).icon(function.icon()).variant(Variant::GHOST).selected(on);
            (button.show(ui).response, false)
        }
        (Some(command), Face::Icon) => (IconButton::command(function.icon(), command).label(label).selected(on).show(ui).response, false),
        (None, Face::Labelled) => {
            let out = Button::new(label).icon(function.icon()).variant(Variant::GHOST).selected(on).show(ui);
            (out.response, out.clicks > 0)
        }
        (None, Face::Icon) => {
            let button = IconButton::new(function.icon()).label(label).selected(on);
            let out = if menu { button.popup(PopupKind::Menu).show(ui) } else { button.show(ui) };
            let clicked = out.clicked();
            (out.response, clicked)
        }
    };
    if marked {
        let radius = ui.spacing().item_spacing.x.min(6.0) / 2.0;
        let at = response.rect.right_top() + egui::vec2(-2.0 * radius, 2.0 * radius);
        ui.painter().circle_filled(at, radius, ui.visuals().hyperlink_color);
    }
    let pressed = take_press(ui, response.rect);
    if menu {
        let profiles = if function == Function::Paper { crate::reading::looks(&app.reading_profiles) } else { Vec::new() };
        let more = more.unwrap_or_default();
        let mut preview = None;
        menu_from(ui, &response, clicked || pressed, &function.label(), |ui| {
            preview = rows(ui, function, &profiles, &more);
            preview.is_some()
        });
        if let Some(id) = preview {
            app.preview_template(Some(&id));
        }
    } else if clicked || pressed {
        press(app, ui.ctx(), function);
    }
}

/// The menu `label` hung from the button `opener`, opened and closed by `toggle`. The press that closes it and lands on
/// another button of the bars presses that button too ([`take_press`]). `body` says whether the menu is done with.
pub(super) fn menu_from(ui: &mut Ui, opener: &egui::Response, toggle: bool, label: &str, mut body: impl FnMut(&mut Ui) -> bool) {
    let key = opener.id.with("bar-menu");
    let was = ui.data(|data| data.get_temp::<bool>(key)).unwrap_or(false);
    let mut open = was != toggle;
    let mut done = false;
    let shown = Menu::new(label.to_owned()).opened_by(opener, Trigger::Press).open(Bind::bound(&mut open)).show(ui, |ui, _| done = body(ui));
    open &= !done;
    if shown.output.closed == Some(CloseReason::Outside)
        && let Some(at) = ui.input(|input| input.pointer.latest_pos())
    {
        // Read first: the context is locked while its data is written.
        let now = ui.ctx().cumulative_frame_nr();
        ui.data_mut(|data| data.insert_temp(press_key(), (now, at)));
        ui.ctx().request_repaint();
    }
    if was != open {
        ui.data_mut(|data| data.insert_temp(key, open));
    }
}

fn press_key() -> egui::Id {
    egui::Id::unique("bars-press-through")
}

/// Whether the press that just closed a bar's menu landed in `rect`: taken once, in this frame or the next.
fn take_press(ui: &Ui, rect: egui::Rect) -> bool {
    let now = ui.ctx().cumulative_frame_nr();
    let taken = ui.data(|data| data.get_temp::<(u64, egui::Pos2)>(press_key())).is_some_and(|(frame, at)| now <= frame + 1 && rect.contains(at));
    if taken {
        ui.data_mut(|data| data.remove_temp::<(u64, egui::Pos2)>(press_key()));
    }
    taken
}

/// Does what a click on the button of `function` does.
pub(super) fn press(app: &mut MyAppApp, ctx: &egui::Context, function: Function) {
    match function {
        // Editing puts its tools in the Tools panel's place, and takes them away with it.
        Function::Edit if app.mode == Mode::Edit && app.left_open() => {
            app.switch_mode(ctx, Mode::AllTools, true);
            app.set_left_open(false);
        }
        Function::Edit => {
            app.switch_mode(ctx, Mode::Edit, true);
            app.set_left_open(true);
        }
        // Read mode hides the tools, and editing shows its own: asking for the tools leaves either.
        Function::Panel(PanelId::Tools) if matches!(app.mode, Mode::Read | Mode::Edit) => {
            app.switch_mode(ctx, Mode::AllTools, true);
            app.set_left_open(true);
        }
        Function::Find => app.toggle_find(),
        Function::Panel(PanelId::Tools) => set_panel_visible(app, PanelId::Tools, !app.left_open()),
        Function::Panel(panel) => app.toggle_menu_panel(panel.side()),
        function => {
            if let Some(command) = function.command() {
                app.execute(ctx, command.id.as_str());
            }
        }
    }
}

/// The room a Paper row keeps at its end for its colours and the eye.
const ROW_END: f32 = 78.0;

/// The rows of a function's menu. Returns the Paper template whose eye was pressed.
fn rows(ui: &mut Ui, function: Function, profiles: &[(String, String, crate::reading::LookOf)], more: &[RightPanel]) -> Option<String> {
    let mut preview = None;
    match function {
        Function::Paper => {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let name = |ui: &Ui, label: &str| ui.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), egui::Color32::WHITE)).size().x;
            let widest = profiles.iter().map(|(_, label, _)| name(ui, label)).fold(0.0, f32::max);
            ui.set_min_width(widest + 2.0 * ROW_END);
            for (id, label, look) in profiles {
                let profile = CommandRef::with_params(crate::menus::READING_PROFILE, json!({ "id": id }));
                let row = MenuItem::command(profile).label(label.clone()).show(ui).response.rect;
                let eye = egui::Rect::from_center_size(egui::pos2(row.right() - 18.0, row.center().y), egui::vec2(28.0, row.height()));
                crate::dialogs::paper_preview::chip(ui, egui::pos2(eye.left() - 18.0, row.center().y), look);
                if eye_button(ui, eye, id, label) {
                    preview = Some(id.clone());
                }
            }
            ui.separator();
            MenuItem::command(crate::menus::PREVIEW).show(ui);
            MenuItem::command(crate::menus::TEMPLATES).show(ui);
            MenuItem::command(crate::menus::PAPER_COPY).show(ui);
        }
        Function::MorePanels => {
            for panel in more {
                let command = CommandRef::with_params(crate::menus::PANEL, json!({ "panel": PanelId::from(*panel).name() }));
                MenuItem::command(command).label(side_label(*panel)).show(ui);
            }
        }
        function => {
            for row in function.rows().unwrap_or_default() {
                match row {
                    Some(command) => {
                        MenuItem::command(*command).show(ui);
                    }
                    None => {
                        ui.separator();
                    }
                }
            }
        }
    }
    preview
}

/// The eye at the end of the Paper row of the template `id`, over the row. Whether it was pressed.
fn eye_button(ui: &mut Ui, rect: egui::Rect, id: &str, label: &str) -> bool {
    let response = ui.interact(rect, ui.scope_id().with(("preview", id)), egui::Sense::click());
    let name = crate::i18n::fmt(tl!("Preview {name}"), &[("name", label)]);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect.shrink(2.0), 4.0, ui.visuals().text_color().gamma_multiply(0.16));
    }
    let icon = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(16.0));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("eye", id)).max_rect(icon));
    craft::ui::display::Icon::new(craft::ui::primitives::IconSpec::svg(IconId::new("eye"))).show(&mut child);
    response.on_hover_text(name).clicked()
}

/// The "More" menu of a bar without room for `functions`, one with a menu as a submenu.
pub(super) fn overflow(app: &mut MyAppApp, ui: &mut Ui, functions: &[Function]) {
    let button = IconButton::new(IconId::new("more")).label(tl!("More")).popup(PopupKind::Menu).show(ui);
    let profiles = crate::reading::looks(&app.reading_profiles);
    let more = unlisted(app);
    let (mut pressed, mut preview) = (None, None);
    let toggle = button.clicked() || take_press(ui, button.response.rect);
    menu_from(ui, &button.response, toggle, tl!("More"), |ui| {
        for function in functions.iter().copied() {
            if function.opens_menu() {
                Menu::submenu_row(ui, function.label(), |ui, _| {
                    if let Some(id) = rows(ui, function, &profiles, &more) {
                        preview = Some(id);
                    }
                });
            } else if let Some(command) = function.command() {
                MenuItem::command(command).label(function.label()).show(ui);
            } else if MenuItem::new(function.label()).show(ui).ran {
                pressed = Some(function);
            }
        }
        preview.is_some()
    });
    if let Some(id) = preview {
        app.preview_template(Some(&id));
    }
    if let Some(function) = pressed {
        press(app, ui.ctx(), function);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_stands_in_one_place() {
        let mut arrangement = Arrangement::default();
        arrangement.place(Function::Paper, Some(Bar::Right), 0);
        assert_eq!(arrangement.bar_of(Function::Paper), Some(Bar::Right));
        assert!(!arrangement.top.contains(&Function::Paper));
        arrangement.place(Function::QuickTools, Some(Bar::Top), 0);
        assert_eq!(arrangement.bar_of(Function::QuickTools), None, "the page tools need a rail's height");
        let twice = Arrangement { left: vec![Function::Save], right: vec![Function::Save, Function::File], top: Vec::new(), ..arrangement };
        let checked = twice.checked();
        assert_eq!((checked.left.as_slice(), checked.right.as_slice()), ([Function::Save].as_slice(), [Function::File].as_slice()));
    }

    #[test]
    fn a_nudge_past_the_end_stays() {
        let mut arrangement = Arrangement::default();
        let before = arrangement.clone();
        let (first, last) = (arrangement.top[0], *arrangement.top.last().unwrap());
        arrangement.nudge(first, -1);
        arrangement.nudge(last, 1);
        assert_eq!(arrangement, before);
        arrangement.nudge(first, 1);
        assert_eq!(arrangement.top[1], first);
    }
}
