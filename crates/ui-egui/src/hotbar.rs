//! The tools of the icon rail, and which commands stand on it in what order (`crate::dialogs::toolbar_editor` edits them).
use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::theme::Srgba;
use craft::ui::buttons::IconButton;
use craft::ui::choice::Swatch;
use craft::ui::contract::{Bind, Entry, Props as _, Show, Sizing, Tracked};
use craft::ui::form::SliderField;
use craft::ui::pickers::Select;
use craft::ui::rails::{LastUsed, RailTool, SlotId, ToolRail, ToolSlot};
use craft::ui::runtime::env::UnitKind;
use craft::ui::value_drag::SliderScale;
use myapp_engine::commands::command;
use myapp_engine::{Edit, Rgb};
use serde::{Deserialize, Serialize};

use crate::fill_sign::{FILL_TOOLS, FillTool};
use crate::{Mode, MyAppApp, QuickTool, comments};

/// The tool ids of the tools that are not registry commands; the rail's current tool and its slots are keyed by
/// command id.
const TOOL_SELECT: &str = "view.select_tool";
const TOOL_HAND: &str = "view.hand_tool";
const TOOL_CROP: &str = "page.crop";
const TOOL_EDIT_TEXT: &str = "edit.edit_text";
const TOOL_CITE: &str = "notes.cite_tool";

const SLOT_SELECT: SlotId = 0;
const SLOT_HAND: SlotId = 1;
const SLOT_CITE: SlotId = 2;
/// The first comment group's slot; group `g` is `SLOT_COMMENT + g`.
const SLOT_COMMENT: SlotId = 10;
const SLOT_EDIT_TEXT: SlotId = 22;
const SLOT_CROP: SlotId = 21;
const SLOT_FILL: SlotId = 30;
/// The first user slot; the user's `i`-th command is `SLOT_USER + i`.
const SLOT_USER: SlotId = 100;

/// Persistent state and UI state for the toolbar.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Hotbar {
    /// The commands the user put on the toolbar, in order.
    pub tools: Vec<String>,
    /// The tool each slot showed last.
    #[serde(skip)]
    last_used: LastUsed<String>,
    /// The app's own tools the person took off the toolbar.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
    /// The buttons ([`ToolButton::key`]) in the person's order; the ones not named keep their usual place.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// The buttons a line stands after, once the person chose them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<String>>,
    /// The rail's slots as last shown, written only when they change, so a settled rail repaints its last run.
    #[serde(skip)]
    rail_slots: Tracked<Vec<ToolSlot<String>>>,
    /// The tool each slot showed last, as the rail was last given it; written only when it changes.
    #[serde(skip)]
    rail_last_used: Tracked<LastUsed<String>>,
}

impl Hotbar {
    /// Drops tool ids the command registry no longer has, and duplicates.
    pub fn normalize(&mut self) {
        let once = |ids: &mut Vec<String>| {
            let mut seen = std::collections::HashSet::new();
            ids.retain(|id| command(id.trim_start_matches('@')).is_some() && seen.insert(id.clone()));
        };
        once(&mut self.tools);
        once(&mut self.hidden);
        once(&mut self.order);
        if let Some(lines) = &mut self.lines {
            once(lines);
        }
    }

    /// Whether the toolbar is as the app has it by itself.
    pub fn is_usual(&self) -> bool {
        self.tools.is_empty() && self.hidden.is_empty() && self.order.is_empty() && self.lines.is_none()
    }

    /// Puts the toolbar back as the app has it by itself.
    pub fn reset(&mut self) {
        self.tools.clear();
        self.hidden.clear();
        self.order.clear();
        self.lines = None;
    }

    /// Whether a button of the toolbar has the command `id`.
    pub fn has(&self, id: &str) -> bool {
        self.tools.iter().any(|tool| tool == id) || (is_built_in(id) && !self.hidden.iter().any(|hidden| hidden == id))
    }

    /// Puts the command `id` on the toolbar: a tool of the app's goes back to its place, any other command to the end.
    pub fn add(&mut self, id: &str) {
        if self.has(id) || command(id).is_none() {
            return;
        }
        if is_built_in(id) {
            self.hidden.retain(|hidden| hidden != id);
        } else {
            self.tools.push(id.to_owned());
        }
    }

    /// Gives a tool that shares a button one of its own too.
    pub fn add_alone(&mut self, id: &str) {
        if command(id).is_some() && !self.tools.iter().any(|tool| tool == id) {
            self.tools.push(id.to_owned());
        }
    }

    /// Takes `tool` off the button `key`, which goes with its last tool.
    pub fn remove(&mut self, key: &str, tool: &str) {
        if key.starts_with('@') {
            if !self.hidden.iter().any(|hidden| hidden == tool) {
                self.hidden.push(tool.to_owned());
            }
        } else {
            self.tools.retain(|id| id != key);
            self.order.retain(|id| id != key);
        }
    }

    /// Takes the command `id` off every button.
    pub fn remove_everywhere(&mut self, id: &str) {
        self.remove(id, id);
        if is_built_in(id) {
            self.remove("@", id);
        }
    }

    /// Moves the button `key` to the place `to` counts, 0 the first.
    pub fn move_to(&mut self, key: &str, to: usize) {
        let mut keys: Vec<String> = buttons(self).into_iter().map(|button| button.key).collect();
        let Some(from) = keys.iter().position(|k| k == key) else { return };
        let moved = keys.remove(from);
        keys.insert(to.min(keys.len()), moved);
        self.order = keys;
    }

    /// Draws a line after the button `key`, or takes it away.
    pub fn set_line(&mut self, key: &str, line: bool) {
        let mut lines: Vec<String> = buttons(self).into_iter().filter(|b| b.line && b.key != key).map(|b| b.key).collect();
        if line {
            lines.push(key.to_owned());
        }
        self.lines = Some(lines);
    }

    /// Parse and validate a comma-separated list of command identifiers for the hotbar.
    pub fn set_tools(&mut self, value: &str) -> Result<(), String> {
        self.tools = ids(value)?;
        self.normalize();
        Ok(())
    }
}

/// The commands of a comma-separated list, each known to the registry (an `@` before a button of the app's own).
pub(crate) fn ids(value: &str) -> Result<Vec<String>, String> {
    let ids: Vec<String> = value.split(',').map(str::trim).filter(|id| !id.is_empty()).map(str::to_owned).collect();
    match ids.iter().find(|id| command(id.trim_start_matches('@')).is_none()) {
        Some(id) => Err(format!("Unknown hotbar command: {id}")),
        None => Ok(ids),
    }
}

/// The tool list of a `hotbar` object saved by an earlier version, filtered as `normalize` does. Its position, size and
/// side are dropped: the tools have a fixed place.
pub(crate) fn migrate_legacy(value: &serde_json::Value) -> Vec<String> {
    let mut bar = Hotbar {
        tools: value
            .get("tools")
            .and_then(|tools| tools.as_array())
            .map(|tools| tools.iter().filter_map(|id| id.as_str().map(str::to_owned)).collect())
            .unwrap_or_default(),
        ..Hotbar::default()
    };
    bar.normalize();
    bar.tools
}

/// Whether the app puts the tool `id` on the toolbar by itself.
pub(crate) fn is_built_in(id: &str) -> bool {
    built_in().iter().any(|button| button.tools.contains(&id))
}

fn rail_tool(id: &str) -> RailTool<String> {
    RailTool::new(id.to_owned(), CommandRef::new(id))
}

/// The id of the rail tool the app's current tool stands for; empty when the rail has none for it.
fn current_tool(app: &MyAppApp) -> String {
    match app.quick_tool {
        QuickTool::Select => TOOL_SELECT.to_owned(),
        QuickTool::Hand => TOOL_HAND.to_owned(),
        QuickTool::Crop => TOOL_CROP.to_owned(),
        QuickTool::EditText => TOOL_EDIT_TEXT.to_owned(),
        QuickTool::Cite => TOOL_CITE.to_owned(),
        QuickTool::Comment(tool) => tool.command().to_owned(),
        QuickTool::Fill(tool) => tool.command().to_owned(),
        _ => String::new(),
    }
}

/// The tool each slot shows while its tools aren't current. The comment groups and Fill & Sign show the app's own last
/// tool of theirs, which every pick sets (a command, a menu, the control channel), with the toolbar shown or not; the
/// other slots show the rail's own memory.
fn last_used(app: &MyAppApp) -> LastUsed<String> {
    let mut last = app.hotbar.last_used.clone();
    for (g, tool) in app.comment_prefs.group_tool.iter().enumerate() {
        last.set(SLOT_COMMENT + g as SlotId, tool.command().to_owned());
    }
    last.set(SLOT_FILL, app.fill_tool.command().to_owned());
    last
}

/// A button of the toolbar: a tool of the app's or a group of them, or a command the person added.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ToolButton {
    /// What the button is called in [`Hotbar::order`] and [`Hotbar::lines`]: the command's id, after an `@` for the
    /// buttons the app has by itself.
    pub key: String,
    id: SlotId,
    /// The commands behind the button; more than one open as a list.
    pub tools: Vec<&'static str>,
    /// A line stands after the button.
    pub line: bool,
}

/// The buttons the app has by itself, all of their tools listed.
pub(crate) fn built_in() -> Vec<ToolButton> {
    let button = |id: SlotId, tools: Vec<&'static str>, line: bool| {
        let key = format!("@{}", tools.first().copied().unwrap_or_default());
        ToolButton { key, id, tools, line }
    };
    let mut buttons =
        vec![button(SLOT_SELECT, vec![TOOL_SELECT], false), button(SLOT_HAND, vec![TOOL_HAND], false), button(SLOT_CITE, vec![TOOL_CITE], true)];
    let groups = comments::GROUPS.len();
    for (g, tools) in comments::GROUPS.iter().enumerate() {
        // A line after the text marks and after the shapes.
        let line = matches!(g, 2 | 7) || g + 1 == groups;
        buttons.push(button(SLOT_COMMENT + g as SlotId, tools.iter().map(|tool| tool.command()).collect(), line));
    }
    buttons.push(button(SLOT_FILL, FILL_TOOLS.iter().map(|tool| tool.command()).collect(), true));
    buttons
}

/// The buttons of the toolbar as `bar` has them, in order; a button with no tool left is not listed.
pub(crate) fn buttons(bar: &Hotbar) -> Vec<ToolButton> {
    let mut listed = built_in();
    for button in &mut listed {
        button.tools.retain(|tool| !bar.hidden.iter().any(|hidden| hidden == tool));
    }
    for (i, id) in bar.tools.iter().enumerate() {
        if let Some(spec) = command(id) {
            listed.push(ToolButton { key: id.clone(), id: SLOT_USER + i as SlotId, tools: vec![spec.id], line: false });
        }
    }
    if let Some(lines) = &bar.lines {
        for button in &mut listed {
            button.line = lines.contains(&button.key);
        }
    }
    // The ones the person placed stand in that order; one they never moved stays after the button it follows by itself.
    let mut placed: Vec<ToolButton> = bar.order.iter().filter_map(|key| listed.iter().find(|button| button.key == *key).cloned()).collect();
    for (i, button) in listed.iter().enumerate() {
        if placed.iter().any(|p| p.key == button.key) {
            continue;
        }
        let after = i.checked_sub(1).and_then(|before| listed.get(before)).and_then(|b| placed.iter().position(|p| p.key == b.key));
        placed.insert(after.map_or(0, |at| at + 1), button.clone());
    }
    placed.retain(|button| !button.tools.is_empty());
    placed
}

/// The toolbar's slots: the buttons as the person arranged them, with the tools that show only in their own mode.
pub(crate) fn slots(app: &MyAppApp) -> Vec<ToolSlot<String>> {
    let slot = |id: SlotId, tools: &[&str], line: bool| {
        let tools = tools.iter().map(|tool| rail_tool(tool)).collect();
        if line { ToolSlot::ending_group(id, tools) } else { ToolSlot::new(id, tools) }
    };
    let mut slots: Vec<ToolSlot<String>> = buttons(&app.hotbar).iter().map(|button| slot(button.id, &button.tools, button.line)).collect();
    let before_fill = slots.iter().position(|slot| slot.id == SLOT_FILL).unwrap_or(slots.len());
    // Crop is with the pages (Organize pages, Edit ▸ Pages); its button shows while it is the tool.
    if app.quick_tool == QuickTool::Crop {
        slots.insert(before_fill, slot(SLOT_CROP, &[TOOL_CROP], false));
    }
    if app.mode == Mode::Edit || app.quick_tool == QuickTool::EditText {
        slots.insert(before_fill, slot(SLOT_EDIT_TEXT, &[TOOL_EDIT_TEXT], false));
    }
    slots
}

/// The rail's slots and last-used tools as `app` stands, taken out of the app while the rail's footer borrows it
/// ([`keep_rail_model`] puts them back). Each is written only when it changed, keeping its revision otherwise.
fn take_rail_model(app: &mut MyAppApp) -> (Tracked<Vec<ToolSlot<String>>>, Tracked<LastUsed<String>>) {
    let (now_slots, now_last) = (slots(app), last_used(app));
    let mut kept = (std::mem::take(&mut app.hotbar.rail_slots), std::mem::take(&mut app.hotbar.rail_last_used));
    if *kept.0 != now_slots {
        *kept.0 = now_slots;
    }
    if *kept.1 != now_last {
        *kept.1 = now_last;
    }
    kept
}

/// Puts back what [`take_rail_model`] took.
fn keep_rail_model(app: &mut MyAppApp, (slots, last_used): (Tracked<Vec<ToolSlot<String>>>, Tracked<LastUsed<String>>)) {
    app.hotbar.rail_slots = slots;
    app.hotbar.rail_last_used = last_used;
}

// Every conversion between the engine's `f64` colour and the framework's goes through these two.
fn to_srgba(color: Rgb) -> Srgba {
    Srgba::rgb(color[0] as f32, color[1] as f32, color[2] as f32)
}

fn from_srgba(color: Srgba) -> Rgb {
    let [r, g, b] = color.to_rgb_array();
    [f64::from(r), f64::from(g), f64::from(b)]
}

/// Opens the colour picker in the main window, the window the rail's footer lives in, and runs `then` with the answer.
fn open_picker(
    app: &mut MyAppApp,
    request: craft::ui::runtime::requests::ColorRequest,
    then: impl FnOnce(&mut MyAppApp, &egui::Context, Srgba) + 'static,
) {
    app.open_colour_picker(crate::colour_picker::PickerHost::App, request, then);
}

/// Shows the tools in the width `ui` has left, with the active tool's controls under it, and applies what
/// the user did: a drawer pick runs its command, a drawer edit changes the tool list.
pub(crate) fn show_rail(app: &mut MyAppApp, ui: &mut egui::Ui) {
    app.hotbar.normalize();
    let model = take_rail_model(app);
    show_rail_over(app, ui, &model.0, &model.1);
    keep_rail_model(app, model);
}

/// The rail of the slots `toolbar`.
fn rail_of<'a>(toolbar: &'a Tracked<Vec<ToolSlot<String>>>, current: &'a String, last_used: &'a Tracked<LastUsed<String>>) -> ToolRail<'a, String> {
    ToolRail::new(tl!("Toolbar").to_string(), toolbar, current, last_used)
        .edit_toolbar(tl!("Edit toolbar").to_string())
        .edit_icon(IconId::new("settings"))
}

/// [`show_rail`] over the rail's slots `toolbar` and its last-used tools `last_used`.
fn show_rail_over(app: &mut MyAppApp, ui: &mut egui::Ui, toolbar: &Tracked<Vec<ToolSlot<String>>>, last_used: &Tracked<LastUsed<String>>) {
    let current = current_tool(app);
    // The rail ends with the window: without the height for them all the tools scroll and its foot stays in view.
    let output = rail_of(toolbar, &current, last_used).sizing(Sizing::Fill).show_rail(ui, |ui, _footer| footer_controls(ui, app));
    if let Some(next) = output.last_used {
        app.hotbar.last_used = next;
    }
    // A click by the pointer or by keyboard activation.
    if output.edit_toolbar.as_ref().is_some_and(craft::ui::contract::clicked) {
        app.open_toolbar_editor();
    }
}

fn selected_fill_text(app: &MyAppApp) -> Option<(usize, usize)> {
    let (index, id) = app.active_ids()?;
    let (page, annotation) = app.views.get(index)?.session.comments.primary()?;
    let doc = app.session.get(id).filter(|doc| doc.allows_annotation())?;
    doc.info
        .annotations
        .iter()
        .any(|a| a.page == page && a.index == annotation && a.fill_sign && a.subtype == "FreeText" && !a.locked)
        .then_some((page, annotation))
}

/// The controls of the active tool under the rail's slots.
fn footer_controls(ui: &mut egui::Ui, app: &mut MyAppApp) {
    match app.quick_tool {
        QuickTool::Fill(FillTool::Text | FillTool::Date) => fill_text_controls(ui, app),
        QuickTool::Comment(tool) => comment_controls(ui, app, tool),
        _ => {}
    }
}

/// The colour of new Fill & Sign text, and of the selected text.
fn set_fill_text_colour(app: &mut MyAppApp, ctx: &egui::Context, color: Rgb) {
    app.fill_text_color = color;
    if let Some((page, index)) = selected_fill_text(app) {
        app.apply_edit(ctx, Edit::StyleAnnotation { page, index, color: Some(color), opacity: None, width: None, endings: None });
    }
}

/// Fill & Sign's text controls: its colour, font size and border, for the selected text, or for new text when none
/// is selected. Each opens a popover from the bar, as the comment tools' controls do.
fn fill_text_controls(ui: &mut egui::Ui, app: &mut MyAppApp) {
    let picked = selected_fill_text(app);
    let mut colour = comments::colours::PalettePick::default();
    let current = app.fill_text_color;
    comments::popover_from(
        ui,
        tl!("Colour"),
        |ui| Swatch::new(tl!("Colour").to_string(), to_srgba(current)).show(ui).response,
        |ui| {
            let pick = comments::palette(ui, tl!("Colour"), Some(current), "hotbar.fill-text-colour", &app.recent_colours);
            let done = pick.picked.is_some();
            colour.picked = colour.picked.take().or(pick.picked);
            colour.request = colour.request.take().or(pick.request);
            done
        },
    );
    if let Some(color) = colour.picked {
        set_fill_text_colour(app, ui.ctx(), color);
    }
    if let Some(request) = colour.request {
        open_picker(app, request, move |app: &mut MyAppApp, ctx: &egui::Context, picked_colour: Srgba| {
            set_fill_text_colour(app, ctx, from_srgba(picked_colour));
        });
    }

    let (min, max) = (crate::fill_sign::MIN_TEXT_SIZE, crate::fill_sign::MAX_TEXT_SIZE);
    let mut size = app.fill_text_size;
    // #1274: the size also applies to the Fill & Sign text that is selected, once per committed change (a typed
    // value, or the end of a drag), so a drag adds one undo step and not one per frame.
    let mut committed = false;
    comments::popover_from(
        ui,
        tl!("Font size"),
        |ui| IconButton::new(IconId::new("a-large-small")).label(tl!("Font size")).show(ui).response,
        |ui| {
            let field = SliderField::new(tl!("Font size"), Bind::bound(&mut size), min..=max)
                .scale(SliderScale::Log)
                .typed_decimals(12)
                .unit_kind(UnitKind::Points)
                .show(ui);
            committed |= field.edit.events.committed().is_some();
            false
        },
    );
    app.fill_text_size = size;
    if committed
        && let Some((page, index)) = picked
        && app
            .active_ids()
            .and_then(|(_, id)| app.session.get(id)?.comment_props(page, index)?.font_size)
            .is_none_or(|stored| format!("{stored:.3}") != format!("{size:.3}"))
    {
        app.apply_edit(ui.ctx(), Edit::FontSizeAnnotation { page, index, size });
    }

    comments::popover_from(
        ui,
        tl!("Border"),
        |ui| IconButton::new(IconId::new("square")).label(tl!("Border")).show(ui).response,
        |ui| {
            fill_text_border_controls(ui, app, picked);
            false
        },
    );
}

/// Fill & Sign's Border controls for typed text: its width, colour and shape, for the selected text (`picked`), or
/// for new text when none is selected.
fn fill_text_border_controls(ui: &mut egui::Ui, app: &mut MyAppApp, picked: Option<(usize, usize)>) {
    // The selected text's own border (Comment Properties may have changed it since): the controls below show it and
    // change only it. Without one they set what new text gets until MyApp quits; Make Current Properties Default
    // on typed text keeps it.
    let selected = picked.and_then(|(page, annotation)| {
        let p = app.active_ids().and_then(|(_, id)| app.session.get(id))?.comment_props(page, annotation)?;
        let own = crate::fill_sign::TextBorder { width: p.width.unwrap_or(0.0), color: p.border_color, shape: p.border_shape.unwrap_or_default() };
        Some((page, annotation, own))
    });
    let was = selected.map_or(
        crate::fill_sign::TextBorder { width: app.fill_text_border, color: app.fill_text_border_color, shape: app.fill_text_border_shape },
        |(_, _, own)| own,
    );
    let mut border = was;
    let border_label = |w: f64| if w > 0.0 { format!("{w} pt") } else { tl!("None").to_string() };
    let widths: Vec<Entry<usize>> = crate::fill_sign::TEXT_BORDERS.iter().enumerate().map(|(i, w)| Entry::new(i, border_label(*w))).collect();
    let mut width_at = crate::fill_sign::TEXT_BORDERS.iter().position(|w| *w == was.width).unwrap_or(0);
    Select::new(tl!("Border:").to_string(), Bind::bound(&mut width_at), &widths).show(ui);
    if let Some(width) = crate::fill_sign::TEXT_BORDERS.get(width_at) {
        border.width = *width;
    }
    // The border's own colour (the text's unless picked).
    if was.width > 0.0 {
        let text_colour = selected
            .and_then(|(page, index, _)| app.active_ids().and_then(|(_, id)| app.session.get(id))?.comment_props(page, index)?.color)
            .unwrap_or(app.fill_text_color);
        let pick = border_colour_control(ui, was.color, text_colour, "hotbar.fill-border-colour", &app.recent_colours);
        if let Some(color) = pick.choice {
            border.color = color;
        }
        if let Some(request) = pick.request {
            let target = selected.map(|(page, index, _)| (page, index));
            open_picker(app, request, move |app: &mut MyAppApp, ctx: &egui::Context, picked_colour: Srgba| {
                let color = from_srgba(picked_colour);
                match target {
                    Some((page, index)) => {
                        app.apply_edit(ctx, Edit::BorderColorAnnotation { page, index, color: Some(color) });
                    }
                    None => app.fill_text_border_color = Some(color),
                }
            });
        }
        // Its shape: an oval or a circle goes around the text, which keeps its place.
        let shapes: Vec<Entry<usize>> =
            myapp_engine::BorderShape::ALL.iter().enumerate().map(|(i, shape)| Entry::new(i, tl!(shape.name()).to_string())).collect();
        let mut shape_at = myapp_engine::BorderShape::ALL.iter().position(|shape| *shape == was.shape).unwrap_or(0);
        Select::new(tl!("Border shape").to_string(), Bind::bound(&mut shape_at), &shapes).show(ui);
        if let Some(shape) = myapp_engine::BorderShape::ALL.get(shape_at) {
            border.shape = *shape;
        }
    }
    // No border, no shape: an oval or a circle left without its line would keep its box grown around a shape that
    // isn't drawn.
    if border.width <= 0.0 {
        border.shape = myapp_engine::BorderShape::Rectangle;
    }
    match selected {
        Some((page, index, _)) => {
            // One undo step for what one choice changed (Border ▸ None takes a circle's line and its shape).
            let mut edits = Vec::new();
            if border.width != was.width {
                edits.push(Edit::StyleAnnotation { page, index, color: None, opacity: None, width: Some(border.width), endings: None });
            }
            if border.color != was.color {
                edits.push(Edit::BorderColorAnnotation { page, index, color: border.color });
            }
            if border.shape != was.shape {
                edits.push(Edit::BorderShapeAnnotation { page, index, shape: border.shape });
            }
            if edits.len() > 1 {
                app.apply_edit(ui.ctx(), Edit::Batch { label: "Change comment properties".into(), edits });
            } else if let Some(edit) = edits.pop() {
                app.apply_edit(ui.ctx(), edit);
            }
        }
        None => {
            app.fill_text_border = border.width;
            app.fill_text_border_color = border.color;
            app.fill_text_border_shape = border.shape;
        }
    }
}

/// The Border colour control: a swatch of the border as drawn (`own`, else the text's colour `text`) that opens
/// "Same as text" over the palette. `choice` is `Some(None)` for Same as text, `Some(Some(c))` for a colour; a choice
/// closes the popover.
fn border_colour_control(
    ui: &mut egui::Ui,
    own: Option<Rgb>,
    text: Rgb,
    key: &str,
    recent: &comments::RecentColours,
) -> comments::colours::ColourChoice {
    let mut pick = comments::colours::ColourChoice::default();
    comments::popover_from(
        ui,
        tl!("Border colour"),
        |ui| Swatch::new(tl!("Border colour").to_string(), to_srgba(own.unwrap_or(text))).show(ui).response,
        |ui| {
            let this = comments::border_choice(ui, own, key, recent);
            let done = this.choice.is_some();
            pick.choice = pick.choice.take().or(this.choice);
            pick.request = pick.request.take().or(this.request);
            done
        },
    );
    pick
}

/// The controls of the active comment tool: its border colour (text boxes and callouts), and the quick bar's.
fn comment_controls(ui: &mut egui::Ui, app: &mut MyAppApp, tool: comments::CommentTool) {
    // Text boxes and callouts: the border's own colour, for new ones and the selected one this tool made (not a
    // locked one). With one selected the well shows its colours (Comment Properties may have changed them), else the
    // tool's.
    if tool.has_border_color() {
        let style = app.comment_prefs.style(tool);
        let selected = app.active_ids().and_then(|(index, id)| {
            let (page, annotation) = app.views.get(index)?.session.comments.primary()?;
            let doc = app.session.get(id)?;
            let made = doc.allows_annotation()
                && doc.info.annotations.iter().any(|a| a.page == page && a.index == annotation && !a.locked && comments::made_by(a, tool));
            made.then(|| (page, annotation, doc.comment_props(page, annotation)))
        });
        let (own, text) = match selected.as_ref().and_then(|(.., p)| p.as_ref()) {
            Some(p) => (p.border_color, p.color.unwrap_or(style.color)),
            None => (style.border_color, style.color),
        };
        let pick = border_colour_control(ui, own, text, "hotbar.comment-border-colour", &app.recent_colours);
        if let Some(color) = pick.choice {
            app.comment_prefs.set_border_color(tool, color);
            if let Some((page, annotation, _)) = &selected {
                app.apply_edit(ui.ctx(), Edit::BorderColorAnnotation { page: *page, index: *annotation, color });
            }
        }
        if let Some(request) = pick.request {
            let target = selected.map(|(page, annotation, _)| (page, annotation));
            open_picker(app, request, move |app: &mut MyAppApp, ctx: &egui::Context, picked_colour: Srgba| {
                let color = from_srgba(picked_colour);
                app.comment_prefs.set_border_color(tool, Some(color));
                if let Some((page, annotation)) = target {
                    app.apply_edit(ctx, Edit::BorderColorAnnotation { page, index: annotation, color: Some(color) });
                }
            });
        }
    }
    // The selected comments this tool made take the colour too (locked ones keep theirs).
    let pick = comments::quick_bar_controls(ui, tool, &mut app.comment_prefs, &app.recent_colours);
    if let Some(color) = pick.colour
        && let Some((_, id)) = app.active_ids()
        && app.session.get(id).is_some_and(|doc| doc.allows_annotation())
    {
        app.colour_selection(ui.ctx(), color, |a| comments::made_by(a, tool));
    }
    if let Some(request) = pick.request {
        open_picker(app, request, move |app: &mut MyAppApp, ctx: &egui::Context, picked_colour: Srgba| {
            let color = from_srgba(picked_colour);
            if app.active_ids().and_then(|(_, id)| app.session.get(id)).is_some_and(|doc| doc.allows_annotation()) {
                app.colour_selection(ctx, color, |a| comments::made_by(a, tool));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(bar: &Hotbar) -> Vec<String> {
        buttons(bar).into_iter().map(|button| button.key).collect()
    }

    /// What the editor does to the toolbar: a moved button stays where it was put when others come and go, a button goes
    /// with its last tool, and adding the tool again brings it back to its place.
    #[test]
    fn the_toolbar_keeps_the_persons_order_as_tools_come_and_go() {
        let mut bar = Hotbar::default();
        let usual = keys(&bar);
        bar.add("page.rotate");
        assert_eq!(keys(&bar).last().map(String::as_str), Some("page.rotate"), "an added command stands last");
        bar.move_to("page.rotate", 0);
        assert_eq!(keys(&bar).first().map(String::as_str), Some("page.rotate"));

        bar.remove("@view.hand_tool", "view.hand_tool");
        assert!(!bar.has("view.hand_tool") && !keys(&bar).contains(&"@view.hand_tool".to_owned()));
        bar.remove("@comment.highlight", "comment.highlight");
        assert!(keys(&bar).contains(&"@comment.highlight".to_owned()), "the group keeps its other tool");
        bar.add("view.hand_tool");
        bar.add("comment.highlight");
        assert_eq!(keys(&bar)[1..], usual, "the tools are back in their places, under the moved button");

        bar.reset();
        assert_eq!(keys(&bar), usual);
    }

    /// An old `hotbar` object keeps its tools and drops its place and size.
    #[test]
    fn hotbar_preferences_round_trip() {
        let old = serde_json::json!({
            "tools": ["comment.freehand_highlight", "comment.ink"],
            "position": [0.0, 0.5], "vertical": true, "button_size": 48.0, "dock": "left", "full_side": true, "placed": true,
        });
        let tools = migrate_legacy(&old);
        assert_eq!(tools, ["comment.freehand_highlight", "comment.ink"]);

        // The list survives a save and a restore, and nothing but the list is saved.
        let mut bar = Hotbar::default();
        bar.set_tools("comment.freehand_highlight,comment.ink").unwrap();
        let saved = serde_json::to_value(&bar).unwrap();
        assert_eq!(saved, serde_json::json!({ "tools": ["comment.freehand_highlight", "comment.ink"] }));
        let restored: Hotbar = serde_json::from_value(old).unwrap();
        assert_eq!(restored.tools, bar.tools, "an old object with the dropped keys still deserializes");

        // The floating bar's options are gone from the control channel.
        let ctx = egui::Context::default();
        let mut app = MyAppApp::for_unit_tests();
        for key in ["hotbar-size", "hotbar-side", "hotbar-full-side"] {
            assert!(app.set_option(&ctx, key, "left").is_err(), "{key} is removed");
        }
        app.set_option(&ctx, "hotbar-tools", "comment.freehand_highlight,comment.ink").unwrap();
        let saved = app.settings_snapshot();
        let mut fresh = MyAppApp::for_unit_tests();
        fresh.apply_settings(&saved);
        assert_eq!(fresh.hotbar.tools, app.hotbar.tools);
    }

    /// Ids the registry no longer has, and duplicates, are dropped on restore; an unknown id given to the control
    /// channel is refused and leaves the list as it was.
    #[test]
    fn hotbar_restore_filters_unknown_tools_and_offscreen_positions() {
        let tools = migrate_legacy(&serde_json::json!({ "tools": ["invalid", "comment.ink", "comment.ink"] }));
        assert_eq!(tools, ["comment.ink"]);

        let mut app = MyAppApp::for_unit_tests();
        app.hotbar.set_tools("comment.ink").unwrap();
        assert!(app.set_option(&egui::Context::default(), "hotbar-tools", "does.not.exist").is_err());
        assert_eq!(app.hotbar.tools, ["comment.ink"]);
    }
}
