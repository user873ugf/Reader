//! What a note plays in place: a video file, a YouTube video or a block of HTML, in a web view the desktop app lends
//! ([`PageHost`]). One plays at a time, and nothing is loaded before the person asks for it.

use std::path::{Path, PathBuf};

use super::blocks::Embed;

/// What a web view in a note shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebPage {
    /// A video or sound file of this computer: the view can read this one file and nothing else.
    Media { file: PathBuf, sound: bool },
    /// A YouTube video, by its id, in YouTube's own player.
    YouTube(String),
    /// A page at an address, as an `<iframe>` in the note names it.
    Address(String),
    /// The HTML of a block of the note: a page with no way to the computer's files, and none to the internet unless
    /// `online`.
    Html { source: String, online: bool },
}

/// The web view the desktop app lends the notes.
pub trait PageHost {
    /// Shows `page` in `rect` (physical pixels) of `window`, over the window's own drawing. Called each pass while the page
    /// shows; the same page only moves.
    fn show(&mut self, window: &eframe::Frame, page: &WebPage, rect: egui::Rect) -> Result<(), String>;
    /// Takes the page out of sight and keeps it: it scrolled away, or a menu covers it.
    fn hide(&mut self);
    /// Ends the page.
    fn close(&mut self);
}

/// The page that plays, and the host that shows it.
#[derive(Default)]
pub struct Embeds {
    pub host: Option<Box<dyn PageHost>>,
    /// What plays, and the source of the block that shows it.
    pub(crate) open: Option<(String, WebPage)>,
    /// Where it was drawn this pass, points.
    pub(crate) placed: Option<egui::Rect>,
    /// The note was drawn this pass: a page ends with the note that plays it.
    pub(crate) drawn: bool,
    pub(crate) problem: Option<String>,
}

impl Embeds {
    /// Plays `page` for the block `source`, in place of what played before.
    pub(crate) fn play(&mut self, source: &str, page: WebPage) {
        self.stop();
        self.open = Some((source.to_owned(), page));
    }

    pub(crate) fn stop(&mut self) {
        self.open = None;
        self.placed = None;
        if let Some(host) = &mut self.host {
            host.close();
        }
    }

    pub(crate) fn plays(&self, source: &str) -> bool {
        self.open.as_ref().is_some_and(|(of, _)| of == source)
    }

    /// After a pass has drawn: moves the web view to where its block is, or out of sight when it isn't drawn or something
    /// of the app lies over it (a web view is always on top of the window's drawing).
    pub(crate) fn settle(&mut self, ctx: &egui::Context, window: &eframe::Frame) {
        let placed = self.placed.take();
        if !std::mem::take(&mut self.drawn) && self.open.is_some() {
            self.stop();
            return;
        }
        let Some(host) = &mut self.host else { return };
        let Some((_, page)) = &self.open else { return };
        let covered = placed.is_some_and(|rect| {
            ctx.memory(|m| {
                m.areas().visible_layer_ids().iter().any(|layer| {
                    layer.order != egui::Order::Background
                        && layer.order != egui::Order::Debug
                        && m.area_rect(layer.id).is_some_and(|area| area.intersects(rect))
                })
            })
        });
        match placed.filter(|_| !covered) {
            Some(rect) => {
                if let Err(problem) = host.show(window, page, rect * ctx.pixels_per_point()) {
                    self.problem = Some(problem);
                    self.stop();
                }
            }
            None => host.hide(),
        }
    }
}

/// The page `embed` plays, when it is one that plays. A file is looked for from the note's `folder`.
pub(crate) fn page_of(embed: &Embed, folder: Option<&Path>) -> Option<WebPage> {
    let media = |target: &str, sound: bool| {
        if is_address(target) {
            return Some(WebPage::Address(target.to_owned()));
        }
        Some(WebPage::Media { file: file_of(target, folder)?, sound })
    };
    match embed {
        Embed::Video(target) => media(target, false),
        Embed::Audio(target) => media(target, true),
        Embed::YouTube(id) => Some(WebPage::YouTube(id.clone())),
        Embed::Web(address) | Embed::Picture(address) if address.starts_with("https://") => Some(WebPage::Address(address.clone())),
        _ => None,
    }
}

pub(crate) fn is_address(target: &str) -> bool {
    target.starts_with("https://") || target.starts_with("http://")
}

/// The address the person's own browser opens `embed` at.
pub(crate) fn address_of(embed: &Embed) -> Option<String> {
    match embed {
        Embed::YouTube(id) => Some(format!("https://www.youtube.com/watch?v={id}")),
        Embed::Picture(t) | Embed::Video(t) | Embed::Audio(t) | Embed::Web(t) | Embed::File(t) => is_address(t).then(|| t.clone()),
    }
}

/// The file `target` names, from the note's `folder`: beside the note, or, as Obsidian finds `![[name]]`, in a folder of
/// attachments above it.
pub(crate) fn file_of(target: &str, folder: Option<&Path>) -> Option<PathBuf> {
    let name = target.split(['#', '|']).next().unwrap_or(target);
    let name = super::markdown::decode_target(name);
    if name.is_empty() {
        return None;
    }
    let mut from = folder?;
    let beside = from.join(&name);
    if beside.exists() {
        return Some(beside);
    }
    // A vault keeps its attachments in one of these, at its root or on the way to it.
    for _ in 0..8 {
        let Some(above) = from.parent() else { break };
        from = above;
        let found = ["", "attachments", "Attachments", "assets", "files"].iter().map(|dir| from.join(dir).join(&name)).find(|f| f.is_file());
        if found.is_some() {
            return found;
        }
        if from.join(".obsidian").is_dir() {
            break;
        }
    }
    Some(beside)
}
