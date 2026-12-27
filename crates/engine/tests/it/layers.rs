//! The drawings on a page as layers: their order, hiding, names and copies, in the page that is drawn and in the file.

use std::sync::Arc;

use myapp_engine::{DocId, Edit, LayerChange, Session};
use myapp_render::{PageRenderer, RenderRequest};

/// A page with a red square, a blue one over its right half, and a sticky note in a corner.
const PAGE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Annots [4 0 R 5 0 R 6 0 R] >> endobj
4 0 obj << /Type /Annot /Subtype /Square /Rect [20 20 80 80] /C [1 0 0] /IC [1 0 0] /AP << /N 7 0 R >> >> endobj
5 0 obj << /Type /Annot /Subtype /Square /Rect [50 20 110 80] /C [0 0 1] /IC [0 0 1] /AP << /N 8 0 R >> >> endobj
6 0 obj << /Type /Annot /Subtype /Text /Rect [160 60 180 80] /T (Ana) /Contents (An old note) /AP << /N 9 0 R >> >> endobj
7 0 obj << /Type /XObject /Subtype /Form /BBox [0 0 60 60] /Resources << >> /Length 23 >> stream
1 0 0 rg 0 0 60 60 re f
endstream endobj
8 0 obj << /Type /XObject /Subtype /Form /BBox [0 0 60 60] /Resources << >> /Length 23 >> stream
0 0 1 rg 0 0 60 60 re f
endstream endobj
9 0 obj << /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Resources << >> /Length 23 >> stream
1 1 0 rg 0 0 20 20 re f
endstream endobj
trailer << /Root 1 0 R >>
%%EOF";

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const PAPER: [u8; 3] = [255; 3];

fn open(mut session: Session) -> (Session, DocId) {
    let id = session.open("page.pdf", None, Arc::new(PAGE.to_vec()), None).expect("opens");
    (session, id)
}

/// The page as `s` shows it: the colour at a point, in points from the top left.
fn shown(s: &Session, id: DocId) -> impl Fn(usize, usize) -> [u8; 3] + use<> {
    let doc = s.get(id).unwrap();
    let page = PageRenderer::new(doc.bytes.clone(), s.render_config(id).unwrap()).render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
    move |x, y| {
        let at = (y * page.width as usize + x) * 4;
        [page.rgba[at], page.rgba[at + 1], page.rgba[at + 2]]
    }
}

#[test]
fn the_order_and_the_eye_of_a_layer_are_what_the_page_draws() {
    let (mut s, id) = open(Session::new());
    assert_eq!(shown(&s, id)(65, 50), BLUE, "the last one is in front");
    s.apply(id, Edit::OrderAnnotations { page: 0, order: vec![1, 0] }).unwrap();
    assert_eq!(shown(&s, id)(65, 50), RED);
    let front = LayerChange { hidden: Some(true), ..Default::default() };
    s.apply(id, Edit::SetAnnotationLayer { page: 0, index: 1, change: front }).unwrap();
    let page = shown(&s, id);
    assert_eq!((page(65, 50), page(35, 50)), (BLUE, PAPER), "a hidden layer lets what is under it show");
    s.undo(id).unwrap();
    s.undo(id).unwrap();
    assert_eq!(shown(&s, id)(65, 50), BLUE);
}

#[test]
fn an_order_that_lists_a_layer_twice_changes_nothing() {
    let (mut s, id) = open(Session::new());
    assert!(s.apply(id, Edit::OrderAnnotations { page: 0, order: vec![1, 1] }).is_err());
    assert!(s.apply(id, Edit::OrderAnnotations { page: 0, order: vec![0, 9] }).is_err());
    assert_eq!(shown(&s, id)(65, 50), BLUE);
}

#[test]
fn a_copy_lands_above_its_original_and_names_and_groups_are_saved() {
    let (mut s, id) = open(Session::new());
    let named = LayerChange { name: Some("Sky".into()), group: Some("Scene".into()), hidden: None };
    s.apply(id, Edit::SetAnnotationLayer { page: 0, index: 0, change: named }).unwrap();
    s.apply(id, Edit::DuplicateAnnotation { page: 0, index: 0, by: [100.0, 0.0] }).unwrap();
    assert_eq!(shown(&s, id)(150, 50), RED, "the copy is beside the original");

    let saved = s.save_bytes(id).unwrap();
    let mut again = Session::new();
    let id = again.open("page.pdf", None, saved, None).unwrap();
    let mut layers = again.get(id).unwrap().info.annotations.clone();
    layers.sort_by_key(|a| a.index);
    let kinds: Vec<&str> = layers.iter().map(|a| a.subtype.as_str()).collect();
    assert_eq!(kinds, ["Square", "Square", "Square", "Text"]);
    assert_eq!((layers[0].layer.as_deref(), layers[0].layer_group.as_deref()), (Some("Sky"), Some("Scene")));
    assert!(layers[1].rect[0] > layers[0].rect[2], "the copy comes right after its original: {:?}", layers[1].rect);
}

/// Sticky notes from other programs are not drawn, and saving the document leaves them in the file.
#[test]
fn a_session_without_notes_hides_them_and_keeps_them_in_the_file() {
    let noted = |s: &Session, id| {
        let page = shown(s, id);
        (160..180).any(|x| (20..40).any(|y| page(x, y) != PAPER))
    };
    let (plain, id) = open(Session::new());
    assert!(noted(&plain, id), "a note draws its icon");
    let (mut s, id) = open(Session::new().without_notes());
    assert!(!noted(&s, id));
    assert_eq!(shown(&s, id)(65, 50), BLUE, "the drawings stay");
    s.apply(id, Edit::OrderAnnotations { page: 0, order: vec![1, 0] }).unwrap();
    assert!(!noted(&s, id), "nor after an edit");
    let mut other = Session::new();
    let id = other.open("page.pdf", None, s.save_bytes(id).unwrap(), None).unwrap();
    assert!(other.get(id).unwrap().info.annotations.iter().any(|a| a.contents.as_deref() == Some("An old note")));
}
