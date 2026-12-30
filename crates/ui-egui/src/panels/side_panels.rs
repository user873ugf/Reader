//! The two columns beside the page: unless the person arranges them otherwise, the left one has the page thumbnails and the right one
//! the outline, the comments, the document's other panels, the Tools panel and Notes, which share the window with the page.
//!
//! [`Columns`] is the one record of what is open and how wide it is, with the [`Arrangement`] that says on which side
//! each panel opens and where the buttons stand. A column shows one panel; it opens, closes and takes a width. The framework's dock draws the frames from a workspace made from that record.

use std::sync::Arc;

use craft::behavior::dock::{Action, Layout, Node, Permissions, SplitSize, Workspace};
use craft::behavior::{Axis, IconId};
use craft::keymap::CommandRef;
use craft::theme::ControlSize;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Bind, BodyCx, PlainData, PopupKind, Props as _, Show as _, ShowContainer as _, Trigger};
use craft::ui::docking::{DockConfig, DockPanels, GroupAt, PanelSpec, PanelSpecs};
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::patterns::dock::DockArea;
use craft::ui::primitives::IconSpec;
use egui::Ui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::chrome::functions::Arrangement;
use crate::{LeftPanel, Mode, MyAppApp, RightPanel};

/// A part of the window that opens and closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelId {
    /// The tool panels (All tools, a tool's options), in the right column.
    Tools,
    /// The icon rail at the window's left edge.
    Toolbar,
    /// The page bar above the document: page number, zoom and the reading buttons.
    Navigation,
    /// The page area: the document canvas, always shown.
    Document,
    /// [`RightPanel::Comments`].
    Comments,
    /// [`RightPanel::Bookmarks`].
    Bookmarks,
    /// [`RightPanel::Pages`].
    Pages,
    /// [`RightPanel::Fields`].
    Fields,
    /// [`RightPanel::Layers`].
    Layers,
    /// [`RightPanel::Attachments`].
    Attachments,
    /// [`RightPanel::Signatures`].
    Signatures,
    /// [`RightPanel::Accessibility`].
    Accessibility,
    /// [`RightPanel::Tags`].
    Tags,
    /// [`RightPanel::Search`].
    Search,
    /// [`RightPanel::Compare`].
    Compare,
    /// [`RightPanel::Notes`].
    Notes,
}

/// The panels about the document, in the order the lists of them show.
pub(crate) const LEFT: [PanelId; 11] = [
    PanelId::Bookmarks,
    PanelId::Pages,
    PanelId::Search,
    PanelId::Comments,
    PanelId::Fields,
    PanelId::Layers,
    PanelId::Attachments,
    PanelId::Signatures,
    PanelId::Accessibility,
    PanelId::Tags,
    PanelId::Compare,
];

impl PanelId {
    /// The name `ui.panel` and the panel's toggle command use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Tools => "tools",
            Self::Toolbar => "toolbar",
            Self::Navigation => "navigation",
            Self::Document => "document",
            Self::Comments => "comments",
            Self::Bookmarks => "bookmarks",
            Self::Pages => "pages",
            Self::Fields => "fields",
            Self::Layers => "layers",
            Self::Attachments => "attachments",
            Self::Signatures => "signatures",
            Self::Accessibility => "accessibility",
            Self::Tags => "tags",
            Self::Search => "search",
            Self::Compare => "compare",
            Self::Notes => "notes",
        }
    }

    /// The panel `name` names.
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Tools, Self::Toolbar, Self::Navigation].into_iter().chain(LEFT).chain([Self::Notes]).find(|panel| panel.name() == name)
    }

    /// Whether the panel shows in a column.
    pub(crate) fn is_column(self) -> bool {
        self == Self::Tools || self.side().is_some()
    }

    /// The side panel this is, `None` for Tools, the rail, the page bar and the page.
    pub fn side(self) -> Option<RightPanel> {
        Some(match self {
            Self::Comments => RightPanel::Comments,
            Self::Bookmarks => RightPanel::Bookmarks,
            Self::Pages => RightPanel::Pages,
            Self::Fields => RightPanel::Fields,
            Self::Layers => RightPanel::Layers,
            Self::Attachments => RightPanel::Attachments,
            Self::Signatures => RightPanel::Signatures,
            Self::Accessibility => RightPanel::Accessibility,
            Self::Tags => RightPanel::Tags,
            Self::Search => RightPanel::Search,
            Self::Compare => RightPanel::Compare,
            Self::Notes => RightPanel::Notes,
            Self::Tools | Self::Toolbar | Self::Navigation | Self::Document => return None,
        })
    }
}

impl From<RightPanel> for PanelId {
    /// The panel of side panel `panel`.
    fn from(panel: RightPanel) -> Self {
        match panel {
            RightPanel::Comments => Self::Comments,
            RightPanel::Bookmarks => Self::Bookmarks,
            RightPanel::Pages => Self::Pages,
            RightPanel::Fields => Self::Fields,
            RightPanel::Layers => Self::Layers,
            RightPanel::Attachments => Self::Attachments,
            RightPanel::Signatures => Self::Signatures,
            RightPanel::Accessibility => Self::Accessibility,
            RightPanel::Tags => Self::Tags,
            RightPanel::Search => Self::Search,
            RightPanel::Compare => Self::Compare,
            RightPanel::Notes => Self::Notes,
        }
    }
}

impl From<LeftPanel> for PanelId {
    /// Every left panel is a view of the Tools panel.
    fn from(_: LeftPanel) -> Self {
        Self::Tools
    }
}

/// A column's width before the person drags its edge: room for the longest rows at every window width.
pub(crate) const COLUMN_WIDTH: f32 = 256.0;
/// The notes take half the window beside the book until the person drags the edge between them.
const NOTES_SHARE: f32 = 0.5;
/// The shares that edge can be dragged to.
pub(crate) const NOTES_SHARES: std::ops::RangeInclusive<f32> = 0.05..=0.95;
/// The least width of the notes' column.
const NOTES_LEAST: f32 = 160.0;
/// The least of the page the notes leave.
const BESIDE_NOTES: f32 = 80.0;
/// The version of the rails' first arrangement: the panels have a rail of their own at the right edge.
const RAILS: u8 = 1;
/// The widths a column's edge can be dragged to.
pub(crate) const WIDTHS: std::ops::RangeInclusive<f32> = 200.0..=720.0;
/// The least room both columns leave the page. A window without it shows only the column opened last.
const PAGE_ROOM: f32 = 360.0;

/// A column beside the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Side {
    #[default]
    Left,
    Right,
}

/// Which panels are open beside the page and how wide their columns are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Columns {
    /// The panel in the left column.
    #[serde(deserialize_with = "panel_named")]
    left: Option<PanelId>,
    /// The panel in the right column.
    #[serde(deserialize_with = "panel_named")]
    right: Option<PanelId>,
    /// The left column's width, once the person has set one.
    left_width: Option<f32>,
    /// The right column's width, once the person has set one.
    right_width: Option<f32>,
    /// Whether the icon rail shows.
    rail: bool,
    /// Whether the page bar shows.
    page_bar: bool,
    /// The share of the room for the page and the notes that the notes take.
    notes_share: f32,
    /// The room and the width a running drag gave the notes. The dock ends a drag whose width comes back changed, so it
    /// is handed back as it was until the pointer is let go.
    #[serde(skip)]
    notes_dragged: Option<(f32, f32)>,
    /// The version of the rails the arrangement was saved with: absent before the right rail had the panels.
    #[serde(default)]
    rails: u8,
    /// Where the panels open and the buttons stand.
    pub(crate) arrangement: Arrangement,
    /// The column opened last: the one a narrow window shows.
    #[serde(skip)]
    front: Side,
}

impl Default for Columns {
    fn default() -> Self {
        Columns {
            left: None,
            right: None,
            left_width: None,
            right_width: None,
            rail: true,
            page_bar: true,
            notes_share: NOTES_SHARE,
            notes_dragged: None,
            rails: RAILS,
            arrangement: Arrangement::default(),
            front: Side::Left,
        }
    }
}

/// A saved panel by its name, in either case; anything else is none.
fn panel_named<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<PanelId>, D::Error> {
    let name = Option::<Value>::deserialize(from)?;
    Ok(name.as_ref().and_then(Value::as_str).and_then(|name| PanelId::parse(&name.to_lowercase())))
}

impl Columns {
    /// These columns as settings may state them: a panel is in the column it opens in, and a width within its limits.
    pub(crate) fn checked(mut self) -> Self {
        let width = |width: f32| width.is_finite().then(|| width.clamp(*WIDTHS.start(), *WIDTHS.end()));
        self.arrangement = self.arrangement.checked();
        if self.rails < RAILS {
            self.arrangement = self.arrangement.with_two_rails();
            self.rails = RAILS;
        }
        self.notes_share =
            if self.notes_share.is_finite() { self.notes_share.clamp(*NOTES_SHARES.start(), *NOTES_SHARES.end()) } else { NOTES_SHARE };
        self.left_width = self.left_width.and_then(width);
        self.right_width = self.right_width.and_then(width);
        self.settle();
        self
    }

    /// Moves the open panels to the columns the arrangement gives them; a column keeps its own panel over one that comes
    /// to it.
    fn settle(&mut self) {
        let open = [self.left.take(), self.right.take()].into_iter().flatten().filter(|panel| panel.is_column());
        for panel in open {
            let slot = match self.arrangement.side_of(panel) {
                Side::Left => &mut self.left,
                Side::Right => &mut self.right,
            };
            slot.get_or_insert(panel);
        }
    }

    /// Takes `arrangement` for the panels and the buttons.
    pub(crate) fn arrange(&mut self, arrangement: Arrangement) {
        self.arrangement = arrangement.checked();
        self.settle();
    }

    /// The side panel opened last of those open, Notes only when no other is.
    pub(crate) fn side(&self) -> Option<RightPanel> {
        let columns = if self.front == Side::Left { [self.left, self.right] } else { [self.right, self.left] };
        let open = columns.map(|panel| panel.and_then(PanelId::side));
        open.into_iter().flatten().min_by_key(|panel| *panel == RightPanel::Notes)
    }

    /// Whether `panel` is open.
    pub(crate) fn is_open(&self, panel: PanelId) -> bool {
        match panel {
            PanelId::Toolbar => self.rail,
            PanelId::Navigation => self.page_bar,
            PanelId::Document => true,
            panel => self.left == Some(panel) || self.right == Some(panel),
        }
    }

    /// Whether the column `panel` opens in is closed.
    pub(crate) fn is_free_for(&self, panel: PanelId) -> bool {
        let slot = if self.arrangement.side_of(panel) == Side::Left { self.left } else { self.right };
        slot.is_none()
    }

    /// Whether a document may open `panel` by itself: the notes and the tools the person has open stay.
    pub(crate) fn yields_to(&self, panel: PanelId) -> bool {
        let slot = if self.arrangement.side_of(panel) == Side::Left { self.left } else { self.right };
        !matches!(slot, Some(PanelId::Tools | PanelId::Notes))
    }

    /// The side panel that `panel` takes the place of when it opens.
    pub(crate) fn in_place_of(&self, panel: PanelId) -> Option<RightPanel> {
        let slot = if self.arrangement.side_of(panel) == Side::Left { self.left } else { self.right };
        slot.and_then(PanelId::side)
    }

    /// Opens or closes `panel`. One that opens takes the place of the other panel of its column.
    pub(crate) fn set_open(&mut self, panel: PanelId, open: bool) {
        match panel {
            PanelId::Toolbar => self.rail = open,
            PanelId::Navigation => self.page_bar = open,
            PanelId::Document => {}
            panel if open => {
                if panel == PanelId::Notes && !self.is_open(panel) {
                    self.halve_notes();
                }
                self.open_on(panel, self.arrangement.side_of(panel));
            }
            panel => {
                for slot in [&mut self.left, &mut self.right].into_iter().filter(|slot| **slot == Some(panel)) {
                    *slot = None;
                }
            }
        }
    }

    /// Opens `panel` in the column of `side`, which it leaves the other for.
    fn open_on(&mut self, panel: PanelId, side: Side) {
        let (slot, other) = match side {
            Side::Left => (&mut self.left, &mut self.right),
            Side::Right => (&mut self.right, &mut self.left),
        };
        *slot = Some(panel);
        if *other == Some(panel) {
            *other = None;
        }
        self.front = side;
    }

    /// Opens `panel` so that `kept` stays open too: across the page from it when they share a column.
    pub(crate) fn open_beside(&mut self, panel: PanelId, kept: PanelId) {
        let own = self.arrangement.side_of(panel);
        let held = if own == Side::Left { self.left } else { self.right };
        let side = match own {
            own if held != Some(kept) => own,
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        };
        self.open_on(panel, side);
    }

    /// The panels to draw in the left and right columns of a window with `room` for them and the page. Read mode and
    /// the pages' other views keep the Tools panel (`tools`) or the side panels (`sides`) away.
    fn shown(&self, room: f32, sides: bool, tools: bool) -> (Option<PanelId>, Option<PanelId>) {
        let shows = |panel: &PanelId| if *panel == PanelId::Tools { tools } else { sides };
        let (left, right) = (self.left.filter(shows), self.right.filter(shows));
        let widths: f32 = [(left, Side::Left), (right, Side::Right)].into_iter().filter_map(|(panel, side)| Some(self.least(panel?, side))).sum();
        if left.is_some() && right.is_some() && room < widths + PAGE_ROOM {
            return if self.front == Side::Left { (left, None) } else { (None, right) };
        }
        (left, right)
    }

    /// The narrowest `panel` stands beside another: the notes give way to the other column, which keeps its width.
    fn least(&self, panel: PanelId, side: Side) -> f32 {
        if panel == PanelId::Notes { NOTES_LEAST } else { self.width(side) }
    }

    /// The width of the notes with `room` for them and the page.
    fn notes_width(&self, room: f32) -> f32 {
        if let Some((_, width)) = self.notes_dragged.filter(|(dragged_in, _)| *dragged_in == room) {
            return width;
        }
        (room * self.notes_share).min(room - BESIDE_NOTES).max(NOTES_LEAST).floor()
    }

    /// The share of the window the notes take beside the page.
    pub(crate) fn notes_share(&self) -> f32 {
        self.notes_share
    }

    /// Gives the notes `share` of the window.
    pub(crate) fn share_notes(&mut self, share: f32) {
        self.notes_share = share.clamp(*NOTES_SHARES.start(), *NOTES_SHARES.end());
    }

    /// The notes take half the window again, as they do each time they open.
    pub(crate) fn halve_notes(&mut self) {
        self.notes_share = NOTES_SHARE;
    }

    fn width(&self, side: Side) -> f32 {
        let set = if side == Side::Left { self.left_width } else { self.right_width };
        set.unwrap_or(COLUMN_WIDTH)
    }

    /// The width `side` is set to, `None` while it follows its content.
    pub(crate) fn set_widths(&self) -> [Option<f32>; 2] {
        [self.left_width, self.right_width]
    }

    /// Lets `side` follow its content (`free`), or holds it at the width it has.
    pub(crate) fn free_width(&mut self, side: Side, free: bool) {
        let width = (!free).then(|| self.width(side));
        *(if side == Side::Left { &mut self.left_width } else { &mut self.right_width }) = width;
    }

    pub(crate) fn set_width(&mut self, side: Side, width: f32) {
        if !width.is_finite() {
            return;
        }
        let width = Some(width.clamp(*WIDTHS.start(), *WIDTHS.end()));
        match side {
            Side::Left => self.left_width = width,
            Side::Right => self.right_width = width,
        }
    }
}

/// The frames the dock draws for the columns: remade only when a panel or a width changes.
#[derive(Default)]
pub(crate) struct Frames {
    made_for: Option<[Option<(PanelId, f32)>; 2]>,
    workspace: Arc<Workspace<PanelId>>,
}

impl Frames {
    fn of(&mut self, columns: [Option<(PanelId, f32)>; 2]) -> Arc<Workspace<PanelId>> {
        if self.made_for != Some(columns) {
            self.workspace = Arc::new(frames(columns));
            self.made_for = Some(columns);
        }
        Arc::clone(&self.workspace)
    }
}

/// The page between its two columns, each a panel and its width.
fn frames([left, right]: [Option<(PanelId, f32)>; 2]) -> Workspace<PanelId> {
    let mut root = Node::tabs(vec![PanelId::Document], 0);
    if let Some((panel, width)) = right {
        root = Node::split(Axis::X, SplitSize::FixedSecond(width), root, Node::tabs(vec![panel], 0));
    }
    if let Some((panel, width)) = left {
        root = Node::split(Axis::X, SplitSize::FixedFirst(width), Node::tabs(vec![panel], 0), root);
    }
    Workspace::new(Layout::new(Some(root), Vec::new()))
}

/// The width a drag of a column's edge gave it, read from the frames as edited.
fn dragged_widths(node: Option<&Node<PanelId>>) -> [Option<f32>; 2] {
    let mut widths = [None, None];
    let mut at = node;
    while let Some(Node::Split { size, first, second, .. }) = at {
        // The left column is the first child of the outer split, and the right one the second of the inner.
        at = match size {
            SplitSize::FixedFirst(width) => {
                widths[0] = Some(*width);
                Some(second)
            }
            SplitSize::FixedSecond(width) => {
                widths[1] = Some(*width);
                Some(first)
            }
            _ => None,
        };
    }
    widths
}

/// What may happen to `panel`: a panel closes and takes a width; nothing moves.
fn permissions(panel: &PanelId) -> Permissions {
    match panel {
        PanelId::Document => Permissions::PROTECTED,
        _ => Permissions::PROTECTED.closable(true).collapses(false).shares_column(false),
    }
}

/// The label of a side panel: its rail button's and its header's.
pub(crate) fn side_label(panel: RightPanel) -> String {
    let title = match panel {
        RightPanel::Comments => "Drawing",
        RightPanel::Bookmarks => "Bookmarks",
        RightPanel::Pages => "Page thumbnails",
        RightPanel::Fields => "Form fields",
        RightPanel::Layers => "Layers",
        RightPanel::Attachments => "Attachments",
        RightPanel::Signatures => "Signatures",
        RightPanel::Accessibility => "Accessibility Checker",
        RightPanel::Tags => "Tags",
        RightPanel::Search => "Search",
        RightPanel::Compare => "Compare",
        RightPanel::Notes => "Notes",
    };
    crate::i18n::t(title).to_owned()
}

/// The icon of a side panel.
pub(crate) fn side_icon(panel: RightPanel) -> &'static str {
    match panel {
        RightPanel::Comments => "brush",
        RightPanel::Bookmarks => "list",
        RightPanel::Pages => "images",
        RightPanel::Fields => "text-cursor-input",
        RightPanel::Layers => "layers",
        RightPanel::Attachments => "paperclip",
        RightPanel::Signatures => "signature",
        RightPanel::Accessibility => "accessibility",
        RightPanel::Tags => "tag",
        RightPanel::Search => "search",
        RightPanel::Compare => "git-compare",
        RightPanel::Notes => "notebook-pen",
    }
}

/// What the frames read of the panels: the app state their headers show, written to the app's [`Tracked`] only when it
/// changed, so an idle pass reads no spec.
///
/// [`Tracked`]: craft::ui::contract::Tracked
#[derive(Clone, Debug, Default, PartialEq, PlainData)]
pub(crate) struct DockSpecs {
    /// The side panels' titles, one a line: they change with the open panels and the language.
    side_titles: String,
    /// The Drawing panel's count of layers, with a document open.
    comments: Option<usize>,
    /// The Tools panel's heading: the tool's name, All tools or Calculation order.
    tools_title: String,
    /// Whether the Tools panel shows its footer bar.
    tools_footer: bool,
    /// The page area's title.
    document_title: String,
}

impl DockSpecs {
    /// The specs' inputs as `app` stands.
    fn of(app: &MyAppApp) -> Self {
        let info = app.active_ids().and_then(|(_, id)| app.session.get(id)).map(|doc| &doc.info);
        let calc_order = app.left == LeftPanel::CalculationOrder;
        let tools_title = if calc_order {
            crate::i18n::t("Calculation order")
        } else {
            // The panel is headed by what it shows: the tool's name, or All tools (production's heading).
            match app.left {
                LeftPanel::Tool(id) => super::catalog::group(id).map_or_else(|| crate::i18n::t("All tools"), |g| crate::i18n::t(g.label)),
                _ => crate::i18n::t("All tools"),
            }
        };
        DockSpecs {
            side_titles: [app.columns.left, app.columns.right]
                .map(|panel| panel.and_then(PanelId::side).map(side_label).unwrap_or_default())
                .join("\n"),
            comments: info.map(super::drawing::count),
            tools_title: tools_title.to_owned(),
            tools_footer: !calc_order && super::tools::has_footer(app),
            document_title: crate::i18n::t("Document").to_owned(),
        }
    }
}

impl PanelSpecs<PanelId> for DockSpecs {
    fn spec(&self, panel: &PanelId) -> PanelSpec {
        let command = CommandRef::with_params("view.panel", json!({ "panel": panel.name() }));
        match panel {
            PanelId::Document | PanelId::Toolbar | PanelId::Navigation => PanelSpec::new(self.document_title.clone()).canvas(),
            PanelId::Tools => {
                let spec = PanelSpec::new(self.tools_title.clone()).command(command);
                if self.tools_footer { spec.footer() } else { spec }
            }
            side => {
                let mut spec = PanelSpec::new(side.side().map(side_label).unwrap_or_default()).command(command);
                if let (PanelId::Comments, Some(count)) = (side, self.comments) {
                    spec = spec.count(count);
                }
                spec
            }
        }
    }

    fn permissions(&self, panel: &PanelId) -> Permissions {
        permissions(panel)
    }
}

/// The panels over the app in one pass.
struct Panels<'a> {
    app: &'a mut MyAppApp,
    /// The panel its close button closed in this pass.
    closed: Option<PanelId>,
}

impl DockPanels<PanelId> for Panels<'_> {
    fn footer(&mut self, panel: &PanelId, ui: &mut Ui, _cx: &mut BodyCx<'_>) {
        if *panel == PanelId::Tools {
            super::tools::footer(self.app, ui);
        }
    }

    fn body(&mut self, panel: &PanelId, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        match panel {
            PanelId::Tools => crate::panels::left_panel(self.app, ui),
            // The page area is its group's `group_view`.
            PanelId::Toolbar | PanelId::Navigation | PanelId::Document => {}
            side => {
                if let Some(side) = side.side() {
                    super::right::panel_body(self.app, ui, cx, side);
                }
            }
        }
    }

    fn group_view(&mut self, panels: &[PanelId], _active: usize, ui: &mut Ui, at: GroupAt, _cx: &mut BodyCx<'_>) -> Option<f32> {
        match at {
            GroupAt::Show(rect) if panels.contains(&PanelId::Document) => {
                document_view(self.app, ui, rect);
                Some(rect.height())
            }
            _ => None,
        }
    }

    /// The panel's own buttons at the header's end, and its close button in the corner. The dock keeps room there for a
    /// handle these fixed columns don't have, so the buttons take that room too.
    fn group_header(&mut self, panels: &[PanelId], active: usize, ui: &mut Ui, _cx: &mut BodyCx<'_>) {
        let Some(panel) = panels.get(active) else { return };
        let (line, column) = (ui.max_rect(), ui.clip_rect());
        // As close to the column's edge as a button may stand: half the room its name has at the other end.
        let end = column.right() - (line.left() - column.left()) * 0.5;
        let room = egui::Rect::from_min_max(egui::pos2(ui.cursor().left(), line.top()), egui::pos2(end.max(line.right()), line.bottom()));
        let mut end =
            ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::right_to_left(egui::Align::Center)).id_salt("panel-header-end"));
        let ui = &mut end;
        let name = crate::i18n::fmt(tl!("Close {panel}"), &[("panel", DockSpecs::of(self.app).spec(panel).label.as_str())]);
        if IconButton::new(IconId::new("close")).size(ControlSize::Sm).label(name).show(ui).clicked() {
            self.closed = Some(*panel);
        }
        let rows = self.menu_rows(panel);
        if !rows.is_empty() {
            let more = IconButton::new(IconId::new("more")).size(ControlSize::Sm).label(tl!("Panel Menu")).popup(PopupKind::Menu).show(ui);
            Menu::new(tl!("Panel Menu")).opened_by(&more.response, Trigger::Press).show(ui, |ui, _| {
                for row in rows.iter().cloned() {
                    MenuItem::command(row).show(ui);
                }
            });
        }
        match panel {
            // PLAN: assumed `calc_order_ui::header(ui)` (pdf-forms-w12).
            PanelId::Tools => {
                if self.app.left == LeftPanel::CalculationOrder {
                    crate::calc_order_ui::header(ui);
                } else if crate::organize_panel::showing(self.app) {
                    IconButton::command(IconSpec::svg(IconId::new("chevron_left")), CommandRef::new("tools.all"))
                        .label(crate::commands::control_label("tools.all"))
                        .show(ui);
                } else if (self.app.left == LeftPanel::Tool("edit") && self.app.mode != Mode::Edit)
                    || (self.app.mode == Mode::AllTools && matches!(self.app.left, LeftPanel::Tool(_)))
                {
                    // A tool opened from All tools returns to its list; workspace tabs keep their own panels.
                    IconButton::command(IconSpec::svg(IconId::new("chevron_left")), CommandRef::new("tools.all")).show(ui);
                } else if self.app.left == LeftPanel::AllTools {
                    IconButton::command(IconSpec::svg(IconId::new("maximize_2")), CommandRef::new("tools.expand"))
                        .label(crate::commands::control_label("tools.expand"))
                        .show(ui);
                }
            }
            PanelId::Bookmarks => super::bookmarks::header(self.app, ui),
            _ => {}
        }
    }
}

impl Panels<'_> {
    /// The commands of `panel`'s menu.
    fn menu_rows(&self, panel: &PanelId) -> Vec<CommandRef> {
        let ids = match panel {
            PanelId::Pages => super::pages::MENU,
            PanelId::Layers => super::layers::menu_rows(self.app),
            PanelId::Bookmarks => super::bookmarks::MENU,
            PanelId::Comments => super::drawing::MENU,
            _ => &[],
        };
        ids.iter().map(|id| CommandRef::new(*id)).collect()
    }
}

/// The document panel's view in `rect`: the active document alone on black in full screen, the OCR Verify screen
/// (its four panes under the window's tabs, menus and toolbar, which stay, #6485), the expanded All tools view, or
/// the page area.
fn document_view(app: &mut MyAppApp, ui: &mut Ui, rect: egui::Rect) {
    app.settle_document_view();
    if app.full_screen_document() {
        ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
        if let Some(i) = app.active {
            match crate::compare_ui::side_by_side(app, i) {
                Some((old, new)) => crate::compare_ui::compare_area(app, old, new, ui),
                None => crate::canvas::document_area(app, i, ui),
            }
        }
    } else if app.ocr_verify.open {
        crate::ocr_verify::show(app, ui);
    } else if app.mode == Mode::AllTools && app.all_tools_full && !app.hidden_interface().window_ui {
        crate::all_tools_ui::show(app, ui);
    } else {
        crate::panes::page_area(app, ui);
        bring_back_buttons(app, ui, rect);
    }
}

/// Draws the columns and the page between them.
pub fn dock(app: &mut MyAppApp, ui: &mut Ui) {
    let active = app.active.is_some();
    // The expanded All tools view takes the pages' place and the columns' too.
    let expanded = app.mode == Mode::AllTools && app.all_tools_full;
    // Full screen shows the document alone, and a document can hide the panels around it in its tab (ISO 32000-2
    // Table 147); the tab strip stays, and a command brings the rest back (`viewer_prefs`).
    let bare = app.full_screen_document() || app.hidden_interface().window_ui || expanded;
    let tools = !bare && app.mode != Mode::Read;
    let room = ui.available_width();
    let (left, right) = app.columns.shown(room, active && !bare, tools);
    let specs = DockSpecs::of(app);
    if *app.dock_specs != specs {
        *app.dock_specs = specs;
    }
    // The Tools column fits its longest translated row until the person sets its width.
    let width = |side, set: Option<f32>, panel| match (set, panel) {
        (None, Some(PanelId::Tools)) => super::tools::all_tools_width(ui).clamp(COLUMN_WIDTH, *WIDTHS.end()),
        _ => app.columns.width(side),
    };
    let mut widths = [width(Side::Left, app.columns.left_width, left), width(Side::Right, app.columns.right_width, right)];
    // The notes share the window with the book, in the room the other column leaves.
    let notes = [left, right].map(|panel| panel == Some(PanelId::Notes));
    let beside = match notes {
        [true, _] => room - right.map_or(0.0, |_| widths[1]),
        _ => room - left.map_or(0.0, |_| widths[0]),
    };
    if !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
        app.columns.notes_dragged = None;
    }
    for (width, _) in widths.iter_mut().zip(notes).filter(|(_, notes)| *notes) {
        *width = app.columns.notes_width(beside);
    }
    let [left_width, right_width] = widths;
    let workspace = app.frames.of([left.map(|panel| (panel, left_width)), right.map(|panel| (panel, right_width))]);
    let inset = app.notice_inset;
    // The specs leave the app while its panels borrow it, and come back with their revision.
    let specs = std::mem::take(&mut app.dock_specs);
    let mut panels = Panels { app: &mut *app, closed: None };
    let config = DockConfig::default()
        .native_windows(false)
        .titled_headers(true)
        .tab_close_buttons(false)
        .close_menu_items(false)
        .maximize_item(false)
        .close_others_item(false)
        .float_on_empty_drop(false);
    let output = DockArea::new("Panels", Bind::given(Arc::clone(&workspace)), &specs, &mut panels, config).top_inset(inset).show(ui);
    let closed = panels.closed;
    app.dock_specs = specs;
    if let Some(edited) = output.edit.value() {
        let before = dragged_widths(workspace.layout().root.as_ref());
        let after = dragged_widths(edited.layout().root.as_ref());
        for (side, notes, before, after) in [(Side::Left, notes[0], before[0], after[0]), (Side::Right, notes[1], before[1], after[1])] {
            let Some(width) = after.filter(|_| after != before) else { continue };
            if notes {
                app.columns.share_notes(width / beside.max(1.0));
                app.columns.notes_dragged = Some((beside, width));
            } else {
                app.columns.set_width(side, width);
            }
        }
    }
    for action in output.actions.into_iter().chain(output.requested) {
        match action {
            Action::Close { panel, .. } | Action::CloseGroup { panel, .. } => match panel.side() {
                Some(side) => close_side_panel(app, side),
                None => set_panel_visible(app, panel, false),
            },
            _ => {}
        }
    }
    match closed.map(|panel| (panel, panel.side())) {
        Some((_, Some(side))) => close_side_panel(app, side),
        Some((panel, None)) => set_panel_visible(app, panel, false),
        None => {}
    }
    if let Some(panel) = app.left_panel() {
        app.last_right = panel;
    }
}

/// The small buttons at the page area's edge that bring back the rail and the page bar while they are hidden.
fn bring_back_buttons(app: &MyAppApp, ui: &mut Ui, rect: egui::Rect) {
    if app.active.is_none() || app.full_screen_document() || app.hidden_interface().window_ui {
        return;
    }
    let side = craft::ui::runtime::env::Env::of(ui).tokens.size.control.md;
    let mut at = rect.left_top();
    for (hidden, icon, command) in
        [(!app.columns.rail, "panel-left", crate::menus::RAIL), (!app.columns.page_bar, "panel-top", crate::menus::PAGE_BAR)]
    {
        if hidden {
            IconButton::command(IconId::new(icon), command).show_at(ui, egui::Rect::from_min_size(at, egui::Vec2::splat(side)));
            at.x += side;
        }
    }
}

/// What `ui.panel` and `ui.state` report.
pub fn state(app: &MyAppApp) -> Value {
    let columns = &app.columns;
    json!({
        "tools_side": if columns.arrangement.side_of(PanelId::Tools) == Side::Left { "left" } else { "right" },
        "tools_open": columns.is_open(PanelId::Tools),
        "notes_open": columns.is_open(PanelId::Notes),
        "rail_open": columns.rail,
        "page_bar_open": columns.page_bar,
        "side_open": columns.side().is_some(),
        "side_panel": columns.side().map(|r| format!("{r:?}")),
        "arrangement": columns.arrangement,
        "notes_share": columns.notes_share,
        "left_width": columns.width(Side::Left),
        "right_width": columns.width(Side::Right),
    })
}

/// Whether the side panel `panel` is open.
pub(crate) fn panel_shows(app: &MyAppApp, panel: RightPanel) -> bool {
    app.columns.is_open(PanelId::from(panel))
}

/// Closes the side panel `panel` because the person chose to, and remembers the choice.
pub(crate) fn close_side_panel(app: &mut MyAppApp, panel: RightPanel) {
    let before = app.right();
    set_panel_visible(app, PanelId::from(panel), false);
    let after = app.right();
    if after != before {
        app.right_panel_chosen(before, after);
    }
}

/// Opens or closes `panel`. Preparing a form works in two panels, its tools and the list of fields: the list opens
/// across the page from the tools rather than in their place, which would end the preparing.
pub(crate) fn set_panel_visible(app: &mut MyAppApp, panel: PanelId, visible: bool) {
    if visible && panel == PanelId::Fields && matches!(app.left, LeftPanel::Tool("form") | LeftPanel::CalculationOrder) {
        app.columns.open_beside(panel, PanelId::Tools);
        return;
    }
    app.columns.set_open(panel, visible);
}

/// Whether the left panel `panel` is the one the tool panels show and the right column has them open.
pub(crate) fn panel_visible(app: &MyAppApp, panel: LeftPanel) -> bool {
    app.left == panel && app.columns.is_open(PanelId::Tools)
}

/// The side panel in the left column, or the page thumbnails where the person has them open on the right.
fn left_column_panel(app: &MyAppApp) -> Option<RightPanel> {
    let pages = app.columns.is_open(PanelId::Pages).then_some(RightPanel::Pages);
    app.columns.left.and_then(PanelId::side).or(pages)
}

/// Whether the left column is open, on any of its panels.
pub(crate) fn left_sidebar_open(app: &MyAppApp) -> bool {
    left_column_panel(app).is_some()
}

/// Closes the left column when it is open, else opens it on the page thumbnails.
pub(crate) fn toggle_left_sidebar(app: &mut MyAppApp) {
    match left_column_panel(app) {
        Some(panel) => close_side_panel(app, panel),
        None => app.choose_right_panel(Some(RightPanel::Pages)),
    }
}

/// The reply to a request that moves a panel.
pub(crate) const FIXED: &str = "panels have a fixed place: this function no longer exists";

/// `ui.panel {panel, open?}`: opens or closes a panel, the rail (`toolbar`) or the page bar (`navigation`). `side` is
/// the left column's last panel. Requests that moved panels in earlier versions are refused with [`FIXED`], before
/// anything changes.
pub fn command(app: &mut MyAppApp, params: &Value) -> Result<Value, String> {
    let given = |key: &str| params.get(key).filter(|value| !value.is_null());
    if ["edge", "place", "rail_side", "rail_controls"].into_iter().any(|key| given(key).is_some()) {
        return Err(FIXED.into());
    }
    if given("width").is_some() {
        return Err("panel sizes are set by dragging a column's edge".into());
    }
    const NAMES: &str = "panel must be \"tools\", \"toolbar\", \"navigation\", \"side\" or a side panel's name";
    let panel = match given("panel").and_then(Value::as_str).ok_or(NAMES)? {
        "side" => PanelId::from(app.last_right),
        name => PanelId::parse(name).ok_or(NAMES)?,
    };
    let open = given("open").map(|open| open.as_bool().ok_or("open must be a boolean")).transpose()?;
    if let Some(open) = open {
        set_panel_visible(app, panel, open);
    }
    Ok(json!({ "side_panels": state(app) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_column_shows_one_panel() {
        let mut columns = Columns::default();
        assert_eq!(columns.shown(2000.0, true, true), (None, None), "both columns start closed");
        columns.set_open(PanelId::Pages, true);
        columns.set_open(PanelId::Comments, true);
        columns.set_open(PanelId::Tools, true);
        columns.set_open(PanelId::Notes, true);
        assert_eq!(columns.shown(2000.0, true, true), (Some(PanelId::Pages), Some(PanelId::Notes)));
        assert!(!columns.is_open(PanelId::Comments) && !columns.is_open(PanelId::Tools));
        // Closing a panel that is not the open one closes nothing.
        columns.set_open(PanelId::Comments, false);
        columns.set_open(PanelId::Tools, false);
        assert_eq!(columns.shown(2000.0, true, true), (Some(PanelId::Pages), Some(PanelId::Notes)));
    }

    /// Two panels of one column that work together stand on both sides of the page, and each closes from there.
    #[test]
    fn a_panel_opens_across_the_page_from_the_one_it_works_with() {
        let mut columns = Columns::default();
        columns.set_open(PanelId::Tools, true);
        columns.open_beside(PanelId::Fields, PanelId::Tools);
        assert_eq!(columns.shown(2000.0, true, true), (Some(PanelId::Fields), Some(PanelId::Tools)));
        columns.set_open(PanelId::Fields, false);
        assert_eq!(columns.shown(2000.0, true, true), (None, Some(PanelId::Tools)));
        // Without the other there it has its own column, never both.
        columns.open_beside(PanelId::Fields, PanelId::Notes);
        assert_eq!(columns.shown(2000.0, true, true), (None, Some(PanelId::Fields)));
    }

    #[test]
    fn a_narrow_window_shows_the_column_opened_last() {
        let mut columns = Columns::default();
        columns.set_open(PanelId::Tools, true);
        columns.set_open(PanelId::Pages, true);
        assert_eq!(columns.shown(600.0, true, true), (Some(PanelId::Pages), None));
        columns.set_open(PanelId::Notes, true);
        assert_eq!(columns.shown(600.0, true, true), (None, Some(PanelId::Notes)));
        // Both come back with the room.
        assert_eq!(columns.shown(2000.0, true, true), (Some(PanelId::Pages), Some(PanelId::Notes)));
    }

    #[test]
    fn hostile_saved_columns_are_read_within_limits() {
        let saved = json!({
            "left": "Notes", "right": "tools", "left_width": 1e30, "right_width": -5.0,
            "arrangement": { "left": ["pages", "pages", "nonsense", 5], "top": "none", "right_panels": ["document"] },
        });
        let columns = serde_json::from_value::<Columns>(saved).unwrap().checked();
        assert!(columns.left.is_none_or(|panel| columns.arrangement.side_of(panel) == Side::Left));
        assert!(WIDTHS.contains(&columns.width(Side::Left)) && WIDTHS.contains(&columns.width(Side::Right)));
        for columns in [[None, None], [Some((PanelId::Pages, 300.0)), None], [Some((PanelId::Pages, 300.0)), Some((PanelId::Tools, 300.0))]] {
            assert!(frames(columns).layout().validate().is_ok());
        }
    }
}
