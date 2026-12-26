//! The view itself.

use std::path::PathBuf;

use raw_window_handle::HasWindowHandle;
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::http::header::{HeaderMap, HeaderValue, REFERER};
use wry::http::{Response, StatusCode};
use wry::{NewWindowResponse, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder};

use crate::{Page, Place, serve};

/// The scheme the pages are served at. WebView2 has it as `https://<scheme>.localhost`.
const SCHEME: &str = "reader-note";

#[cfg(target_os = "windows")]
const OWN: &str = "https://reader-note.localhost/";
#[cfg(not(target_os = "windows"))]
const OWN: &str = "reader-note://localhost/";

/// Shows one page at a time over the app's window.
pub struct Player {
    // Before `context`: the view goes first.
    view: Option<Shown>,
    context: WebContext,
}

struct Shown {
    view: WebView,
    page: Page,
    place: Place,
    visible: bool,
}

impl Player {
    /// A player whose view keeps its working files in `folder`.
    pub fn new(folder: PathBuf) -> Player {
        Player { view: None, context: WebContext::new(Some(folder)) }
    }

    /// Shows `page` in `place` of `window`; the page already shown only moves.
    ///
    /// # Errors
    /// Why the view didn't start, in the system's words: WebView2 isn't installed, say.
    pub fn show(&mut self, window: &impl HasWindowHandle, page: &Page, place: Place) -> Result<(), String> {
        if let Some(shown) = self.view.as_mut().filter(|shown| shown.page == *page) {
            if shown.place != place {
                shown.view.set_bounds(bounds(place)).map_err(|e| e.to_string())?;
                shown.place = place;
            }
            if !shown.visible {
                shown.view.set_visible(true).map_err(|e| e.to_string())?;
                shown.visible = true;
            }
            return Ok(());
        }
        self.close();
        let view = start(&mut self.context, window, page, place).map_err(|e| e.to_string())?;
        self.view = Some(Shown { view, page: page.clone(), place, visible: true });
        Ok(())
    }

    /// Takes the page out of sight; it goes on playing.
    pub fn hide(&mut self) {
        if let Some(shown) = self.view.as_mut().filter(|shown| shown.visible) {
            match shown.view.set_visible(false) {
                Ok(()) => shown.visible = false,
                Err(error) => log(&error),
            }
        }
    }

    /// Ends the page and gives the keyboard back to the window.
    pub fn close(&mut self) {
        if let Some(shown) = self.view.take()
            && let Err(error) = shown.view.focus_parent()
        {
            log(&error);
        }
    }
}

fn log(error: &wry::Error) {
    log::warn!("the web view of a note: {error}");
}

fn bounds(place: Place) -> Rect {
    Rect { position: PhysicalPosition::new(place.x, place.y).into(), size: PhysicalSize::new(place.width, place.height).into() }
}

fn start(context: &mut WebContext, window: &impl HasWindowHandle, page: &Page, place: Place) -> wry::Result<WebView> {
    let (served, guarded) = (page.clone(), page.clone());
    let builder = WebViewBuilder::new_with_web_context(context)
        .with_bounds(bounds(place))
        .with_incognito(true)
        .with_devtools(false)
        .with_clipboard(false)
        .with_general_autofill_enabled(false)
        .with_autoplay(true)
        .with_navigation_handler(move |address| address == "about:blank" || serve::may_go(&guarded, &address, OWN))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_asynchronous_custom_protocol(SCHEME.to_owned(), move |_, request, responder| {
            let page = served.clone();
            let path = request.uri().path().to_owned();
            let range = request.headers().get("range").and_then(|r| r.to_str().ok()).map(str::to_owned);
            // A slow disk must not hold the window.
            std::thread::spawn(move || responder.respond(response(serve::answer(&page, &path, range.as_deref()))));
        });
    #[cfg(target_os = "windows")]
    let builder = {
        use wry::WebViewBuilderExtWindows as _;
        builder.with_https_scheme(true).with_browser_accelerator_keys(false)
    };
    let builder = match page {
        Page::Address(address) => builder.with_url(address),
        // A scheme of our own is no origin YouTube takes, so there its player is opened by itself, saying where from.
        Page::YouTube(id) if !cfg!(target_os = "windows") => {
            let mut headers = HeaderMap::new();
            headers.insert(REFERER, HeaderValue::from_static("https://reader-note.localhost/"));
            builder.with_url_and_headers(serve::youtube(id).unwrap_or_else(|| "about:blank".to_owned()), headers)
        }
        _ => builder.with_url(format!("{SCHEME}://localhost{}", serve::PAGE)),
    };
    builder.build_as_child(window)
}

fn response(answer: serve::Answer) -> Response<Vec<u8>> {
    let mut response = Response::new(answer.body);
    *response.status_mut() = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::NOT_FOUND);
    for (name, value) in answer.headers {
        if let Ok(value) = HeaderValue::from_str(&value)
            && let Ok(name) = wry::http::HeaderName::from_bytes(name.as_bytes())
        {
            response.headers_mut().insert(name, value);
        }
    }
    response
}
