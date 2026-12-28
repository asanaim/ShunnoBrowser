//! Full screen, and windows that snap to a part of the screen.

use super::*;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) enum Note {
    #[default]
    Off,
    /// The toolbar draws it, not on screen yet.
    Drawing,
    On,
}

pub(crate) const EXIT_FULLSCREEN_JS: &str = "document.fullscreenElement&&document.exitFullscreen().catch(()=>{})";

/// Where the notice is, in logical pixels: this wide and high, this far from the top, in the middle
/// (`.fs-note` in ui_chrome.rs).
pub(crate) const FS_NOTE_W: f64 = 400.0;

pub(crate) const FS_NOTE_H: f64 = 44.0;

pub(crate) const FS_NOTE_Y: f64 = 16.0;

thread_local! {
    /// Of the current window (swapped with it).
    pub(crate) static PAGE_FS: std::cell::Cell<PageFs> = const { std::cell::Cell::new(PageFs { tab: None, swapped: false, by_f11: false, note: Note::Off, turn: 0 }) };
}

/// `key`: the window; 0 for Little Shunno.
pub(crate) fn fullscreen_note_later(proxy: &EventLoopProxy<AppEvent>, key: u64, turn: u32, note: Note, ms: u64) {
    let px = proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        let _ = px.send_event(AppEvent::FullscreenNote(key, turn, note));
    });
}

#[cfg(windows)]
pub(crate) fn snap_window_to_fraction(window: &Window, x_f: i32, y_f: i32, w_f: i32, h_f: i32) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, ShowWindow, SWP_NOZORDER, SW_RESTORE};

    let hwnd = HWND(window.hwnd() as isize as *mut _);
    unsafe {
        let _ = ShowWindow(hwnd, SW_RESTORE);
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let work = mi.rcWork;
            let total_w = work.right - work.left;
            let total_h = work.bottom - work.top;
            let nx = work.left + (total_w * x_f) / 1000;
            let ny = work.top + (total_h * y_f) / 1000;
            let nw = (total_w * w_f) / 1000;
            let nh = (total_h * h_f) / 1000;
            let _ = SetWindowPos(hwnd, Some(HWND::default()), nx, ny, nw, nh, SWP_NOZORDER);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn snap_window_to_fraction(_window: &Window, _x_f: i32, _y_f: i32, _w_f: i32, _h_f: i32) {}

/// Windows in full screen, with the placement to restore (also tells WM_NCCALCSIZE not to inset).
#[cfg(windows)]
pub(crate) static FULLSCREEN_WP: std::sync::Mutex<Vec<(isize, windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT)>> = std::sync::Mutex::new(Vec::new());

#[cfg(windows)]
pub(crate) fn is_fullscreen_hwnd(h: isize) -> bool {
    FULLSCREEN_WP.lock().map(|g| g.iter().any(|(x, _)| *x == h)).unwrap_or(false)
}

#[cfg(windows)]
pub(crate) fn apply_native_fullscreen(window: &Window, enable: bool) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, SetWindowPlacement, SetWindowPos, HWND_TOP, SWP_FRAMECHANGED,
        SWP_NOOWNERZORDER, WINDOWPLACEMENT,
    };

    let hwnd = HWND(window.hwnd() as isize as *mut _);

    unsafe {
        if enable {
            let mut wp = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            // Per window: several windows can be full screen and each restores its own placement.
            // fullscreen_motion() may have saved it already, before the window grew.
            let have = is_fullscreen_hwnd(hwnd.0 as isize);
            if !have && GetWindowPlacement(hwnd, &mut wp).is_ok() {
                let mut g = FULLSCREEN_WP.lock().unwrap_or_else(|e| e.into_inner());
                g.push((hwnd.0 as isize, wp));
            }
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let m = mi.rcMonitor;
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    m.left,
                    m.top,
                    m.right - m.left,
                    m.bottom - m.top,
                    SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                );
            }
        } else {
            let saved = {
                let mut g = FULLSCREEN_WP.lock().unwrap_or_else(|e| e.into_inner());
                let at = g.iter().position(|(h, _)| *h == hwnd.0 as isize);
                at.map(|i| g.remove(i).1)
            };
            if let Some(wp) = saved {
                let _ = SetWindowPlacement(hwnd, &wp);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND::default()),
                    0,
                    0,
                    0,
                    0,
                    windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                        | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                        | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                        | SWP_FRAMECHANGED,
                );
            } else {
                window.set_fullscreen(None);
            }
        }
    }
}

/// The window's on-screen rectangle now and where full screen (or leaving it) puts it, for the
/// transition. Entering saves the placement to restore. None when Windows animations are off
/// (Settings > Accessibility > Animation effects) or there is nothing to animate.
#[cfg(windows)]
pub(crate) fn fullscreen_motion(window: &Window, enable: bool) -> Option<(windows::Win32::Foundation::RECT, windows::Win32::Foundation::RECT)> {
    use tao::platform::windows::WindowExtWindows;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, GetWindowRect, SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SW_SHOWMAXIMIZED,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINDOWPLACEMENT,
    };
    let hwnd = HWND(window.hwnd() as isize as *mut _);
    unsafe {
        let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if enable && !is_fullscreen_hwnd(hwnd.0 as isize) && GetWindowPlacement(hwnd, &mut wp).is_ok() {
            FULLSCREEN_WP.lock().unwrap_or_else(|e| e.into_inner()).push((hwnd.0 as isize, wp));
        }
        let mut anim = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut anim as *mut BOOL as *mut core::ffi::c_void), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        if !anim.as_bool() {
            return None;
        }
        let mut from = RECT::default();
        GetWindowRect(hwnd, &mut from).ok()?;
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
            return None;
        }
        let to = if enable {
            mi.rcMonitor
        } else {
            let saved = FULLSCREEN_WP.lock().ok()?.iter().find(|(h, _)| *h == hwnd.0 as isize).map(|(_, w)| *w)?;
            if saved.showCmd == SW_SHOWMAXIMIZED.0 as u32 {
                mi.rcWork
            } else {
                // rcNormalPosition is in work-area coordinates.
                let r = saved.rcNormalPosition;
                let (dx, dy) = (mi.rcWork.left - mi.rcMonitor.left, mi.rcWork.top - mi.rcMonitor.top);
                RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy }
            }
        };
        (from != to && to.right > to.left && to.bottom > to.top).then_some((from, to))
    }
}

/// One frame of the transition: the window at the eased point between `from` and `to`.
/// Curve: fast start, long soft landing, no overshoot (the toolbar's --ease-fluid feel).
#[cfg(windows)]
pub(crate) fn fullscreen_frame(window: &Window, from: windows::Win32::Foundation::RECT, to: windows::Win32::Foundation::RECT, t: f64) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOOWNERZORDER};
    let e = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4);
    let lerp = |a: i32, b: i32| (a as f64 + (b - a) as f64 * e).round() as i32;
    let (l, tp, r, b) = (lerp(from.left, to.left), lerp(from.top, to.top), lerp(from.right, to.right), lerp(from.bottom, to.bottom));
    unsafe {
        let _ = SetWindowPos(HWND(window.hwnd() as isize as *mut _), Some(HWND_TOP), l, tp, r - l, b - tp, SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}

#[cfg(not(windows))]
pub(crate) fn apply_native_fullscreen(window: &Window, enable: bool) {
    window.set_fullscreen(if enable {
        Some(Fullscreen::Borderless(None))
    } else {
        None
    });
}
