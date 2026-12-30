//! Pages written here, read and set again.

use std::fmt::Write as _;
use std::sync::Arc;

use myapp_cos::Document;

use crate::{Book, Case, Content, Faces, Fit, Fix, Look, NumberStyle, PaperText, Placed, Reason, Role, SetPage, Setting, Sheet, embed, rewrite, set};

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
    let fix = Fix { key: heading.like.clone(), role: Role::Note, look: None };
    let other = Sheet::read(&doc, 4, &Book::learn(&doc, 4), &[fix]).unwrap();
    assert!(other.blocks.iter().any(|b| b.role == Role::Note) && !other.blocks.iter().any(|b| b.role.is_heading()));
}

fn styled(sheet: &Sheet, text: &PaperText) -> SetPage {
    set(sheet, text, &Faces::own(), Setting { page: 1, pages: 6, title: "Winter Harbour", chapter: "The long night" }).unwrap()
}

/// The words on each line of the page as the book draws it, and as it is set: a line's words share a baseline and a column.
fn lines_of(page: &SetPage) -> Vec<(Vec<String>, Vec<String>)> {
    let book = |w: &Placed| w.from.first().map_or(0, |r| r[3].round() as i32);
    let mut lines: Vec<(i32, i32, Vec<&Placed>)> = Vec::new();
    for word in page.words.iter().filter(|w| !w.from.is_empty()) {
        let (from, to) = (book(word), word.baseline.round() as i32);
        match lines.iter_mut().find(|(f, ..)| (*f - from).abs() < 2) {
            Some((_, _, words)) => words.push(word),
            None => lines.push((from, to, vec![word])),
        }
    }
    let mut out = Vec::new();
    for (_, to, mut words) in lines {
        assert!(words.iter().all(|w| (w.baseline.round() as i32 - to).abs() <= 1), "a line stays one line: {words:?}");
        words.sort_by(|a, b| a.from[0][0].total_cmp(&b.from[0][0]));
        let before = words.iter().map(|w| w.text.clone()).collect();
        words.sort_by(|a, b| a.x.total_cmp(&b.x));
        out.push((before, words.iter().map(|w| w.text.clone()).collect()));
    }
    out
}

#[test]
fn a_template_that_asks_for_nothing_moves_no_line() {
    let sheet = read(&book(), 1);
    let page = styled(&sheet, &PaperText::default());
    assert_eq!(page.size, sheet.size);
    assert!(page.map.is_still());
    for word in &page.words {
        let from = word.from[0];
        assert!((word.to[0] - from[0]).abs() < 12.0 && (word.to[3] - from[3]).abs() < 4.0, "{word:?}");
    }
    assert!(lines_of(&page).iter().all(|(before, after)| before == after));
}

#[test]
fn larger_text_keeps_every_line_and_the_page_grows_with_it() {
    let sheet = read(&book(), 1);
    let plain = styled(&sheet, &PaperText::default());
    let mut text = PaperText { scale: 150.0, ..PaperText::default() };
    let large = styled(&sheet, &text);
    assert_eq!(lines_of(&large), lines_of(&plain), "the same words stand on the same lines");
    assert!(large.size[0] > plain.size[0] && large.size[1] > plain.size[1]);
    assert!(large.words[8].size > plain.words[8].size * 1.4);
    assert!(large.words.iter().all(|w| w.to[2] <= large.size[0] && w.to[3] <= large.size[1]));

    text.fit = Fit::Keep;
    let kept = styled(&sheet, &text);
    assert_eq!(kept.size, plain.size, "a page asked to keep its size does");
    assert!(kept.limited.is_some() && kept.words[8].size > plain.words[8].size);
    assert_eq!(lines_of(&kept), lines_of(&plain));
}

#[test]
fn room_between_lines_letters_and_words_is_added_without_moving_a_word_to_another_line() {
    let sheet = read(&book(), 1);
    let plain = styled(&sheet, &PaperText::default());
    let ask = |change: fn(&mut PaperText)| {
        let mut text = PaperText::default();
        change(&mut text);
        let page = styled(&sheet, &text);
        assert_eq!(lines_of(&page), lines_of(&plain));
        page
    };
    assert!(ask(|t| t.leading = 160.0).size[1] > plain.size[1]);
    assert!(ask(|t| t.letter = 10.0).size[0] > plain.size[0]);
    assert!(ask(|t| t.word = 40.0).size[0] > plain.size[0]);
    assert!(ask(|t| t.body.before = 200.0).size[1] >= plain.size[1]);
    let faces = ask(|t| (t.weight, t.italic) = (700, true));
    assert_eq!(faces.size, plain.size, "another typeface runs as wide as the book's");
}

#[test]
fn margins_and_hidden_parts_are_as_the_template_says() {
    let sheet = read(&book(), 1);
    let mut text = PaperText { margins: Some([90.0, 120.0, 60.0, 100.0]), ..PaperText::default() };
    text.header.hidden = true;
    let page = styled(&sheet, &text);
    let plain = styled(&sheet, &PaperText::default());
    assert!(page.words.iter().all(|w| w.to[0] >= 99.0 && w.to[2] <= page.size[0] - 110.0));
    assert!(!page.words.iter().any(|w| w.text == "Winter"));
    assert!((page.words[8].size - plain.words[9].size).abs() < 3.0, "the text keeps its size");
    // On the other side of an open book the wide margin is on the other side.
    text.facing = true;
    let faced = styled(&sheet, &text);
    let left = |p: &SetPage| p.words.iter().map(|w| w.to[0]).fold(f32::MAX, f32::min);
    assert!(left(&faced) > left(&page));
}

/// Columns, and a table of contents whose dots lead across each of two: what stands on the left stays there.
#[test]
fn columns_and_contents_stay_apart() {
    let column: Vec<&str> = PROSE.iter().map(|l| &l[..30]).collect();
    let entry = |x: u32, y: u32, name: &str, n: u32| {
        line("F1", 11, x, y, name) + &line("F1", 11, x + 80, y, "........................") + &line("F1", 11, x + 162, y, &n.to_string())
    };
    let contents: String = (0..8).map(|i| entry(50, 330 - i * 16, "The harbour", 10 + i) + &entry(280, 330 - i * 16, "The nets", 40 + i)).collect();
    let doc = document(&[lines(40, 600, &column) + &lines(270, 600, &column) + &lines(40, 500, &column) + &lines(270, 500, &column), contents]);
    let columns = read(&doc, 0);
    assert!(columns.blocks.iter().all(|b| b.rect[2] < 260.0 || b.rect[0] > 260.0), "no paragraph runs over both columns");
    let list = read(&doc, 1);
    assert!(list.blocks.iter().any(|b| b.role == Role::Contents), "{:?}", list.blocks.iter().map(|b| b.role).collect::<Vec<_>>());
    for sheet in [&columns, &list] {
        for scale in [100.0, 140.0] {
            let page = styled(sheet, &PaperText { scale, ..PaperText::default() });
            assert!(lines_of(&page).iter().all(|(before, after)| before == after));
            let middle = page.map.shown([262.0, 0.0])[0];
            for word in &page.words {
                assert_eq!(word.from[0][0] < 262.0, word.to[0] < middle, "{word:?} keeps to its column");
                assert!(word.from[0][0] > 262.0 || word.to[2] < middle + 8.0, "{word:?}");
            }
        }
    }
    assert_eq!(Sheet::read(&document(&[String::new()]), 0, &Book::learn(&doc, 0), &[]).err(), Some(Reason::NoText));
}

#[test]
fn a_part_and_a_paragraph_alone_take_looks_of_their_own() {
    let doc = book();
    let sheet = read(&doc, 1);
    let mut text = PaperText { number: NumberStyle::Roman, ..PaperText::default() };
    text.header.case = Case::Capitals;
    text.body.background = Some([240, 230, 200]);
    let page = styled(&sheet, &text);
    assert!(page.words.iter().any(|w| w.text == "ii") && page.words.iter().any(|w| w.text == "WINTER"));
    assert!(!page.shapes.is_empty());
    let body = sheet.blocks.iter().find(|b| b.role == Role::Body).unwrap();
    let look = Look { color: Some([200, 0, 0]), underline: true, ..Look::default() };
    let fix = Fix { key: body.own.clone(), role: Role::Body, look: Some(look) };
    let one = styled(&Sheet::read(&doc, 1, &Book::learn(&doc, 1), &[fix]).unwrap(), &PaperText::default());
    let red = one.words.iter().filter(|w| w.color.is_some()).count();
    assert_eq!(red, words(&PROSE.join(" ")).len(), "that paragraph and no other");
}

#[test]
fn a_chapter_can_open_with_a_large_letter() {
    let sheet = read(&book(), 1);
    let page = styled(&sheet, &PaperText { drop_cap: 3, ..PaperText::default() });
    let usual = page.words.iter().map(|w| w.size).fold(0.0, f32::max);
    let first = page.words.iter().find(|w| w.text == "T").unwrap();
    assert!((first.size - usual).abs() < 0.01, "it is the largest letter of the page");
    let beside = page.words.iter().filter(|w| w.baseline < first.baseline + 1.0 && w.baseline > first.to[1] && w.text != "T");
    assert!(beside.clone().count() > 20 && beside.into_iter().all(|w| w.to[0] >= first.to[2] - 0.5));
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
fn programs_keep_the_places_of_their_words() {
    let doc = document(&[lines(60, 640, &PROSE)
        + &line("F3", 10, 60, 540, "while k < n:")
        + &line("F3", 10, 84, 527, "k = k + 1")
        + &line("F1", 11, 60, 500, "Here the word")
        + &line("F3", 11, 134, 500, "while")
        + &line("F1", 11, 172, 500, "starts a loop.")]);
    let sheet = read(&doc, 0);
    let code: Vec<_> = sheet.blocks.iter().filter(|b| b.role == Role::Code).collect();
    assert_eq!(code.len(), 1, "the program is one stretch");
    assert!(paragraphs(&sheet).iter().any(|(_, t)| t == "Here the word while starts a loop."));
    let page = styled(&sheet, &PaperText::default());
    let inner = page.words.iter().find(|w| w.text == "k" && (80.0..86.0).contains(&w.from[0][0])).unwrap();
    assert!((inner.x - 84.0).abs() < 1.0, "an indented line stays indented");
}

#[test]
fn a_copy_says_each_word_once_and_the_document_is_untouched() {
    let doc = book();
    let before = myapp_edit::page_lines(&doc, 1).unwrap().0.len();
    let faces = Faces::own();
    let page = styled(&read(&doc, 1), &PaperText { scale: 130.0, ..PaperText::default() });
    let mut copy = doc.clone();
    let fonts = embed(&mut copy, &faces, [&page]).unwrap();
    rewrite(&mut copy, 1, &page, &fonts, [220, 216, 204], [30, 30, 31]).unwrap();
    let said: String = myapp_edit::page_lines(&copy, 1).unwrap().0.iter().map(|l| l.text.clone() + " ").collect();
    assert_eq!(said.matches("herring").count(), 2, "once in each paragraph: {said}");
    let shown = myapp_model::page_at(&copy, 1).unwrap().crop(&copy);
    assert!((shown[2] - shown[0] - f64::from(page.size[0])).abs() < 0.1, "the page is as large as its text needs");
    assert_eq!(said.matches("long night").count(), 1);
    assert_eq!(myapp_edit::page_lines(&doc, 1).unwrap().0.len(), before);
}
