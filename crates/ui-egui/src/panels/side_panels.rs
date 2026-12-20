//! The dock around the page: the Tools panel, the toolbar rail and the eleven side panels
//! ([`crate::RightPanel`]) as panels of one [`Workspace`], shown by a [`DockArea`].
//!
//! The workspace is the one record of which panels are open and where they sit. Settings written
//! by earlier versions (`side_panels`, `docking`) are read once by [`migrate`].

use std::collections::BTreeSet;
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use craft::automation::dock as dock_rpc;
use craft::behavior::dock::{
    Action, Column, DockEdge, DockError, DockPlacement, Floating, Group, Layout, Node, PanelPlace, PanelState, Permissions, SplitSize, Target,
    Workspace, node_at,
};
use craft::behavior::{Axis, DockSide, IconId};
use craft::keymap::CommandRef;
use craft::ui::buttons::IconButton;
use craft::ui::contract::{Bind, BodyCx, PlainData, Props as _, Show as _, SizeLimits};
use craft::ui::docking::{DockConfig, DockGrid, DockPanels, DockSizes, GroupAt, HidePanels, IconicMode, PanelKey, PanelSpec, PanelSpecs};
use craft::ui::menu::PanelRow;
use craft::ui::patterns::dock::DockArea;
use craft::ui::primitives::IconSpec;
use egui::Ui;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{LeftPanel, Mode, MyAppApp, RightPanel};

/// Deepest split tree the old layout migration walks; the old renderer allowed far fewer.
const MAX_DEPTH: usize = 32;

/// A panel of the dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelId {
    /// The tool panels (All tools, a tool's options).
    Tools,
    /// The rail of panel buttons and page navigation.
    Toolbar,
    /// The page navigation controls (page number, page stepping, zoom, fit, rotation, page display): a column when
    /// docked at a side, a bar when docked above or below the page or floating wide.
    Navigation,
    /// The page area: the document canvas, which no action closes or moves.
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

/// The side panels of the left sidebar, in its tab order: the page thumbnails and the outline (bookmarks). The rest
/// of [`SIDE`] stay in the rail.
const SIDEBAR: [PanelId; 2] = [PanelId::Pages, PanelId::Bookmarks];

/// The side panels, in the order the rail lists them.
const SIDE: [PanelId; 12] = [
    PanelId::Comments,
    PanelId::Bookmarks,
    PanelId::Pages,
    PanelId::Fields,
    PanelId::Layers,
    PanelId::Attachments,
    PanelId::Signatures,
    PanelId::Accessibility,
    PanelId::Tags,
    PanelId::Search,
    PanelId::Compare,
    PanelId::Notes,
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
        [Self::Tools, Self::Toolbar, Self::Navigation].into_iter().chain(SIDE).find(|panel| panel.name() == name)
    }

    /// The side panel this is, `None` for Tools and the toolbar.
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

/// What may happen to `panel`. Tools and the toolbar never collapse to icons and never share their column; the page
/// area is protected; every other panel may close.
fn permissions(panel: &PanelId) -> Permissions {
    match panel {
        PanelId::Document => Permissions::PROTECTED,
        PanelId::Tools | PanelId::Toolbar | PanelId::Navigation => Permissions::ALL.collapses(false).shares_column(false),
        _ => Permissions::ALL,
    }
}

/// The edge of the rail's dock; the rail is on the start or the end side, never above or below.
fn rail_edge(side: DockSide) -> DockEdge {
    if side == DockSide::Start { DockEdge::Start } else { DockEdge::End }
}

/// Share of the window the start dock takes.
const START_SHARE: f32 = 0.2;
/// Share of the rest the page area takes beside the end dock.
const PAGE_SHARE: f32 = 0.8;

/// The Tools pane's default width: production's 272 points at every window width (the framework's Format text row keeps the
/// size field readable in it).
pub(crate) const TOOLS_WIDTH: f32 = 272.0;
/// How far past the Tools pane the floating toolbar starts. Production's quick bar stood 14 points into a narrow margin
/// and was 46 points wide, so its page-side edge was 60 points into the page area (which starts 3 points past the pane,
/// after the splitter); the rail is 52 points wide, so it starts 10 points past the pane to end just inside that edge
/// and leave the page's margin beyond it to the page.
const TOOLBAR_INSET: f32 = 10.0;

/// How far below the top of the page area the floating toolbar starts, and how far it keeps from a page navigation bar.
const TOOLBAR_TOP: f32 = 14.0;

/// The arrangement of a new install: the left sidebar (page thumbnails and outline, folded to its icons) and Tools at
/// the start edge, the side-panel rail and the page navigation column at the window edge, and the toolbar floating at
/// the start of the page area. The side panels form one collapsed group.
pub fn default_workspace(rail_side: DockSide) -> Workspace<PanelId> {
    let single = |panel| Column::new(vec![Group::new(vec![panel], 0)]);
    // The rail is one tool column wide: its column keeps the toolbar's grid, never the theme's column width.
    // The Tools pane opens at production's width (272 points, the old `TOOLS_WIDTH`), not the theme's column width.
    let (tools, toolbar) = (single(PanelId::Tools).with_width(TOOLS_WIDTH), single(PanelId::Toolbar).with_steps(1));
    let rail: Vec<PanelId> = SIDE.into_iter().filter(|panel| !SIDEBAR.contains(panel)).collect();
    let side = Column::new(vec![Group::new(rail, 0)]).with_iconic(true);
    // The left sidebar (page thumbnails and outline) starts folded to its icons at the window's start edge.
    let sidebar = Column::new(vec![Group::new(SIDEBAR.to_vec(), 0)]).with_iconic(true);
    // The page navigation column stands at the window edge beyond the rail; it moves like any panel.
    let navigation = single(PanelId::Navigation).with_steps(1);
    let (start, end) = if rail_edge(rail_side) == DockEdge::Start {
        (vec![navigation, side, sidebar, tools], Vec::new())
    } else {
        (vec![sidebar, tools], vec![navigation, side])
    };
    let page = Node::split(Axis::X, SplitSize::Ratio(PAGE_SHARE), Node::tabs(vec![PanelId::Document], 0), Node::dock(DockEdge::End, end));
    let root = Node::split(Axis::X, SplitSize::Ratio(START_SHARE), Node::dock(DockEdge::Start, start), page);
    let rect = egui::Rect::from_min_size(egui::pos2(TOOLS_WIDTH + TOOLBAR_INSET, TOOLBAR_TOP), egui::vec2(48.0, 400.0));
    let floating = Floating::new(1, toolbar, rect);
    Workspace::new(Layout::new(Some(root), vec![floating]))
}

/// The floating quick toolbar sits in the left margin of the page area, as production's does. The page area starts where
/// the Tools pane ends, so the toolbar moves by the pane's width when the pane closes and opens, and stays clear of the
/// page text. A toolbar the user has dragged elsewhere (not in the strip the pane's edge defines) stays where it is.
fn keep_toolbar_in_the_margin(app: &mut MyAppApp) {
    let open = app.dock.layout().contains(&PanelId::Tools);
    if open == app.toolbar_tools_open {
        return;
    }
    app.toolbar_tools_open = open;
    let Some(rect) = toolbar_rect(&app.dock) else { return };
    let x = rect.min.x;
    let target = if open {
        (x < app.default_tools_width).then_some(x + app.default_tools_width)
    } else {
        (x >= app.default_tools_width).then_some((x - app.default_tools_width).max(0.0))
    };
    if let Some(x) = target.filter(|x| x.is_finite()) {
        move_toolbar(app, rect.translate(egui::vec2(x - rect.min.x, 0.0)));
    }
}

/// How far past the page area's left edge the floating toolbar may start and still count as in its margin.
const TOOLBAR_MARGIN: f32 = 2.0 * TOOLBAR_INSET;

/// How far left of the page area a toolbar in its first place may start: the folded left sidebar's width, with room.
const TOOLBAR_BEHIND: f32 = 80.0;

/// Keeps the floating toolbar in the page area's margin when that area's left edge moves: the left sidebar opening or
/// folding, a column dragged wider. A toolbar in its first place that the folded sidebar pushed behind the Tools pane
/// moves out to the margin too. A toolbar the user dragged elsewhere stays where it is.
fn toolbar_follows_the_page_area(app: &mut MyAppApp) {
    let Some(now) = app.page_area_shown.take() else { return };
    let before = app.page_area_left.replace(now);
    let Some(rect) = toolbar_rect(&app.dock) else { return };
    let in_margin = |left: f32| (-1.0..=TOOLBAR_MARGIN).contains(&(rect.left() - left));
    if in_margin(now) {
        return;
    }
    let to = match before {
        Some(before) if in_margin(before) => rect.left() + now - before,
        None if rect.left() < now && rect.left() > now - TOOLBAR_BEHIND => now + TOOLBAR_INSET,
        _ => return,
    };
    move_toolbar(app, rect.translate(egui::vec2(to - rect.left(), 0.0)));
}

/// The floating toolbar's window rect, `None` when the toolbar is docked or closed.
fn toolbar_rect(workspace: &Workspace<PanelId>) -> Option<egui::Rect> {
    workspace.layout().floating.iter().find(|window| window.contains(&PanelId::Toolbar)).map(|window| window.rect)
}

/// Moves the floating toolbar's window to `rect`. A refused move (a locked layout) leaves it where it is.
fn move_toolbar(app: &mut MyAppApp, rect: egui::Rect) {
    drop(Arc::make_mut(&mut app.dock).apply(Action::move_floating(PanelId::Toolbar, rect), false, permissions));
}

/// Older workspaces stored a width in points. Fit it to whole toolbar cells, including the one-cell minimum.
fn restore_toolbar_steps(app: &mut MyAppApp, ui: &Ui) {
    let layout = app.dock.layout();
    let Some(place) = layout.place(&PanelId::Toolbar) else { return };
    let Some(column) = layout.column(&place).filter(|column| column.steps.is_none()) else { return };
    let width = match place {
        PanelPlace::Floating { window, .. } => layout.floating.get(window).map(|window| window.rect.width()),
        _ => column.width,
    };
    let grid = DockGrid::rail(crate::hotbar::rail_cells(app)).resolved(&DockSizes::of_scope(ui));
    let steps = grid.steps_within(width.unwrap_or_default());
    drop(Arc::make_mut(&mut app.dock).apply(Action::set_column_steps(PanelId::Toolbar, steps), false, permissions));
}

/// Home fits the localized tool list. An open document also needs room for the editing controls
/// that share this dock, so switching tools keeps both the controls and the page in place.
fn fit_tools_to_window(app: &mut MyAppApp, ui: &Ui) {
    let list_width = super::tools::all_tools_width(ui, app.all_tools_expanded);
    let width = if app.active.is_some() { list_width.max(TOOLS_WIDTH) } else { list_width };
    let previous = app.default_tools_width;
    if (width - previous).abs() < 1.0 {
        return;
    }
    let Some(edge) = edge_of(&app.dock, PanelId::Tools) else { return };
    let column_width = dock_columns(&app.dock, edge).iter().find(|col| col.panels().any(|p| *p == PanelId::Tools)).and_then(|col| col.width);
    if column_width.is_some_and(|current| (current - width).abs() < 1.0) {
        app.default_tools_width = width;
        return;
    }
    if column_width.is_some_and(|current| (current - previous).abs() >= 1.0) {
        return;
    }
    if Arc::make_mut(&mut app.dock).apply(Action::resize_column(PanelId::Tools, width), false, permissions).is_ok() {
        app.default_tools_width = width;
        if app.toolbar_tools_open
            && let Some(rect) = toolbar_rect(&app.dock)
            && (rect.left() - previous - TOOLBAR_INSET).abs() <= 1.0
        {
            move_toolbar(app, rect.translate(egui::vec2(width - previous, 0.0)));
        }
    }
}

/// The window edge whose dock holds `panel`, `None` when it is closed or floating.
fn edge_of(workspace: &Workspace<PanelId>, panel: PanelId) -> Option<DockEdge> {
    let mut pending: Vec<(&Node<PanelId>, usize)> = workspace.layout().root.iter().map(|node| (node, 0)).collect();
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            continue;
        }
        match node {
            Node::Split { first, second, .. } => {
                pending.push((&**first, depth + 1));
                pending.push((&**second, depth + 1));
            }
            Node::Dock { side, columns, .. } if columns.iter().any(|column| column.panels().any(|p| *p == panel)) => {
                return Some(*side);
            }
            _ => {}
        }
    }
    None
}

/// The columns of the dock at `edge`, from the window edge inward; empty when there is no such dock.
fn dock_columns(workspace: &Workspace<PanelId>, edge: DockEdge) -> &[Column<PanelId>] {
    let mut pending: Vec<(&Node<PanelId>, usize)> = workspace.layout().root.iter().map(|node| (node, 0)).collect();
    while let Some((node, depth)) = pending.pop() {
        if depth > MAX_DEPTH {
            continue;
        }
        match node {
            Node::Split { first, second, .. } => {
                pending.push((&**first, depth + 1));
                pending.push((&**second, depth + 1));
            }
            Node::Dock { side, columns, .. } if *side == edge => return columns,
            _ => {}
        }
    }
    &[]
}

/// Where a column moved to the `edge` dock goes: a dock holding columns takes it as a new column of its own (a new
/// dock is refused there), inward of the rail as in the default arrangement, else at the window edge.
fn edge_target(workspace: &Workspace<PanelId>, edge: DockEdge) -> Target<PanelId> {
    let columns = dock_columns(workspace, edge);
    if columns.iter().any(|column| column.panels().any(|p| *p == PanelId::Toolbar)) {
        return Target::at(PanelId::Toolbar, DockPlacement::column(true));
    }
    match columns.first().and_then(|column| column.panels().next()) {
        Some(outer) => Target::at(*outer, DockPlacement::column(false)),
        None => Target::new_dock(edge),
    }
}

fn edge_name(edge: Option<DockEdge>) -> &'static str {
    if edge == Some(DockEdge::End) { "right" } else { "left" }
}

/// The side panel that is open, if any: the front tab of the side panels' expanded column. Collapsed to its icons,
/// the column shows none.
fn open_side(workspace: &Workspace<PanelId>) -> Option<PanelId> {
    SIDE.into_iter().find(|panel| workspace.layout().panel_state(panel) == PanelState::Front)
}

/// Whether a left sidebar panel (Pages, Bookmarks) is open.
pub(crate) fn left_sidebar_open(app: &MyAppApp) -> bool {
    SIDEBAR.iter().any(|panel| app.dock.layout().panel_state(panel) == PanelState::Front)
}

/// Every side panel in front of an expanded column.
fn open_sides(workspace: &Workspace<PanelId>) -> Vec<PanelId> {
    SIDE.into_iter().filter(|panel| workspace.layout().panel_state(panel) == PanelState::Front).collect()
}

/// The label of a side panel, which its icon in the collapsed column and its tab share: production's rail button name.
fn side_label(panel: RightPanel) -> String {
    let title = match panel {
        RightPanel::Comments => "Comments",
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

/// The icon of a side panel's cell in its collapsed column, production's rail icon.
fn side_icon(panel: RightPanel) -> &'static str {
    match panel {
        RightPanel::Comments => "message-square-text",
        RightPanel::Bookmarks => "bookmark",
        RightPanel::Pages => "files",
        RightPanel::Fields => "text-cursor-input",
        RightPanel::Layers => "layers",
        RightPanel::Attachments => "paperclip",
        RightPanel::Signatures => "signature",
        RightPanel::Accessibility => "accessibility",
        RightPanel::Tags => "tag",
        RightPanel::Search => "search",
        RightPanel::Compare => "git-compare",
        RightPanel::Notes => "sticky-note",
    }
}

/// What the dock reads of the panels: the app state their specs show, read from the app before each pass
/// ([`DockSpecs::of`]) and written to the app's [`Tracked`] only when it changed, so an idle pass reads no spec.
#[derive(Clone, Debug, Default, PartialEq, PlainData)]
pub(crate) struct DockSpecs {
    /// The side panels' labels, in [`SIDE`]'s order.
    side_labels: Vec<String>,
    /// The Comments panel's comment count, with a document open.
    comments: Option<usize>,
    /// The Comments panel's reply count caption, when the document has replies.
    replies: Option<String>,
    /// The Tools panel's heading: the tool's name, All tools or Calculation order.
    tools_title: String,
    /// Whether the Tools panel shows its footer bar.
    tools_footer: bool,
    /// The toolbar's title.
    toolbar_title: String,
    /// The number of cells of the toolbar's rail.
    toolbar_cells: usize,
    /// Maximum body height for a toolbar docked across the page. The dock adds its strip allowance.
    toolbar_body_height: Option<f32>,
    /// The page navigation panel's title.
    navigation_title: String,
    /// Maximum body height for the page navigation bar docked across the page: one row of its controls.
    navigation_body_height: Option<f32>,
    /// The page area's title.
    document_title: String,
}

impl DockSpecs {
    /// The specs' inputs as `app` stands.
    fn of(app: &MyAppApp) -> Self {
        let info = app.active_ids().and_then(|(_, id)| app.session.get(id)).map(|doc| &doc.info);
        let replies = info.map(crate::comments_panel::reply_count).filter(|replies| *replies > 0);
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
            side_labels: SIDE.into_iter().filter_map(PanelId::side).map(side_label).collect(),
            comments: info.map(crate::comments_panel::count),
            replies: replies.map(|replies| crate::i18n::trn(crate::i18n::current(), replies as u64, "{n} reply", "{n} replies")),
            tools_title: tools_title.to_owned(),
            tools_footer: !calc_order && super::tools::has_footer(app),
            toolbar_title: tl!("Toolbar").to_string(),
            toolbar_cells: crate::hotbar::rail_cells(app),
            toolbar_body_height: None,
            navigation_title: tl!("Page navigation").to_string(),
            navigation_body_height: None,
            document_title: crate::i18n::t("Document").to_owned(),
        }
    }
}

impl PanelSpecs<PanelId> for DockSpecs {
    fn spec(&self, panel: &PanelId) -> PanelSpec {
        let command = CommandRef::with_params("view.panel", json!({ "panel": panel.name() }));
        match panel {
            PanelId::Toolbar => {
                let spec = crate::hotbar::panel_spec(&self.toolbar_title, self.toolbar_cells);
                match self.toolbar_body_height {
                    Some(height) => spec.limits(SizeLimits::at_most(egui::vec2(SizeLimits::BOUND, height))),
                    None => spec,
                }
            }
            PanelId::Navigation => {
                // One rail cell wide in a side column; one row high across the page.
                let spec = PanelSpec::new(self.navigation_title.clone()).icon(IconSpec::svg(IconId::new("navigation"))).grid(DockGrid::rail(1));
                match self.navigation_body_height {
                    Some(height) => spec.limits(SizeLimits::at_most(egui::vec2(SizeLimits::BOUND, height))),
                    None => spec,
                }
            }
            PanelId::Document => PanelSpec::new(self.document_title.clone()).canvas(),
            PanelId::Tools => {
                let spec = PanelSpec::new(self.tools_title.clone()).command(command);
                if self.tools_footer { spec.footer() } else { spec }
            }
            side => {
                let label = SIDE.iter().position(|p| p == side).and_then(|i| self.side_labels.get(i)).cloned().unwrap_or_default();
                let icon = side.side().map_or("", side_icon);
                let mut spec = PanelSpec::new(label).icon(IconSpec::svg(IconId::new(icon))).command(command);
                if *side == PanelId::Comments {
                    if let Some(count) = self.comments {
                        spec = spec.count(count);
                    }
                    if let Some(replies) = &self.replies {
                        spec = spec.caption(replies.clone());
                    }
                }
                spec
            }
        }
    }

    fn permissions(&self, panel: &PanelId) -> Permissions {
        permissions(panel)
    }
}

/// Reads the specs' inputs from the app, moving the specs' revision only when one changed.
fn refresh_specs(app: &mut MyAppApp, ui: &Ui) {
    let mut specs = DockSpecs::of(app);
    let layout = app.dock.layout();
    if let Some(PanelPlace::Node(path)) = layout.place(&PanelId::Toolbar)
        && let Some((_, parent)) = path.split_last()
        && let Some(Node::Split { axis: Axis::Y, .. }) = layout.root.as_ref().and_then(|root| node_at(root, parent))
    {
        // A top/bottom edge drop starts with a quarter of the page. Cap that frame at the
        // height of the wrapped tools, footer and grip, including for already saved layouts.
        let width = app.hotbar.layout_width.unwrap_or(ui.available_width()).max(1.0);
        let sizes = DockSizes::of_scope(ui);
        let measured = crate::hotbar::measure_rail(app, ui, width);
        specs.toolbar_body_height = Some((measured + sizes.grip - sizes.strip).max(0.0));
    }
    if across_the_page(&app.dock, PanelId::Navigation) {
        specs.navigation_body_height = Some(crate::chrome::view_rail::bar_height(ui, app.navigation_size));
    }
    if *app.dock_specs != specs {
        *app.dock_specs = specs;
    }
}

/// Whether `panel` is docked in a frame above or below the page (a split of rows), not in a side column.
fn across_the_page(workspace: &Workspace<PanelId>, panel: PanelId) -> bool {
    let layout = workspace.layout();
    matches!(layout.place(&panel), Some(PanelPlace::Node(path))
        if path.split_last().is_some_and(|(_, parent)| matches!(layout.root.as_ref().and_then(|root| node_at(root, parent)), Some(Node::Split { axis: Axis::Y, .. }))))
}

/// The dock's panels over the app in one pass.
struct Panels<'a> {
    app: &'a mut MyAppApp,
}

impl DockPanels<PanelId> for Panels<'_> {
    fn footer(&mut self, panel: &PanelId, ui: &mut Ui, _cx: &mut BodyCx<'_>) {
        if *panel == PanelId::Tools {
            super::tools::footer(self.app, ui);
        }
    }

    /// The page navigation folded into the rail of a narrow window ([`folded_navigation`]).
    fn rail_footer(&mut self, _: &PanelId, ui: &mut Ui, _: &mut BodyCx<'_>) {
        crate::chrome::view_rail::show_column(self.app, ui);
    }

    fn body(&mut self, panel: &PanelId, ui: &mut Ui, cx: &mut BodyCx<'_>) {
        match panel {
            PanelId::Tools => crate::panels::left_panel(self.app, ui),
            // The rail, the page navigation and the page area are their groups' `group_view`.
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
            GroupAt::Measure(width) if panels.contains(&PanelId::Toolbar) => Some(crate::hotbar::measure_rail(self.app, ui, width)),
            GroupAt::Show(rect) if panels.contains(&PanelId::Toolbar) => {
                if self.app.hotbar.layout_width != Some(rect.width()) {
                    self.app.hotbar.layout_width = Some(rect.width());
                    ui.ctx().request_repaint();
                }
                crate::hotbar::show_rail(self.app, ui);
                Some(rect.height())
            }
            GroupAt::Measure(width) if panels.contains(&PanelId::Navigation) => {
                Some(crate::chrome::view_rail::column_height(ui, width, self.app.navigation_size))
            }
            GroupAt::Show(rect) if panels.contains(&PanelId::Navigation) => {
                self.app.navigation_rect = Some(rect);
                crate::chrome::view_rail::show_in(self.app, ui, rect);
                Some(rect.height())
            }
            GroupAt::Show(rect) if panels.contains(&PanelId::Document) => {
                self.app.page_area_shown = Some(rect.left());
                document_view(self.app, ui, rect);
                Some(rect.height())
            }
            _ => None,
        }
    }

    fn group_header(&mut self, panels: &[PanelId], active: usize, ui: &mut Ui, _cx: &mut BodyCx<'_>) {
        let Some(panel) = panels.get(active) else { return };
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
            PanelId::Comments => self.comments_header(ui),
            _ => {}
        }
    }

    fn panel_rows(&mut self, panel: &PanelId) -> Vec<PanelRow> {
        match panel {
            PanelId::Pages => super::pages::tools_menu(&*self.app),
            PanelId::Layers => super::layers::menu_rows(&*self.app),
            PanelId::Bookmarks => super::bookmarks::options_menu(&*self.app),
            _ => Vec::new(),
        }
    }
}

impl Panels<'_> {
    fn comments_header(&mut self, ui: &mut Ui) {
        let Some((index, id)) = self.app.active_ids() else { return };
        let enabled: Vec<&str> = ["comment.hide_all", "comment.summarize", "comment.export", "comment.import", "comment.flatten"]
            .into_iter()
            .filter(|id| myapp_engine::commands::command(id).is_some_and(|spec| self.app.command_enabled(spec)))
            .collect();
        let command = {
            let Some(doc) = self.app.session.get(id) else { return };
            crate::comments_panel::header(ui, doc, &mut self.app.views[index], &self.app.comment_prefs, |id| enabled.contains(&id))
        };
        if let Some(command) = command {
            self.app.run_command(&ui.ctx().clone(), command);
        }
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
    }
}

/// Below this window width a page navigation column at the rail's side folds into the rail, under the panel icons, so
/// the page keeps the room of one more column.
const NARROW_WINDOW: f32 = 720.0;

/// Whether the left sidebar's panels share a column with no other side panel and that column is folded to its icons.
fn sidebar_folded_alone(workspace: &Workspace<PanelId>) -> bool {
    let layout = workspace.layout();
    let Some(column) = layout.place(&PanelId::Pages).and_then(|place| layout.column(&place)) else { return false };
    column.panels().all(|panel| SIDEBAR.contains(panel)) && SIDEBAR.iter().all(|panel| layout.panel_state(panel) != PanelState::Front)
}

/// The side panel whose rail column the page navigation folds into in a narrow window: the first panel the rail lists
/// at its edge, when the page navigation is a column at that same edge. `None` keeps the page navigation a panel.
fn folded_navigation(app: &MyAppApp, width: f32) -> Option<PanelId> {
    if width >= NARROW_WINDOW || app.active.is_none() {
        return None;
    }
    let edge = rail_edge(app.rail_side);
    let at_edge = matches!((navigation_place(&app.dock), edge), (NavPlace::Left, DockEdge::Start) | (NavPlace::Right, DockEdge::End));
    if !at_edge || edge_of(&app.dock, PanelId::Navigation) != Some(edge) {
        return None;
    }
    let open = open_side(&app.dock);
    let checked = app.active_ids().is_some_and(|(_, id)| app.a11y.report.as_ref().is_some_and(|(d, _)| *d == id));
    dock_columns(&app.dock, edge).iter().flat_map(|column| column.panels()).copied().find(|panel| {
        SIDE.contains(panel)
            && match panel {
                PanelId::Accessibility => checked || open == Some(*panel),
                PanelId::Search | PanelId::Compare => open == Some(*panel),
                _ => true,
            }
    })
}

/// Draws the dock. Call after the top bars and before the central panel.
///
/// The area gets the app's workspace `Arc` and reports every change of the pass; they are applied to `app.dock` here,
/// the area's own actions first, then the ones the bodies requested. A pass applies only what it reported.
pub fn dock(app: &mut MyAppApp, ui: &mut Ui) {
    let active = app.active.is_some();
    let read = app.mode == Mode::Read;
    // The expanded All tools view covers the panels but keeps the rail.
    let expanded = app.mode == Mode::AllTools && app.all_tools_full;
    // Full screen shows the document alone, and a document can hide the toolbars, the menu and the panels around it
    // in its tab (ISO 32000-2 Table 147); the tab strip stays, and F8 brings the rest back (`viewer_prefs`).
    let bare = app.full_screen_document() || app.hidden_interface().window_ui;
    let organizing = app.active_ids().and_then(|(index, _)| app.views.get(index)).is_some_and(|view| view.organize);
    let toolbar = active && !app.hotbar_hidden() && !organizing && !expanded;
    let folded = if bare || expanded { None } else { folded_navigation(app, ui.available_width()) };
    keep_toolbar_in_the_margin(app);
    fit_tools_to_window(app, ui);
    if toolbar {
        restore_toolbar_steps(app, ui);
    }
    refresh_specs(app, ui);
    let workspace = Arc::clone(&app.dock);
    // The rail lists the Accessibility Checker once the document has a report, and Search and Compare only while
    // they show; their commands open them.
    let open = open_side(&workspace);
    let checked = app.active_ids().is_some_and(|(_, id)| app.a11y.report.as_ref().is_some_and(|(d, _)| *d == id));
    let listed = |panel: &PanelId| match panel {
        PanelId::Accessibility => checked || open == Some(*panel),
        PanelId::Search | PanelId::Compare => open == Some(*panel),
        _ => true,
    };
    // In a narrow window the folded left sidebar gives its icons' width to the pages; View ▸ Left sidebar opens it.
    let sidebar_away = ui.available_width() < NARROW_WINDOW && sidebar_folded_alone(&workspace);
    let inset = app.notice_inset;
    // The specs leave the app while its panels borrow it, and come back with their revision.
    // Home and Combine have no side panel and no toolbar, and Read mode hides the tools and the quick toolbar, not the
    // navigation panels. A document that hides the window controls keeps the quick toolbar on its pages; full screen
    // hides it (`hotbar_hidden`), and so does the expanded All tools view, which takes the pages' place.
    let shown = |panel: &PanelId| match panel {
        PanelId::Document => true,
        PanelId::Toolbar => toolbar,
        _ if bare => false,
        PanelId::Navigation => active && !expanded && folded.is_none(),
        PanelId::Tools => !read && !expanded,
        _ if sidebar_away && SIDEBAR.contains(panel) => false,
        _ => active && !expanded && listed(panel),
    };
    // The panels shown, as the set the dock keeps; its revision moves only when the set changes.
    let keep: BTreeSet<PanelKey> = [PanelId::Tools, PanelId::Toolbar, PanelId::Navigation, PanelId::Document]
        .iter()
        .chain(SIDE.iter())
        .filter(|panel| shown(panel))
        .map(PanelKey::of)
        .collect();
    if *app.dock_shown != keep {
        *app.dock_shown = keep;
    }
    let shown = std::mem::take(&mut app.dock_shown);
    let specs = std::mem::take(&mut app.dock_specs);
    app.navigation_rect = None;
    let mut panels = Panels { app: &mut *app };
    // The side panels' icons are production's rail: they stay beside the expanded column, a click on one opens its
    // panel docked, and a click on the open panel's icon closes it.
    let config = DockConfig::default()
        .native_windows(false)
        .iconic_mode(IconicMode::Rail)
        .titled_headers(true)
        .tab_close_buttons(true)
        .floating_grip(true)
        .floating_rounded_body(true);
    let area = DockArea::new("Dock", Bind::given(workspace), &specs, &mut panels, config).hide(HidePanels::Except(&shown)).top_inset(inset);
    let output = match folded {
        Some(panel) => area.rail_footer(panel).show(ui),
        None => area.show(ui),
    };
    app.dock_specs = specs;
    app.dock_shown = shown;
    let before = right_of(&app.dock);
    let actions: Vec<_> = output.actions.into_iter().chain(output.requested).collect();
    if !actions.is_empty() {
        let open_before = open_sides(&app.dock);
        let dock = Arc::make_mut(&mut app.dock);
        for action in actions {
            apply_action(dock, action);
        }
        // A panel opened from its icon or tab folds the other side column, as one opened by command does.
        if let Some(opened) = open_sides(dock).into_iter().find(|panel| !open_before.contains(panel)) {
            // A refused fold (a locked layout) leaves both columns open.
            fold_other_side_columns(dock, opened).ok();
        }
    }
    toolbar_clear_of_navigation(app);
    toolbar_follows_the_page_area(app);
    let after = right_of(&app.dock);
    if after != before {
        app.right_panel_chosen(before, after);
    }
    if let Some(panel) = open_side(&app.dock).and_then(PanelId::side) {
        app.last_right = panel;
    }
}

/// Moves a floating toolbar the page navigation bar was just put under or over (both are on screen) out from behind
/// the bar: under a bar above the page, over a bar below it. Once: a toolbar the person drags onto the bar stays.
fn toolbar_clear_of_navigation(app: &mut MyAppApp) {
    if !app.toolbar_clears_navigation {
        return;
    }
    let Some(bar) = app.navigation_rect else { return };
    app.toolbar_clears_navigation = false;
    let Some(rect) = toolbar_rect(&app.dock).filter(|rect| rect.intersects(bar)) else { return };
    let dy = if navigation_place(&app.dock) == NavPlace::Bottom {
        bar.top() - TOOLBAR_TOP - rect.bottom()
    } else {
        bar.bottom() + TOOLBAR_TOP - rect.top()
    };
    move_toolbar(app, rect.translate(egui::vec2(0.0, dy)));
}

/// Applies one of the dock area's actions. A side panel's close keeps its icon wherever the person put the panel
/// ([`hide_side`]) instead of taking it out of the layout, which would drop its rail icon and leave no way back to it;
/// Close Others in a side panel's group closes nothing.
fn apply_action(dock: &mut Workspace<PanelId>, action: Action<PanelId>) {
    match action {
        Action::Close { panel, .. } | Action::CloseGroup { panel, .. } if SIDE.contains(&panel) => {
            // A refused close leaves the panel open, as the area showed it.
            hide_side(dock, panel).ok();
        }
        Action::CloseOthers { panel, .. } if SIDE.contains(&panel) => {}
        // The area drops what the workspace refuses; one refused here is stale, not the user's mistake.
        action => drop(dock.apply(action, false, permissions)),
    }
}

/// What `ui.panel` and `ui.state` report.
pub fn state(app: &MyAppApp) -> Value {
    let side = open_side(&app.dock);
    json!({
        "tools_side": edge_name(edge_of(&app.dock, PanelId::Tools)),
        "tools_open": app.dock.layout().contains(&PanelId::Tools),
        "rail_side": edge_name(Some(rail_edge(app.rail_side))),
        "rail_controls": if navigation_place(&app.dock).across() { "top" } else { "rail" },
        "navigation": navigation_place(&app.dock).name(),
        "side_open": side.is_some(),
        "side_panel": side.and_then(PanelId::side).map(|r| format!("{r:?}")),
    })
}

/// The reply when the dock does not allow a change to a panel.
fn refused() -> String {
    crate::i18n::t("The dock does not allow that change to this panel").to_owned()
}

/// Opens or closes `panel` in the workspace, the one write path for panel visibility.
fn show_panel(app: &mut MyAppApp, panel: PanelId, visible: bool) -> Result<(), String> {
    set_shown(Arc::make_mut(&mut app.dock), panel, visible).map_err(|_| refused())
}

/// Shows or hides `panel` in `workspace`. A side panel stays in the layout as an icon of its column: showing it
/// expands the column with it in front, hiding it collapses the column to its icons. One closed from its tab comes
/// back to its recorded place first. A side panel the person moved somewhere that does not fold (beside Tools, among
/// the page tabs) opens and closes there too.
fn set_shown(workspace: &mut Workspace<PanelId>, panel: PanelId, visible: bool) -> Result<(), DockError> {
    if panel.side().is_none() {
        let fallback = (panel != PanelId::Toolbar && workspace.layout().contains(&PanelId::Toolbar)).then_some(PanelId::Toolbar);
        return workspace.set_visible(panel, visible, fallback, false, permissions);
    }
    if visible {
        if !workspace.layout().contains(&panel) {
            // Back beside the other side panels; the floating toolbar takes no tabs.
            let anchor = SIDE.into_iter().find(|p| *p != panel && workspace.layout().contains(p));
            workspace.set_visible(panel, true, anchor, false, permissions)?;
        } else {
            workspace.apply(Action::activate(panel), false, permissions)?;
        }
        if column_panels(workspace, panel).is_some() {
            workspace.apply(Action::set_iconic(panel, false), false, permissions)?;
        }
        return fold_other_side_columns(workspace, panel);
    }
    if workspace.layout().panel_state(&panel) != PanelState::Front {
        return Ok(());
    }
    hide_side(workspace, panel)
}

/// The panels of the column holding `panel`, `None` for a panel outside every column (among the page tabs).
fn column_panels(workspace: &Workspace<PanelId>, panel: PanelId) -> Option<Vec<PanelId>> {
    let layout = workspace.layout();
    layout.place(&panel).and_then(|place| layout.column(&place).map(|column| column.panels().copied().collect()))
}

/// Closes the side panel `panel`, keeping its icon: a column of side panels folds to its icons; a panel sharing a
/// column that does not fold, or among the page tabs, goes back to the folded rail as an icon; with no folded rail to
/// go to it leaves the layout, and opening it brings it back beside the other side panels.
fn hide_side(workspace: &mut Workspace<PanelId>, panel: PanelId) -> Result<(), DockError> {
    let folds = column_panels(workspace, panel).is_some_and(|column| column.iter().all(|p| SIDE.contains(p)));
    if folds && workspace.apply(Action::set_iconic(panel, true), false, permissions).is_ok() {
        return Ok(());
    }
    let rail = SIDE
        .into_iter()
        .filter(|p| *p != panel)
        .find(|p| workspace.layout().panel_state(p) == PanelState::Open && column_panels(workspace, *p).is_some_and(|c| !c.contains(&panel)));
    if let Some(anchor) = rail {
        let mut moved = workspace.clone();
        if moved.apply(Action::move_beside(panel, anchor, DockPlacement::tab(None)), false, permissions).is_ok()
            && moved.layout().panel_state(&panel) != PanelState::Front
        {
            *workspace = moved;
            return Ok(());
        }
    }
    workspace.apply(Action::close(panel), false, permissions).map(drop)
}

/// Folds every other column whose side panel is open to its icons, so one side panel shows at a time: the left
/// sidebar (Pages, Bookmarks) and the side panels' column take turns, and Read mode, the document's opening panel
/// and the rail keep one panel to open and close.
fn fold_other_side_columns(workspace: &mut Workspace<PanelId>, panel: PanelId) -> Result<(), DockError> {
    let layout = workspace.layout();
    let own = layout.place(&panel).and_then(|place| layout.column(&place).map(|column| column.panels().copied().collect::<Vec<_>>()));
    let others: Vec<PanelId> = SIDE
        .into_iter()
        .filter(|other| *other != panel && layout.panel_state(other) == PanelState::Front)
        .filter(|other| !own.as_ref().is_some_and(|own| own.contains(other)))
        .collect();
    for other in others {
        workspace.apply(Action::set_iconic(other, true), false, permissions)?;
    }
    Ok(())
}

/// The side panel `workspace` has open, `None` when every side panel is closed.
pub(crate) fn right_of(workspace: &Workspace<PanelId>) -> Option<RightPanel> {
    open_side(workspace).and_then(PanelId::side)
}

/// Whether the side panel `panel` shows: in front of an expanded column, a window or the page tabs.
pub(crate) fn panel_shows(app: &MyAppApp, panel: RightPanel) -> bool {
    app.dock.layout().panel_state(&PanelId::from(panel)) == PanelState::Front
}

/// Closes the side panel `panel` wherever it shows, keeping its icon, and remembers the choice as the dock's close does.
pub(crate) fn close_side_panel(app: &mut MyAppApp, panel: RightPanel) {
    let before = app.right();
    set_panel_visible(app, PanelId::from(panel), false);
    let after = app.right();
    if after != before {
        app.right_panel_chosen(before, after);
    }
}

/// Opens or closes `panel`, telling the user when the dock refuses.
pub(crate) fn set_panel_visible(app: &mut MyAppApp, panel: PanelId, visible: bool) {
    if let Err(error) = show_panel(app, panel, visible) {
        app.notify(error);
    }
}

/// Whether the left panel `panel` is the one the tool panels show and the dock has them open.
pub(crate) fn panel_visible(app: &MyAppApp, panel: LeftPanel) -> bool {
    app.left == panel && app.dock.layout().contains(&PanelId::Tools)
}

/// Moves the column holding `panel` to the `edge` dock.
fn move_to_edge(app: &mut MyAppApp, panel: PanelId, edge: DockEdge) -> Result<(), String> {
    if !app.dock.layout().contains(&panel) {
        return Err(format!("open the {} panel first", panel.name()));
    }
    if edge_of(&app.dock, panel) == Some(edge) {
        return Ok(());
    }
    let to = if SIDE.contains(&panel) && edge_of(&app.dock, PanelId::Toolbar) == Some(edge) {
        Target::at(PanelId::Toolbar, DockPlacement::column(false))
    } else {
        edge_target(&app.dock, edge)
    };
    Arc::make_mut(&mut app.dock).apply(Action::move_column(panel, to), false, permissions).map(drop).map_err(|_| refused())
}

/// Where the page navigation panel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavPlace {
    /// A column at the start (left) side of the window or the page.
    Left,
    /// A column at the end (right) side of the window or the page.
    Right,
    /// A bar above the page.
    Top,
    /// A bar below the page.
    Bottom,
    /// A floating window.
    Floating,
    /// Not in the layout.
    Closed,
}

impl NavPlace {
    /// The name `ui.panel {navigation}` and `ui.state` use.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Floating => "floating",
            Self::Closed => "closed",
        }
    }

    /// The place `name` names, of the four a person can choose.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        [Self::Left, Self::Right, Self::Top, Self::Bottom].into_iter().find(|place| place.name() == name)
    }

    /// Whether the panel shows as a bar across the page rather than a column.
    pub(crate) fn across(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// Where `workspace` has the page navigation panel.
pub(crate) fn navigation_place(workspace: &Workspace<PanelId>) -> NavPlace {
    let layout = workspace.layout();
    match layout.place(&PanelId::Navigation) {
        None => NavPlace::Closed,
        Some(PanelPlace::Floating { .. }) => NavPlace::Floating,
        Some(PanelPlace::Node(path)) => {
            let Some((second, parent)) = path.split_last() else { return NavPlace::Top };
            match layout.root.as_ref().and_then(|root| node_at(root, parent)) {
                Some(Node::Split { axis: Axis::X, .. }) => {
                    if *second {
                        NavPlace::Right
                    } else {
                        NavPlace::Left
                    }
                }
                _ => {
                    if *second {
                        NavPlace::Bottom
                    } else {
                        NavPlace::Top
                    }
                }
            }
        }
        Some(_) => {
            if edge_of(workspace, PanelId::Navigation) == Some(DockEdge::Start) {
                NavPlace::Left
            } else {
                NavPlace::Right
            }
        }
    }
}

/// Puts the page navigation panel at `place`: a bar above or below the page, or a column at the window's left or right
/// edge (outside the other columns there). Floating and Closed are not places to put it; they are refused.
pub(crate) fn place_navigation(app: &mut MyAppApp, place: NavPlace) -> Result<(), String> {
    if navigation_place(&app.dock) == place {
        return Ok(());
    }
    let workspace = Arc::make_mut(&mut app.dock);
    let shown = workspace.layout().contains(&PanelId::Navigation);
    let action = match place {
        NavPlace::Top | NavPlace::Bottom => {
            let side = if place == NavPlace::Top { DockSide::Top } else { DockSide::Bottom };
            let placement = DockPlacement::Edge(side);
            if shown {
                Action::move_beside(PanelId::Navigation, PanelId::Document, placement)
            } else {
                Action::open_at(PanelId::Navigation, PanelId::Document, placement)
            }
        }
        NavPlace::Left | NavPlace::Right => {
            let edge = if place == NavPlace::Left { DockEdge::Start } else { DockEdge::End };
            if !shown {
                workspace
                    .apply(Action::open_at(PanelId::Navigation, PanelId::Document, DockPlacement::Edge(DockSide::Top)), false, permissions)
                    .map_err(|_| refused())?;
            }
            Action::move_panel(PanelId::Navigation, edge_column(workspace, edge))
        }
        NavPlace::Floating | NavPlace::Closed => return Err("the page navigation panel goes left, right, top or bottom".into()),
    };
    workspace.apply(action, false, permissions).map_err(|_| refused())?;
    // A floating toolbar the bar comes under moves clear of it once the bar has its place on screen.
    app.toolbar_clears_navigation = place.across();
    let workspace = Arc::make_mut(&mut app.dock);
    if !place.across() {
        // A column of the controls is one rail cell wide, as the toolbar's is.
        drop(workspace.apply(Action::set_column_steps(PanelId::Navigation, 1), false, permissions));
    }
    Ok(())
}

/// Puts the page navigation panel in a workspace saved before it was a panel where its controls were: in a bar above
/// the page (`controls_top`), else in a column at the rail's side. A panel the person closed stays closed.
pub(crate) fn add_navigation(app: &mut MyAppApp, controls_top: bool) {
    let hidden = app.dock.hidden().iter().any(|(panel, _)| *panel == PanelId::Navigation);
    if app.dock.layout().contains(&PanelId::Navigation) || hidden {
        return;
    }
    let place = if controls_top {
        NavPlace::Top
    } else if app.rail_side == DockSide::Start {
        NavPlace::Left
    } else {
        NavPlace::Right
    };
    drop(place_navigation(app, place));
}

/// Gives a workspace saved before a side panel existed (Notes, for one) that panel, as an icon beside the other side
/// panels: a side panel missing from the layout can be neither opened nor closed, and the dock refuses the change.
pub(crate) fn add_missing_side_panels(app: &mut MyAppApp) {
    let workspace = Arc::make_mut(&mut app.dock);
    for panel in SIDE {
        if workspace.layout().contains(&panel) {
            continue;
        }
        // Beside a rail panel the layout has, else beside any side panel; a layout with none keeps its shape.
        let rail = SIDE.into_iter().filter(|p| !SIDEBAR.contains(p)).find(|p| workspace.layout().contains(p));
        let Some(anchor) = rail.or_else(|| SIDE.into_iter().find(|p| workspace.layout().contains(p))) else { return };
        let folded = workspace.layout().panel_state(&anchor) != PanelState::Front;
        let front = open_side(workspace);
        if workspace.set_visible(panel, true, Some(anchor), false, permissions).is_err() {
            continue;
        }
        // It joins as an icon: what showed before still shows.
        if folded {
            drop(workspace.apply(Action::set_iconic(panel, true), false, permissions));
        }
        if let Some(front) = front.filter(|front| *front != panel) {
            workspace.set_visible(front, true, None, false, permissions).ok();
        }
    }
}

/// Moves the page thumbnails and the outline out of the rail into the left sidebar, a column of their own at the start
/// edge, folded to its icons: for a layout saved before the sidebar. Panels already elsewhere stay.
pub(crate) fn add_left_sidebar(app: &mut MyAppApp) {
    let rail = rail_edge(app.rail_side);
    let workspace = Arc::make_mut(&mut app.dock);
    if !SIDEBAR.iter().all(|panel| workspace.layout().contains(panel) && edge_of(workspace, *panel) == Some(rail)) {
        return;
    }
    let to = edge_column(workspace, DockEdge::Start);
    let moved = workspace.apply(Action::move_panel(PanelId::Pages, to), false, permissions).is_ok()
        && workspace.apply(Action::move_panel(PanelId::Bookmarks, Target::at(PanelId::Pages, DockPlacement::tab(None))), false, permissions).is_ok();
    if moved {
        drop(workspace.apply(Action::set_iconic(PanelId::Pages, true), false, permissions));
    }
}

/// A new column at the window side of the `edge` dock, or a new dock there.
fn edge_column(workspace: &Workspace<PanelId>, edge: DockEdge) -> Target<PanelId> {
    match dock_columns(workspace, edge).first().and_then(|column| column.panels().next()).copied() {
        Some(outer) => Target::at(outer, DockPlacement::column(false)),
        None => Target::new_dock(edge),
    }
}

/// Folds the left sidebar to its icons when one of its panels shows, else opens it on the page thumbnails.
pub(crate) fn toggle_left_sidebar(app: &mut MyAppApp) {
    // One side panel shows at a time, so the open sidebar panel is the one the app reports and closes.
    let panel = if left_sidebar_open(app) { None } else { Some(RightPanel::Pages) };
    app.choose_right_panel(panel);
}

/// Puts the rail, and the side panels that share its edge, on `side`.
pub(crate) fn set_rail_side(app: &mut MyAppApp, side: DockSide) -> Result<(), String> {
    let edge = rail_edge(side);
    let from = rail_edge(app.rail_side);
    for panel in [PanelId::Toolbar].into_iter().chain(SIDE) {
        // The left sidebar's panels stay where they are when the rail moves.
        let in_sidebar = SIDEBAR.contains(&panel) && edge_of(&app.dock, panel) != Some(from);
        if app.dock.layout().contains(&panel) && !in_sidebar {
            move_to_edge(app, panel, edge)?;
        }
    }
    app.rail_side = side;
    Ok(())
}

/// Whether the tools panel is docked at the end edge; `false` at the start edge and while it is closed.
pub(crate) fn tools_on_right(app: &MyAppApp) -> bool {
    edge_of(&app.dock, PanelId::Tools) == Some(DockEdge::End)
}

/// Docks the tools panel at the end (`on_right`) or the start edge. A closed panel has no edge to move: it stays closed.
pub(crate) fn set_tools_on_right(app: &mut MyAppApp, on_right: bool) -> Result<(), String> {
    if !app.dock.layout().contains(&PanelId::Tools) {
        return Ok(());
    }
    move_to_edge(app, PanelId::Tools, if on_right { DockEdge::End } else { DockEdge::Start })
}

fn edge_param(value: &str, key: &str) -> Result<DockEdge, String> {
    match value {
        "left" => Ok(DockEdge::Start),
        "right" => Ok(DockEdge::End),
        _ => Err(format!("{key} must be left or right")),
    }
}

/// `ui.panel {panel, open?, edge?}`, `ui.panel {panel: "navigation", place: "left" | "right" | "top" | "bottom"}` (the
/// page navigation panel as a column at a side or a bar across the page), `ui.panel {rail_side}`, `ui.panel {rail_controls: "rail" | "top"}` (the view
/// controls in the rail or in a bar above the document) and `ui.dock.reset` (`reset`).
///
/// A request is checked whole before anything changes. Panel sizes are not parameters: they are the dock's, set by
/// dragging a divider or by `ui.dock.apply`.
pub fn command(app: &mut MyAppApp, reset: bool, params: &Value) -> Result<Value, String> {
    if reset {
        Arc::make_mut(&mut app.dock).replace(default_workspace(app.rail_side));
        return Ok(json!({ "side_panels": state(app) }));
    }
    if params.get("width").is_some_and(|width| !width.is_null()) {
        return Err("panel sizes are set by dragging a divider or by ui.dock.apply".into());
    }
    let rail = match params.get("rail_side") {
        None | Some(Value::Null) => None,
        Some(Value::String(side)) if side == "toggle" => {
            Some(if rail_edge(app.rail_side) == DockEdge::Start { DockSide::End } else { DockSide::Start })
        }
        Some(value) => {
            let edge = edge_param(value.as_str().unwrap_or_default(), "rail_side")?;
            Some(if edge == DockEdge::Start { DockSide::Start } else { DockSide::End })
        }
    };
    let controls = match params.get("rail_controls") {
        None | Some(Value::Null) => None,
        Some(Value::String(place)) if place == "top" || place == "rail" => Some(place == "top"),
        Some(_) => return Err("rail_controls must be \"rail\" or \"top\"".into()),
    };
    let panel = match params.get("panel") {
        None | Some(Value::Null) if rail.is_some() || controls.is_some() => None,
        value => {
            let name =
                value.and_then(Value::as_str).ok_or("panel must be \"tools\", \"toolbar\", \"navigation\", \"side\" or a side panel's name")?;
            Some(if name == "side" {
                PanelId::from(app.last_right)
            } else {
                PanelId::parse(name).ok_or("panel must be \"tools\", \"toolbar\", \"navigation\", \"side\" or a side panel's name")?
            })
        }
    };
    let open = match params.get("open") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_bool().ok_or("open must be a boolean")?),
    };
    let place = match params.get("place") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_str().and_then(NavPlace::parse).ok_or("place must be \"left\", \"right\", \"top\" or \"bottom\"")?),
    };
    if place.is_some() && panel != Some(PanelId::Navigation) {
        return Err("place is for the navigation panel; other panels take edge".into());
    }
    let edge = match params.get("edge") {
        None | Some(Value::Null) => None,
        Some(value) => Some(edge_param(value.as_str().unwrap_or_default(), "edge")?),
    };
    if let Some(panel) = panel {
        if let Some(open) = open {
            show_panel(app, panel, open)?;
        }
        if let Some(edge) = edge {
            move_to_edge(app, panel, edge)?;
        }
        if let Some(place) = place {
            place_navigation(app, place)?;
            app.sync_open_navigation();
        }
    }
    if let Some(side) = rail {
        set_rail_side(app, side)?;
    }
    if let Some(top) = controls {
        let place = if top {
            NavPlace::Top
        } else if app.rail_side == DockSide::Start {
            NavPlace::Left
        } else {
            NavPlace::Right
        };
        place_navigation(app, place)?;
        app.sync_open_navigation();
    }
    Ok(json!({ "side_panels": state(app) }))
}

/// `ui.dock.apply {action}`: one dock action applied to the workspace under the panels' permissions.
#[cfg(not(target_arch = "wasm32"))]
pub fn dock_method(app: &mut MyAppApp, method: &str, params: &Value) -> Option<Result<Value, String>> {
    dock_rpc::dock_method(Arc::make_mut(&mut app.dock), &*app.dock_specs, false, method, params)
}

/// The framework's dock table is the desktop's (`craft::automation::dock`): the web answers no dock method.
#[cfg(target_arch = "wasm32")]
pub fn dock_method(_app: &mut MyAppApp, _method: &str, _params: &Value) -> Option<Result<Value, String>> {
    None
}

/// The dock's layout for `ui.inspect`.
#[cfg(not(target_arch = "wasm32"))]
pub fn dock_inspect(app: &MyAppApp) -> Value {
    dock_rpc::inspect(&app.dock)
}

/// The dock's layout for `ui.inspect`: the web has no dock table to read it with.
#[cfg(target_arch = "wasm32")]
pub fn dock_inspect(_app: &MyAppApp) -> Value {
    Value::Null
}

/// What [`migrate`] read from settings written before the dock.
pub(crate) struct Migrated {
    /// The arrangement the old layout stood for.
    pub workspace: Workspace<PanelId>,
    /// The side the old rail was on.
    pub rail_side: DockSide,
}

/// The old layout's facts, from either old format.
struct Old {
    tools_right: bool,
    rail: DockSide,
    tools_open: bool,
    tools_width: Option<f64>,
    side_open: bool,
    side_width: Option<f64>,
}

/// Where the old docking tree held a panel.
struct Found {
    /// The panel's group held only it: a tab group or stack of its own.
    alone: bool,
    /// The innermost split around the panel's own group.
    split: Option<Split>,
}

struct Split {
    horizontal: bool,
    /// The panel is in the split's second (right or bottom) child.
    second: bool,
    /// The split's fixed size, when it is the panel's side.
    size: Option<f64>,
}

/// The pixel size of `size` (`{"FixedFirst": w}` or `{"FixedSecond": w}`) when it fixes the side
/// the panel is on.
fn fixed_size(size: Option<&Value>, second: bool) -> Option<f64> {
    let key = if second { "FixedSecond" } else { "FixedFirst" };
    size?.get(key)?.as_f64()
}

fn group_ids(node: &Value) -> Option<Vec<&str>> {
    if let Some(tabs) = node.get("Tabs") {
        return Some(tabs.get("panels")?.as_array()?.iter().filter_map(Value::as_str).collect());
    }
    let entries = node.get("Stack")?.get("entries")?.as_array()?;
    Some(entries.iter().filter_map(|entry| entry.get("panel")?.as_str()).collect())
}

fn find(node: &Value, panel: &str, depth: usize) -> Option<Found> {
    if depth > MAX_DEPTH {
        return None;
    }
    if let Some(ids) = group_ids(node) {
        return ids.contains(&panel).then(|| Found { alone: ids.iter().all(|id| *id == panel), split: None });
    }
    let split = node.get("Split")?;
    for (key, second) in [("first", false), ("second", true)] {
        if let Some(mut found) = split.get(key).and_then(|child| find(child, panel, depth + 1)) {
            // A panel sharing its group was placed by its group, not by a split.
            if found.alone && found.split.is_none() {
                let horizontal = split.get("axis").and_then(Value::as_str) == Some("Horizontal");
                found.split = Some(Split { horizontal, second, size: fixed_size(split.get("size"), second) });
            }
            return Some(found);
        }
    }
    None
}

/// Whether `node`'s splits nest deeper than [`find`] walks.
fn too_deep(node: &Value, depth: usize) -> bool {
    if depth > MAX_DEPTH {
        return true;
    }
    node.get("Split").is_some_and(|split| ["first", "second"].into_iter().any(|key| split.get(key).is_some_and(|child| too_deep(child, depth + 1))))
}

/// The old layout's saved place of a closed panel: whether it was on the right and its width.
fn hidden_place<'a>(old: &'a Value, panel: &str) -> Option<&'a Value> {
    old.get("hidden")?.as_array()?.iter().find_map(|entry| {
        let pair = entry.as_array()?;
        (pair.first()?.as_str()? == panel).then(|| pair.get(1)).flatten()
    })
}

fn floating_contains(old: &Value, panel: &str) -> bool {
    old.get("layout").and_then(|l| l.get("floating")).and_then(Value::as_array).is_some_and(|groups| {
        groups.iter().any(|group| group.get("panels").and_then(Value::as_array).is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(panel))))
    })
}

/// A panel of the old layout: on the right edge, open, and its width where the layout stated it
/// in points. A floating or tabbed panel counts as on the left, as the old Tools side reading did.
fn old_panel(old: &Value, panel: &str) -> (bool, bool, Option<f64>) {
    let root = old.get("layout").and_then(|l| l.get("root"));
    if let Some(found) = root.and_then(|root| find(root, panel, 0)) {
        return match found.split {
            Some(split) if split.horizontal => (split.second, true, split.size),
            _ => (false, true, None),
        };
    }
    if floating_contains(old, panel) {
        return (false, true, None);
    }
    let Some(place) = hidden_place(old, panel) else { return (false, false, None) };
    let right = place.get("placement").and_then(|p| p.get("Split")).and_then(Value::as_str) == Some("Right");
    let left = place.get("placement").and_then(|p| p.get("Split")).and_then(Value::as_str) == Some("Left");
    let size = if right || left { fixed_size(place.get("size"), right) } else { None };
    (right, false, size)
}

/// The `side_panels` value of version 1.
fn read_side_panels(value: &Value) -> Option<Old> {
    if value.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let width = |key: &str| value.get(key).and_then(Value::as_f64);
    Some(Old {
        tools_right: text("tools_side") == Some("right"),
        rail: if text("rail_side") == Some("left") { DockSide::Start } else { DockSide::End },
        tools_open: value.get("tools_open").and_then(Value::as_bool).unwrap_or(true),
        tools_width: width("tools_width"),
        side_open: true,
        side_width: width("side_width"),
    })
}

/// The old `docking` value (craft-ui's `Workspace`) as plain JSON. `None` when it has no document view, which the
/// old layout always held.
fn read_docking(saved: &Value) -> Option<Old> {
    let old = saved.get("docking")?;
    let root = old.get("layout")?.get("root")?;
    // A tree deeper than the walk reads is cut off whole, not read as one that lacks its panels.
    if too_deep(root, 0) {
        return None;
    }
    find(root, "canvas", 0)?;
    let (tools_right, tools_open, tools_width) = old_panel(old, "tools");
    let (_, side_open, side_width) = old_panel(old, "inspector");
    Some(Old {
        tools_right,
        rail: DockSide::End,
        tools_open: saved.get("docking_left_open").and_then(Value::as_bool).unwrap_or(tools_open),
        tools_width,
        side_open,
        side_width,
    })
}

/// The workspace `old` stands for, with its pixel widths when `widths`.
fn build(old: &Old, right: Option<RightPanel>, widths: bool) -> Option<Workspace<PanelId>> {
    let mut workspace = default_workspace(old.rail);
    let apply = |workspace: &mut Workspace<PanelId>, action| workspace.apply(action, false, permissions).ok();
    if old.tools_right {
        let to = edge_target(&workspace, DockEdge::End);
        let moved = workspace.apply(Action::move_column(PanelId::Tools, to), false, permissions);
        moved.ok()?;
    }
    let side = right.filter(|_| old.side_open).map(PanelId::from);
    if let Some(side) = side {
        set_shown(&mut workspace, side, true).ok()?;
    }
    if !old.tools_open {
        workspace.set_visible(PanelId::Tools, false, None, false, permissions).ok()?;
    }
    if widths {
        if let (true, Some(width)) = (old.tools_open, old.tools_width) {
            apply(&mut workspace, Action::resize_column(PanelId::Tools, width as f32))?;
        }
        if let (Some(side), Some(width)) = (side, old.side_width) {
            apply(&mut workspace, Action::resize_column(side, width as f32))?;
        }
    }
    Some(workspace)
}

/// Reads the layout of settings written before the dock: `side_panels`, else the older `docking`, with the side panel
/// that was open in `docking_right`. Nothing in it is an error: a malformed or unknown value gives `None`, and the
/// caller takes [`default_workspace`]. A width the dock refuses is dropped and the rest kept.
pub(crate) fn migrate(saved: &Value) -> Option<Migrated> {
    let old = match saved.get("side_panels") {
        Some(value) => read_side_panels(value)?,
        None => read_docking(saved)?,
    };
    let right = saved.get("docking_right").and_then(|v| serde_json::from_value::<Option<RightPanel>>(v.clone()).ok()).flatten();
    let workspace = build(&old, right, true).or_else(|| build(&old, right, false))?;
    Some(Migrated { workspace, rail_side: old.rail })
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    #[test]
    fn new_workspace_floats_the_toolbar() {
        for side in [DockSide::Start, DockSide::End] {
            let workspace = default_workspace(side);
            assert!(workspace.layout().validate().is_ok());
            assert_eq!(edge_of(&workspace, PanelId::Toolbar), None);
            assert!(workspace.layout().floating.iter().any(|window| window.contains(&PanelId::Toolbar)));
        }
    }

    fn tabs(panels: &[&str]) -> Value {
        json!({"Tabs": {"panels": panels, "active": 0}})
    }

    fn split(size: Value, first: Value, second: Value) -> Value {
        json!({"Split": {"axis": "Horizontal", "size": size, "first": first, "second": second}})
    }

    fn workspace(root: Value, floating: Value, hidden: Value) -> Value {
        json!({"docking": {"layout": {"root": root, "floating": floating}, "hidden": hidden}})
    }

    fn with_side(mut saved: Value, panel: &str) -> Value {
        saved["docking_right"] = json!(panel);
        saved
    }

    /// An old layout migrates to the panels' edges and open state, whatever the old widths were.
    #[test]
    fn an_old_saved_layout_migrates_to_the_dock_workspace() {
        let hidden_place = |side: &str, size: f64| json!({"floating": null, "anchor": "canvas", "placement": {"Split": side}, "size": {"FixedSecond": size}, "stack": null, "sibling": ["canvas"]});
        // (case, saved, Tools open, Tools edge, side panel open)
        let cases = [
            (
                "docked default",
                with_side(
                    workspace(
                        split(
                            json!({"FixedFirst": 300.0}),
                            tabs(&["tools"]),
                            split(json!({"FixedSecond": 400.0}), tabs(&["canvas"]), tabs(&["inspector"])),
                        ),
                        json!([]),
                        json!([]),
                    ),
                    "Bookmarks",
                ),
                true,
                DockEdge::Start,
                true,
            ),
            (
                "tools on the right",
                workspace(
                    split(
                        json!({"FixedSecond": 330.0}),
                        tabs(&["canvas"]),
                        split(json!({"FixedSecond": 290.0}), tabs(&["inspector"]), tabs(&["tools"])),
                    ),
                    json!([]),
                    json!([]),
                ),
                true,
                DockEdge::End,
                false,
            ),
            (
                "floated tools",
                workspace(
                    split(json!({"FixedSecond": 360.0}), tabs(&["canvas"]), tabs(&["inspector"])),
                    json!([{"panels": ["tools"], "active": 0, "rect": [10.0, 20.0, 300.0, 400.0]}]),
                    json!([]),
                ),
                true,
                DockEdge::Start,
                false,
            ),
            (
                "tools tabbed with the inspector",
                with_side(
                    workspace(split(json!({"FixedSecond": 350.0}), tabs(&["canvas"]), tabs(&["inspector", "tools"])), json!([]), json!([])),
                    "Pages",
                ),
                true,
                DockEdge::Start,
                true,
            ),
            (
                "hidden inspector and tools",
                with_side(
                    workspace(
                        tabs(&["canvas"]),
                        json!([]),
                        json!([["inspector", hidden_place("Right", 380.0)], ["tools", hidden_place("Right", 300.0)]]),
                    ),
                    "Bookmarks",
                ),
                false,
                DockEdge::End,
                false,
            ),
            (
                "version 1 value",
                with_side(
                    json!({"side_panels": {"version": 1, "tools_side": "right", "tools_open": true, "tools_width": 300.0, "side_width": 400.0}}),
                    "Pages",
                ),
                true,
                DockEdge::End,
                true,
            ),
        ];
        for (name, saved, tools_open, edge, side_open) in cases {
            let migrated = migrate(&saved).unwrap_or_else(|| panic!("{name}: not migrated"));
            assert_eq!(migrated.workspace.layout().contains(&PanelId::Tools), tools_open, "{name}: Tools open");
            if tools_open {
                assert_eq!(edge_of(&migrated.workspace, PanelId::Tools), Some(edge), "{name}: Tools edge");
            }
            assert_eq!(open_side(&migrated.workspace).is_some(), side_open, "{name}: side panel open");
            assert_eq!(migrated.rail_side, DockSide::End, "{name}: rail side");
        }
        let left = migrate(&json!({"side_panels": {"version": 1, "rail_side": "left"}})).expect("migrates");
        assert_eq!(left.rail_side, DockSide::Start);
    }

    #[test]
    fn malformed_values_give_the_default_workspace() {
        let default = default_workspace(DockSide::End);
        let take = |saved: &Value| migrate(saved).map_or_else(|| default.clone(), |m| m.workspace);
        for saved in [
            json!({"docking": "not a layout"}),
            json!({"docking": {"layout": [1, 2]}}),
            json!({"docking": {"layout": {"root": {"Split": {"axis": 3, "size": {"FixedFirst": "wide"}, "first": null}}}}}),
            json!({"side_panels": {"version": 2, "tools_side": "right"}}),
            json!({"side_panels": "right"}),
        ] {
            assert_eq!(take(&saved), default, "{saved}");
        }
        // Deep trees are cut off rather than walked.
        let mut deep = tabs(&["tools"]);
        for _ in 0..200 {
            deep = split(json!({"Ratio": 0.5}), tabs(&["canvas"]), deep);
        }
        assert_eq!(take(&workspace(deep, json!([]), json!([]))), default);
    }

    fn harness(setup: impl FnOnce(&mut MyAppApp) + 'static) -> Harness<'static, MyAppApp> {
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
            crate::MyAppApp::install_runtime(&cc.egui_ctx);
            {
                let mut app = MyAppApp::for_unit_tests();
                app.set_option(&egui::Context::default(), "language", "en").unwrap();
                setup(&mut app);
                app
            }
        });
        h.run_steps(6);
        h
    }

    fn toolbar_x(h: &Harness<'static, MyAppApp>) -> f32 {
        h.state().dock.layout().floating.iter().find(|window| window.contains(&PanelId::Toolbar)).map_or(f32::NAN, |window| window.rect.min.x)
    }

    /// L-310: the floating quick toolbar stays in the page area's left margin: closing the Tools pane carries it to the
    /// window's start with the page area, and opening the pane puts it back beside the pane, never over the page text.
    #[test]
    fn the_toolbar_follows_the_page_areas_left_edge() {
        let mut closed = harness(|app| app.set_left_open(false));
        assert!(toolbar_x(&closed) < TOOLS_WIDTH * 0.5, "left closed: the toolbar at {}", toolbar_x(&closed));
        closed.state_mut().set_left_open(true);
        closed.run_steps(4);
        assert!(toolbar_x(&closed) > closed.state().default_tools_width, "left open again: the toolbar at {}", toolbar_x(&closed));
        let open = harness(|_| {});
        assert!(toolbar_x(&open) > open.state().default_tools_width, "the default arrangement keeps the toolbar beside the Tools pane");
    }

    fn tools_x(h: &Harness<'static, MyAppApp>) -> f32 {
        h.get_by_label("Expand all tools").rect().center().x
    }

    /// A panel moved to the other edge is there again in a new app restored from the saved settings.
    #[test]
    fn saved_value_round_trips() {
        let default = harness(|_| {});
        assert!(tools_x(&default) < 700.0, "Tools start at the left");
        let mut moved = harness(|app| {
            command(app, false, &json!({"panel": "tools", "edge": "right"})).unwrap();
        });
        moved.run_steps(3);
        assert!(tools_x(&moved) > 700.0);
        let snapshot = moved.state().settings_snapshot();
        let restored = harness(move |app| app.apply_settings(&snapshot));
        assert!(tools_x(&restored) > 700.0);
    }

    /// A side panel closed from its tab, its group's menu or Close Others keeps every rail icon to reopen it by.
    #[test]
    fn closing_a_side_panel_keeps_the_rail_icons() {
        for close in [Action::close(PanelId::Bookmarks), Action::close_group(PanelId::Bookmarks), Action::close_others(PanelId::Bookmarks)] {
            let mut workspace = default_workspace(DockSide::End);
            set_shown(&mut workspace, PanelId::Bookmarks, true).unwrap();
            apply_action(&mut workspace, close.clone());
            assert!(SIDE.iter().all(|panel| workspace.layout().contains(panel)), "{close:?} dropped a rail icon");
        }
    }

    /// A workspace saved before a side panel existed gets it back on restore, and every side panel then opens and closes.
    #[test]
    fn a_workspace_saved_before_a_side_panel_existed_gets_it() {
        // The layout as saved before Notes existed: no place and no record of it.
        let text = serde_json::to_string(&default_workspace(DockSide::End)).unwrap().replace(",\"notes\"", "");
        let old: Workspace<PanelId> = serde_json::from_str(&text).unwrap();
        assert!(!old.layout().contains(&PanelId::Notes));
        let saved = harness(move |app| *Arc::make_mut(&mut app.dock) = old).state().settings_snapshot();
        let mut restored = harness(move |app| app.apply_settings(&saved));
        let app = restored.state_mut();
        assert!(app.dock.layout().contains(&PanelId::Notes), "the new panel joins the saved layout");
        for panel in SIDE {
            show_panel(app, panel, true).unwrap_or_else(|e| panic!("{panel:?} opens: {e}"));
            assert_eq!(open_side(&app.dock), Some(panel));
            show_panel(app, panel, false).unwrap_or_else(|e| panic!("{panel:?} closes: {e}"));
            assert_eq!(open_side(&app.dock), None, "{panel:?} closed");
        }
    }

    /// A side panel the person moved beside Tools, into a window of its own or beside the pages opens and closes
    /// there, from the menu and from its tab's close button, and comes back every time.
    #[test]
    fn a_moved_side_panel_still_opens_and_closes() {
        let moves: [(&str, Action<PanelId>); 3] = [
            ("beside Tools", Action::move_beside(PanelId::Bookmarks, PanelId::Tools, DockPlacement::group(true, None))),
            ("floating", Action::float(PanelId::Bookmarks, egui::Rect::from_min_size(egui::pos2(300.0, 200.0), egui::vec2(240.0, 320.0)))),
            ("beside the pages", Action::move_beside(PanelId::Bookmarks, PanelId::Document, DockPlacement::Split(DockSide::End))),
        ];
        for (place, moved) in moves {
            let mut workspace = default_workspace(DockSide::End);
            set_shown(&mut workspace, PanelId::Bookmarks, true).unwrap();
            if workspace.apply(moved, false, permissions).is_err() {
                continue;
            }
            for round in 0..2 {
                set_shown(&mut workspace, PanelId::Bookmarks, true).unwrap_or_else(|e| panic!("{place}: opens: {e:?}"));
                assert_eq!(workspace.layout().panel_state(&PanelId::Bookmarks), PanelState::Front, "{place}: open");
                if round == 0 {
                    set_shown(&mut workspace, PanelId::Bookmarks, false).unwrap_or_else(|e| panic!("{place}: closes: {e:?}"));
                } else {
                    apply_action(&mut workspace, Action::close(PanelId::Bookmarks));
                }
                assert_ne!(workspace.layout().panel_state(&PanelId::Bookmarks), PanelState::Front, "{place}: closed ({round})");
                assert!(workspace.layout().contains(&PanelId::Tools), "{place}: Tools stays");
            }
        }
    }

    /// View › Side panels: a panel's item opens it, shows it checked, and closes it when chosen again.
    #[test]
    fn a_side_panels_menu_item_opens_and_closes_it() {
        use craft::ui::runtime::commands::{FireSource, fire};
        let mut h = harness(|_| {});
        let item = CommandRef::with_params(crate::menus::PANEL, json!({ "panel": "bookmarks" }));
        fire(&h.ctx, item.clone(), FireSource::Menu);
        h.run_steps(2);
        assert!(panel_shows(h.state(), RightPanel::Bookmarks), "the item opens its panel");
        fire(&h.ctx, item, FireSource::Menu);
        h.run_steps(2);
        assert!(!panel_shows(h.state(), RightPanel::Bookmarks), "chosen again, it closes");
        assert!(h.state().dock.layout().contains(&PanelId::Bookmarks), "and keeps its rail icon");
    }
}
