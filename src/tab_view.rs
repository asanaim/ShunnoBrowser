//! What Shunno does with the web view of a tab: opening pages, pausing, clearing, saving.

use super::*;

thread_local! {
    /// Paused tabs that may be unloaded: what the page needs back, and the pages before it.
    pub(crate) static TAB_ANSWERS: std::cell::RefCell<HashMap<usize, (tab_memory::Answer, Vec<String>)>> = std::cell::RefCell::new(HashMap::new());
    /// Set just before a tab is loaded again: the script for its first page (see create_tab_webview).
    pub(crate) static WAKE_SCRIPT: std::cell::RefCell<Option<(usize, String)>> = const { std::cell::RefCell::new(None) };
    /// Its id once installed, so it can be removed after that page.
    pub(crate) static WAKE_IDS: std::cell::RefCell<HashMap<usize, String>> = std::cell::RefCell::new(HashMap::new());
}

/// Pause a hidden tab. First the page is asked what unloading it would lose, because a paused page
/// cannot answer; its earlier pages are noted too.
#[cfg(windows)]
pub(crate) fn pause_tab(webview: &WebView, tab_id: usize) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, ExecuteScriptCompletedHandler, TrySuspendCompletedHandler};
    use windows::core::{Interface, HSTRING};
    use wry::WebViewExtWindows;

    let _ = webview.set_visible(false);
    TAB_ANSWERS.with(|a| a.borrow_mut().remove(&tab_id));
    let Ok(core) = (unsafe { webview.controller().CoreWebView2() }) else { return };
    let core2 = core.clone();
    let answered = ExecuteScriptCompletedHandler::create(Box::new(move |_, raw| {
        let mut source = windows::core::PWSTR::null();
        let at = unsafe { core2.Source(&mut source) }.ok().map(|_| webview2_com::take_pwstr(source)).unwrap_or_default();
        let answer = tab_memory::read_answer(&raw).filter(|a| tab_memory::same_origin(&a.origin, &at));
        let core3 = core2.clone();
        let listed = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, raw| {
            if let Some(a) = answer {
                TAB_ANSWERS.with(|t| t.borrow_mut().insert(tab_id, (a, tab_memory::earlier_pages(&raw))));
            }
            // Refused by WebView2 when the tab has been opened meanwhile.
            if let Ok(c) = core3.cast::<ICoreWebView2_3>() {
                let done = TrySuspendCompletedHandler::create(Box::new(move |_res, _ok| Ok(())));
                unsafe {
                    let _ = c.TrySuspend(&done);
                }
            }
            Ok(())
        }));
        unsafe {
            let _ = core2.CallDevToolsProtocolMethod(&HSTRING::from("Page.getNavigationHistory"), &HSTRING::from("{}"), &listed);
        }
        Ok(())
    }));
    unsafe {
        let probe = tab_memory::PROBE_JS.replace("__SHUNNO_PAGE_KEY__", &page_keys().0).replace("__SHUNNO_PAGE_WORD__", &page_keys().1);
        let _ = core.ExecuteScript(&HSTRING::from(probe), &answered);
    }
}

#[cfg(not(windows))]
pub(crate) fn pause_tab(_webview: &WebView, _tab_id: usize) {}

/// WebView2's memory target: low lets the page's processes drop caches and give memory back.
#[cfg(windows)]
pub(crate) fn set_low_memory(webview: &WebView, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    unsafe {
        if let Ok(c) = webview.controller().CoreWebView2().and_then(|c| c.cast::<ICoreWebView2_19>()) {
            let _ = c.SetMemoryUsageTargetLevel(if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL });
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn set_low_memory(_webview: &WebView, _low: bool) {}

#[cfg(windows)]
pub(crate) fn can_go_back(webview: &WebView) -> bool {
    use wry::WebViewExtWindows;
    let mut can = windows::core::BOOL(0);
    unsafe { webview.controller().CoreWebView2().and_then(|c| c.CanGoBack(&mut can)).is_ok() && can.as_bool() }
}

#[cfg(windows)]
pub(crate) fn can_go_forward(webview: &WebView) -> bool {
    use wry::WebViewExtWindows;
    let mut can = windows::core::BOOL(0);
    unsafe { webview.controller().CoreWebView2().and_then(|c| c.CanGoForward(&mut can)).is_ok() && can.as_bool() }
}

#[cfg(not(windows))]
pub(crate) fn can_go_back(_webview: &WebView) -> bool {
    true
}

#[cfg(not(windows))]
pub(crate) fn can_go_forward(_webview: &WebView) -> bool {
    true
}

/// Forget what belongs to a tab's closed web view; the next one starts clean under the same id.
#[cfg(windows)]
pub(crate) fn forget_tab_view(tab_id: usize) {
    MAIN_NAV.with(|m| m.borrow_mut().remove(&tab_id));
    TAB_NET_POLICY.with(|m| m.borrow_mut().remove(&tab_id));
    TAB_NET_FILTERS.with(|m| m.borrow_mut().remove(&tab_id));
    // The sequence goes on, so an answer still on its way to the old view is not taken for the new one's.
    SCRIPTLETS.with(|m| m.borrow_mut().remove(&tab_id));
    GUARD_IDS.with(|m| if let Some(e) = m.borrow_mut().get_mut(&tab_id) { *e = (e.0 + 1, Vec::new()) });
    TAB_APPLIED.with(|m| m.borrow_mut().remove(&tab_id));
    WAKE_IDS.with(|m| m.borrow_mut().remove(&tab_id));
}

#[cfg(not(windows))]
pub(crate) fn forget_tab_view(_tab_id: usize) {}

/// Install the one-time script of a tab that is loaded again; it goes in before the page opens.
#[cfg(windows)]
pub(crate) fn install_wake_script(wv: &WebView, tab_id: usize) {
    use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
    use wry::WebViewExtWindows;
    let Some((_, script)) = WAKE_SCRIPT.with(|w| w.borrow_mut().take_if(|w| w.0 == tab_id)) else { return };
    let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else { return };
    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, id| {
        WAKE_IDS.with(|m| m.borrow_mut().insert(tab_id, id));
        Ok(())
    }));
    unsafe {
        let _ = core.AddScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(script), &handler);
    }
}

#[cfg(not(windows))]
pub(crate) fn install_wake_script(_wv: &WebView, _tab_id: usize) {}

/// Its page has loaded: the script must not run for the next one.
#[cfg(windows)]
pub(crate) fn remove_wake_script(tab: &BrowserTab) {
    use wry::WebViewExtWindows;
    if let (Some(id), Some(wv)) = (WAKE_IDS.with(|m| m.borrow_mut().remove(&tab.id)), tab.webview.get()) {
        if let Ok(core) = unsafe { wv.controller().CoreWebView2() } {
            unsafe {
                let _ = core.RemoveScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(id));
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn remove_wake_script(_tab: &BrowserTab) {}

/// A download that WebView2 runs itself ends when the web view that started it closes.
#[cfg(windows)]
pub(crate) fn webview_downloads_running() -> bool {
    NATIVE_OPS.with(|o| !o.borrow().is_empty())
}

#[cfg(not(windows))]
pub(crate) fn webview_downloads_running() -> bool {
    false
}

#[cfg(windows)]
pub(crate) fn resume_tab_webview(webview: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows::core::Interface;
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                let _ = core3.Resume();
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn resume_tab_webview(_webview: &WebView) {}

#[cfg(windows)]
pub(crate) fn focus_webview_programmatically(webview: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
    use wry::WebViewExtWindows;
    let ctrl = webview.controller();
    unsafe {
        let _ = ctrl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
}

#[cfg(not(windows))]
pub(crate) fn focus_webview_programmatically(_webview: &WebView) {}

#[cfg(windows)]
pub(crate) fn print_tab_to_pdf(webview: &WebView, page_title: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_7;
    use webview2_com::PrintToPdfCompletedHandler;
    use windows::core::{Interface, PCWSTR};
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        let Ok(core) = controller.CoreWebView2() else { return; };
        let Ok(core7) = core.cast::<ICoreWebView2_7>() else { return; };

        let pdf_dir = BrowserStorage::downloads_root_dir();
        let raw_stem = if page_title.trim().is_empty() || page_title == "New Tab" {
            "shunno_page".to_string()
        } else {
            page_title.trim().chars().take(60).collect::<String>()
        };
        let safe_name = downloader::sanitize_download_filename(&format!("{}_{}.pdf", raw_stem, now_epoch_secs()));
        let out_path = pdf_dir.join(safe_name);
        let out_str = out_path.to_string_lossy().to_string();
        let wide_path: Vec<u16> = out_str.encode_utf16().chain(Some(0)).collect();

        let reveal_path = out_str.clone();
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |res, is_successful| {
            if res.is_ok() && is_successful {
                let _ = Command::new(state::windows_program("explorer.exe"))
                    .args(["/select,", &reveal_path])
                    .spawn();
            }
            Ok(())
        }));

        let _ = core7.PrintToPdf(PCWSTR::from_raw(wide_path.as_ptr()), None, &handler);
    }
}

#[cfg(not(windows))]
pub(crate) fn print_tab_to_pdf(_webview: &WebView, _page_title: &str) {}

#[cfg(windows)]
pub(crate) fn capture_tab_screenshot_to_file(webview: &WebView) {
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        let Ok(core) = controller.CoreWebView2() else { return; };
        let Ok(stream) = CreateStreamOnHGlobal(HGLOBAL::default(), true) else { return; };
        let stream_clone = stream.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |res| {
            if res.is_ok() {
                if let Ok(hglobal) = GetHGlobalFromStream(&stream_clone) {
                    let size = GlobalSize(hglobal);
                    let ptr = GlobalLock(hglobal);
                    if !ptr.is_null() && size > 0 {
                        let bytes = std::slice::from_raw_parts(ptr as *const u8, size).to_vec();
                        let _ = GlobalUnlock(hglobal);
                        let shots_dir = BrowserStorage::downloads_root_dir();
                        // Two shots in the same second must not overwrite each other.
                        let Ok(out_path) = downloader::reserve_unique_path(&shots_dir, &format!("shunno_shot_{}.png", now_epoch_secs())) else {
                            return Ok(());
                        };
                        if fs::write(&out_path, &bytes).is_ok() {
                            let _ = Command::new(state::windows_program("explorer.exe"))
                                .args(["/select,", &out_path.to_string_lossy()])
                                .spawn();
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &handler,
        );
    }
}

#[cfg(not(windows))]
pub(crate) fn capture_tab_screenshot_to_file(_webview: &WebView) {}

/// Collect the cookies WebView2 would send to `url` (HttpOnly included) and deliver them as one
/// Cookie header through `done`, on the UI thread.
#[cfg(windows)]
pub(crate) fn collect_cookie_header(webview: &WebView, url: &str, done: Box<dyn FnOnce(Option<String>) + 'static>) {
    use webview2_com::GetCookiesCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows::core::{Interface, PCWSTR};
    use wry::WebViewExtWindows;
    let done = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
    let fire = {
        let done = done.clone();
        move |v: Option<String>| {
            if let Some(f) = done.borrow_mut().take() {
                f(v);
            }
        }
    };
    unsafe {
        let mgr = webview
            .controller()
            .CoreWebView2()
            .ok()
            .and_then(|c| c.cast::<ICoreWebView2_2>().ok())
            .and_then(|c2| c2.CookieManager().ok());
        let Some(mgr) = mgr else { return fire(None) };
        let wide: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
        let fire_cb = fire.clone();
        let handler = GetCookiesCompletedHandler::create(Box::new(move |res, list| {
            let mut pairs = Vec::new();
            if res.is_ok() {
                if let Some(list) = list {
                    let mut n = 0u32;
                    if list.Count(&mut n).is_ok() {
                        for i in 0..n {
                            if let Ok(c) = list.GetValueAtIndex(i) {
                                let (mut np, mut vp) = (windows::core::PWSTR::null(), windows::core::PWSTR::null());
                                if c.Name(&mut np).is_ok() && c.Value(&mut vp).is_ok() {
                                    let (name, val) = (webview2_com::take_pwstr(np), webview2_com::take_pwstr(vp));
                                    if !name.is_empty() {
                                        pairs.push(format!("{name}={val}"));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            fire_cb(if pairs.is_empty() { None } else { Some(pairs.join("; ")) });
            Ok(())
        }));
        if mgr.GetCookies(PCWSTR::from_raw(wide.as_ptr()), &handler).is_err() {
            fire(None);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn collect_cookie_header(_webview: &WebView, _url: &str, done: Box<dyn FnOnce(Option<String>) + 'static>) {
    done(None);
}

/// Replaces the tab's document with locally generated HTML (warning pages).
#[cfg(windows)]
pub(crate) fn show_html_in_tab(webview: &WebView, html: &str) {
    use windows::core::HSTRING;
    use wry::WebViewExtWindows;
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let _ = core.NavigateToString(&HSTRING::from(html));
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn show_html_in_tab(_webview: &WebView, _html: &str) {}

/// The engine's own word on which page is on screen.
#[cfg(windows)]
pub(crate) fn source_of(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2) -> Option<String> {
    let mut p = windows::core::PWSTR::null();
    unsafe { core.Source(&mut p) }.ok().map(|_| webview2_com::take_pwstr(p))
}

/// The title of the page on screen, if it has one.
#[cfg(windows)]
pub(crate) fn title_of(webview: &WebView) -> Option<String> {
    use wry::WebViewExtWindows;
    let mut p = windows::core::PWSTR::null();
    unsafe { webview.controller().CoreWebView2().and_then(|c| c.DocumentTitle(&mut p)) }.ok()?;
    Some(webview2_com::take_pwstr(p)).filter(|t| !t.trim().is_empty())
}

#[cfg(not(windows))]
pub(crate) fn title_of(_webview: &WebView) -> Option<String> {
    None
}

/// Per-site engine settings that must be real, not cosmetic: JavaScript on/off.
#[cfg(windows)]
pub(crate) fn apply_site_settings(webview: &WebView, policy: &SitePolicy) {
    use wry::WebViewExtWindows;
    unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        if let Ok(settings) = core.Settings() {
            // Page scripts only; Shunno's injected scripts keep running.
            let _ = settings.SetIsScriptEnabled(policy.js_enabled);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn apply_site_settings(_webview: &WebView, _policy: &SitePolicy) {}

/// Applies password autosave and tracking prevention to a tab's WebView2 settings/profile.
#[cfg(windows)]
pub(crate) fn apply_privacy_settings(webview: &WebView, save_passwords: bool, strict_tracking: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Profile3, ICoreWebView2Settings4, ICoreWebView2Settings9, ICoreWebView2_13, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
    };
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        if let Ok(settings) = core.Settings() {
            if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                // Passwords are handled by the Shunno vault (src/passwords.rs); WebView2's own saver
                // would double-prompt and keep a second, unmanageable store.
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
                let _ = s4.SetIsGeneralAutofillEnabled(save_passwords);
            }
            // wry lets every page mark areas that act as the window's title bar. Only Shunno's own
            // toolbar may: a site could move or maximise the window by a click on it.
            if let Ok(s9) = settings.cast::<ICoreWebView2Settings9>() {
                let _ = s9.SetIsNonClientRegionSupportEnabled(false);
            }
        }
        if let Ok(c13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = c13.Profile() {
                if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
                    let level = if strict_tracking {
                        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
                    } else {
                        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
                    };
                    let _ = p3.SetPreferredTrackingPreventionLevel(level);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn apply_privacy_settings(_webview: &WebView, _save_passwords: bool, _strict_tracking: bool) {}

/// The engine keeps a list of visited pages of its own (for coloured links), which no part of
/// Shunno shows. "Clear History" empties it too, with its list of downloads.
#[cfg(windows)]
pub(crate) fn clear_engine_history(webview: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY, COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY};
    clear_engine_data(webview, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY);
}

#[cfg(not(windows))]
pub(crate) fn clear_engine_history(_webview: &WebView) {}

#[cfg(windows)]
pub(crate) fn clear_engine_data(webview: &WebView, kinds: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_BROWSING_DATA_KINDS) {
    use webview2_com::ClearBrowsingDataCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile2, ICoreWebView2_13};
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Ok(c13) = core.cast::<ICoreWebView2_13>() else { return };
        let Ok(p2) = c13.Profile().and_then(|p| p.cast::<ICoreWebView2Profile2>()) else { return };
        let handler = ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
        let _ = p2.ClearBrowsingData(kinds, &handler);
    }
}

/// Deletes every password saved by the built-in password manager (normal profile).
#[cfg(windows)]
pub(crate) fn clear_saved_passwords(webview: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL, COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE};
    clear_engine_data(webview, COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE | COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL);
}

#[cfg(not(windows))]
pub(crate) fn clear_saved_passwords(_webview: &WebView) {}

#[cfg(windows)]
pub(crate) fn clear_httponly_cookies_for_url(webview: &WebView, url: &str) {
    use webview2_com::GetCookiesCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows::core::{Interface, PCWSTR};
    use wry::WebViewExtWindows;

    if !url.starts_with("http") {
        return;
    }
    let controller = webview.controller();
    unsafe {
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
                if let Ok(cookie_mgr) = core2.CookieManager() {
                    let wide_uri: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
                    let mgr_cb = cookie_mgr.clone();
                    let handler = GetCookiesCompletedHandler::create(Box::new(move |res, list| {
                        if res.is_ok() {
                            if let Some(cookie_list) = list {
                                let mut count = 0u32;
                                if cookie_list.Count(&mut count).is_ok() {
                                    for i in 0..count {
                                        if let Ok(c) = cookie_list.GetValueAtIndex(i) {
                                            let _ = mgr_cb.DeleteCookie(&c);
                                        }
                                    }
                                }
                            }
                        }
                        Ok(())
                    }));
                    let _ = cookie_mgr.GetCookies(PCWSTR::from_raw(wide_uri.as_ptr()), &handler);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn clear_httponly_cookies_for_url(_webview: &WebView, _url: &str) {}

pub(crate) fn expand_wildcard_range(line: &str) -> Option<Vec<String>> {
    let open = line.find('[')?;
    let close = line[open + 1..].find(']')? + open + 1;
    let inner = &line[open + 1..close];
    let (s_str, e_str) = inner.split_once('-')?;
    if s_str.is_empty() || e_str.is_empty() || !s_str.chars().all(|c| c.is_ascii_digit()) || !e_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let start: u32 = s_str.parse().ok()?;
    let end: u32 = e_str.parse().ok()?;
    let width = s_str.len();
    let full_m = &line[open..=close];
    let mut out = Vec::new();
    for i in start..=end.min(start.saturating_add(100)) {
        let num = format!("{:0width$}", i, width = width);
        out.push(line.replace(full_m, &num));
    }
    Some(out)
}

#[cfg(windows)]
pub(crate) fn apply_tab_zoom(webview: &WebView, factor: f64) {
    use wry::WebViewExtWindows;
    let _ = webview.zoom(factor);
    let controller = webview.controller();
    unsafe {
        let _ = controller.SetZoomFactor(factor);
    }
}

#[cfg(not(windows))]
pub(crate) fn apply_tab_zoom(webview: &WebView, factor: f64) {
    let _ = webview.zoom(factor);
}

#[cfg(windows)]
pub(crate) fn set_webview_muted(webview: &WebView, muted: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows::core::Interface;
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
                let _ = core8.SetIsMuted(muted);
                return;
            }
        }
    }
    let js = format!("document.querySelectorAll('video,audio').forEach(m => m.muted = {});", muted);
    let _ = webview.evaluate_script(&js);
}

#[cfg(not(windows))]
pub(crate) fn set_webview_muted(webview: &WebView, muted: bool) {
    let js = format!("document.querySelectorAll('video,audio').forEach(m => m.muted = {});", muted);
    let _ = webview.evaluate_script(&js);
}

/// Reads up to `cap` + 1 bytes from a COM stream (a longer stream comes back longer than `cap`).
#[cfg(windows)]
pub(crate) fn read_stream_capped(stream: &windows::Win32::System::Com::IStream, cap: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let mut n = 0u32;
        let hr = unsafe { stream.Read(buf.as_mut_ptr() as *mut core::ffi::c_void, buf.len() as u32, Some(&mut n)) };
        if hr.is_err() || n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
        if out.len() > cap {
            break;
        }
    }
    out
}

/// Back, Forward and Reload as the engine's own. A page can redefine `history.back`, and one that
/// crashed or hangs runs no script.
#[derive(Clone, Copy)]
pub(crate) enum Go {
    Back,
    Forward,
    Reload,
    Stop,
}

#[cfg(windows)]
pub(crate) fn go(webview: &WebView, to: Go) {
    use wry::WebViewExtWindows;
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let _ = match to {
                Go::Back => core.GoBack(),
                Go::Forward => core.GoForward(),
                Go::Reload => core.Reload(),
                Go::Stop => core.Stop(),
            };
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn go(_webview: &WebView, _to: Go) {}

thread_local! {
    /// Per tab: the page asked for last. One that waited for its scriptlets gives way to a later one.
    pub(crate) static ASKED_LAST: std::cell::RefCell<HashMap<usize, u64>> = std::cell::RefCell::new(HashMap::new());
}

/// Opens a page in a tab.
#[cfg(windows)]
pub(crate) fn open_page(wv: &WebView, tab_id: usize, url: &str) {
    use wry::WebViewExtWindows;
    static TURN: AtomicUsize = AtomicUsize::new(1);
    let turn = TURN.fetch_add(1, Ordering::Relaxed) as u64;
    ASKED_LAST.with(|m| m.borrow_mut().insert(tab_id, turn));
    let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else { return };
    let (core2, url2) = (core.clone(), windows::core::HSTRING::from(url));
    with_scriptlets(&core, tab_id, url, move || {
        if ASKED_LAST.with(|m| m.borrow().get(&tab_id) == Some(&turn)) {
            place(tab_id, |p| p.sent());
            let _ = unsafe { core2.Navigate(&url2) };
        }
    });
}

#[cfg(not(windows))]
pub(crate) fn open_page(wv: &WebView, _tab_id: usize, url: &str) {
    let _ = wv.load_url(url);
}

/// The view of a tab, of Little Shunno (`little`, if it is that) or of Peek.
pub(crate) fn with_view(tabs: &[BrowserTab], little: Option<&WebView>, tab_id: usize, f: impl FnOnce(&WebView)) {
    if let Some(wv) = little.or(tabs.iter().find(|t| t.id == tab_id).and_then(|t| t.webview.get())) {
        return f(wv);
    }
    PEEK.with(|p| {
        if let Some(p) = p.borrow().as_ref().filter(|p| p.id == tab_id) {
            f(&p.webview);
        }
    });
}

/// Opens `url` in the place of the page on screen, which leaves the tab's history.
#[cfg(windows)]
pub(crate) fn replace_page(wv: &WebView, tab_id: usize, url: &str) {
    use wry::WebViewExtWindows;
    let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else { return };
    let (core2, js) = (core.clone(), format!("location.replace({})", serde_json::json!(url)));
    with_scriptlets(&core, tab_id, url, move || {
        let done = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { core2.ExecuteScript(&windows::core::HSTRING::from(js), &done) };
    });
}

#[cfg(not(windows))]
pub(crate) fn replace_page(wv: &WebView, _tab_id: usize, url: &str) {
    let _ = wv.load_url(url);
}
