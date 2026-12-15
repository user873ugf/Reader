//! Home tab: pinned tools, pinned folders and recent files (local only, never another app's list), on
//! the framework's start screen.

use std::cell::RefCell;

use craft::behavior::IconId;
use craft::behavior::{DisplayOrder, ItemSource, SizeHint};
use craft::keymap::CommandRef;
use craft::theme::variant::{Tone, Variant};
use craft::ui::buttons::Button;
use craft::ui::contract::Gap;
use craft::ui::contract::{ActivateOn, CollectionEvent, Props as _, Show as _, ShowCollection as _, ShowContainer as _};
use craft::ui::notices::Notice;
#[cfg(not(target_arch = "wasm32"))]
use craft::ui::runtime::env::Env;
use craft::ui::sections::{HeaderStrength, Section};
use craft::ui::shell::{RecentFile, StartAction, StartPlace, StartScreen};
use craft::ui::style::DataColor;
use craft::ui::tile_grid::{Tile, TileGrid, TilePartEvent};
use myapp_engine::catalog::{self, ToolGroup};

use crate::{MyAppApp, panels::human_size};

pub mod folders_ui;

/// What a section of the page asked for; the page runs it once the screen has been shown.
pub(crate) enum Asked {
    Select(&'static str),
    Unpin(&'static str),
    PinTools,
    /// Choose the library folder (the offer on Home without one).
    ChooseLibrary,
}

/// Tool tiles keyed by their position in the shown list.
struct Tools(usize);

impl DisplayOrder<usize> for Tools {
    fn len(&self) -> usize {
        self.0
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0).then_some(*key)
    }
}

impl ItemSource<usize> for Tools {
    fn size_hint(&self, _at: usize) -> SizeHint {
        SizeHint::Aspect(1.0)
    }
}

/// The tile of tool group `g`; `unpinnable` adds the hover action that takes it off Home.
fn tool_tile(g: &'static ToolGroup, unpinnable: bool) -> Tile<'static> {
    let hue = DataColor::new(egui::Color32::from_rgb(g.hue[0], g.hue[1], g.hue[2]));
    let tile = Tile::new(tl!(g.label).to_string()).icon(IconId::new(g.icon)).hue(hue);
    if unpinnable { tile.action(IconId::new("close"), CommandRef::new("home.unpin_tool")) } else { tile }
}

/// A grid of the tools `groups`; a click selects a tool and, with `unpinnable`, the hover action unpins it.
///
/// The start page scrolls as a whole, so the grid takes the height of its rows and owns no scroll.
pub(crate) fn tool_grid(ui: &mut egui::Ui, name: &str, groups: &[&'static ToolGroup], unpinnable: bool, asked: &RefCell<Vec<Asked>>) {
    let out = TileGrid::<usize>::new(name.to_string()).activate(ActivateOn::Click).natural_height(true).show_items(
        ui,
        &Tools(groups.len()),
        &mut |key, _| tool_tile(groups[*key], unpinnable),
    );
    for event in out.response.events {
        match event {
            CollectionEvent::Activate(key) => {
                if let Some(g) = groups.get(key) {
                    asked.borrow_mut().push(Asked::Select(g.id));
                }
            }
            CollectionEvent::Item(key, TilePartEvent::Action(0)) => {
                if let Some(g) = groups.get(key) {
                    asked.borrow_mut().push(Asked::Unpin(g.id));
                }
            }
            _ => {}
        }
    }
}

/// The "Pinned Tools" section: its heading with "Pin a tool…", then the pinned tools' grid.
pub(crate) fn pinned_tools_section(ui: &mut egui::Ui, pinned_tools: &[&'static ToolGroup], asked: &RefCell<Vec<Asked>>) {
    // The heading is the page's, with "Pin a tool…" at its end, as the framework's own sections show theirs.
    let _ = Section::fixed(tl!("Pinned Tools").to_string())
        .strength(HeaderStrength::Heading)
        .quiet_header()
        .header_gap(Gap::Section)
        .controls(|ui, _| {
            if Button::new(tl!("Pin a tool…").to_string()).id_salt("pin-a-tool").variant(Variant::GHOST).icon(IconId::new("pin")).show(ui).clicks > 0
            {
                asked.borrow_mut().push(Asked::PinTools);
            }
        })
        .show(ui, |ui, _| {
            if pinned_tools.is_empty() {
                let _ = Notice::new(Tone::Neutral, tl!("Pin your favorite tools here for quick access.").to_string()).show(ui);
            } else {
                tool_grid(ui, tl!("Pinned Tools"), pinned_tools, true, asked);
            }
        });
}

/// Runs what the page's sections asked for.
pub(crate) fn run_asked(app: &mut MyAppApp, ctx: &egui::Context, asked: Vec<Asked>) {
    for ask in asked {
        match ask {
            Asked::Select(id) => app.select_tool(ctx, id),
            Asked::Unpin(id) => app.unpin_tool(id),
            // PLAN: assumed `MyAppApp::open_pin_tools(&mut self)` (pdf-dialogs-w9).
            Asked::PinTools => app.open_pin_tools(),
            Asked::ChooseLibrary => app.choose_library_folder(),
        }
    }
}

/// Draw the Home page: the pinned tools, the pinned folders and the recent files.
pub fn show(app: &mut MyAppApp, ui: &mut egui::Ui) {
    #[cfg(not(target_arch = "wasm32"))]
    app.refresh_pinned(ui.input(|i| i.time));
    #[cfg(not(target_arch = "wasm32"))]
    if app.library.root.is_some() {
        crate::library::ui::show(app, ui);
        return;
    }

    let files: Vec<RecentFile> = app
        .recent
        .iter()
        .map(|r| {
            let pages = crate::i18n::trn(crate::i18n::current(), r.pages as u64, "{n} page", "{n} pages");
            RecentFile::new(r.path.as_str(), r.name.as_str()).note(format!("{pages} · {}", human_size(r.size)))
        })
        .collect();
    #[cfg(not(target_arch = "wasm32"))]
    let pinned_folders = app.pinned_folders(&Env::of(ui));

    let pinned_tools: Vec<&'static ToolGroup> = app.pinned_tools.iter().filter_map(|id| catalog::group(id)).collect();
    let asked = RefCell::new(Vec::new());

    // PLAN: assumed fields `recent_view: RecentView` and `recent_sort: RecentSort` on MyAppApp (pdf-hub-w1).
    let (mut view, mut sort) = (app.recent_view, app.recent_sort);
    let mut screen = StartScreen::new(craft::ui::contract::Bind::bound(&mut view), craft::ui::contract::Bind::bound(&mut sort), &files)
        .max_recent(app.recent_limit)
        // Production's start screen: heading-strength section titles (Clear recent beside Recent) and the pinned
        // folders above the recent files.
        .heading_sections()
        .pinned_first()
        .offers_new(false)
        // Open is in the title bar, as in production.
        .offers_open(false)
        .pinned_title(tl!("Folders").to_string())
        .drop_hint(tl!("Files you open in MyApp appear here. Drop a PDF anywhere to open it.").to_string())
        .section(StartPlace::BeforeRecent, |ui, _| {
            #[cfg(not(target_arch = "wasm32"))]
            crate::library::ui::offer(ui, &asked);
            pinned_tools_section(ui, &pinned_tools, &asked);
        });
    #[cfg(not(target_arch = "wasm32"))]
    {
        screen = screen.pinned(&pinned_folders);
    }
    let actions = screen.show(ui).actions;
    app.recent_view = view;
    app.recent_sort = sort;

    for action in actions {
        match action {
            StartAction::Open => app.open_dialog(),
            StartAction::OpenRecent(path) | StartAction::OpenPinnedFile(path) => app.open_recent(&path.to_string_lossy()),
            StartAction::RemoveRecent(path) => {
                let path = path.to_string_lossy();
                app.recent.retain(|r| r.path != path);
            }
            StartAction::ClearRecent => {
                app.execute(ui.ctx(), "file.clear_recent");
            }
            #[cfg(not(target_arch = "wasm32"))]
            StartAction::RevealRecent(path) | StartAction::OpenPinned(path) => crate::menus::tab_context::reveal_on_jobs(app, path),
            StartAction::PinFolder => app.pin_folder_dialog(),
            StartAction::UnpinFolder(path) => app.unpin_folder(&path.to_string_lossy()),
            StartAction::FoldPinned(path) => app.pinned.toggle_collapsed(&path.to_string_lossy()),
            StartAction::ExpandPinned(path) => app.pinned.toggle_expanded(&path.to_string_lossy()),
            _ => {}
        }
    }
    run_asked(app, ui.ctx(), asked.into_inner());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_lists_a_pinned_tool_once_and_no_recommended_tools_or_community_card() {
        use egui_kittest::kittest::Queryable;
        let label = catalog::group("edit").map_or("", |g| g.label);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1500.0, 1200.0)).build_eframe(|cc| {
            crate::MyAppApp::install_runtime(&cc.egui_ctx);
            {
                let info = craft::host::AppInfo { id: "myapp", name: "MyApp", version: "0" };
                let jobs = std::sync::Arc::new(craft::host::ManualJobs::new());
                let host = craft::host::Host::builder(info).jobs(jobs).build();
                let mut app = MyAppApp::for_unit_tests_on(std::sync::Arc::new(host));
                app.set_option(&egui::Context::default(), "language", "en").ok();
                app.pinned_tools = vec!["edit".into()];
                app
            }
        });
        h.run_steps(4);
        let pinned = h.query_by_role_and_label(egui::accesskit::Role::ListBox, tl!("Pinned Tools")).expect("the pinned tools grid shows");
        assert_eq!(pinned.query_all_by_role_and_label(egui::accesskit::Role::ListItem, tl!(label)).count(), 1, "one tile for the tool");
        assert!(h.query_by_role_and_label(egui::accesskit::Role::ListBox, tl!("Recommended tools")).is_none(), "no recommended tools");
        assert!(h.query_by_label("Join the MyOrg community").is_none(), "no community card");
        assert!(h.query_by_label("Welcome to MyApp").is_none(), "no welcome heading");
    }
}
