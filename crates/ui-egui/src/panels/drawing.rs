//! The Drawing panel: what is drawn and marked on the document's pages, as layers. The front one comes first; an eye hides a
//! layer, a lock keeps it as it is, a drag or the menu changes its place, and groups keep layers together.

pub(crate) mod model;

use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, GesturePhase, IconId, ItemSource, Selection};
use craft::keymap::CommandRef;
use craft::ui::buttons::IconButton;
use craft::ui::choice::Swatch;
use craft::ui::contract::{
    Bind, CollectionEvent, ColumnSpec, ListDrag, Props as _, ReorderMove, ReorderRule, SelectMode, Show as _, ShowCollection as _,
    ShowContainer as _, ToggleColumn, request_rename,
};
use craft::ui::display::Divider;
use craft::ui::form::SliderField;
use craft::ui::list::{HueTarget, List, ListRow, RowInk, ToggleCell};
use craft::ui::menu::{Menu, MenuItem, PanelRow};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::Label;
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::style::DataColor;
use myapp_engine::{CommentProps, Document, Edit, Rgb};
use myapp_render::{Annotation, DocInfo};

use super::right::PanelResult;
use super::{MyAppApp, Nav, empty_state};
use crate::canvas::DocView;
use crate::comment_props::{PropsDraft, edits as look_edits};
use crate::comments::{self, CommentView, MAX_LINE_WIDTH, RecentColours, is_drawing, kind_label, palette, popover_from, to_srgba};
pub(crate) use model::LayerKey;
use model::{PageLayers, Row, Step, one_step};

const EYE: ColumnKey = ColumnKey::new("eye");
const LOCK: ColumnKey = ColumnKey::new("lock");
const NAME: ColumnKey = ColumnKey::new("name");
/// The least opacity a drawing takes here, in percent: a drawing nobody can see is hidden with its eye instead.
const LEAST_OPACITY: f64 = 10.0;

/// The number the panel's header shows.
pub(crate) fn count(info: &DocInfo) -> usize {
    info.annotations.iter().filter(|a| is_drawing(a)).count()
}

/// The rows of the panel's own menu.
pub(super) fn menu_rows() -> Vec<PanelRow> {
    ["comment.hide_all", "comment.flatten"].into_iter().map(|id| PanelRow::Command(CommandRef::new(id))).collect()
}

/// A drawing's name: the one it was given, the words of a text box, or what it is.
fn name(a: &Annotation) -> String {
    /// The most characters of a text shown as its name.
    const WORDS: usize = 40;
    let words = || {
        let text = a.contents.as_deref().filter(|_| a.subtype == "FreeText")?;
        let line = text.lines().find(|line| !line.trim().is_empty())?;
        Some(line.trim().chars().take(WORDS).collect::<String>())
    };
    a.layer.clone().or_else(words).unwrap_or_else(|| tl!(kind_label(a)).to_owned())
}

fn icon(a: &Annotation) -> &'static str {
    match comments::tool_for(a) {
        Some(tool) => tool.icon(),
        None if a.subtype == "Stamp" => "stamp",
        None if a.fill_sign && a.subtype == "Ink" => "signature",
        None => "type",
    }
}

/// The rows as the list reads them.
struct Rows<'a> {
    rows: &'a [Row],
    pages: &'a [PageLayers<'a>],
    info: &'a DocInfo,
}

impl Rows<'_> {
    /// The layers a row stands for.
    fn under(&self, key: &LayerKey) -> Vec<&Annotation> {
        self.pages.iter().find(|p| p.page == key.page()).map(|p| p.under(key)).unwrap_or_default()
    }

    fn label(&self, key: &LayerKey) -> String {
        match key {
            LayerKey::Page(page) => {
                let label = self.info.pages.get(*page).map_or_else(|| (page + 1).to_string(), |p| p.label.clone());
                crate::i18n::fmt(tl!("Page {n}"), &[("n", &label)])
            }
            LayerKey::Group(_, name) => name.clone(),
            LayerKey::Layer(..) => self.under(key).first().map(|a| name(a)).unwrap_or_default(),
        }
    }

    fn shown(&self, key: &LayerKey) -> bool {
        self.under(key).iter().any(|a| !a.hidden)
    }

    fn locked(&self, key: &LayerKey) -> bool {
        self.under(key).iter().all(|a| a.locked)
    }
}

impl DisplayOrder<LayerKey> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn key(&self, at: usize) -> LayerKey {
        self.rows.get(at).map_or(LayerKey::Page(usize::MAX), |row| row.key.clone())
    }
    fn depth(&self, at: usize) -> usize {
        self.rows.get(at).map_or(0, |row| row.depth)
    }
    fn has_children(&self, at: usize) -> bool {
        self.rows.get(at).is_some_and(|row| !matches!(row.key, LayerKey::Layer(..)))
    }
    fn open(&self, at: usize) -> bool {
        self.rows.get(at).is_some_and(|row| row.open)
    }
    fn text(&self, at: usize) -> Option<std::borrow::Cow<'_, str>> {
        self.rows.get(at).map(|row| std::borrow::Cow::Owned(self.label(&row.key)))
    }
}

impl ItemSource<LayerKey> for Rows<'_> {
    fn toggled(&self, at: usize, column: &ColumnKey) -> bool {
        self.rows.get(at).is_some_and(|row| if *column == EYE { self.shown(&row.key) } else { self.locked(&row.key) })
    }
}

/// What a pass of the panel asks for.
#[derive(Default)]
struct Asked {
    edit: Option<Edit>,
    nav: Option<Nav>,
    colour: Option<Rgb>,
    picker: Option<ColorRequest>,
    copy: bool,
}

/// The panel's body.
pub(super) fn body(app: &mut MyAppApp, ui: &mut egui::Ui) -> PanelResult {
    let mut result = PanelResult::default();
    let Some((index, id)) = app.active_ids() else { return result };
    let mut asked = Asked::default();
    {
        let Some(doc) = app.session.get(id) else { return result };
        let Some(view) = app.views.get_mut(index) else { return result };
        let pages = model::pages(&doc.info);
        if pages.is_empty() {
            empty_state(ui, "pencil", tl!("What you draw or mark on a page shows here as a layer."));
            return result;
        }
        let allowed = doc.allows_annotation() && doc.read_only_reason.is_none();
        reveal_selected(&mut view.session.comments, &pages);
        look_bar(ui, doc, view, &pages, allowed, &app.recent_colours, &mut asked);
        layers(ui, doc, view, &pages, allowed, &mut asked);
    }
    if let Some(colour) = asked.colour {
        app.colour_selected_comments(ui.ctx(), colour);
    }
    if let Some(request) = asked.picker {
        app.open_colour_picker(crate::colour_picker::PickerHost::App, request, |app: &mut MyAppApp, ctx: &egui::Context, colour| {
            let colour = comments::to_rgb(colour);
            app.recent_colours.remember(colour);
            app.colour_selected_comments(ctx, colour);
        });
    }
    if asked.copy {
        app.copy_selected_comments(index);
    }
    result.edit = asked.edit;
    result.nav = asked.nav;
    result
}

/// Unfolds what holds the drawing just selected on the page.
fn reveal_selected(view: &mut CommentView, pages: &[PageLayers<'_>]) {
    if !view.reveal {
        return;
    }
    let Some((page, index)) = view.primary() else { return };
    let layer = pages.iter().find(|p| p.page == page).and_then(|p| p.layers.iter().find(|a| a.index == index));
    view.folded.remove(&LayerKey::Page(page));
    if let Some(group) = layer.and_then(|a| a.layer_group.clone()) {
        view.folded.remove(&LayerKey::Group(page, group));
    }
}

/// The selected layers, as the list shows them.
fn selected<'a>(view: &CommentView, pages: &[PageLayers<'a>]) -> Vec<&'a Annotation> {
    pages.iter().flat_map(|p| p.layers.iter()).filter(|a| view.is_selected((a.page, a.index))).copied().collect()
}

/// The colour, opacity and thickness of the selected layers, and what is done with them, above the list.
fn look_bar(
    ui: &mut egui::Ui,
    doc: &Document,
    view: &mut DocView,
    pages: &[PageLayers<'_>],
    allowed: bool,
    recent: &RecentColours,
    asked: &mut Asked,
) {
    let chosen = selected(&view.session.comments, pages);
    let props = view.session.comments.primary().and_then(|(page, index)| Some((page, index, doc.comment_props(page, index)?)));
    let restyles = allowed && props.as_ref().is_some_and(|(_, _, p)| p.restylable && !p.locked);
    let edits = ui.horizontal(|ui| {
        ui.scope(|ui| {
            if !restyles {
                ui.disable();
            }
            let colour = props.as_ref().and_then(|(_, _, p)| p.color);
            popover_from(
                ui,
                tl!("Colour"),
                |ui| Swatch::new(tl!("Colour"), to_srgba(colour.unwrap_or([0.5; 3]))).show(ui).response,
                |ui| {
                    let pick = palette(ui, tl!("Colour"), colour, "drawing.colour", recent);
                    asked.colour = pick.picked.or(asked.colour);
                    if pick.request.is_some() {
                        asked.picker = pick.request;
                    }
                    false
                },
            );
            let draft = &mut view.session.comments.look_drag;
            let opacity = props.as_ref().map(|(_, _, p)| (p.opacity * 100.0).round());
            let opacity = slider(
                ui,
                Slider { label: tl!("Opacity"), icon: IconId::new("blend"), range: LEAST_OPACITY..=100.0, step: 5.0, unit: "%" },
                opacity,
                draft,
            );
            let least = props.as_ref().map_or(0.5, |(_, _, p)| if p.font_size.is_some() { 0.0 } else { 0.5 });
            let width = props.as_ref().and_then(|(_, _, p)| p.width);
            let width = slider(
                ui,
                Slider { label: tl!("Line thickness"), icon: IconId::new("adjustments"), range: least..=MAX_LINE_WIDTH, step: 0.5, unit: "pt" },
                width,
                draft,
            );
            let Some((page, index, original)) = props.clone() else { return Vec::new() };
            let mut after = original.clone();
            if let Some(percent) = opacity {
                let whole = percent / 100.0;
                after.opacity = whole;
                after.text_opacity = after.text_opacity.map(|_| whole);
                after.fill_opacity = after.fill_opacity.map(|_| whole);
            }
            after.width = width.or(after.width);
            if after == original {
                return Vec::new();
            }
            let others: Vec<(usize, usize, CommentProps)> = chosen
                .iter()
                .filter(|a| (a.page, a.index) != (page, index))
                .filter_map(|a| Some((a.page, a.index, doc.comment_props(a.page, a.index)?)))
                .collect();
            look_edits(&PropsDraft { page, index, original, others }, &after)
        })
        .inner
    });
    let mut edits = edits.inner;
    let mut label = "Change drawing properties";
    ui.horizontal(|ui| {
        let free = chosen.iter().any(|a| !a.locked);
        let button = |ui: &mut egui::Ui, icon: IconId, label: &'static str, enabled: bool| {
            IconButton::new(icon).label(label).enabled(enabled).show(ui).clicked()
        };
        if button(ui, IconId::new("folder-plus"), tl!("Group layers"), allowed && !chosen.is_empty()) {
            (label, edits) = ("Group layers", grouped(&chosen, pages));
        }
        if button(ui, IconId::new("copy-plus"), tl!("Duplicate layers"), allowed && !chosen.is_empty()) {
            (label, edits) = ("Duplicate layers", model::duplicate(&chosen));
        }
        if button(ui, IconId::new("settings-2"), tl!("Properties…"), allowed && !chosen.is_empty()) {
            view.session.comments.props_request = view.session.comments.primary();
        }
        if button(ui, IconId::new("trash-2"), tl!("Delete layers"), allowed && free) {
            (label, edits) = ("Delete drawings", model::delete(&chosen));
            view.session.comments.clear_selection();
        }
    });
    Divider::horizontal().show(ui);
    asked.edit = one_step(label, edits);
}

/// What a [`slider`] sets.
struct Slider {
    label: &'static str,
    icon: IconId,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    unit: &'static str,
}

/// A slider under a button. Its value is reported once it is let go, so a drag is one undo step; `draft` holds it until then.
fn slider(ui: &mut egui::Ui, spec: Slider, value: Option<f64>, draft: &mut Option<f64>) -> Option<f64> {
    let Slider { label, icon, range, step, unit } = spec;
    let mut set = None;
    popover_from(
        ui,
        label,
        |ui| IconButton::new(icon.clone()).label(label).enabled(value.is_some()).show(ui).response,
        |ui| {
            let Some(value) = value else { return true };
            let mut shown = draft.unwrap_or(value);
            let field = SliderField::new(label, Bind::bound(&mut shown), range.clone()).step(step).unit(unit).show(ui);
            if field.edit.events.committed().is_some() {
                *draft = None;
                set = Some(shown).filter(|shown| *shown != value).or(set);
            } else if shown != value {
                *draft = Some(shown);
            }
            false
        },
    );
    set
}

/// The edits that put `chosen` in new groups, one a page.
fn grouped(chosen: &[&Annotation], pages: &[PageLayers<'_>]) -> Vec<Edit> {
    let keys: Vec<LayerKey> = chosen.iter().map(|a| LayerKey::Layer(a.page, a.index)).collect();
    pages.iter().flat_map(|page| page.group(&keys.iter().filter(|key| key.page() == page.page).cloned().collect::<Vec<_>>())).collect()
}

/// The list of the layers with its menu.
fn layers(ui: &mut egui::Ui, doc: &Document, view: &mut DocView, pages: &[PageLayers<'_>], allowed: bool, asked: &mut Asked) {
    let state = &mut view.session.comments;
    let shown = model::rows(pages, &state.folded);
    let rows = Rows { rows: &shown, pages, info: &doc.info };
    let held: Vec<LayerKey> = state.selection().into_iter().map(|(page, index)| LayerKey::Layer(page, index)).collect();
    let lead = held.first().cloned();
    let mut selection = Selection::new(held, lead.clone(), lead.clone());
    let list_id = egui::Id::unique(("drawing-list", doc.id));
    let columns = vec![
        ColumnSpec::toggle(EYE, Label::Empty, ToggleColumn::sweepable()).icon(IconId::new("eye")),
        ColumnSpec::toggle(LOCK, Label::Empty, ToggleColumn::sweepable()).icon(IconId::new("lock")),
        ColumnSpec::new(NAME, Label::Empty, ColumnWidth::fill(1.0)),
    ];
    let lands = |drag: &ListDrag<LayerKey>| drag.keys.iter().all(|key| !matches!(key, LayerKey::Page(_)));
    let mut list = List::<LayerKey>::new(tl!("Layers of the drawings").to_string())
        .id(list_id)
        .header(false)
        .tree(true)
        .select(SelectMode::Multi)
        .selection(Bind::bound(&mut selection))
        .rename(allowed)
        .can_rename(|key| !matches!(key, LayerKey::Page(_)))
        .rename_column(NAME)
        .deletable(allowed)
        .columns(columns);
    if allowed {
        list = list.reorder(ReorderRule::new().into_groups()).accepts(move |drag, _, _| lands(drag));
    }
    if std::mem::take(&mut state.reveal)
        && let Some(lead) = lead
    {
        list = list.reveal(lead);
    }
    let out = list.show_items(ui, &rows, &mut |key, icx| {
        let (on, locked) = (rows.shown(key), rows.locked(key));
        let depth = rows.rows.iter().find(|row| row.key == *key).map_or(0, |row| row.depth);
        let row = ListRow::new(rows.label(key)).layer(true).depth(depth).cells(icx.cells()).state(icx.row.clone());
        let row = row.toggle(ToggleCell::eye(EYE, on)).toggle(ToggleCell::lock(LOCK, locked));
        let row = match key {
            LayerKey::Page(_) | LayerKey::Group(..) => row.strong(true).group(!state.folded.contains(key)),
            LayerKey::Layer(..) => match rows.under(key).first() {
                Some(a) => {
                    let row = row.icon(IconSpec::svg(IconId::new(icon(a))));
                    match a.color {
                        Some(colour) => row.hue(DataColor::new(comments::color32(colour.map(f64::from))), HueTarget::Icon),
                        None => row,
                    }
                }
                None => row,
            },
        };
        if on { row } else { row.ink(RowInk::Dimmed) }
    });

    let mut edits = Vec::new();
    let mut label = "Change layers";
    for event in out.events {
        match event {
            CollectionEvent::Toggle(edit) if allowed => {
                if let Some(cell) = edit.landed() {
                    let under = rows.under(&cell.key);
                    let eye = cell.column == EYE;
                    edits.extend(if eye { model::hide(&under, !cell.on) } else { model::lock(&under, cell.on) });
                    label = if eye { "Show or hide layers" } else { "Lock or unlock layers" };
                }
            }
            CollectionEvent::Selection(_) => asked.nav = choose(state, &rows, &selection, &doc.info),
            CollectionEvent::Open(change) => {
                let every = rows.rows.iter().map(|row| &row.key).filter(|key| !matches!(key, LayerKey::Layer(..)));
                let changed: Vec<LayerKey> = if change.all { every.cloned().collect() } else { vec![change.key] };
                for key in changed {
                    if change.open {
                        state.folded.remove(&key)
                    } else {
                        state.folded.insert(key)
                    };
                }
            }
            CollectionEvent::Rename(edit) if matches!(edit.phase(), Some(GesturePhase::Commit) | None) => {
                if let Some(rename) = edit.value().filter(|rename| rename.name.trim() != rows.label(&rename.key)) {
                    edits.extend(model::rename(&rows.under(&rename.key), &rename.key, &rename.name));
                    label = "Rename group";
                }
            }
            CollectionEvent::Reorder(edit) if matches!(edit.phase(), Some(GesturePhase::Commit) | None) => {
                if let Some(ReorderMove { keys, to, parent, .. }) = edit.value() {
                    edits.extend(model::dropped(pages, &shown, keys, *to, parent.as_ref()).unwrap_or_default());
                    label = "Reorder layers";
                }
            }
            CollectionEvent::Delete(_) if allowed => {
                edits.extend(model::delete(&selected(state, pages)));
                label = "Delete drawings";
                state.clear_selection();
            }
            CollectionEvent::ContextMenu(request) => state.layer_menu = Some(request.key),
            _ => {}
        }
    }
    if let Some(key) = state.layer_menu.clone() {
        let menu = Menu::context(tl!("Layer"), &out.response).show(ui, |ui, _| layer_menu(ui, state, &rows, &key, allowed, list_id, asked));
        if menu.output.closed.is_some() {
            state.layer_menu = None;
        }
    }
    if let Some(edit) = one_step(label, edits) {
        asked.edit = Some(edit);
    }
}

/// Selects on the page what is selected in the list, and says where the view goes.
fn choose(state: &mut CommentView, rows: &Rows<'_>, selection: &Selection<LayerKey>, info: &DocInfo) -> Option<Nav> {
    let lead = selection.lead.as_ref();
    let mut keys: Vec<(usize, usize)> = Vec::new();
    let ordered = lead.into_iter().filter(|lead| selection.items.contains(lead)).chain(selection.items.iter());
    for key in ordered.filter(|key| !matches!(key, LayerKey::Page(_))) {
        keys.extend(rows.under(key).iter().map(|a| (a.page, a.index)));
    }
    if keys.is_empty() {
        state.clear_selection();
        return lead.map(|lead| Nav::Page(lead.page()));
    }
    state.select_keys(&keys);
    let first = rows.under(lead?).first().copied()?.clone();
    let rotation = info.pages.get(first.page).map_or(0, |page| page.rotation);
    Some(Nav::Flash(first.page, first.shown_rect(rotation)))
}

/// The rows of the menu of the layer, group or page at `key`; a selected layer's acts on the whole selection.
fn layer_menu(ui: &mut egui::Ui, state: &mut CommentView, rows: &Rows<'_>, key: &LayerKey, allowed: bool, list: egui::Id, asked: &mut Asked) {
    let on_selected = matches!(key, LayerKey::Layer(page, index) if state.is_selected((*page, *index)));
    let chosen = if on_selected { selected(state, rows.pages) } else { rows.under(key) };
    let whole_page = matches!(key, LayerKey::Page(_));
    let Some(page) = rows.pages.iter().find(|p| p.page == key.page()) else { return };
    let mut picked: Option<(&'static str, Vec<Edit>)> = None;
    let row = |ui: &mut egui::Ui, label: &'static str, enabled: bool| MenuItem::new(label).enabled(enabled).show(ui).ran;
    let any_shown = chosen.iter().any(|a| !a.hidden);
    let all_locked = chosen.iter().all(|a| a.locked);
    if !whole_page {
        if row(ui, tl!("Rename"), allowed) {
            request_rename(ui.ctx(), list, key);
        }
        Menu::submenu_row_enabled(ui, tl!("Arrange"), allowed, |ui, _| {
            for (label, step) in [
                (tl!("Bring to front"), Step::Front),
                (tl!("Bring forward"), Step::Forward),
                (tl!("Send backward"), Step::Backward),
                (tl!("Send to back"), Step::Back),
            ] {
                let edits = page.step(key, step);
                if row(ui, label, !edits.is_empty()) {
                    picked = Some(("Reorder layers", edits));
                }
            }
        });
        if row(ui, tl!("Group layers"), allowed) {
            picked = Some(("Group layers", grouped(&chosen, rows.pages)));
        }
        if row(ui, tl!("Ungroup"), allowed && chosen.iter().any(|a| a.layer_group.is_some())) {
            let keys: Vec<LayerKey> = match key {
                LayerKey::Layer(..) => chosen.iter().map(|a| LayerKey::Layer(a.page, a.index)).collect(),
                group => vec![group.clone()],
            };
            let of = |page: &PageLayers<'_>| page.ungroup(&keys.iter().filter(|key| key.page() == page.page).cloned().collect::<Vec<_>>());
            picked = Some(("Ungroup layers", rows.pages.iter().flat_map(of).collect()));
        }
        if row(ui, tl!("Duplicate"), allowed) {
            picked = Some(("Duplicate layers", model::duplicate(&chosen)));
        }
        if row(ui, tl!("Copy"), true) {
            state.select_keys(&chosen.iter().map(|a| (a.page, a.index)).collect::<Vec<_>>());
            asked.copy = true;
        }
        Divider::horizontal().show(ui);
    }
    if row(ui, if any_shown { tl!("Hide") } else { tl!("Show") }, allowed) {
        picked = Some(("Show or hide layers", model::hide(&chosen, any_shown)));
    }
    if row(ui, if all_locked { tl!("Unlock") } else { tl!("Lock") }, allowed) {
        picked = Some(("Lock or unlock layers", model::lock(&chosen, !all_locked)));
    }
    if let LayerKey::Layer(page, index) = key {
        if row(ui, tl!("Properties…"), allowed) {
            state.props_request = Some((*page, *index));
        }
        if chosen.first().is_some_and(|a| comments::defaultable(a)) && row(ui, tl!("Make Current Properties Default"), true) {
            state.default_request = Some((*page, *index));
        }
    }
    if row(ui, tl!("Delete"), allowed && !all_locked) {
        picked = Some(("Delete drawings", model::delete(&chosen)));
        state.clear_selection();
    }
    if let Some((label, edits)) = picked {
        asked.edit = one_step(label, edits);
    }
}
