//! Keeps the custom (integrated) title bar's undecorated window truly borderless on Windows
//! (#8845, #8793, #9040).
//!
//! winit 0.30 gives an undecorated window the `WS_CAPTION | WS_BORDER` styles and hides the
//! non-client area by spreading the client rect over it (`WM_NCCALCSIZE`). On some systems the
//! desktop compositor still reserves that frame for the window surface: the content is drawn
//! offset by the caption and border, leaving a black bar at the top, while the pointer keeps the
//! un-offset client coordinates, so a click lands above the control that is drawn under it.
//!
//! sibling apps (upstream #2401, #2246) fixed the
//! same symptom the same way: strip `WS_CAPTION`/`WS_BORDER` and have Windows recalculate the
//! frame. winit puts the styles back whenever it changes the window flags (maximize, restore,
//! ...), so the guard runs every frame; once they are gone it only reads the style.
//!
//! Without `WS_CAPTION`, Windows maximizes a window over the whole monitor, and takes it for a full
//! screen one: the taskbar stays behind it. The guard puts a maximized window back on the monitor's
//! work area, and leaves the edge of a taskbar that hides itself uncovered, so the pointer still
//! brings it out.
//!
//! The Windows calls go through safe `winsafe` wrappers; the workspace forbids `unsafe`, and
//! winsafe cannot wrap a raw handle without it, so the window is found among the UI thread's
//! windows by its handle, as `window_placement` does.

use std::sync::Weak;

use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winsafe::{AtomStr, HWND, HwndPlace, POINT, RECT, SIZE, co};

/// A guard that keeps `window` borderless; call it once per frame on the UI thread. `None` when
/// the window's handle is not a Win32 one.
pub(super) fn guard(window: &std::sync::Arc<winit::window::Window>) -> Option<Box<dyn FnMut()>> {
    let RawWindowHandle::Win32(raw) = window.window_handle().ok()?.as_raw() else { return None };
    let target = raw.hwnd.get();
    let root: Weak<winit::window::Window> = std::sync::Arc::downgrade(window);
    let guard = move || {
        // The window is gone once the app is closing.
        let Some(window) = root.upgrade() else { return };
        let full_screen = window.fullscreen().is_some();
        let _ = winsafe::EnumThreadWindows(winsafe::GetCurrentThreadId(), |hwnd| {
            if hwnd.ptr() as isize == target {
                strip(&hwnd);
                if !full_screen {
                    clear_taskbar(&hwnd);
                }
            }
            true
        });
    };
    guard();
    Some(Box::new(guard))
}

/// Removes `WS_CAPTION`/`WS_BORDER` and has Windows recalculate the frame. A no-op once they are
/// gone, so it is cheap to call every frame.
fn strip(hwnd: &HWND) {
    let style = hwnd.style();
    let without = borderless(style);
    if without.raw() == style.raw() {
        return;
    }
    hwnd.set_style(without);
    let _ = hwnd.SetWindowPos(
        HwndPlace::None,
        POINT::new(),
        SIZE::new(),
        co::SWP::FRAMECHANGED | co::SWP::NOMOVE | co::SWP::NOSIZE | co::SWP::NOZORDER | co::SWP::NOACTIVATE,
    );
}

/// Keeps the maximized window `hwnd` off the taskbar; it stays maximized. A no-op once it is.
fn clear_taskbar(hwnd: &HWND) {
    if !hwnd.IsZoomed() || hwnd.IsIconic() {
        return;
    }
    let Ok(monitor) = hwnd.MonitorFromWindow(co::MONITOR::DEFAULTTONEAREST).GetMonitorInfo() else { return };
    let Ok(now) = hwnd.GetWindowRect() else { return };
    let bar = HWND::FindWindow(Some(AtomStr::from_str("Shell_TrayWnd")), None).ok().flatten().and_then(|bar| bar.GetWindowRect().ok());
    let place = maximized_place(sides(monitor.rcMonitor), sides(monitor.rcWork), bar.map(sides));
    if sides(now) == place {
        return;
    }
    let [left, top, right, bottom] = place;
    let _ = hwnd.SetWindowPos(
        HwndPlace::None,
        POINT::with(left, top),
        SIZE::with(right - left, bottom - top),
        co::SWP::FRAMECHANGED | co::SWP::NOZORDER | co::SWP::NOACTIVATE,
    );
}

/// Left, top, right and bottom.
fn sides(rect: RECT) -> [i32; 4] {
    [rect.left, rect.top, rect.right, rect.bottom]
}

/// How much of a taskbar that hides itself stays uncovered, in pixels: what Windows itself leaves on the screen.
const HIDDEN_BAR: i32 = 2;

/// Where a maximized window goes on a monitor: its work area. When nothing is reserved on the monitor but the taskbar
/// `bar` waits hidden past one of its edges, that edge stays free.
fn maximized_place(monitor: [i32; 4], work: [i32; 4], bar: Option<[i32; 4]>) -> [i32; 4] {
    let mut place = work;
    if work != monitor {
        return place;
    }
    let Some(bar) = bar else { return place };
    let beside = |axis: usize| bar[axis] < monitor[axis + 2] && bar[axis + 2] > monitor[axis];
    let near = |a: i32, b: i32| (a - b).abs() <= 2 * HIDDEN_BAR;
    if bar[2] - bar[0] >= bar[3] - bar[1] {
        if beside(0) && near(bar[1], monitor[3]) {
            place[3] -= HIDDEN_BAR;
        } else if beside(0) && near(bar[3], monitor[1]) {
            place[1] += HIDDEN_BAR;
        }
    } else if beside(1) && near(bar[0], monitor[2]) {
        place[2] -= HIDDEN_BAR;
    } else if beside(1) && near(bar[2], monitor[0]) {
        place[0] += HIDDEN_BAR;
    }
    place
}

/// `style` without the OS title bar and frame (`WS_CAPTION`, which already includes `WS_BORDER`).
/// The sizing border (`WS_THICKFRAME`) stays, so edge resizing and Aero snap keep working.
fn borderless(style: co::WS) -> co::WS {
    style & !(co::WS::CAPTION | co::WS::BORDER)
}

#[cfg(test)]
mod tests {
    use super::{borderless, maximized_place};
    use winsafe::co;

    #[test]
    fn the_borderless_style_drops_the_caption_and_border_only() {
        // `WS_CAPTION` is 0x00c0_0000 and already contains `WS_BORDER` (0x0080_0000).
        let decorated = co::WS::CAPTION | co::WS::BORDER | co::WS::SYSMENU | co::WS::THICKFRAME | co::WS::MAXIMIZEBOX | co::WS::MINIMIZEBOX;
        let bare = borderless(decorated);
        assert!(!bare.has(co::WS::CAPTION), "caption gone");
        assert!(!bare.has(co::WS::BORDER), "border gone");
        assert!(bare.has(co::WS::THICKFRAME), "edge resizing kept");
        assert!(bare.has(co::WS::MAXIMIZEBOX) && bare.has(co::WS::SYSMENU), "window buttons kept");
        // Already borderless: unchanged, so the per-frame call does nothing.
        assert_eq!(bare.raw(), borderless(bare).raw());
    }

    #[test]
    fn a_maximized_window_leaves_the_taskbar_alone() {
        let monitor = [0, 0, 1920, 1080];
        let work = [0, 0, 1920, 1032];
        assert_eq!(maximized_place(monitor, work, Some([0, 1032, 1920, 1080])), work, "it ends where the taskbar starts");
        // A taskbar that hides itself reserves nothing; its edge stays within reach.
        let hidden = maximized_place(monitor, monitor, Some([0, 1078, 1920, 1126]));
        assert!(hidden[3] < monitor[3] && hidden[..3] == monitor[..3], "the edge below is free: {hidden:?}");
        // On another monitor the window takes it all.
        let second = [1920, 0, 3840, 1080];
        assert_eq!(maximized_place(second, second, Some([0, 1078, 1920, 1126])), second);
    }
}
