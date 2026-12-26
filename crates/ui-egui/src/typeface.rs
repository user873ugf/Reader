//! Typefaces installed on this computer, for the interface (Settings ▸ Appearance), the notes and the Paper view. Their
//! files are read where they are, away from the window, and never copied into the app or a document.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use egui::epaint::text::FontData;
use egui::{Context, FontFamily};

/// The longest family name taken from settings.
const MAX_NAME_CHARS: usize = 120;

/// A typeface by its family name; the app's own when it has none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Typeface(Option<&'static str>);

impl Typeface {
    /// The app's own typeface, Inter.
    pub const OWN: Typeface = Typeface(None);

    /// The typeface of the family `name`; the app's own for an empty one.
    pub fn named(name: &str) -> Typeface {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
            return Typeface::OWN;
        }
        // Each name is kept once for the app's life: there are as many as families the person chose.
        static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
        let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = names.get(name).copied().unwrap_or_else(|| {
            let kept: &'static str = Box::leak(name.to_owned().into_boxed_str());
            names.insert(kept);
            kept
        });
        Typeface(Some(kept))
    }

    /// The family's name; empty for the app's own.
    pub fn name(self) -> &'static str {
        self.0.unwrap_or_default()
    }

    /// This typeface once `ctx` can draw it, else the app's own: until its files are read, and where the computer lacks it.
    /// Asked in each pass that draws with [`Typeface::family`].
    pub(crate) fn ready(self, ctx: &Context) -> Typeface {
        let Some(name) = self.0 else { return self };
        let styles = [(false, false), (true, false), (false, true), (true, true)];
        let has = |fonts: &egui::epaint::text::FontsView<'_>, (bold, italic)| fonts.definitions().families.contains_key(&self.family(bold, italic));
        if ctx.fonts(|fonts| styles.iter().all(|style| has(fonts, *style))) {
            return self;
        }
        let Some(faces) = faces(ctx, name) else { return Typeface::OWN };
        // The fonts in use with this family among them. Inter draws what it lacks: its chain goes on as the interface's does.
        let mut fonts = ctx.fonts(|fonts| fonts.definitions().clone());
        for (bold, italic) in styles {
            let Some(face) = faces.nearest(if bold { 700.0 } else { 400.0 }, italic) else { return Typeface::OWN };
            let key = format!("{name}/{bold}/{italic}");
            fonts.font_data.insert(key.clone(), Arc::new(face.data()));
            let mut chain = fonts.families.get(&Typeface::OWN.family(bold, false)).cloned().unwrap_or_default();
            chain.insert(0, key);
            fonts.families.insert(self.family(bold, italic), chain);
        }
        // They draw it from the next pass on.
        ctx.set_fonts(fonts);
        ctx.request_repaint();
        Typeface::OWN
    }

    /// The egui family that draws a typeface found [`ready`](Self::ready).
    pub(crate) fn family(self, bold: bool, italic: bool) -> FontFamily {
        match self.0 {
            Some(name) => FontFamily::Name(format!("{name}/{bold}/{italic}").into()),
            None if bold => FontFamily::Name(craft::ui::fonts::SEMIBOLD.into()),
            None => FontFamily::Proportional,
        }
    }

    /// Whether the typeface has a slanted face of its own; egui slants the upright one otherwise.
    pub(crate) fn has_italic(self) -> bool {
        let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let faces = self.0.and_then(|name| known.get(name)).and_then(Option::as_ref);
        faces.is_some_and(|faces| faces.0.iter().any(|face| face.italic))
    }

    /// The faces of the interface in this typeface, regular, medium and semibold; none until they are read.
    pub(crate) fn interface_faces(self, ctx: &Context) -> Option<[FontData; 3]> {
        let faces = faces(ctx, self.0?)?;
        let face = |weight| Some(faces.nearest(weight, false)?.data());
        Some([face(400.0)?, face(500.0)?, face(600.0)?])
    }
}

impl serde::Serialize for Typeface {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(self.name())
    }
}

impl<'de> serde::Deserialize<'de> for Typeface {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Ok(Typeface::named(&<String as serde::Deserialize>::deserialize(from)?))
    }
}

/// One face of a family, read.
struct Face {
    weight: f32,
    italic: bool,
    bytes: Arc<[u8]>,
    index: u32,
    variations: Vec<([u8; 4], f32)>,
}

impl Face {
    fn data(&self) -> FontData {
        let mut data = FontData::from_owned(self.bytes.to_vec());
        data.index = self.index;
        data.tweak.coords = egui::epaint::text::VariationCoords::new(self.variations.iter().map(|(tag, value)| (tag, *value)));
        crate::fonts::on_interface_baseline(data)
    }
}

/// The faces of one family.
struct Faces(Vec<Face>);

impl Faces {
    /// The face nearest to `weight`, slanted or upright as asked where the family has one.
    fn nearest(&self, weight: f32, italic: bool) -> Option<&Face> {
        let off = |face: &Face| (face.weight - weight).abs() + if face.italic == italic { 0.0 } else { 2000.0 };
        self.0.iter().min_by(|a, b| off(a).total_cmp(&off(b)))
    }
}

/// What is known of a family: `None` while its files are read, no faces when the computer lacks it.
type Known = BTreeMap<&'static str, Option<Arc<Faces>>>;

static KNOWN: Mutex<Known> = Mutex::new(BTreeMap::new());

/// The faces of the family `name`; none while they are read, which this starts, or when the computer lacks it.
fn faces(ctx: &Context, name: &'static str) -> Option<Arc<Faces>> {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = known.get(name) {
        return found.clone().filter(|faces| !faces.0.is_empty());
    }
    known.insert(name, None);
    drop(known);
    let ctx = ctx.clone();
    let keep = move |faces: Faces| {
        KNOWN.lock().unwrap_or_else(PoisonError::into_inner).insert(name, Some(Arc::new(faces)));
        ctx.request_repaint();
    };
    #[cfg(target_arch = "wasm32")]
    keep(Faces(Vec::new()));
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || keep(read(name)));
    None
}

/// Reads the faces of the family `name`: of ordinary width, and no more of them than the app draws with.
#[cfg(not(target_arch = "wasm32"))]
fn read(name: &str) -> Faces {
    let loaded = craft::font_catalog::Catalog::global().load_family(name);
    let faces = loaded.iter().filter(|face| (90.0..=110.0).contains(&face.info.width)).map(|face| Face {
        weight: face.info.weight,
        italic: face.info.italic,
        bytes: Arc::clone(&face.data.bytes),
        index: face.data.index,
        variations: face.info.variations.clone(),
    });
    Faces(faces.collect())
}

/// The names of the families installed on this computer, in order; none while they are being listed, which this starts.
pub(crate) fn installed(ctx: &Context) -> Option<Arc<[String]>> {
    #[cfg(target_arch = "wasm32")]
    {
        _ = ctx;
        Some(Vec::new().into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use craft::font_catalog::Catalog;
        static LISTED: Mutex<Option<Arc<[String]>>> = Mutex::new(None);
        let mut listed = LISTED.lock().unwrap_or_else(PoisonError::into_inner);
        if listed.is_none() {
            let catalog = Catalog::global();
            if !catalog.is_ready() {
                catalog.scan_in_background();
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
                return None;
            }
            // A family that starts with a dot or an at sign is the system's own.
            let names = catalog.families().iter().filter(|name| !name.starts_with(['.', '@'])).cloned().collect::<Vec<_>>();
            *listed = Some(names.into());
        }
        listed.clone()
    }
}

/// The interface's text, as Settings ▸ Appearance sets it.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct InterfaceText {
    pub face: Typeface,
    /// The size of the text beside its usual one.
    pub size: f32,
    /// The room around the text (between lines, rows and controls) beside its usual one.
    pub room: f32,
}

impl Default for InterfaceText {
    fn default() -> Self {
        InterfaceText { face: Typeface::OWN, size: 1.0, room: 1.0 }
    }
}

impl InterfaceText {
    pub const SIZES: std::ops::RangeInclusive<f32> = 0.8..=1.5;
    pub const ROOMS: std::ops::RangeInclusive<f32> = 0.8..=1.5;

    /// The style with each value in its range (settings are untrusted).
    pub fn clamped(self) -> Self {
        let fit = |v: f32, range: std::ops::RangeInclusive<f32>| if v.is_finite() { v.clamp(*range.start(), *range.end()) } else { 1.0 };
        InterfaceText { face: self.face, size: fit(self.size, Self::SIZES), room: fit(self.room, Self::ROOMS) }
    }
}
