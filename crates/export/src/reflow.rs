//! Reflowed reading: the pages' text as a flowing column, for a reader that sets it in its own font, size and
//! spacing. It shares the export's reading order, heading detection and table finding; pictures stay where they were.

use super::layout::{Item, Page, items};

/// One stretch of a paragraph in one style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowRun {
    /// The text, as the page sets it.
    pub text: String,
    pub bold: bool,
    pub italic: bool,
}

/// One part of the reflowed text, in reading order.
#[derive(Clone, Debug, PartialEq)]
pub enum Flow {
    /// A paragraph: its runs, and its heading level (0 for body text, 1 and 2 for headings).
    Para { runs: Vec<FlowRun>, level: u8 },
    /// A table's rows of cell text.
    Table(Vec<Vec<String>>),
    /// A picture: its encoded bytes, their format (`png`, `jpeg`) and its size on the page in points.
    Image { ext: &'static str, bytes: std::sync::Arc<[u8]>, size: [f64; 2] },
    /// The start of page `index` (from 0): where the reflowed text meets the pages.
    Page(usize),
}

/// The pages' text reflowed into one column, each page's parts after a [`Flow::Page`] mark.
pub fn reflow(pages: &[Page]) -> Vec<Flow> {
    let mut out = vec![Flow::Page(0)];
    let mut page = 0;
    for item in items(pages) {
        match item {
            Item::Para(runs, level) => {
                let runs: Vec<FlowRun> =
                    runs.iter().map(|r| FlowRun { text: r.text.clone(), bold: r.block.bold && level == 0, italic: r.block.italic }).collect();
                if runs.iter().any(|r| !r.text.trim().is_empty()) {
                    out.push(Flow::Para { runs, level });
                }
            }
            Item::Table(table) => out.push(Flow::Table(table.rows.iter().map(|row| row.iter().map(|c| c.text.clone()).collect()).collect())),
            Item::Img(image) => out.push(Flow::Image { ext: image.ext, bytes: std::sync::Arc::clone(&image.bytes), size: image.size }),
            Item::PageBreak => {
                page += 1;
                out.push(Flow::Page(page));
            }
        }
    }
    out
}
