//! The browser window's own shape: 16 px corners and the shadow around them.
//!
//! Windows 11 rounds a window at 8 px and offers no other size, so the window is cut with a region.
//! A region has hard (stepped) edges, and Windows draws no shadow for a window that has one. Both
//! come from four thin, click-through windows directly behind (one per side; a single one as large as
//! the browser window doubled the cost of resizing): they hold the shadow and the partly covered
//! pixels along the arcs, which makes them smooth. Maximized, snapped and full screen
//! windows are square, as in Windows itself.

/// Corner radius in logical px; `--win-r` in ui_chrome.rs is the same.
pub const RADIUS: f64 = 16.0;
/// How far the shadow reaches, logical px.
const REACH: f64 = 30.0;
/// The shadow is a little lower than the window, logical px.
const DROP: f64 = 7.0;

/// A COLORREF under a black layer of the given strength (0 to 255), as the page's own dimming.
pub fn under(c: u32, dim: u8) -> u32 {
    let k = 255 - dim as u32;
    let ch = |s: u32| ((((c >> s) & 0xFF) * k + 127) / 255) << s;
    ch(0) | ch(8) | ch(16)
}

/// How much of the pixel (x, y) an arc of radius r covers; (0, 0) is the window's own corner.
pub fn coverage(x: i32, y: i32, r: i32) -> f32 {
    let (dx, dy) = (r as f32 - (x as f32 + 0.5), r as f32 - (y as f32 + 0.5));
    if dx <= 0.0 || dy <= 0.0 {
        return 1.0;
    }
    (r as f32 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0)
}

/// For each of the first r rows: how many pixels at the row's end lie outside the window. Partly
/// covered pixels count as outside (the window behind draws them).
pub fn insets(r: i32) -> Vec<i32> {
    (0..r.max(0)).map(|y| (0..r).find(|&x| coverage(x, y, r) >= 0.996).unwrap_or(r)).collect()
}

/// Darkness of the shadow (0 to 1) at a distance from the window's edge, 1 = the edge, 0 = the end.
fn shade(near: f32) -> f32 {
    let n = near.clamp(0.0, 1.0);
    0.30 * n * n * n + 0.05 * n
}

/// The four strips (x, y, width, height) around a `w` by `h` window with margin `m`, from the outer
/// corner of the margin: top and bottom hold the arcs, left and right the straight sides.
pub fn strips(w: i32, h: i32, m: i32, r: i32) -> [(i32, i32, i32, i32); 4] {
    let (tw, side) = (w + 2 * m, h - 2 * r);
    [(0, 0, tw, m + r), (0, m + h - r, tw, m + r), (0, m + r, m, side), (m + w, m + r, m, side)]
}

/// Premultiplied BGRA pixels of one strip: `w` by `h` is the browser window, `m` the margin on every
/// side. Pixels the browser window covers are left as they are. `top` and `bottom` are the colours (0x00BBGGRR) that meet at the corners.
#[allow(clippy::too_many_arguments)]
pub fn halo_pixels(px: &mut [u32], strip: (i32, i32, i32, i32), w: i32, h: i32, m: i32, r: i32, drop: i32, top: u32, bottom: u32, strength: f32) {
    let (ox, oy, sw, sh) = strip;
    if w < 2 * r || h < 2 * r || sw <= 0 || sh <= 0 || px.len() < (sw as usize) * (sh as usize) {
        return;
    }
    let reach = (m - drop).max(1) as f32;
    // Distance outside a rounded rectangle at (0, dy) of the window's size.
    let outside = |x: i32, y: i32, dy: i32| -> f32 {
        let (fx, fy, fr) = (x as f32 + 0.5, (y - dy) as f32 + 0.5, r as f32);
        let ax = (fr - fx).max(fx - (w as f32 - fr)).max(0.0);
        let ay = (fr - fy).max(fy - (h as f32 - fr)).max(0.0);
        (ax * ax + ay * ay).sqrt() - fr
    };
    let ins = insets(r);
    for sy in 0..sh {
        let y = oy + sy - m;
        let row = &mut px[(sy * sw) as usize..((sy + 1) * sw) as usize];
        // What the browser window itself covers is never seen: skip it.
        let hidden = if y < 0 || y >= h { 0..0 } else {
            let i = ins.get(y.min(h - 1 - y) as usize).copied().unwrap_or(0);
            (m + i)..(m + w - i)
        };
        let mut tx = ox;
        while tx < ox + sw {
            if tx == hidden.start && hidden.end > hidden.start {
                tx = hidden.end;
                continue;
            }
            let x = tx - m;
            let mut a = shade(1.0 - outside(x, y, drop).max(0.0) / reach) * strength;
            // A hairline keeps a white window apart from a white one behind it.
            let edge = outside(x, y, 0);
            if edge < 1.0 {
                a = a.max(0.22 * strength.max(0.8) * (1.0 - edge.max(0.0)));
            }
            let (mut b, mut g, mut rd) = (0.0f32, 0.0f32, 0.0f32);
            if x >= 0 && y >= 0 && x < w && y < h {
                let c = coverage(x.min(w - 1 - x), y.min(h - 1 - y), r);
                let col = if y < h / 2 { top } else { bottom };
                (rd, g, b) = ((col & 0xFF) as f32 * c, ((col >> 8) & 0xFF) as f32 * c, ((col >> 16) & 0xFF) as f32 * c);
                a = c + a * (1.0 - c);
            }
            let q = |v: f32| (v + 0.5) as u32;
            row[(tx - ox) as usize] = q(a * 255.0) << 24 | q(rd) << 16 | q(g) << 8 | q(b);
            tx += 1;
        }
    }
}

#[cfg(windows)]
pub use native::*;
#[cfg(windows)]
mod native {
    use super::*;
    use std::cell::RefCell;
    use windows::core::{s, w};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// Timer on the browser window: show the shadow once Windows' own open or restore animation is over.
    pub const TIMER: usize = 0x5B18;
    const SHOW_AFTER_MS: u32 = 230;

    #[derive(Clone, Copy, PartialEq, Default)]
    struct Drawn { w: i32, h: i32, r: i32, top: u32, bottom: u32, active: bool }
    #[derive(Clone, Copy, Default)]
    struct Shape {
        main: isize,
        halo: [isize; 4],
        /// Size and radius of the region in force; radius 0: none.
        cut: (i32, i32, i32),
        drawn: Drawn,
        shown: bool,
        waiting: bool,
        active: bool,
        top: u32,
        bottom: u32,
        /// How dark the page behind a dialog is (0 to 255); the window's edge follows it.
        dim: u8,
    }
    thread_local! { static SHAPES: RefCell<Vec<Shape>> = const { RefCell::new(Vec::new()) }; }
    // No Win32 call is made while the list is borrowed: most of them send messages back to us.
    fn get(main: HWND) -> Option<Shape> {
        SHAPES.with(|s| s.borrow().iter().find(|x| x.main == main.0).copied())
    }
    fn put(main: HWND, f: impl FnOnce(&mut Shape)) {
        SHAPES.with(|s| if let Some(x) = s.borrow_mut().iter_mut().find(|x| x.main == main.0) { f(x) });
    }

    unsafe extern "system" fn halo_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, w, l)
    }
    /// Another virtual desktop: Windows hides ("cloaks") the browser window without a message to it.
    unsafe extern "system" fn on_cloak(_: HWINEVENTHOOK, _event: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
        if object == 0 && get(hwnd).is_some() {
            update(hwnd, false);
        }
    }

    /// Start shaping this window. `top` and `bottom`: the colours at its corners.
    pub fn attach(main: HWND, bottom: u32) {
        if get(main).is_some() || std::env::var_os("SHUNNO_LAB_NOSHAPE").is_some() {
            return;
        }
        unsafe {
            let inst = GetModuleHandleW(None).unwrap_or_default();
            let class = w!("ShunnoWindowShadow");
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                let wc = WNDCLASSW { lpfnWndProc: Some(halo_proc), hInstance: inst.into(), lpszClassName: class, ..Default::default() };
                RegisterClassW(&wc);
                const CLOAKED: u32 = 0x8017;
                const UNCLOAKED: u32 = 0x8018;
                SetWinEventHook(CLOAKED, UNCLOAKED, None, Some(on_cloak), GetCurrentProcessId(), 0, 0 /* WINEVENT_OUTOFCONTEXT */);
            });
            let halo = [(); 4].map(|_| CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, inst, None,
            ).0);
            SHAPES.with(|s| s.borrow_mut().push(Shape { main: main.0, halo, active: true, top: bottom, bottom, ..Default::default() }));
        }
        update(main, false);
    }

    pub fn detach(main: HWND) {
        let s = SHAPES.with(|s| {
            let mut v = s.borrow_mut();
            v.iter().position(|x| x.main == main.0).map(|i| v.remove(i))
        });
        if let Some(s) = s {
            unsafe {
                let _ = KillTimer(main, TIMER);
                for h in s.halo {
                    let _ = DestroyWindow(HWND(h));
                }
            }
        }
    }

    pub fn set_colors(main: HWND, top: Option<u32>, bottom: Option<u32>, fullscreen: bool) {
        put(main, |s| {
            s.top = top.unwrap_or(s.top);
            s.bottom = bottom.unwrap_or(s.bottom);
        });
        update(main, fullscreen);
    }
    pub fn set_dim(main: HWND, dim: u8, fullscreen: bool) {
        put(main, |s| s.dim = dim);
        unsafe { let _ = InvalidateRect(main, None, false); }
        update(main, fullscreen);
    }
    pub fn dim(main: HWND) -> u8 {
        get(main).map_or(0, |s| s.dim)
    }
    pub fn set_active(main: HWND, active: bool, fullscreen: bool) {
        put(main, |s| s.active = active);
        update(main, fullscreen);
    }
    /// The timer ran out: the shadow may appear now.
    pub fn timer(main: HWND, fullscreen: bool) {
        unsafe { let _ = KillTimer(main, TIMER); }
        put(main, |s| { s.waiting = false; s.shown = true; });
        update(main, fullscreen);
    }
    /// The window is cut to our shape now (Windows must not draw its own frame then).
    pub fn is_cut(main: HWND) -> bool {
        get(main).is_some_and(|s| s.cut.2 > 0)
    }

    /// Snapped to a half or a quarter of the screen (Windows 10 1903 and later can tell).
    unsafe fn arranged(h: HWND) -> bool {
        type F = unsafe extern "system" fn(HWND) -> i32;
        static AT: std::sync::OnceLock<Option<F>> = std::sync::OnceLock::new();
        let f = AT.get_or_init(|| {
            let u = GetModuleHandleW(w!("user32.dll")).ok()?;
            GetProcAddress(u, s!("IsWindowArranged")).map(|p| std::mem::transmute::<_, F>(p))
        });
        f.is_some_and(|f| f(h) != 0)
    }

    unsafe fn region(w: i32, h: i32, r: i32) -> HRGN {
        let ins = insets(r);
        let mut rects: Vec<RECT> = Vec::with_capacity(ins.len() * 2 + 1);
        rects.extend(ins.iter().enumerate().map(|(y, &i)| RECT { left: i, top: y as i32, right: w - i, bottom: y as i32 + 1 }));
        rects.push(RECT { left: 0, top: r, right: w, bottom: h - r });
        rects.extend(ins.iter().enumerate().rev().map(|(y, &i)| RECT { left: i, top: h - 1 - y as i32, right: w - i, bottom: h - y as i32 }));
        let head = RGNDATAHEADER {
            dwSize: std::mem::size_of::<RGNDATAHEADER>() as u32,
            iType: 1, // RDH_RECTANGLES
            nCount: rects.len() as u32,
            nRgnSize: 0,
            rcBound: RECT { left: 0, top: 0, right: w, bottom: h },
        };
        // u32 storage: RGNDATA needs 4-byte alignment.
        let bytes = std::mem::size_of::<RGNDATAHEADER>() + rects.len() * std::mem::size_of::<RECT>();
        let mut buf = vec![0u32; bytes.div_ceil(4)];
        let p = buf.as_mut_ptr() as *mut u8;
        std::ptr::copy_nonoverlapping(&head as *const _ as *const u8, p, std::mem::size_of::<RGNDATAHEADER>());
        std::ptr::copy_nonoverlapping(rects.as_ptr() as *const u8, p.add(std::mem::size_of::<RGNDATAHEADER>()), rects.len() * std::mem::size_of::<RECT>());
        ExtCreateRegion(None, bytes as u32, p as *const RGNDATA)
    }

    /// Bring the region and the shadow in line with the window: call after anything about it changed.
    pub fn update(main: HWND, fullscreen: bool) {
        let t = std::time::Instant::now();
        update0(main, fullscreen);
        let us = t.elapsed().as_micros();
        if us > 500 { use std::io::Write; if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("out/shape.txt") { let _ = writeln!(f, "{us} {:?}", PART.with(|p| p.take())); } }
    }
    thread_local! { static PART: std::cell::Cell<[u128;4]> = const { std::cell::Cell::new([0;4]) }; }
    fn add(i: usize, t: std::time::Instant) { PART.with(|p| { let mut a = p.get(); a[i] += t.elapsed().as_micros(); p.set(a); }); }
    pub fn update0(main: HWND, fullscreen: bool) {
        let Some(s) = get(main) else { return };
        unsafe {
            let mut rc = RECT::default();
            if GetWindowRect(main, &mut rc).is_err() {
                return;
            }
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            let scale = GetDpiForWindow(main).max(96) as f64 / 96.0;
            let r = (RADIUS * scale).round() as i32;
            let iconic = IsIconic(main).as_bool();
            let round = !fullscreen && !IsZoomed(main).as_bool() && !arranged(main) && w > 4 * r && h > 4 * r;
            if !iconic {
                let cut = if round { (w, h, r) } else { (0, 0, 0) };
                if cut != s.cut {
                    // Noted first: SetWindowRgn sends the messages that lead back here.
                    put(main, |s| s.cut = cut);
                    // The system owns the region after this call.
                    // Not redrawn by it: that repaints every page view too. Only our own edge is.
                    let t0 = std::time::Instant::now();
                    SetWindowRgn(main, if round { region(w, h, r) } else { HRGN::default() }, false);
                    let _ = InvalidateRect(main, None, false); add(0, t0);
                }
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(main, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
            if !round || iconic || cloaked != 0 || !IsWindowVisible(main).as_bool() {
                if s.waiting {
                    let _ = KillTimer(main, TIMER);
                }
                if s.shown || s.waiting {
                    put(main, |s| { s.shown = false; s.waiting = false; });
                    for h in s.halo {
                        let _ = ShowWindow(HWND(h), SW_HIDE);
                    }
                }
                return;
            }
            if !s.shown {
                if !s.waiting {
                    put(main, |s| s.waiting = true);
                    SetTimer(main, TIMER, SHOW_AFTER_MS, None);
                }
                return;
            }
            let (m, drop) = ((REACH * scale).round() as i32, (DROP * scale).round() as i32);
            let now = Drawn { w, h, r, top: s.top, bottom: under(s.bottom, s.dim), active: s.active };
            let parts = strips(w, h, m, r);
            if now != s.drawn {
                let t1 = std::time::Instant::now();
                let ok = s.halo.iter().zip(parts).all(|(&halo, part)| draw(HWND(halo), &rc, part, m, drop, &now));
                add(1, t1);
                put(main, |s| s.drawn = if ok { now } else { Drawn::default() });
            }
            // All four in one step, directly behind the browser window.
            let t2 = std::time::Instant::now();
            let Ok(mut batch) = BeginDeferWindowPos(4) else { return };
            for (&halo, (x, y, _, _)) in s.halo.iter().zip(parts) {
                let flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
                match DeferWindowPos(batch, HWND(halo), main, rc.left - m + x, rc.top - m + y, 0, 0, flags) {
                    Ok(b) => batch = b,
                    Err(_) => return,
                }
            }
            let _ = EndDeferWindowPos(batch); add(2, t2);
        }
    }

    unsafe fn draw(halo: HWND, rc: &RECT, strip: (i32, i32, i32, i32), m: i32, drop: i32, d: &Drawn) -> bool {
        let size = SIZE { cx: strip.2, cy: strip.3 };
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.cx,
                biHeight: -size.cy, // top row first
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let mut ok = false;
        if let Ok(bmp) = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            if !bits.is_null() {
                // New DIB sections are zeroed: everything not written is transparent.
                let px = std::slice::from_raw_parts_mut(bits as *mut u32, size.cx as usize * size.cy as usize);
                let t3 = std::time::Instant::now();
                halo_pixels(px, strip, d.w, d.h, m, d.r, drop, d.top, d.bottom, if d.active { 1.0 } else { 0.6 });
                add(3, t3);
                let old = SelectObject(mem, bmp);
                let at = POINT { x: rc.left - m + strip.0, y: rc.top - m + strip.1 };
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
                ok = UpdateLayeredWindow(halo, screen, Some(&at), Some(&size), mem, Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA).is_ok();
                SelectObject(mem, old);
            }
            let _ = DeleteObject(bmp);
        }
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        ok
    }
}
