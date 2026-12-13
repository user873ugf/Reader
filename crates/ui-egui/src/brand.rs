//! The brand mark, drawn from `docs/brand/placeholder-mark.svg`. PLACEHOLDER: a generic mark until the new
//! project has its own logo. The pictures come from the framework's SVG source, which bounds the decode and draws
//! nothing for bytes it cannot read.

use craft::ui::contract::Show as _;
use craft::ui::display::{Picture, PictureSize};

const MARK: &[u8] = include_bytes!("../../../docs/brand/placeholder-mark.svg");

/// The square brand mark at `size`.
pub(crate) fn mark(ui: &mut egui::Ui, size: PictureSize) {
    let _ = Picture::svg("MyOrg".to_string(), MARK).extent(size).show(ui);
}
