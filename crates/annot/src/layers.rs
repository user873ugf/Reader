//! A page's drawings as layers: their order, what hides them, their names and groups, copies of them, and the notes that
//! are no drawings.

use super::lookup::{annot_dict, annot_ref, annotation_flags, annots, change_annots, page_ref, page_refs};
use super::modify::{move_annotation, unlocked};
use super::types::{FLAG_HIDDEN, FLAG_LOCKED, Meta};
use super::{AnnotError, Dict, Document, ObjRef, Object, PdfString};

/// The name a person gave the annotation's layer.
pub(crate) const NAME: &[u8] = b"PCLayer";
/// The group of layers the annotation is in, by name.
pub(crate) const GROUP: &[u8] = b"PCLayerGroup";
/// The longest layer or group name kept, in characters.
const MAX_NAME: usize = 200;

/// What [`set_layer`] changes; `None` leaves a value as it is, and an empty name takes it away.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerChange {
    pub hidden: Option<bool>,
    pub name: Option<String>,
    pub group: Option<String>,
}

/// Hides or shows a drawing's layer (the Hidden flag, ISO 32000-2 Table 167, so other viewers and printers follow it),
/// names it or puts it in a group. A locked drawing keeps its look, not its place in the list, so this changes it too.
pub fn set_layer(doc: &mut Document, page: usize, index: usize, change: &LayerChange) -> Result<(), AnnotError> {
    let (_, r) = annot_ref(doc, page, index)?;
    let flags = annotation_flags(doc, &annot_dict(doc, r));
    doc.update_dict(r, |d| {
        if let Some(hidden) = change.hidden {
            d.set(b"F".to_vec(), Object::Int(if hidden { flags | FLAG_HIDDEN } else { flags & !FLAG_HIDDEN }));
        }
        for (key, value) in [(NAME, &change.name), (GROUP, &change.group)] {
            let Some(value) = value.as_deref().map(str::trim) else { continue };
            if value.is_empty() {
                d.remove(key);
            } else {
                d.set(key.to_vec(), PdfString::text(&value.chars().take(MAX_NAME).collect::<String>()));
            }
        }
    })?;
    Ok(())
}

/// Puts the drawings at `order` of `page` in that order, the first one at the back, in the places they hold among the page's
/// annotations: what is not listed (links, form fields) stays where it is.
pub fn set_order(doc: &mut Document, page: usize, order: &[usize]) -> Result<(), AnnotError> {
    let p = page_ref(doc, page)?;
    let old = annots(doc, p);
    let mut places = order.to_vec();
    places.sort_unstable();
    places.dedup();
    if places.len() != order.len() {
        return Err(AnnotError::Invalid("a layer is listed twice".into()));
    }
    let mut list = old.clone();
    for (&place, &from) in places.iter().zip(order) {
        let entry = old.get(from).ok_or(AnnotError::NoSuchAnnotation { page, index: from })?;
        if let Some(slot) = list.get_mut(place) {
            *slot = entry.clone();
        }
    }
    change_annots(doc, p, list)
}

/// A copy of the drawing at `index`, `by` away from it and just above it, unlocked and shown. Returns the copy's index.
pub fn duplicate_annotation(doc: &mut Document, page: usize, index: usize, by: [f64; 2], meta: &Meta) -> Result<usize, AnnotError> {
    let (p, r) = annot_ref(doc, page, index)?;
    let mut copy = annot_dict(doc, r);
    // What ties the original to other objects: its pop-up, what it answers, its place in the tag tree.
    for key in [&b"Popup"[..], b"IRT", b"RT", b"StructParent", b"OC", b"AAPL:AKExtras"] {
        copy.remove(key);
    }
    copy.set(b"F".to_vec(), Object::Int(annotation_flags(doc, &copy) & !(FLAG_HIDDEN | FLAG_LOCKED)));
    copy.set(b"NM".to_vec(), PdfString::text(&meta.id));
    if let Some(looks) = copy.get(b"AP").map(|ap| doc.resolve(ap)).and_then(|ap| ap.as_dict().cloned()) {
        copy.set(b"AP".to_vec(), Object::Dict(own_looks(doc, &looks)));
    }
    let added = doc.add(Object::Dict(copy));
    let mut list = annots(doc, p);
    let at = (index + 1).min(list.len());
    list.insert(at, Object::Ref(added));
    change_annots(doc, p, list)?;
    unlocked(doc, added)?;
    move_annotation(doc, page, at, by[0], by[1], meta)?;
    Ok(at)
}

/// The appearances of `looks` as objects of their own: redrawing one of the two leaves the other as it is.
fn own_looks(doc: &mut Document, looks: &Dict) -> Dict {
    let mut own = looks.clone();
    for key in [&b"N"[..], b"R", b"D"] {
        let Some(stream) = looks.reference(key).filter(|r| matches!(&*doc.get(*r), Object::Stream(_))) else { continue };
        let copy = Object::clone(&doc.get(stream));
        own.set(key.to_vec(), Object::Ref(doc.add(copy)));
    }
    own
}

/// The annotations that are notes to read rather than drawings: sticky notes, inserted text, and the struck words of a
/// proposed replacement. Written into a page directly, one has no object to name it by and is left out.
pub fn note_objects(doc: &Document) -> Vec<ObjRef> {
    let Ok(pages) = page_refs(doc) else { return Vec::new() };
    let mut notes = Vec::new();
    for page in pages {
        notes.extend(annots(doc, page).iter().filter_map(Object::as_ref).filter(|r| doc.get(*r).as_dict().is_some_and(|d| is_note(doc, d))));
    }
    notes
}

fn is_note(doc: &Document, d: &Dict) -> bool {
    let name = |key: &[u8]| d.get(key).and_then(|o| doc.resolve(o).as_name().map(<[u8]>::to_vec)).unwrap_or_default();
    match name(b"Subtype").as_slice() {
        b"Text" | b"Caret" => true,
        b"StrikeOut" => name(b"IT") == b"StrikeOutTextEdit",
        _ => false,
    }
}

/// Takes the notes ([`note_objects`]) off the pages of `doc`: for a print of it, never for a file that is saved.
pub fn drop_notes(doc: &mut Document) -> Result<(), AnnotError> {
    for page in page_refs(doc)? {
        let list = annots(doc, page);
        let kept: Vec<Object> = list.iter().filter(|o| !doc.resolve(o).as_dict().is_some_and(|d| is_note(doc, d))).cloned().collect();
        if kept.len() < list.len() {
            super::set_annots(doc, page, kept)?;
        }
    }
    Ok(())
}
