//! The window itself: frame, theme, the maximise button, the toolbar's shape.

use super::*;

/// A window without Windows' own frame. It gets no room for a system shadow either: Shunno draws its
/// own (window_shape.rs), and the window would open that much larger than asked for.
pub(crate) fn frameless(b: WindowBuilder) -> WindowBuilder {
    #[cfg(windows)]
    let b = tao::platform::windows::WindowBuilderExtWindows::with_undecorated_shadow(b, false);
    b.with_decorations(false)
}

/// Non-Overlapping Split Layout:
/// When a drawer/popover is open, `chrome_wv` occupies the top bar + right docked panel `(w - panel_w, CHROME_BAR_HEIGHT, panel_w, content_h)`
/// while the active tab WebView occupies the left viewport `(0, CHROME_BAR_HEIGHT, w - panel_w, content_h)`.
/// Because WebView2 HWNDs never overlap, every button in the menu/downloads panel is 100% clickable AND the live webpage remains visible!
#[cfg(windows)]
/// COLORREF (0x00BBGGRR) used to paint the window's own client area: the resize grip strips
/// around the web views. Unpainted, they show as black lines.
#[cfg(windows)]
pub(crate) static FRAME_COLOR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x00FF_FFFF);

#[cfg(windows)]
pub(crate) fn set_frame_theme(window: &Window, dark: bool) {
    use std::sync::atomic::Ordering;
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::InvalidateRect;
    // Matches --surface in ui_chrome.rs: #ffffff light, #212225 dark.
    let c: u32 = if dark { 0x0025_2221 } else { 0x00FF_FFFF };
    if FRAME_COLOR.swap(c, Ordering::Relaxed) != c {
        unsafe {
            let _ = InvalidateRect(Some(HWND(window.hwnd() as isize as *mut _)), None, true);
        }
    }
    let h = HWND(window.hwnd() as isize as *mut _);
    window_shape::set_colors(h, None, Some(c), is_fullscreen_hwnd(h.0 as isize));
}

#[cfg(not(windows))]
pub(crate) fn set_frame_theme(_window: &Window, _dark: bool) {}

/// Windows "app mode" (Settings > Personalization > Colors): true when apps should be dark.
#[cfg(windows)]
pub(crate) fn system_prefers_dark() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut v: u32 = 1;
    let mut sz = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            windows::core::w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut core::ffi::c_void),
            Some(&mut sz),
        )
    };
    r.is_ok() && v == 0
}

#[cfg(not(windows))]
pub(crate) fn system_prefers_dark() -> bool {
    false
}

/// Windows build number (22000+ is Windows 11, which has Snap Layouts).
#[cfg(windows)]
pub(crate) fn windows_build() -> u32 {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 32];
    let mut sz = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows::core::w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            windows::core::w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut sz),
        )
    };
    if r.is_err() {
        return 0;
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n]).trim().parse().unwrap_or(0)
}

#[cfg(not(windows))]
pub(crate) fn windows_build() -> u32 {
    0
}

/// Windows 11: the maximize button is a real caption button (HTMAXBUTTON), so hovering it shows the
/// system Snap Layouts flyout exactly as in other apps. Windows 10 keeps the web-drawn button.
pub(crate) static SNAP_NATIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Native maximize button: a hole cut in the toolbar web view, hit-tested and painted by the window.
#[derive(Clone, Copy, Default)]
pub(crate) struct MaxButton {
    /// Rectangle in the toolbar web view's host window, physical px.
    pub(crate) rect: (i32, i32, i32, i32),
    pub(crate) bg: u32,
    pub(crate) fg: u32,
    pub(crate) hover_bg: u32,
    pub(crate) radius: i32,
    pub(crate) glyph_px: i32,
    pub(crate) hover: bool,
    pub(crate) pressed: bool,
    pub(crate) active: bool,
    /// Theme cross-fade: colours (bg, fg, hover) fade from `fade_from` to bg/fg/hover_bg over
    /// `fade_ms` from `fade_start` (ms on the system tick), on the curve of the page's fade.
    pub(crate) fade_from: (u32, u32, u32),
    pub(crate) fade_start: u64,
    pub(crate) fade_ms: u32,
    /// Height of the toolbar web view that is visible, physical px (0 = all of it). The view itself
    /// always keeps its full size, so showing or hiding the New Tab page and the popovers never
    /// resizes it (a resize draws an empty frame); a window region clips it instead.
    pub(crate) clip_h: i32,
    /// Vertical tab rail width, physical px (0 = tabs on top): shown under the toolbar on the left.
    pub(crate) rail_w: i32,
    /// The rail while it is widened over the page (pointer over it), physical px; 0 otherwise.
    pub(crate) rail_over: i32,
    /// Only this rectangle (x, y, width, height) shows, with round ends: the full screen notice.
    pub(crate) note: Option<[i32; 4]>,
}

/// Timer that steps the maximize button's theme fade (one per window, on the window itself).
pub(crate) const MAXBTN_FADE_TIMER: usize = 0x5B17;

pub(crate) fn tick_ms() -> u64 {
    #[cfg(windows)]
    unsafe {
        windows::Win32::System::SystemInformation::GetTickCount64()
    }
    #[cfg(not(windows))]
    0
}

/// cubic-bezier(0.32, 0.72, 0, 1): the toolbar's `--ease-fluid` and the theme cross-fade curve.
pub(crate) fn ease_fluid(x: f64) -> f64 {
    let bz = |t: f64, a: f64, b: f64| 3.0 * a * t * (1.0 - t) * (1.0 - t) + 3.0 * b * t * t * (1.0 - t) + t * t * t;
    let x = x.clamp(0.0, 1.0);
    let (mut lo, mut hi, mut t) = (0.0f64, 1.0f64, x);
    for _ in 0..30 {
        t = (lo + hi) / 2.0;
        if bz(t, 0.32, 0.0) < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    bz(t, 0.72, 1.0)
}

/// Blend two COLORREFs: k = 0 gives `a`, 1 gives `b`.
pub(crate) fn mix_colorref(a: u32, b: u32, k: f64) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f64;
    let m = |s: u32| ((ch(a, s) + (ch(b, s) - ch(a, s)) * k).round().clamp(0.0, 255.0) as u32) << s;
    m(0) | m(8) | m(16)
}

impl MaxButton {
    /// Fade progress 0..1 (1 when no fade is running).
    pub(crate) fn fade_progress(&self, now: u64) -> f64 {
        if self.fade_ms == 0 {
            return 1.0;
        }
        ((now.saturating_sub(self.fade_start)) as f64 / self.fade_ms as f64).min(1.0)
    }
    /// The colours to paint now: (bg, fg, hover).
    pub(crate) fn colors_at(&self, now: u64) -> (u32, u32, u32) {
        let p = self.fade_progress(now);
        if p >= 1.0 {
            return (self.bg, self.fg, self.hover_bg);
        }
        let k = ease_fluid(p);
        (
            mix_colorref(self.fade_from.0, self.bg, k),
            mix_colorref(self.fade_from.1, self.fg, k),
            mix_colorref(self.fade_from.2, self.hover_bg, k),
        )
    }
}

/// Each subclassed window's previous window procedure (HWND, procedure).
pub(crate) static ORIG_WNDPROCS: std::sync::Mutex<Vec<(isize, isize)>> = std::sync::Mutex::new(Vec::new());

/// Per browser window (keyed by its HWND): the native maximize button and the toolbar web view's
/// host window (wry's container HWND).
pub(crate) static MAX_BUTTONS: std::sync::Mutex<Vec<(isize, MaxButton, isize)>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn with_max_button<R>(main: isize, f: impl FnOnce(&mut MaxButton) -> R) -> R {
    let mut v = MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
    if !v.iter().any(|e| e.0 == main) {
        v.push((main, MaxButton { glyph_px: 10, ..Default::default() }, 0));
    }
    let e = v.iter_mut().find(|e| e.0 == main).expect("just inserted");
    f(&mut e.1)
}

pub(crate) fn chrome_host_of(main: isize) -> isize {
    MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == main).map(|e| e.2).unwrap_or(0)
}

pub(crate) fn set_chrome_host(main: isize, host: isize) {
    with_max_button(main, |_| ());
    if let Some(e) = MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().find(|e| e.0 == main) {
        e.2 = host;
    }
    apply_max_button_hole(main);
}

/// Shows only the top `h` logical px of the toolbar web view (see `MaxButton::clip_h`).
pub(crate) fn clip_chrome_view(window: &Window, h: f64, rail_w: f64) {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        let main = window.hwnd() as isize;
        let px = (h * window.scale_factor()).round() as i32;
        let rail_px = (rail_w * window.scale_factor()).round() as i32;
        let changed = with_max_button(main, |b| {
            let c = b.clip_h != px || b.rail_w != rail_px;
            b.clip_h = px;
            b.rail_w = rail_px;
            c
        });
        if changed {
            apply_max_button_hole(main);
        }
    }
    #[cfg(not(windows))]
    let _ = (window, h, rail_w);
}

/// Of the toolbar view, only this rectangle shows (`Some(Some(..))`), or nothing yet (`Some(None)`);
/// `None`: as usual.
pub(crate) fn set_fullscreen_note(window: &Window, note: Option<Option<[f64; 4]>>) {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        let main = window.hwnd() as isize;
        let k = window.scale_factor();
        let px = note.map(|r| r.map_or([0; 4], |r| r.map(|v| (v * k).round() as i32)));
        if with_max_button(main, |b| std::mem::replace(&mut b.note, px) != px) {
            apply_max_button_hole(main);
        }
    }
    #[cfg(not(windows))]
    let _ = (window, note);
}

/// Vertical tabs: while the pointer is over the icon rail it widens over the page (titles shown)
/// without moving the page; the toolbar view must then take the mouse in that wider strip.
pub(crate) fn set_rail_overlay(window: &Window, w: f64) {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        let main = window.hwnd() as isize;
        let px = (w * window.scale_factor()).round() as i32;
        let changed = with_max_button(main, |b| {
            let c = b.rail_over != px;
            b.rail_over = px;
            c
        });
        if changed {
            apply_max_button_hole(main);
        }
    }
    #[cfg(not(windows))]
    let _ = (window, w);
}

pub(crate) fn forget_window_native(main: isize) {
    MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| e.0 != main);
    #[cfg(windows)]
    FULLSCREEN_WP.lock().unwrap_or_else(|e| e.into_inner()).retain(|(h, _)| *h != main);
    // A later window may get the same handle value: it must be subclassed afresh.
    ORIG_WNDPROCS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(h, _)| *h != main);
}

/// Parse "#RRGGBB" to COLORREF (0x00BBGGRR).
pub(crate) fn colorref(hex: &str) -> Option<u32> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF))
}

/// Cut the maximize button out of the toolbar web view so the window receives the mouse there.
/// The native maximize button's rectangle in the main window's client coordinates, if active.
#[cfg(windows)]
pub(crate) fn max_button_client_rect(main: windows::Win32::Foundation::HWND) -> Option<windows::Win32::Foundation::RECT> {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::MapWindowPoints;
    let b = with_max_button(main.0 as isize, |b| *b);
    let host = chrome_host_of(main.0 as isize);
    if !b.active || host == 0 || !SNAP_NATIVE.load(Ordering::Relaxed) {
        return None;
    }
    let mut pts = [POINT { x: b.rect.0, y: b.rect.1 }, POINT { x: b.rect.2, y: b.rect.3 }];
    unsafe {
        MapWindowPoints(Some(HWND(host as *mut _)), Some(main), &mut pts);
    }
    Some(RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y })
}

#[cfg(windows)]
pub(crate) fn invalidate_max_button(main: windows::Win32::Foundation::HWND) {
    if let Some(r) = max_button_client_rect(main) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(main), Some(&r), false);
        }
    }
}

/// Paint the native maximize/restore button with Windows' own caption glyphs (Segoe Fluent Icons).
#[cfg(windows)]
pub(crate) fn paint_max_button(main: windows::Win32::Foundation::HWND, hdc: windows::Win32::Graphics::Gdi::HDC) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{
        CreateFontW, CreateRoundRectRgn, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, FillRgn, SelectObject, SetBkMode,
        SetTextColor, ANTIALIASED_QUALITY, DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, TRANSPARENT,
    };
    use windows::Win32::UI::WindowsAndMessaging::IsZoomed;
    let Some(mut r) = max_button_client_rect(main) else { return };
    let b0 = with_max_button(main.0 as isize, |b| *b);
    let (cbg, cfg, chov) = b0.colors_at(tick_ms());
    let b = MaxButton { bg: cbg, fg: cfg, hover_bg: chov, ..b0 };
    unsafe {
        let bg = CreateSolidBrush(COLORREF(b.bg));
        FillRect(hdc, &r, bg);
        let _ = DeleteObject(bg.into());
        if b.hover || b.pressed {
            let c = if b.pressed {
                // A little darker/lighter than hover.
                let mix = |a: u32, b: u32| (a * 3 + b) / 4;
                let (h, f) = (b.hover_bg, b.fg);
                mix(h & 0xFF, f & 0xFF) | (mix((h >> 8) & 0xFF, (f >> 8) & 0xFF) << 8) | (mix((h >> 16) & 0xFF, (f >> 16) & 0xFF) << 16)
            } else {
                b.hover_bg
            };
            let hb = CreateSolidBrush(COLORREF(c));
            let rgn = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, b.radius * 2, b.radius * 2);
            let _ = FillRgn(hdc, rgn, hb);
            let _ = DeleteObject(rgn.into());
            let _ = DeleteObject(hb.into());
        }
        let mut face: Vec<u16> = "Segoe Fluent Icons".encode_utf16().chain(Some(0)).collect();
        let mut font = CreateFontW(-b.glyph_px, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, windows::core::PCWSTR(face.as_ptr()));
        if font.is_invalid() {
            face = "Segoe MDL2 Assets".encode_utf16().chain(Some(0)).collect();
            font = CreateFontW(-b.glyph_px, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, windows::core::PCWSTR(face.as_ptr()));
        }
        let old = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(b.fg));
        // E922 = Maximize, E923 = Restore (the glyphs Windows uses on caption buttons).
        let mut glyph: Vec<u16> = vec![if IsZoomed(main).as_bool() { 0xE923 } else { 0xE922 }];
        DrawTextW(hdc, &mut glyph, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
    }
}

#[cfg(windows)]
pub(crate) fn apply_max_button_hole(main_hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, InvalidateRect, SetWindowRgn, RGN_DIFF, RGN_OR};
    let host = chrome_host_of(main_hwnd);
    if host == 0 {
        return;
    }
    let b = with_max_button(main_hwnd, |b| *b);
    if let Some([x, y, w, h]) = b.note {
        unsafe {
            SetWindowRgn(HWND(host as *mut _), Some(CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, h, h)), true);
        }
        return;
    }
    unsafe {
        let all = CreateRectRgn(0, 0, 32000, if b.clip_h > 0 { b.clip_h } else { 32000 });
        // Vertical tabs: the rail down the left edge is part of the toolbar view too (wider while
        // it is widened over the page).
        let rail = b.rail_w.max(b.rail_over);
        if rail > 0 && b.clip_h > 0 {
            let strip = CreateRectRgn(0, 0, rail, 32000);
            CombineRgn(Some(all), Some(all), Some(strip), RGN_OR);
            let _ = DeleteObject(strip.into());
        }
        if b.active && b.rect.2 > b.rect.0 && b.rect.3 > b.rect.1 {
            let hole = CreateRectRgn(b.rect.0, b.rect.1, b.rect.2, b.rect.3);
            CombineRgn(Some(all), Some(all), Some(hole), RGN_DIFF);
            let _ = DeleteObject(hole.into());
        }
        // The system owns the region after this call. No repaint of the exposed area is requested: a
        // popover closing exposes the page view, which draws itself, and a forced repaint of the
        // parent first filled that area with the frame colour (the flash when a menu closed).
        SetWindowRgn(HWND(host as *mut _), Some(all), false);
        if let Some(r) = max_button_client_rect(HWND(main_hwnd as *mut _)) {
            let _ = InvalidateRect(Some(HWND(main_hwnd as *mut _)), Some(&r), false);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn apply_max_button_hole(_main_hwnd: isize) {}

pub(crate) static FORCE_DARK_AT_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) static THEME_PROXY: std::sync::OnceLock<std::sync::Mutex<EventLoopProxy<AppEvent>>> = std::sync::OnceLock::new();

pub(crate) fn page_theme(dark: bool) -> wry::Theme {
    if dark { wry::Theme::Dark } else { wry::Theme::Light }
}

/// The theme in use, for what shows under a page that has not drawn yet.
pub(crate) static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Apply light/dark everywhere: window frame, pages' preferred colour scheme.
pub(crate) fn apply_theme(window: &Window, tabs: &[BrowserTab], dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
    set_frame_theme(window, dark);
    #[cfg(windows)]
    {
        use wry::WebViewExtWindows;
        let each = |wv: &WebView| {
            let _ = wv.set_theme(page_theme(dark));
        };
        for t in tabs {
            if let Some(wv) = t.webview.get() {
                each(wv);
            }
        }
        PEEK.with(|p| {
            if let Some(k) = p.borrow().as_ref() {
                each(&k.webview);
            }
        });
    }
}

/// Default background shown before a page paints (no white flash in dark mode).
pub(crate) fn page_background(dark: bool) -> (u8, u8, u8, u8) {
    if dark { (0x21, 0x22, 0x25, 255) } else { (255, 255, 255, 255) }
}

/// What shows under a page: the theme's colour until it has drawn something, then white, as in every
/// browser. A page that sets no background counts on that; one with a dark colour scheme gets its dark
/// from the engine.
#[cfg(windows)]
pub(crate) fn page_base(controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller, drawn: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_COLOR, ICoreWebView2Controller2};
    use windows::core::Interface;
    let (r, g, b, a) = page_background(!drawn && DARK.load(Ordering::Relaxed));
    if let Ok(c) = controller.cast::<ICoreWebView2Controller2>() {
        let _ = unsafe { c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: a, R: r, G: g, B: b }) };
    }
}

pub(crate) fn install_native_win32_window_features(window: &Window, chrome_wv: &WebView) {
    use std::sync::atomic::{AtomicIsize, Ordering};
    use tao::platform::windows::WindowExtWindows;
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_COLOR, ICoreWebView2Controller2};
    use windows::core::Interface;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
    use windows::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, CreateIconFromResourceEx, GetClientRect, GetWindowLongW, GetWindowRect, IsZoomed, SendMessageW,
        SetClassLongPtrW, SetWindowLongPtrW, SetWindowLongW, SetWindowPos, GCLP_HICON,
        GCLP_HICONSM, GWL_EXSTYLE, GWL_STYLE, GWLP_WNDPROC, HTBOTTOM, HTBOTTOMLEFT,
        HTBOTTOMRIGHT, HTCLIENT, HTMAXBUTTON, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, ICON_BIG,
        ICON_SMALL, LR_DEFAULTCOLOR, SWP_FRAMECHANGED, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, WM_NCCALCSIZE, WM_NCHITTEST, WM_SETICON, WNDPROC,
        WS_EX_APPWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
    };
    use wry::WebViewExtWindows;

    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    fn orig_wndproc_for(h: isize) -> Option<isize> {
        ORIG_WNDPROCS.lock().ok()?.iter().find(|(x, _)| *x == h).map(|(_, p)| *p)
    }
    let hwnd = HWND(window.hwnd() as isize as *mut _);

    unsafe {

        // 0. Windows 11 rounds at 8 px only; window_shape.rs gives the window its 16 px corners.
        let corner_pref = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&corner_pref) as u32,
        );

        // 1. Enable WS_THICKFRAME + WS_EX_APPWINDOW so borderless window supports mouse resizing & Windows Snap
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let new_style = style | WS_THICKFRAME.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_SYSMENU.0;
        SetWindowLongW(hwnd, GWL_STYLE, new_style as i32);

        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        SetWindowLongW(hwnd, GWL_EXSTYLE, (ex_style | WS_EX_APPWINDOW.0) as i32);

        let _ = SetWindowPos(
            hwnd,
            Some(HWND::default()),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );

        // 2. Window/taskbar icons at the exact sizes Windows asks for at this DPI (32 px at 100%, 40 at
        //    125%, 48 at 150%...). Handing Windows a 48 px icon at 100% made it downscale to a blurry 32.
        {
            use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
            use windows::Win32::UI::WindowsAndMessaging::{SM_CXICON, SM_CXSMICON};
            const ICO_BYTES: &[u8] = include_bytes!("../assets/app.ico");
            let dpi = GetDpiForWindow(hwnd).max(96);
            let entries: Vec<(i32, &[u8])> = (|| {
                let count = u16::from_le_bytes([*ICO_BYTES.get(4)?, *ICO_BYTES.get(5)?]) as usize;
                let mut v = Vec::new();
                for i in 0..count {
                    let e = ICO_BYTES.get(6 + i * 16..6 + i * 16 + 16)?;
                    let w = if e[0] == 0 { 256 } else { e[0] as i32 };
                    let sz = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
                    let off = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
                    v.push((w, ICO_BYTES.get(off..off + sz)?));
                }
                Some(v)
            })()
            .unwrap_or_default();
            // Exact size if present, else the smallest larger one, else the largest.
            let pick = |want: i32| -> Option<(i32, &[u8])> {
                entries.iter().filter(|(w, _)| *w >= want).min_by_key(|(w, _)| *w)
                    .or_else(|| entries.iter().max_by_key(|(w, _)| *w))
                    .map(|(w, b)| (*w, *b))
            };
            for (metric, class_slot, which) in [(SM_CXICON, GCLP_HICON, ICON_BIG), (SM_CXSMICON, GCLP_HICONSM, ICON_SMALL)] {
                let want = GetSystemMetricsForDpi(metric, dpi).max(16);
                if let Some((_, bytes)) = pick(want) {
                    // One icon per size for the whole process: every window (Ctrl+N) reuses it, so
                    // no HICON is created per window and none leaks.
                    static ICONS: std::sync::Mutex<Vec<(i32, isize)>> = std::sync::Mutex::new(Vec::new());
                    let mut cache = ICONS.lock().unwrap_or_else(|e| e.into_inner());
                    let hicon = match cache.iter().find(|(w, _)| *w == want) {
                        Some((_, h)) => Some(*h),
                        None => CreateIconFromResourceEx(bytes, true, 0x00030000, want, want, LR_DEFAULTCOLOR).ok().map(|h| {
                            cache.push((want, h.0 as isize));
                            h.0 as isize
                        }),
                    };
                    if let Some(h) = hicon {
                        SetClassLongPtrW(hwnd, class_slot, h);
                        let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(h)));
                    }
                }
            }
        }


        // 3. Make chrome_wv WebView2 background transparent (A=0) so overlays float cleanly over the live webpage
        let chrome_ctrl = chrome_wv.controller();
        if let Ok(ctrl2) = chrome_ctrl.cast::<ICoreWebView2Controller2>() {
            let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 });
        }

        // 4. Chain custom WndProc for 8-directional borderless mouse resizing
        unsafe extern "system" fn borderless_resize_wndproc(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            match msg {
                0x0047 /* WM_WINDOWPOSCHANGED */ => window_shape::update(hwnd, is_fullscreen_hwnd(hwnd.0 as isize)),
                0x0113 /* WM_TIMER */ if wparam.0 == window_shape::TIMER => {
                    window_shape::timer(hwnd, is_fullscreen_hwnd(hwnd.0 as isize));
                    return LRESULT(0);
                }
                0x0002 /* WM_DESTROY */ => window_shape::detach(hwnd),
                // A window with a region has no frame from the desktop compositor, so Windows would
                // draw the old grey caption and border over ours.
                0x0085 /* WM_NCPAINT */ | 0x00AE | 0x00AF /* draw caption, draw frame */ if window_shape::is_cut(hwnd) => return LRESULT(0),
                0x0086 /* WM_NCACTIVATE */ => {
                    window_shape::set_active(hwnd, wparam.0 != 0, is_fullscreen_hwnd(hwnd.0 as isize));
                }
                // Paint the grip strips in the theme colour (the window class has no background brush).
                0x0014 /* WM_ERASEBKGND */ => return LRESULT(1),
                0x004A /* WM_COPYDATA */ => {
                    if let Some(url) = little::read_copydata(lparam.0) {
                        if let Some(p) = THEME_PROXY.get().and_then(|m| m.lock().ok()) {
                            let _ = p.send_event(AppEvent::ExternalOpen(url));
                        }
                        return LRESULT(1);
                    }
                }
                0x0312 /* WM_HOTKEY */ if wparam.0 as i32 == little::HOTKEY_ID => {
                    // Ctrl+Alt+N opens Little Shunno in the profile used last, whichever process owns the key.
                    let last = BrowserStorage::load_last_profile().unwrap_or_else(|| state::profile_id().to_string());
                    if last != state::profile_id() && little::profile_running(&last) && little::send_to_profile(&last, little::LITTLE_PAYLOAD) {
                        return LRESULT(0);
                    }
                    if let Some(p) = THEME_PROXY.get().and_then(|m| m.lock().ok()) {
                        let _ = p.send_event(AppEvent::LittleOpen(None));
                    }
                    return LRESULT(0);
                }
                0x001A /* WM_SETTINGCHANGE */ => {
                    if lparam.0 != 0 {
                        let s = windows::core::PCWSTR(lparam.0 as *const u16).to_string().unwrap_or_default();
                        if s == "ImmersiveColorSet" {
                            if let Some(p) = THEME_PROXY.get().and_then(|m| m.lock().ok()) {
                                let _ = p.send_event(AppEvent::SystemThemeChanged);
                            }
                        }
                    }
                }
                0x000F /* WM_PAINT */ => {
                    use windows::Win32::Graphics::Gdi::{BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, PAINTSTRUCT};
                    use windows::Win32::Foundation::COLORREF;
                    use windows::Win32::Graphics::Gdi::{BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, SelectObject, SetViewportOrgEx, SRCCOPY};
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    // Drawn off screen and copied in one step: the button never shows a half-painted
                    // state (frame colour, then background, then glyph), which flickered on repaints.
                    let rc = ps.rcPaint;
                    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
                    let mem = CreateCompatibleDC(Some(hdc));
                    let bmp = if w > 0 && h > 0 { CreateCompatibleBitmap(hdc, w, h) } else { Default::default() };
                    let buffered = !mem.is_invalid() && !bmp.is_invalid();
                    let target = if buffered { mem } else { hdc };
                    let old_bmp = if buffered { SelectObject(mem, bmp.into()) } else { Default::default() };
                    if buffered {
                        let _ = SetViewportOrgEx(mem, -rc.left, -rc.top, None);
                    }
                    let brush = CreateSolidBrush(COLORREF(window_shape::under(FRAME_COLOR.load(Ordering::Relaxed), window_shape::dim(hwnd))));
                    FillRect(target, &rc, brush);
                    let _ = DeleteObject(brush.into());
                    paint_max_button(hwnd, target);
                    if buffered {
                        let _ = SetViewportOrgEx(mem, 0, 0, None);
                        let _ = BitBlt(hdc, rc.left, rc.top, w, h, Some(mem), 0, 0, SRCCOPY);
                        SelectObject(mem, old_bmp.into());
                        let _ = DeleteObject(bmp.into());
                    }
                    if !mem.is_invalid() {
                        let _ = DeleteDC(mem);
                    }
                    let _ = EndPaint(hwnd, &ps);
                    return LRESULT(0);
                }
                0x0113 /* WM_TIMER */ if wparam.0 == MAXBTN_FADE_TIMER => {
                    let done = with_max_button(hwnd.0 as isize, |b| {
                        let done = b.fade_progress(tick_ms()) >= 1.0;
                        if done {
                            b.fade_ms = 0;
                        }
                        done
                    });
                    invalidate_max_button(hwnd);
                    if done {
                        let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(hwnd), MAXBTN_FADE_TIMER);
                    }
                    return LRESULT(0);
                }
                // Native maximize button (Windows 11): hover tracking and clicks. Mouse-move still goes
                // to the default handler so Windows can show Snap Layouts.
                0x00A0 /* WM_NCMOUSEMOVE */ => {
                    let over = wparam.0 == HTMAXBUTTON as usize;
                    let changed = with_max_button(hwnd.0 as isize, |b| {
                        let c = b.hover != over;
                        b.hover = over;
                        if !over {
                            b.pressed = false;
                        }
                        c
                    });
                    if over {
                        use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
                        let mut t = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE | TME_NONCLIENT,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut t);
                    }
                    if changed {
                        invalidate_max_button(hwnd);
                    }
                }
                0x02A2 /* WM_NCMOUSELEAVE */ => {
                    with_max_button(hwnd.0 as isize, |b| {
                        b.hover = false;
                        b.pressed = false;
                    });
                    invalidate_max_button(hwnd);
                }
                0x00A1 /* WM_NCLBUTTONDOWN */ | 0x00A3 /* WM_NCLBUTTONDBLCLK */ if wparam.0 == HTMAXBUTTON as usize => {
                    with_max_button(hwnd.0 as isize, |b| b.pressed = true);
                    invalidate_max_button(hwnd);
                    return LRESULT(0);
                }
                0x00A2 /* WM_NCLBUTTONUP */ if wparam.0 == HTMAXBUTTON as usize => {
                    let was_pressed = with_max_button(hwnd.0 as isize, |b| std::mem::replace(&mut b.pressed, false));
                    if was_pressed {
                        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MAXIMIZE, SW_RESTORE};
                        let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE });
                    }
                    invalidate_max_button(hwnd);
                    return LRESULT(0);
                }
                WM_NCCALCSIZE => {
                    if wparam.0 != 0 {
                        // Client area = whole window (custom frame). When maximized, Windows places a
                        // WS_THICKFRAME window ~8 px beyond every monitor edge; inset by the real frame size
                        // for this window's DPI, or the top of the tab strip and the window buttons are clipped.
                        // Not in full screen: there the window must cover the monitor exactly, even if it
                        // was maximized when F11 was pressed.
                        if IsZoomed(hwnd).as_bool() && !is_fullscreen_hwnd(hwnd.0 as isize) {
                            use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
                            use windows::Win32::UI::WindowsAndMessaging::{
                                NCCALCSIZE_PARAMS, SM_CXFRAME, SM_CXPADDEDBORDER, SM_CYFRAME,
                            };
                            let dpi = GetDpiForWindow(hwnd).max(96);
                            let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                            let fx = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + pad;
                            let fy = GetSystemMetricsForDpi(SM_CYFRAME, dpi) + pad;
                            let params = lparam.0 as *mut NCCALCSIZE_PARAMS;
                            if !params.is_null() {
                                let r = &mut (*params).rgrc[0];
                                r.left += fx;
                                r.right -= fx;
                                r.top += fy;
                                r.bottom -= fy;
                            }
                        }
                        return LRESULT(0);
                    }
                }
                WM_NCHITTEST => {
                    if let Some(r) = max_button_client_rect(hwnd) {
                        use windows::Win32::Graphics::Gdi::ScreenToClient;
                        let mut pt = windows::Win32::Foundation::POINT {
                            x: (lparam.0 & 0xFFFF) as i16 as i32,
                            y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                        };
                        let _ = ScreenToClient(hwnd, &mut pt);
                        if pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom {
                            return LRESULT(HTMAXBUTTON as isize);
                        }
                    }
                    if IsZoomed(hwnd).as_bool() {
                        return LRESULT(HTCLIENT as isize);
                    }
                    let x = (lparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let mut rc = RECT::default();
                    if GetWindowRect(hwnd, &mut rc).is_ok() {
                        let border = 8;
                        // The strips beside the arcs belong to the corner: its tip is cut away.
                        let near = if window_shape::is_cut(hwnd) { 28 } else { border };
                        let (near_l, near_r) = (x < rc.left + near, x > rc.right - near);
                        let (near_t, near_b) = (y < rc.top + near, y > rc.bottom - near);
                        let on_left = x >= rc.left && x < rc.left + border;
                        let on_right = x <= rc.right && x > rc.right - border;
                        let on_top = y >= rc.top && y < rc.top + border;
                        let on_bottom = y <= rc.bottom && y > rc.bottom - border;

                        if (on_top && near_l) || (on_left && near_t) { return LRESULT(HTTOPLEFT as isize); }
                        if (on_top && near_r) || (on_right && near_t) { return LRESULT(HTTOPRIGHT as isize); }
                        if (on_bottom && near_l) || (on_left && near_b) { return LRESULT(HTBOTTOMLEFT as isize); }
                        if (on_bottom && near_r) || (on_right && near_b) { return LRESULT(HTBOTTOMRIGHT as isize); }
                        if on_left { return LRESULT(HTLEFT as isize); }
                        if on_right { return LRESULT(HTRIGHT as isize); }
                        if on_top { return LRESULT(HTTOP as isize); }
                        if on_bottom { return LRESULT(HTBOTTOM as isize); }
                        let _ = GetClientRect(hwnd, &mut rc);
                        return LRESULT(HTCLIENT as isize);
                    }
                }
                _ => {}
            }
            // WM_NCACTIVATE with -1: note the change, but do not draw the caption (tao still sees it).
            let lparam = if msg == 0x0086 && window_shape::is_cut(hwnd) { LPARAM(-1) } else { lparam };
            let prev_ptr = orig_wndproc_for(hwnd.0 as isize).unwrap_or_else(|| ORIG_WNDPROC.load(Ordering::Relaxed));
            if prev_ptr != 0 && prev_ptr != borderless_resize_wndproc as *const () as usize as isize {
                let prev_fn: WNDPROC = std::mem::transmute(prev_ptr);
                CallWindowProcW(prev_fn, hwnd, msg, wparam, lparam)
            } else {
                LRESULT(0)
            }
        }

        // Subclass once per window, and remember each window's own previous procedure (never our
        // own: chaining to ourselves would recurse forever).
        let ours = borderless_resize_wndproc as *const () as usize as isize;
        if orig_wndproc_for(hwnd.0 as isize).is_none() {
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours);
            if prev != 0 && prev != ours {
                ORIG_WNDPROC.store(prev, Ordering::Relaxed);
                ORIG_WNDPROCS.lock().unwrap_or_else(|e| e.into_inner()).push((hwnd.0 as isize, prev));
            }
            window_shape::attach(hwnd, FRAME_COLOR.load(Ordering::Relaxed));
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn install_native_win32_window_features(_window: &Window, _chrome_wv: &WebView) {}
