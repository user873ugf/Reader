//! The Paper view: a book's pages restyled for reading, in the reader's own typefaces, sizes, spacing, margins and colours.
//! No word changes its line and no line its page: each stays where the book puts it, in columns and tables too, and the page
//! grows with larger text. A page whose text can't be set again faithfully (a scan, text over a drawing) is left as it is and
//! says why.
//!
//! [`Book::learn`] reads how the book is set, [`Sheet::read`] what a page holds and the part each paragraph plays,
//! [`set()`] places it as a [`PaperText`] says, and [`rewrite`] draws the result on a copy of the document. The book's own
//! file is never written.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod face;
mod place;
mod read;
mod set;
mod style;
mod write;

pub use face::{BOOK, Face, Faces, MONO, alone};
pub use place::PageMap;
pub use read::{Block, Book, Content, Reason, Sheet};
pub use set::{Kept, Placed, SetPage, Setting, Shape, set};
pub use style::{Align, Border, Case, Fit, Fix, HeaderText, Look, MARGINS, NumberPlace, NumberStyle, Ornament, PaperText, Role, SIZES};
pub use write::{Fonts, embed, look_of, rewrite};

/// A box on the page in points, y down from its top left: `[left, top, right, bottom]`.
pub type Rect = [f32; 4];

pub(crate) fn union(a: Rect, b: Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Whether the boxes share an area.
pub(crate) fn meet(a: Rect, b: Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Whether the middle of `inner` is in `outer`.
pub(crate) fn holds(outer: Rect, inner: Rect) -> bool {
    let (x, y) = ((inner[0] + inner[2]) / 2.0, (inner[1] + inner[3]) / 2.0);
    outer[0] <= x && x <= outer[2] && outer[1] <= y && y <= outer[3]
}

#[cfg(test)]
mod tests;
