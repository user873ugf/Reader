//! Theme preferences stay in sync across both menus, OS changes and saved settings. The mode a
//! frame resolved is read from `ui.state` (filled from the frame's resolved `RootEnv`), the saved
//! choice from the settings the app would write.

use craft::theme::ModeChoice;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use myapp_ui_egui::MyAppApp;
use myapp_ui_egui::settings::import_json;
use serde_json::json;

use crate::control::{ControlClient, answer, call, new_app, ok, send};
use crate::support::AppHarness as _;

/// An app whose first frame has not run, restored from `settings` when given, on a desktop that
/// says `system`; the control channel is attached.
fn harness_with(settings: Option<&'static str>, system: Option<egui::Theme>, run: bool) -> (Harness<'static, MyAppApp>, ControlClient) {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut h = Harness::builder().with_size(egui::vec2(1100.0, 800.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            if let Some(json) = settings {
                app.apply_settings(&import_json(json).0);
            }
            app.attach_control(craft::automation::ControlChannel::new(rx), None);
            app
        }
    });
    os_theme(&mut h, system);
    if run {
        h.run_steps(4);
    }
    (h, tx)
}

/// The desktop reports `theme` as the windowing integration does: the raw input's field, and an
/// `Event::SystemTheme` for a scheme it knows. An integration never reports a known scheme as gone.
fn os_theme(h: &mut Harness<'static, MyAppApp>, theme: Option<egui::Theme>) {
    let input = h.input_mut();
    input.system_theme = theme;
    if let Some(theme) = theme {
        input.events.push(egui::Event::SystemTheme(theme));
    }
}

fn harness() -> (Harness<'static, MyAppApp>, ControlClient) {
    harness_with(None, Some(egui::Theme::Dark), true)
}

/// The choice the app would save now.
fn saved_choice(h: &Harness<'static, MyAppApp>) -> ModeChoice {
    h.state().settings_snapshot().layout.theme.expect("the snapshot names the choice")
}

/// The preference the app holds (`System`, `Light` or `Dark`) and the mode its last frame resolved
/// (`Light` or `Dark`), as `ui.state` reports them, and the choice the saved settings hold.
fn assert_theme(h: &mut Harness<'static, MyAppApp>, c: &ControlClient, preference: &str, mode: &str) {
    let state = ok(h, c, "ui.state", json!({}));
    assert_eq!(state["theme_preference"], preference);
    assert_eq!(state["theme"], mode);
    let choice = match preference {
        "Light" => ModeChoice::Light,
        "Dark" => ModeChoice::Dark,
        _ => ModeChoice::System,
    };
    assert_eq!(saved_choice(h), choice, "the saved choice follows the preference");
}

/// A click on the title bar's theme button cycles Light, Dark, System.
fn click_toolbar(h: &mut Harness<'static, MyAppApp>, label: &str) {
    // The button, not the tip that shows while the pointer is still over it from the last click.
    h.get_by_role_and_label(egui::accesskit::Role::Button, &format!("Display theme: {label}")).click();
    h.run_steps(3);
}

fn open_view_menu(h: &mut Harness<'static, MyAppApp>) {
    crate::support::open_menu(h, "View");
    assert!(h.query_by_label("Switch light / dark theme").is_none());
    crate::support::menu_row(h, "Display theme").hover();
    h.run_steps(3);
    for choice in ["Use system setting", "Light gray", "Dark gray"] {
        h.get_by_label(choice);
    }
}

/// A fresh install opens in the Gray theme whatever the desktop's appearance; following the desktop (#1248) is a choice,
/// light where the desktop says nothing, and a saved choice wins.
#[test]
fn a_fresh_install_is_gray_and_can_follow_the_system_theme() {
    let (mut h, c) = harness_with(None, Some(egui::Theme::Light), true);
    assert_theme(&mut h, &c, "Dark", "Dark");
    assert_eq!(ok(&mut h, &c, "ui.state", json!({}))["dark_theme"], "gray");
    h.set_option("theme", "system").unwrap();
    h.run_steps(3);
    assert_theme(&mut h, &c, "System", "Light");
    let (mut quiet, qc) = harness_with(None, None, true);
    quiet.set_option("theme", "system").unwrap();
    quiet.run_steps(3);
    assert_theme(&mut quiet, &qc, "System", "Light");
    let (mut saved, sc) = harness_with(Some(r#"{"theme":"Light"}"#), Some(egui::Theme::Dark), true);
    assert_theme(&mut saved, &sc, "Light", "Light");
}

/// Settings of an earlier version that still hold its default appearance take the new one; a theme or a mode the person
/// had picked stays, and so does an accent.
#[test]
fn untouched_earlier_appearance_takes_the_new_default_and_a_choice_stays() {
    let look = |settings: &str| {
        let mut app = new_app();
        app.apply_settings(&import_json(settings).0);
        (app.theme_preference, app.light_theme.clone(), app.dark_theme.clone(), app.accent.clone())
    };
    let fresh = look("{}");
    assert_eq!(look(r#"{"theme":"System","light_theme":"gelo","dark_theme":"meia-noite"}"#), fresh, "never changed");
    let picked = look(r#"{"theme":"System","light_theme":"gelo","dark_theme":"oceano"}"#);
    assert_eq!((picked.0, picked.1.as_str(), picked.2.as_str()), (ModeChoice::System, "gelo", "oceano"));
    assert_eq!(look(r#"{"theme":"Light","light_theme":"gelo","dark_theme":"meia-noite"}"#).1, "gelo", "a mode picked keeps its theme");
    let mut app = new_app();
    app.set_option(&egui::Context::default(), "light_theme", "gelo").unwrap();
    app.set_option(&egui::Context::default(), "dark_theme", "meia-noite").unwrap();
    app.set_option(&egui::Context::default(), "theme", "system").unwrap();
    app.set_option(&egui::Context::default(), "accent", "teal").unwrap();
    let saved = app.settings_snapshot();
    let mut again = new_app();
    again.apply_settings(&saved);
    assert_eq!(
        (again.theme_preference, again.light_theme.as_str(), again.dark_theme.as_str(), again.accent.as_str()),
        (ModeChoice::System, "gelo", "meia-noite", "teal")
    );
}

#[test]
fn toolbar_and_view_menu_share_three_state_preferences() {
    let (mut h, c) = harness();
    h.set_option("theme", "system").unwrap();
    h.run_steps(3);
    // System on a dark desktop, shown dark. One click on, explicit light wins even on a
    // dark desktop.
    assert_theme(&mut h, &c, "System", "Dark");
    click_toolbar(&mut h, "Use system setting");
    assert_theme(&mut h, &c, "Light", "Light");
    click_toolbar(&mut h, "Light gray");
    assert_theme(&mut h, &c, "Dark", "Dark");
    click_toolbar(&mut h, "Dark gray");
    assert_theme(&mut h, &c, "System", "Dark");

    open_view_menu(&mut h);
    h.get_by_label("Light gray").click();
    h.run_steps(3);
    assert_theme(&mut h, &c, "Light", "Light");
    click_toolbar(&mut h, "Light gray");
    assert_theme(&mut h, &c, "Dark", "Dark");

    open_view_menu(&mut h);
    h.get_by_label("Use system setting").click();
    h.run_steps(3);
    assert_theme(&mut h, &c, "System", "Dark");
    os_theme(&mut h, Some(egui::Theme::Light));
    h.run_steps(3);
    assert_theme(&mut h, &c, "System", "Light");
    click_toolbar(&mut h, "Use system setting");
    click_toolbar(&mut h, "Light gray");
    // A manual choice exits system mode and survives subsequent OS changes.
    os_theme(&mut h, Some(egui::Theme::Dark));
    h.run_steps(2);
    os_theme(&mut h, Some(egui::Theme::Light));
    h.run_steps(2);
    assert_theme(&mut h, &c, "Dark", "Dark");
}

/// The last release wrote `Light`, `Dark` and `System` capitalised and this one writes them in
/// lower case; both read, and a value that is neither leaves the default.
#[test]
fn saved_preferences_restore_with_legacy_light_dark_settings() {
    for (json, preference, mode) in [
        (r#"{"theme":"light"}"#, "Light", "Light"),
        (r#"{"theme":"dark"}"#, "Dark", "Dark"),
        (r#"{"theme":"system","accent":"theme"}"#, "System", "Light"),
        (r#"{"theme":"Dark"}"#, "Dark", "Dark"),
        (r#"{"theme":"Light"}"#, "Light", "Light"),
        (r#"{"theme":"System","accent":"theme"}"#, "System", "Light"),
        (r#"{"theme":"Purple","accent":"theme"}"#, "Dark", "Dark"),
    ] {
        let (mut h, c) = harness_with(Some(json), None, true);
        assert_theme(&mut h, &c, preference, mode);
    }
    // What one app saves, another reads back.
    let (mut h, c) = harness();
    ok(&mut h, &c, "ui.set", json!({"key": "theme", "value": "dark"}));
    let snapshot = h.state().settings_snapshot();
    let (mut restored, rc) = harness_with(None, None, true);
    restored.state_mut().apply_settings(&snapshot);
    restored.run_steps(2);
    assert_theme(&mut restored, &rc, "Dark", "Dark");
}

/// A theme command or option sent before the first frame takes effect on that frame.
#[test]
fn commands_and_options_apply_before_the_first_frame() {
    let (mut h, c) = harness_with(None, None, false);
    let steps = [
        ("ui.command", json!({"id": "view.theme.dark"}), "Dark", "Dark"),
        ("ui.command", json!({"id": "view.theme.system"}), "System", "Light"),
        // The palette/control toggle goes through the same preference.
        ("ui.command", json!({"id": "view.theme"}), "Dark", "Dark"),
        ("ui.command", json!({"id": "view.theme.light"}), "Light", "Light"),
        ("ui.set", json!({"key": "theme", "value": "dark"}), "Dark", "Dark"),
    ];
    let mut waiting = Vec::new();
    for (method, params, ..) in &steps {
        waiting.push(send(&c, method, params.clone()));
        waiting.push(send(&c, "ui.state", json!({})));
    }
    let refused = send(&c, "ui.set", json!({"key": "theme", "value": "purple"}));
    let after = send(&c, "ui.state", json!({}));
    h.step();
    for (pair, (.., preference, mode)) in waiting.chunks(2).zip(&steps) {
        answer(&pair[0]).unwrap();
        let state = answer(&pair[1]).unwrap();
        assert_eq!(state["theme_preference"], *preference);
        assert_eq!(state["theme"], *mode);
    }
    assert!(answer(&refused).unwrap_err().contains("light, dark, or system"));
    assert_eq!(answer(&after).unwrap()["theme_preference"], "Dark");
    // The first frame itself drew with it.
    assert_theme(&mut h, &c, "Dark", "Dark");
}

#[test]
fn restored_system_tracks_native_input_without_rewriting_saved_preference() {
    let (mut h, c) = harness_with(Some(r#"{"theme":"system","accent":"theme"}"#), None, true);
    for (input, expected) in
        [(Some(egui::Theme::Dark), "Dark"), (Some(egui::Theme::Light), "Light"), (None, "Light"), (Some(egui::Theme::Dark), "Dark")]
    {
        os_theme(&mut h, input);
        h.run_steps(3);
        assert_theme(&mut h, &c, "System", expected);
    }
    for (manual, expected) in [("light", "Light"), ("dark", "Dark")] {
        ok(&mut h, &c, "ui.set", json!({"key": "theme", "value": manual}));
        for input in [Some(egui::Theme::Dark), Some(egui::Theme::Light), None] {
            os_theme(&mut h, input);
            h.run_steps(3);
            assert_theme(&mut h, &c, expected, expected);
        }
    }
    assert!(call(&mut h, &c, "ui.set", json!({"key": "theme", "value": "purple"})).is_err());
}

/// Settings ▸ Appearance: manual Light/Dark mode choices stay fixed across OS changes, Use system setting follows the OS
/// both ways, and the Light theme and Dark theme rows list only MyApp's own themes, each changing its own mode.
#[test]
fn preferences_theme_rows_and_use_system_setting_stay_in_sync() {
    use egui::accesskit::Role;
    /// Whether `choice` is the mode picked.
    fn chosen(h: &Harness<'static, MyAppApp>, choice: &str) -> bool {
        h.get_by_role_and_label(Role::RadioButton, choice).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    }
    /// The theme picked in the row `mode`.
    fn theme_in(h: &Harness<'static, MyAppApp>, mode: &str) -> Option<String> {
        h.get_by_role_and_label(Role::ComboBox, mode).accesskit_node().value()
    }
    fn pick(h: &mut Harness<'static, MyAppApp>, choice: &str) {
        h.get_by_role_and_label(Role::RadioButton, choice).scroll_to_me();
        h.run_steps(2);
        h.get_by_role_and_label(Role::RadioButton, choice).click();
        h.run_steps(3);
    }
    /// Picks `choice` in the row `mode`'s list.
    fn pick_theme(h: &mut Harness<'static, MyAppApp>, mode: &str, choice: &str) {
        h.get_by_role_and_label(Role::ComboBox, mode).scroll_to_me();
        h.run_steps(2);
        h.get_by_role_and_label(Role::ComboBox, mode).click();
        h.run_steps(4);
        // Only MyApp's own themes are offered, not the framework's.
        assert!(h.query_by_label("Solarized Dark").is_none() && h.query_by_label("Adwaita").is_none());
        h.get_by_role_and_label(Role::ListBoxOption, choice).scroll_to_me();
        h.run_steps(4);
        h.get_by_role_and_label(Role::ListBoxOption, choice).click();
        h.run_steps(4);
    }
    /// The theme the window wears, as `ui.state` reports it.
    fn worn(h: &mut Harness<'static, MyAppApp>, c: &ControlClient) -> String {
        ok(h, c, "ui.state", json!({}))["theme_id"].as_str().unwrap_or_default().to_string()
    }
    let (mut h, c) = harness();
    h.set_option("theme", "system").unwrap();
    h.run_steps(3);
    h.get_by_label("Display theme: Use system setting").click_secondary();
    h.run_steps(4);
    h.get_by_label("Appearance settings…").click();
    h.run_steps(10);
    // The OS is dark here.
    assert_theme(&mut h, &c, "System", "Dark");
    assert!(
        chosen(&h, "Use system setting")
            && theme_in(&h, "Light theme").as_deref() == Some("White")
            && theme_in(&h, "Dark theme").as_deref() == Some("Gray")
    );

    // Choosing Dark locks Dark even though the OS is already dark.
    pick(&mut h, "Dark");
    assert_theme(&mut h, &c, "Dark", "Dark");

    // Another dark theme changes the window while it is dark, and the app would save it.
    assert_eq!(worn(&mut h, &c), "myapp.white.gray.theme");
    pick_theme(&mut h, "Dark theme", "Ocean (earlier theme)");
    assert_eq!(worn(&mut h, &c), "myapp.white.oceano.theme", "the dark theme changed the window");
    assert_eq!(h.state().settings_snapshot().layout.dark_theme.as_deref(), Some("oceano"));

    // Choosing Light locks Light, and OS changes leave it alone; the light theme shows now.
    pick(&mut h, "Light");
    os_theme(&mut h, Some(egui::Theme::Light));
    h.run_steps(2);
    os_theme(&mut h, Some(egui::Theme::Dark));
    h.run_steps(2);
    assert_theme(&mut h, &c, "Light", "Light");
    pick_theme(&mut h, "Light theme", "Mist (earlier theme)");
    assert_eq!(worn(&mut h, &c), "myapp.nevoa.oceano.theme", "the light theme changed the window");

    // Use system setting follows the OS both ways after a manual choice.
    pick(&mut h, "Use system setting");
    assert_theme(&mut h, &c, "System", "Dark");
    os_theme(&mut h, Some(egui::Theme::Light));
    h.run_steps(3);
    assert_theme(&mut h, &c, "System", "Light");
}

/// The chosen themes are saved, read back, and a name this release has no theme for keeps the default; the control
/// channel sets them as the window does.
#[test]
fn chosen_themes_restore_and_unknown_ones_keep_the_default() {
    let (mut h, c) = harness_with(Some(r#"{"light_theme":"papel-frio","dark_theme":"indigo"}"#), None, true);
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!((state["light_theme"].as_str(), state["dark_theme"].as_str()), (Some("papel-frio"), Some("indigo")));
    let (mut odd, oc) = harness_with(Some(r#"{"light_theme":"purple","dark_theme":"gelo"}"#), None, true);
    let state = ok(&mut odd, &oc, "ui.state", json!({}));
    assert_eq!((state["light_theme"].as_str(), state["dark_theme"].as_str()), (Some("white"), Some("gray")));
    ok(&mut odd, &oc, "ui.set", json!({"key": "dark_theme", "value": "grafite"}));
    assert!(call(&mut odd, &oc, "ui.set", json!({"key": "dark_theme", "value": "gelo"})).is_err(), "a light theme is not a dark one");
    let snapshot = odd.state().settings_snapshot();
    assert_eq!(snapshot.layout.dark_theme.as_deref(), Some("grafite"));
}

/// Settings ▸ Appearance makes a theme of the person's own: a dark one saved under a name is worn in dark mode at once,
/// listed with MyApp's dark themes, kept after a restart, and deleting it brings back MyApp's default.
#[test]
fn a_theme_made_in_settings_is_worn_saved_and_deleted() {
    use egui::accesskit::Role;
    let (mut h, c) = harness_with(Some(r#"{"theme":"dark"}"#), None, true);
    h.set_size(egui::vec2(1400.0, 1500.0));
    h.run_steps(3);
    let stock = ok(&mut h, &c, "ui.state", json!({}))["theme_id"].clone();
    h.set_option("dialog", "preferences").unwrap();
    h.run_steps(3);
    crate::support::settings_tab(&mut h, "Appearance");
    h.get_by_role_and_label(Role::RadioGroup, "Theme kind").scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::RadioGroup, "Theme kind").get_by_label("For dark mode").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Theme name").scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Theme name").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Theme name").type_text("Late night");
    h.run_steps(3);
    h.get_by_label("Save and use this theme").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Save and use this theme").click();
    h.run_steps(4);
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["dark_theme"].as_str(), Some("custom:Late night"), "the new theme is chosen for dark mode");
    assert_ne!(state["theme_id"], stock, "the window wears it");
    assert!(h.query_by_label("Delete the theme Late night").is_some(), "Your themes lists it");

    let saved = h.state().settings_snapshot();
    let mut restored = new_app();
    restored.apply_settings(&saved);
    assert_eq!(restored.dark_theme, "custom:Late night", "it comes back after a restart");
    assert_eq!(restored.custom_themes.len(), 1);

    h.get_by_label("Delete the theme Late night").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Delete the theme Late night").click();
    h.run_steps(4);
    let state = ok(&mut h, &c, "ui.state", json!({}));
    assert_eq!(state["dark_theme"].as_str(), Some("gray"), "MyApp's default dark theme comes back");
    assert_eq!(state["theme_id"], stock);
}

/// The colour picker a Settings colour opens takes drags: the saturation and brightness square and the hue strip move
/// with the pointer. It was drawn inside the settings, which are held still while it is open, so it ignored them.
#[test]
fn the_colour_picker_over_settings_follows_a_drag() {
    use egui::accesskit::Role;
    let (mut h, _c) = harness_with(None, None, true);
    h.set_option("dialog", "preferences").unwrap();
    h.run_steps(3);
    crate::support::settings_tab(&mut h, "Appearance");
    h.get_by_role_and_label(Role::ColorWell, "Accent").scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::ColorWell, "Accent").click();
    h.run_steps(5);
    let value =
        |h: &Harness<'static, MyAppApp>, label: &str| h.get_by_role_and_label(Role::Slider, label).accesskit_node().value().map(|v| v.to_string());
    let drag = |h: &mut Harness<'static, MyAppApp>, from: egui::Pos2, to: egui::Pos2| {
        for event in [
            egui::Event::PointerMoved(from),
            egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
            egui::Event::PointerMoved(from.lerp(to, 0.5)),
            egui::Event::PointerMoved(to),
            egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE },
        ] {
            h.event(event);
            h.run_steps(1);
        }
    };
    let square = h.get_by_role_and_label(Role::Slider, "Saturation and brightness X").rect();
    let before = (value(&h, "Saturation and brightness X"), value(&h, "Saturation and brightness Y"));
    drag(&mut h, square.lerp_inside(egui::vec2(0.2, 0.8)), square.lerp_inside(egui::vec2(0.6, 0.3)));
    let after = (value(&h, "Saturation and brightness X"), value(&h, "Saturation and brightness Y"));
    assert_ne!(after, before, "the square follows the drag");
    let strip = h.get_by_role_and_label(Role::Slider, "Hue").rect();
    let hue = |h: &Harness<'static, MyAppApp>| h.get_by_role_and_label(Role::Slider, "Hue").accesskit_node().numeric_value();
    let before = hue(&h);
    drag(&mut h, strip.lerp_inside(egui::vec2(0.5, 0.1)), strip.lerp_inside(egui::vec2(0.5, 0.6)));
    assert_ne!(hue(&h), before, "the hue strip follows the drag");
}
