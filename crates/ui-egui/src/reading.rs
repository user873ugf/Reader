//! Reading profiles: named reading colours. The default profile is the app-wide reading colours every opened PDF
//! starts with (`MyAppApp::reading_colors`); a profile picked for one document (View ▸ Paper) is remembered
//! for that file and comes back when it opens again. Colours are remapped while rendering only; images keep theirs.
//!
//! A profile can also set the text ([`PaperText`]): its typefaces, sizes, spacing and margins. The Paper view then shows the
//! pages set that way (`crate::paper_view`), and the templates are made in its editor (`crate::dialogs::paper_editor`).

use std::collections::BTreeMap;

use myapp_engine::DocId;
use myapp_engine::paper::{CLEAR, HUMANIST, NEWS, OLD_STYLE, Paper, SERIF, SLAB, TYPEWRITER};
use myapp_engine::paper_text::{Align, Fix, PaperText};
use myapp_render::{ReadingColors, ReadingParams};

use crate::MyAppApp;

/// The most profiles kept, and the longest name.
pub(crate) const MAX_PROFILES: usize = 50;
pub(crate) const MAX_NAME_CHARS: usize = 60;

/// The most files whose profile is remembered; the oldest choice goes first.
pub(crate) const MAX_REMEMBERED_FILES: usize = 500;

/// The prefix of a saved profile's id; built-in profiles have bare ids.
const SAVED: &str = "profile:";

/// A reading profile the person saved: a name, its colours, and how it sets the text when it does.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ReadingProfile {
    pub name: String,
    pub colors: ReadingColors,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typography: Option<PaperText>,
}

/// The files whose reading profile was picked for them, by path, oldest choice first.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RememberedProfiles {
    /// Path → profile id.
    pub files: BTreeMap<String, String>,
    /// The paths in the order they were last chosen, oldest first.
    pub order: Vec<String>,
    /// The parts of a file's pages the reader corrected in the Paper view.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fixes: BTreeMap<String, Vec<Fix>>,
}

/// The most corrections kept for one file.
pub(crate) const MAX_FIXES: usize = 500;

impl RememberedProfiles {
    pub(crate) fn remember(&mut self, path: &str, id: &str) {
        self.order.retain(|p| p != path);
        self.order.push(path.to_owned());
        self.files.insert(path.to_owned(), id.to_owned());
        while self.order.len() > MAX_REMEMBERED_FILES {
            let oldest = self.order.remove(0);
            self.files.remove(&oldest);
            self.fixes.remove(&oldest);
        }
    }
}

const fn colors(text: [u8; 3], background: [u8; 3]) -> ReadingColors {
    ReadingColors { params: Some(ReadingParams { text, background, only_black: false, line_art: true }) }
}

/// Warm brown text on the tan paper of an old book.
pub(crate) const SEPIA: ReadingColors = colors([0x4a, 0x35, 0x24], [0xee, 0xdd, 0xba]);
/// Soft grey text on a deep blue-black page.
pub(crate) const NIGHT: ReadingColors = colors([0xc9, 0xd1, 0xd9], [0x0d, 0x14, 0x21]);
/// Slate text on a cool, pale page.
pub(crate) const COOL_PAPER: ReadingColors = colors([0x1f, 0x2d, 0x3d], [0xdf, 0xea, 0xf4]);

/// Near-black text on a soft grey page, dimmer than paper without turning dark.
pub(crate) const MIST: ReadingColors = colors([0x0f, 0x0f, 0x0f], [0xc1, 0xc4, 0xc9]);

/// Dark ink on ivory paper, and soft light text on the dark grey of the app's own theme.
const IVORY: ReadingColors = colors([0x2a, 0x26, 0x22], [0xf6, 0xf1, 0xe6]);
const GRAPHITE: ReadingColors = colors([0xd6, 0xd3, 0xcd], [0x1e, 0x1e, 0x1f]);

/// How the built-in template `id` sets the text: each its own typeface, headings and spacing. `None` for the pages as they
/// are.
fn typography(id: &str) -> Option<PaperText> {
    // The face, the line's height, and the colour of headings.
    let (face, line, heading) = match id {
        "black-on-white" => (NEWS, 1.28, [0x00, 0x00, 0x00]),
        "white-on-black" => ("", 1.5, [0xff, 0xff, 0xff]),
        "yellow-on-black" => (CLEAR, 1.5, [0xff, 0xff, 0xff]),
        "green-on-black" => (TYPEWRITER, 1.4, [0xb6, 0xff, 0xb6]),
        "sepia" => (OLD_STYLE, 1.36, [0x8a, 0x35, 0x18]),
        "night" => ("", 1.5, [0x7a, 0xb8, 0xff]),
        "cool-paper" => (HUMANIST, 1.45, [0x1b, 0x58, 0x9c]),
        "mist" => (SLAB, 1.4, [0x3a, 0x2f, 0x5c]),
        "book" => (SERIF, 1.42, [0x7a, 0x2a, 0x2a]),
        "book-night" => (SERIF, 1.42, [0xd9, 0x96, 0x62]),
        _ => return None,
    };
    let mut text = PaperText { face: face.to_owned(), line, ..PaperText::default() };
    for look in [&mut text.title, &mut text.heading, &mut text.subheading] {
        look.color = Some(heading);
    }
    match id {
        "black-on-white" => text.body.align = Align::Justify,
        "yellow-on-black" => {
            text.body.size = 108.0;
            text.body.align = Align::Left;
        }
        "green-on-black" => {
            text.body.size = 92.0;
            text.body.align = Align::Left;
            text.indent = 0.0;
            text.paragraph = 50.0;
        }
        "night" | "cool-paper" | "white-on-black" => {
            text.indent = 0.0;
            text.paragraph = 45.0;
        }
        "mist" => (text.heading.italic, text.subheading.italic) = (true, true),
        "sepia" | "book" | "book-night" => {
            text.title.bold = id == "sepia";
            text.title.align = Align::Center;
            (text.heading.bold, text.heading.italic) = (false, true);
            text.body.align = Align::Justify;
        }
        _ => {}
    }
    Some(text)
}

/// The built-in profiles: id, English label and colours. `off` leaves the pages as they are.
pub(crate) fn built_in() -> [(&'static str, &'static str, ReadingColors); 11] {
    [
        ("off", tl!("Off"), ReadingColors::default()),
        ("black-on-white", tl!("Black on white"), ReadingColors::BLACK_ON_WHITE),
        ("white-on-black", tl!("White on black"), ReadingColors::WHITE_ON_BLACK),
        ("yellow-on-black", tl!("Yellow on black"), ReadingColors::YELLOW_ON_BLACK),
        ("green-on-black", tl!("Green on black"), ReadingColors::GREEN_ON_BLACK),
        ("sepia", tl!("Sepia"), SEPIA),
        ("night", tl!("Night"), NIGHT),
        ("cool-paper", tl!("Cool paper"), COOL_PAPER),
        ("mist", tl!("Mist"), MIST),
        ("book", tl!("Book page"), IVORY),
        ("book-night", tl!("Book page at night"), GRAPHITE),
    ]
}

/// The id of the saved profile `name`.
pub(crate) fn saved_id(name: &str) -> String {
    format!("{SAVED}{name}")
}

/// How a profile shows the pages: its colours, and how it sets the text when it does.
pub(crate) type LookOf = (ReadingColors, Option<PaperText>);

/// Every profile, built-in ones first: id, label and look.
pub(crate) fn looks(saved: &[ReadingProfile]) -> Vec<(String, String, LookOf)> {
    built_in()
        .into_iter()
        .map(|(id, label, colors)| (id.to_owned(), label.to_owned(), (colors, typography(id))))
        .chain(saved.iter().map(|p| (saved_id(&p.name), p.name.clone(), (p.colors, p.typography.clone()))))
        .collect()
}

/// Every profile, built-in ones first: id, label and colours.
pub(crate) fn all(saved: &[ReadingProfile]) -> Vec<(String, String, ReadingColors)> {
    looks(saved).into_iter().map(|(id, label, (colors, _))| (id, label, colors)).collect()
}

/// The look of the profile `id`, a built-in id, a saved profile's id or a saved profile's name.
pub(crate) fn look_of(saved: &[ReadingProfile], id: &str) -> Option<LookOf> {
    let looks = looks(saved);
    let named =
        |name: &str| looks.iter().position(|(_, label, _)| label == name).or_else(|| looks.iter().position(|(_, l, _)| l.eq_ignore_ascii_case(name)));
    let at = looks.iter().position(|(i, ..)| i == id).or_else(|| named(id.strip_prefix(SAVED).unwrap_or(id)))?;
    looks.into_iter().nth(at).map(|(.., look)| look)
}

/// The id of the first profile with this look, built-in ones first; `None` for a look no profile has.
pub(crate) fn id_of(saved: &[ReadingProfile], colors: ReadingColors, text: Option<&PaperText>) -> Option<String> {
    looks(saved).into_iter().find(|(.., (c, t))| *c == colors && t.as_ref() == text).map(|(id, ..)| id)
}

/// A profile name made usable: trimmed, without control characters, and at most [`MAX_NAME_CHARS`] long.
pub(crate) fn clean_name(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(MAX_NAME_CHARS).collect::<String>().trim().to_owned()
}

/// Why `name` can't be a new profile's name, or `None` when it can.
pub(crate) fn name_refused(saved: &[ReadingProfile], name: &str) -> Option<&'static str> {
    let name = clean_name(name);
    if name.is_empty() {
        Some(tl!("Type a name for the profile."))
    } else if saved.len() >= MAX_PROFILES {
        Some(tl!("There are already 50 profiles. Delete one first."))
    } else if all(saved).iter().any(|(_, label, _)| label.eq_ignore_ascii_case(&name)) {
        Some(tl!("A profile has this name already."))
    } else {
        None
    }
}

impl MyAppApp {
    /// The look a document opened from `path` starts with: the profile picked for that file, else the default profile.
    fn look_for(&self, path: Option<&str>) -> LookOf {
        path.and_then(|p| self.remembered_profiles.files.get(p))
            .and_then(|id| look_of(&self.reading_profiles, id))
            .unwrap_or_else(|| (self.reading_colors, self.reading_text.clone()))
    }

    /// Shows a document that was just opened in the profile it starts with.
    pub(crate) fn start_reading(&mut self, id: DocId) {
        let look = self.look_for(self.session.get(id).and_then(|d| d.path.as_deref()));
        self.show_look(id, look);
    }

    /// Shows document `id` in `look`, with the corrections made to its pages.
    pub(crate) fn show_look(&mut self, id: DocId, (colors, text): LookOf) {
        let path = self.session.get(id).and_then(|d| d.path.clone());
        let fixes = path.and_then(|p| self.remembered_profiles.fixes.get(&p).cloned()).unwrap_or_default();
        let mut changed = self.session.set_reading_colors(id, colors);
        changed |= self.session.set_paper(id, text.map(|text| Paper { text: text.clamped(), fixes }));
        if changed {
            for view in self.views.iter_mut().filter(|v| v.id == id) {
                view.invalidate_content();
            }
        }
    }

    /// The look the active document has, `None` with no document.
    pub(crate) fn active_look(&self) -> Option<LookOf> {
        let (_, id) = self.active_ids()?;
        Some((self.session.reading_colors(id)?, self.session.get(id)?.paper_wanted().map(|p| p.text.clone())))
    }

    /// Shows the active document in the profile `id` (an id or a saved profile's name) and remembers it for its file.
    pub fn use_reading_profile(&mut self, id: &str) -> Result<(), String> {
        let look = look_of(&self.reading_profiles, id).ok_or_else(|| format!("no reading profile {id:?}"))?;
        let Some((_, doc)) = self.active_ids() else { return Err("open a document first".into()) };
        let key = id_of(&self.reading_profiles, look.0, look.1.as_ref()).unwrap_or_else(|| id.to_owned());
        if let Some(path) = self.session.get(doc).and_then(|d| d.path.clone()) {
            self.remembered_profiles.remember(&path, &key);
        }
        self.show_look(doc, look);
        Ok(())
    }

    /// Moves the active document to the next profile in the list, after the last back to the first.
    pub(crate) fn next_reading_profile(&mut self) {
        let Some(current) = self.active_look() else { return };
        let profiles = looks(&self.reading_profiles);
        let at = profiles.iter().position(|(.., look)| *look == current);
        let next = at.map_or(0, |i| (i + 1) % profiles.len());
        if let Some((id, label, _)) = profiles.get(next).cloned()
            && self.use_reading_profile(&id).is_ok()
        {
            self.notify(crate::i18n::fmt(tl!("Paper theme: {name}"), &[("name", &label)]));
        }
    }

    /// Saves the look `(colors, typography)` as the profile `name`.
    pub(crate) fn save_reading_profile(&mut self, name: &str, (colors, typography): LookOf) -> Result<(), String> {
        if let Some(refused) = name_refused(&self.reading_profiles, name) {
            return Err(refused.to_owned());
        }
        self.reading_profiles.push(ReadingProfile { name: clean_name(name), colors, typography });
        Ok(())
    }

    /// Changes the saved profile `old`: its name, its look or both. The files read in it, and the default, follow.
    pub(crate) fn change_reading_profile(&mut self, old: &str, name: &str, look: LookOf) -> Result<(), String> {
        let at = self.reading_profiles.iter().position(|p| p.name == old).ok_or_else(|| format!("no reading profile {old:?}"))?;
        let mut others = self.reading_profiles.clone();
        let before = others.remove(at);
        if let Some(refused) = name_refused(&others, name) {
            return Err(refused.to_owned());
        }
        let name = clean_name(name);
        let (was, now) = (saved_id(old), saved_id(&name));
        for id in self.remembered_profiles.files.values_mut().filter(|id| **id == was) {
            id.clone_from(&now);
        }
        let old_look = (before.colors, before.typography);
        if (self.reading_colors, self.reading_text.as_ref()) == (old_look.0, old_look.1.as_ref()) {
            (self.reading_colors, self.reading_text) = look.clone();
        }
        let shown: Vec<DocId> = self
            .session
            .docs()
            .iter()
            .filter(|d| d.path.as_ref().is_some_and(|p| self.remembered_profiles.files.get(p) == Some(&now)))
            .map(|d| d.id)
            .collect();
        self.reading_profiles[at] = ReadingProfile { name, colors: look.0, typography: look.1.clone() };
        for id in shown {
            self.show_look(id, look.clone());
        }
        Ok(())
    }

    /// Deletes the saved profile `name`. Documents that show it keep their look until they are closed.
    pub(crate) fn delete_reading_profile(&mut self, name: &str) -> bool {
        let before = self.reading_profiles.len();
        self.reading_profiles.retain(|p| p.name != name);
        let id = saved_id(name);
        self.remembered_profiles.files.retain(|_, v| *v != id);
        before != self.reading_profiles.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remembered_file_list_forgets_the_oldest_choice_first() {
        let mut files = RememberedProfiles::default();
        for i in 0..=MAX_REMEMBERED_FILES {
            files.remember(&format!("/b/{i}.pdf"), "night");
        }
        assert!(!files.files.contains_key("/b/0.pdf"), "the oldest went");
        files.remember("/b/1.pdf", "sepia");
        files.remember("/b/new.pdf", "sepia");
        assert!(files.files.contains_key("/b/1.pdf"), "choosing again keeps it");
        assert_eq!(files.files.len(), MAX_REMEMBERED_FILES);
    }

    #[test]
    fn names_are_unique_and_cleaned() {
        let saved = vec![ReadingProfile { name: "Mine".into(), colors: SEPIA, typography: None }];
        assert!(name_refused(&saved, "  ").is_some());
        assert!(name_refused(&saved, "mine").is_some(), "names differ by more than case");
        assert!(name_refused(&saved, "sepia").is_some(), "a built-in profile's name is taken");
        assert!(name_refused(&saved, "Evening").is_none());
        assert_eq!(clean_name(" a\u{7}b "), "ab");
        assert_eq!(look_of(&saved, "Mine"), Some((SEPIA, None)));
        assert_eq!(look_of(&saved, &saved_id("Mine")), Some((SEPIA, None)));
    }
}
