//! Reading profiles: named reading colours. The default profile is the app-wide reading colours every opened PDF
//! starts with (`MyAppApp::reading_colors`); a profile picked for one document (View ▸ Reading profile) is remembered
//! for that file and comes back when it opens again. Colours are remapped while rendering only; images keep theirs.

use std::collections::BTreeMap;

use myapp_render::{ReadingColors, ReadingParams};

use crate::MyAppApp;

/// The most profiles kept, and the longest name.
pub(crate) const MAX_PROFILES: usize = 50;
pub(crate) const MAX_NAME_CHARS: usize = 60;

/// The most files whose profile is remembered; the oldest choice goes first.
pub(crate) const MAX_REMEMBERED_FILES: usize = 500;

/// The prefix of a saved profile's id; built-in profiles have bare ids.
const SAVED: &str = "profile:";

/// A reading profile the person saved: a name and its colours.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReadingProfile {
    pub name: String,
    pub colors: ReadingColors,
}

/// The files whose reading profile was picked for them, by path, oldest choice first.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RememberedProfiles {
    /// Path → profile id.
    pub files: BTreeMap<String, String>,
    /// The paths in the order they were last chosen, oldest first.
    pub order: Vec<String>,
}

impl RememberedProfiles {
    pub(crate) fn remember(&mut self, path: &str, id: &str) {
        self.order.retain(|p| p != path);
        self.order.push(path.to_owned());
        self.files.insert(path.to_owned(), id.to_owned());
        while self.order.len() > MAX_REMEMBERED_FILES {
            let oldest = self.order.remove(0);
            self.files.remove(&oldest);
        }
    }
}

const fn colors(text: [u8; 3], background: [u8; 3]) -> ReadingColors {
    ReadingColors { params: Some(ReadingParams { text, background, only_black: false, line_art: true }) }
}

/// Warm brown text on cream paper.
pub(crate) const SEPIA: ReadingColors = colors([0x5b, 0x46, 0x36], [0xf4, 0xec, 0xd8]);
/// Soft grey text on a deep blue-black page.
pub(crate) const NIGHT: ReadingColors = colors([0xc9, 0xd1, 0xd9], [0x0d, 0x11, 0x17]);
/// Slate text on a cool, pale page.
pub(crate) const COOL_PAPER: ReadingColors = colors([0x2b, 0x34, 0x40], [0xee, 0xf2, 0xf6]);

/// Near-black text on a soft grey page, dimmer than paper without turning dark.
pub(crate) const MIST: ReadingColors = colors([0x0f, 0x0f, 0x0f], [0xc1, 0xc4, 0xc9]);

/// The built-in profiles: id, English label and colours. `off` leaves the pages as they are.
pub(crate) fn built_in() -> [(&'static str, &'static str, ReadingColors); 9] {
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
    ]
}

/// The id of the saved profile `name`.
pub(crate) fn saved_id(name: &str) -> String {
    format!("{SAVED}{name}")
}

/// Every profile, built-in ones first: id, label and colours.
pub(crate) fn all(saved: &[ReadingProfile]) -> Vec<(String, String, ReadingColors)> {
    built_in()
        .into_iter()
        .map(|(id, label, colors)| (id.to_owned(), label.to_owned(), colors))
        .chain(saved.iter().map(|p| (saved_id(&p.name), p.name.clone(), p.colors)))
        .collect()
}

/// The colours of the profile `id`, a built-in id, a saved profile's id or a saved profile's name.
pub(crate) fn colors_of(saved: &[ReadingProfile], id: &str) -> Option<ReadingColors> {
    let name = id.strip_prefix(SAVED).unwrap_or(id);
    built_in()
        .into_iter()
        .find(|(i, ..)| *i == id)
        .map(|(.., c)| c)
        .or_else(|| saved.iter().find(|p| p.name == name || p.name.eq_ignore_ascii_case(name)).map(|p| p.colors))
}

/// The id of the first profile with `colors`, built-in ones first; `None` for colours no profile has.
pub(crate) fn id_of(saved: &[ReadingProfile], colors: ReadingColors) -> Option<String> {
    all(saved).into_iter().find(|(.., c)| *c == colors).map(|(id, ..)| id)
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
    /// The reading colours a document opened from `path` starts with: the profile picked for that file, else the
    /// default profile.
    pub(crate) fn reading_colors_for(&self, path: Option<&str>) -> ReadingColors {
        path.and_then(|p| self.remembered_profiles.files.get(p)).and_then(|id| colors_of(&self.reading_profiles, id)).unwrap_or(self.reading_colors)
    }

    /// The reading colours the active document shows, `None` with no document.
    pub(crate) fn active_reading_colors(&self) -> Option<ReadingColors> {
        let (_, id) = self.active_ids()?;
        self.session.reading_colors(id)
    }

    /// Shows the active document in the profile `id` (an id or a saved profile's name) and remembers it for its file.
    pub fn use_reading_profile(&mut self, id: &str) -> Result<(), String> {
        let colors = colors_of(&self.reading_profiles, id).ok_or_else(|| format!("no reading profile {id:?}"))?;
        let Some((_, doc)) = self.active_ids() else { return Err("open a document first".into()) };
        self.session.set_reading_colors(doc, colors);
        let key = id_of(&self.reading_profiles, colors).unwrap_or_else(|| id.to_owned());
        if let Some(path) = self.session.get(doc).and_then(|d| d.path.clone()) {
            self.remembered_profiles.remember(&path, &key);
        }
        Ok(())
    }

    /// Moves the active document to the next profile in the list, after the last back to the first.
    pub(crate) fn next_reading_profile(&mut self) {
        let Some(current) = self.active_reading_colors() else { return };
        let profiles = all(&self.reading_profiles);
        let at = profiles.iter().position(|(.., c)| *c == current);
        let next = at.map_or(0, |i| (i + 1) % profiles.len());
        if let Some((id, label, _)) = profiles.get(next).cloned()
            && self.use_reading_profile(&id).is_ok()
        {
            self.notify(crate::i18n::fmt(tl!("Reading profile: {name}"), &[("name", &label)]));
        }
    }

    /// Saves the colours `colors` as the profile `name`.
    pub(crate) fn save_reading_profile(&mut self, name: &str, colors: ReadingColors) -> Result<(), String> {
        if let Some(refused) = name_refused(&self.reading_profiles, name) {
            return Err(refused.to_owned());
        }
        self.reading_profiles.push(ReadingProfile { name: clean_name(name), colors });
        Ok(())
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
        let saved = vec![ReadingProfile { name: "Mine".into(), colors: SEPIA }];
        assert!(name_refused(&saved, "  ").is_some());
        assert!(name_refused(&saved, "mine").is_some(), "names differ by more than case");
        assert!(name_refused(&saved, "sepia").is_some(), "a built-in profile's name is taken");
        assert!(name_refused(&saved, "Evening").is_none());
        assert_eq!(clean_name(" a\u{7}b "), "ab");
        assert_eq!(colors_of(&saved, "Mine"), Some(SEPIA));
        assert_eq!(colors_of(&saved, &saved_id("Mine")), Some(SEPIA));
    }
}
