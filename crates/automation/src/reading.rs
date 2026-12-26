//! Reading colours: Acrobat's Replace Document Colors as a tool (#897, app-agents.md rule 14).
//!
//! A per-document view setting: solid text and line-art paints remap for readability and the
//! page clears to the setting's background when rendering. The file itself never changes.

use myapp_engine::paper::Paper;
use myapp_engine::paper_text::PaperText;
use myapp_render::ReadingColors;
use serde_json::{Value, json};

use crate::error::failed;
use crate::paths::write_atomic;
use crate::{Args, Automation, Result, ToolError};

/// The modes `ReadingColors::parse` accepts, for error messages.
const MODES: &str = "off, black-on-white, white-on-black, yellow-on-black, green-on-black, custom";

impl Automation {
    /// Set the document's reading colours. Colours are only meaningful with `mode: "custom"`;
    /// `parse` enforces the rest and its errors are actionable.
    pub(crate) fn view_reading_colors(&mut self, a: &Args) -> Result<Value> {
        let id = self.doc(a)?.id;
        let Some(mode) = a.opt_str("mode")? else {
            return Err(ToolError::InvalidArgs(format!("mode is required (one of: {MODES})")));
        };
        let colors = ReadingColors::parse(mode, a.opt_str("text")?, a.opt_str("background")?, a.opt_bool("only_black")?, a.opt_bool("line_art")?)
            .map_err(ToolError::InvalidArgs)?;
        if self.session.set_reading_colors(id, colors) {
            // Cached renderers baked the old setting into their config; page_render must re-read it.
            self.renderers.remove(&id);
        }
        Ok(json!({
            "mode": colors.mode_name(),
            "text": colors.text_hex(),
            "background": colors.background_hex(),
            "only_black": colors.params.is_some_and(|p| p.only_black),
            "line_art": colors.params.is_some_and(|p| p.line_art),
        }))
    }

    /// Writes the document as a Paper template sets it, in its reading colours.
    pub(crate) fn doc_export_paper(&mut self, a: &Args) -> Result<Value> {
        let text = match a.get("template") {
            Some(template) => template_of(template)?,
            None => PaperText::default(),
        };
        let doc = self.doc_to_copy(a)?;
        let path = self.resolve(a.str("path")?, true)?;
        let job = doc.paper_file(Paper { text, fixes: Vec::new() });
        let (bytes, missing) = job.file(&|| false).map_err(failed)?;
        write_atomic(&path, &bytes)?;
        Ok(json!({ "path": path.to_string_lossy(), "bytes": bytes.len(), "missing_fonts": missing }))
    }
}

/// The template `given` states, its values within their ranges. A name it doesn't know is refused, so a typo shows.
fn template_of(given: &Value) -> Result<PaperText> {
    let invalid = |e: String| ToolError::InvalidArgs(format!("template: {e}"));
    let text: PaperText = serde_json::from_value(given.clone()).map_err(|e| invalid(e.to_string()))?;
    let known = serde_json::to_value(&text).map_err(|e| invalid(e.to_string()))?;
    let unknown = |given: &Value, known: &Value| given.as_object().and_then(|g| g.keys().find(|k| known.get(k.as_str()).is_none()).cloned());
    let parts = given.as_object().into_iter().flatten().filter(|(_, v)| v.is_object());
    let inside = parts.filter_map(|(part, look)| unknown(look, known.get(part)?).map(|k| format!("{part}.{k}")));
    if let Some(name) = unknown(given, &known).or_else(|| inside.into_iter().next()) {
        return Err(invalid(format!("unknown name {name:?}")));
    }
    Ok(text.clamped())
}
