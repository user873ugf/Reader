//! What stays quiet in every window: the scroll bars, thin and only a little brighter under the pointer, and the cursor,
//! which never turns into the "blocked" sign.

use egui::style::ScrollStyle;
use egui::{Context, CursorIcon, FullOutput, Ui};

/// How wide a scroll bar is under the pointer, in the framework's lists and in egui's own scroll areas; at rest it is
/// half that.
pub(crate) const BAR: f32 = 4.0;

/// A thin scroll bar over the edge of what it scrolls: faint until the pointer is on it, with no track.
pub(crate) fn scroll_bar() -> ScrollStyle {
    ScrollStyle {
        bar_width: BAR,
        floating_width: BAR / 2.0,
        bar_outer_margin: 2.0,
        handle_min_length: 28.0,
        dormant_handle_opacity: 0.25,
        active_handle_opacity: 0.35,
        interact_handle_opacity: 0.6,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        ..ScrollStyle::floating()
    }
}

/// Keeps both on a context, whatever is shown in it.
struct Quiet;

/// Installs them on `ctx`; once is enough, and again does nothing.
pub(crate) fn install(ctx: &Context) {
    if ctx.plugin_opt::<Quiet>().is_none() {
        ctx.add_plugin(Quiet);
    }
}

impl egui::Plugin for Quiet {
    fn debug_name(&self) -> &'static str {
        "myapp.quiet"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        // The framework writes the styles anew with each theme.
        let bar = scroll_bar();
        if ui.global_style().spacing.scroll != bar {
            ui.all_styles_mut(|style| style.spacing.scroll = bar);
        }
    }

    fn output_hook(&mut self, _: &Context, output: &mut FullOutput) {
        let cursor = &mut output.platform_output.cursor_icon;
        if matches!(cursor, CursorIcon::NotAllowed | CursorIcon::NoDrop) {
            *cursor = CursorIcon::Default;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blocked_cursor_never_shows() {
        let ctx = Context::default();
        install(&ctx);
        install(&ctx);
        let shown = |icon| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| ui.set_cursor_icon(icon));
            output.textures_delta.clear();
            output.platform_output.cursor_icon
        };
        assert_eq!(shown(CursorIcon::NotAllowed), CursorIcon::Default);
        assert_eq!(shown(CursorIcon::NoDrop), CursorIcon::Default);
        assert_eq!(shown(CursorIcon::Text), CursorIcon::Text, "the others are left as they are");
    }
}
