//! Settings ▸ Keyboard shortcuts: the framework's shortcuts dialog over the catalog the keys run on, where the person
//! changes a command's keys (the dialog asks before taking keys another command holds) and puts them back, and the
//! keys the document view handles itself, listed read-only. A change runs at once and is saved.

use craft::keymap::{CommandDef, Keymap, Overrides, Platform, Scopes};
use craft::menu::shortcuts::{DialogState, FixedRow, Options, ShortcutsDialog};

use crate::MyAppApp;
use crate::commands::{
    ACTUAL_SIZE, COPY, FIND_NEXT, FIND_PREV, FIRST_PAGE, FIT_WIDTH, LAST_PAGE, PAGE_LEVEL, PAGE_NEXT, PAGE_PREV, ROTATE_CCW, ROTATE_CW, SELECT_ALL,
    ZOOM_IN, ZOOM_OUT,
};

/// The open shortcuts window: its state, the keymap it lists and how it behaves.
pub(crate) struct ShortcutsSession {
    state: DialogState,
    keymap: Keymap,
    options: Options,
    /// The interface language the keymap's labels are in.
    language: &'static str,
}

/// The keymap the window lists: the catalog the keys run on, its labels in the current interface
/// language and each command filed under the menu that lists it. The catalog itself keeps the
/// English labels, and an English label stays an alias, so search finds a command by either.
pub(crate) fn keymap(ctx: &egui::Context, overrides: &Overrides) -> Keymap {
    let defs = crate::commands::catalog::shared_catalog(crate::commands::mac_shortcuts(ctx))
        .map(|c| c.defs().iter().map(localized).collect())
        .unwrap_or_default();
    Keymap::new(defs, Scopes::new(), Platform::of_egui(ctx.os())).with_overrides(overrides.clone())
}

/// `def` as the window shows it: labelled as the menus label it, under its menu bar path.
fn localized(def: &CommandDef) -> CommandDef {
    let mut def = def.clone();
    let english = std::mem::take(&mut def.label);
    def.label = crate::i18n::menu_label(&def.command.id, &english);
    if def.paths.is_empty()
        && let Some(menu) = crate::menus::menu_path(&def.command.id)
    {
        def.paths.push(menu.iter().map(|title| (*title).to_owned()).chain([english.clone()]).collect());
    }
    if def.label != english {
        def.aliases.push(english);
    }
    def
}

/// The keys the document view handles itself, which no catalog command binds.
fn fixed_rows(ctx: &egui::Context) -> Vec<FixedRow> {
    let mac = crate::commands::mac_shortcuts(ctx);
    let key = |s: myapp_engine::commands::Shortcut| crate::commands::shortcut_text(s, mac);
    let pair = |a, b| format!("{} / {}", key(a), key(b));
    // Key names, translated where a catalog has them (not scanned as UI literals).
    let named = |k: &str| tl!(k).to_string();
    let scroll = crate::i18n::fmt(tl!("Zoom in / out (also pinch or {key}-scroll)"), &[("key", myapp_engine::commands::Shortcut::command_name(mac))]);
    let first_last = format!("{} / {}, {}", crate::i18n::key_name("Home"), crate::i18n::key_name("End"), pair(FIRST_PAGE, LAST_PAGE));
    let group = tl!("Document view");
    // PLAN: `.chord(Trigger)` where a catalog binding could clash needs the engine `Shortcut` to `Trigger` conversion (pdf-chrome-w9's catalog)
    [
        (pair(FIND_NEXT, FIND_PREV), tl!("Next / previous match").to_string()),
        (key(COPY), tl!("Copy selected text").to_string()),
        (named("Double-click"), tl!("Select a word").to_string()),
        (crate::i18n::key_name("Esc").to_string(), tl!("Clear selection / close find").to_string()),
        (key(ACTUAL_SIZE), tl!("Actual size").to_string()),
        (key(PAGE_LEVEL), tl!("Zoom to page level").to_string()),
        (key(FIT_WIDTH), tl!("Fit to width").to_string()),
        (pair(ZOOM_IN, ZOOM_OUT), scroll),
        (pair(ROTATE_CW, ROTATE_CCW), tl!("Rotate view").to_string()),
        (first_last, tl!("First / last page").to_string()),
        (format!("← / →, {}", pair(PAGE_PREV, PAGE_NEXT)), tl!("Previous / next page").to_string()),
        (named("V"), tl!("Select (V)").to_string()),
        (named("H / Space (hold)"), tl!("Hand (H)").to_string()),
        (crate::i18n::key_name("Delete").to_string(), tl!("Delete selected pages (Organize)").to_string()),
        (key(SELECT_ALL), tl!("Select all pages (Organize)").to_string()),
    ]
    .into_iter()
    .map(|(keys, label)| FixedRow::new(group, label, keys))
    .collect()
}

impl MyAppApp {
    /// Gives command `command` the keys `keys` (`+`-joined chords, `,` between several; empty for none), or its default
    /// keys again for `default`, as Settings ▸ Keyboard shortcuts does; refused for an unknown command, keys that don't
    /// read, or keys another command holds. The change runs at once and is saved.
    pub(crate) fn set_shortcut(&mut self, ctx: &egui::Context, command: &str, keys: &str) -> Result<(), String> {
        let mut keymap = keymap(ctx, &self.shortcut_overrides);
        let command = craft::keymap::CommandRef::new(command);
        if keymap.bindable(&command).is_none() {
            return Err(format!("no command {} takes keys", command.id));
        }
        if keys.trim() == "default" {
            keymap.reset(&command);
        } else {
            let bindings = keys
                .split(',')
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(|text| craft::keymap::Binding::parse(text).map_err(|e| format!("{text}: {e}")))
                .collect::<Result<Vec<_>, _>>()?;
            keymap.set_bindings(&command, bindings, craft::keymap::Policy::Refuse).map_err(|e| format!("{keys}: {e}"))?;
        }
        self.shortcut_overrides = std::sync::Arc::new(keymap.overrides().clone());
        self.save_settings();
        Ok(())
    }

    /// Opens the shortcuts window (Settings ▸ Keyboard shortcuts, `help.shortcuts`). `ctx` words the fixed rows' keys.
    // PLAN: the sheet gives `open_shortcuts()`; the fixed rows' key names need the context, so callers pass it (pdf-hub-w3, pdf-chrome-w10)
    pub(crate) fn open_shortcuts(&mut self, ctx: &egui::Context) {
        let mut options = Options::default();
        options.fixed = fixed_rows(ctx);
        // The catalog the keys run on, in the app scope, with the person's changes; the page view's own keys are the
        // fixed rows.
        let keymap = keymap(ctx, &self.shortcut_overrides);
        self.shortcuts = Some(ShortcutsSession { state: DialogState::new(), keymap, options, language: crate::i18n::current().code() });
    }

    /// Shows the shortcuts window for one pass; closing it drops the session.
    pub(crate) fn show_shortcuts(&mut self, ui: &mut egui::Ui) {
        let Some(session) = self.shortcuts.as_mut() else {
            return;
        };
        let ShortcutsSession { state, keymap: listed, options, language } = session;
        options.fixed = fixed_rows(ui.ctx());
        // The interface language changed while the window is open: list the labels in the new one.
        if *language != crate::i18n::current().code() {
            *listed = keymap(ui.ctx(), listed.overrides());
            *language = crate::i18n::current().code();
        }
        ShortcutsDialog::new(listed).options(options).show(ui, state);
        // An edit runs at once, in the menus and the keys, and is saved; Cancel puts the keymap back as it was when the
        // window opened, which this hands on the same way.
        let changed = (*listed.overrides() != *self.shortcut_overrides).then(|| listed.overrides().clone());
        let open = state.is_open();
        if let Some(overrides) = changed {
            self.shortcut_overrides = std::sync::Arc::new(overrides);
            self.save_settings();
        }
        if !open {
            self.shortcuts = None;
        }
    }
}
