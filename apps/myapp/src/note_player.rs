//! Lends the notes the system's web view (`myapp-web-view`), for the videos and pages they play in place.

use std::path::PathBuf;

use myapp_ui_egui::notes::embeds::{PageHost, WebPage};
use myapp_web_view::{Page, Place, Player};

pub(crate) struct NotePlayer {
    /// Where the view keeps its working files. Started with the first page: most notes play nothing.
    folder: PathBuf,
    player: Option<Player>,
}

impl NotePlayer {
    pub(crate) fn new(folder: PathBuf) -> NotePlayer {
        NotePlayer { folder, player: None }
    }
}

impl PageHost for NotePlayer {
    fn show(&mut self, window: &eframe::Frame, page: &WebPage, rect: egui::Rect) -> Result<(), String> {
        let page = match page.clone() {
            WebPage::Media { file, sound } => Page::Media { file, sound },
            WebPage::YouTube(id) => Page::YouTube(id),
            WebPage::Address(address) => Page::Address(address),
            WebPage::Html { source, online } => Page::Html { source, online },
        };
        // A page's place is whole pixels: a fraction would move it back and forth as the note scrolls.
        let place = Place {
            x: rect.left().round() as i32,
            y: rect.top().round() as i32,
            width: rect.width().round().max(1.0) as u32,
            height: rect.height().round().max(1.0) as u32,
        };
        self.player.get_or_insert_with(|| Player::new(self.folder.clone())).show(window, &page, place)
    }

    fn hide(&mut self) {
        if let Some(player) = &mut self.player {
            player.hide();
        }
    }

    fn close(&mut self) {
        if let Some(player) = &mut self.player {
            player.close();
        }
    }
}
