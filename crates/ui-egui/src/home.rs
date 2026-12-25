//! The library page, shown while no document is: what there is to read on the start side ([`side`]), and beside it the
//! covers of the library section or pinned folder chosen, or the recent files (local only, never another app's list) on
//! the framework's start screen.

use std::cell::Cell;

use craft::ui::contract::Bind;
#[cfg(not(target_arch = "wasm32"))]
use craft::ui::runtime::env::Env;
use craft::ui::shell::{RecentFile, StartAction, StartPlace, StartScreen};

use crate::{MyAppApp, panels::human_size};

pub mod folders_ui;
pub(crate) mod side;

/// Draw the library page.
pub fn show(app: &mut MyAppApp, ui: &mut egui::Ui) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let now = ui.input(|i| i.time);
        app.refresh_pinned(now);
        app.refresh_library(now);
    }
    side::beside(app, ui, |app, ui| {
        #[cfg(not(target_arch = "wasm32"))]
        if app.home_section() != crate::library::RECENT {
            crate::library::ui::shelf(app, ui);
            return;
        }
        recent(app, ui);
    });
}

/// The recent files, with the pinned folders' newest files under them; without a library, the offer to choose its
/// folder comes first.
fn recent(app: &mut MyAppApp, ui: &mut egui::Ui) {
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
    let choose = Cell::new(false);
    let offer = cfg!(not(target_arch = "wasm32")) && app.library.root.is_none();

    let (mut view, mut sort) = (app.recent_view, app.recent_sort);
    let mut screen = StartScreen::new(Bind::bound(&mut view), Bind::bound(&mut sort), &files)
        .max_recent(app.recent_limit)
        .heading_sections()
        .offers_new(false)
        // Open is at the foot of the start side.
        .offers_open(false)
        .pinned_title(tl!("Folders").to_string())
        .drop_hint(tl!("Files you open in MyApp appear here. Drop a PDF anywhere to open it.").to_string())
        .section(StartPlace::BeforeRecent, |ui, _| {
            if offer {
                #[cfg(not(target_arch = "wasm32"))]
                choose.set(crate::library::ui::offer(ui));
                #[cfg(target_arch = "wasm32")]
                let _ = ui;
            }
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
    if choose.get() {
        app.choose_library_folder();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_lists_a_pinned_tool_once_and_no_recommended_tools_or_community_card() {
        use egui_kittest::kittest::Queryable;
        let label = myapp_engine::catalog::group("edit").map_or("", |g| g.label);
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
        let pinned = h.query_by_role_and_label(egui::accesskit::Role::List, tl!("Pinned Tools")).expect("the pinned tools list shows");
        assert_eq!(pinned.query_all_by_role_and_label(egui::accesskit::Role::ListItem, tl!(label)).count(), 1, "one row for the tool");
        assert!(h.query_by_role_and_label(egui::accesskit::Role::List, tl!("Recommended tools")).is_none(), "no recommended tools");
        assert!(h.query_by_label("Join the MyOrg community").is_none(), "no community card");
        assert!(h.query_by_label("Welcome to MyApp").is_none(), "no welcome heading");
    }
}
