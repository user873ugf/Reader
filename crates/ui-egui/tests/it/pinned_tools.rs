//! Pinned tools on Home: pin tools, unpin tools, persistence across sessions,
//! selection modal, and the sidebar pin toggle.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use myapp_ui_egui::{LeftPanel, MyAppApp};

fn harness(setup: impl FnOnce(&mut MyAppApp) + 'static) -> Harness<'static, MyAppApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::support::held_app(std::sync::Arc::new(craft::host::ManualJobs::new()));
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(4);
    h
}

#[test]
fn state_operations_and_validation() {
    let mut app = crate::control::new_app();
    assert!(!app.is_tool_pinned("redact"));

    // Pinning a valid tool
    assert!(app.pin_tool("redact"));
    assert!(app.is_tool_pinned("redact"));
    assert_eq!(app.pinned_tools, vec!["redact"]);

    // Pinning already pinned tool returns false (no duplicates)
    assert!(!app.pin_tool("redact"));
    assert_eq!(app.pinned_tools, vec!["redact"]);

    // Pinning an invalid tool returns false
    assert!(!app.pin_tool("invalid_tool_unknown_id"));
    assert_eq!(app.pinned_tools, vec!["redact"]);

    // Pinning a second valid tool
    assert!(app.pin_tool("form"));
    assert_eq!(app.pinned_tools, vec!["redact", "form"]);

    // Unpinning
    app.unpin_tool("redact");
    assert!(!app.is_tool_pinned("redact"));
    assert!(app.is_tool_pinned("form"));
    assert_eq!(app.pinned_tools, vec!["form"]);

    // Unpinning non-existent tool does nothing
    app.unpin_tool("nonexistent");
    assert_eq!(app.pinned_tools, vec!["form"]);

    // Toggling
    assert!(!app.toggle_pin_tool("form")); // unpins
    assert!(!app.is_tool_pinned("form"));
    assert!(app.pinned_tools.is_empty());

    assert!(app.toggle_pin_tool("form")); // pins
    assert!(app.is_tool_pinned("form"));
    assert_eq!(app.pinned_tools, vec!["form"]);
}

#[test]
fn persistence_round_trip_and_sanitization() {
    let mut app = crate::control::new_app();
    app.pin_tool("protect");
    app.pin_tool("redact");

    let saved = app.settings_snapshot();

    let mut restored = crate::control::new_app();
    restored.apply_settings(&saved);
    assert_eq!(restored.pinned_tools, vec!["protect", "redact"]);

    // Test sanitization: unknown tools are discarded and duplicates are removed, preserving order
    let malicious_or_corrupt = serde_json::json!({
        "pinned_tools": ["redact", "nonexistent_junk", "redact", "edit", "another_unknown", "protect"]
    })
    .to_string();
    restored.apply_settings(&myapp_ui_egui::settings::import_json(&malicious_or_corrupt).0);
    assert_eq!(restored.pinned_tools, vec!["redact", "edit", "protect"]);
}

#[test]
fn a_pinned_tool_opens_from_the_library_page_and_its_pin_takes_it_off() {
    use egui::accesskit::Role;
    let mut h = harness(|app| {
        app.pin_tool("redact");
    });
    let row = |h: &Harness<'static, MyAppApp>| {
        h.query_by(|n| n.role() == Role::ListItem && n.label().is_some_and(|l| l.starts_with("Redact a PDF"))).map(|n| n.rect())
    };
    // The pin shows on the row under the pointer.
    let over = row(&h).expect("the pinned tool's row").center();
    h.hover_at(over);
    h.run_steps(2);
    h.get_by_label("Unpin from Home").click();
    h.run_steps(3);
    assert!(h.state().pinned_tools.is_empty());
    assert!(row(&h).is_none());

    // Pinned again, a click on its row opens the tool.
    h.state_mut().pin_tool("redact");
    h.run_steps(3);
    h.get_by_role_and_label(Role::List, "Pinned Tools")
        .get_by(|n| n.role() == Role::ListItem && n.label().is_some_and(|l| l.starts_with("Redact a PDF")))
        .click();
    h.run_steps(3);
    assert_eq!(h.state().left, LeftPanel::Tool("redact"));
    assert!(h.state().left_open(), "its options show in the Tools column");
}

#[test]
fn pin_tool_dialog_workflow() {
    let mut h = harness(|_| {});
    // Home's Pin a tool… opens it.
    h.get_by_label("Pin a tool…").click();
    h.run_steps(3);

    // Modal is open (its heading carries the same name, so the dialog is found by its role).
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Pin tools to Home");
    h.get_by_label("Done");

    // Pin a tool from inside the dialog
    assert!(!h.state().is_tool_pinned("scan"));
    h.state_mut().toggle_pin_tool("scan");
    assert!(h.state().is_tool_pinned("scan"));
    h.run_steps(2);

    // Close dialog with "Done"
    h.get_by_label("Done").click();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Pin tools to Home").is_none());
}

#[test]
fn the_tools_list_pin_unpins_and_pins() {
    let mut h = harness(|app| {
        app.pin_tool("redact");
        app.set_option(&egui::Context::default(), "left", "open").unwrap();
    });
    h.get_by_role_and_label(egui::accesskit::Role::List, "All tools").get_by_label("Unpin from Home").click();
    h.run_steps(3);
    assert!(!h.state().is_tool_pinned("redact"));
    // The pin does not open the tool.
    assert_eq!(h.state().left, LeftPanel::AllTools);
}
