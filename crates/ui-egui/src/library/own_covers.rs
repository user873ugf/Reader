//! Covers the person chose for their books: a copy of each picture, kept by the app beside its notes. The book's file is
//! never changed, and taking the cover off again shows the book's own first page.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::covers::COVER_SIDE;

/// The largest picture file a cover is made from.
const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;
/// The largest picture a cover is made from, in pixels.
const MAX_PICTURE_PIXELS: usize = 120_000_000;
/// The folder's list of the covers.
const INDEX: &str = "covers.json";

/// A book's own cover: the copy's file name in the covers' folder and its width over its height.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OwnCover {
    pub file: String,
    pub aspect: f32,
}

/// The covers chosen, by the book's path.
#[derive(Default)]
pub struct OwnCovers {
    /// Where the copies are kept; `None` keeps none (tests, a run without a data folder).
    pub dir: Option<PathBuf>,
    covers: HashMap<String, OwnCover>,
    read: bool,
}

/// The covers' folder beside the app's other data.
pub fn default_dir() -> Option<PathBuf> {
    crate::notes::default_dir().and_then(|notes| notes.parent().map(|data| data.join("Covers")))
}

impl OwnCovers {
    /// Reads the list once.
    pub(super) fn load(&mut self) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        let Some(text) = self.dir.as_ref().and_then(|dir| std::fs::read_to_string(dir.join(INDEX)).ok()) else { return };
        let listed: HashMap<String, OwnCover> = serde_json::from_str(&text).unwrap_or_default();
        // A name with a folder in it did not come from here.
        self.covers = listed.into_iter().filter(|(_, c)| Path::new(&c.file).file_name().is_some_and(|n| n == c.file.as_str())).collect();
    }

    pub fn get(&self, book: &str) -> Option<&OwnCover> {
        self.covers.get(book)
    }

    /// The picture of `book`'s own cover, with a number that changes with the picture.
    pub(super) fn picture(&self, book: &str) -> Option<(PathBuf, u64)> {
        let cover = self.covers.get(book)?;
        Some((self.dir.as_ref()?.join(&cover.file), super::scan::stable_hash(&[cover.file.as_bytes()])))
    }

    /// `book` has `cover` now, or its own first page with `None`.
    pub(super) fn set(&mut self, book: &str, cover: Option<OwnCover>) {
        let old = match cover {
            Some(cover) => self.covers.insert(book.to_owned(), cover),
            None => self.covers.remove(book),
        };
        self.write();
        if let (Some(old), Some(dir)) = (old, &self.dir)
            && !self.covers.values().any(|c| c.file == old.file)
        {
            let _ = std::fs::remove_file(dir.join(old.file));
        }
    }

    /// The book at `old` is at `new` now.
    pub(super) fn moved(&mut self, old: &str, new: &str) {
        self.load();
        if let Some(cover) = self.covers.remove(old) {
            self.covers.insert(new.to_owned(), cover);
            self.write();
        }
    }

    fn write(&self) {
        let Some(dir) = &self.dir else { return };
        let sorted: std::collections::BTreeMap<&String, &OwnCover> = self.covers.iter().collect();
        let Ok(text) = serde_json::to_string_pretty(&sorted) else { return };
        let part = dir.join("covers.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() && std::fs::rename(&part, dir.join(INDEX)).is_err() {
            let _ = std::fs::remove_file(&part);
        }
    }
}

/// Copies `picture` into `dir`, small enough for the shelf.
pub(super) fn keep(picture: &Path, dir: &Path) -> Result<OwnCover, String> {
    let size = std::fs::metadata(picture).map_err(|e| e.to_string())?.len();
    if size > MAX_PICTURE_BYTES {
        return Err(tl!("This picture is too large for a cover.").to_owned());
    }
    let bytes = std::fs::read(picture).map_err(|e| e.to_string())?;
    let unreadable = || tl!("This file is not a picture MyApp can read.").to_owned();
    let image = craft_image_codecs::decode(&bytes).map_err(|_| unreadable())?;
    let (w, h) = (image.width() as usize, image.height() as usize);
    let rgba = image.to_rgba8();
    if w == 0 || h == 0 || w.saturating_mul(h) > MAX_PICTURE_PIXELS || rgba.len() != w * h * 4 {
        return Err(unreadable());
    }
    let small = smaller(&egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), COVER_SIDE as usize * 2);
    let name = format!("{:016x}.png", super::scan::stable_hash(&[&bytes]));
    let file = dir.join(&name);
    super::covers::store(&file, &small);
    if !file.is_file() {
        return Err(tl!("The cover could not be saved.").to_owned());
    }
    Ok(OwnCover { file: name, aspect: small.size[0] as f32 / small.size[1] as f32 })
}

/// `image` with its longest side at most `side` pixels, each new pixel the average of those it covers.
fn smaller(image: &egui::ColorImage, side: usize) -> egui::ColorImage {
    let [w, h] = image.size;
    let long = w.max(h);
    if long <= side {
        return image.clone();
    }
    let (nw, nh) = ((w * side / long).max(1), (h * side / long).max(1));
    let mut pixels = Vec::with_capacity(nw * nh);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1).min(h));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1).min(w));
            let mut sum = [0u64; 4];
            for row in y0..y1 {
                for pixel in &image.pixels[row * w + x0..row * w + x1] {
                    for (total, part) in sum.iter_mut().zip(pixel.to_array()) {
                        *total += u64::from(part);
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u64;
            let [r, g, b, a] = sum.map(|total| (total / n.max(1)) as u8);
            pixels.push(egui::Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    egui::ColorImage { size: [nw, nh], source_size: egui::vec2(nw as f32, nh as f32), pixels }
}
