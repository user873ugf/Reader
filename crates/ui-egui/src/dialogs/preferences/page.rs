//! The settings of the section chosen, or those the search finds in every section: each page's groups of rows, the words
//! first and a small control at the end of the row.

use craft::theme::{ControlSize, Variant};
use craft::ui::choice::{Segmented, Swatch};
use craft::ui::display::Shade;
use craft::ui::pickers::Select;
use craft::ui::text::{HexField, NumberField};

use super::*;
use crate::dialogs::studio;

/// The widest the settings grow: further apart, a row's words and its control would lose each other.
const WIDEST: f32 = 820.0;
/// The most options of a choice that shows them all side by side, and the letters they may take: each has the room of the
/// longest.
const SEGMENTS: usize = 4;
const SEGMENTS_CHARS: usize = 42;

enum Kind {
    Bool(bool),
    Choice(String, Vec<Entry<String>>),
    Number {
        value: f64,
        range: std::ops::RangeInclusive<f64>,
        decimals: usize,
        step: f64,
        whole: bool,
    },
    Text(String),
    Color(Rgba),
    /// Drawn by the settings themselves.
    Own,
}

struct ShownRow {
    key: String,
    label: String,
    help: String,
    enabled: bool,
    kind: Kind,
}

struct ShownPage {
    id: String,
    title: String,
    custom: bool,
    footnote: Option<String>,
    groups: Vec<(String, Vec<ShownRow>)>,
}

fn kind_of(row: &RowSpec<'_>) -> Kind {
    match &row.kind {
        RowKind::Bool(on) => Kind::Bool(*on),
        RowKind::Choice { value, options, .. } => {
            let own = |e: &Entry<&str>| Some(Entry::new((*e.value()?).to_owned(), e.label().clone()));
            Kind::Choice((*value).to_owned(), options.iter().filter_map(own).collect())
        }
        RowKind::Int { value, range, .. } => {
            Kind::Number { value: *value as f64, range: *range.start() as f64..=*range.end() as f64, decimals: 0, step: 1.0, whole: true }
        }
        RowKind::Float { value, range, decimals, .. } => {
            let decimals = usize::from(*decimals);
            let step = row.step.unwrap_or_else(|| 0.1_f64.powi(decimals.min(6) as i32) * 5.0);
            Kind::Number { value: *value, range: range.clone(), decimals, step, whole: false }
        }
        RowKind::Text(text) => Kind::Text((*text).to_owned()),
        RowKind::Color(color) => Kind::Color(*color),
        _ => Kind::Own,
    }
}

/// What `pages` show for the words `wanted`, lower-case: all of them for none, else the rows that say every one of the
/// words, with the whole of a page that is named by them. Beside them, how many settings were found.
fn found(pages: &[PageSpec<'_>], wanted: &[String]) -> (Vec<ShownPage>, usize) {
    let says = |parts: &[&str]| {
        let text = parts.join(" ").to_lowercase();
        wanted.iter().all(|word| text.contains(word.as_str()))
    };
    let mut count = 0;
    let shown = pages.iter().filter_map(|page| {
        let whole = says(&[page.title, page.keywords, page.id]);
        let mut groups = Vec::new();
        for group in &page.groups {
            let title = group.title.unwrap_or_default();
            let kept = |row: &&RowSpec<'_>| row.visible && (whole || says(&[title, row.label, row.keywords, row.help.unwrap_or_default(), row.key]));
            let rows: Vec<ShownRow> = group
                .rows
                .iter()
                .filter(kept)
                .map(|row| ShownRow {
                    key: row.key.to_owned(),
                    label: row.label.to_owned(),
                    help: row.help.unwrap_or_default().to_owned(),
                    enabled: row.enabled,
                    kind: kind_of(row),
                })
                .collect();
            if !rows.is_empty() {
                count += rows.len();
                groups.push((title.to_owned(), rows));
            }
        }
        let custom = page.custom && whole;
        count += usize::from(custom && groups.is_empty());
        (custom || !groups.is_empty()).then(|| ShownPage {
            id: page.id.to_owned(),
            title: page.title.to_owned(),
            custom,
            footnote: page.footnote.map(str::to_owned),
            groups,
        })
    });
    (shown.collect(), count)
}

/// Shows the search and the settings; the colour asked for, if any.
pub(super) fn show(ui: &mut Ui, prefs: &mut Prefs<'_>, state: &mut PreferencesState, about: &studio::Section<SettingsTab>) -> Option<ColorRequest> {
    let words = Env::of(ui).words::<PreferencesWords>();
    let wanted: Vec<String> = state.search.split_whitespace().map(str::to_lowercase).collect();
    let (pages, count) = found(&prefs.pages(), &wanted);
    let width = ui.available_width().min(WIDEST);
    ui.horizontal(|ui| {
        let field = TextField::search(words.search_label.clone(), Bind::bound(&mut state.search)).placeholder(words.search_placeholder.clone());
        field.show(ui);
        if !wanted.is_empty() {
            let words = if count == 1 { &words.match_one } else { &words.match_other };
            Text::new(words.fill(&[("n", &count.to_string())])).shade(Shade::Muted).show(ui);
        }
    });
    if pages.is_empty() {
        Notice::new(Tone::Info, words.no_matches.clone()).layout(NoticeLayout::Centred).show(ui);
        return None;
    }
    let found = studio::Section { label: tl!("Settings found"), about: tl!("From every section."), ..*about };
    let header = if wanted.is_empty() { about } else { &found };
    let mut ask = None;
    // The host names a page once, to have it brought into view.
    let jump = (!state.selected.is_empty() && state.scrolled_to != state.selected).then(|| state.selected.clone());
    let at = SettingsTab::ALL.iter().position(|tab| *tab == about.id).unwrap_or_default();
    studio::page(ui, ("settings", at), header, egui::vec2(width, ui.available_height()), |ui| {
        for page in &pages {
            let top = ui.cursor().min;
            ui.push_id(&page.id, |ui| show_page(ui, prefs, page, (pages.len() > 1 || !wanted.is_empty(), wanted.is_empty()), &words, &mut ask));
            if jump.as_ref() == Some(&page.id) {
                ui.scroll_to_rect(egui::Rect::from_min_size(top, egui::vec2(1.0, 1.0)), Some(egui::Align::TOP));
                state.scrolled_to.clone_from(&page.id);
            }
        }
    });
    ask
}

fn show_page(
    ui: &mut Ui,
    prefs: &mut Prefs<'_>,
    page: &ShownPage,
    (titled, resets): (bool, bool),
    words: &PreferencesWords,
    ask: &mut Option<ColorRequest>,
) {
    ui.add_space(8.0);
    if titled || resets {
        ui.horizontal(|ui| {
            if titled {
                Text::new(page.title.clone()).role(TypeRole::Heading).show(ui);
            }
            if resets {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let reset = Button::new(words.reset_section.clone()).variant(Variant::GHOST).size(ControlSize::Sm).id_salt("reset");
                    if reset.show(ui).clicks > 0 {
                        prefs.reset_page(&page.id);
                    }
                });
            }
        });
    }
    if page.custom {
        studio::group(ui, "", |ui| {
            ui.add_space(8.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                prefs.custom_page(ui, &page.id);
            });
            ui.add_space(8.0);
        });
    }
    for (title, rows) in &page.groups {
        studio::group(ui, title, |ui| {
            for row in rows {
                ui.push_id(&row.key, |ui| ui.add_enabled_ui(row.enabled, |ui| show_row(ui, prefs, row, ask)));
            }
        });
    }
    if let Some(note) = &page.footnote {
        ui.add_space(2.0);
        Text::new(note.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
    }
    ui.add_space(8.0);
}

fn show_row(ui: &mut Ui, prefs: &mut Prefs<'_>, row: &ShownRow, ask: &mut Option<ColorRequest>) {
    let says = (row.label.as_str(), row.help.as_str());
    let small = ControlSize::Sm;
    let set = match &row.kind {
        Kind::Bool(value) => {
            let mut on = *value;
            studio::toggle(ui, says, &mut on).then_some(PrefValue::Bool(on))
        }
        Kind::Choice(value, options) => {
            let longest = options.iter().map(|o| o.label().as_str().chars().count()).max().unwrap_or_default();
            let mut now = value.clone();
            if (2..=SEGMENTS).contains(&options.len()) && longest * options.len() <= SEGMENTS_CHARS {
                studio::row_of(ui, says, 340.0, |ui| Segmented::new(row.label.clone(), Bind::bound(&mut now), options).size(small).show(ui));
            } else {
                studio::row_of(ui, says, 230.0, |ui| Select::new(row.label.clone(), Bind::bound(&mut now), options).size(small).show(ui));
            }
            (now != *value).then_some(PrefValue::Choice(now))
        }
        Kind::Number { value, range, decimals, step, whole } => {
            let mut now = Some(*value);
            studio::row_of(ui, says, 120.0, |ui| {
                let field = NumberField::new(row.label.clone(), Bind::bound(&mut now)).range(range.clone()).step(*step);
                field.commit_decimals(*decimals).size(small).show(ui)
            });
            let now = now.filter(|now| now != value);
            now.map(|now| if *whole { PrefValue::Int(now.round() as i64) } else { PrefValue::Float(now) })
        }
        Kind::Text(value) => {
            let mut now = value.clone();
            studio::row_of(ui, says, 230.0, |ui| TextField::new(row.label.clone(), Bind::bound(&mut now)).size(small).show(ui));
            (now != *value).then_some(PrefValue::Text(now))
        }
        Kind::Color(value) => {
            let mut now = *value;
            studio::row_of(ui, says, 150.0, |ui| {
                HexField::hex(row.label.clone(), Bind::bound(&mut now)).id_salt("hex").size(small).show(ui);
                let swatch = Swatch::new(row.label.clone(), Srgba::from(*value)).picker(&row.key).id_salt("choose").size(small).show(ui);
                if swatch.pick_color.is_some() {
                    *ask = swatch.pick_color;
                }
            });
            (now != *value).then_some(PrefValue::Color(now))
        }
        Kind::Own => {
            ui.add_space(8.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                prefs.custom_row(ui, &row.key);
            });
            if !row.help.is_empty() {
                Text::new(row.help.clone()).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
            }
            ui.add_space(8.0);
            None
        }
    };
    if let Some(value) = set {
        prefs.set(&row.key, value);
    }
}
