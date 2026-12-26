//! The books' covers: each book's first page, drawn once small and kept as a picture in the library's cache folder,
//! so the shelf shows at once the next time. A book that changes gets a new key and is drawn again.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use craft::ui::primitives::textures::{LoadFailure, LoadedPicture, Revision, ThumbRender, ThumbRequest, ThumbSource, ThumbnailOptions, Thumbnails};
use myapp_render::{PageRenderer, RenderConfig, RenderRequest};

/// The longest side a cover is drawn and kept at, in pixels: enough for the largest covers on a dense screen.
pub const COVER_SIDE: u32 = 480;
/// The store's salt: the library's covers and nothing else live under it.
const SALT: &str = "myapp-library-covers";
/// The largest PDF a cover is drawn from; a bigger one shows its placeholder.
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

/// The covers in `ctx`.
pub fn thumbnails(ctx: &egui::Context) -> Thumbnails<u64> {
    Thumbnails::<u64>::in_context(ctx, SALT, ThumbnailOptions::new().max_side(COVER_SIDE))
}

/// Where the covers of the books shown come from: each book's key with its file.
pub struct Covers {
    pub files: HashMap<u64, String>,
    /// The covers the person chose: the picture, and a number that changes with it.
    pub own: HashMap<u64, (PathBuf, u64)>,
    /// The folder covers are kept in; `None` keeps them in memory only.
    pub cache: Option<PathBuf>,
}

impl Covers {
    fn cached(&self, key: u64) -> Option<PathBuf> {
        self.cache.as_ref().map(|dir| dir.join(format!("{key:016x}.png")))
    }
}

impl ThumbSource<u64> for Covers {
    fn revision(&self, key: &u64, _: &ThumbRequest) -> Revision {
        // The key already changes with the file; a cover of the person's own changes by itself.
        Revision::of(&(*key, self.own.get(key).map(|(_, stamp)| *stamp)))
    }

    fn render(&self, key: &u64, _: &ThumbRequest) -> ThumbRender {
        let Some(path) = self.files.get(key).cloned() else { return ThumbRender::Blank };
        let cached = self.cached(*key);
        let own = self.own.get(key).map(|(file, _)| file.clone());
        ThumbRender::Later(Box::new(move |cancel| {
            // A cover whose picture is gone falls back to the book's first page.
            if let Some(image) = own.as_ref().and_then(|file| load(file)) {
                return Ok(LoadedPicture::Image(image));
            }
            if let Some(image) = cached.as_ref().and_then(|file| load(file)) {
                return Ok(LoadedPicture::Image(image));
            }
            if cancel.is_cancelled() {
                return Err(LoadFailure::Missing);
            }
            let image = draw(&path)?;
            if let Some(file) = cached {
                store(&file, &image);
            }
            Ok(LoadedPicture::Image(image))
        }))
    }
}

/// The cover kept in `file`, if it is there and reads.
fn load(file: &std::path::Path) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(file).ok()?;
    let image = craft_image_codecs::decode(&bytes).ok()?;
    let size = [usize::try_from(image.width()).ok()?, usize::try_from(image.height()).ok()?];
    let max = COVER_SIDE as usize * 2;
    if size[0] == 0 || size[1] == 0 || size[0] > max || size[1] > max {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &image.to_rgba8()))
}

/// Keeps `image` in `file`; a cover that can't be kept is drawn again next time.
pub(super) fn store(file: &std::path::Path, image: &egui::ColorImage) {
    let Some(dir) = file.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let (w, h) = (image.size[0] as u32, image.size[1] as u32);
    let rgba: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let Ok(picture) = craft_image_codecs::Image::from_u8(w, h, craft_image_codecs::ChannelLayout::Rgba, rgba) else { return };
    let Ok(png) = craft_image_codecs::encode(&picture, craft_image_codecs::Format::Png, &craft_image_codecs::EncodeOptions::default()) else {
        return;
    };
    // Written aside and moved in, so a cover is never read half-written.
    let part = file.with_extension("part");
    if std::fs::write(&part, png).is_ok() && std::fs::rename(&part, file).is_err() {
        let _ = std::fs::remove_file(&part);
    }
}

/// Draws the first page of the PDF at `path` on white paper, its longest side [`COVER_SIDE`] pixels.
fn draw(path: &str) -> Result<egui::ColorImage, LoadFailure> {
    let size = std::fs::metadata(path).map_err(|_| LoadFailure::Missing)?.len();
    if size > MAX_FILE_BYTES {
        return Err(LoadFailure::Unreadable);
    }
    let bytes = Arc::new(std::fs::read(path).map_err(|_| LoadFailure::Missing)?);
    let info = myapp_engine::guard(|| myapp_render::inspect(bytes.clone(), None).ok()).ok().flatten().ok_or(LoadFailure::Unreadable)?;
    let first = info.pages.first().ok_or(LoadFailure::Unreadable)?;
    let long = first.width.max(first.height);
    let scale = COVER_SIDE as f32 / long;
    if !(scale.is_finite() && scale > 0.0) {
        return Err(LoadFailure::Unreadable);
    }
    let out = myapp_engine::guard(|| {
        let mut renderer = PageRenderer::new(bytes, RenderConfig::default().on_screen());
        renderer.render(RenderRequest { page: 0, scale, ..Default::default() })
    })
    .map_err(|_| LoadFailure::Unreadable)?;
    if out.error.is_some() {
        return Err(LoadFailure::Unreadable);
    }
    let (w, h) = (out.width as usize, out.height as usize);
    if w == 0 || h == 0 || w.checked_mul(h).and_then(|p| p.checked_mul(4)) != Some(out.rgba.len()) {
        return Err(LoadFailure::Unreadable);
    }
    // Premultiplied colour laid over white paper: the cover is opaque.
    let pixels = out.rgba.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| {
        let over = 255 - a;
        egui::Color32::from_rgb(r.saturating_add(over), g.saturating_add(over), b.saturating_add(over))
    });
    Ok(egui::ColorImage { size: [w, h], source_size: egui::vec2(w as f32, h as f32), pixels: pixels.collect() })
}
