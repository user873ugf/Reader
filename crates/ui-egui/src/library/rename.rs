//! Rename… on a book of the shelf: the name typed becomes the file's name and the PDF's own title, in one step. The book's
//! notes, cover, reading place and recent entry follow it, and no other file is ever replaced.

use std::path::{Path, PathBuf};

use craft::host::queue::Priority;
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Show as _};
use craft::ui::dialog::dialog_id;
use craft::ui::display::{Shade, Text};
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};

use crate::MyAppApp;

/// The dialog's key.
const KEY: &str = "library.rename";
/// The largest file whose title is changed: a bigger one only gets its new name.
const MAX_TITLE_BYTES: u64 = 512 * 1024 * 1024;

/// What renaming a book brought back.
pub(crate) struct Renamed {
    old: String,
    /// Where the book is now, or why it kept its name.
    new: Result<PathBuf, String>,
    /// The PDF's own title says the new name too.
    titled: bool,
}

/// The file name for a book titled `title`: `author` goes in front when the file's name is where it is known from, and the
/// characters a file name can't have become dashes.
fn file_name(current: &Path, author: &str, title: &str) -> String {
    let plain = |text: &str| text.trim().chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '-' } else { c }).collect::<String>();
    let name = plain(title);
    let name = name.trim_end_matches(['.', ' ']);
    let stem = current.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let front = format!("{author} - ");
    if name.is_empty() || author.is_empty() || !stem.starts_with(&front) || name.starts_with(&front) {
        name.to_owned()
    } else {
        format!("{front}{name}")
    }
}

/// Renames the file at `old` to `name` and gives the PDF `title`.
fn rename(old: &str, name: &str, title: &str) -> Renamed {
    let new = match myapp_engine::rename_closed(Path::new(old), name) {
        Ok(new) => new,
        Err(e) => return Renamed { old: old.to_owned(), new: Err(e.to_string()), titled: false },
    };
    let titled = myapp_engine::guard(|| retitle(&new, title)).unwrap_or(false);
    Renamed { old: old.to_owned(), new: Ok(new), titled }
}

/// Writes `title` into the PDF at `file`, through a copy beside it, so the book is whole at every moment.
fn retitle(file: &Path, title: &str) -> bool {
    if std::fs::metadata(file).map_or(true, |m| m.len() > MAX_TITLE_BYTES) {
        return false;
    }
    let Ok(bytes) = std::fs::read(file) else { return false };
    let Some(out) = myapp_engine::retitled(std::sync::Arc::new(bytes), title) else { return false };
    let part = file.with_extension("pdf.part");
    if part.exists() || std::fs::write(&part, out.as_slice()).is_err() || std::fs::rename(&part, file).is_err() {
        let _ = std::fs::remove_file(&part);
        return false;
    }
    true
}

impl MyAppApp {
    /// Rename… on the book at `path`: the dialog, with its title in the field.
    pub(crate) fn start_book_rename(&mut self, ctx: &egui::Context, path: &str) {
        let (title, author) = self.book_names(path);
        let current = PathBuf::from(path);
        let mut fields = DialogFields::new();
        fields.set("name", title.as_str());
        self.library.renaming = Some(path.to_owned());
        let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| dialog(&current, &author, &title, fields));
        crate::dialogs::host::open(self, dialog);
    }

    /// The title and author of the book at `path` as the shelf shows them.
    fn book_names(&self, path: &str) -> (String, String) {
        let known = self.library.shelf.iter().flat_map(|s| &s.books).find(|b| b.path == path).cloned();
        match known.or_else(|| self.shelf_books().into_iter().find(|b| b.path == path)) {
            Some(book) => self.library.title_author(&book),
            None => {
                let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                super::scan::from_file_name(&name)
            }
        }
    }

    /// Takes the Rename dialog's answer.
    pub(crate) fn book_rename_pass(&mut self, ctx: &egui::Context) {
        let Some(answer) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(KEY)) else { return };
        let Some(path) = self.library.renaming.take() else { return };
        let Some(title) = answer.ok().and_then(|r| r.fields.text("name").map(str::to_owned)) else { return };
        if let Err(problem) = self.rename_book(ctx, &path, &title) {
            self.notify(problem);
        }
    }

    /// Gives the book at `path` the name `title`: its file, and the title inside the PDF.
    pub(crate) fn rename_book(&mut self, ctx: &egui::Context, path: &str, title: &str) -> Result<(), String> {
        let title = title.trim().to_owned();
        let (_, author) = self.book_names(path);
        let name = file_name(Path::new(path), &author, &title);
        myapp_engine::rename_target(Path::new(path), &name).map_err(|e| e.to_string())?;
        let absolute = crate::persist::last_view::absolute(path);
        let open = self.views.iter().find_map(|v| {
            let at = self.session.get(v.id)?.path.as_deref()?;
            (crate::persist::last_view::absolute(at) == absolute).then_some(v.id)
        });
        match open {
            // An open book is renamed through its tab, so the tab, its undo history and its unsaved work stay.
            Some(id) => {
                if self.session.get(id).is_some_and(|d| !d.is_signed() && d.allows_modification()) {
                    self.session.apply(id, myapp_engine::Edit::SetInfo { key: "Title".into(), value: title }).map_err(|e| e.to_string())?;
                }
                self.rename_draft = Some(crate::rename_ui::RenameDraft { id, name });
                self.rename_with_draft(ctx);
            }
            None => {
                let old = path.to_owned();
                self.library.rename_jobs.submit((), Priority::VISIBLE, move |_| rename(&old, &name, &title));
            }
        }
        Ok(())
    }

    /// Takes finished renames.
    pub(super) fn poll_renames(&mut self) {
        while let Some(done) = self.library.rename_jobs.try_recv() {
            let Renamed { old, new, titled } = done.result;
            match new {
                Ok(new) => {
                    let new = new.to_string_lossy().into_owned();
                    self.book_moved(&old, &new);
                    let name = Path::new(&new).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    if titled {
                        self.notify_fmt("Renamed to {name}", &[("name", &name)]);
                    } else {
                        self.notify_fmt(
                            "Renamed to {name}. The title inside the PDF stays: the file is signed, locked or can't be edited.",
                            &[("name", &name)],
                        );
                    }
                }
                Err(e) => {
                    let name = Path::new(&old).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.notify_fmt("Couldn't rename {name}: {e}", &[("name", &name), ("e", &e)]);
                }
            }
        }
    }

    /// The book at `old` is the file `new` now: what the app keeps about it follows.
    pub(crate) fn book_moved(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        let (old_full, new_full) = (crate::persist::last_view::absolute(old), crate::persist::last_view::absolute(new));
        let name = Path::new(new).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for recent in self.recent.iter_mut().filter(|r| r.path == old || r.path == old_full) {
            recent.path = new.to_owned();
            recent.name.clone_from(&name);
            if let Ok(meta) = std::fs::metadata(new) {
                recent.size = usize::try_from(meta.len()).unwrap_or(recent.size);
            }
        }
        for closed in self.closed_tabs.iter_mut().filter(|p| **p == old || **p == old_full) {
            *closed = new.to_owned();
        }
        for last in self.last_views.iter_mut().filter(|l| l.path == old_full) {
            last.path.clone_from(&new_full);
        }
        self.library.own.moved(old, new);
        self.library.stale = true;
        self.note_book_moved(&old_full, &new_full);
    }
}

/// The dialog over the values: the name, and under it the file name it makes or why it can't be used.
fn dialog<'b>(current: &Path, author: &str, title: &str, fields: &'b mut DialogFields) -> ParamDialog<'b> {
    let typed = fields.text("name").unwrap_or_default().trim().to_owned();
    let check = myapp_engine::rename_target(current, &file_name(current, author, &typed));
    let (line, refused) = match &check {
        Err(e) => (e.to_string(), true),
        Ok(Some(target)) => (target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), false),
        Ok(None) => (String::new(), false),
    };
    let ready = !refused && !typed.is_empty() && (matches!(check, Ok(Some(_))) || typed != title);
    let shown = line.clone();
    let mut dialog = ParamDialog::new(
        KEY,
        tl!("Rename book").to_string(),
        vec![Param::new("name", tl!("Name"), ParamKind::text("")).hint(tl!("Name")).full_width().select_on_focus()],
    )
    .values(Bind::bound(fields))
    .ok_label(tl!("Rename").into())
    .ok_enabled(ready)
    .below(move |ui, _| {
        if refused {
            Text::new(shown.clone()).tone(Tone::Bad).show(ui);
        } else {
            if !shown.is_empty() {
                Text::new(shown.clone()).shade(Shade::Muted).show(ui);
            }
            Text::new(tl!("The file on this computer and the title inside the PDF both change.")).shade(Shade::Muted).show(ui);
        }
    });
    if refused {
        dialog = dialog.ok_reason(line.into());
    }
    dialog
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_a_file_name_that_keeps_the_author_in_front() {
        let book = Path::new("/books/Plato - The Republic.pdf");
        assert_eq!(file_name(book, "Plato", "Republic: Book I"), "Plato - Republic- Book I");
        assert_eq!(file_name(Path::new("/books/scan.pdf"), "Plato", "Republic"), "Republic", "an author known from the PDF stays there");
    }
}
