//! Reading colours on pages that are a picture: a scanned book's page is one image, which the renderer's own mapping of
//! solid paints never touches. Such a page is told by a small raster of it, and its pixels are mapped as paints are: the
//! paper takes the background's colour, the ink the text's, and what is coloured keeps its hue. A photograph, a cover or a
//! figure among text stays as it is.

use craft_pdf::raster::{self, ColorReplacement, Options, RenderCache};

use crate::ReadingParams;

/// The longer side of the raster a page is judged by, in pixels.
const PROBE_SIDE: f32 = 96.0;
/// The colour every solid paint takes in that raster, and the page under them: what is left is images.
const PAINT: [u8; 3] = [255, 0, 255];
/// The least share of the page images cover on a scan, and the least share of them that is bare paper.
const LEAST_IMAGE: f32 = 0.5;
const LEAST_PAPER: f32 = 0.55;
/// Paper is at least this light, and its channels at most this far apart, from 0 to 1.
const LIGHT: f32 = 0.55;
const TINT: f32 = 0.3;
/// How far a pixel's channels are apart where its hue begins to show, and where it shows whole.
const GREY: f32 = 0.10;
const HUED: f32 = 0.24;

/// The colour of a scan's paper, each channel from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Paper([f32; 3]);

fn luminance([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn spread(c: [f32; 3]) -> f32 {
    c.iter().copied().fold(0.0, f32::max) - c.iter().copied().fold(1.0, f32::min)
}

/// The paper of `page` when it is a scan of a printed one; `None` for a page of text, a photograph or a drawing.
pub(crate) fn paper<'a>(
    page: &'a craft_pdf::syntax::page::Page<'a>,
    cache: &RenderCache<'a>,
    settings: &craft_pdf::interpret::InterpreterSettings,
) -> Option<Paper> {
    let (w, h) = page.render_dimensions();
    let scale = PROBE_SIDE / w.max(h);
    let options = Options {
        scale: [scale, scale],
        size: Some([crate::raster::device_pixels(w, scale), crate::raster::device_pixels(h, scale)]),
        background: [PAINT[0], PAINT[1], PAINT[2], 255],
        color_replacement: Some(ColorReplacement { text: PAINT, background: PAINT, only_black: false, line_art: true }),
        ..Default::default()
    };
    let [w, h] = raster::dimensions(page, &options).ok()?;
    let mut bytes = vec![0; usize::try_from(w).ok()? * usize::try_from(h).ok()? * 4];
    raster::render_into(page, cache, settings, &options, &mut bytes).ok()?;
    judged(&bytes)
}

/// [`paper`] of the raster `probe`.
fn judged(probe: &[u8]) -> Option<Paper> {
    let pixels = probe.as_chunks::<4>().0;
    let image: Vec<[f32; 3]> = pixels.iter().filter(|p| p[..3] != PAINT).map(|&[r, g, b, _]| [r, g, b].map(|v| f32::from(v) / 255.0)).collect();
    if (image.len() as f32) < pixels.len() as f32 * LEAST_IMAGE {
        return None;
    }
    let paper: Vec<[f32; 3]> = image.iter().copied().filter(|c| luminance(*c) >= LIGHT && spread(*c) <= TINT).collect();
    if (paper.len() as f32) < image.len() as f32 * LEAST_PAPER {
        return None;
    }
    // The bare paper between the lines is lighter than the lines blurred into it.
    let channel = |at: usize| {
        let mut values: Vec<f32> = paper.iter().map(|c| c[at]).collect();
        values.sort_by(f32::total_cmp);
        values.get(values.len() * 3 / 4).copied().unwrap_or(1.0).max(0.1)
    };
    Some(Paper([channel(0), channel(1), channel(2)]))
}

/// Maps the opaque RGBA `pixels` of a scan on `paper` to the colours `to`.
pub(crate) fn map(pixels: &mut [u8], paper: Paper, to: ReadingParams) {
    let (text, ground) = (to.text.map(f32::from), to.background.map(f32::from));
    let mapped = |[r, g, b]: [u8; 3]| {
        let c = [(r, paper.0[0]), (g, paper.0[1]), (b, paper.0[2])].map(|(v, p)| (f32::from(v) / 255.0 / p).min(1.0));
        let light = luminance(c);
        let hue = ((spread(c) - GREY) / (HUED - GREY)).clamp(0.0, 1.0);
        let mut out = [0u8; 3];
        for (at, out) in out.iter_mut().enumerate() {
            let mixed = text[at] * (1.0 - light) + ground[at] * light + (c[at] - light) * 255.0 * hue;
            *out = mixed.round().clamp(0.0, 255.0) as u8;
        }
        out
    };
    // A scan has few colours, one after another the same.
    let mut last = ([0; 3], mapped([0; 3]));
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let from = [pixel[0], pixel[1], pixel[2]];
        if from != last.0 {
            last = (from, mapped(from));
        }
        pixel[..3].copy_from_slice(&last.1);
    }
}
