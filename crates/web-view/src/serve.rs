//! The pages the view is given, and what they may ask for.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

use crate::Page;

/// The most of a file one answer carries: the player asks for the rest as it plays.
const MAX_PART: u64 = 2 * 1024 * 1024;

/// The path a page is at, and the path its file is at.
pub const PAGE: &str = "/page";
pub const MEDIA: &str = "/media";

/// An answer to a request of the view.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    fn empty(status: u16) -> Answer {
        Answer { status, headers: Vec::new(), body: Vec::new() }
    }

    fn page(html: String, policy: String) -> Answer {
        let headers = vec![
            ("Content-Type", "text/html; charset=utf-8".to_owned()),
            ("Content-Security-Policy", policy),
            // YouTube's player refuses a page that doesn't say where it is.
            ("Referrer-Policy", "strict-origin-when-cross-origin".to_owned()),
            ("X-DNS-Prefetch-Control", "off".to_owned()),
            ("Cache-Control", "no-store".to_owned()),
        ];
        Answer { status: 200, headers, body: html.into_bytes() }
    }
}

/// Answers a request for `path` while the view shows `page`; `range` is the request's `Range`. Anything but the page and its
/// own file is not found.
pub fn answer(page: &Page, path: &str, range: Option<&str>) -> Answer {
    match (page, path) {
        (Page::Media { sound, .. }, PAGE) => {
            let player = if *sound { "audio" } else { "video" };
            let html = shell(&format!("<{player} src=\"{MEDIA}\" controls autoplay></{player}>"));
            Answer::page(html, "default-src 'none'; media-src 'self'; style-src 'unsafe-inline'".to_owned())
        }
        (Page::Media { file, .. }, MEDIA) => media(file, range).unwrap_or_else(|_| Answer::empty(404)),
        (Page::YouTube(id), PAGE) => match youtube(id) {
            Some(address) => {
                let html = shell(&format!(
                    "<iframe src=\"{address}\" allow=\"autoplay; encrypted-media; fullscreen; picture-in-picture\" \
                     referrerpolicy=\"strict-origin-when-cross-origin\" allowfullscreen></iframe>"
                ));
                Answer::page(html, "default-src 'none'; frame-src https://www.youtube.com; style-src 'unsafe-inline'".to_owned())
            }
            None => Answer::empty(404),
        },
        (Page::Html { source, online }, PAGE) => Answer::page(document(source), policy(*online)),
        _ => Answer::empty(404),
    }
}

/// The address of YouTube's player for the video `id`; none for what isn't an id.
pub fn youtube(id: &str) -> Option<String> {
    let plain = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    plain.then(|| format!("https://www.youtube.com/embed/{id}?autoplay=1&rel=0"))
}

/// Whether the view may go to `address` while it shows `page`. `own` is the address the page itself is served at.
pub fn may_go(page: &Page, address: &str, own: &str) -> bool {
    match page {
        Page::Address(_) => address.starts_with("https://") || address.starts_with("http://"),
        Page::YouTube(_) => address.starts_with(own) || address.starts_with("https://www.youtube.com/embed/"),
        // Going elsewhere would carry what the block knows out in the address.
        Page::Media { .. } | Page::Html { .. } => address.starts_with(own),
    }
}

/// A page with one thing filling it.
fn shell(inner: &str) -> String {
    format!(
        "<!doctype html><meta charset=\"utf-8\"><style>html,body{{margin:0;height:100%;background:#000;overflow:hidden}}\
         video,audio,iframe{{display:block;width:100%;height:100%;border:0}}</style>{inner}"
    )
}

/// The person's HTML as a whole page.
fn document(source: &str) -> String {
    let start = source.trim_start().get(..200).unwrap_or(source.trim_start()).to_ascii_lowercase();
    if start.contains("<html") || start.contains("<!doctype") {
        return source.to_owned();
    }
    format!(
        "<!doctype html><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <style>body{{font-family:system-ui,sans-serif;margin:12px}}</style>{source}"
    )
}

/// What a block of HTML may load. The sandbox gives it an origin of its own, so it shares nothing with another page.
fn policy(online: bool) -> String {
    if online {
        "sandbox allow-scripts allow-forms; default-src https: data: blob: 'unsafe-inline' 'unsafe-eval'; connect-src https: wss:".to_owned()
    } else {
        "sandbox allow-scripts allow-forms; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; \
         img-src data: blob:; font-src data:; media-src data: blob:; form-action 'none'; base-uri 'none'; webrtc 'block'"
            .to_owned()
    }
}

/// A part of `file`: the one `range` asks for, or its start.
fn media(file: &Path, range: Option<&str>) -> std::io::Result<Answer> {
    let mut open = File::open(file)?;
    let length = open.metadata()?.len();
    let kind = ("Content-Type", kind_of(file).to_owned());
    let Some((from, to)) = part(range, length) else {
        return Ok(Answer { status: 416, headers: vec![("Content-Range", format!("bytes */{length}"))], body: Vec::new() });
    };
    open.seek(SeekFrom::Start(from))?;
    let mut body = Vec::new();
    open.take(to - from).read_to_end(&mut body)?;
    let last = (from + body.len() as u64).saturating_sub(1);
    let whole = range.is_none() && body.len() as u64 == length;
    let mut headers = vec![kind, ("Accept-Ranges", "bytes".to_owned()), ("Content-Length", body.len().to_string())];
    if !whole {
        headers.push(("Content-Range", format!("bytes {from}-{last}/{length}")));
    }
    Ok(Answer { status: if whole { 200 } else { 206 }, headers, body })
}

/// The bytes a `Range` header asks for, first and one past the last; none when the file has none of them.
fn part(range: Option<&str>, length: u64) -> Option<(u64, u64)> {
    let asked = range.and_then(|r| r.trim().strip_prefix("bytes=")).and_then(|r| r.split(',').next()).unwrap_or("0-");
    let (first, last) = asked.trim().split_once('-')?;
    let (from, to) = match (first.trim().parse::<u64>(), last.trim().parse::<u64>()) {
        (Ok(from), Ok(last)) => (from, last.saturating_add(1).min(length)),
        (Ok(from), Err(_)) => (from, length),
        // The last bytes of the file.
        (Err(_), Ok(tail)) => (length.saturating_sub(tail), length),
        (Err(_), Err(_)) => return None,
    };
    if length == 0 && from == 0 {
        return Some((0, 0));
    }
    (from < to).then(|| (from, to.min(from.saturating_add(MAX_PART))))
}

fn kind_of(file: &Path) -> &'static str {
    let extension = file.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match extension.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header<'a>(answer: &'a Answer, name: &str) -> &'a str {
        answer.headers.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v)
    }

    /// A player reads a long file in parts, to its end, and gets nothing past it.
    #[test]
    fn a_file_is_read_in_the_parts_asked_for() {
        let dir = std::env::temp_dir().join(format!("myapp-web-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("film.mp4");
        let bytes: Vec<u8> = (0..MAX_PART as usize + 1000).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file, &bytes).unwrap();
        let page = Page::Media { file, sound: false };
        let mut read = Vec::new();
        while read.len() < bytes.len() {
            let got = answer(&page, MEDIA, Some(&format!("bytes={}-", read.len())));
            assert_eq!(got.status, 206);
            assert!(!got.body.is_empty());
            read.extend(got.body);
        }
        assert_eq!(read, bytes);
        assert_eq!(answer(&page, MEDIA, Some("bytes=-10")).body, bytes[bytes.len() - 10..]);
        assert_eq!(answer(&page, MEDIA, Some(&format!("bytes={}-", bytes.len()))).status, 416);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Only the page itself and its own file are answered, and a block of HTML can't go or load anywhere.
    #[test]
    fn a_page_reaches_only_what_is_its_own() {
        let html = Page::Html { source: "<b>x</b>".into(), online: false };
        assert_eq!(answer(&html, PAGE, None).status, 200);
        for path in [MEDIA, "/", "/../secret", "/C:/Windows/win.ini"] {
            assert_eq!(answer(&html, path, None).status, 404, "{path}");
        }
        assert!(header(&answer(&html, PAGE, None), "Content-Security-Policy").contains("default-src 'none'"));
        assert!(!may_go(&html, "https://example.com/?stolen", "https://note.localhost/"));
        assert!(may_go(&html, "https://note.localhost/page", "https://note.localhost/"));
        assert!(!may_go(&Page::Address("https://example.com".into()), "file:///etc/passwd", "https://note.localhost/"));
        assert_eq!(youtube("a\"><script>"), None);
    }
}
