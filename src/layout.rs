//! Where the toolbar and the pages are placed in the window.

use super::*;

/// Window order of the pages and the toolbar view: `pages` from the front to the back, and the
/// toolbar view above all of them. The toolbar view is always on top and shows only the part
/// `clip_chrome_view` leaves, so a popover or the New Tab page is only a change of that part.
#[cfg(windows)]
pub(crate) fn stack_views(chrome_wv: &WebView, pages: &[&WebView]) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    use wry::WebViewExtWindows;
    let hwnd_of = |wv: &WebView| -> Option<HWND> {
        let mut h = HWND::default();
        unsafe { wv.controller().ParentWindow(&mut h).ok().filter(|_| !h.0.is_null()).map(|_| h) }
    };
    let Some(chrome) = hwnd_of(chrome_wv) else { return };
    unsafe {
        for wv in pages.iter().rev() {
            if let Some(h) = hwnd_of(wv) {
                if h.0 != chrome.0 {
                    let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        let _ = SetWindowPos(chrome, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

#[cfg(not(windows))]
pub(crate) fn stack_views(_chrome_wv: &WebView, _pages: &[&WebView]) {}

thread_local! {
    /// What layout_webviews last applied to each tab's web view: (visible, x, y, w, h). Every call
    /// used to resize and hide every tab, tens of window calls per click with many tabs open.
    pub(crate) static TAB_APPLIED: std::cell::RefCell<std::collections::HashMap<usize, (bool, [f64; 4])>> = std::cell::RefCell::new(std::collections::HashMap::new());
    pub(crate) static LAST_SCALE: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    /// Tab ids whose web views layout_webviews left visible.
    pub(crate) static TAB_SHOWN: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The current tab, and the one before it (kept on screen under the current one).
    pub(crate) static TAB_LAST_ACTIVE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    pub(crate) static TAB_WARM_PREV: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// A newly shown tab waiting to be raised over the previous one.
    pub(crate) static TAB_RAISE_PENDING: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The current tab has been brought to the front after its wait (no further wait for it).
    pub(crate) static TAB_RAISE_DONE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The New Tab page (the grown toolbar view) is what is on screen.
    pub(crate) static HOME_SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The tab switching state of one window. The six thread locals above hold the current window's;
/// they are swapped with the window (a second window must not see or disturb the first one's).
#[derive(Default)]
pub(crate) struct TabFlow {
    pub(crate) shown: Vec<usize>,
    pub(crate) last_active: Option<usize>,
    pub(crate) warm_prev: Option<usize>,
    pub(crate) raise_pending: Option<usize>,
    pub(crate) raise_done: Option<usize>,
    pub(crate) home_shown: bool,
    /// The bounds layout_webviews last applied to this window's tabs.
    pub(crate) applied: std::collections::HashMap<usize, (bool, [f64; 4])>,
}

/// Installs `new` as the current window's tab switching state and returns what it replaces.
pub(crate) fn swap_tab_flow(new: TabFlow) -> TabFlow {
    TabFlow {
        shown: TAB_SHOWN.with(|c| std::mem::replace(&mut *c.borrow_mut(), new.shown)),
        last_active: TAB_LAST_ACTIVE.with(|c| c.replace(new.last_active)),
        warm_prev: TAB_WARM_PREV.with(|c| c.replace(new.warm_prev)),
        raise_pending: TAB_RAISE_PENDING.with(|c| c.replace(new.raise_pending)),
        raise_done: TAB_RAISE_DONE.with(|c| c.replace(new.raise_done)),
        home_shown: HOME_SHOWN.with(|c| c.replace(new.home_shown)),
        applied: TAB_APPLIED.with(|c| std::mem::replace(&mut *c.borrow_mut(), new.applied)),
    }
}

pub(crate) fn layout_webviews(
    window: &Window,
    chrome_wv: &WebView,
    tabs: &[BrowserTab],
    active_idx: usize,
    split_idx: Option<usize>,
    drawer_open: bool,
    engine_menu_open: bool,
    palette_open: bool,
    is_fs: bool,
) {
    // Windows makes a minimised window tiny, and says so (Resized). The pages keep their size: laid
    // out anew they would be in a small box in the corner when it comes back. That is Resized again.
    if window.is_minimized() {
        return;
    }
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    // The real window size, never a larger one: a floor here pushed the toolbar view past the
    // window edge (controls cut off, right edge unreachable). The window's own minimum is
    // MIN_WINDOW_W by MIN_WINDOW_H.
    let w = size.width.max(1.0);
    let h = size.height.max(1.0);
    let is_max = window.is_maximized() || is_fs;
    let grip = if is_max { 0.0 } else { 3.0 };

    let top_bar_h = if is_fs { 0.0 } else { chrome_bar_height() };
    // Vertical tabs: the rail takes the left edge under the toolbar; pages start after it.
    let rail_w = if is_fs { 0.0 } else { vtabs_width().min((w - grip * 2.0 - 200.0).max(0.0)) };
    let inner_w = (w - grip * 2.0).max(1.0);
    let inner_h = (h - grip).max(200.0);
    let content_h = (inner_h - top_bar_h).max(80.0);

    let solo = PAGE_FS.with(|c| c.get());
    let valid_split = split_idx.filter(|&s| s < tabs.len() && s != active_idx && solo.tab.is_none());
    let is_home = valid_split.is_none()
        && tabs
            .get(active_idx)
            .map(|t| t.url == "shunno://newtab")
            .unwrap_or(true);

    let overlay_active = drawer_open || engine_menu_open || palette_open || SHEET_OPEN.with(|c| c.get()) || (peek_open() && !is_fs);

    // No blank frames between pages (as Chrome does). A web view that has just been shown, or just
    // grown, draws an empty frame first; that frame was the flash when switching tabs and opening a
    // New Tab. So whatever is on screen stays on top until what replaces it has had time to draw
    // (70 ms), then the order changes. The tab you came from also stays drawn under the current one,
    // so switching back is only a change of order.
    let active_id = tabs.get(active_idx).map(|t| t.id);
    let shown_before = TAB_SHOWN.with(|v| v.borrow().clone());
    let home_was_shown = HOME_SHOWN.with(|c| c.get());
    let last = TAB_LAST_ACTIVE.with(|c| c.get());
    if let Some(aid) = active_id {
        if last != Some(aid) {
            TAB_WARM_PREV.with(|c| c.set(last));
            TAB_LAST_ACTIVE.with(|c| c.set(Some(aid)));
            TAB_RAISE_DONE.with(|c| c.set(None));
        }
    }
    let raised = active_id.is_some() && TAB_RAISE_DONE.with(|c| c.get()) == active_id;
    let page_tab = |i: usize| tabs.get(i).is_some_and(|t| t.url != "shunno://newtab");
    // The page that was on top before this change (if it is still open).
    let prev_idx = TAB_WARM_PREV
        .with(|c| c.get())
        .and_then(|pid| tabs.iter().position(|t| t.id == pid))
        .filter(|&pi| pi != active_idx && page_tab(pi));
    let single = valid_split.is_none() && !is_fs;
    // A page to New Tab: the New Tab page (the toolbar view, grown) draws under the page first.
    let wait_home = single
        && is_home
        && !raised
        && !home_was_shown
        && prev_idx.is_some_and(|pi| shown_before.contains(&tabs[pi].id));
    // New Tab to a page: the page draws under the New Tab page first.
    let wait_leave_home = single
        && !is_home
        && !raised
        && home_was_shown
        && page_tab(active_idx)
        && active_id.is_some_and(|aid| !shown_before.contains(&aid));
    // A page to another page.
    let wait_page = single
        && !is_home
        && !raised
        && !home_was_shown
        && page_tab(active_idx)
        && active_id.is_some_and(|aid| !shown_before.contains(&aid) || TAB_RAISE_PENDING.with(|c| c.get()) == Some(aid))
        && prev_idx.is_some_and(|pi| shown_before.contains(&tabs[pi].id));
    let waiting = wait_home || wait_leave_home || wait_page;

    let chrome_h = if is_fs {
        if is_home { inner_h } else { 0.0 }
    } else if overlay_active || (is_home && !wait_home) || wait_leave_home {
        inner_h
    } else {
        top_bar_h
    };

    // Order matters to avoid a flash of the bare window: when the chrome grows (New Tab page, popovers),
    // cover the page first and hide it after; when it shrinks, show the page first and shrink after.
    let apply_chrome = || {
        let note = is_fs && !is_home && solo.note != Note::Off;
        set_fullscreen_note(window, note.then(|| (solo.note == Note::On).then_some([(inner_w - FS_NOTE_W) / 2.0, FS_NOTE_Y, FS_NOTE_W, FS_NOTE_H])));
        let _ = chrome_wv.set_visible(!is_fs || is_home || note);
        // The toolbar view never changes size; only the part of it that shows does.
        let _ = chrome_wv.set_bounds(Rect {
            position: LogicalPosition::new(grip, 0.0).into(),
            size: LogicalSize::new(inner_w, inner_h).into(),
        });
        clip_chrome_view(window, chrome_h, rail_w);
    };
    let last_h = CHROME_LAST_H.with(|c| c.replace(chrome_h));
    let chrome_grows = chrome_h >= last_h;
    if chrome_grows {
        apply_chrome();
    }

    // Full-width webpage (zero splitting): Menu & Downloads float over the live webpage at 10% transparency.
    let web_w = (inner_w - rail_w).max(1.0);
    let web_x = grip + rail_w;

    let mut placements: Vec<(usize, f64, f64)> = Vec::new(); // (tab index, x, width) of visible tabs
    if let Some(s_idx) = valid_split {
        let half_w = ((web_w - 2.0) / 2.0).max(100.0);
        if page_tab(active_idx) {
            placements.push((active_idx, web_x, half_w));
        }
        if page_tab(s_idx) {
            placements.push((s_idx, web_x + half_w + 2.0, half_w));
        }
    } else {
        if page_tab(active_idx) {
            placements.push((active_idx, web_x, web_w));
        }
        // The previous page stays drawn underneath (only one page wide, never in full screen).
        if let Some(pi) = prev_idx {
            if !is_fs && (!is_home || wait_home) {
                placements.push((pi, web_x, web_w));
            }
        }
    }
    // Bounds are logical, so a move to a monitor with another scale factor keeps them equal while
    // the physical size changes: the cache is only valid for the scale factor it was filled at.
    let scale = window.scale_factor();
    if LAST_SCALE.with(|c| c.replace(scale)) != scale {
        TAB_APPLIED.with(|m| m.borrow_mut().clear());
    }
    TAB_APPLIED.with(|m| {
        let mut m = m.borrow_mut();
        m.retain(|id, _| tabs.iter().any(|t| t.id == *id));
        for &(idx, x, pw) in &placements {
            let tab = &tabs[idx];
            let want = (true, [x, top_bar_h, pw, content_h]);
            if m.get(&tab.id) != Some(&want) {
                let _ = tab.webview.set_bounds(Rect {
                    position: LogicalPosition::new(x, top_bar_h).into(),
                    size: LogicalSize::new(pw, content_h).into(),
                });
                let _ = tab.webview.set_visible(true);
                m.insert(tab.id, want);
            }
        }
        // A hidden tab is only hidden, once; it gets its size when it is shown.
        for (idx, tab) in tabs.iter().enumerate() {
            if placements.iter().any(|p| p.0 == idx) {
                continue;
            }
            if m.get(&tab.id).map(|e| e.0) != Some(false) {
                let _ = tab.webview.set_visible(false);
                m.insert(tab.id, (false, [0.0; 4]));
            }
        }
    });
    TAB_SHOWN.with(|v| *v.borrow_mut() = placements.iter().map(|p| tabs[p.0].id).collect());
    if !chrome_grows {
        apply_chrome();
    }

    if waiting {
        if let Some(aid) = active_id {
            if TAB_RAISE_PENDING.with(|c| c.replace(Some(aid))) != Some(aid) {
                if wait_leave_home {
                    // The toolbar keeps drawing the New Tab page over the page meanwhile.
                    let _ = chrome_wv.evaluate_script("window.__holdHome && window.__holdHome(90)");
                }
                if let Some(px) = THEME_PROXY.get().and_then(|m| m.lock().ok().map(|p| p.clone())) {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(70));
                        let _ = px.send_event(AppEvent::RaiseTab(aid));
                    });
                }
            }
        }
    } else {
        TAB_RAISE_PENDING.with(|c| c.set(None));
    }
    HOME_SHOWN.with(|c| c.set(if waiting { home_was_shown } else { is_home && !is_fs }));

    // Stacking: the toolbar view on top; the page the user should see in front of the one it replaces.
    if !is_fs {
        let cur = tabs.get(active_idx).filter(|_| page_tab(active_idx)).and_then(|t| t.webview.get());
        let prev = prev_idx.and_then(|pi| tabs[pi].webview.get());
        let mut order: Vec<&WebView> = Vec::new();
        if wait_home || wait_page {
            // The page on screen stays in front until its replacement has drawn.
            order.extend(prev);
            order.extend(cur);
        } else {
            order.extend(cur);
            order.extend(prev);
        }
        stack_views(chrome_wv, &order);
    }

    if is_fs && solo.note == Note::On {
        bring_webview_to_top(chrome_wv);
    }

    // Peek sits above everything, inset in the content area; the chrome draws the frame and backdrop.
    PEEK.with(|p| {
        if let Some(peek) = p.borrow().as_ref() {
            if is_fs {
                let _ = peek.webview.set_visible(false);
                return;
            }
            let side = (web_w * 0.07).clamp(24.0, 140.0);
            let header = 46.0;
            let x = web_x + side;
            let y = top_bar_h + 14.0 + header;
            let pw = (web_w - side * 2.0).max(200.0);
            let ph = (inner_h - y - 18.0).max(120.0);
            PEEK_RECT.with(|r| r.set([x - grip, y, pw, ph])); // as the toolbar page counts, which starts at the grip
            let _ = peek.webview.set_bounds(Rect {
                position: LogicalPosition::new(x, y).into(),
                size: LogicalSize::new(pw, ph).into(),
            });
            let _ = peek.webview.set_visible(true);
            bring_webview_to_top(&peek.webview);
        }
    });
}

#[cfg(windows)]
pub(crate) fn bring_webview_to_top(wv: &WebView) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    use wry::WebViewExtWindows;
    unsafe {
        let mut h = HWND::default();
        if wv.controller().ParentWindow(&mut h).is_ok() && !h.0.is_null() {
            let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn bring_webview_to_top(_wv: &WebView) {}
