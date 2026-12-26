//! The web view a note plays a video, YouTube or a block of HTML in.
//!
//! Each page is shut in: a file's page reads that one file, a block of HTML reads nothing of the computer and reaches the
//! internet only when the person let it, and none of them opens windows, downloads files or gets the camera, the
//! microphone or the clipboard. Nothing is kept between pages: the view is a private one.
//!
//! [`Player`] exists on Windows (WebView2) and macOS (WKWebView). [`serve`] is what the pages are answered from, on every
//! platform, so its rules are tested on every platform.

pub mod serve;

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod player;
#[cfg(any(target_os = "windows", target_os = "macos"))]
pub use player::Player;

use std::path::PathBuf;

/// What the view shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// A video or sound file of this computer.
    Media { file: PathBuf, sound: bool },
    /// A YouTube video by its id, in YouTube's own player.
    YouTube(String),
    /// A page at an `https` or `http` address.
    Address(String),
    /// A block of HTML, which reaches the internet only when `online`.
    Html { source: String, online: bool },
}

/// Where the view goes in the window, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}
