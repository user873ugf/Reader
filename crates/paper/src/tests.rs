//! Pages written here, read and set again.

use std::fmt::Write as _;
use std::sync::Arc;

use myapp_cos::Document;

use crate::{Align, Book, Content, Faces, Fix, PaperText, Reason, Role, Sheet, Squeeze, embed, rewrite, set};

/// A line of text at `x`, `y` (up from the bottom) in font `f`: F1 is upright, F2 bold, F3 fixed-width.
fn line(f: &str, size: u32, x: u32, y: u32, text: &str) -> String {
    format!("BT /{f} {size} Tf {x} {y} Td ({text}) Tj ET\n")
}

/// Lines of text one under another, from `y` down.
fn lines(x: u32, y: u32, text: &[&str]) -> String {
    text.iter().zip(0..).fold(String::new(), |out, (t, i)| out + &line("F1", 11, x, y - i * 14, t))
}

const PROSE: [&str; 6] = [
    "The harbour lay still under a sky the colour of slate, and nobody on the quay",
    "had spoken since the last boat came in with its nets empty for the third cold day.",
    "An old man mended rope by the wall, his hands moving as if they belonged to a",
    "younger man who had never been told that the herring might one day not return.",
    "Behind him the lamps were lit one after another, though it was not yet evening,",
    "and the smell of tar went up the hill.",
];

fn document(pages: &[String]) -> Document {
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_owned(), String::new()];
    let fonts = ["Helvetica", "Helvetica-Bold", "Courier"]
        .map(|name| format!("<< /Type /Font /Subtype /Type1 /BaseFont /{name} /Encoding /WinAnsiEncoding >>"));
    objects.extend(fonts);
    let mut kids = String::new();
    for content in pages {
        let at = objects.len() + 1;
        let _ = write!(kids, "{at} 0 R ");
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 500 700] /Contents {} 0 R /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> >> >>",
            at + 1
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    objects[1] = format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", pages.len());
    let (mut out, mut at) = (String::from("%PDF-1.7\n"), Vec::new());
    for (i, object) in objects.iter().enumerate() {
        at.push(out.len());
        let _ = write!(out, "{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let start = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in at {
        let _ = writeln!(out, "{offset:010} 00000 n ");
    }
    let _ = write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF", objects.len() + 1);
    Document::open(Arc::new(out.into_bytes())).unwrap()
}

/// Pages of a book: a running header, a heading, two paragraphs and the page's number.
fn book() -> Document {
    let named = ["empty nets", "long night", "old mender", "first lamp", "quiet hill", "last boat"];
    let pages: Vec<String> = (1..)
        .zip(named)
        .map(|(n, name)| {
            line("F1", 9, 60, 660, "Winter Harbour")
                + &line("F2", 14, 60, 600, &format!("The {name}"))
                + &lines(60, 570, &PROSE)
                + &lines(60, 470, &PROSE)
                + &if n > 3 { lines(60, 370, &PROSE) } else { String::new() }
                + &line("F1", 9, 246, 40, &n.to_string())
        })
        .collect();
    document(&pages)
}

fn read(doc: &Document, page: usize) -> Sheet {
    Sheet::read(doc, page, &Book::learn(doc, page), &[]).unwrap()
}

fn paragraphs(sheet: &Sheet) -> Vec<(Role, String)> {
    let text = |c: &Content| if let Content::Text(p) = c { Some(p.text()) } else { None };
    sheet.blocks.iter().filter_map(|b| Some((b.role, text(&b.content)?))).collect()
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

#[test]
fn a_page_is_read_in_its_parts_and_a_correction_wins() {
    let doc = book();
    let sheet = read(&doc, 2);
    let roles: Vec<Role> = sheet.blocks.iter().map(|b| b.role).collect();
    assert_eq!(roles.first(), Some(&Role::Header));
    assert_eq!(roles.last(), Some(&Role::PageNumber));
    assert!(sheet.blocks.iter().any(|b| b.role.is_heading()), "{:?}", paragraphs(&sheet));
    let body: Vec<_> = paragraphs(&sheet).into_iter().filter(|(r, _)| *r == Role::Body).collect();
    assert_eq!(body.len(), 2, "{body:?}");
    assert_eq!(words(&body[0].1), words(&PROSE.join(" ")));

    // What is said of paragraphs set alike holds on other pages too.
    let heading = sheet.blocks.iter().find(|b| b.role.is_heading()).unwrap();
    let fix = Fix { key: heading.like.clone(), role: Role::Note };
    let other = Sheet::read(&doc, 4, &Book::learn(&doc, 4), &[fix]).unwrap();
    assert!(other.blocks.iter().any(|b| b.role == Role::Note) && !other.blocks.iter().any(|b| b.role.is_heading()));
}

#[test]
fn a_page_keeps_all_its_text_however_large_it_is_set() {
    let doc = book();
    let sheet = read(&doc, 1);
    let faces = Faces::own();
    let mut text = PaperText { line: 1.2, ..PaperText::default() };
    let plain = set(&sheet, &text, &faces).unwrap();
    assert_eq!(plain.squeeze, Squeeze::None, "{:?} {:?}", sheet.book, plain.blocks);
    (text.body.size, text.line) = (200.0, 2.0);
    let large = set(&sheet, &text, &faces).unwrap();
    assert!(large.squeeze > Squeeze::None, "it had to be set tighter");
    assert_eq!(large.words.len(), plain.words.len());
    assert!(large.words.iter().all(|w| w.to[0] >= 0.0 && w.to[2] <= 500.0 && w.to[1] >= 0.0 && w.to[3] <= 700.0));
}

#[test]
fn margins_and_hidden_parts_are_as_the_template_says() {
    let doc = book();
    let sheet = read(&doc, 1);
    let mut text = PaperText { margins: Some([90.0, 120.0, 60.0, 100.0]), ..PaperText::default() };
    text.header.hidden = true;
    text.body.align = Align::Left;
    let page = set(&sheet, &text, &Faces::own()).unwrap();
    assert!(page.words.iter().all(|w| w.to[0] >= 99.0 && w.to[2] <= 381.0));
    assert!(!page.words.iter().any(|w| w.text == "Winter"));
}

#[test]
fn columns_and_empty_pages_are_left_and_say_why() {
    let column: Vec<&str> = PROSE.iter().map(|l| &l[..30]).collect();
    let doc = document(&[lines(40, 600, &column) + &lines(270, 600, &column) + &lines(40, 500, &column) + &lines(270, 500, &column), String::new()]);
    let book = Book::learn(&doc, 0);
    assert_eq!(Sheet::read(&doc, 0, &book, &[]).err(), Some(Reason::Columns));
    assert_eq!(Sheet::read(&doc, 1, &book, &[]).err(), Some(Reason::NoText));
}

#[test]
fn verses_and_list_items_stay_apart() {
    let doc = document(&[lines(60, 640, &PROSE)
        + &lines(60, 540, &["Long time did Kriemhild", "her heart from love hold free,", "and many a day the maiden", "lived right happily"])
        + &lines(80, 460, &["1. The first item goes on for as long as a line of this page lets it, and then"])
        + &lines(93, 446, &["ends on a second."])
        + &lines(80, 432, &["2. The second."])
        + &lines(60, 418, &["A paragraph after the list."])]);
    let found: Vec<String> = paragraphs(&read(&doc, 0)).into_iter().map(|(_, t)| t).collect();
    for one in ["her heart from love hold free,", "2. The second.", "A paragraph after the list."] {
        assert!(found.iter().any(|t| t == one), "{one:?} in {found:?}");
    }
    assert!(found.iter().any(|t| t.starts_with("1. The first") && t.ends_with("ends on a second.")), "{found:?}");
}

#[test]
fn programs_keep_their_lines_and_their_words_in_prose_are_set() {
    let doc = document(&[lines(60, 640, &PROSE)
        + &line("F3", 10, 60, 540, "while k < n:")
        + &line("F3", 10, 84, 527, "k = k + 1")
        + &line("F1", 11, 60, 500, "Here the word")
        + &line("F3", 11, 134, 500, "while")
        + &line("F1", 11, 172, 500, "starts a loop.")]);
    let sheet = read(&doc, 0);
    let kept: Vec<_> = sheet.blocks.iter().filter(|b| b.role == Role::Original).collect();
    assert_eq!(kept.len(), 1, "the program is one stretch");
    assert!(paragraphs(&sheet).iter().any(|(_, t)| t == "Here the word while starts a loop."));
}

#[test]
fn a_copy_says_each_word_once_and_the_document_is_untouched() {
    let doc = book();
    let before = myapp_edit::page_lines(&doc, 1).unwrap().0.len();
    let faces = Faces::own();
    let page = set(&read(&doc, 1), &PaperText::default(), &faces).unwrap();
    let mut copy = doc.clone();
    let fonts = embed(&mut copy, &faces, [&page]).unwrap();
    rewrite(&mut copy, 1, &page, &fonts, [220, 216, 204], [30, 30, 31]).unwrap();
    let said: String = myapp_edit::page_lines(&copy, 1).unwrap().0.iter().map(|l| l.text.clone() + " ").collect();
    assert_eq!(said.matches("herring").count(), 2, "once in each paragraph: {said}");
    assert_eq!(said.matches("long night").count(), 1);
    assert_eq!(myapp_edit::page_lines(&doc, 1).unwrap().0.len(), before);
}
