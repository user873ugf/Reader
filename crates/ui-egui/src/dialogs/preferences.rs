//! Preferences: the draft the window edits and the model that applies each change to the app, in a window with a
//! row of tabs at the top (General, Appearance, Documents, Advanced, About, Shortcuts). A search lists the matching settings of
//! every tab.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use craft::behavior::IconId;
use craft::theme::ModeChoice;
use craft::theme::TypeRole;
use craft::theme::color::{Rgba, Srgba};
use craft::theme::selection::MotionChoice;
use craft::theme::variant::Tone;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Entry, Props as _, SaveKey, Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, DialogHost, DialogOutput};
use craft::ui::display::{Icon, Text};
use craft::ui::layout_components::Row;
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::patterns::preferences::{
    GroupSpec, PageSpec, PrefValue, PreferencesDraft, PreferencesLayout, PreferencesModel, PreferencesPage, PreferencesState, PreferencesWords,
    RowKind, RowSpec,
};
use craft::ui::primitives::IconSpec;
use craft::ui::runtime::env::{Env, Label};
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::runtime::words::CommonWords;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::text::TextField;
use craft::window::policy::TitleBarPref;
use egui::Ui;

pub(crate) mod look;
mod marks;

use crate::MyAppApp;
use crate::canvas::{Fit, PageDisplay, ViewDefaults};
use crate::colour_picker::PickerHost;
use crate::i18n::{self, Lang};
use crate::scroll_speed::ScrollSpeed;
use crate::side_panels::PanelId;
use crate::state::Mode;
use crate::ui_scale;
use crate::units::Unit;

/// What the open Preferences window keeps between passes; `MyAppApp::preferences` holds it while
/// the window is open.
pub struct PreferencesSession {
    state: PreferencesState,
    /// The tab shown while the search is empty.
    tab: SettingsTab,
    /// A command the About tab asked for; it runs once the window has closed.
    asked: Option<&'static str>,
    draft: PrefsDraft,
    /// The dialogs opened from inside the window (the colour picker), run in its own viewport.
    host: DialogHost,
    /// The colours the picker answered, waiting for `Prefs::nested` to write them into the draft.
    answers: Answers,
    /// The AI Integrations page, where the window lets agents in.
    #[cfg(not(target_arch = "wasm32"))]
    agents: Option<AgentsPart>,
}

/// Preferences › AI Integrations: the agent settings, saved apart from the preferences where
/// `myapp-cli mcp` reads them ([`crate::agents`]), and the link's state the page shows.
#[cfg(not(target_arch = "wasm32"))]
struct AgentsPart {
    /// The settings as the page edits them, under [`crate::agents::PAGE`].
    draft: craft::ui::patterns::preferences::SettingsDraft,
    /// The settings last saved.
    saved: crate::agents::AgentPrefs,
    status: craft::automation::agents::AgentLinkStatus,
    mcp_flag: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl AgentsPart {
    fn new((saved, status, mcp_flag): (crate::agents::AgentPrefs, craft::automation::agents::AgentLinkStatus, bool)) -> Self {
        let mut part = Self { draft: Default::default(), saved, status, mcp_flag };
        part.reset();
        part
    }

    /// The draft back to the settings last saved.
    fn reset(&mut self) {
        self.draft.set(crate::agents::PAGE, &crate::agents::prefs_json(&self.saved));
    }

    /// The draft key of MyApp's own consent.
    fn connect_key() -> String {
        format!("{}.{}", crate::agents::PAGE, crate::agents::CONNECT_AGENTS)
    }

    /// The settings the draft holds.
    fn edited(&self) -> crate::agents::AgentPrefs {
        match self.draft.get::<serde_json::Value>(crate::agents::PAGE) {
            Some(serde_json::Value::Object(saved)) => crate::agents::AgentPrefs::from_json(&saved),
            _ => self.saved.clone(),
        }
    }

    /// Follows the settings and the link as the window has them now.
    fn refresh(&mut self, app: &MyAppApp) {
        let Some((saved, status, mcp_flag)) = app.agents_page_state() else { return };
        if saved != self.saved {
            self.saved = saved;
            self.reset();
        }
        self.status = status;
        self.mcp_flag = mcp_flag;
    }

    /// The page: the framework's Agents page over the draft. With the suite's `AI-MCP` flag the
    /// MyOrg Launcher's switch decides and the page has none of its own; without it, *Let AI
    /// agents use this window* is MyApp's own consent
    /// ([`crate::agents::AgentPrefs::connect_agents`], off by default, as in a sibling app) above
    /// Allow Agent Control and Control Port, then the agent folders and the closed-app choice
    /// ([`Self::folder_rows`]). A tick an agent's input or a `--control` run sends is
    /// ignored: only the person grants agents consent. Returns whether the draft changed.
    fn show(&mut self, ui: &mut Ui) -> bool {
        use craft::ui::contract::{Bind, FieldLayout, Props as _, Show as _, ShowContainer as _};
        let mut changed = false;
        if !self.mcp_flag {
            let key = Self::connect_key();
            let on = self.edited().connect_agents;
            let mut next = None;
            let label = tl!("Let AI agents use this window");
            craft::ui::form::Field::new(label).id_salt("connect-agents").layout(FieldLayout::After).show(ui, |ui, _| {
                next = craft::ui::choice::Checkbox::new(Bind::given(on)).show(ui).events.landed().cloned();
            });
            let remote = crate::agent_scope::confined() || self.status.launch_flags;
            if let Some(next) = next.filter(|next| *next != on && !remote) {
                self.draft.set(&key, &next);
                changed = true;
            }
            let hint = tl!("Agents reach the open window through myapp-cli mcp, on the Control Port (0: any free port).");
            craft::ui::display::Text::new(hint).shade(craft::ui::display::Shade::Muted).show(ui);
        }
        let page = craft::automation::ui::agents::AgentsPage::new(crate::agents::PAGE, &mut self.draft, &self.status);
        changed |= page.mcp_flag(self.mcp_flag).show(ui).changed;
        if !self.mcp_flag {
            changed |= self.folder_rows(ui);
        }
        changed
    }

    /// The agent folders and the closed-app choice, which the framework's page shows only with the
    /// suite's `AI-MCP` flag: without it MyApp's own consent lets agents into the window, and
    /// they use the same folders. Returns whether the draft changed.
    fn folder_rows(&mut self, ui: &mut Ui) -> bool {
        use craft::control::agents::WhenAppClosed;
        use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
        let env = craft::ui::runtime::env::Env::of(ui);
        let words = env.words::<craft::automation::ui::agents::AgentsWords>();
        let app = env.view().host().map_or("", |host| host.app().name);
        let key = |name: &str| format!("{}.{name}", crate::agents::PAGE);
        let mut changed = false;
        for (name, label) in [("readRoot", &words.read_root), ("writeRoot", &words.write_root)] {
            let folder_key = key(name);
            let request = craft::host::PickRequest::folder("agents");
            let out = craft::ui::patterns::preferences::PathSetting::new(label.clone(), &folder_key, &mut self.draft, request)
                .placeholder(words.none.clone())
                .show(ui);
            changed |= out.changed;
        }
        let closed_key = key("whenAppClosed");
        let current =
            self.draft.get::<String>(&closed_key).and_then(|name| WhenAppClosed::parse(&name)).unwrap_or(self.saved.settings.when_app_closed);
        let choices: Vec<Entry<WhenAppClosed>> = WhenAppClosed::ALL
            .into_iter()
            .map(|choice| {
                let label: Label = match choice {
                    WhenAppClosed::Launch => words.launch.fill(&[("app", app)]).into(),
                    WhenAppClosed::Headless => words.headless.clone(),
                    WhenAppClosed::Error => words.ask.fill(&[("app", app)]).into(),
                };
                Entry::new(choice, label)
            })
            .collect();
        let label: Label = words.when_closed.fill(&[("app", app)]).into();
        let mut picked = None;
        craft::ui::form::Field::new(label.clone()).id_salt("closed").show(ui, |ui, _| {
            picked =
                craft::ui::pickers::Select::new(label.clone(), Bind::given(current), &choices).id_salt("closed").show(ui).events.landed().copied();
        });
        if let Some(picked) = picked.filter(|picked| *picked != current) {
            self.draft.set(&closed_key, &picked.name());
            changed = true;
        }
        changed
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod agents_tests {
    use egui_kittest::kittest::Queryable as _;

    use super::*;

    /// Clicks *Let AI agents use this window* on a fresh page, with an agent's folders in force
    /// (its request or input) or not, and returns whether the draft took the tick.
    fn ticked(by_agent: bool) -> bool {
        let part = AgentsPart::new((crate::agents::AgentPrefs::default(), craft::automation::agents::AgentLinkStatus::default(), false));
        let mut h = egui_kittest::Harness::new_ui_state(
            move |ui, part: &mut AgentsPart| {
                let guard = by_agent.then(crate::agent_scope::deny_all);
                crate::agent_scope::confine(guard.as_ref(), || part.show(ui));
            },
            part,
        );
        MyAppApp::install_runtime(&h.ctx);
        h.run();
        h.get_by_label("Let AI agents use this window").click();
        h.run();
        h.state().edited().connect_agents
    }

    // Only the person ticks the consent: the same click sent by an agent leaves it off.
    #[test]
    fn an_agents_click_does_not_tick_connect_agents() {
        assert!(ticked(false), "the person's click ticks it");
        assert!(!ticked(true), "an agent's click is ignored");
    }
}

/// Colour answers by row key, filled by the picker's `then` and drained in the same window's pass.
type Answers = Arc<Mutex<Vec<(String, Srgba)>>>;

impl PreferencesSession {
    fn new(app: &MyAppApp) -> Self {
        Self {
            state: PreferencesState::default(),
            tab: SettingsTab::General,
            asked: None,
            draft: PrefsDraft::from_app(app),
            host: DialogHost::new(),
            answers: Answers::default(),
            #[cfg(not(target_arch = "wasm32"))]
            agents: app.agents_page_state().map(AgentsPart::new),
        }
    }
}

/// Every setting the window edits, copied from the app when the window opens and applied as it changes.
#[derive(Clone, PartialEq)]
struct PrefsDraft {
    language: String,
    ui_scale: Option<f32>,
    animation: MotionChoice,
    reopen_last_session: bool,
    restore_last_view: bool,
    reload_changed_files: bool,
    update_check_at_start: bool,
    show_secured_notice: bool,
    recent_limit: usize,
    system_title_bar: bool,
    /// Light, dark, or as the system says.
    theme_mode: ModeChoice,
    /// The ids of the light and the dark theme (`crate::themes`).
    light_theme: String,
    dark_theme: String,
    accent: String,
    show_page_edge_shadows: bool,
    /// The person's own interface themes.
    custom_themes: Vec<crate::themes::CustomTheme>,
    /// The theme being made; not a setting.
    new_theme: crate::themes::CustomTheme,
    reading_colors: myapp_render::ReadingColors,
    /// How the default profile sets the text, when it does.
    reading_text: Option<myapp_engine::paper_text::PaperText>,
    // The picker stays editable even when the custom palette currently equals a preset.
    custom_reading_colors: bool,
    reading_profiles: Vec<crate::reading::ReadingProfile>,
    /// The name typed for a new profile; not a setting.
    new_profile_name: String,
    reflow: crate::reflow::ReflowStyle,
    notes: crate::notes::NotesStyle,
    /// The colour of what is chosen in a note; `None` for the theme's.
    note_selection: Option<[u8; 3]>,
    default_mode: Mode,
    view_defaults: ViewDefaults,
    full_screen_fill: bool,
    full_screen_escape_exits: bool,
    show_form_field_reminder: bool,
    highlight_fields: bool,
    always_default_view: bool,
    text_links: bool,
    units: Unit,
    show_page_boxes: bool,
    scroll_speed: ScrollSpeed,
    invert_middle_drag: bool,
    author: String,
    flatten_fill_sign_on_save: bool,
    ask_to_lock_signatures: bool,
    date_format: String,
    date_language: Option<String>,
    javascript: bool,
}

impl PrefsDraft {
    fn from_app(app: &MyAppApp) -> Self {
        Self {
            language: app.language.clone(),
            ui_scale: app.ui_scale,
            animation: app.animation_effects,
            reopen_last_session: app.reopen_last_session,
            restore_last_view: app.restore_last_view,
            reload_changed_files: app.reload_changed_files,
            update_check_at_start: app.update_check_at_start,
            show_secured_notice: app.show_secured_notice,
            recent_limit: app.recent_limit,
            system_title_bar: app.title_bar_choice == TitleBarPref::System,
            theme_mode: app.theme_preference,
            light_theme: app.light_theme.clone(),
            dark_theme: app.dark_theme.clone(),
            accent: app.accent.clone(),
            show_page_edge_shadows: app.show_page_edge_shadows,
            custom_themes: app.custom_themes.clone(),
            new_theme: crate::themes::CustomTheme::starter(false),
            reading_colors: app.reading_colors,
            reading_text: app.reading_text.clone(),
            custom_reading_colors: crate::reading::id_of(&app.reading_profiles, app.reading_colors, app.reading_text.as_ref()).is_none(),
            reading_profiles: app.reading_profiles.clone(),
            new_profile_name: String::new(),
            reflow: app.reflow_style,
            notes: app.notes.style,
            note_selection: app.notes.selection,
            default_mode: app.default_mode,
            view_defaults: app.view_defaults,
            full_screen_fill: app.full_screen_fill,
            full_screen_escape_exits: app.full_screen_escape_exits,
            show_form_field_reminder: app.show_form_field_reminder,
            highlight_fields: app.highlight_fields,
            always_default_view: app.always_default_view,
            text_links: app.text_links,
            units: app.units,
            show_page_boxes: app.show_page_boxes,
            scroll_speed: app.scroll_speed,
            invert_middle_drag: app.invert_middle_drag,
            author: app.comment_prefs.author.clone(),
            flatten_fill_sign_on_save: app.flatten_fill_sign_on_save,
            ask_to_lock_signatures: app.ask_to_lock_signatures,
            date_format: app.session.date_format().to_string(),
            date_language: app.session.date_language().map(str::to_string),
            javascript: app.session.javascript(),
        }
    }

    /// The draft a fresh install starts with: the values `MyAppApp::with_host` starts the app with, and the
    /// engine session's own for the date format, date language and JavaScript.
    // PLAN: the app's starting values are literals in `MyAppApp::with_host`, not a shared item; this list repeats them.
    fn defaults() -> Self {
        let engine = myapp_engine::Session::new();
        let prefs = crate::comments::CommentPrefs::default();
        Self {
            language: i18n::AUTO.to_string(),
            ui_scale: None,
            animation: MotionChoice::System,
            reopen_last_session: false,
            restore_last_view: true,
            reload_changed_files: true,
            update_check_at_start: true,
            show_secured_notice: true,
            recent_limit: crate::RECENT_FILES_DEFAULT,
            system_title_bar: false,
            theme_mode: ModeChoice::Dark,
            light_theme: crate::themes::DEFAULT_LIGHT.to_string(),
            dark_theme: crate::themes::DEFAULT_DARK.to_string(),
            accent: crate::themes::OWN_ACCENT.to_string(),
            show_page_edge_shadows: true,
            custom_themes: Vec::new(),
            new_theme: crate::themes::CustomTheme::starter(false),
            reading_colors: Default::default(),
            reading_text: None,
            custom_reading_colors: false,
            reading_profiles: Vec::new(),
            new_profile_name: String::new(),
            reflow: crate::reflow::ReflowStyle::default(),
            notes: crate::notes::NotesStyle::default(),
            note_selection: None,
            default_mode: Mode::AllTools,
            view_defaults: ViewDefaults::default(),
            full_screen_fill: true,
            full_screen_escape_exits: true,
            show_form_field_reminder: true,
            highlight_fields: true,
            always_default_view: false,
            text_links: true,
            units: Unit::default(),
            show_page_boxes: false,
            scroll_speed: ScrollSpeed::default(),
            invert_middle_drag: false,
            author: prefs.author,
            flatten_fill_sign_on_save: false,
            ask_to_lock_signatures: true,
            date_format: engine.date_format().to_string(),
            date_language: engine.date_language().map(str::to_string),
            javascript: engine.javascript(),
        }
    }
}

impl MyAppApp {
    /// Opens Preferences, or leaves the open window as it is.
    pub fn open_preferences(&mut self) {
        if self.preferences.is_none() {
            self.preferences = Some(PreferencesSession::new(self));
        }
    }

    /// Opens Preferences, or leaves the open window as it is, showing the page `page` (the id its `PageSpec` has).
    pub(crate) fn open_preferences_at(&mut self, page: &str) {
        self.open_preferences();
        if let Some(session) = self.preferences.as_mut() {
            session.tab = SettingsTab::holding(page);
            session.state.selected = page.to_string();
        }
    }

    /// Reflect an external format update without replacing the draft's language.
    pub(crate) fn sync_open_date_format(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.date_format = self.session.date_format().to_owned();
        }
    }

    /// Reflect an external language update without replacing a partially typed pattern.
    pub(crate) fn sync_open_date_language(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.date_language = self.session.date_language().map(str::to_owned);
        }
    }

    /// Keep a control-channel page-box change in an open Preferences draft.
    pub(crate) fn sync_open_show_page_boxes(&mut self) {
        if let Some(prefs) = self.preferences.as_mut() {
            prefs.draft.show_page_boxes = self.show_page_boxes;
        }
    }

    /// Shows the Preferences window for this pass while it is open, and closes it when answered.
    pub(crate) fn show_preferences(&mut self, ui: &mut Ui) {
        let Some(mut session) = self.preferences.take() else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(agents) = session.agents.as_mut() {
            agents.refresh(self);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let PreferencesSession { state, tab, asked, draft, host, answers, agents } = &mut session;
        #[cfg(target_arch = "wasm32")]
        let PreferencesSession { state, tab, asked, draft, host, answers } = &mut session;
        let ctx = ui.ctx().clone();
        let output = {
            #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
            let mut prefs = Prefs::new(self, draft, host, answers, &ctx);
            #[cfg(not(target_arch = "wasm32"))]
            {
                prefs.agents = agents.as_mut();
            }
            prefs.tab = *tab;
            prefs.searching = !state.search.trim().is_empty();
            let output = settings_window(ui, state, tab, &mut prefs);
            *asked = prefs.asked.take();
            output
        };
        if let Some(request) = output.pick_color {
            let answers = Arc::clone(answers);
            let key = request.key.clone();
            self.open_colour_picker(PickerHost::Window(host), request, move |_, _, colour| {
                if let Ok(mut queue) = answers.lock() {
                    queue.push((key, colour));
                }
            });
        }
        if let Some(command) = session.asked.take() {
            // About MyApp and Check for updates open their own windows, which the settings window would hold off.
            self.execute(&ctx, command);
        } else if !output.closed {
            self.preferences = Some(session);
        }
    }
}

/// The size the settings window opens at until the user resizes it: room for the list of sections and one column of cards.
const WINDOW_SIZE: egui::Vec2 = egui::vec2(1000.0, 740.0);
/// The least size the settings window may be resized to.
const WINDOW_MIN_SIZE: egui::Vec2 = egui::vec2(480.0, 360.0);

/// The sections of the settings window, top to bottom. Each bears the name of what it sets, as the rest of the app calls it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SettingsTab {
    General,
    Appearance,
    Layout,
    Paper,
    Notes,
    Marks,
    Documents,
    Library,
    FillSign,
    Shortcuts,
    Advanced,
    About,
}

impl SettingsTab {
    const ALL: [SettingsTab; 12] = [
        Self::General,
        Self::Appearance,
        Self::Layout,
        Self::Paper,
        Self::Notes,
        Self::Marks,
        Self::Documents,
        Self::Library,
        Self::FillSign,
        Self::Shortcuts,
        Self::Advanced,
        Self::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::General => tl!("General"),
            Self::Appearance => tl_ctx!("theme", "Appearance"),
            Self::Layout => tl!("Columns and toolbar"),
            Self::Paper => tl!("Paper"),
            Self::Notes => tl!("Notes"),
            Self::Marks => tl!("Highlights and drawings"),
            Self::Documents => tl!("Documents"),
            Self::Library => tl!("Library"),
            Self::FillSign => tl!("Fill & Sign"),
            Self::Shortcuts => tl!("Shortcuts"),
            Self::Advanced => tl!("Advanced"),
            Self::About => tl!("About"),
        }
    }

    fn icon(self) -> IconId {
        IconId::new(match self {
            Self::General => "settings-2",
            Self::Appearance => "layout-template",
            Self::Layout => "columns-3",
            Self::Paper => "palette",
            Self::Notes => "notebook-pen",
            Self::Marks => "highlighter",
            Self::Documents => "file-text",
            Self::Library => "library",
            Self::FillSign => "signature",
            Self::Shortcuts => "square-terminal",
            Self::Advanced => "wrench",
            Self::About => "circle-help",
        })
    }

    /// The section that shows page `page` (the id its `PageSpec` has); General for a page no section names.
    pub(crate) fn holding(page: &str) -> Self {
        match page {
            "appearance" | TEXT_PAGE | THEME_MAKER_PAGE | CUSTOM_THEMES_PAGE => Self::Appearance,
            COLUMNS_PAGE | TOOLBAR_PAGE | BARS_PAGE => Self::Layout,
            READING_PAGE | PROFILES_PAGE | REFLOW_PAGE => Self::Paper,
            NOTES_PAGE => Self::Notes,
            "comment" | MARKS_PAGE => Self::Marks,
            "documents" => Self::Documents,
            LIBRARY_PAGE => Self::Library,
            "fill" => Self::FillSign,
            "javascript" => Self::Advanced,
            ABOUT_PAGE => Self::About,
            crate::dialogs::shortcuts::PAGE => Self::Shortcuts,
            #[cfg(not(target_arch = "wasm32"))]
            crate::agents::PAGE => Self::Advanced,
            _ => Self::General,
        }
    }
}

/// The id of the Library section's page.
pub(crate) const LIBRARY_PAGE: &str = "library";
/// The id of the notes page.
pub(crate) const NOTES_PAGE: &str = "notes";
/// The id of the About section's page.
const ABOUT_PAGE: &str = "about";
/// The page for the interface's size and text.
const TEXT_PAGE: &str = "interface_text";
/// The pages of Columns and toolbar: the bars that show, the columns' buttons, and the toolbar's tools.
const BARS_PAGE: &str = "bars";
const COLUMNS_PAGE: &str = "columns";
const TOOLBAR_PAGE: &str = "toolbar";
/// The highlight colours and the look of new marks.
const MARKS_PAGE: &str = "marks";
/// The colour keys of the highlight colours, by number, and of the tools' colours, by command.
const MARK: &str = "marks.colour.";
const LOOK: &str = "marks.look.";
/// The Appearance section's pages for the person's own themes: making one, and the saved ones.
const THEME_MAKER_PAGE: &str = "theme_maker";
const CUSTOM_THEMES_PAGE: &str = "custom_themes";
/// The Paper section's pages: the theme documents open in, the person's own themes and the reflowed text.
const READING_PAGE: &str = "reading";
const PROFILES_PAGE: &str = "reading_profiles";
const REFLOW_PAGE: &str = "reflow";

/// What one pass of the settings window did.
struct WindowOutput {
    closed: bool,
    pick_color: Option<craft::ui::runtime::requests::ColorRequest>,
}

/// The colour quotes start from once they don't follow the theme.
const QUOTE: [u8; 3] = [0x6f, 0x9f, 0xc8];

/// The colour of what is chosen in a note once it doesn't follow the theme.
const CHOSEN: [u8; 3] = [0xc8, 0xa0, 0x70];

/// The settings window for one pass: the list of sections, beside it the search and the cards of the section's pages (of
/// every page while the search has text), with OK under them. Each change applies as it is made; Escape and OK close the
/// window with the changes kept, and Escape keeps the typing in the focused field.
fn settings_window(ui: &mut Ui, state: &mut PreferencesState, tab: &mut SettingsTab, prefs: &mut Prefs<'_>) -> WindowOutput {
    let env = Env::of(ui);
    let words = env.words::<PreferencesWords>();
    let common = env.words::<CommonWords>();
    let nested = prefs.nested_open();
    let can_ok = prefs.can_ok() && !nested;
    let mut ok = FooterButton::new(common.ok.clone(), DialogRole::Accept).enabled(can_ok);
    if !can_ok {
        ok = ok.disabled_reason(words.cannot_ok.clone());
    }
    let error = state.error.clone();
    let mut open = true;
    let mut pick_color = None;
    let body = RefCell::new((state, tab, prefs));
    let shown = Dialog::new(words.title.clone())
        .collection_body()
        .resizable(true)
        .overlay(|overlay| overlay.size(WINDOW_SIZE).min_size(WINDOW_MIN_SIZE))
        .close_on_enter(can_ok)
        .escape_keeps_typing(true)
        .viewport()
        .remember(SaveKey::new("myapp.preferences"))
        .footer(|ui, _| {
            if let Some(message) = error.clone() {
                Notice::new(Tone::Bad, Label::from(message)).layout(NoticeLayout::Inline).show(ui);
            }
        })
        .opened(Bind::bound(&mut open))
        .buttons(vec![ok])
        .show(ui, |ui, _| {
            let mut guard = body.borrow_mut();
            let (state, tab, prefs) = &mut *guard;
            // The settings hold still while a colour picker is open over them; the picker itself is drawn after them,
            // outside that, so it takes the pointer (it was drawn inside the disabled settings and ignored every drag).
            ui.add_enabled_ui(!nested, |ui| {
                ui.horizontal_top(|ui| {
                    let before = **tab;
                    sections(ui, tab);
                    ui.vertical(|ui| {
                        if **tab != before {
                            // A tab picked while searching shows its own pages.
                            state.search.clear();
                            state.selected.clear();
                            state.scrolled_to.clear();
                        }
                        prefs.tab = **tab;
                        prefs.searching = !state.search.trim().is_empty();
                        let shown = PreferencesPage::new(Bind::bound(&mut **state)).layout(PreferencesLayout::Cards).show(ui, &mut **prefs);
                        pick_color = prefs.pick.take().or(shown.pick_color);
                    });
                });
            });
            prefs.nested(ui);
            // A refused change is tried again once the draft changes, so one refusal does not stop the settings after
            // it from applying; a change that applies clears the notice.
            let refused_id = egui::Id::unique("myapp.preferences.refused");
            let refused = ui.data(|data| data.get_temp::<PrefsDraft>(refused_id));
            if prefs.differs() && refused.as_ref() != Some(&*prefs.draft) {
                match prefs.apply() {
                    Ok(()) => {
                        state.error = None;
                        ui.data_mut(|data| data.remove::<PrefsDraft>(refused_id));
                    }
                    Err(message) => {
                        state.error = Some(message);
                        let draft = prefs.draft.clone();
                        ui.data_mut(|data| data.insert_temp(refused_id, draft));
                    }
                }
            }
        });
    let DialogOutput { closed, .. } = shown.output;
    WindowOutput { closed: closed.is_some() && !nested, pick_color }
}

/// The width of the list of sections, and its width in a narrow window, where only the icons show.
const SECTIONS: f32 = 196.0;
const SECTIONS_NARROW: f32 = 40.0;

/// The list of the sections down the window's side, the one shown marked. The arrows step through it.
fn sections(ui: &mut Ui, tab: &mut SettingsTab) {
    let narrow = ui.available_width() < 700.0;
    let width = if narrow { SECTIONS_NARROW } else { SECTIONS };
    let height = ui.available_height();
    let tokens = &Env::of(ui).tokens;
    let accent = {
        let [r, g, b, a] = tokens.color.accent.solid.0;
        egui::Color32::from_rgba_unmultiplied(r, g, b, a)
    };
    ui.allocate_ui_with_layout(egui::vec2(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(egui::accesskit::Role::RadioGroup);
            node.set_label(tl!("Settings sections"));
        });
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical().id_salt("settings-sections").show(ui, |ui| {
            let mut step = None;
            for (at, section) in SettingsTab::ALL.into_iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(width - 8.0, 32.0), egui::Sense::click());
                let chosen = *tab == section;
                let label = section.label();
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), chosen, label));
                let visuals = ui.visuals();
                if chosen || response.hovered() {
                    let ground = if chosen { visuals.widgets.active.weak_bg_fill } else { visuals.widgets.hovered.weak_bg_fill };
                    ui.painter().rect_filled(rect, 6.0, ground);
                }
                if chosen {
                    let mark = egui::Rect::from_min_size(rect.left_top() + egui::vec2(0.0, 8.0), egui::vec2(3.0, rect.height() - 16.0));
                    ui.painter().rect_filled(mark, 1.5, accent);
                }
                if response.has_focus() {
                    ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.5, accent), egui::StrokeKind::Inside);
                    let (up, down) = ui.input_mut(|i| {
                        let none = egui::Modifiers::NONE;
                        (i.consume_key(none, egui::Key::ArrowUp), i.consume_key(none, egui::Key::ArrowDown))
                    });
                    if up || down {
                        step = Some(if up { at.saturating_sub(1) } else { at + 1 });
                    }
                }
                let icon = egui::Rect::from_center_size(egui::pos2(rect.left() + 18.0, rect.center().y), egui::Vec2::splat(18.0));
                let mut spot = ui.new_child(
                    egui::UiBuilder::new().id_salt(at).max_rect(icon).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)),
                );
                Icon::new(IconSpec::svg(section.icon())).show(&mut spot);
                if narrow {
                    _ = response.clone().on_hover_text(label);
                } else {
                    let ink = if chosen { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let galley = ui.painter().layout(label.to_owned(), font, ink, rect.width() - 44.0);
                    ui.painter().galley(egui::pos2(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0), galley, ink);
                }
                if response.clicked() {
                    *tab = section;
                    response.request_focus();
                }
                if step.is_some_and(|to| to == at) {
                    *tab = section;
                    response.request_focus();
                    step = None;
                }
            }
            // A step up lands on a row already drawn this pass.
            if let Some(section) = step.and_then(|to| SettingsTab::ALL.get(to)) {
                *tab = *section;
            }
        });
    });
}

/// Strings the pages borrow, built once per pass from the app and the draft.
struct Texts {
    auto_scale: String,
    scale_ids: Vec<(String, String)>,
    date_samples: Vec<String>,
    date_follow: String,
    today: Result<String, String>,
    unwritable: String,
    date_help: String,
    date_custom_id: &'static str,
    /// The reading profiles' ids and labels, built-in ones first.
    profile_ids: Vec<(String, String)>,
    /// The light and the dark themes' ids and names, MyApp's first, then the person's own.
    light_themes: Vec<(String, String)>,
    dark_themes: Vec<(String, String)>,
    /// The reflow view's line spacings and column widths: id and label.
    spacing_ids: Vec<(String, String)>,
    width_ids: Vec<(String, String)>,
}

impl Texts {
    fn new(app: &MyAppApp, draft: &PrefsDraft, ctx: &egui::Context) -> Self {
        use myapp_engine::dates::DATE_FORMATS;
        let native_pixels = ctx.native_pixels_per_point().unwrap_or(1.0);
        let system_text_scale = craft::ui::runtime::env::system_text_scale(ctx).unwrap_or(1.0);
        let auto_percent = ui_scale::percent(ui_scale::drawn(None, system_text_scale, native_pixels));
        let sample = |f: &str| format!("{}   {f}", app.date_text(Some(f)).unwrap_or_default());
        let interface = i18n::current().picker_name(|text| picker_text_is_drawable(ctx, text));
        let bad = app.date_text(None).map(|today| myapp_engine::dates::unwritable(&today)).unwrap_or_default();
        let unwritable = if bad.is_empty() {
            String::new()
        } else {
            i18n::fmt(
                tl!(
                    "{chars} can't be written into the PDF yet: Fill & Sign text is Western European only. Pick a numeric format such as dd.mm.yyyy."
                ),
                &[("chars", &bad)],
            )
        };
        Self {
            auto_scale: i18n::fmt(tl!("Auto ({percent}%)"), &[("percent", &auto_percent.to_string())]),
            scale_ids: ui_scale::PRESETS.iter().map(|p| (p.to_string(), format!("{p}%"))).collect(),
            date_samples: DATE_FORMATS.iter().map(|f| sample(f)).collect(),
            date_follow: i18n::fmt(tl!("Same as interface ({language})"), &[("language", interface)]),
            today: app.date_text(Some(&draft.date_format)),
            unwritable,
            date_help: i18n::fmt(
                tl!(
                    "yyyy or yy year · m or mm month · mmm or mmmm month name · d or dd day · ddd or dddd weekday. H, h, M, s and t are time letters and can't be used on their own: put {escape} before a letter to show it as is."
                ),
                &[("escape", "\\")],
            ),
            date_custom_id: "custom",
            profile_ids: crate::reading::all(&draft.reading_profiles).into_iter().map(|(id, label, _)| (id, label)).collect(),
            light_themes: crate::themes::entries(false, &draft.custom_themes),
            dark_themes: crate::themes::entries(true, &draft.custom_themes),
            spacing_ids: crate::reflow::SPACINGS.iter().map(|(v, label)| (v.to_string(), (*label).to_string())).collect(),
            width_ids: crate::reflow::widths().iter().map(|(v, label)| (v.to_string(), (*label).to_string())).collect(),
        }
    }
}

/// The id a choice row reports for the "no value" option of the date language and the interface size.
const AUTO_ID: &str = "auto";
/// The date language option that follows the interface language.
const FOLLOW_ID: &str = "";

/// The app's side of the window: maps rows to the draft and the draft to the app.
struct Prefs<'a> {
    app: &'a mut MyAppApp,
    draft: &'a mut PrefsDraft,
    host: &'a mut DialogHost,
    answers: &'a Answers,
    ctx: &'a egui::Context,
    texts: Texts,
    /// The tab whose pages show while the search is empty.
    tab: SettingsTab,
    /// The search has text: every tab's pages are listed, each with the settings that match.
    searching: bool,
    /// A command a button of a page asked for.
    asked: Option<&'static str>,
    /// A colour a page asks the picker for.
    pick: Option<ColorRequest>,
    /// The AI Integrations page, when the window lets agents in.
    #[cfg(not(target_arch = "wasm32"))]
    agents: Option<&'a mut AgentsPart>,
}

impl<'a> Prefs<'a> {
    fn new(app: &'a mut MyAppApp, draft: &'a mut PrefsDraft, host: &'a mut DialogHost, answers: &'a Answers, ctx: &'a egui::Context) -> Self {
        let texts = Texts::new(app, draft, ctx);
        Self {
            app,
            draft,
            host,
            answers,
            ctx,
            texts,
            tab: SettingsTab::General,
            searching: false,
            asked: None,
            pick: None,
            #[cfg(not(target_arch = "wasm32"))]
            agents: None,
        }
    }
}

type Table<'a, T> = Vec<(T, &'static str, &'a str)>;

/// A choice row over `table` (value, id, label) with `current` chosen.
fn choice_row<'a, T: Copy + PartialEq>(key: &'a str, label: &'a str, current: T, table: &Table<'a, T>) -> RowSpec<'a> {
    let value = table.iter().find(|(v, ..)| *v == current).map_or("", |(_, id, _)| *id);
    RowSpec::new(key, label, RowKind::choice(value, table.iter().map(|(_, id, l)| Entry::new(*id, l.to_string())).collect()))
}

/// The value a choice row's `id` stands for.
fn lookup<T: Copy>(table: &Table<'_, T>, id: &str) -> Option<T> {
    table.iter().find(|(_, i, _)| *i == id).map(|(v, ..)| *v)
}

fn animation_table<'a>() -> Table<'a, MotionChoice> {
    vec![
        (MotionChoice::System, "system", tl_ctx!("animation effects", "Use system setting")),
        (MotionChoice::Full, "on", tl_ctx!("animation effects", "On")),
        (MotionChoice::Off, "off", tl_ctx!("animation effects", "Off")),
    ]
}

/// Settings ▸ Appearance ▸ Appearance mode.
fn theme_mode_table<'a>() -> Table<'a, ModeChoice> {
    vec![
        (ModeChoice::System, "system", tl_ctx!("appearance mode", "Use system setting")),
        (ModeChoice::Light, "light", tl_ctx!("appearance mode", "Light")),
        (ModeChoice::Dark, "dark", tl_ctx!("appearance mode", "Dark")),
    ]
}

/// The themes of one kind, for a choice row.
/// The accents the neutral themes wear, for their choice row.
fn mode_table<'a>() -> Table<'a, Mode> {
    vec![
        (Mode::AllTools, "all", tl!("All tools")),
        (Mode::Read, "read", tl!("Read")),
        (Mode::Edit, "edit", tl!("Edit")),
        (Mode::Convert, "convert", tl!("Convert")),
        (Mode::Sign, "sign", tl!("E-Sign")),
    ]
}

fn layout_table<'a>() -> Table<'a, PageDisplay> {
    vec![(PageDisplay::Single, "single", tl!("Single page")), (PageDisplay::TwoUp, "two-up", tl!("Two-page view"))]
}

fn fit_table<'a>() -> Table<'a, Fit> {
    vec![(Fit::Width, "width", tl!("Fit to width")), (Fit::Page, "page", tl!("Zoom to page level")), (Fit::None, "custom", tl!("Custom"))]
}

fn unit_table<'a>() -> Table<'a, Unit> {
    vec![
        (Unit::Inches, "in", Unit::Inches.label()),
        (Unit::Millimetres, "mm", Unit::Millimetres.label()),
        (Unit::Centimetres, "cm", Unit::Centimetres.label()),
        (Unit::Points, "pt", Unit::Points.label()),
    ]
}

fn speed_table<'a>() -> Table<'a, ScrollSpeed> {
    vec![
        (ScrollSpeed::Slow, "slow", tl_ctx!("scroll speed", ScrollSpeed::Slow.label())),
        (ScrollSpeed::Normal, "normal", tl_ctx!("scroll speed", ScrollSpeed::Normal.label())),
        (ScrollSpeed::Fast, "fast", tl_ctx!("scroll speed", ScrollSpeed::Fast.label())),
    ]
}

fn rgb(c: [u8; 3]) -> Rgba {
    Rgba([c[0], c[1], c[2], 255])
}

/// Whether the interface can draw a language picker's native name in both the body and semibold faces.
fn picker_text_is_drawable(ctx: &egui::Context, text: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (ctx, text);
        true
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        ctx.fonts_mut(|fonts| {
            fonts.has_glyphs(&egui::FontId::proportional(13.0), text)
                && fonts.has_glyphs(&egui::FontId::new(13.0, egui::FontFamily::Name("semibold".into())), text)
        })
    }
}

/// The name a date-language option shows: the language's own name when the fonts can draw it, else English.
fn date_language_picker_name(ctx: &egui::Context, l: &myapp_engine::dates::DateLanguage) -> &'static str {
    if picker_text_is_drawable(ctx, l.name) { l.name } else { i18n::english_name_for_code(l.code) }
}

impl PreferencesModel for Prefs<'_> {
    fn pages(&self) -> Vec<PageSpec<'_>> {
        let mut pages = vec![self.general_page(), self.appearance_page()];
        pages.push(PageSpec::custom(TEXT_PAGE, tl!("Size and text")).keywords("interface size scale zoom typeface font text spacing larger smaller"));
        pages.push(self.theme_maker_page());
        pages.push(PageSpec::custom(CUSTOM_THEMES_PAGE, tl!("Your themes")).keywords("custom themes colours colors delete"));
        pages.push(self.bars_page());
        pages.push(PageSpec::custom(TOOLBAR_PAGE, tl!("Edit toolbar")).keywords("toolbar tools buttons order hide add remove rail icons"));
        pages.push(PageSpec::custom(COLUMNS_PAGE, tl!("Columns")).keywords("columns bars rail buttons left right top order hide width side panels"));
        pages.push(self.reading_page().keywords("paper theme reading profile colours colors sepia night template preview"));
        pages.push(PageSpec::custom(PROFILES_PAGE, tl!("Your Paper themes")).keywords("reading profiles colours colors save delete"));
        pages.push(self.reflow_page());
        pages.push(self.notes_page().keywords("notes annotations markdown editor font size citations quotes margins title split"));
        pages.push(
            PageSpec::custom(MARKS_PAGE, tl!("Highlights and shapes"))
                .keywords("highlight highlighter colours colors marker underline opacity thickness pen"),
        );
        pages.push(self.comment_page());
        pages.push(self.documents_page());
        pages.push(self.library_options());
        pages.push(self.fill_sign_page());
        pages.push(self.javascript_page());
        #[cfg(not(target_arch = "wasm32"))]
        if self.agents.is_some() {
            let keywords = "agents AI MCP MyOrg Launcher control port folders";
            pages.push(PageSpec::custom(crate::agents::PAGE, tl!(crate::agents::PAGE_TITLE)).keywords(keywords));
        }
        pages.push(PageSpec::custom(ABOUT_PAGE, tl!("About")).keywords("about version updates credits licences"));
        pages.push(PageSpec::custom(crate::dialogs::shortcuts::PAGE, tl!("Shortcuts")).keywords("keyboard shortcuts keys"));
        // The section's own pages, or every page while the search looks through them all.
        pages.retain(|page| self.searching || SettingsTab::holding(page.id) == self.tab);
        pages
    }

    fn set(&mut self, key: &str, value: PrefValue) {
        let d = &mut *self.draft;
        match (key, value) {
            ("general.language", PrefValue::Choice(id)) => {
                d.language = id;
                // Previews the language; `cancel` installs the saved one again.
                i18n::set_current(Lang::from_pref(&d.language));
            }
            ("general.scale", PrefValue::Choice(id)) => d.ui_scale = id.parse::<u16>().ok().map(|p| f32::from(p) / 100.0),
            ("general.animation", PrefValue::Choice(id)) => d.animation = lookup(&animation_table(), &id).unwrap_or(d.animation),
            ("general.reopen", PrefValue::Bool(v)) => d.reopen_last_session = v,
            ("general.restore_view", PrefValue::Bool(v)) => d.restore_last_view = v,
            ("general.reload", PrefValue::Bool(v)) => d.reload_changed_files = v,
            ("general.updates", PrefValue::Bool(v)) => d.update_check_at_start = v,
            ("general.secured_notice", PrefValue::Bool(v)) => d.show_secured_notice = v,
            ("general.recent", PrefValue::Int(v)) => d.recent_limit = usize::try_from(v).unwrap_or(0).min(crate::RECENT_FILES_MAX),
            ("general.title_bar", PrefValue::Bool(v)) => d.system_title_bar = v,
            ("appearance.mode", PrefValue::Choice(id)) => d.theme_mode = lookup(&theme_mode_table(), &id).unwrap_or(d.theme_mode),
            ("theme.kind", PrefValue::Choice(id)) => {
                let dark = id == "dark";
                if dark != d.new_theme.dark {
                    let name = std::mem::take(&mut d.new_theme.name);
                    d.new_theme = crate::themes::CustomTheme { name, ..crate::themes::CustomTheme::starter(dark) };
                }
            }
            ("theme.background", PrefValue::Color(c)) => d.new_theme.background = [c.0[0], c.0[1], c.0[2]],
            ("theme.text", PrefValue::Color(c)) => d.new_theme.text = [c.0[0], c.0[1], c.0[2]],
            ("theme.accent", PrefValue::Color(c)) => d.new_theme.accent = [c.0[0], c.0[1], c.0[2]],
            ("appearance.edge_shadows", PrefValue::Bool(v)) => d.show_page_edge_shadows = v,
            ("view.form_reminder", PrefValue::Bool(v)) => d.show_form_field_reminder = v,
            ("appearance.highlight_fields", PrefValue::Bool(v)) => d.highlight_fields = v,
            ("appearance.reading.mode", PrefValue::Choice(id)) => {
                if id == "custom" {
                    d.custom_reading_colors = true;
                    d.reading_text = None;
                    if d.reading_colors.params.is_none() {
                        d.reading_colors = myapp_render::ReadingColors::BLACK_ON_WHITE;
                    }
                } else if let Some((colors, text)) = crate::reading::look_of(&d.reading_profiles, &id) {
                    d.custom_reading_colors = false;
                    d.reading_colors = colors;
                    d.reading_text = text;
                }
            }
            ("appearance.reading.text", PrefValue::Color(c)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.text = [c.0[0], c.0[1], c.0[2]];
                }
            }
            ("appearance.reading.background", PrefValue::Color(c)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.background = [c.0[0], c.0[1], c.0[2]];
                }
            }
            ("appearance.reading.only_black", PrefValue::Bool(v)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.only_black = v;
                }
            }
            ("appearance.reading.line_art", PrefValue::Bool(v)) => {
                if let Some(p) = d.reading_colors.params.as_mut() {
                    p.line_art = v;
                }
            }
            ("reflow.font", PrefValue::Choice(id)) => d.reflow.font = crate::reflow::ReflowFont::parse(&id).unwrap_or(d.reflow.font),
            ("reflow.size", PrefValue::Int(v)) => d.reflow.size = u8::try_from(v).unwrap_or(d.reflow.size),
            ("reflow.spacing", PrefValue::Choice(id)) => d.reflow.spacing = id.parse().unwrap_or(d.reflow.spacing),
            ("reflow.width", PrefValue::Choice(id)) => d.reflow.width = id.parse().unwrap_or(d.reflow.width),
            ("notes.size", PrefValue::Int(v)) => d.notes.size = v as f32,
            ("notes.spacing", PrefValue::Float(v)) => d.notes.spacing = v as f32,
            ("notes.width", PrefValue::Int(v)) => d.notes.width = v as f32,
            ("notes.mono", PrefValue::Bool(on)) => d.notes.mono = on,
            ("notes.quote_own", PrefValue::Bool(own)) => d.notes.quote = (!own).then_some(QUOTE),
            ("notes.quote", PrefValue::Color(c)) => d.notes.quote = Some([c.0[0], c.0[1], c.0[2]]),
            ("appearance.note_selection_own", PrefValue::Bool(own)) => d.note_selection = (!own).then_some(CHOSEN),
            ("appearance.note_selection", PrefValue::Color(c)) => d.note_selection = Some([c.0[0], c.0[1], c.0[2]]),
            ("view.mode", PrefValue::Choice(id)) => d.default_mode = lookup(&mode_table(), &id).unwrap_or(d.default_mode),
            ("view.layout", PrefValue::Choice(id)) => d.view_defaults.display = lookup(&layout_table(), &id).unwrap_or(d.view_defaults.display),
            ("view.continuous", PrefValue::Bool(v)) => d.view_defaults.continuous = v,
            ("view.gaps", PrefValue::Bool(v)) => d.view_defaults.page_gaps = v,
            ("view.full_screen_fill", PrefValue::Bool(v)) => d.full_screen_fill = v,
            ("view.full_screen_escape", PrefValue::Bool(v)) => d.full_screen_escape_exits = v,
            ("view.fit", PrefValue::Choice(id)) => d.view_defaults.fit = lookup(&fit_table(), &id).unwrap_or(d.view_defaults.fit),
            ("view.zoom", PrefValue::Int(v)) => {
                d.view_defaults.fit = Fit::None;
                d.view_defaults.zoom = v.clamp(8, 6400) as f64 / 100.0;
            }
            ("view.always", PrefValue::Bool(v)) => d.always_default_view = v,
            ("view.text_links", PrefValue::Bool(v)) => d.text_links = v,
            ("view.show_page_boxes", PrefValue::Bool(on)) => d.show_page_boxes = on,
            ("view.units", PrefValue::Choice(id)) => d.units = lookup(&unit_table(), &id).unwrap_or(d.units),
            ("view.scroll_speed", PrefValue::Choice(id)) => d.scroll_speed = lookup(&speed_table(), &id).unwrap_or(d.scroll_speed),
            ("view.invert_middle", PrefValue::Bool(v)) => d.invert_middle_drag = v,
            ("comment.author", PrefValue::Text(v)) => d.author = v.chars().take(crate::MAX_AUTHOR_CHARS).collect(),
            ("fill.flatten", PrefValue::Bool(v)) => d.flatten_fill_sign_on_save = v,
            ("fill.ask_lock", PrefValue::Bool(v)) => d.ask_to_lock_signatures = v,
            ("fill.date_preset", PrefValue::Choice(id)) => {
                if id != self.texts.date_custom_id {
                    d.date_format = id;
                }
            }
            ("fill.date_language", PrefValue::Choice(id)) => d.date_language = (id != FOLLOW_ID).then_some(id),
            ("javascript.enable", PrefValue::Bool(v)) => d.javascript = v,
            ("notes.margin", PrefValue::Int(v)) => d.notes.margin = v as f32 / 100.0,
            ("notes.cite", PrefValue::Choice(id)) => d.notes.cite = crate::notes::cite_look::CiteLook::parse(&id).unwrap_or(d.notes.cite),
            ("notes.cite_ink", PrefValue::Choice(id)) => d.notes.cite_ink = crate::notes::cite_look::CiteInk::parse(&id).unwrap_or(d.notes.cite_ink),
            // These live in the app itself, which the controls outside the window change too.
            ("notes.share", PrefValue::Int(v)) => self.app.columns.share_notes(v as f32 / 100.0),
            ("notes.reading", PrefValue::Bool(v)) => self.app.notes.reading = v,
            ("comment.pinned", PrefValue::Bool(v)) => self.app.comment_prefs.pinned = v,
            ("bars.page", PrefValue::Bool(v)) => crate::side_panels::set_panel_visible(self.app, PanelId::Navigation, v),
            ("bars.rail", PrefValue::Bool(v)) => crate::side_panels::set_panel_visible(self.app, PanelId::Toolbar, v),
            ("library.sort", PrefValue::Choice(id)) => self.app.library.sort = crate::library::Sort::parse(&id).unwrap_or(self.app.library.sort),
            ("library.covers", PrefValue::Int(v)) => {
                self.app.library.zoom = (v as f64 / 100.0).clamp(crate::library::MIN_ZOOM, crate::library::MAX_ZOOM)
            }
            ("library.side", PrefValue::Bool(v)) => self.app.library.side_hidden = !v,
            (key, PrefValue::Color(c)) if key.starts_with(MARK) => {
                if let Ok(at) = key.trim_start_matches(MARK).parse() {
                    self.set_mark(at, [c.0[0], c.0[1], c.0[2]]);
                }
            }
            (key, PrefValue::Color(c)) if key.starts_with(LOOK) => {
                if let Some(tool) = crate::comments::CommentTool::from_command(key.trim_start_matches(LOOK)) {
                    self.app.comment_prefs.set_color(tool, crate::comments::mark_rgb([c.0[0], c.0[1], c.0[2]]));
                }
            }
            _ => {}
        }
    }

    fn custom_row(&mut self, ui: &mut Ui, key: &str) -> bool {
        match key {
            "theme.save" => return self.theme_save_row(ui),
            "appearance.gallery" => return self.gallery(ui),
            "appearance.accent" => return self.accents(ui),
            "notes.look" => return self.note_look(ui),
            "notes.folder" => return self.note_folder(ui),
            "paper.themes" => return self.paper_themes(ui),
            "library.folder" => {
                self.library_page(ui);
                return false;
            }
            "fill.signature" => {
                self.signatures(ui);
                return false;
            }
            _ => {}
        }
        if key != "fill.date_pattern" {
            return false;
        }
        let before = self.draft.date_format.clone();
        let mut text = self.draft.date_format.clone();
        TextField::new(tl!("Pattern"), Bind::bound(&mut text)).limit(myapp_engine::dates::MAX_DATE_FORMAT_CHARS).show(ui);
        self.draft.date_format = text;
        match &self.texts.today {
            Ok(today) => {
                let line = i18n::fmt(tl!("Today: {date}"), &[("date", today)]);
                Notice::new(Tone::Info, Label::from(line)).layout(NoticeLayout::Inline).show(ui);
            }
            Err(e) => {
                Notice::new(Tone::Bad, Label::from(e.clone())).layout(NoticeLayout::Inline).show(ui);
            }
        }
        if !self.texts.unwritable.is_empty() {
            Notice::new(Tone::Warn, Label::from(self.texts.unwritable.clone())).layout(NoticeLayout::Inline).show(ui);
        }
        self.draft.date_format != before
    }

    fn custom_page(&mut self, ui: &mut Ui, page: &str) -> bool {
        if page == ABOUT_PAGE {
            self.about_page(ui);
            return false;
        }
        if page == TOOLBAR_PAGE {
            self.app.toolbar_page(ui);
            return false;
        }
        if page == MARKS_PAGE {
            self.mark_colours(ui);
            ui.add_space(10.0);
            self.mark_looks(ui);
            return false;
        }
        if page == TEXT_PAGE {
            return self.text_page(ui);
        }
        if page == COLUMNS_PAGE {
            self.columns_page(ui);
            return false;
        }
        if page == PROFILES_PAGE {
            return self.profiles_page(ui);
        }
        if page == CUSTOM_THEMES_PAGE {
            return self.custom_themes_page(ui);
        }
        if page == crate::dialogs::shortcuts::PAGE {
            let id = egui::Id::unique("myapp.settings.shortcuts.filter");
            let mut filter = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_default();
            self.app.shortcuts_page(ui, &mut filter);
            ui.data_mut(|data| data.insert_temp(id, filter));
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if page == crate::agents::PAGE
            && let Some(agents) = self.agents.as_deref_mut()
        {
            return agents.show(ui);
        }
        false
    }

    fn reset_page(&mut self, page: &str) {
        #[cfg(not(target_arch = "wasm32"))]
        if page == crate::agents::PAGE
            && let Some(agents) = self.agents.as_deref_mut()
        {
            agents.draft.set(crate::agents::PAGE, &crate::agents::prefs_json(&crate::agents::AgentPrefs::default()));
            return;
        }
        if page == LIBRARY_PAGE {
            // The folder stays: Reset puts the shelf's order, its cover size and the section shown back.
            self.app.library.sort = crate::library::Sort::default();
            self.app.library.zoom = 1.0;
            self.app.library.section.clear();
            self.app.library.side_hidden = false;
            return;
        }
        let fresh = PrefsDraft::defaults();
        let d = &mut *self.draft;
        match page {
            "general" => {
                d.language = fresh.language;
                i18n::set_current(Lang::from_pref(&d.language));
                d.ui_scale = fresh.ui_scale;
                d.animation = fresh.animation;
                d.reopen_last_session = fresh.reopen_last_session;
                d.restore_last_view = fresh.restore_last_view;
                d.reload_changed_files = fresh.reload_changed_files;
                d.update_check_at_start = fresh.update_check_at_start;
                d.show_secured_notice = fresh.show_secured_notice;
                d.recent_limit = fresh.recent_limit;
                d.system_title_bar = fresh.system_title_bar;
            }
            "appearance" => {
                d.theme_mode = fresh.theme_mode;
                d.light_theme = fresh.light_theme;
                d.dark_theme = fresh.dark_theme;
                d.accent = fresh.accent;
                d.show_page_edge_shadows = fresh.show_page_edge_shadows;
                d.highlight_fields = fresh.highlight_fields;
                d.note_selection = fresh.note_selection;
            }
            TEXT_PAGE => {
                d.ui_scale = fresh.ui_scale;
                self.app.interface_text = crate::typeface::InterfaceText::default();
            }
            COLUMNS_PAGE => {
                self.app.columns.arrange(Default::default());
                for side in [crate::side_panels::Side::Left, crate::side_panels::Side::Right] {
                    self.app.columns.free_width(side, true);
                }
            }
            TOOLBAR_PAGE => self.app.hotbar.reset(),
            BARS_PAGE => {
                for bar in [PanelId::Navigation, PanelId::Toolbar] {
                    crate::side_panels::set_panel_visible(self.app, bar, true);
                }
            }
            MARKS_PAGE => self.reset_marks(),
            READING_PAGE => {
                d.reading_colors = fresh.reading_colors;
                d.reading_text = fresh.reading_text;
                d.custom_reading_colors = fresh.custom_reading_colors;
            }
            REFLOW_PAGE => d.reflow = fresh.reflow,
            NOTES_PAGE => {
                d.notes = fresh.notes;
                self.app.columns.halve_notes();
                self.app.notes.folder = None;
            }
            THEME_MAKER_PAGE => d.new_theme = fresh.new_theme,
            "documents" => {
                d.default_mode = fresh.default_mode;
                d.view_defaults = fresh.view_defaults;
                d.full_screen_fill = fresh.full_screen_fill;
                d.full_screen_escape_exits = fresh.full_screen_escape_exits;
                d.always_default_view = fresh.always_default_view;
                d.show_form_field_reminder = fresh.show_form_field_reminder;
                d.text_links = fresh.text_links;
                d.units = fresh.units;
                d.show_page_boxes = fresh.show_page_boxes;
                d.scroll_speed = fresh.scroll_speed;
                d.invert_middle_drag = fresh.invert_middle_drag;
            }
            "fill" => {
                d.author = fresh.author;
                d.flatten_fill_sign_on_save = fresh.flatten_fill_sign_on_save;
                d.ask_to_lock_signatures = fresh.ask_to_lock_signatures;
                d.date_format = fresh.date_format;
                d.date_language = fresh.date_language;
            }
            "javascript" => d.javascript = fresh.javascript,
            crate::dialogs::shortcuts::PAGE => self.app.reset_shortcuts(),
            _ => {}
        }
    }

    fn nested(&mut self, ui: &mut Ui) {
        self.host.run(ui);
        let answered = self.answers.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default();
        for (key, colour) in answered {
            self.set_color(&key, colour);
        }
    }

    fn nested_open(&self) -> bool {
        // The shortcut editor opens over the window from its Shortcuts page.
        !self.host.is_empty() || self.app.shortcuts.is_some()
    }
}

impl PreferencesDraft for Prefs<'_> {
    fn differs(&self) -> bool {
        let mut saved = PrefsDraft::from_app(self.app);
        // Opening the custom colour controls is a UI choice, even if no colour has changed.
        saved.custom_reading_colors = self.draft.custom_reading_colors;
        saved.new_profile_name.clone_from(&self.draft.new_profile_name);
        saved.new_theme.clone_from(&self.draft.new_theme);
        #[cfg(not(target_arch = "wasm32"))]
        if self.agents.as_deref().is_some_and(|agents| agents.edited() != agents.saved) {
            return true;
        }
        *self.draft != saved
    }

    fn can_ok(&self) -> bool {
        self.texts.today.is_ok()
    }

    fn apply(&mut self) -> Result<(), String> {
        // The agent settings first: an agent's input clicking through this page is refused, and
        // the page goes back to what is saved.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(agents) = self.agents.as_deref_mut() {
            let edited = agents.edited();
            if edited != agents.saved {
                if let Err(refused) = self.app.set_agent_settings(edited.clone()) {
                    agents.reset();
                    return Err(refused);
                }
                agents.saved = edited;
            }
        }
        let d = self.draft.clone();
        self.app.date_text(Some(&d.date_format))?;
        let old_defaults = self.app.view_defaults;
        let old_always = self.app.always_default_view;

        // The date settings can still be refused by the session; they go first so a failure leaves the app unchanged.
        self.app.session.set_date_format(&d.date_format).map_err(|_| tl!("The date pattern can't be used.").to_string())?;
        self.app.session.set_date_language(d.date_language.as_deref()).map_err(|_| tl!("The date language can't be used.").to_string())?;

        self.app.language = d.language;
        i18n::set_current(Lang::from_pref(&self.app.language));
        self.app.ui_scale = d.ui_scale;
        self.app.animation_effects = d.animation;
        self.app.reopen_last_session = d.reopen_last_session;
        self.app.restore_last_view = d.restore_last_view;
        self.app.reload_changed_files = d.reload_changed_files;
        self.app.update_check_at_start = d.update_check_at_start;
        self.app.show_secured_notice = d.show_secured_notice;
        self.app.recent_limit = d.recent_limit;
        self.app.recent.truncate(d.recent_limit);
        let title_bar = if d.system_title_bar { TitleBarPref::System } else { TitleBarPref::Integrated };
        if title_bar != self.app.title_bar_choice {
            self.app.title_bar_choice = title_bar;
            self.app.set_title_bar_choice(self.ctx, title_bar);
            self.app.applied_title_bar = Some(title_bar);
        }
        self.app.set_theme_preference(d.theme_mode);
        self.app.accent = d.accent;
        self.app.custom_themes = d.custom_themes;
        self.app.light_theme = crate::themes::known(&d.light_theme, false, &self.app.custom_themes);
        self.app.dark_theme = crate::themes::known(&d.dark_theme, true, &self.app.custom_themes);
        self.app.show_page_edge_shadows = d.show_page_edge_shadows;
        self.app.reading_profiles = d.reading_profiles;
        self.app.reflow_style = d.reflow.clamped();
        self.app.notes.style = d.notes.clamped();
        self.app.notes.selection = d.note_selection;
        self.app.set_default_look((d.reading_colors, d.reading_text));
        self.app.default_mode = d.default_mode;
        self.app.view_defaults = d.view_defaults;
        self.app.full_screen_fill = d.full_screen_fill;
        self.app.full_screen_escape_exits = d.full_screen_escape_exits;
        self.app.show_form_field_reminder = d.show_form_field_reminder;
        self.app.highlight_fields = d.highlight_fields;
        self.app.always_default_view = d.always_default_view;
        self.app.text_links = d.text_links;
        self.app.units = d.units;
        self.app.show_page_boxes = d.show_page_boxes;
        self.app.scroll_speed = d.scroll_speed;
        self.app.invert_middle_drag = d.invert_middle_drag;
        self.app.comment_prefs.author = d.author;
        self.app.flatten_fill_sign_on_save = d.flatten_fill_sign_on_save;
        self.app.ask_to_lock_signatures = d.ask_to_lock_signatures;

        self.app.session.set_javascript(d.javascript);

        let defaults = self.app.view_defaults;
        let changes = ViewPrefChanges {
            always_reset: old_always != self.app.always_default_view,
            layout: old_defaults.display != defaults.display,
            continuous: old_defaults.continuous != defaults.continuous,
            gaps: old_defaults.page_gaps != defaults.page_gaps,
            fit: old_defaults.fit != defaults.fit,
            zoom: old_defaults.zoom != defaults.zoom,
        };
        if self.app.always_default_view && changes.any() {
            for view in &mut self.app.views {
                apply_view_pref_changes(view, &defaults, changes);
            }
        } else if let Some(view) = self.app.active.and_then(|i| self.app.views.get_mut(i)) {
            apply_view_pref_changes(view, &defaults, ViewPrefChanges { always_reset: false, ..changes });
        }
        Ok(())
    }

    fn cancel(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(agents) = self.agents.as_deref_mut() {
            agents.reset();
        }
        i18n::set_current(Lang::from_pref(&self.app.language));
    }
}

impl Prefs<'_> {
    /// The About tab: the version, and buttons to the update check and the About window, which run once the settings
    /// window has closed.
    fn about_page(&mut self, ui: &mut Ui) {
        let version = self.app.build_version.clone().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
        Text::new(i18n::fmt(tl!("MyApp {version}"), &[("version", &version)])).role(TypeRole::Heading).show(ui);
        Text::new(tl!("An open-source PDF workbench — local, private, and scriptable.")).show(ui);
        Row::new().wrap(true).show(ui, |ui, _| {
            #[cfg(not(target_arch = "wasm32"))]
            if Button::new(tl!("Check for updates…")).show(ui).clicks > 0 {
                self.asked = Some("help.check_updates");
            }
            if Button::new(tl!("About MyApp")).show(ui).clicks > 0 {
                self.asked = Some("help.about");
            }
        });
    }

    fn general_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let t = &self.texts;
        let mut languages = vec![Entry::new(i18n::AUTO, tl!("Auto"))];
        let drawable = |text: &str| picker_text_is_drawable(self.ctx, text);
        languages.extend(Lang::for_picker_by(|l| l.picker_name(drawable)).into_iter().map(|l| Entry::new(l.code(), l.picker_name(drawable))));
        let language = if Lang::from_code(&d.language).is_some() { d.language.as_str() } else { i18n::AUTO };
        let mut scales = vec![Entry::new(AUTO_ID, t.auto_scale.clone())];
        scales.extend(t.scale_ids.iter().map(|(id, label)| Entry::new(id.as_str(), label.clone())));
        let scale = d.ui_scale.map_or(AUTO_ID, |f| {
            t.scale_ids.iter().find(|(id, _)| id.parse::<u32>().is_ok_and(|p| p == ui_scale::percent(f))).map_or(AUTO_ID, |(id, _)| id.as_str())
        });
        let mut rows = vec![
            RowSpec::new("general.language", tl!("Interface language"), RowKind::choice(language, languages)),
            RowSpec::new("general.scale", tl!("Interface size"), RowKind::choice(scale, scales))
                .help(tl!("Auto follows the system's text size. Pages always render at the display's full resolution.")),
            choice_row("general.animation", tl!("Animation effects"), d.animation, &animation_table()),
        ];
        #[cfg(not(target_arch = "wasm32"))]
        {
            rows.push(RowSpec::new(
                "general.reopen",
                tl!("Reopen the files that were open when MyApp last closed"),
                RowKind::Bool(d.reopen_last_session),
            ));
            rows.push(RowSpec::new(
                "general.restore_view",
                tl!("Restore the last view (page, zoom and page display) when a document is opened again"),
                RowKind::Bool(d.restore_last_view),
            ));
            rows.push(RowSpec::new("general.reload", tl!("Reload documents when their files change on disk"), RowKind::Bool(d.reload_changed_files)));
            rows.push(RowSpec::new("general.updates", tl!("Check for updates when MyApp starts"), RowKind::Bool(d.update_check_at_start)));
        }
        rows.push(RowSpec::new("general.secured_notice", tl!("Show a notice when a document is secured"), RowKind::Bool(d.show_secured_notice)));
        #[cfg(not(target_arch = "wasm32"))]
        rows.push(
            RowSpec::new("general.recent", tl!("Recent files to keep"), RowKind::int(d.recent_limit as i64, 0..=crate::RECENT_FILES_MAX as i64))
                .help(tl!("Lowering this forgets the oldest files. At 0 there is no list.")),
        );
        rows.push(
            RowSpec::new("general.title_bar", tl!("Use system title bar"), RowKind::Bool(d.system_title_bar))
                .help(tl!(
                    "Show a basic title bar for the window buttons instead of the tab strip. GNOME doesn't draw title bars for apps, so this one doesn't follow its theme."
                ))
                .visible(self.app.system_title_bar_available(self.ctx)),
        );
        PageSpec::new("general", tl!("General & Interface"), rows)
    }

    /// Settings ▸ Paper: the theme every document opens with, and its colours when they are custom.
    fn reading_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let mode = if d.custom_reading_colors { None } else { crate::reading::id_of(&d.reading_profiles, d.reading_colors, d.reading_text.as_ref()) };
        let ids: &[(String, String)] = &self.texts.profile_ids;
        let mut modes: Vec<_> = ids.iter().map(|(id, label)| Entry::new(id.as_str(), label.clone())).collect();
        modes.push(Entry::new("custom", tl!("Custom")));
        let mode: &str = mode.and_then(|m| ids.iter().find(|(id, _)| *id == m)).map_or("custom", |(id, _)| id.as_str());
        let custom = mode == "custom";
        let (text, background, only_black, line_art) =
            d.reading_colors.params.map_or(([0, 0, 0], [255, 255, 255], false, true), |p| (p.text, p.background, p.only_black, p.line_art));
        let reading = vec![
            RowSpec::new("appearance.reading.mode", tl!("Paper theme"), RowKind::choice(mode, modes)).help(tl!(
                "The theme every document opens in. The Paper button picks another for one document, and the app remembers it for that file."
            )),
            RowSpec::new("paper.themes", tl!("Preview the Paper themes…"), RowKind::CustomRows).keywords("cards pictures templates"),
            RowSpec::new("appearance.reading.text", tl!("Text"), RowKind::Color(rgb(text))).enabled(custom),
            RowSpec::new("appearance.reading.background", tl!("Page background"), RowKind::Color(rgb(background))).enabled(custom),
            RowSpec::new("appearance.reading.only_black", tl!("Only change the colour of black text or line art"), RowKind::Bool(only_black))
                .enabled(custom),
            RowSpec::new("appearance.reading.line_art", tl!("Change the colour of line art as well as text"), RowKind::Bool(line_art))
                .enabled(custom),
        ];
        PageSpec::new(READING_PAGE, tl!("Paper themes"), reading).footnote(tl!(
            "A theme changes how pages show; the document itself never changes. Photographs keep their colours, and scanned pages take the theme's."
        ))
    }

    /// Settings ▸ Paper ▸ Reflow text: how View › Reflow text sets the document's text.
    fn reflow_page(&self) -> PageSpec<'_> {
        let r = self.draft.reflow;
        let fonts = crate::reflow::ReflowFont::ALL.iter().map(|f| Entry::new(f.id(), f.label().to_string())).collect();
        let spacings = self.texts.spacing_ids.iter().map(|(id, label)| Entry::new(id.as_str(), label.clone())).collect();
        let widths = self.texts.width_ids.iter().map(|(id, label)| Entry::new(id.as_str(), label.clone())).collect();
        let spacing = self.texts.spacing_ids.iter().find(|(id, _)| *id == r.spacing.to_string()).map_or("150", |(id, _)| id.as_str());
        let width = self.texts.width_ids.iter().find(|(id, _)| *id == r.width.to_string()).map_or("720", |(id, _)| id.as_str());
        let rows = vec![
            RowSpec::new("reflow.font", tl!("Typeface"), RowKind::choice(r.font.id(), fonts)).help(if crate::reflow::serif_available() {
                tl!("Serif uses a serif font installed on this computer.")
            } else {
                tl!("No serif font was found on this computer; Serif uses the sans-serif one.")
            }),
            RowSpec::new(
                "reflow.size",
                tl!("Text size (pt)"),
                RowKind::int(i64::from(r.size), i64::from(crate::reflow::MIN_SIZE)..=i64::from(crate::reflow::MAX_SIZE)),
            ),
            RowSpec::new("reflow.spacing", tl!("Line spacing"), RowKind::choice(spacing, spacings)),
            RowSpec::new("reflow.width", tl!("Column width"), RowKind::choice(width, widths)),
        ];
        PageSpec::new(REFLOW_PAGE, tl!("Reflow text"), rows).footnote(tl!(
            "View › Reflow text (Ctrl+4) shows the document's text in one flowing column, in these settings and the document's reading colours. It works best on books and articles; pages without text, such as scans, need text recognition first."
        ))
    }

    /// Settings › Notes: how the notes editor shows text.
    fn notes_page(&self) -> PageSpec<'_> {
        use crate::notes::cite_look::{CiteInk, CiteLook};
        let n = self.draft.notes;
        let (margins, shares) = (crate::notes::NotesStyle::MARGINS, crate::side_panels::NOTES_SHARES);
        let percent = |share: f32| i64::from((share * 100.0).round() as i32);
        let looks = CiteLook::ALL.into_iter().map(|look| Entry::new(look.id(), look.label())).collect();
        let cite_inks = CiteInk::ALL.into_iter().map(|ink| Entry::new(ink.id(), ink.label())).collect();
        let (sizes, spacings, widths) = (crate::notes::NotesStyle::SIZES, crate::notes::NotesStyle::SPACINGS, crate::notes::NotesStyle::WIDTHS);
        let page = vec![
            RowSpec::new("notes.look", tl!("Typeface of notes"), RowKind::CustomRows).keywords("font typeface preview sample"),
            RowSpec::new("notes.size", tl!("Text size (pt)"), RowKind::int(n.size.round() as i64, *sizes.start() as i64..=*sizes.end() as i64)),
            RowSpec::new(
                "notes.spacing",
                tl!("Line spacing"),
                RowKind::float(f64::from(n.spacing), f64::from(*spacings.start())..=f64::from(*spacings.end()), 2),
            ),
            RowSpec::new("notes.width", tl!("Widest line (pt)"), RowKind::int(n.width.round() as i64, *widths.start() as i64..=*widths.end() as i64)),
            RowSpec::new(
                "notes.margin",
                tl!("Margin at each side (%)"),
                RowKind::int(percent(n.margin), percent(*margins.start())..=percent(*margins.end())),
            ),
            RowSpec::new("notes.mono", tl!("Typewriter font"), RowKind::Bool(n.mono)),
        ];
        let citations = vec![
            RowSpec::new("notes.cite", tl!("Look of citations"), RowKind::choice(n.cite.id(), looks)),
            RowSpec::new("notes.cite_ink", tl!("Colours of citations"), RowKind::choice(n.cite_ink.id(), cite_inks)),
            RowSpec::new("notes.quote_own", tl!("Quotes in a colour that suits the theme"), RowKind::Bool(n.quote.is_none())),
            RowSpec::new("notes.quote", tl!("Colour of quotes"), RowKind::Color(rgb(n.quote.unwrap_or(QUOTE)))).enabled(n.quote.is_some()),
        ];
        let place = vec![
            RowSpec::new(
                "notes.share",
                tl!("Room beside the book (%)"),
                RowKind::int(percent(self.app.columns.notes_share()), percent(*shares.start())..=percent(*shares.end())),
            )
            .help(tl!("A new note opens with half the window. Drag the line between the page and the note to change it too.")),
            RowSpec::new("notes.reading", tl!("Show notes for reading, without the editor"), RowKind::Bool(self.app.notes.reading)),
            RowSpec::new("notes.folder", tl!("Notes folder"), RowKind::CustomRows).keywords("obsidian vault folder where"),
        ];
        let mut spec = PageSpec::new(NOTES_PAGE, tl!("Notes"), page);
        for (title, rows) in [(tl!("Citations"), citations), (tl!("Place and files"), place)] {
            spec = spec.group(GroupSpec::new(Some(title), rows));
        }
        spec.footnote(tl!(
            "View › Notes opens a page of notes for the book you are reading, beside the page. Each note is a Markdown file that Obsidian reads too. The PDF is never changed."
        ))
    }

    /// Settings ▸ Paper ▸ Your Paper themes: the profiles the person saved, each with its colours and a Delete
    /// button, and a name field that saves the custom colours above as a new profile. Returns whether it changed.
    fn profiles_page(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let d = &mut *self.draft;
        if d.reading_profiles.is_empty() {
            Text::new(tl!("No Paper themes of your own yet. Pick Custom above, choose the colours, then name and save them here, or make one in the Paper templates.")).show(ui);
        }
        let mut delete = None;
        for (i, profile) in d.reading_profiles.iter().enumerate() {
            ui.horizontal(|ui| {
                let (text, paper) = profile.colors.params.map_or(([0, 0, 0], [255, 255, 255]), |p| (p.text, p.background));
                let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 22.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 3.0, egui::Color32::from_rgb(paper[0], paper[1], paper[2]));
                ui.painter().rect_stroke(rect, 3.0, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Aa",
                    egui::FontId::proportional(13.0),
                    egui::Color32::from_rgb(text[0], text[1], text[2]),
                );
                Text::new(profile.name.clone()).show(ui);
                if profile.typography.is_some() {
                    Text::new(tl!("Sets the text")).shade(craft::ui::display::Shade::Muted).show(ui);
                }
                let name = i18n::fmt(tl!("Delete the Paper theme {name}"), &[("name", &profile.name)]);
                if Button::new(name).painted(tl!("Delete")).show(ui).clicks > 0 {
                    delete = Some(i);
                }
            });
        }
        if let Some(i) = delete {
            let removed = d.reading_profiles.remove(i);
            // Documents in the deleted profile keep their colours; new ones open in Custom with the same colours.
            if d.reading_colors == removed.colors && d.reading_text == removed.typography {
                d.custom_reading_colors = true;
            }
            changed = true;
        }
        let custom = d.custom_reading_colors && d.reading_colors.params.is_some();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let mut name = d.new_profile_name.clone();
            TextField::new(tl!("Name of the new theme"), Bind::bound(&mut name)).limit(crate::reading::MAX_NAME_CHARS).show(ui);
            d.new_profile_name = name;
            let refused = if custom {
                crate::reading::name_refused(&d.reading_profiles, &d.new_profile_name)
            } else {
                Some(tl!("Pick Custom above and choose the colours first."))
            };
            let mut save = Button::new(tl!("Save the custom colours as a theme")).enabled(refused.is_none());
            if let Some(reason) = refused {
                save = save.description(reason.to_owned());
            }
            if save.show(ui).clicks > 0 {
                d.reading_profiles.push(crate::reading::ReadingProfile {
                    name: crate::reading::clean_name(&d.new_profile_name),
                    colors: d.reading_colors,
                    typography: None,
                });
                d.new_profile_name.clear();
                d.custom_reading_colors = false;
                changed = true;
            }
        });
        changed
    }

    fn appearance_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let theme = vec![
            choice_row("appearance.mode", tl!("Appearance mode"), d.theme_mode, &theme_mode_table()),
            RowSpec::new("appearance.gallery", tl!("Themes"), RowKind::CustomRows).keywords("light theme dark theme colours colors"),
            RowSpec::new("appearance.accent", tl!("Accent colour"), RowKind::CustomRows)
                .help(tl!("Worn by the White, Gray, Graphite and Nk themes.")),
        ];
        let display = vec![
            RowSpec::new("appearance.edge_shadows", tl!("Show Page Edge Shadows"), RowKind::Bool(d.show_page_edge_shadows)),
            RowSpec::new("appearance.highlight_fields", tl!("Highlight fields"), RowKind::Bool(d.highlight_fields)),
        ];
        let notes = vec![
            RowSpec::new("appearance.note_selection_own", tl!("What you choose in the theme's colour"), RowKind::Bool(d.note_selection.is_none()))
                .help(tl!("The words selected in a note, and the blocks chosen by dragging in its margin.")),
            RowSpec::new("appearance.note_selection", tl!("Colour of what you choose"), RowKind::Color(rgb(d.note_selection.unwrap_or(CHOSEN))))
                .enabled(d.note_selection.is_some()),
        ];
        PageSpec::new("appearance", tl_ctx!("theme", "Appearance"), theme)
            .group(GroupSpec::new(None, display))
            .group(GroupSpec::new(Some(tl!("Notes")), notes))
    }

    /// Settings ▸ Appearance ▸ Make a theme: light or dark, three colours, and a name to save it under.
    fn theme_maker_page(&self) -> PageSpec<'_> {
        let t = &self.draft.new_theme;
        let kinds = vec![Entry::new("light", tl!("For light mode").to_owned()), Entry::new("dark", tl!("For dark mode").to_owned())];
        let rows = vec![
            RowSpec::new("theme.kind", tl!("Theme kind"), RowKind::choice(if t.dark { "dark" } else { "light" }, kinds)),
            RowSpec::new("theme.background", tl!("Background"), RowKind::Color(rgb(t.background))),
            RowSpec::new("theme.text", tl!("Text"), RowKind::Color(rgb(t.text))),
            RowSpec::new("theme.accent", tl!("Accent"), RowKind::Color(rgb(t.accent))).help(tl!("Buttons, selections and the focus ring.")),
            RowSpec::new("theme.save", tl!("Name"), RowKind::CustomRows),
        ];
        PageSpec::new(THEME_MAKER_PAGE, tl!("Make a theme"), rows)
            .keywords("custom theme colours colors new save")
            .footnote(tl!("The other colours of the theme are worked out from these three. Saved themes are listed with MyApp's in the Light theme or Dark theme row."))
    }

    /// The theme maker's name field, a preview, and the button that saves the theme and wears it.
    fn theme_save_row(&mut self, ui: &mut Ui) -> bool {
        let d = &mut *self.draft;
        let mut changed = false;
        let t = d.new_theme.clone();
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(72.0, 28.0), egui::Sense::hover());
            let colour = |c: [u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
            ui.painter().rect_filled(rect, 4.0, colour(t.background));
            ui.painter().rect_stroke(rect, 4.0, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
            ui.painter().text(
                rect.left_center() + egui::vec2(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                "Aa",
                egui::FontId::proportional(14.0),
                colour(t.text),
            );
            let dot = egui::Rect::from_center_size(rect.right_center() - egui::vec2(16.0, 0.0), egui::vec2(16.0, 16.0));
            ui.painter().rect_filled(dot, 8.0, colour(t.accent));
            Text::new(tl!("Name")).show(ui);
            let mut name = d.new_theme.name.clone();
            TextField::new(tl!("Theme name"), Bind::bound(&mut name)).limit(crate::themes::MAX_NAME_CHARS).show(ui);
            d.new_theme.name = name;
        });
        let refused = crate::themes::refused(&d.custom_themes, &d.new_theme);
        let mut save = Button::new(tl!("Save and use this theme")).enabled(refused.is_none());
        if let Some(reason) = refused {
            save = save.description(reason.to_owned());
        }
        if save.show(ui).clicks > 0 {
            let theme = crate::themes::CustomTheme { name: crate::themes::clean_name(&d.new_theme.name), ..d.new_theme.clone() };
            if theme.dark {
                d.dark_theme = theme.id();
            } else {
                d.light_theme = theme.id();
            }
            d.custom_themes.push(theme);
            d.new_theme.name.clear();
            changed = true;
        } else if let Some(reason) = refused
            && !d.new_theme.name.trim().is_empty()
        {
            Notice::new(Tone::Warn, Label::from(reason)).layout(NoticeLayout::Inline).show(ui);
        }
        changed
    }

    /// Settings › Library: the library folder, chosen or given up at once (not with the page's other changes, since
    /// choosing one opens a picker).
    fn library_page(&mut self, ui: &mut Ui) {
        Text::new(tl!("Home shows the PDFs in this folder as a library: its subfolders are the sections, each book shows its cover, title, author and how far you read. MyApp changes a file here only when you rename a book. Reset puts the shelf's order and cover size back and keeps the folder.")).show(ui);
        ui.add_space(6.0);
        let root = self.app.library.root.clone();
        match &root {
            Some(folder) => Text::new(i18n::fmt(tl!("Library folder: {folder}"), &[("folder", folder)])).show(ui),
            None => Text::new(tl!("No library folder yet.")).show(ui),
        };
        ui.horizontal_wrapped(|ui| {
            let choose = if root.is_some() { tl!("Choose another folder…") } else { tl!("Choose library folder…") };
            if Button::new(choose).id_salt("library-choose-folder").show(ui).clicks > 0 {
                self.app.choose_library_folder();
            }
            if root.is_some() && Button::new(tl!("Stop using this folder")).id_salt("library-stop").show(ui).clicks > 0 {
                self.app.set_library_root(None);
            }
        });
    }

    /// Settings ▸ Appearance ▸ Your themes: the saved themes, each with a button that deletes it.
    fn custom_themes_page(&mut self, ui: &mut Ui) -> bool {
        let d = &mut *self.draft;
        if d.custom_themes.is_empty() {
            Text::new(tl!("No themes of your own yet. Make one above.")).show(ui);
            return false;
        }
        let mut delete = None;
        for (i, theme) in d.custom_themes.iter().enumerate() {
            ui.horizontal(|ui| {
                let colour = |c: [u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 22.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 3.0, colour(theme.background));
                ui.painter().rect_stroke(rect, 3.0, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "Aa", egui::FontId::proportional(13.0), colour(theme.text));
                let kind = if theme.dark { tl_ctx!("appearance mode", "Dark") } else { tl_ctx!("appearance mode", "Light") };
                Text::new(format!("{}  ·  {kind}", theme.name)).show(ui);
                let name = i18n::fmt(tl!("Delete the theme {name}"), &[("name", &theme.name)]);
                if Button::new(name).painted(tl!("Delete")).show(ui).clicks > 0 {
                    delete = Some(i);
                }
            });
        }
        let Some(i) = delete else { return false };
        let removed = d.custom_themes.remove(i);
        // A deleted theme that was in use gives way to MyApp's default of its kind.
        d.light_theme = crate::themes::known(&d.light_theme, false, &d.custom_themes);
        d.dark_theme = crate::themes::known(&d.dark_theme, true, &d.custom_themes);
        drop(removed);
        true
    }

    fn documents_page(&self) -> PageSpec<'_> {
        let d = &*self.draft;
        let v = &d.view_defaults;
        let rows = vec![
            choice_row("view.mode", tl!("Default workspace mode"), d.default_mode, &mode_table())
                .help(tl!("Used when opening PDFs. An explicit launch or control mode takes precedence for the session.")),
            RowSpec::new("view.form_reminder", tl!("Show form field reminder"), RowKind::Bool(d.show_form_field_reminder)),
            choice_row("view.layout", tl!("Default page display"), v.display, &layout_table()),
            RowSpec::new("view.continuous", tl!("Continuous scrolling"), RowKind::Bool(v.continuous)),
            RowSpec::new("view.gaps", tl!("Show gaps between pages"), RowKind::Bool(v.page_gaps))
                .help(tl!("Hide gaps to join page edges. Margins inside the PDF remain unchanged.")),
            RowSpec::new("view.full_screen_fill", tl!("Full screen fills the screen with one page at a time"), RowKind::Bool(d.full_screen_fill))
                .help(tl!("Turn off to keep the page display, such as continuous scrolling, in full screen.")),
            RowSpec::new("view.full_screen_escape", tl!("Esc leaves full screen"), RowKind::Bool(d.full_screen_escape_exits))
                .help(tl!("Turn off so that only Ctrl+L (⌘L on macOS) leaves full screen, as for a kiosk display.")),
            choice_row("view.fit", tl!("Default zoom"), v.fit, &fit_table())
                .help(tl!("Used when a PDF doesn't ask for a layout or zoom. Continuous scrolling never snaps between pages.")),
            RowSpec::new("view.zoom", tl!("Custom zoom (%)"), RowKind::int((v.zoom * 100.0).round() as i64, 8..=6400)),
            RowSpec::new("view.always", tl!("Always use my default zoom and page layout"), RowKind::Bool(d.always_default_view)),
            RowSpec::new("view.text_links", tl!("Open web and email addresses written in the page text"), RowKind::Bool(d.text_links))
                .help(tl!("Only web (http, https) and email addresses open, and MyApp asks first, as for other links.")),
            choice_row("view.units", tl!("Units"), d.units, &unit_table()).help(tl!("For page sizes and margins.")),
            RowSpec::new("view.show_page_boxes", tl!("Show art, trim and bleed boxes"), RowKind::Bool(d.show_page_boxes))
                .help(tl!("Box edge marks: bleed has one tick, trim has two, and art has three.")),
            choice_row("view.scroll_speed", tl!("Scroll speed (mouse wheel and arrow keys)"), d.scroll_speed, &speed_table()),
            RowSpec::new("view.invert_middle", tl!("Invert middle-button drag"), RowKind::Bool(d.invert_middle_drag))
                .help(tl!("Panning or auto-scrolling with the middle (wheel) button moves the page the other way.")),
        ];
        PageSpec::new("documents", tl!("Documents and view"), rows)
    }

    fn comment_page(&self) -> PageSpec<'_> {
        let rows = vec![
            RowSpec::new("comment.pinned", tl!("Keep tool selected"), RowKind::Bool(self.app.comment_prefs.pinned))
                .help(tl!("A marking tool stays in hand after a mark, until you pick another.")),
        ];
        PageSpec::new("comment", tl!("Drawing"), rows)
    }

    fn fill_sign_page(&self) -> PageSpec<'_> {
        use myapp_engine::dates::{DATE_FORMATS, DATE_LANGUAGES};
        let d = &*self.draft;
        let t = &self.texts;
        let preset = DATE_FORMATS.iter().position(|f| *f == d.date_format).and_then(|i| DATE_FORMATS.get(i).copied()).unwrap_or(t.date_custom_id);
        let mut presets: Vec<_> = DATE_FORMATS.iter().zip(&t.date_samples).map(|(f, sample)| Entry::new(*f, sample.clone())).collect();
        presets.push(Entry::new(t.date_custom_id, tl!("Custom")));
        let mut languages = vec![Entry::new(FOLLOW_ID, t.date_follow.clone())];
        languages.extend(DATE_LANGUAGES.iter().map(|l| Entry::new(l.code, date_language_picker_name(self.ctx, l))));
        let language = d.date_language.as_deref().filter(|c| DATE_LANGUAGES.iter().any(|l| l.code == *c)).unwrap_or(FOLLOW_ID);
        let rows = vec![
            RowSpec::new("comment.author", tl!("Name on stamps and signatures"), RowKind::Text(d.author.as_str())),
            RowSpec::new("fill.flatten", tl!("Flatten Fill & Sign when saving"), RowKind::Bool(d.flatten_fill_sign_on_save))
                .help(tl!("Text, marks and signatures become part of the page. Drawings stay editable.")),
            RowSpec::new(
                "fill.ask_lock",
                tl!("Otherwise, ask on the first save after a signature is placed"),
                RowKind::Bool(d.ask_to_lock_signatures),
            )
            .enabled(!d.flatten_fill_sign_on_save),
            RowSpec::new("fill.date_preset", tl!("Fill & Sign dates"), RowKind::choice(preset, presets)).keywords(tl!("Date format")),
            RowSpec::new("fill.date_pattern", tl!("Pattern"), RowKind::CustomRows).keywords(tl!("Date format")).help(t.date_help.as_str()),
            RowSpec::new("fill.date_language", tl!("Language"), RowKind::choice(language, languages)).keywords(tl!("Date format")),
            RowSpec::new("fill.signature", tl!("Signature and initials"), RowKind::CustomRows).keywords("signature initials change remove"),
        ];
        PageSpec::new("fill", tl!("Fill & Sign"), rows)
    }

    /// Buttons to the signature and initials Fill & Sign places, which open once the settings window has closed.
    fn signatures(&mut self, ui: &mut Ui) {
        Row::new().wrap(true).show(ui, |ui, _| {
            for (label, command) in
                [(tl!("Change your signature…"), "sign.fill.signature.change"), (tl!("Change your initials…"), "sign.fill.initials.change")]
            {
                if Button::new(label).show(ui).clicks > 0 {
                    self.asked = Some(command);
                }
            }
        });
    }

    /// The bars around the page, shown or not.
    fn bars_page(&self) -> PageSpec<'_> {
        let columns = &self.app.columns;
        let rows = vec![
            RowSpec::new("bars.page", tl!("Show the page bar"), RowKind::Bool(columns.is_open(PanelId::Navigation)))
                .help(tl!("The bar above the page, with the page number, the zoom and the Paper button.")),
            RowSpec::new("bars.rail", tl!("Show the icon columns"), RowKind::Bool(columns.is_open(PanelId::Toolbar)))
                .help(tl!("The narrow columns at the window's sides, with the panels' buttons and the toolbar.")),
        ];
        PageSpec::new(BARS_PAGE, tl!("Bars"), rows).keywords("page bar icon rail columns show hide")
    }

    /// The library's folder, and how its shelf shows the books.
    fn library_options(&self) -> PageSpec<'_> {
        let library = &self.app.library;
        let sorts = crate::library::Sort::ALL.into_iter().map(|sort| Entry::new(sort.id(), sort.label())).collect();
        let covers = |zoom: f64| (zoom * 100.0).round() as i64;
        let rows = vec![
            RowSpec::new("library.folder", tl!("Library folder"), RowKind::CustomRows).keywords("folder books choose"),
            RowSpec::new("library.sort", tl!("Order of the books"), RowKind::choice(library.sort.id(), sorts)),
            RowSpec::new(
                "library.covers",
                tl!("Size of the covers (%)"),
                RowKind::int(covers(library.zoom), covers(crate::library::MIN_ZOOM)..=covers(crate::library::MAX_ZOOM)),
            ),
            RowSpec::new("library.side", tl!("Show the library folders"), RowKind::Bool(!library.side_hidden)),
        ];
        PageSpec::new(LIBRARY_PAGE, tl!("Library"), rows).keywords("library books folder shelf covers sections")
    }

    fn javascript_page(&self) -> PageSpec<'_> {
        let rows = vec![
            RowSpec::new("javascript.enable", tl!("Enable Acrobat JavaScript"), RowKind::Bool(self.draft.javascript)).help(tl!(
                "Scripts run in a sandbox without file or network access. A script that asks to open a web page needs your permission first. With JavaScript off, Acrobat's standard format, validate and calculate functions still work."
            )),
        ];
        PageSpec::new("javascript", "JavaScript", rows)
    }
}

#[derive(Clone, Copy, Default)]
struct ViewPrefChanges {
    always_reset: bool,
    layout: bool,
    continuous: bool,
    gaps: bool,
    fit: bool,
    zoom: bool,
}

impl ViewPrefChanges {
    /// Whether any default or the "always" switch changed.
    fn any(self) -> bool {
        self.always_reset || self.layout || self.continuous || self.gaps || self.fit || self.zoom
    }
}

fn apply_view_pref_changes(view: &mut crate::DocView, defaults: &ViewDefaults, changes: ViewPrefChanges) {
    if changes.always_reset || changes.gaps {
        view.view.page_gaps = defaults.page_gaps;
    }
    if let Some(saved) = view.saved_display_mut() {
        if changes.always_reset || changes.layout {
            saved.display = defaults.display;
        }
        if changes.always_reset || changes.continuous {
            saved.continuous = defaults.continuous;
        }
        if changes.always_reset || changes.fit {
            saved.fit = defaults.fit;
            if defaults.fit == Fit::None {
                saved.zoom = defaults.zoom;
            }
        }
        if changes.zoom {
            saved.fit = Fit::None;
            saved.zoom = defaults.zoom;
        }
    } else {
        // The page view's next pass takes the display, fit and zoom from its state and keeps the current page in view.
        let shown = &mut view.view;
        if changes.always_reset || changes.layout {
            shown.display = defaults.display;
        }
        if changes.always_reset || changes.continuous {
            shown.continuous = defaults.continuous;
        }
        if changes.always_reset || changes.fit {
            shown.fit = defaults.fit;
            if defaults.fit == Fit::None {
                shown.zoom = defaults.zoom;
            }
        }
        if changes.zoom {
            shown.fit = Fit::None;
            shown.zoom = defaults.zoom;
        }
    }
}
