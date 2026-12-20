//! A note (Markdown the Notes panel writes) as Word: the CommonMark subset craft-markdown reads, with headings, lists,
//! quotes, code, tables and dividers.

/// The note `markdown` as a Word document (.docx) titled `title`. Empty when the writer fails.
pub fn note_docx(markdown: &str, title: &str) -> Vec<u8> {
    let mut doc = craft_markdown::import(markdown);
    doc.core.title = title.to_owned();
    craft_docx::set_application_name(super::as_docx::APPLICATION);
    craft_docx::write(&doc).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    /// The note's heading and its list come out as Word text.
    #[test]
    fn a_note_becomes_a_word_document_with_its_text() {
        let bytes = super::note_docx("# Ethics\n\n- virtue\n- habit\n", "Ethics");
        assert!(bytes.starts_with(b"PK"), "a zip package");
        let doc = craft_docx::read(&bytes);
        assert!(doc.is_ok(), "reads back");
        if let Ok(doc) = doc {
            let text = format!("{:?}", doc.body);
            assert!(text.contains("Ethics") && text.contains("virtue") && text.contains("habit"));
        }
    }
}
