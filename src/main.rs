#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocker;
mod downloader;
mod extensions;
mod https_guard;
mod importer;
mod passwords;
mod permissions;
mod little;
mod updater;
mod sanitizer;
mod crashlog;
mod scriptlets;
mod secure_dns;
mod state;
mod ui_chrome;
mod userscripts;
mod tab_memory;
mod window_shape;

use downloader::{DownloadTask, EnqueueOutcome, NativeDownloadEngine, StreamProbeResult};
use rand::Rng;
use sanitizer::{extract_host, sanitize_url};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{ElementState, Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::keyboard::KeyCode;
use tao::window::Fullscreen;
use tao::window::{Icon, Window, WindowBuilder};
use userscripts::{list_user_scripts, load_approved_user_scripts, user_scripts_dir, UserScriptInfo};
use wry::{Rect, WebContext, WebView, WebViewBuilder};

use state::{
    BookmarkEntry, BrowserStorage, GlobalSettings, HistoryEntry, SavedTab, SearchEngine,
    SitePolicy, APP_VERSION,
};

const CHROME_BAR_HEIGHT: f64 = 112.0;
/// Smallest browser window. Below this the toolbar can no longer show its buttons.
const MIN_WINDOW_W: f64 = 420.0;
const MIN_WINDOW_H: f64 = 320.0;

/// Actual toolbar height reported by the chrome UI (`CHROME_H:`), as f64 bits. The bookmarks bar is
/// shown only on the New Tab page, and the maximized tab strip is taller, so the height varies.
static CHROME_BAR_H_BITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x405C_0000_0000_0000); // 112.0
/// Width of the vertical tab rail in logical px (0 = tabs on top), reported by the chrome UI
/// (`VTABS_W:`). Pages start right of it. A setting for all windows, so one value.
static VTABS_W: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Rail width from the chrome UI: 0 (off) to 400. While the rail opens or closes the UI sends one
/// width per frame (48 to 232 and back) so the pages move with it.
fn vtabs_width_ok(w: u32) -> u32 {
    w.min(400)
}

/// Arc-style Peek: one floating preview web view above the active tab. Lives on the UI thread.
struct Peek {
    id: usize,
    webview: WebView,
    incognito: bool,
}
thread_local! {
    static CHROME_LAST_H: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    static PEEK: std::cell::RefCell<Option<Peek>> = const { std::cell::RefCell::new(None) };
    /// Last laid-out Peek rectangle (x, y, w, h) in logical px, for the chrome UI's frame.
    static PEEK_RECT: std::cell::Cell<[f64; 4]> = const { std::cell::Cell::new([0.0; 4]) };
}
fn peek_open() -> bool {
    PEEK.with(|p| p.borrow().is_some())
}
fn peek_id() -> Option<usize> {
    PEEK.with(|p| p.borrow().as_ref().map(|k| k.id))
}
fn close_peek() -> bool {
    PEEK.with(|p| p.borrow_mut().take()).is_some()
}

#[derive(Serialize)]
struct PeekView {
    url: String,
    rect: [f64; 4],
}

/// Active search engine name, for the right-click menu label (updated with every chrome state push).
fn search_engine_label() -> &'static std::sync::Mutex<String> {
    static L: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();
    L.get_or_init(|| std::sync::Mutex::new(String::from("the web")))
}

/// Run `js` in the content web view with this id (a tab or the Peek).
fn eval_in_tab(tabs: &[BrowserTab], tab_id: usize, js: &str) {
    if let Some(t) = tabs.iter().find(|t| t.id == tab_id) {
        let _ = t.webview.evaluate_script(js);
    } else {
        PEEK.with(|p| {
            if let Some(k) = p.borrow().as_ref().filter(|k| k.id == tab_id) {
                let _ = k.webview.evaluate_script(js);
            }
        });
    }
}

/// Is this content web view (a tab of this window, or the Peek) private?
fn is_private_view(tabs: &[BrowserTab], id: usize) -> bool {
    match tabs.iter().find(|t| t.id == id) {
        Some(t) => t.incognito,
        None => PEEK.with(|p| p.borrow().as_ref().is_some_and(|k| k.id == id && k.incognito)),
    }
}

/// Current origin of a content web view (from the engine, not from page-supplied data), and whether it is private.
fn tab_origin(tabs: &[BrowserTab], tab_id: usize) -> Option<(String, bool)> {
    let (url, private) = match tabs.iter().find(|t| t.id == tab_id) {
        Some(t) => (t.webview.url().ok()?, t.incognito),
        None => PEEK.with(|p| p.borrow().as_ref().filter(|k| k.id == tab_id).and_then(|k| Some((k.webview.url().ok()?, k.incognito))))?,
    };
    Some((passwords::origin_of(&url)?, private))
}

thread_local! {
    /// Each tab's site icon (PNG data URL) for the tab strip, by tab id.
    static FAVICONS: std::cell::RefCell<HashMap<usize, String>> = std::cell::RefCell::new(HashMap::new());
}
thread_local! {
    /// A question sheet (Add Bookmark, Rename, Delete?) is open in the focused window's toolbar.
    static SHEET_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
thread_local! {
    /// One-line note shown at the top of the Menu (e.g. after "Set as Default Browser").
    static MENU_NOTE: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

// ---------------------------------------------------------------- Tab groups
thread_local! {
    static GROUPS: std::cell::RefCell<Vec<state::TabGroup>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Tab id → group id.
    static TAB_GROUP: std::cell::RefCell<HashMap<usize, u32>> = std::cell::RefCell::new(HashMap::new());
}
fn tab_group(tab_id: usize) -> Option<u32> {
    TAB_GROUP.with(|m| m.borrow().get(&tab_id).copied())
}
fn set_tab_group(tab_id: usize, g: Option<u32>) {
    TAB_GROUP.with(|m| {
        let mut m = m.borrow_mut();
        match g {
            Some(g) => m.insert(tab_id, g),
            None => m.remove(&tab_id),
        };
    });
}
fn group_mut<R>(gid: u32, f: impl FnOnce(&mut state::TabGroup) -> R) -> Option<R> {
    GROUPS.with(|g| g.borrow_mut().iter_mut().find(|x| x.id == gid).map(f))
}
/// Groups that still have tabs (others are dropped), saved when that changes anything.
fn live_groups(tabs: &[BrowserTab]) -> Vec<state::TabGroup> {
    GROUPS.with(|g| {
        let mut g = g.borrow_mut();
        let before = g.len();
        let others = OTHER_TAB_IDS.with(|o| o.borrow().clone());
        let alive = |x: &state::TabGroup| tabs.iter().map(|t| t.id).chain(others.iter().copied()).any(|id| tab_group(id) == Some(x.id));
        if RESTORES_PENDING.with(|r| r.get()) > 0 {
            // Windows still being rebuilt hold tabs of these groups: show, but do not forget, them.
            return g.iter().filter(|x| alive(x)).cloned().collect();
        }
        g.retain(alive);
        if g.len() != before {
            BrowserStorage::save_tab_groups(&g);
        }
        g.clone()
    })
}
fn save_groups() {
    GROUPS.with(|g| BrowserStorage::save_tab_groups(&g.borrow()));
}
/// Make every group's tabs contiguous, keeping the active and split tabs selected.
fn regroup_tabs(tabs: &mut Vec<BrowserTab>, active: &mut usize, split: &mut Option<usize>) {
    let order = state::group_contiguous_order(&tabs.iter().map(|t| tab_group(t.id)).collect::<Vec<_>>());
    if order.iter().enumerate().all(|(i, &j)| i == j) {
        return;
    }
    let active_id = tabs.get(*active).map(|t| t.id);
    let split_id = split.and_then(|i| tabs.get(i)).map(|t| t.id);
    let mut slots: Vec<Option<BrowserTab>> = std::mem::take(tabs).into_iter().map(Some).collect();
    *tabs = order.into_iter().filter_map(|j| slots[j].take()).collect();
    if let Some(id) = active_id {
        *active = tabs.iter().position(|t| t.id == id).unwrap_or(0);
    }
    *split = split_id.and_then(|id| tabs.iter().position(|t| t.id == id));
}
/// Put tab `i` into group `gid` right after the group's last tab.
fn move_into_group(tabs: &mut Vec<BrowserTab>, i: usize, gid: u32, active: &mut usize, split: &mut Option<usize>) {
    if i >= tabs.len() {
        return;
    }
    set_tab_group(tabs[i].id, Some(gid));
    let active_id = tabs.get(*active).map(|t| t.id);
    let split_id = split.and_then(|k| tabs.get(k)).map(|t| t.id);
    let t = tabs.remove(i);
    let at = tabs.iter().rposition(|x| tab_group(x.id) == Some(gid)).map(|k| k + 1).unwrap_or(i.min(tabs.len()));
    tabs.insert(at, t);
    if let Some(aid) = active_id {
        *active = tabs.iter().position(|t| t.id == aid).unwrap_or(0);
    }
    *split = split_id.and_then(|sid| tabs.iter().position(|t| t.id == sid));
    regroup_tabs(tabs, active, split);
}

/// Reader (Safari-style): Mozilla Readability + Shunno's reader UI, injected only when opened.
const READABILITY_JS: &str = include_str!("../assets/js/readability.min.js");
const READER_JS: &str = include_str!("../assets/js/reader.js");

fn build_reader_script(prefs_json: &str) -> String {
    let prefs = state::valid_reader_prefs(prefs_json).unwrap_or_else(|| "{}".to_string());
    // One closure: Readability and the reader stay private to it.
    format!(
        "(function(){{\"use strict\";var module;\n{}\n{}\n}})();",
        READABILITY_JS,
        READER_JS
            .replace("__SHUNNO_READER_PREFS__", &prefs)
            .replace("__SHUNNO_PAGE_KEY__", &page_keys().0)
            .replace("__SHUNNO_PAGE_WORD__", &page_keys().1)
    )
}

thread_local! {
    /// Tabs whose current page looks like an article (shows the Reader button).
    static READER_AVAILABLE: std::cell::RefCell<std::collections::HashSet<usize>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

/// Permission requests held open (WebView2 deferral) until the user or a saved decision answers.
#[cfg(windows)]
struct PendingPermission {
    id: u64,
    tab_id: usize,
    origin: String,
    kind: &'static str,
    private: bool,
    asked: Asked,
}
#[cfg(windows)]
enum Asked {
    /// WebView2 waits for the answer.
    Engine(
        webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2PermissionRequestedEventArgs,
        webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Deferral,
    ),
    /// A pop-up that was refused; allowed, its address opens in a tab.
    Popup(String),
}
#[cfg(windows)]
thread_local! {
    static PERM_PENDING: std::cell::RefCell<Vec<PendingPermission>> = const { std::cell::RefCell::new(Vec::new()) };
}
static PERM_NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A window a page asked for (window.open, a link to a new tab). The page's script waits until the
/// deferral is completed, which dropping this does, whatever happened to the request.
#[cfg(windows)]
struct NewWindow {
    id: u64,
    url: String,
    clicked: bool,
    /// Asked for with Ctrl held: the page stays in front.
    behind: bool,
    args: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2NewWindowRequestedEventArgs,
    deferral: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Deferral,
}
#[cfg(windows)]
impl Drop for NewWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}
#[cfg(windows)]
thread_local! {
    static NEW_WINDOWS: std::cell::RefCell<Vec<NewWindow>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The window that the tab being made now (create_tab_webview) is for.
    static ADOPT_WINDOW: std::cell::RefCell<Option<NewWindow>> = const { std::cell::RefCell::new(None) };
}
thread_local! {
    /// A page's link was clicked with the middle button or with Ctrl: (tab, when).
    static OPEN_BEHIND: std::cell::Cell<Option<(usize, std::time::Instant)>> = const { std::cell::Cell::new(None) };
    /// Tab -> the tab whose page opened it: where the user goes back to when it closes itself.
    static OPENERS: std::cell::RefCell<HashMap<usize, usize>> = std::cell::RefCell::new(HashMap::new());
    /// Where the user goes back to when he closes the tab in front.
    static CAME_FROM: std::cell::RefCell<state::CameFrom> = std::cell::RefCell::new(state::CameFrom::default());
}

#[cfg(windows)]
fn permission_key(kind: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PERMISSION_KIND) -> &'static str {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "location",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "sensors",
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "downloads",
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "files",
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "fonts",
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "midi",
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "windows",
        COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => "autoplay",
        _ => "other",
    }
}

/// Answer a held request. Saves the decision when asked to and the tab is not private. Returns a
/// pop-up that may open now: (the tab that wanted it, its address).
#[cfg(windows)]
fn answer_permission(id: u64, decision: permissions::Decision, remember: bool) -> Option<(usize, String)> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DENY};
    let Some(p) = PERM_PENDING.with(|q| {
        let mut q = q.borrow_mut();
        q.iter().position(|p| p.id == id).map(|i| q.remove(i))
    }) else {
        return None;
    };
    let allow = decision == permissions::Decision::Allow;
    if let Asked::Engine(args, deferral) = &p.asked {
        unsafe {
            let _ = args.SetState(if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY });
            let _ = deferral.Complete();
        }
    }
    if remember && !p.private && p.kind != "other" {
        if let Ok(mut st) = permissions::global().lock() {
            st.set(&p.origin, p.kind, decision);
            permissions::save(&st);
        }
    }
    match p.asked {
        Asked::Popup(url) if allow && url.starts_with("http") => Some((p.tab_id, url)),
        _ => None,
    }
}
#[cfg(not(windows))]
fn answer_permission(_id: u64, _decision: permissions::Decision, _remember: bool) -> Option<(usize, String)> {
    None
}

/// Refuse requests whose page is gone: tab closed, or navigated to another site.
#[cfg(windows)]
fn sweep_permissions(tabs: &[BrowserTab], extra_live: &[usize]) {
    let stale: Vec<u64> = PERM_PENDING.with(|q| {
        q.borrow()
            .iter()
            .filter(|p| match tabs.iter().find(|t| t.id == p.tab_id) {
                Some(t) => t.webview.url().ok().and_then(|u| passwords::origin_of(&u)).as_deref() != Some(p.origin.as_str()),
                None => {
                    !extra_live.contains(&p.tab_id)
                        && peek_id() != Some(p.tab_id)
                        && !OTHER_TAB_IDS.with(|o| o.borrow().contains(&p.tab_id))
                }
            })
            .map(|p| p.id)
            .collect()
    });
    for id in stale {
        answer_permission(id, permissions::Decision::Block, false);
    }
}
#[cfg(not(windows))]
fn sweep_permissions(_tabs: &[BrowserTab], _extra_live: &[usize]) {}

/// The oldest request waiting from one web view.
#[cfg(windows)]
fn pending_prompt(tab_id: usize) -> Option<permissions::PromptView> {
    PERM_PENDING.with(|q| {
        q.borrow().iter().find(|p| p.tab_id == tab_id).map(|p| {
            let (label, icon) = permissions::label(p.kind);
            permissions::PromptView {
                id: p.id,
                origin: p.origin.clone(),
                host: url::Url::parse(&p.origin).ok().and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string())).unwrap_or_default(),
                kind: p.kind.to_string(),
                label,
                icon,
                private: p.private,
            }
        })
    })
}
#[cfg(not(windows))]
fn pending_prompt(_tab_id: usize) -> Option<permissions::PromptView> {
    None
}

/// The request to show in the main toolbar: from an open Peek (it sits in front), else the visible tab.
fn permission_prompt(active_tab_id: Option<usize>) -> Option<permissions::PromptView> {
    peek_id().or(active_tab_id).and_then(pending_prompt)
}

thread_local! {
    /// A group just made from the tab menu: the toolbar opens its name field once.
    static NEW_GROUP_TO_NAME: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}
/// "Shunno Browser" for the default profile, "Shunno Browser · Work" for others.
fn window_title_for_profile(list: &[state::Profile]) -> String {
    let me = state::profile_id();
    match list.iter().find(|p| p.id == me) {
        Some(p) if me != state::DEFAULT_PROFILE => format!("Shunno Browser \u{00b7} {}", p.name),
        _ => "Shunno Browser".to_string(),
    }
}

// ---------------------------------------------------------------- Extensions (WebView2 profile)
thread_local! {
    static EXTENSIONS: std::cell::RefCell<Vec<extensions::Entry>> = const { std::cell::RefCell::new(Vec::new()) };
    static EXT_NOTICE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
fn ext_profile(wv: &WebView) -> Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile7> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile7, ICoreWebView2_13};
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    unsafe {
        let core = wv.controller().CoreWebView2().ok()?;
        let c13: ICoreWebView2_13 = core.cast().ok()?;
        c13.Profile().ok()?.cast::<ICoreWebView2Profile7>().ok()
    }
}

const EXT_UNSUPPORTED: &str = "Extensions need a newer Microsoft Edge WebView2 Runtime. Update it from Windows Update or microsoft.com/edge/webview2, then restart Shunno.";

/// Ask WebView2 for the installed extensions; the answer arrives as ExtensionsListed.
#[cfg(windows)]
fn ext_refresh(wv: &WebView, proxy: EventLoopProxy<AppEvent>) {
    use webview2_com::ProfileGetBrowserExtensionsCompletedHandler;
    let Some(prof) = ext_profile(wv) else {
        let _ = proxy.send_event(AppEvent::ExtensionsListed(Vec::new()));
        return;
    };
    let p2 = proxy.clone();
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |res, list| {
        let mut out = Vec::new();
        if let (Ok(()), Some(list)) = (res, list) {
            unsafe {
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    if let Ok(e) = list.GetValueAtIndex(i) {
                        let mut id = windows::core::PWSTR::null();
                        let mut name = windows::core::PWSTR::null();
                        let mut on = windows::Win32::Foundation::BOOL::default();
                        let _ = e.Id(&mut id);
                        let _ = e.Name(&mut name);
                        let _ = e.IsEnabled(&mut on);
                        out.push((webview2_com::take_pwstr(id), webview2_com::take_pwstr(name), on.as_bool()));
                    }
                }
            }
        }
        let _ = p2.send_event(AppEvent::ExtensionsListed(out));
        Ok(())
    }));
    unsafe {
        let _ = prof.GetBrowserExtensions(&h);
    }
}
#[cfg(not(windows))]
fn ext_refresh(_wv: &WebView, proxy: EventLoopProxy<AppEvent>) {
    let _ = proxy.send_event(AppEvent::ExtensionsListed(Vec::new()));
}

/// Install Shunno's copy at `dir`. On failure the copy is deleted.
#[cfg(windows)]
fn ext_install(wv: &WebView, proxy: EventLoopProxy<AppEvent>, dir: std::path::PathBuf, meta: extensions::Meta) {
    use webview2_com::ProfileAddBrowserExtensionCompletedHandler;
    let Some(prof) = ext_profile(wv) else {
        extensions::delete_copy(&dir.to_string_lossy());
        let _ = proxy.send_event(AppEvent::ExtensionNotice(EXT_UNSUPPORTED.into()));
        return;
    };
    let p2 = proxy.clone();
    let d2 = dir.clone();
    let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |res, ext| {
        match (res, ext) {
            (Ok(()), Some(e)) => {
                let mut id = windows::core::PWSTR::null();
                unsafe {
                    let _ = e.Id(&mut id);
                }
                let id = webview2_com::take_pwstr(id);
                let mut reg = extensions::load_registry();
                let name = meta.name.clone();
                let new_path = meta.path.clone();
                // Re-adding an installed extension: the previous copy is no longer used.
                if let Some(old) = reg.insert(id, meta) {
                    if let Some(n) = old.next {
                        extensions::delete_copy(&n.path);
                    }
                    if old.path != new_path {
                        extensions::delete_copy(&old.path);
                    }
                }
                extensions::save_registry(&reg);
                let _ = p2.send_event(AppEvent::ExtensionNotice(format!("Added {name}.")));
            }
            (r, _) => {
                extensions::delete_copy(&d2.to_string_lossy());
                let why = r.err().map(|e| e.message().to_string()).filter(|m| !m.is_empty()).unwrap_or_else(|| "unknown error".into());
                let _ = p2.send_event(AppEvent::ExtensionNotice(format!("WebView2 could not install it: {why}")));
            }
        }
        let _ = p2.send_event(AppEvent::ChromeIpc("EXT_REFRESH".into()));
        Ok(())
    }));
    let path = windows::core::HSTRING::from(dir.as_os_str());
    unsafe {
        if prof.AddBrowserExtension(&path, &h).is_err() {
            extensions::delete_copy(&dir.to_string_lossy());
            let _ = proxy.send_event(AppEvent::ExtensionNotice(EXT_UNSUPPORTED.into()));
        }
    }
}
#[cfg(not(windows))]
fn ext_install(_wv: &WebView, _proxy: EventLoopProxy<AppEvent>, _dir: std::path::PathBuf, _meta: extensions::Meta) {}

/// Enable, disable or remove one installed extension by id.
#[cfg(windows)]
fn ext_change(wv: &WebView, proxy: EventLoopProxy<AppEvent>, id: String, action: &'static str) {
    use webview2_com::{BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler};
    let Some(prof) = ext_profile(wv) else { return };
    let p2 = proxy.clone();
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |res, list| {
        let (Ok(()), Some(list)) = (res, list) else { return Ok(()) };
        unsafe {
            let mut n = 0u32;
            let _ = list.Count(&mut n);
            for i in 0..n {
                let Ok(e) = list.GetValueAtIndex(i) else { continue };
                let mut eid = windows::core::PWSTR::null();
                let _ = e.Id(&mut eid);
                if webview2_com::take_pwstr(eid) != id {
                    continue;
                }
                let p3 = p2.clone();
                match action {
                    "remove" => {
                        let id2 = id.clone();
                        let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
                            if r.is_ok() {
                                let mut reg = extensions::load_registry();
                                if let Some(m) = reg.remove(&id2) {
                                    if let Some(n) = &m.next {
                                        extensions::delete_copy(&n.path);
                                    }
                                    extensions::delete_copy(&m.path);
                                    let _ = p3.send_event(AppEvent::ExtensionNotice(format!("Removed {}.", m.name)));
                                }
                                extensions::save_registry(&reg);
                            }
                            let _ = p3.send_event(AppEvent::ChromeIpc("EXT_REFRESH".into()));
                            Ok(())
                        }));
                        let _ = e.Remove(&done);
                    }
                    on => {
                        let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_r| {
                            let _ = p3.send_event(AppEvent::ChromeIpc("EXT_REFRESH".into()));
                            Ok(())
                        }));
                        let _ = e.Enable(windows::Win32::Foundation::BOOL::from(on == "enable"), &done);
                    }
                }
                break;
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = prof.GetBrowserExtensions(&h);
    }
}
#[cfg(not(windows))]
fn ext_change(_wv: &WebView, _proxy: EventLoopProxy<AppEvent>, _id: String, _action: &'static str) {}

fn vtabs_width() -> f64 {
    VTABS_W.load(std::sync::atomic::Ordering::Relaxed) as f64
}
fn chrome_bar_height() -> f64 {
    f64::from_bits(CHROME_BAR_H_BITS.load(std::sync::atomic::Ordering::Relaxed))
}
const MOBILE_UA: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
/// Pages of History every toolbar update carries (the palette shows 20). The History panel asks for
/// all of it when it opens (HISTORY_GET).
const HISTORY_IN_STATE: usize = 60;
const CONTENT_GUARD_JS: &str = include_str!("../assets/js/content_guard.min.js");

enum AppEvent {
    /// A site asked for a permission (id in PERM_PENDING).
    PermissionRequest(u64),
    /// Another launch of Shunno handed over a link ("" = just bring the window forward).
    ExternalOpen(String),
    /// Open (or focus) Little Shunno, optionally at a URL.
    LittleOpen(Option<String>),
    /// Message from Little Shunno's toolbar.
    LittleIpc(String),
    /// A page started a download in WebView2; Shunno may take it over (see probe_takeover).
    TakeoverCandidate { native_id: u64, tab_id: usize, url: String, file_name: String, total: Option<u64> },
    /// Cookies collected for a takeover candidate; probe next.
    TakeoverCookies { native_id: u64, url: String, referer: Option<String>, cookie: Option<String>, file_name: String, total: Option<u64> },
    /// Probe answered: Some(total) means Shunno's engine can fetch it with the same result.
    TakeoverDecision { native_id: u64, url: String, referer: Option<String>, cookie: Option<String>, file_name: String, ok: bool },
    /// A browser shortcut pressed while a page had focus (see page_shortcut_id).
    PageShortcut(usize, &'static str),
    /// Windows switched between light and dark app mode.
    SystemThemeChanged,
    /// Windows Hello answer for a Passwords panel action: (action, credential id, verified, hello unavailable).
    PwAuthorized(&'static str, u64, bool, bool),
    /// Right-click → Search <engine> for the selected text (source tab id, raw selection).
    SearchSelection(usize, String),
    /// Right-click → Hide Element on Page (tab id): start the element picker at the clicked element.
    StartPicker(usize),
    /// A tab shown under the previous one has had time to draw: put it on top.
    RaiseTab(usize),
    ImportDone(Result<(String, Vec<BookmarkEntry>, Vec<HistoryEntry>), String>),
    ChromeIpc(String),
    /// Toolbar message from a specific browser window (its key); handled as ChromeIpc there.
    ChromeIpcW(u64, String),
    /// WebView2's installed extensions: (id, name, enabled).
    ExtensionsListed(Vec<(String, String, bool)>),
    /// A line for the Extensions panel (added, removed, or why it failed).
    ExtensionNotice(String),
    /// A web store extension was downloaded and unpacked: install it (UI thread).
    ExtStoreReady(Result<(std::path::PathBuf, extensions::Meta), String>),
    /// An extension's store was asked at this time, and had this newer version.
    ExtensionChecked(String, u64, Option<extensions::Next>),
    /// Session restore: open another window with these tabs.
    RestoreWindow(Vec<SavedTab>),
    /// A message of the page script: (tab, address of the page that sent it, text).
    ContentIpc(usize, String, String),
    /// "Download ... with Shunno" from a page's context menu: (tab id, url).
    DownloadIntercepted(usize, String),
    NativeDownloadStarted {
        id: u64,
        tab_id: usize,
        url: String,
        file_name: String,
        saved_path: String,
        total_bytes: i64,
    },
    NativeDownloadProgress {
        id: u64,
        received: u64,
        total: i64,
        speed_bps: u64,
    },
    NativeDownloadFinished {
        id: u64,
        ok: bool,
        final_path: Option<String>,
        err_msg: Option<String>,
    },
    /// WebView2 download paused by the user, or interrupted but resumable.
    NativeDownloadPaused {
        id: u64,
        reason: Option<String>,
    },
    /// Raised by the native ad filter. Never derived from page-supplied IPC text.
    AdBlocked,
    /// HTTPS-Only: load this (upgraded) URL in the tab.
    NavigateTab(usize, String),
    /// HTTPS-Only: show the "not secure" warning for this http URL.
    /// Warn about this http address. True: over the engine's error page.
    HttpsInterstitial(usize, String, bool),
    /// "Continue" on that warning.
    LeaveWarning(usize, String),
    /// A top-level navigation finished: (tab, success, cancelled).
    NavigationDone(usize, bool, bool),
    DownloadWithCookies {
        url: String,
        threads: usize,
        referer: Option<String>,
        cookie: Option<String>,
        private: bool,
        dup_mode: &'static str,
        delay_secs: Option<u64>,
        open_drawer: bool,
    },
    /// (opener tab id, url)
    NewWindowBlockedOrOpened(usize, String),
    /// A page wants a window (id in NEW_WINDOWS, opener tab id).
    NewWindow(u64, usize),
    /// A page that was opened by another closed itself (window.close).
    CloseSelf(usize),
    /// The web engine's main process ended: every web view, the toolbar's too, is dead.
    EngineGone,
    /// The process behind the toolbar of this window (key) ended.
    ToolbarGone(u64),
    /// Started again after EngineGone: tell the user.
    AfterCrash,
    /// The visits of the last seconds go into the history file.
    SaveHistory,
    /// What waits for these scriptlets (tab, `Scriptlets::seq`) has waited long enough.
    ScriptletsLate(usize, u64),
    NativeStreamCaptured(usize, String, String, String),
    StreamSizeResolved(usize, StreamProbeResult),
    TabAudioChanged(usize, bool),
    /// The page's icon changed: a PNG data URL, or "" when the page has none.
    TabFavicon(usize, String),
    TabTitleChanged(usize, String),
    /// Something about a tab's address or its loading has changed: (tab, the engine's address).
    TabUrlChanged(usize, String),
    /// The page the user asked for in this tab should have started to load by now.
    NotStarted(usize),
    TabZoomChanged(usize, f64),
    /// F11, in this view (None: in a toolbar).
    ToggleFullscreen(Option<usize>),
    /// An element of this tab's page (a video) has filled the page's view, or left it again.
    PageFullscreen(usize, bool),
    /// The next step of the notice about it, in the window with this key.
    FullscreenNote(u64, u32, Note),
    SleepCheck,
    RefreshChrome,
    /// Send the toolbar of this window (key) the state that page events changed since the last one.
    FlushChrome(u64),
}

struct BrowserTab {
    id: usize,
    title: String,
    url: String,
    incognito: bool,
    pinned: bool,
    playing_audio: bool,
    muted: bool,
    reader_active: bool,
    sleeping: bool,
    last_active_secs: u64,
    zoom: f64,
    /// Told to use little memory while out of sight.
    low_memory: bool,
    /// Pages before the ones in the web view's own history: that history ends when a tab is unloaded.
    past: Vec<String>,
    webview: TabView,
}

/// A tab's web view, or none while the tab is unloaded. The calls below do nothing then.
struct TabView(Option<WebView>);

impl TabView {
    fn get(&self) -> Option<&WebView> {
        self.0.as_ref()
    }
    fn evaluate_script(&self, js: &str) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.evaluate_script(js))
    }
    fn load_url(&self, url: &str) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.load_url(url))
    }
    fn set_visible(&self, on: bool) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.set_visible(on))
    }
    fn set_bounds(&self, b: Rect) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.set_bounds(b))
    }
    fn url(&self) -> wry::Result<String> {
        self.0.as_ref().map_or(Ok(String::new()), |w| w.url())
    }
}

/// A tab of the last session. Its page is loaded when the tab is first shown, so a session of forty
/// tabs starts as fast as one.
fn restored_tab(id: usize, t: SavedTab, zoom: f64) -> BrowserTab {
    let title = Some(t.title).filter(|x| !x.is_empty()).unwrap_or_else(|| extract_host(&t.url));
    BrowserTab {
        id,
        title,
        url: t.url,
        incognito: false,
        pinned: t.pinned,
        playing_audio: false,
        muted: false,
        reader_active: false,
        sleeping: false,
        last_active_secs: now_epoch_secs(),
        zoom,
        low_memory: false,
        past: Vec::new(),
        webview: TabView(None),
    }
}

/// A browser window that is not the one the event loop is working on right now. The loop works on
/// one window at a time (its locals: `window`, `chrome_wv`, `tabs`, ...); an event for another
/// window swaps that window's state in first.
struct ParkedWindow {
    key: u64,
    // Fields drop in this order: web views before the window that hosts them.
    peek: Option<Peek>,
    tabs: Vec<BrowserTab>,
    chrome_wv: WebView,
    window: Window,
    active_tab_idx: usize,
    split_tab_idx: Option<usize>,
    drawer_open: bool,
    engine_menu_open: bool,
    palette_open: bool,
    is_fullscreen: bool,
    find_current: usize,
    find_total: usize,
    site_data_cleared: bool,
    chrome_last_h: f64,
    /// Per window: a sheet open in one window must not stretch another window's toolbar view,
    /// and each window measures its own toolbar height.
    sheet_open: bool,
    chrome_bar_h: f64,
    peek_rect: [f64; 4],
    tab_flow: TabFlow,
    page_fs: PageFs,
}

/// A page that fills the screen (a video's own button, not F11).
#[derive(Clone, Copy, Default)]
struct PageFs {
    tab: Option<usize>,
    /// It was the right half of a split; the halves were exchanged for it.
    swapped: bool,
    /// The window was full screen before (F11), and stays so afterwards.
    by_f11: bool,
    note: Note,
    /// Counts the notices, so that an old timer does not end a new one.
    turn: u32,
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Note {
    #[default]
    Off,
    /// The toolbar draws it, not on screen yet.
    Drawing,
    On,
}
const EXIT_FULLSCREEN_JS: &str = "document.fullscreenElement&&document.exitFullscreen().catch(()=>{})";
/// Where the notice is, in logical pixels: this wide and high, this far from the top, in the middle
/// (`.fs-note` in ui_chrome.rs).
const FS_NOTE_W: f64 = 400.0;
const FS_NOTE_H: f64 = 44.0;
const FS_NOTE_Y: f64 = 16.0;
thread_local! {
    /// Of the current window (swapped with it).
    static PAGE_FS: std::cell::Cell<PageFs> = const { std::cell::Cell::new(PageFs { tab: None, swapped: false, by_f11: false, note: Note::Off, turn: 0 }) };
}

/// Which tab an event is about, if any (to route it to that tab's window).
fn event_tab_id(e: &AppEvent) -> Option<usize> {
    match e {
        AppEvent::ContentIpc(t, _, _)
        | AppEvent::NavigateTab(t, _)
        | AppEvent::HttpsInterstitial(t, _, _)
        | AppEvent::LeaveWarning(t, _)
        | AppEvent::NewWindowBlockedOrOpened(t, _)
        | AppEvent::NativeStreamCaptured(t, _, _, _)
        | AppEvent::StreamSizeResolved(t, _)
        | AppEvent::TabAudioChanged(t, _)
        | AppEvent::TabFavicon(t, _)
        | AppEvent::TabTitleChanged(t, _)
        | AppEvent::TabUrlChanged(t, _)
        | AppEvent::NotStarted(t)
        | AppEvent::PageFullscreen(t, _)
        | AppEvent::PageShortcut(t, _)
        | AppEvent::TabZoomChanged(t, _)
        | AppEvent::SearchSelection(t, _)
        | AppEvent::StartPicker(t)
        | AppEvent::RaiseTab(t)
        | AppEvent::DownloadIntercepted(t, _) => Some(*t),
        AppEvent::NavigationDone(t, _, _) => Some(*t),
        AppEvent::TakeoverCandidate { tab_id, .. } => Some(*tab_id),
        AppEvent::NewWindow(_, t) | AppEvent::CloseSelf(t) => Some(*t),
        AppEvent::ToggleFullscreen(t) => *t,
        #[cfg(windows)]
        AppEvent::PermissionRequest(id) => PERM_PENDING.with(|q| q.borrow().iter().find(|p| p.id == *id).map(|p| p.tab_id)),
        _ => None,
    }
}

/// The other open windows, for the toolbar's "Move to Window" menu: (key, title).
#[derive(Clone, Serialize)]
struct WindowView {
    key: u64,
    title: String,
}
thread_local! {
    static OTHER_WINDOWS: std::cell::RefCell<Vec<WindowView>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Tab ids living in the other windows (so groups and permission requests there stay alive).
    static OTHER_TAB_IDS: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    static WINDOW_KEY: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    /// Saved windows not yet rebuilt at startup.
    static RESTORES_PENDING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Serialize)]
struct SniffedStreamItem {
    url: String,
    name: String,
    size_label: String,
    /// Shown only while this tab is in front: another tab's (or a private tab's) media is not its.
    #[serde(skip)]
    tab_id: usize,
}

#[derive(Serialize)]
struct TabSummary {
    id: usize,
    title: String,
    url: String,
    incognito: bool,
    pinned: bool,
    playing_audio: bool,
    muted: bool,
    sleeping: bool,
    group: Option<u32>,
    /// PNG data URL of the site's icon; empty when there is none (the strip draws a letter tile).
    favicon: String,
}

#[derive(Serialize)]
struct ChromeSnapshot {
    version: &'static str,
    ffmpeg_available: bool,
    ffmpeg_status: String,
    ytdlp_status: String,
    adblock_status: String,
    filters: blocker::FiltersView,
    /// "", "uptodate", "available", "ready", "failed"
    update_kind: String,
    update_label: String,
    is_fullscreen: bool,
    is_maximized: bool,
    import_sources: Vec<importer::ImportSource>,
    menu_note: String,
    peek: Option<PeekView>,
    pw_offer: Option<passwords::Offer>,
    passwords: Vec<passwords::CredentialView>,
    pw_status: String,
    pw_csv_pending: bool,
    force_dark_active: bool,
    /// The DNS choice differs from the one the running engine started with.
    dns_pending: bool,
    snap_native: bool,
    perm_prompt: Option<permissions::PromptView>,
    tab_groups: Vec<state::TabGroup>,
    window_key: u64,
    extensions: Vec<extensions::Entry>,
    ext_notice: Option<String>,
    other_windows: Vec<WindowView>,
    name_group: Option<u32>,
    permissions: Vec<permissions::Entry>,
    active_reader_available: bool,
    import_status: String,
    has_closed_tabs: bool,
    find_current: usize,
    find_total: usize,
    tabs: Vec<TabSummary>,
    active_tab: usize,
    split_tab: Option<usize>,
    active_url: String,
    active_host: String,
    /// The registered part of `active_host`, which the address bar stresses.
    active_site: String,
    /// Not encrypted, or its certificate is wrong.
    insecure: bool,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    active_zoom: f64,
    active_reader: bool,
    site_data_cleared: bool,
    site: SitePolicy,
    global: GlobalSettings,
    blocked_count: usize,
    streams: Vec<SniffedStreamItem>,
    /// None: unchanged since this toolbar last received them.
    bookmarks: Option<Vec<BookmarkEntry>>,
    history: Option<Vec<HistoryEntry>>,
    userscripts: Vec<UserScriptInfo>,
    duplicate_alert: Option<DownloadTask>,
    downloads: Vec<DownloadTask>,
}

/// Open a file the way double-clicking it in Explorer does.
#[cfg(windows)]
fn open_with_default_app(path: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let dir = std::path::Path::new(path).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(path), None, &HSTRING::from(dir), SW_SHOWNORMAL);
    }
}
#[cfg(not(windows))]
fn open_with_default_app(_path: &str) {}

/// Save history so that the newest snapshot always wins: background saves can finish out of order,
/// and an older one landing after "Clear history" would restore what the user deleted.
fn save_history_ordered(rt: Option<&tokio::runtime::Handle>, snapshot: Vec<HistoryEntry>) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    static WRITTEN: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let gen = NEXT.fetch_add(1, Ordering::SeqCst);
    let write = move || {
        let mut last = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
        if gen > *last {
            BrowserStorage::save_history(&snapshot);
            *last = gen;
        }
    };
    match rt {
        Some(rt) => {
            rt.spawn_blocking(write);
        }
        None => write(),
    }
}

/// There are visits the history file does not have yet.
static HISTORY_DUE: AtomicBool = AtomicBool::new(false);

fn save_history_if_due(rt: Option<&tokio::runtime::Handle>, history: &[HistoryEntry]) {
    if HISTORY_DUE.swap(false, Ordering::SeqCst) {
        save_history_ordered(rt, history.to_vec());
    }
}

fn generate_ipc_token() -> String {
    let mut rng = rand::thread_rng();
    let a: u64 = rng.gen();
    let b: u64 = rng.gen();
    format!("{:016x}{:016x}", a, b)
}

/// Per-launch secret mixed into fingerprint farbling: values are stable per site within a session
/// and change on every restart.
fn fp_session_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| format!("{:016x}", rand::random::<u64>()))
}

/// Name of the one property the page script (content_guard.js) adds to a page, and the word that
/// makes it answer. New at every start: a page can neither look for Shunno by name nor call it.
fn page_keys() -> &'static (String, String) {
    static KEYS: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    KEYS.get_or_init(|| (format!("_{:012x}", rand::random::<u64>() >> 16), format!("{:016x}", rand::random::<u64>())))
}

/// Script text that calls `name` of the page script with at most two arguments (JavaScript text).
fn page_call(name: &str, args: &str) -> String {
    let (key, word) = page_keys();
    let sep = if args.is_empty() { "" } else { "," };
    format!("window.{key}&&window.{key}(\"{word}\",\"{name}\"{sep}{args})")
}

/// The same, run only if the page there is still one of `origin`. (It may leave in the moment between
/// Shunno's check and the script. `location` cannot be replaced by a page.)
fn page_call_on(origin: &str, name: &str, args: &str) -> String {
    format!("location.origin==={}&&{}", serde_json::json!(origin), page_call(name, args))
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A page may only make the native engine contact private/LAN hosts when the page itself is on that host.
fn page_may_target(page_url: &str, target: &str) -> bool {
    if sanitizer::is_public_http_url(target) {
        return true;
    }
    let target_host = extract_host(target);
    !target_host.is_empty() && extract_host(page_url) == target_host
}

thread_local! {
    /// Which address each view (tab, Peek, Little Shunno) shows.
    static PLACES: std::cell::RefCell<HashMap<usize, state::Place>> = std::cell::RefCell::new(HashMap::new());
}
/// `key`: the window; 0 for Little Shunno.
fn fullscreen_note_later(proxy: &EventLoopProxy<AppEvent>, key: u64, turn: u32, note: Note, ms: u64) {
    let px = proxy.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        let _ = px.send_event(AppEvent::FullscreenNote(key, turn, note));
    });
}

fn place<R>(view: usize, f: impl FnOnce(&mut state::Place) -> R) -> R {
    PLACES.with(|p| f(p.borrow_mut().entry(view).or_default()))
}

/// The user asks for another page in this view: its address is shown from now on.
fn user_goes(view: usize) {
    place(view, |p| p.ahead());
    // "Leave this page?" answered with "Stay": nothing starts then.
    if let Some(px) = THEME_PROXY.get().and_then(|m| m.lock().ok().map(|p| p.clone())) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(2500));
            let _ = px.send_event(AppEvent::NotStarted(view));
        });
    }
}

thread_local! {
    /// Each tab's current main-frame navigation target (fragment removed), from NavigationStarting.
    static MAIN_NAV: std::cell::RefCell<HashMap<usize, String>> = std::cell::RefCell::new(HashMap::new());
    /// Each tab's network policy for the site it is on: (ad blocking, images blocked). Set when the
    /// tab is made and again at every top-level navigation, so it follows the tab across sites.
    static TAB_NET_POLICY: std::cell::RefCell<HashMap<usize, (bool, bool)>> = std::cell::RefCell::new(HashMap::new());
    /// Which requests of each tab reach Shunno (set_net_filters).
    #[cfg(windows)]
    static TAB_NET_FILTERS: std::cell::RefCell<HashMap<usize, NetFilters>> = std::cell::RefCell::new(HashMap::new());
}
/// The engine's own desktop User-Agent (read from the toolbar web view at start), restored when a
/// tab leaves a site set to "mobile site".
static DESKTOP_UA: std::sync::OnceLock<String> = std::sync::OnceLock::new();

// Live WebView2 download operations, keyed by Shunno task id. WebView2 raises all of its
// events on the UI thread, which is also the event loop thread, so a thread_local is sufficient.
#[cfg(windows)]
thread_local! {
    static NATIVE_OPS: std::cell::RefCell<HashMap<u64, webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation>> =
        std::cell::RefCell::new(HashMap::new());
}

#[cfg(windows)]
thread_local! {
    /// Destinations (lower case) promised to WebView2 downloads still running.
    static NATIVE_DESTS: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

#[cfg(windows)]
fn native_op_call(id: u64, action: &str) -> bool {
    NATIVE_OPS.with(|ops| {
        let mut ops = ops.borrow_mut();
        let Some(op) = ops.get(&id).cloned() else {
            return false;
        };
        let ok = unsafe {
            match action {
                "pause" => op.Pause().is_ok(),
                "resume" => op.Resume().is_ok(),
                "cancel" => op.Cancel().is_ok(),
                _ => false,
            }
        };
        if action == "cancel" {
            ops.remove(&id);
        }
        ok
    })
}

#[cfg(not(windows))]
fn native_op_call(_id: u64, _action: &str) -> bool {
    false
}

fn build_content_init_script(
    policy: &SitePolicy,
    global: &GlobalSettings,
    ipc_token: &str,
    user_js: &str,
) -> String {
    let _ = policy; // site flags now come from the per-host table, looked up in the page
    let default_flags = serde_json::to_string(&state::page_flags(&SitePolicy::default())).unwrap_or_else(|_| "[true,true,false,true]".into());
    let mut script = CONTENT_GUARD_JS
        .replace("__SHUNNO_IPC_TOKEN__", ipc_token)
        .replace("__SHUNNO_PAGE_KEY__", &page_keys().0)
        .replace("__SHUNNO_PAGE_WORD__", &page_keys().1)
        .replace("__SHUNNO_POLICY_TABLE__", &state::page_policy_table_json())
        .replace("__SHUNNO_POLICY_DEFAULT__", &default_flags)
        .replace("__SHUNNO_BG_MEDIA__", if global.background_media_play { "true" } else { "false" })
        .replace("__SHUNNO_FULL_DARK__", if global.full_dark_mode { "true" } else { "false" })
        .replace("__SHUNNO_PEEK__", if global.peek_links { "true" } else { "false" })
        .replace("__SHUNNO_FP_SESSION__", fp_session_key());

    if !user_js.is_empty() {
        script.push('\n');
        script.push_str(user_js);
    }

    script
}

#[cfg(windows)]
fn set_explicit_app_user_model_id() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(windows::core::w!("Shunno.Browser.Desktop"));
    }
}

#[cfg(not(windows))]
fn set_explicit_app_user_model_id() {}

fn load_embedded_window_icon() -> Option<Icon> {
    const ICO_BYTES: &[u8] = include_bytes!("../assets/app.ico");
    if ICO_BYTES.len() < 22 {
        return None;
    }
    let count = u16::from_le_bytes([ICO_BYTES[4], ICO_BYTES[5]]) as usize;
    for target_size in [48u32, 32u32, 24u32] {
        for i in 0..count {
            let off = 6 + i * 16;
            if off + 16 > ICO_BYTES.len() {
                break;
            }
            let w = ICO_BYTES[off] as u32;
            let h = ICO_BYTES[off + 1] as u32;
            let bytes_in_res = u32::from_le_bytes([
                ICO_BYTES[off + 8],
                ICO_BYTES[off + 9],
                ICO_BYTES[off + 10],
                ICO_BYTES[off + 11],
            ]) as usize;
            let img_offset = u32::from_le_bytes([
                ICO_BYTES[off + 12],
                ICO_BYTES[off + 13],
                ICO_BYTES[off + 14],
                ICO_BYTES[off + 15],
            ]) as usize;

            if w == target_size && h == target_size && img_offset + 40 + (w * h * 4) as usize <= ICO_BYTES.len() && bytes_in_res >= 40
                // Uncompressed 32-bit DIB only (a PNG-compressed entry would decode as noise).
                && u16::from_le_bytes([ICO_BYTES[img_offset + 14], ICO_BYTES[img_offset + 15]]) == 32
            {
                let pixel_start = img_offset + 40;
                let row_bytes = (w * 4) as usize;
                let mut rgba = vec![0u8; (w * h * 4) as usize];
                for y in 0..(h as usize) {
                    let src_row = pixel_start + ((h as usize - 1 - y) * row_bytes);
                    let dst_row = y * row_bytes;
                    for x in 0..(w as usize) {
                        let s = src_row + x * 4;
                        let d = dst_row + x * 4;
                        rgba[d] = ICO_BYTES[s + 2];     // R
                        rgba[d + 1] = ICO_BYTES[s + 1]; // G
                        rgba[d + 2] = ICO_BYTES[s];     // B
                        rgba[d + 3] = ICO_BYTES[s + 3]; // A
                    }
                }
                if let Ok(icon) = Icon::from_rgba(rgba, w, h) {
                    return Some(icon);
                }
            }
        }
    }
    None
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Replaces the built in error page when there is no connection (no Edge logo, no game).
#[cfg(windows)]
const OFFLINE_PAGE_JS: &str = include_str!("../assets/js/offline_page.js");

thread_local! {
    /// Paused tabs that may be unloaded: what the page needs back, and the pages before it.
    static TAB_ANSWERS: std::cell::RefCell<HashMap<usize, (tab_memory::Answer, Vec<String>)>> = std::cell::RefCell::new(HashMap::new());
    /// Set just before a tab is loaded again: the script for its first page (see create_tab_webview).
    static WAKE_SCRIPT: std::cell::RefCell<Option<(usize, String)>> = const { std::cell::RefCell::new(None) };
    /// Its id once installed, so it can be removed after that page.
    static WAKE_IDS: std::cell::RefCell<HashMap<usize, String>> = std::cell::RefCell::new(HashMap::new());
}

/// Pause a hidden tab. First the page is asked what unloading it would lose, because a paused page
/// cannot answer; its earlier pages are noted too.
#[cfg(windows)]
fn pause_tab(webview: &WebView, tab_id: usize) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, ExecuteScriptCompletedHandler, TrySuspendCompletedHandler};
    use windows::core::{Interface, HSTRING};
    use wry::WebViewExtWindows;

    let _ = webview.set_visible(false);
    TAB_ANSWERS.with(|a| a.borrow_mut().remove(&tab_id));
    let Ok(core) = (unsafe { webview.controller().CoreWebView2() }) else { return };
    let core2 = core.clone();
    let answered = ExecuteScriptCompletedHandler::create(Box::new(move |_, raw| {
        let answer = tab_memory::read_answer(&raw);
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
fn pause_tab(_webview: &WebView, _tab_id: usize) {}

/// WebView2's memory target: low lets the page's processes drop caches and give memory back.
#[cfg(windows)]
fn set_low_memory(webview: &WebView, low: bool) {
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
fn set_low_memory(_webview: &WebView, _low: bool) {}

#[cfg(windows)]
fn can_go_back(webview: &WebView) -> bool {
    use wry::WebViewExtWindows;
    let mut can = windows::Win32::Foundation::BOOL(0);
    unsafe { webview.controller().CoreWebView2().and_then(|c| c.CanGoBack(&mut can)).is_ok() && can.as_bool() }
}

#[cfg(windows)]
fn can_go_forward(webview: &WebView) -> bool {
    use wry::WebViewExtWindows;
    let mut can = windows::Win32::Foundation::BOOL(0);
    unsafe { webview.controller().CoreWebView2().and_then(|c| c.CanGoForward(&mut can)).is_ok() && can.as_bool() }
}

#[cfg(not(windows))]
fn can_go_back(_webview: &WebView) -> bool {
    true
}
#[cfg(not(windows))]
fn can_go_forward(_webview: &WebView) -> bool {
    true
}

/// Forget what belongs to a tab's closed web view; the next one starts clean under the same id.
#[cfg(windows)]
fn forget_tab_view(tab_id: usize) {
    MAIN_NAV.with(|m| m.borrow_mut().remove(&tab_id));
    TAB_NET_POLICY.with(|m| m.borrow_mut().remove(&tab_id));
    TAB_NET_FILTERS.with(|m| m.borrow_mut().remove(&tab_id));
    // The sequence goes on, so an answer still on its way to the old view is not taken for the new one's.
    SCRIPTLETS.with(|m| m.borrow_mut().remove(&tab_id));
    GUARD_IDS.with(|m| if let Some(e) = m.borrow_mut().get_mut(&tab_id) { *e = (e.0 + 1, None) });
    TAB_APPLIED.with(|m| m.borrow_mut().remove(&tab_id));
    WAKE_IDS.with(|m| m.borrow_mut().remove(&tab_id));
}

#[cfg(not(windows))]
fn forget_tab_view(_tab_id: usize) {}

/// Install the one-time script of a tab that is loaded again; it goes in before the page opens.
#[cfg(windows)]
fn install_wake_script(wv: &WebView, tab_id: usize) {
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
fn install_wake_script(_wv: &WebView, _tab_id: usize) {}

/// Its page has loaded: the script must not run for the next one.
#[cfg(windows)]
fn remove_wake_script(tab: &BrowserTab) {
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
fn remove_wake_script(_tab: &BrowserTab) {}

/// A download that WebView2 runs itself ends when the web view that started it closes.
#[cfg(windows)]
fn webview_downloads_running() -> bool {
    NATIVE_OPS.with(|o| !o.borrow().is_empty())
}

#[cfg(not(windows))]
fn webview_downloads_running() -> bool {
    false
}

#[cfg(windows)]
fn resume_tab_webview(webview: &WebView) {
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
fn resume_tab_webview(_webview: &WebView) {}

#[cfg(windows)]
fn snap_window_to_fraction(window: &Window, x_f: i32, y_f: i32, w_f: i32, h_f: i32) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, ShowWindow, SWP_NOZORDER, SW_RESTORE};

    let hwnd = HWND(window.hwnd() as isize);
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
            let _ = SetWindowPos(hwnd, HWND(0), nx, ny, nw, nh, SWP_NOZORDER);
        }
    }
}

#[cfg(not(windows))]
fn snap_window_to_fraction(_window: &Window, _x_f: i32, _y_f: i32, _w_f: i32, _h_f: i32) {}

/// Windows in full screen, with the placement to restore (also tells WM_NCCALCSIZE not to inset).
#[cfg(windows)]
static FULLSCREEN_WP: std::sync::Mutex<Vec<(isize, windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT)>> = std::sync::Mutex::new(Vec::new());
#[cfg(windows)]
fn is_fullscreen_hwnd(h: isize) -> bool {
    FULLSCREEN_WP.lock().map(|g| g.iter().any(|(x, _)| *x == h)).unwrap_or(false)
}

#[cfg(windows)]
fn apply_native_fullscreen(window: &Window, enable: bool) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, SetWindowPlacement, SetWindowPos, HWND_TOP, SWP_FRAMECHANGED,
        SWP_NOOWNERZORDER, WINDOWPLACEMENT,
    };

    let hwnd = HWND(window.hwnd() as isize);

    unsafe {
        if enable {
            let mut wp = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            // Per window: several windows can be full screen and each restores its own placement.
            // fullscreen_motion() may have saved it already, before the window grew.
            let have = is_fullscreen_hwnd(hwnd.0);
            if !have && GetWindowPlacement(hwnd, &mut wp).is_ok() {
                let mut g = FULLSCREEN_WP.lock().unwrap_or_else(|e| e.into_inner());
                g.push((hwnd.0, wp));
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
                    HWND_TOP,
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
                let at = g.iter().position(|(h, _)| *h == hwnd.0);
                at.map(|i| g.remove(i).1)
            };
            if let Some(wp) = saved {
                let _ = SetWindowPlacement(hwnd, &wp);
                let _ = SetWindowPos(
                    hwnd,
                    HWND(0),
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
fn fullscreen_motion(window: &Window, enable: bool) -> Option<(windows::Win32::Foundation::RECT, windows::Win32::Foundation::RECT)> {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::{BOOL, HWND, RECT};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, GetWindowRect, SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SW_SHOWMAXIMIZED,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINDOWPLACEMENT,
    };
    let hwnd = HWND(window.hwnd() as isize);
    unsafe {
        let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if enable && !is_fullscreen_hwnd(hwnd.0) && GetWindowPlacement(hwnd, &mut wp).is_ok() {
            FULLSCREEN_WP.lock().unwrap_or_else(|e| e.into_inner()).push((hwnd.0, wp));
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
            let saved = FULLSCREEN_WP.lock().ok()?.iter().find(|(h, _)| *h == hwnd.0).map(|(_, w)| *w)?;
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
fn fullscreen_frame(window: &Window, from: windows::Win32::Foundation::RECT, to: windows::Win32::Foundation::RECT, t: f64) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOOWNERZORDER};
    let e = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4);
    let lerp = |a: i32, b: i32| (a as f64 + (b - a) as f64 * e).round() as i32;
    let (l, tp, r, b) = (lerp(from.left, to.left), lerp(from.top, to.top), lerp(from.right, to.right), lerp(from.bottom, to.bottom));
    unsafe {
        let _ = SetWindowPos(HWND(window.hwnd() as isize), HWND_TOP, l, tp, r - l, b - tp, SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}

#[cfg(not(windows))]
fn apply_native_fullscreen(window: &Window, enable: bool) {
    window.set_fullscreen(if enable {
        Some(Fullscreen::Borderless(None))
    } else {
        None
    });
}

#[cfg(windows)]
fn focus_webview_programmatically(webview: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
    use wry::WebViewExtWindows;
    let ctrl = webview.controller();
    unsafe {
        let _ = ctrl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
}

#[cfg(not(windows))]
fn focus_webview_programmatically(_webview: &WebView) {}

#[cfg(windows)]
fn print_tab_to_pdf(webview: &WebView, page_title: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_7;
    use webview2_com::PrintToPdfCompletedHandler;
    use windows::core::{Interface, PCWSTR};
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        let Ok(core) = controller.CoreWebView2() else { return; };
        let Ok(core7) = core.cast::<ICoreWebView2_7>() else { return; };

        let pdf_dir = BrowserStorage::downloads_root_dir().join("PDFs");
        let _ = fs::create_dir_all(&pdf_dir);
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
                let _ = Command::new("explorer.exe")
                    .args(["/select,", &reveal_path])
                    .spawn();
            }
            Ok(())
        }));

        let _ = core7.PrintToPdf(PCWSTR::from_raw(wide_path.as_ptr()), None, &handler);
    }
}

#[cfg(not(windows))]
fn print_tab_to_pdf(_webview: &WebView, _page_title: &str) {}

#[cfg(windows)]
fn capture_tab_screenshot_to_file(webview: &WebView) {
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
                        let shots_dir = BrowserStorage::downloads_root_dir().join("Screenshots");
                        let _ = fs::create_dir_all(&shots_dir);
                        // Two shots in the same second must not overwrite each other.
                        let Ok(out_path) = downloader::reserve_unique_path(&shots_dir, &format!("shunno_shot_{}.png", now_epoch_secs())) else {
                            return Ok(());
                        };
                        if fs::write(&out_path, &bytes).is_ok() {
                            let _ = Command::new("explorer.exe")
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
fn capture_tab_screenshot_to_file(_webview: &WebView) {}

/// Collect the cookies WebView2 would send to `url` (HttpOnly included) and deliver them as one
/// Cookie header through `done`, on the UI thread.
#[cfg(windows)]
fn collect_cookie_header(webview: &WebView, url: &str, done: Box<dyn FnOnce(Option<String>) + 'static>) {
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
fn collect_cookie_header(_webview: &WebView, _url: &str, done: Box<dyn FnOnce(Option<String>) + 'static>) {
    done(None);
}

/// Starts a download in Shunno's engine with the cookies WebView2 itself would send to that very
/// address (HttpOnly ones included), and no others: never those of the page or tab in front.
/// `page`: where it was started; its server is told the site's name only (downloader `referer_for`).
#[allow(clippy::too_many_arguments)]
fn start_download(
    view: Option<&WebView>,
    url: String,
    threads: usize,
    page: Option<String>,
    private: bool,
    dup_mode: &'static str,
    delay_secs: Option<u64>,
    open_drawer: bool,
    proxy: EventLoopProxy<AppEvent>,
) {
    let bare = downloader::split_route_prefix(url.trim()).1.to_string();
    let send = move |cookie| {
        let _ = proxy.send_event(AppEvent::DownloadWithCookies { url, threads, referer: page, cookie, private, dup_mode, delay_secs, open_drawer });
    };
    match view {
        Some(v) => collect_cookie_header(v, &bare, Box::new(send)),
        None => send(None),
    }
}

/// An extension from its store: downloaded, its signature checked, unpacked.
async fn fetch_extension(engine: &NativeDownloadEngine, store: extensions::Store, id: String, crx_url: String, keyed: bool) -> Result<(std::path::PathBuf, extensions::Meta), String> {
    let bytes = engine.fetch_store_package(&crx_url, 200 * 1024 * 1024).await?;
    // Unpacking off the async workers.
    tokio::task::spawn_blocking(move || extensions::unpack_store(&bytes, store, &id, keyed)).await.map_err(|e| e.to_string())?
}

/// Looks once a day for newer versions of the extensions from a store. One is only put aside here:
/// it takes its place at the next start (`extensions::apply_updates`).
async fn update_extensions(engine: &NativeDownloadEngine, proxy: &EventLoopProxy<AppEvent>) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let ver = DESKTOP_UA.get().and_then(|ua| extensions::chrome_version_from_ua(ua)).unwrap_or_else(|| "131.0.0.0".into());
    for (own_id, m) in extensions::load_registry().into_iter().filter(|(_, m)| extensions::update_is_due(m, now)) {
        let Some((stores, id)) = extensions::store_of(&m) else { continue };
        let (mut answered, mut next) = (false, None);
        for store in stores {
            let Ok(xml) = engine.fetch_store_package(&extensions::update_query(store, &id, &m.version, &ver), 256 * 1024).await else { continue };
            answered = true;
            let Some(v) = extensions::offered_version(&String::from_utf8_lossy(&xml), &id) else { continue };
            if !extensions::newer(&v, &m.version) || m.next.as_ref().is_some_and(|n| !extensions::newer(&v, &n.version)) {
                break;
            }
            match fetch_extension(engine, store, id.clone(), extensions::store_crx_url(store, &id, &ver), own_id == id).await {
                // The package itself is signed, the answer is not: only its own version counts.
                Ok((_, new)) if extensions::newer(&new.version, &m.version) => {
                    let asks = extensions::asks_for(std::path::Path::new(&m.path), std::path::Path::new(&new.path));
                    next = Some(extensions::Next { version: new.version, path: new.path, asks });
                }
                Ok((_, same)) => extensions::delete_copy(&same.path),
                Err(_) => answered = false,
            }
            break;
        }
        if answered {
            let _ = proxy.send_event(AppEvent::ExtensionChecked(own_id, now, next));
        }
    }
}

async fn check_for_updates() {
    let client = reqwest::Client::builder()
        .user_agent(format!("ShunnoBrowser/{}", APP_VERSION))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_default();
    updater::global().check(&client).await;
}

fn update_kind_label() -> (&'static str, String) {
    match updater::global().state() {
        updater::UpdateState::Idle => ("", String::new()),
        updater::UpdateState::UpToDate => ("uptodate", "Up to date".to_string()),
        updater::UpdateState::Available { version, reason } => ("available", format!("v{} available ({})", version, reason)),
        updater::UpdateState::Ready { version } => ("ready", format!("v{} installed, restart to use it", version)),
        updater::UpdateState::Silent(days) => ("silent", format!("No update information for {days} days. Something may be holding it back: look at the release page.")),
        updater::UpdateState::Failed(e) => ("failed", format!("Update check failed: {}", e)),
    }
}

/// Downloads and compiles the filter lists (all enabled lists, or only those not on disk yet); a
/// list that fails keeps its previous text and the status says which failed.
async fn refresh_filter_lists(what: blocker::Update, only_missing: bool) {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .build()
        .unwrap_or_default();
    let _ = blocker::global().refresh(&client, what, only_missing).await;
}

/// After a change to the chosen lists or to "My filters": download any list not on disk yet,
/// then recompile. Pages keep the old engine until the new one is ready.
fn apply_filter_change(rt: &tokio::runtime::Handle, proxy: &EventLoopProxy<AppEvent>) {
    blocker::global().mark_busy();
    let _ = proxy.send_event(AppEvent::RefreshChrome);
    let px = proxy.clone();
    rt.spawn(async move {
        refresh_filter_lists(blocker::Update::All, true).await;
        let _ = px.send_event(AppEvent::RefreshChrome);
    });
}

/// Native Open or Save dialog for a filter text file ("My filters" import and export).
#[cfg(windows)]
fn filter_file_dialog(hwnd: isize, save: bool) -> Option<std::path::PathBuf> {
    use windows::core::{w, Interface};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, SIGDN_FILESYSPATH};
    unsafe {
        let dlg: IFileDialog = if save {
            let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            d.cast().ok()?
        } else {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            d.cast().ok()?
        };
        let filters = [
            COMDLG_FILTERSPEC { pszName: w!("Filter rules (*.txt)"), pszSpec: w!("*.txt") },
            COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
        ];
        let _ = dlg.SetFileTypes(&filters);
        if save {
            let _ = dlg.SetTitle(w!("Export My Filters"));
            let _ = dlg.SetFileName(w!("shunno-my-filters.txt"));
            let _ = dlg.SetDefaultExtension(w!("txt"));
        } else {
            let _ = dlg.SetTitle(w!("Import Filter Rules"));
        }
        dlg.Show(HWND(hwnd)).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
        out.map(std::path::PathBuf::from)
    }
}
#[cfg(not(windows))]
fn filter_file_dialog(_hwnd: isize, _save: bool) -> Option<std::path::PathBuf> {
    None
}

/// Replaces the tab's document with locally generated HTML (warning pages).
#[cfg(windows)]
fn show_html_in_tab(webview: &WebView, html: &str) {
    use windows::core::HSTRING;
    use wry::WebViewExtWindows;
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let _ = core.NavigateToString(&HSTRING::from(html));
        }
    }
}

#[cfg(not(windows))]
fn show_html_in_tab(_webview: &WebView, _html: &str) {}

/// The engine's own word on which page is on screen.
#[cfg(windows)]
fn source_of(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2) -> Option<String> {
    let mut p = windows::core::PWSTR::null();
    unsafe { core.Source(&mut p) }.ok().map(|_| webview2_com::take_pwstr(p))
}

/// The title of the page on screen, if it has one.
#[cfg(windows)]
fn title_of(webview: &WebView) -> Option<String> {
    use wry::WebViewExtWindows;
    let mut p = windows::core::PWSTR::null();
    unsafe { webview.controller().CoreWebView2().and_then(|c| c.DocumentTitle(&mut p)) }.ok()?;
    Some(webview2_com::take_pwstr(p)).filter(|t| !t.trim().is_empty())
}
#[cfg(not(windows))]
fn title_of(_webview: &WebView) -> Option<String> {
    None
}

/// Messages of the page script. Not through wry: it reads the page's address with a parser that
/// refuses blob:, file:/// and very long ones, and ends the program then.
#[cfg(windows)]
fn listen_to_page(webview: &WebView, tab_id: usize, ipc_token: &str, proxy: EventLoopProxy<AppEvent>) {
    use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
    use windows::core::PWSTR;
    use wry::WebViewExtWindows;
    let token = ipc_token.to_string();
    let controller = webview.controller();
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut from, mut text) = (PWSTR::null(), PWSTR::null());
        unsafe {
            if args.Source(&mut from).is_err() || args.TryGetWebMessageAsString(&mut text).is_err() {
                return Ok(());
            }
        }
        let (from, text) = (take_pwstr(from), take_pwstr(text));
        // Every message must carry the per-launch token. There is deliberately no exception: a page
        // reaches this channel too, so a message without it is a message from any site.
        if let Some((_, msg)) = text.split_once('|').filter(|(t, _)| constant_time_eq(t, &token)) {
            if msg == "PAINTED" {
                page_base(&controller, true);
            } else {
                let _ = proxy.send_event(AppEvent::ContentIpc(tab_id, from, msg.to_string()));
            }
        }
        Ok(())
    }));
    if let Ok(core) = unsafe { webview.controller().CoreWebView2() } {
        let mut token = Default::default();
        let _ = unsafe { core.add_WebMessageReceived(&handler, &mut token) };
    }
}
#[cfg(not(windows))]
fn listen_to_page(_webview: &WebView, _tab_id: usize, _ipc_token: &str, _proxy: EventLoopProxy<AppEvent>) {}

/// Per-site engine settings that must be real, not cosmetic: JavaScript on/off.
#[cfg(windows)]
fn apply_site_settings(webview: &WebView, policy: &SitePolicy) {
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
fn apply_site_settings(_webview: &WebView, _policy: &SitePolicy) {}

/// Applies password autosave and tracking prevention to a tab's WebView2 settings/profile.
#[cfg(windows)]
fn apply_privacy_settings(webview: &WebView, save_passwords: bool, strict_tracking: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Profile3, ICoreWebView2Settings4, ICoreWebView2_13, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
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
fn apply_privacy_settings(_webview: &WebView, _save_passwords: bool, _strict_tracking: bool) {}

/// The engine keeps a list of visited pages of its own (for coloured links), which no part of
/// Shunno shows. "Clear History" empties it too, with its list of downloads.
#[cfg(windows)]
fn clear_engine_history(webview: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY, COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY};
    clear_engine_data(webview, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY | COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY);
}
#[cfg(not(windows))]
fn clear_engine_history(_webview: &WebView) {}

#[cfg(windows)]
fn clear_engine_data(webview: &WebView, kinds: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_BROWSING_DATA_KINDS) {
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
fn clear_saved_passwords(webview: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL, COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE};
    clear_engine_data(webview, COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE | COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL);
}

#[cfg(not(windows))]
fn clear_saved_passwords(_webview: &WebView) {}

#[cfg(windows)]
fn clear_httponly_cookies_for_url(webview: &WebView, url: &str) {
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
fn clear_httponly_cookies_for_url(_webview: &WebView, _url: &str) {}

#[cfg(windows)]
/// Browser shortcut pressed inside a page, as the id the toolbar's shortcut handler understands.
/// Pages get their keystrokes first; WebView2 reports these here so they work whichever web view
/// has focus. (In the toolbar web view itself, its own keydown handler deals with them.)
fn page_shortcut_id(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    if !ctrl || alt {
        return None;
    }
    Some(match (vk, shift) {
        (0x54, false) => "new-tab",       // Ctrl+T
        (0x54, true) => "reopen-tab",     // Ctrl+Shift+T
        (0x57, false) => "close-tab",     // Ctrl+W
        (0x09, false) => "next-tab",      // Ctrl+Tab
        (0x09, true) => "prev-tab",       // Ctrl+Shift+Tab
        (0x4C, false) => "focus-url",     // Ctrl+L
        (0x4B, false) => "palette",       // Ctrl+K
        (0xBC, false) => "settings",      // Ctrl+, (Settings, as in macOS apps)
        (0x4A, false) => "downloads",     // Ctrl+J
        (0x46, false) => "find",          // Ctrl+F
        (0x4E, false) => "new-window",    // Ctrl+N
        (0x44, false) => "bookmark",      // Ctrl+D (Add Bookmark)
        (0x53, false) => "save-page",     // Ctrl+S (Save Page, as in Chrome)
        (0x53, true) => "sleep-tabs",     // Ctrl+Shift+S (Sleep background tabs)
        (0x48, false) => "history",       // Ctrl+H (History, as in Chrome)
        (0x42, true) => "bookmarks-bar",  // Ctrl+Shift+B (Bookmarks bar, as in Chrome)
        (0x4F, true) => "bookmarks",      // Ctrl+Shift+O (Bookmarks, as in Chrome)
        (0x41, true) => "tab-search",     // Ctrl+Shift+A (Search tabs, as in Chrome)
        _ => return None,
    })
}

/// Keys of a page (`page`: its view) or of a toolbar (None).
#[cfg(windows)]
fn attach_accelerator_hook(webview: &WebView, proxy: EventLoopProxy<AppEvent>, page: Option<usize>) {
    fn ctrl_down() -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
        unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 }
    }
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    };
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        let mut token = Default::default();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
            if let Some(args) = args {
                let mut kind = Default::default();
                let mut vk = 0u32;
                if args.KeyEventKind(&mut kind).is_ok() && args.VirtualKey(&mut vk).is_ok() {
                    let down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
                    if vk == 0x7A && down {
                        let _ = args.SetHandled(true);
                        let _ = proxy.send_event(AppEvent::ToggleFullscreen(page));
                    } else if let (0x1B, true, Some(view)) = (vk, down, page) {
                        // Esc ends a page's full screen. The engine does that itself; should the page
                        // hang, the window comes back all the same.
                        let px = proxy.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(250));
                            let _ = px.send_event(AppEvent::PageFullscreen(view, false));
                        });
                    } else if page.is_none() && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && (vk == 0x74 || (vk == 0x52 && ctrl_down())) {
                        // F5 and Ctrl+R while the toolbar has the keyboard: the page, not the toolbar.
                        let _ = args.SetHandled(true);
                        let _ = proxy.send_event(AppEvent::ChromeIpc("RELOAD".into()));
                    } else if let (true, Some(view)) = (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, page) {
                        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
                        let pressed = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                        // F9: Reader (as in Edge).
                        let id = if vk == 0x78 { Some("reader") } else { page_shortcut_id(vk, pressed(VK_CONTROL), pressed(VK_SHIFT), pressed(VK_MENU)) };
                        if let Some(id) = id {
                            // Ignore auto-repeat so holding Ctrl+T opens one tab.
                            let mut status = Default::default();
                            let repeat = args.PhysicalKeyStatus(&mut status).is_ok() && status.WasKeyDown.as_bool();
                            let _ = args.SetHandled(true);
                            if !repeat {
                                let _ = proxy.send_event(AppEvent::PageShortcut(view, id));
                            }
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

#[cfg(not(windows))]
fn attach_accelerator_hook(_webview: &WebView, _proxy: EventLoopProxy<AppEvent>, _page: Option<usize>) {}

fn expand_wildcard_range(line: &str) -> Option<Vec<String>> {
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
fn apply_tab_zoom(webview: &WebView, factor: f64) {
    use wry::WebViewExtWindows;
    let _ = webview.zoom(factor);
    let controller = webview.controller();
    unsafe {
        let _ = controller.SetZoomFactor(factor);
    }
}

#[cfg(not(windows))]
fn apply_tab_zoom(webview: &WebView, factor: f64) {
    let _ = webview.zoom(factor);
}

#[cfg(windows)]
fn set_webview_muted(webview: &WebView, muted: bool) {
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
fn set_webview_muted(webview: &WebView, muted: bool) {
    let js = format!("document.querySelectorAll('video,audio').forEach(m => m.muted = {});", muted);
    let _ = webview.evaluate_script(&js);
}

/// Reads up to `cap` + 1 bytes from a COM stream (a longer stream comes back longer than `cap`).
#[cfg(windows)]
fn read_stream_capped(stream: &windows::Win32::System::Com::IStream, cap: usize) -> Vec<u8> {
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

/// Notices when a process of the web engine ends or hangs behind this view, notes it in crash.log
/// (never a page's address) and, when it was more than one page, brings Shunno back.
#[cfg(windows)]
fn watch_engine(webview: &WebView, whose: &'static str, page_gone: impl Fn() -> Option<AppEvent> + 'static, proxy: EventLoopProxy<AppEvent>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::ProcessFailedEventHandler;
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe {
            let _ = args.ProcessFailedKind(&mut kind);
            let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0i32);
            if let Ok(a2) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                let _ = a2.Reason(&mut reason);
                let _ = a2.ExitCode(&mut code);
            }
            let what = match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "the whole engine ended",
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "the page's process ended",
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "the page does not answer",
                COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => "a frame's process ended",
                COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "the graphics process ended",
                _ => "a helper process ended",
            };
            crashlog::write("web engine", &format!("{what} ({whose}), reason {}, exit code 0x{code:08x}", reason.0));
        }
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                // Every view reports it.
                static ONCE: AtomicBool = AtomicBool::new(false);
                if !ONCE.swap(true, Ordering::SeqCst) {
                    let _ = proxy.send_event(AppEvent::EngineGone);
                }
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
                if let Some(e) = page_gone() {
                    let _ = proxy.send_event(e);
                }
            }
            _ => {}
        }
        Ok(())
    }));
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let mut token = Default::default();
            let _ = core.add_ProcessFailed(&handler, &mut token);
        }
    }
}
#[cfg(not(windows))]
fn watch_engine(_webview: &WebView, _whose: &'static str, _page_gone: impl Fn() -> Option<AppEvent> + 'static, _proxy: EventLoopProxy<AppEvent>) {}

/// Did this page come without encryption, or from a site with a wrong certificate?
fn is_insecure(url: &str) -> bool {
    sanitizer::is_unencrypted(url) || CERT_ERRORS.with(|c| c.borrow().contains(&extract_host(url)))
}

fn show_in_little_bar(bar: &WebView, url: &str) {
    let _ = bar.evaluate_script(&format!("window.__setUrl({}, {})", serde_json::json!(url), is_insecure(url)));
}

/// Without the web engine nothing can be drawn: a plain Windows message.
fn engine_message(text: &str) {
    #[cfg(windows)]
    unsafe {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MB_TOPMOST};
        MessageBoxW(None, &HSTRING::from(text), w!("Shunno Browser"), MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST);
    }
    #[cfg(not(windows))]
    eprintln!("{text}");
}

/// Waits, ten seconds at most, until the process has ended.
fn wait_for_process(pid: u32) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 10_000);
            let _ = CloseHandle(h);
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}

/// For the pages Shunno is made of (its toolbars): they stay the page they were made with, open no
/// windows, and have none of a web page's keys (F5 would empty the toolbar, Ctrl+P print it).
fn lock_own_page(b: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    let b = b
        .with_navigation_handler(|url| url.starts_with("data:text/html") || url == "about:blank")
        .with_new_window_req_handler(|_| false);
    #[cfg(windows)]
    let b = {
        use wry::WebViewBuilderExtWindows;
        b.with_browser_accelerator_keys(false)
    };
    b
}

/// Back, Forward and Reload as the engine's own. A page can redefine `history.back`, and one that
/// crashed or hangs runs no script.
#[derive(Clone, Copy)]
enum Go {
    Back,
    Forward,
    Reload,
    Stop,
}
#[cfg(windows)]
fn go(webview: &WebView, to: Go) {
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
fn go(_webview: &WebView, _to: Go) {}

#[cfg(windows)]
fn attach_native_webview2_hooks(
    webview: &WebView,
    tab_id: usize,
    adblock_enabled: bool,
    block_images: bool,
    proxy: EventLoopProxy<AppEvent>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, ICoreWebView2_8,
    };
    use webview2_com::{IsDocumentPlayingAudioChangedEventHandler, WebResourceRequestedEventHandler};
    use windows::core::{w, Interface, PCWSTR};
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::System::Com::IStream;
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        // 0. Native Ctrl+Wheel / Pinch Zoom Synchronization
        use webview2_com::ZoomFactorChangedEventHandler;
        let mut zoom_token = Default::default();
        let zoom_proxy = proxy.clone();
        let zoom_handler = ZoomFactorChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(ctrl) = sender {
                let mut z = 1.0f64;
                if ctrl.ZoomFactor(&mut z).is_ok() {
                    let _ = zoom_proxy.send_event(AppEvent::TabZoomChanged(tab_id, z));
                }
            }
            Ok(())
        }));
        let _ = controller.add_ZoomFactorChanged(&zoom_handler, &mut zoom_token);

        let Ok(core) = controller.CoreWebView2() else {
            return;
        };

        // 0a. Navigation outcome (HTTPS-Only needs to know when an upgraded load failed)
        use webview2_com::NavigationCompletedEventHandler;
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
        let mut nav_done_token = Default::default();
        let nav_done_proxy = proxy.clone();
        let nc_controller = controller.clone();
        let nav_done_handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            page_base(&nc_controller, true);
            if let Some(args) = args.as_ref() {
                let mut id = 0u64;
                if args.NavigationId(&mut id).is_ok() {
                    place(tab_id, |p| p.ends(id));
                }
            }
            // A navigation that was cancelled leaves the old page in place: back to its filters and address.
            if let Some(wv) = sender {
                if let Some(url) = source_of(&wv) {
                    set_net_filters(&wv, tab_id, NetFilters::for_page(&url));
                    let _ = nav_done_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
                }
            }
            if let Some(args) = args {
                let mut ok = BOOL::default();
                let _ = args.IsSuccess(&mut ok);
                let mut status = Default::default();
                let _ = args.WebErrorStatus(&mut status);
                let cancelled = status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
                let _ = nav_done_proxy.send_event(AppEvent::NavigationDone(tab_id, ok.as_bool(), cancelled));
            }
            Ok(())
        }));
        let _ = core.add_NavigationCompleted(&nav_done_handler, &mut nav_done_token);

        // 0a2. Windows a page wants to open, and pages that close themselves.
        {
            use webview2_com::{NewWindowRequestedEventHandler, WindowCloseRequestedEventHandler};
            use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_SHIFT};
            let nw_proxy = proxy.clone();
            let nw_handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // Never a window of WebView2's own: it would have no address bar and no blocker.
                let _ = args.SetHandled(true);
                let mut p = windows::core::PWSTR::null();
                let url = if args.Uri(&mut p).is_ok() { webview2_com::take_pwstr(p) } else { String::new() };
                let mut clicked = BOOL::default();
                let _ = args.IsUserInitiated(&mut clicked);
                let Ok(deferral) = args.GetDeferral() else { return Ok(()) };
                let id = PERM_NEXT_ID.fetch_add(1, Ordering::Relaxed);
                let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
                let behind = held(VK_CONTROL) && !held(VK_SHIFT);
                NEW_WINDOWS.with(|w| w.borrow_mut().push(NewWindow { id, url, clicked: clicked.as_bool(), behind, args, deferral }));
                let _ = nw_proxy.send_event(AppEvent::NewWindow(id, tab_id));
                Ok(())
            }));
            let mut nw_token = Default::default();
            let _ = core.add_NewWindowRequested(&nw_handler, &mut nw_token);
            let cl_proxy = proxy.clone();
            let cl_handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = cl_proxy.send_event(AppEvent::CloseSelf(tab_id));
                Ok(())
            }));
            let mut cl_token = Default::default();
            let _ = core.add_WindowCloseRequested(&cl_handler, &mut cl_token);
        }

        // 0a3. A wrong certificate: the engine shows its warning page and lets the user go on. The
        // address bar keeps saying so afterwards.
        if let Ok(c14) = core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_14>() {
            let cert = webview2_com::ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut p = windows::core::PWSTR::null();
                if args.RequestUri(&mut p).is_ok() {
                    let host = extract_host(&webview2_com::take_pwstr(p));
                    CERT_ERRORS.with(|c| c.borrow_mut().insert(host));
                }
                Ok(())
            }));
            let mut cert_token = Default::default();
            let _ = c14.add_ServerCertificateErrorDetected(&cert, &mut cert_token);
        }

        // 0b. The address: of every new document, and of changes within one (pushState).
        use webview2_com::{ContentLoadingEventHandler, SourceChangedEventHandler};
        let mut src_token = Default::default();
        let src_proxy = proxy.clone();
        let src_handler = SourceChangedEventHandler::create(Box::new(move |sender, args| {
            let mut new_document = BOOL::default();
            if let Some(args) = args {
                let _ = args.IsNewDocument(&mut new_document);
            }
            place(tab_id, |p| if new_document.as_bool() { p.arrives(None) } else { p.moved() });
            if let Some(url) = sender.and_then(|wv| source_of(&wv)) {
                let _ = src_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
            }
            Ok(())
        }));
        let _ = core.add_SourceChanged(&src_handler, &mut src_token);
        // Back and Forward in the toolbar follow the page's history.
        let mut hc_token = Default::default();
        let hc_proxy = proxy.clone();
        let hc_handler = webview2_com::HistoryChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(url) = sender.and_then(|wv| source_of(&wv)) {
                let _ = hc_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
            }
            Ok(())
        }));
        let _ = core.add_HistoryChanged(&hc_handler, &mut hc_token);
        // A new document at the same address, too.
        let mut cl_token = Default::default();
        let cl_proxy = proxy.clone();
        let cl_controller = controller.clone();
        let cl_handler = ContentLoadingEventHandler::create(Box::new(move |sender, args| {
            page_base(&cl_controller, false);
            let (mut id, mut failed) = (0u64, windows::Win32::Foundation::BOOL(0));
            if args.is_some_and(|a| a.NavigationId(&mut id).is_ok() && a.IsErrorPage(&mut failed).is_ok()) {
                place(tab_id, |p| {
                    p.arrives(Some(id));
                    p.failed = failed.as_bool();
                });
            }
            if let Some(url) = sender.and_then(|wv| source_of(&wv)) {
                let _ = cl_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
            }
            Ok(())
        }));
        let _ = core.add_ContentLoading(&cl_handler, &mut cl_token);

        // 0c. A video goes full screen: the engine makes it as large as its own view and leaves the
        // rest to Shunno.
        {
            use webview2_com::ContainsFullScreenElementChangedEventHandler;
            let mut fs_token = Default::default();
            let fs_proxy = proxy.clone();
            let fs_handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                let mut on = BOOL::default();
                if sender.is_some_and(|wv| wv.ContainsFullScreenElement(&mut on).is_ok()) {
                    let _ = fs_proxy.send_event(AppEvent::PageFullscreen(tab_id, on.as_bool()));
                }
                Ok(())
            }));
            let _ = core.add_ContainsFullScreenElementChanged(&fs_handler, &mut fs_token);
        }

        // 1. Native Tab Audio Playing State Listener (ICoreWebView2_8)
        if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
            let mut audio_token = Default::default();
            let audio_proxy = proxy.clone();
            let audio_handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    if let Ok(wv8) = wv.cast::<ICoreWebView2_8>() {
                        let mut playing = BOOL::default();
                        if wv8.IsDocumentPlayingAudio(&mut playing).is_ok() {
                            let _ = audio_proxy.send_event(AppEvent::TabAudioChanged(tab_id, playing.as_bool()));
                        }
                    }
                }
                Ok(())
            }));
            let _ = core8.add_IsDocumentPlayingAudioChanged(&audio_handler, &mut audio_token);
        }

        // 1b. Site icon for the tab strip (ICoreWebView2_15): fetched as PNG whenever it changes.
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_15, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG};
            use webview2_com::{FaviconChangedEventHandler, GetFaviconCompletedHandler};
            if let Ok(core15) = core.cast::<ICoreWebView2_15>() {
                let mut fav_token = Default::default();
                let fav_proxy = proxy.clone();
                let fav_handler = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                    let Some(wv) = sender else { return Ok(()) };
                    let Ok(wv15) = wv.cast::<ICoreWebView2_15>() else { return Ok(()) };
                    let px = fav_proxy.clone();
                    let done = GetFaviconCompletedHandler::create(Box::new(move |hr, stream| {
                        let mut url = String::new();
                        if let (true, Some(stream)) = (hr.is_ok(), stream) {
                            let bytes = read_stream_capped(&stream, 64 * 1024);
                            if !bytes.is_empty() && bytes.len() <= 64 * 1024 && bytes.starts_with(b"\x89PNG") {
                                url = format!("data:image/png;base64,{}", extensions::base64(&bytes));
                            }
                        }
                        let _ = px.send_event(AppEvent::TabFavicon(tab_id, url));
                        Ok(())
                    }));
                    let _ = wv15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done);
                    Ok(())
                }));
                let _ = core15.add_FaviconChanged(&fav_handler, &mut fav_token);
            }
        }

        // 2. Native AdBlocker & Stream Sniffer (ICoreWebView2_2)
        let Ok(core2) = core.cast::<ICoreWebView2_2>() else {
            return;
        };
        let Ok(env) = core2.Environment() else {
            return;
        };

        // Only intercept known ad/tracker URL patterns so 99% of page traffic runs at full native Chromium speed
        // Request policy: Brave's adblock engine for every request (all frames and workers), plus
        // image blocking when images are off for this site. One handler re-checks each request.
        TAB_NET_POLICY.with(|m| m.borrow_mut().insert(tab_id, (adblock_enabled, block_images)));
        // Site settings that WebView2 applies per navigation: set them for the site being opened.
        // Changes made inside NavigationStarting apply to that navigation (WebView2 settings docs).
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings2;
            use webview2_com::NavigationStartingEventHandler;
            let mut ns_token = Default::default();
            let ns_proxy = proxy.clone();
            let ns_controller = controller.clone();
            let ns_handler = NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut p = windows::core::PWSTR::null();
                if args.Uri(&mut p).is_err() {
                    return Ok(());
                }
                let uri = webview2_com::take_pwstr(p);
                let (mut id, mut by_user, mut stopped) = (0u64, BOOL::default(), BOOL::default());
                let _ = (args.NavigationId(&mut id), args.IsUserInitiated(&mut by_user), args.Cancel(&mut stopped));
                // (Shunno's warning page is a data: address, which no page can open in a tab.)
                place(tab_id, |p| p.starts(id, by_user.as_bool() || uri.starts_with("data:"), stopped.as_bool()));
                if let Some(url) = source_of(&sender) {
                    let _ = ns_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
                }
                // A zoom made with the wheel ends with the page, and its end is reported like a wish of the
                // user. As the host's own zoom it stays, until the next site's is set.
                let mut zoom = 0.0;
                if ns_controller.ZoomFactor(&mut zoom).is_ok() {
                    let _ = ns_controller.SetZoomFactor(zoom);
                }
                let host = extract_host(&uri);
                let pol = state::site_policy_for(&host);
                TAB_NET_POLICY.with(|m| m.borrow_mut().insert(tab_id, (pol.adblock, !pol.images_enabled)));
                set_net_filters(&sender, tab_id, NetFilters::for_page(&uri));
                // Scriptlets of the filter lists (##+js rules) for the page being opened: all sites,
                // YouTube included, as in Brave.
                drop_scriptlets(&sender, tab_id, |h| h != scriptlets::leads_to(&host));
                with_scriptlets(&sender, tab_id, &uri, || {});
                if let Ok(settings) = sender.Settings() {
                    let _ = settings.SetIsScriptEnabled(pol.js_enabled);
                    if let (Some(desktop), Ok(s2)) = (DESKTOP_UA.get(), settings.cast::<ICoreWebView2Settings2>()) {
                        let want = if pol.mobile_ua { MOBILE_UA } else { desktop.as_str() };
                        let _ = s2.SetUserAgent(&windows::core::HSTRING::from(want));
                    }
                }
                Ok(())
            }));
            let _ = core.add_NavigationStarting(&ns_handler, &mut ns_token);
            // Its frames bring sites of their own: a video of another site in the page.
            let fs_handler = NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut p = windows::core::PWSTR::null();
                if args.Uri(&mut p).is_ok() {
                    let uri = webview2_com::take_pwstr(p);
                    if TAB_NET_POLICY.with(|m| m.borrow().get(&tab_id).is_some_and(|p| p.0)) {
                        with_scriptlets(&sender, tab_id, &uri, || {});
                    }
                }
                Ok(())
            }));
            let mut fs_token = Default::default();
            let _ = core.add_FrameNavigationStarting(&fs_handler, &mut fs_token);
            hide_in_frames(&core, tab_id);
        }
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
            };
            // Every request until the first page says otherwise (set_net_filters).
            set_net_filters(&core, tab_id, NetFilters::All);

            let mut token = Default::default();
            let env_for_ad = env.clone();
            let ad_proxy = proxy.clone();
            let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut uri = String::new();
                let mut method = String::from("GET");
                let mut origin = String::new();
                if let Ok(req) = args.Request() {
                    let mut p = windows::core::PWSTR::null();
                    if req.Uri(&mut p).is_ok() {
                        uri = webview2_com::take_pwstr(p);
                    }
                    let mut m = windows::core::PWSTR::null();
                    if req.Method(&mut m).is_ok() {
                        method = webview2_com::take_pwstr(m);
                    }
                    let mut o = windows::core::PWSTR::null();
                    if req.Headers().is_ok_and(|h| h.GetHeader(w!("Origin"), &mut o).is_ok()) {
                        origin = webview2_com::take_pwstr(o);
                    }
                }
                let mut ctx = Default::default();
                let _ = args.ResourceContext(&mut ctx);
                let (adblock_enabled, block_images) = TAB_NET_POLICY.with(|m| m.borrow().get(&tab_id).copied()).unwrap_or((true, false));
                let is_blocked_image = block_images && ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE;

                let mut verdict = if is_blocked_image { blocker::Verdict::Block } else { blocker::Verdict::Allow };
                let (mut req_type, mut is_main_document) = ("image", false);
                if adblock_enabled && !is_blocked_image && uri.starts_with("http") {
                    let mut page = String::new();
                    if let Some(wv) = sender.as_ref() {
                        let mut p = windows::core::PWSTR::null();
                        if wv.Source(&mut p).is_ok() {
                            page = webview2_com::take_pwstr(p);
                        }
                    }
                    req_type = match ctx {
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                            || c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                        _ => "other",
                    };
                    // Never block the page itself (a main-frame document); Brave shows an
                    // interstitial there, a blank tab would just look broken.
                    // Source still names the previous page while the next one is requested, so the
                    // main-frame target recorded at NavigationStarting is checked too.
                    is_main_document = ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                        && (page.is_empty() || page == uri || MAIN_NAV.with(|m| m.borrow().get(&tab_id).is_some_and(|n| *n == uri)));
                    if !is_main_document {
                        let source = if page.starts_with("http") { page.as_str() } else { uri.as_str() };
                        verdict = blocker::global().verdict(&uri, source, req_type, &method);
                    }
                }
                if let blocker::Verdict::Rewrite(to) = &verdict {
                    // The engine sends the request to the new address; the page does not notice.
                    if let Ok(req) = args.Request() {
                        let _ = req.SetUri(&windows::core::HSTRING::from(to.as_str()));
                    }
                    return Ok(());
                }
                let (mime, body): (String, Vec<u8>) = match verdict {
                    blocker::Verdict::Allow | blocker::Verdict::Rewrite(_) => {
                        if req_type == "subdocument" && !is_main_document {
                            hold_frame(&args, tab_id, &uri);
                        }
                        return Ok(()); // no response set: the request goes on
                    }
                    blocker::Verdict::Replace(mime, body) => (mime, body),
                    // An advertisement's frame is left empty: an error page would be drawn in it.
                    blocker::Verdict::Block if req_type == "subdocument" => ("text/html".into(), Vec::new()),
                    blocker::Verdict::Block => (String::new(), Vec::new()),
                };
                let answer = if mime.is_empty() {
                    env_for_ad.CreateWebResourceResponse(None::<&IStream>, 403, w!("Forbidden"), PCWSTR::null())?
                } else {
                    // Any page may read a stand-in, also one asked for with the site's cookies.
                    let who = if origin.is_empty() || origin.contains(['\r', '\n']) { "*" } else { origin.as_str() };
                    let headers = format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: {who}\r\nAccess-Control-Allow-Credentials: true\r\nTiming-Allow-Origin: *");
                    let content = windows::Win32::UI::Shell::SHCreateMemStream(Some(&body));
                    env_for_ad.CreateWebResourceResponse(content.as_ref(), 200, w!("OK"), &windows::core::HSTRING::from(headers))?
                };
                let _ = args.SetResponse(&answer);
                if !is_blocked_image {
                    let _ = ad_proxy.send_event(AppEvent::AdBlocked);
                }
                Ok(())
            }));

            let _ = core.add_WebResourceRequested(&handler, &mut token);
        }



        // 2b. Native IDM-Class HTTP Response Media Sniffer (ICoreWebView2_2::add_WebResourceResponseReceived)
        use webview2_com::WebResourceResponseReceivedEventHandler;
        let mut resp_token = Default::default();
        let resp_proxy = proxy.clone();
        let resp_handler = WebResourceResponseReceivedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else { return Ok(()); };
            let Ok(req) = args.Request() else { return Ok(()); };
            let mut uri_ptr = windows::core::PWSTR::null();
            if req.Uri(&mut uri_ptr).is_err() { return Ok(()); }
            let raw_uri = webview2_com::take_pwstr(uri_ptr);
            if !raw_uri.starts_with("http") { return Ok(()); }

            let Ok(resp) = args.Response() else { return Ok(()); };
            let Ok(headers) = resp.Headers() else { return Ok(()); };

            let mut ct_ptr = windows::core::PWSTR::null();
            let content_type = if headers.GetHeader(w!("content-type"), &mut ct_ptr).is_ok() {
                webview2_com::take_pwstr(ct_ptr).to_ascii_lowercase()
            } else {
                String::new()
            };

            let mut cl_ptr = windows::core::PWSTR::null();
            let content_len: u64 = if headers.GetHeader(w!("content-length"), &mut cl_ptr).is_ok() {
                webview2_com::take_pwstr(cl_ptr).trim().parse::<u64>().unwrap_or(0)
            } else {
                0
            };

            let lower_uri = raw_uri.to_ascii_lowercase();
            let is_media_ct = content_type.starts_with("video/")
                || content_type.starts_with("audio/")
                || content_type.contains("mpegurl")
                || content_type.contains("dash+xml")
                || content_type.contains("x-matroska");

            let is_large_enough = content_len == 0 || content_len >= 65_536 || content_type.contains("mpegurl") || content_type.contains("dash+xml");

            if is_media_ct && is_large_enough {
                let mut clean_uri = raw_uri;
                if lower_uri.contains("googlevideo.com/videoplayback") {
                    // Strip transient MSE byte-range parameters so NativeDownloadEngine downloads the complete stream
                    let mut parts: Vec<&str> = Vec::new();
                    if let Some((base, q)) = clean_uri.split_once('?') {
                        for kv in q.split('&') {
                            if !kv.starts_with("range=") && !kv.starts_with("rbuf=") && !kv.starts_with("rn=") {
                                parts.push(kv);
                            }
                        }
                        clean_uri = format!("{}?{}", base, parts.join("&"));
                    }
                }
                let ext = if content_type.contains("mpegurl") {
                    ".M3U8"
                } else if content_type.contains("dash+xml") {
                    ".MPD"
                } else if content_type.contains("webm") {
                    ".WEBM"
                } else if content_type.contains("matroska") {
                    ".MKV"
                } else if content_type.starts_with("audio/") {
                    ".M4A"
                } else {
                    ".MP4"
                };
                let size_label = if content_len > 0 {
                    downloader::format_human_size(content_len)
                } else {
                    "Stream".to_string()
                };
                let _ = resp_proxy.send_event(AppEvent::NativeStreamCaptured(
                    tab_id,
                    clean_uri,
                    ext.to_string(),
                    size_label,
                ));
            }
            Ok(())
        }));
        let _ = core2.add_WebResourceResponseReceived(&resp_handler, &mut resp_token);


        // 2b. Permissions: hold every request (deferral) and let Shunno answer from saved decisions
        //     or by asking in the toolbar. WebView2 must not keep its own copy of the decision.
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2PermissionRequestedEventArgs3, COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_STATE_DENY,
            };
            use webview2_com::PermissionRequestedEventHandler;
            let perm_proxy = proxy.clone();
            let perm_handler = PermissionRequestedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                let _ = args.PermissionKind(&mut kind);
                let mut uri_ptr = windows::core::PWSTR::null();
                let uri = if args.Uri(&mut uri_ptr).is_ok() { webview2_com::take_pwstr(uri_ptr) } else { String::new() };
                if let Ok(a3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                    let _ = a3.SetSavesInProfile(false);
                }
                let Some(origin) = passwords::origin_of(&uri) else {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                    return Ok(());
                };
                let Ok(deferral) = args.GetDeferral() else { return Ok(()) };
                let id = PERM_NEXT_ID.fetch_add(1, Ordering::Relaxed);
                PERM_PENDING.with(|q| {
                    q.borrow_mut().push(PendingPermission { id, tab_id, origin, kind: permission_key(kind), private: false, asked: Asked::Engine(args.clone(), deferral) })
                });
                let _ = perm_proxy.send_event(AppEvent::PermissionRequest(id));
                Ok(())
            }));
            let mut perm_token = Default::default();
            let _ = core.add_PermissionRequested(&perm_handler, &mut perm_token);
        }

        // 2c. No connection: WebView2's own error page carries the Edge logo. Replace it, once the
        //     navigation has failed for a network reason, with a plain page. Certificate and other
        //     errors keep the built in page (it is the warning for those).
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::*;
            use webview2_com::{ExecuteScriptCompletedHandler, NavigationCompletedEventHandler};
            let nav_handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut ok = windows::Win32::Foundation::BOOL(1);
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                let _ = args.IsSuccess(&mut ok);
                if ok.as_bool() || args.WebErrorStatus(&mut status).is_err() {
                    return Ok(());
                }
                let offline = status == COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET;
                if offline && !https_guard::global().is_trying(tab_id) {
                    let js = windows::core::HSTRING::from(OFFLINE_PAGE_JS);
                    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
                    let _ = sender.ExecuteScript(&js, &done);
                }
                Ok(())
            }));
            let mut nav_token = Default::default();
            let _ = core.add_NavigationCompleted(&nav_handler, &mut nav_token);
        }

        // 3. Native WebView2 Download Engine Bridge (ICoreWebView2_4::add_DownloadStarting)
        // Keeps WebView2's native download stream alive (100% compatible with Cloudflare, GDrive, HubCloud, POST, blob:)
        // while routing files cleanly into ShunnoBrowser\<Category> and displaying live progress in Shunno's Downloads panel.
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED,
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED, ICoreWebView2_4,
        };
        use webview2_com::{
            BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
            StateChangedEventHandler,
        };
        if let Ok(core4) = core.cast::<ICoreWebView2_4>() {
            let mut dl_token = Default::default();
            let dl_proxy = proxy.clone();
            let dl_handler = DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()); };
                let Ok(op) = args.DownloadOperation() else { return Ok(()); };

                // Hide Edge's default popup while keeping the native download running
                let _ = args.SetHandled(true);

                let mut uri_ptr = windows::core::PWSTR::null();
                let uri = if op.Uri(&mut uri_ptr).is_ok() {
                    webview2_com::take_pwstr(uri_ptr)
                } else {
                    String::new()
                };

                let mut default_path_ptr = windows::core::PWSTR::null();
                let default_name = if args.ResultFilePath(&mut default_path_ptr).is_ok() {
                    let p = webview2_com::take_pwstr(default_path_ptr);
                    std::path::Path::new(&p)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("download.bin")
                        .to_string()
                } else {
                    "download.bin".to_string()
                };

                let safe_name = downloader::sanitize_download_filename(&default_name);
                let category = downloader::detect_download_category(&safe_name);
                let target_dir = BrowserStorage::downloads_root_dir().join(&category);
                let _ = fs::create_dir_all(&target_dir);
                // WebView2 writes to a temporary file until the end, so a name can be free on disk yet
                // already promised to another running download: both are checked.
                let stem = std::path::Path::new(&safe_name).file_stem().and_then(|s| s.to_str()).unwrap_or("file").to_string();
                let ext = std::path::Path::new(&safe_name).extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
                let mut dest_path = target_dir.join(&safe_name);
                let mut n = 1;
                while dest_path.exists() || NATIVE_DESTS.with(|d| d.borrow().contains(&dest_path.to_string_lossy().to_lowercase())) {
                    dest_path = target_dir.join(format!("{stem} ({n}){ext}"));
                    n += 1;
                }
                let dest_str = dest_path.to_string_lossy().to_string();
                let dest_key = dest_str.to_lowercase();
                NATIVE_DESTS.with(|d| d.borrow_mut().insert(dest_key.clone()));
                let wide_dest: Vec<u16> = dest_str.encode_utf16().chain(Some(0)).collect();
                let _ = args.SetResultFilePath(PCWSTR::from_raw(wide_dest.as_ptr()));

                let mut total_bytes: i64 = -1;
                let _ = op.TotalBytesToReceive(&mut total_bytes);

                let dl_id = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(1)
                    .wrapping_mul(1000)
                    + rand::random::<u16>() as u64 % 1000;
                // Keep the operation so the Downloads panel can really pause, resume and cancel it.
                NATIVE_OPS.with(|ops| {
                    ops.borrow_mut().insert(dl_id, op.clone());
                });

                if uri.starts_with("https://") || uri.starts_with("http://") {
                    let _ = dl_proxy.send_event(AppEvent::TakeoverCandidate {
                        native_id: dl_id,
                        tab_id,
                        url: uri.clone(),
                        file_name: safe_name.clone(),
                        total: u64::try_from(total_bytes).ok().filter(|&t| t > 0),
                    });
                }
                let _ = dl_proxy.send_event(AppEvent::NativeDownloadStarted {
                    id: dl_id,
                    tab_id,
                    url: uri,
                    file_name: safe_name,
                    saved_path: dest_str.clone(),
                    total_bytes,
                });

                let mut b_token = Default::default();
                let b_proxy = dl_proxy.clone();
                let last_time = std::sync::Mutex::new((std::time::Instant::now(), 0u64));
                let b_handler = BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(dl_op) = sender {
                        let mut rec: i64 = 0;
                        let mut tot: i64 = -1;
                        let _ = dl_op.BytesReceived(&mut rec);
                        let _ = dl_op.TotalBytesToReceive(&mut tot);
                        let rec_u = rec.max(0) as u64;
                        if let Ok(mut guard) = last_time.lock() {
                            let elapsed_ms = guard.0.elapsed().as_millis() as u64;
                            if elapsed_ms >= 300 {
                                let spd = (rec_u.saturating_sub(guard.1) * 1000) / elapsed_ms.max(1);
                                *guard = (std::time::Instant::now(), rec_u);
                                let _ = b_proxy.send_event(AppEvent::NativeDownloadProgress {
                                    id: dl_id,
                                    received: rec_u,
                                    total: tot,
                                    speed_bps: spd,
                                });
                            }
                        }
                    }
                    Ok(())
                }));
                let _ = op.add_BytesReceivedChanged(&b_handler, &mut b_token);

                let mut s_token = Default::default();
                let s_proxy = dl_proxy.clone();
                let final_p = dest_str;
                let s_handler = StateChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(dl_op) = sender {
                        let mut st = Default::default();
                        if dl_op.State(&mut st).is_ok() {
                            if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                                NATIVE_DESTS.with(|d| d.borrow_mut().remove(&dest_key));
                                NATIVE_OPS.with(|ops| {
                                    ops.borrow_mut().remove(&dl_id);
                                });
                                let _ = s_proxy.send_event(AppEvent::NativeDownloadFinished {
                                    id: dl_id,
                                    ok: true,
                                    final_path: Some(final_p.clone()),
                                    err_msg: None,
                                });
                            } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                                let mut reason = Default::default();
                                let _ = dl_op.InterruptReason(&mut reason);
                                let mut can_resume = windows::Win32::Foundation::BOOL::default();
                                let _ = dl_op.CanResume(&mut can_resume);
                                if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                                    // Pause() reports itself as an interruption; it is not a failure.
                                    let _ = s_proxy.send_event(AppEvent::NativeDownloadPaused { id: dl_id, reason: None });
                                } else if reason != COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED && can_resume.as_bool() {
                                    let _ = s_proxy.send_event(AppEvent::NativeDownloadPaused {
                                        id: dl_id,
                                        reason: Some(format!("Interrupted (reason {}), press Resume", reason.0)),
                                    });
                                } else {
                                    NATIVE_DESTS.with(|d| d.borrow_mut().remove(&dest_key));
                                    NATIVE_OPS.with(|ops| {
                                        ops.borrow_mut().remove(&dl_id);
                                    });
                                    let msg = if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                                        "Cancelled".to_string()
                                    } else {
                                        format!("Download interrupted (reason {})", reason.0)
                                    };
                                    let _ = s_proxy.send_event(AppEvent::NativeDownloadFinished {
                                        id: dl_id,
                                        ok: false,
                                        final_path: None,
                                        err_msg: Some(msg),
                                    });
                                }
                            }
                        }
                    }
                    Ok(())
                }));
                let _ = op.add_StateChanged(&s_handler, &mut s_token);

                Ok(())
            }));
            let _ = core4.add_DownloadStarting(&dl_handler, &mut dl_token);
        }

        // 4. Native WebView2 ContextMenuRequested Hook:
        //    - Replace "Open link in new window" with "Open link in new tab"
        //    - Add "Download link with Shunno" on all HTTP(S) webpage links
        //    - Add "Download media with Shunno" on right-clicked media/image sources
        use webview2_com::ContextMenuRequestedEventHandler;
        use webview2_com::CustomItemSelectedEventHandler;
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, ICoreWebView2Environment9, ICoreWebView2_11,
        };
        if let (Ok(core11), Ok(env9)) = (core.cast::<ICoreWebView2_11>(), env.cast::<ICoreWebView2Environment9>()) {
            let mut ctx_token = Default::default();
            let ctx_proxy = proxy.clone();
            let ctx_handler = ContextMenuRequestedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()); };
                let Ok(target) = args.ContextMenuTarget() else { return Ok(()); };
                let Ok(items) = args.MenuItems() else { return Ok(()); };

                let mut insert_pos = 0u32;
                let mut added_link_uri = String::new();

                // Selected text: "Search <engine> for “…”" at the top of the menu.
                let mut has_sel = windows::Win32::Foundation::BOOL::default();
                let _ = target.HasSelection(&mut has_sel);
                if has_sel.as_bool() {
                    let mut sel_ptr = windows::core::PWSTR::null();
                    if target.SelectionText(&mut sel_ptr).is_ok() {
                        let query = sanitizer::selection_query(&webview2_com::take_pwstr(sel_ptr));
                        if !query.is_empty() {
                            let engine = search_engine_label().lock().map(|g| g.clone()).unwrap_or_default();
                            let shown: String = if query.chars().count() > 28 {
                                format!("{}\u{2026}", query.chars().take(27).collect::<String>().trim_end())
                            } else {
                                query.clone()
                            };
                            let label = windows::core::HSTRING::from(format!("Search {engine} for \u{201C}{shown}\u{201D}"));
                            if let Ok(search_item) = env9.CreateContextMenuItem(&label, None::<&IStream>, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND) {
                                let mut s_token = Default::default();
                                let s_proxy = ctx_proxy.clone();
                                let s_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = s_proxy.send_event(AppEvent::SearchSelection(tab_id, query.clone()));
                                    Ok(())
                                }));
                                let _ = search_item.add_CustomItemSelected(&s_handler, &mut s_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &search_item);
                                insert_pos += 1;
                            }
                        }
                    }
                }

                let mut has_link = windows::Win32::Foundation::BOOL::default();
                let _ = target.HasLinkUri(&mut has_link);
                if has_link.as_bool() {
                    let mut link_ptr = windows::core::PWSTR::null();
                    if target.LinkUri(&mut link_ptr).is_ok() {
                        let link_uri = webview2_com::take_pwstr(link_ptr);
                        if link_uri.starts_with("http://") || link_uri.starts_with("https://") {
                            let mut count = 0u32;
                            let _ = items.Count(&mut count);
                            let mut idx = 0u32;
                            while idx < count {
                                if let Ok(item) = items.GetValueAtIndex(idx) {
                                    let mut name_ptr = windows::core::PWSTR::null();
                                    if item.Name(&mut name_ptr).is_ok() {
                                        let name = webview2_com::take_pwstr(name_ptr);
                                        if name.eq_ignore_ascii_case("openLinkInNewWindow") {
                                            let _ = items.RemoveValueAtIndex(idx);
                                            count -= 1;
                                            continue;
                                        }
                                    }
                                }
                                idx += 1;
                            }

                            if let Ok(new_tab_item) = env9.CreateContextMenuItem(
                                w!("Open link in new tab"),
                                None::<&IStream>,
                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                            ) {
                                let mut sel_token = Default::default();
                                let sel_proxy = ctx_proxy.clone();
                                let sel_uri = link_uri.clone();
                                let sel_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = sel_proxy.send_event(AppEvent::NewWindowBlockedOrOpened(tab_id, sel_uri.clone()));
                                    Ok(())
                                }));
                                let _ = new_tab_item.add_CustomItemSelected(&sel_handler, &mut sel_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &new_tab_item);
                                insert_pos += 1;
                            }

                            if let Ok(dl_link_item) = env9.CreateContextMenuItem(
                                w!("Download link with Shunno"),
                                None::<&IStream>,
                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                            ) {
                                let mut dl_sel_token = Default::default();
                                let dl_sel_proxy = ctx_proxy.clone();
                                let dl_sel_uri = link_uri.clone();
                                let dl_sel_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = dl_sel_proxy.send_event(AppEvent::DownloadIntercepted(tab_id, dl_sel_uri.clone()));
                                    Ok(())
                                }));
                                let _ = dl_link_item.add_CustomItemSelected(&dl_sel_handler, &mut dl_sel_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &dl_link_item);
                                insert_pos += 1;
                            }

                            added_link_uri = link_uri;
                        }
                    }
                }

                let mut has_src = windows::Win32::Foundation::BOOL::default();
                let _ = target.HasSourceUri(&mut has_src);
                if has_src.as_bool() {
                    let mut src_ptr = windows::core::PWSTR::null();
                    if target.SourceUri(&mut src_ptr).is_ok() {
                        let src_uri = webview2_com::take_pwstr(src_ptr);
                        if (src_uri.starts_with("http://") || src_uri.starts_with("https://"))
                            && src_uri != added_link_uri
                        {
                            if let Ok(dl_media_item) = env9.CreateContextMenuItem(
                                w!("Download media with Shunno"),
                                None::<&IStream>,
                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                            ) {
                                let mut m_token = Default::default();
                                let m_proxy = ctx_proxy.clone();
                                let m_uri = src_uri.clone();
                                let m_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = m_proxy.send_event(AppEvent::DownloadIntercepted(tab_id, m_uri.clone()));
                                    Ok(())
                                }));
                                let _ = dl_media_item.add_CustomItemSelected(&m_handler, &mut m_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &dl_media_item);
                            }
                        }
                    }
                }

                // Element picker (uBlock style), last in the menu, starting at the clicked element.
                if let Ok(pick_item) = env9.CreateContextMenuItem(w!("Hide Element on Page\u{2026}"), None::<&IStream>, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND) {
                    let mut p_token = Default::default();
                    let p_proxy = ctx_proxy.clone();
                    let p_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                        let _ = p_proxy.send_event(AppEvent::StartPicker(tab_id));
                        Ok(())
                    }));
                    let _ = pick_item.add_CustomItemSelected(&p_handler, &mut p_token);
                    let mut count = 0u32;
                    let _ = items.Count(&mut count);
                    let _ = items.InsertValueAtIndex(count, &pick_item);
                }
                Ok(())
            }));
            let _ = core11.add_ContextMenuRequested(&ctx_handler, &mut ctx_token);
        }
    }
}

#[cfg(not(windows))]
fn attach_native_webview2_hooks(
    _webview: &WebView,
    _tab_id: usize,
    _adblock_enabled: bool,
    _block_images: bool,
    _proxy: EventLoopProxy<AppEvent>,
) {
}

fn create_tab_webview(
    window: &Window,
    web_context: &mut WebContext,
    tab_id: usize,
    url: &str,
    policy: &SitePolicy,
    global: &GlobalSettings,
    ipc_token: &str,
    proxy: EventLoopProxy<AppEvent>,
    incognito: bool,
) -> wry::Result<WebView> {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let content_h = (size.height - CHROME_BAR_HEIGHT).max(100.0);
    let user_js = load_approved_user_scripts(&global.approved_script_hashes);
    let init_script = build_content_init_script(policy, global, ipc_token, &user_js);

    let title_proxy = proxy.clone();
    let nav_proxy = proxy.clone();

    let mut builder = WebViewBuilder::new_as_child(window)
        // Painted in the theme colour until the page draws (no white flash on new tabs in dark mode),
        // and hidden until layout_webviews places it.
        .with_background_color(page_background(global.full_dark_mode))
        // wry turns WebView2's Ctrl+mouse wheel and pinch zoom off unless asked. The change comes
        // back through ZoomFactorChanged (TabZoomChanged), which keeps the toolbar and the per site zoom in step.
        .with_hotkeys_zoom(true)
        .with_visible(false);
    #[cfg(windows)]
    {
        use wry::WebViewBuilderExtWindows;
        builder = builder
            .with_additional_browser_args(state::browser_args(global.force_dark_pages))
            .with_theme(page_theme(global.full_dark_mode));
    }
    if policy.mobile_ua {
        // Real HTTP User-Agent (and navigator.userAgent), so servers send their mobile site.
        builder = builder.with_user_agent(MOBILE_UA);
    }
    let wv = builder
        .with_web_context(web_context)
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, CHROME_BAR_HEIGHT).into(),
            size: LogicalSize::new(size.width.max(1.0), content_h).into(),
        })
        // No URL here: the page script is installed first (below), then the first page is opened.
        // Private tabs get a separate in-memory WebView2 InPrivate session: no shared cookies, storage, cache or passwords.
        .with_incognito(incognito)
        .with_document_title_changed_handler(move |new_title| {
            let _ = title_proxy.send_event(AppEvent::TabTitleChanged(tab_id, new_title));
        })
        .with_navigation_handler(move |nav_url| {
            match https_guard::global().decide(tab_id, &nav_url) {
                https_guard::Decision::Upgrade(to) => {
                    let _ = nav_proxy.send_event(AppEvent::NavigateTab(tab_id, to));
                    return false;
                }
                https_guard::Decision::Continue(to) => {
                    let _ = nav_proxy.send_event(AppEvent::LeaveWarning(tab_id, to));
                    return false;
                }
                https_guard::Decision::Interstitial(insecure) => {
                    let _ = nav_proxy.send_event(AppEvent::HttpsInterstitial(tab_id, insecure, false));
                    return false;
                }
                https_guard::Decision::Allow => {}
            }
            let target = nav_url.split('#').next().unwrap_or("").to_string();
            MAIN_NAV.with(|m| m.borrow_mut().insert(tab_id, target));
            true
        })
        .build()?;

    // A tab that was unloaded gets a new view, which counts its navigations from the beginning.
    PLACES.with(|p| p.borrow_mut().insert(tab_id, state::Place::default()));
    listen_to_page(&wv, tab_id, ipc_token, proxy.clone());
    attach_accelerator_hook(&wv, proxy.clone(), Some(tab_id));
    watch_engine(&wv, "a tab", move || Some(AppEvent::PageFullscreen(tab_id, false)), proxy.clone());
    attach_native_webview2_hooks(&wv, tab_id, policy.adblock, !policy.images_enabled, proxy);
    apply_privacy_settings(&wv, global.save_passwords && !incognito, global.strict_tracking);
    apply_site_settings(&wv, policy);

    if (policy.zoom - 1.0).abs() > f64::EPSILON {
        apply_tab_zoom(&wv, policy.zoom);
    }
    let first = if url == "shunno://newtab" { "about:blank" } else { url };
    if url.starts_with("chrome-extension://") {
        // An extension's own page is not a web page: no page script (it carries the IPC token and
        // hooks that would break the extension's interface).
        place(tab_id, |p| {
            p.ahead();
            p.sent();
        });
        let _ = wv.load_url(url);
    } else {
        install_wake_script(&wv, tab_id);
        #[cfg(windows)]
        let then = match ADOPT_WINDOW.with(|a| a.borrow_mut().take()) {
            Some(w) => {
                place(tab_id, |p| p.of_page = true);
                {
                    use wry::WebViewExtWindows;
                    page_base(&wv.controller(), true); // its opener can write in it as it is
                }
                Then::Become(w)
            }
            None => {
                place(tab_id, |p| p.ahead());
                Then::Open(first.to_string())
            }
        };
        #[cfg(not(windows))]
        let then = Then::Open(first.to_string());
        install_content_guard(&wv, tab_id, &init_script, then);
    }
    let _ = wv.set_visible(true);
    Ok(wv)
}

thread_local! {
    /// Per tab: the scriptlet scripts installed in it.
    static SCRIPTLETS: std::cell::RefCell<HashMap<usize, Vec<Scriptlets>>> = std::cell::RefCell::new(HashMap::new());
}

/// Which of a tab's requests WebView2 asks Shunno about. Each one asked about waits for this
/// thread, about 1 ms at best, so a page asks no more than its blocking needs.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug)]
enum NetFilters {
    /// Every request.
    All,
    /// YouTube: only the ad and tracking hosts its pages call. YouTube's own requests and the video
    /// are never blocked (Brave's lists leave them to scriptlets), so they go straight through.
    YouTube,
    /// Nothing to block on this site.
    None,
}

#[cfg(windows)]
const YOUTUBE_NET_FILTERS: &[&str] = &[
    "*://*.doubleclick.net/*",
    "*://*.googlesyndication.com/*",
    "*://*.googleadservices.com/*",
    "*://*.googletagservices.com/*",
    "*://*.googletagmanager.com/*",
    "*://*.google-analytics.com/*",
    "*://*.google.com/pagead/*",
    "*://*.google.com/ads/*",
    "*://adservice.google.com/*",
];

#[cfg(windows)]
impl NetFilters {
    fn for_page(uri: &str) -> NetFilters {
        let host = extract_host(uri);
        let pol = state::site_policy_for(&host);
        if !uri.starts_with("http") || !pol.images_enabled {
            NetFilters::All
        } else if !pol.adblock {
            NetFilters::None
        } else if (host == "youtube.com" || host.ends_with(".youtube.com")) && blocker::rule_lines(&blocker::user_rules_text()).next().is_none() {
            // "My rules" may name anything, so with any rule there every request is checked.
            NetFilters::YouTube
        } else {
            NetFilters::All
        }
    }
    fn patterns(self) -> &'static [&'static str] {
        match self {
            NetFilters::All => &["*"],
            NetFilters::YouTube => YOUTUBE_NET_FILTERS,
            NetFilters::None => &[],
        }
    }
}

#[cfg(windows)]
fn set_net_filters(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize, want: NetFilters) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_22, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL as CTX, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL as KINDS,
    };
    use windows::core::Interface;
    let had = TAB_NET_FILTERS.with(|m| m.borrow_mut().insert(tab_id, want));
    if had == Some(want) {
        return;
    }
    // ICoreWebView2_22 also delivers requests from iframes and workers, where most ads load.
    let c22 = core.cast::<ICoreWebView2_22>().ok();
    unsafe {
        // The new ones first: no moment without filters.
        for p in want.patterns() {
            let p = windows::core::HSTRING::from(*p);
            if !c22.as_ref().is_some_and(|c| c.AddWebResourceRequestedFilterWithRequestSourceKinds(&p, CTX, KINDS).is_ok()) {
                let _ = core.AddWebResourceRequestedFilter(&p, CTX);
            }
        }
        for p in had.map(|h| h.patterns()).unwrap_or_default() {
            let p = windows::core::HSTRING::from(*p);
            if !c22.as_ref().is_some_and(|c| c.RemoveWebResourceRequestedFilterWithRequestSourceKinds(&p, CTX, KINDS).is_ok()) {
                let _ = core.RemoveWebResourceRequestedFilter(&p, CTX);
            }
        }
    }
}

/// One site's scriptlets in a tab. The script checks the site itself, so it can stay installed for
/// as long as the tab is on a page that uses it.
struct Scriptlets {
    host: String,
    /// Of the code: other after an update of the lists.
    hash: u64,
    seq: u64,
    /// WebView2 has said that it is in place (`id`), or that it could not do it.
    done: bool,
    id: Option<String>,
    /// What waits for that.
    waiting: Vec<Box<dyn FnOnce()>>,
}

/// Takes the scripts of the sites `which` picks out of the tab.
#[cfg(windows)]
fn drop_scriptlets(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize, which: impl Fn(&str) -> bool) {
    let gone: Vec<Scriptlets> = SCRIPTLETS.with(|m| {
        let mut m = m.borrow_mut();
        let have = m.entry(tab_id).or_default();
        let (gone, kept) = std::mem::take(have).into_iter().partition(|s| which(&s.host));
        *have = kept;
        gone
    });
    for s in gone {
        // One without an id yet is removed when its installation reports back.
        if let Some(id) = &s.id {
            unsafe {
                let _ = core.RemoveScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(id.as_str()));
            }
        }
        s.waiting.into_iter().for_each(|go| go());
    }
}

const FRAME_HIDE_JS: &str = include_str!("../assets/js/frame_hide.js");

/// The lists' hiding rules in the frames of a tab's pages: when a frame's document begins, when it is
/// read, and when everything in it is there.
#[cfg(windows)]
fn hide_in_frames(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Frame, ICoreWebView2Frame2, ICoreWebView2_4};
    use webview2_com::*;
    use windows::core::{Interface, HSTRING};
    fn run(frame: &ICoreWebView2Frame2, call: String, then: impl FnOnce(String) + 'static) {
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
            then(answer);
            Ok(())
        }));
        let _ = unsafe { frame.ExecuteScript(&HSTRING::from(format!("({}).{call}", FRAME_HIDE_JS.trim())), &done) };
    }
    fn hide(frame: &ICoreWebView2Frame2, css: &str) {
        let rules: Vec<&str> = css.lines().filter(|l| !l.is_empty()).collect();
        if !rules.is_empty() {
            run(frame, format!("hide({})", serde_json::json!(rules)), |_| {});
        }
    }
    let Ok(core4) = core.cast::<ICoreWebView2_4>() else { return };
    let made = FrameCreatedEventHandler::create(Box::new(move |_, args| {
        let Some(Ok(frame)) = args.map(|a| unsafe { a.Frame() }) else { return Ok(()) };
        let Ok(frame) = frame.cast::<ICoreWebView2Frame2>() else { return Ok(()) };
        // The address of the frame's document; empty where nothing is to be hidden.
        let url = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
        let mut token = Default::default();
        let u = url.clone();
        let starts = FrameNavigationStartingEventHandler::create(Box::new(move |_, args| {
            let mut p = windows::core::PWSTR::null();
            if args.is_some_and(|a| unsafe { a.Uri(&mut p) }.is_ok()) {
                let to = take_pwstr(p);
                let on = to.starts_with("http") && TAB_NET_POLICY.with(|m| m.borrow().get(&tab_id).is_some_and(|p| p.0));
                *u.borrow_mut() = if on && !scriptlets::is_youtube(&extract_host(&to)) { to } else { String::new() };
            }
            Ok(())
        }));
        let u = url.clone();
        let begins = FrameContentLoadingEventHandler::create(Box::new(move |frame: Option<ICoreWebView2Frame>, _| {
            let url = u.borrow().clone();
            if let Some(Ok(frame)) = frame.filter(|_| !url.is_empty()).map(|f| f.cast::<ICoreWebView2Frame2>()) {
                hide(&frame, &blocker::global().cosmetic(&url, &[], &[], true).css);
            }
            Ok(())
        }));
        // `again`: the document is complete, only what is new since then matters.
        let by_name = |again: bool| {
            let u = url.clone();
            move |frame: Option<ICoreWebView2Frame>| {
                let url = u.borrow().clone();
                let Some(Ok(frame)) = frame.filter(|_| !url.is_empty()).map(|f| f.cast::<ICoreWebView2Frame2>()) else { return };
                let own = blocker::global().cosmetic(&url, &[], &[], !again);
                hide(&frame, &own.css);
                if own.generic {
                    let f2 = frame.clone();
                    run(&frame, "names()".into(), move |answer| {
                        if let Ok((classes, ids)) = serde_json::from_str::<(Vec<String>, Vec<String>)>(&answer) {
                            hide(&f2, &blocker::global().cosmetic(&url, &classes, &ids, false).css);
                        }
                    });
                }
            }
        };
        let (read, all) = (by_name(false), by_name(true));
        let read = FrameDOMContentLoadedEventHandler::create(Box::new(move |frame, _| {
            read(frame);
            Ok(())
        }));
        let all = FrameNavigationCompletedEventHandler::create(Box::new(move |frame, _| {
            all(frame);
            Ok(())
        }));
        unsafe {
            let _ = frame.add_NavigationStarting(&starts, &mut token);
            let _ = frame.add_ContentLoading(&begins, &mut token);
            let _ = frame.add_DOMContentLoaded(&read, &mut token);
            let _ = frame.add_NavigationCompleted(&all, &mut token);
        }
        Ok(())
    }));
    let mut token = Default::default();
    let _ = unsafe { core4.add_FrameCreated(&made, &mut token) };
}

/// Runs `then` when the scriptlets of the site of `url` are in place in the tab: at once if they are,
/// or if the site has none. A page that comes before its scriptlets runs without them.
#[cfg(windows)]
fn with_scriptlets(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize, url: &str, then: impl FnOnce() + 'static) {
    use std::hash::{Hash, Hasher};
    use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
    static SEQ: AtomicUsize = AtomicUsize::new(1);
    let named = extract_host(url);
    let host = scriptlets::leads_to(&named);
    let on = url.starts_with("http") && state::site_policy_for(host).adblock;
    let site = if host == named { url.to_string() } else { format!("https://{host}/") };
    let code = if on {
        let policy = scriptlets::list_policy(&site, &blocker::global().policies_for(&site));
        scriptlets::page_script(host, &blocker::global().scriptlets_for(&site), &policy)
    } else {
        None
    };
    let Some(code) = code else {
        drop_scriptlets(core, tab_id, |h| h == host);
        return then();
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    code.hash(&mut h);
    let hash = h.finish();
    let mut then: Option<Box<dyn FnOnce()>> = Some(Box::new(then));
    let there = SCRIPTLETS.with(|m| {
        let mut m = m.borrow_mut();
        let s = m.get_mut(&tab_id).and_then(|v| v.iter_mut().find(|s| s.host == host && s.hash == hash));
        s.map(|s| if !s.done { s.waiting.extend(then.take()) }).is_some()
    });
    if there {
        if let Some(go) = then {
            go();
        }
        return;
    }
    drop_scriptlets(core, tab_id, |h| h == host);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed) as u64;
    SCRIPTLETS.with(|m| {
        let new = Scriptlets { host: host.to_string(), hash, seq, done: false, id: None, waiting: then.into_iter().collect() };
        m.borrow_mut().entry(tab_id).or_default().push(new);
    });
    let core2 = core.clone();
    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {
        let waiting = SCRIPTLETS.with(|m| {
            let mut m = m.borrow_mut();
            let s = m.get_mut(&tab_id).and_then(|have| have.iter_mut().find(|s| s.seq == seq))?;
            s.done = true;
            s.id = res.is_ok().then(|| id.clone());
            Some(std::mem::take(&mut s.waiting))
        });
        match waiting {
            Some(w) => w.into_iter().for_each(|go| go()),
            // Not wanted any more.
            None if res.is_ok() => unsafe {
                let _ = core2.RemoveScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(id));
            },
            None => {}
        }
        Ok(())
    }));
    if unsafe { core.AddScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(code), &handler) }.is_err() {
        drop_scriptlets(core, tab_id, |h| h == host);
    }
    // Nothing waits longer than this, whatever happens.
    if let Some(px) = THEME_PROXY.get().and_then(|m| m.lock().ok().map(|p| p.clone())) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            let _ = px.send_event(AppEvent::ScriptletsLate(tab_id, seq));
        });
    }
}

/// The request for a frame's document waits for the scriptlets of its site. (The page's own request
/// cannot: WebView2 installs nothing in the tab while that is on hold.)
#[cfg(windows)]
fn hold_frame(args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2WebResourceRequestedEventArgs, tab_id: usize, uri: &str) {
    let host = extract_host(uri);
    SCRIPTLETS.with(|m| {
        let mut m = m.borrow_mut();
        let Some(s) = m.get_mut(&tab_id).and_then(|have| have.iter_mut().find(|s| !s.done && s.host == host)) else { return };
        if let Ok(d) = unsafe { args.GetDeferral() } {
            s.waiting.push(Box::new(move || {
                let _ = unsafe { d.Complete() };
            }));
        }
    });
}

thread_local! {
    /// Per tab: the page asked for last. One that waited for its scriptlets gives way to a later one.
    static ASKED_LAST: std::cell::RefCell<HashMap<usize, u64>> = std::cell::RefCell::new(HashMap::new());
}

/// Opens a page in a tab.
#[cfg(windows)]
fn open_page(wv: &WebView, tab_id: usize, url: &str) {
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
fn open_page(wv: &WebView, _tab_id: usize, url: &str) {
    let _ = wv.load_url(url);
}

/// The view of a tab, of Little Shunno (`little`, if it is that) or of Peek.
fn with_view(tabs: &[BrowserTab], little: Option<&WebView>, tab_id: usize, f: impl FnOnce(&WebView)) {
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
fn replace_page(wv: &WebView, tab_id: usize, url: &str) {
    use wry::WebViewExtWindows;
    let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else { return };
    let (core2, js) = (core.clone(), format!("location.replace({})", serde_json::json!(url)));
    with_scriptlets(&core, tab_id, url, move || {
        let done = webview2_com::ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        let _ = unsafe { core2.ExecuteScript(&windows::core::HSTRING::from(js), &done) };
    });
}
#[cfg(not(windows))]
fn replace_page(wv: &WebView, _tab_id: usize, url: &str) {
    let _ = wv.load_url(url);
}

thread_local! {
    /// Per tab: (install sequence, id of the page script currently installed in it).
    static GUARD_IDS: std::cell::RefCell<HashMap<usize, (u64, Option<String>)>> = std::cell::RefCell::new(HashMap::new());
}

/// What follows once a tab's page script is in place.
enum Then {
    /// An open tab got a newer script.
    Nothing,
    /// Its first page, unless the tab has navigated meanwhile.
    Open(String),
    /// It becomes the window a page asked for; the engine loads what the page wants in it.
    #[cfg(windows)]
    Become(NewWindow),
}

/// Install (or replace) the content script that runs at the start of every document of a tab.
/// Installed by Shunno rather than by wry so it can be removed and re-added: a change of a site
/// setting or of a browser setting then reaches tabs that are already open, from their next page
/// load on. `then`: what the new tab is for, done once the script is registered (so that its first
/// page has the script too).
#[cfg(windows)]
fn install_content_guard(wv: &WebView, tab_id: usize, script: &str, then: Then) {
    use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
    use wry::WebViewExtWindows;
    let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else { return };
    let seq = GUARD_IDS.with(|g| {
        let mut g = g.borrow_mut();
        let e = g.entry(tab_id).or_insert((0, None));
        if let Some(old) = e.1.take() {
            unsafe {
                let _ = core.RemoveScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(old));
            }
        }
        e.0 += 1;
        e.0
    });
    let core2 = core.clone();
    // Without the script the page still has to open (it just lacks Shunno's page features).
    let go_on = move |then: Then| unsafe {
        match then {
            Then::Nothing => {}
            Then::Open(u) => with_scriptlets(&core2.clone(), tab_id, &u.clone(), move || {
                if MAIN_NAV.with(|m| !m.borrow().contains_key(&tab_id)) {
                    place(tab_id, |p| p.sent());
                    let _ = core2.Navigate(&windows::core::HSTRING::from(u));
                }
            }),
            Then::Become(p) => {
                let url = p.url.clone();
                with_scriptlets(&core2.clone(), tab_id, &url, move || {
                    let _ = p.args.SetNewWindow(&core2);
                });
            }
        }
    };
    let waiting = std::rc::Rc::new(std::cell::RefCell::new(Some((go_on, then))));
    let next = {
        let waiting = waiting.clone();
        move || {
            let w = waiting.borrow_mut().take();
            if let Some((go_on, then)) = w {
                go_on(then);
            }
        }
    };
    let (next2, core3) = (next.clone(), core.clone());
    // Asynchronous on purpose: a sleeping (suspended) tab answers when it wakes.
    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {
        if res.is_ok() {
            let current = GUARD_IDS.with(|g| {
                let mut g = g.borrow_mut();
                match g.get_mut(&tab_id) {
                    Some(e) if e.0 == seq => {
                        e.1 = Some(id.clone());
                        true
                    }
                    _ => false,
                }
            });
            if !current {
                // A newer script was asked for meanwhile: this one must not run as well.
                unsafe {
                    let _ = core3.RemoveScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(id));
                }
            }
        }
        next();
        Ok(())
    }));
    unsafe {
        if core.AddScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(script), &handler).is_err() {
            next2();
        }
    }
}

#[cfg(not(windows))]
fn install_content_guard(wv: &WebView, _tab_id: usize, _script: &str, then: Then) {
    if let Then::Open(u) = then {
        let _ = wv.load_url(&u);
    }
}

/// Non-Overlapping Split Layout:
/// When a drawer/popover is open, `chrome_wv` occupies the top bar + right docked panel `(w - panel_w, CHROME_BAR_HEIGHT, panel_w, content_h)`
/// while the active tab WebView occupies the left viewport `(0, CHROME_BAR_HEIGHT, w - panel_w, content_h)`.
/// Because WebView2 HWNDs never overlap, every button in the menu/downloads panel is 100% clickable AND the live webpage remains visible!
#[cfg(windows)]
/// COLORREF (0x00BBGGRR) used to paint the window's own client area: the resize grip strips
/// around the web views. Unpainted, they show as black lines.
#[cfg(windows)]
static FRAME_COLOR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x00FF_FFFF);

#[cfg(windows)]
fn set_frame_theme(window: &Window, dark: bool) {
    use std::sync::atomic::Ordering;
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::InvalidateRect;
    // Matches --surface in ui_chrome.rs: #ffffff light, #212225 dark.
    let c: u32 = if dark { 0x0025_2221 } else { 0x00FF_FFFF };
    if FRAME_COLOR.swap(c, Ordering::Relaxed) != c {
        unsafe {
            let _ = InvalidateRect(HWND(window.hwnd() as isize), None, true);
        }
    }
    let h = HWND(window.hwnd() as isize);
    window_shape::set_colors(h, None, Some(c), is_fullscreen_hwnd(h.0));
}
#[cfg(not(windows))]
fn set_frame_theme(_window: &Window, _dark: bool) {}

/// Windows "app mode" (Settings > Personalization > Colors): true when apps should be dark.
#[cfg(windows)]
fn system_prefers_dark() -> bool {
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
fn system_prefers_dark() -> bool {
    false
}

/// Windows build number (22000+ is Windows 11, which has Snap Layouts).
#[cfg(windows)]
fn windows_build() -> u32 {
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
fn windows_build() -> u32 {
    0
}

/// Windows 11: the maximize button is a real caption button (HTMAXBUTTON), so hovering it shows the
/// system Snap Layouts flyout exactly as in other apps. Windows 10 keeps the web-drawn button.
static SNAP_NATIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Native maximize button: a hole cut in the toolbar web view, hit-tested and painted by the window.
#[derive(Clone, Copy, Default)]
struct MaxButton {
    /// Rectangle in the toolbar web view's host window, physical px.
    rect: (i32, i32, i32, i32),
    bg: u32,
    fg: u32,
    hover_bg: u32,
    radius: i32,
    glyph_px: i32,
    hover: bool,
    pressed: bool,
    active: bool,
    /// Theme cross-fade: colours (bg, fg, hover) fade from `fade_from` to bg/fg/hover_bg over
    /// `fade_ms` from `fade_start` (ms on the system tick), on the curve of the page's fade.
    fade_from: (u32, u32, u32),
    fade_start: u64,
    fade_ms: u32,
    /// Height of the toolbar web view that is visible, physical px (0 = all of it). The view itself
    /// always keeps its full size, so showing or hiding the New Tab page and the popovers never
    /// resizes it (a resize draws an empty frame); a window region clips it instead.
    clip_h: i32,
    /// Vertical tab rail width, physical px (0 = tabs on top): shown under the toolbar on the left.
    rail_w: i32,
    /// The rail while it is widened over the page (pointer over it), physical px; 0 otherwise.
    rail_over: i32,
    /// Only this rectangle (x, y, width, height) shows, with round ends: the full screen notice.
    note: Option<[i32; 4]>,
}
/// Timer that steps the maximize button's theme fade (one per window, on the window itself).
const MAXBTN_FADE_TIMER: usize = 0x5B17;

fn tick_ms() -> u64 {
    #[cfg(windows)]
    unsafe {
        windows::Win32::System::SystemInformation::GetTickCount64()
    }
    #[cfg(not(windows))]
    0
}

/// cubic-bezier(0.32, 0.72, 0, 1): the toolbar's `--ease-fluid` and the theme cross-fade curve.
fn ease_fluid(x: f64) -> f64 {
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
fn mix_colorref(a: u32, b: u32, k: f64) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f64;
    let m = |s: u32| ((ch(a, s) + (ch(b, s) - ch(a, s)) * k).round().clamp(0.0, 255.0) as u32) << s;
    m(0) | m(8) | m(16)
}

impl MaxButton {
    /// Fade progress 0..1 (1 when no fade is running).
    fn fade_progress(&self, now: u64) -> f64 {
        if self.fade_ms == 0 {
            return 1.0;
        }
        ((now.saturating_sub(self.fade_start)) as f64 / self.fade_ms as f64).min(1.0)
    }
    /// The colours to paint now: (bg, fg, hover).
    fn colors_at(&self, now: u64) -> (u32, u32, u32) {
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
static ORIG_WNDPROCS: std::sync::Mutex<Vec<(isize, isize)>> = std::sync::Mutex::new(Vec::new());

/// Per browser window (keyed by its HWND): the native maximize button and the toolbar web view's
/// host window (wry's container HWND).
static MAX_BUTTONS: std::sync::Mutex<Vec<(isize, MaxButton, isize)>> = std::sync::Mutex::new(Vec::new());
fn with_max_button<R>(main: isize, f: impl FnOnce(&mut MaxButton) -> R) -> R {
    let mut v = MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner());
    if !v.iter().any(|e| e.0 == main) {
        v.push((main, MaxButton { glyph_px: 10, ..Default::default() }, 0));
    }
    let e = v.iter_mut().find(|e| e.0 == main).expect("just inserted");
    f(&mut e.1)
}
fn chrome_host_of(main: isize) -> isize {
    MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.0 == main).map(|e| e.2).unwrap_or(0)
}
fn set_chrome_host(main: isize, host: isize) {
    with_max_button(main, |_| ());
    if let Some(e) = MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().find(|e| e.0 == main) {
        e.2 = host;
    }
    apply_max_button_hole(main);
}

/// Shows only the top `h` logical px of the toolbar web view (see `MaxButton::clip_h`).
fn clip_chrome_view(window: &Window, h: f64, rail_w: f64) {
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
fn set_fullscreen_note(window: &Window, note: Option<Option<[f64; 4]>>) {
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
fn set_rail_overlay(window: &Window, w: f64) {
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
fn forget_window_native(main: isize) {
    MAX_BUTTONS.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| e.0 != main);
    #[cfg(windows)]
    FULLSCREEN_WP.lock().unwrap_or_else(|e| e.into_inner()).retain(|(h, _)| *h != main);
    // A later window may get the same handle value: it must be subclassed afresh.
    ORIG_WNDPROCS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(h, _)| *h != main);
}

/// Parse "#RRGGBB" to COLORREF (0x00BBGGRR).
fn colorref(hex: &str) -> Option<u32> {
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
fn max_button_client_rect(main: windows::Win32::Foundation::HWND) -> Option<windows::Win32::Foundation::RECT> {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::MapWindowPoints;
    let b = with_max_button(main.0, |b| *b);
    let host = chrome_host_of(main.0);
    if !b.active || host == 0 || !SNAP_NATIVE.load(Ordering::Relaxed) {
        return None;
    }
    let mut pts = [POINT { x: b.rect.0, y: b.rect.1 }, POINT { x: b.rect.2, y: b.rect.3 }];
    unsafe {
        MapWindowPoints(HWND(host), main, &mut pts);
    }
    Some(RECT { left: pts[0].x, top: pts[0].y, right: pts[1].x, bottom: pts[1].y })
}

#[cfg(windows)]
fn invalidate_max_button(main: windows::Win32::Foundation::HWND) {
    if let Some(r) = max_button_client_rect(main) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(main, Some(&r), false);
        }
    }
}

/// Paint the native maximize/restore button with Windows' own caption glyphs (Segoe Fluent Icons).
#[cfg(windows)]
fn paint_max_button(main: windows::Win32::Foundation::HWND, hdc: windows::Win32::Graphics::Gdi::HDC) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{
        CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, FillRgn, SelectObject, SetBkMode,
        SetTextColor, ANTIALIASED_QUALITY, DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, TRANSPARENT,
    };
    use windows::Win32::UI::WindowsAndMessaging::IsZoomed;
    let Some(mut r) = max_button_client_rect(main) else { return };
    let b0 = with_max_button(main.0, |b| *b);
    let (cbg, cfg, chov) = b0.colors_at(tick_ms());
    let b = MaxButton { bg: cbg, fg: cfg, hover_bg: chov, ..b0 };
    unsafe {
        let bg = CreateSolidBrush(COLORREF(b.bg));
        FillRect(hdc, &r, bg);
        let _ = DeleteObject(bg);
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
            let _ = DeleteObject(rgn);
            let _ = DeleteObject(hb);
        }
        let mut face: Vec<u16> = "Segoe Fluent Icons".encode_utf16().chain(Some(0)).collect();
        let mut font = CreateFontW(-b.glyph_px, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, 0, 0, 0, ANTIALIASED_QUALITY.0 as u32, 0, windows::core::PCWSTR(face.as_ptr()));
        if font.is_invalid() {
            face = "Segoe MDL2 Assets".encode_utf16().chain(Some(0)).collect();
            font = CreateFontW(-b.glyph_px, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, 0, 0, 0, ANTIALIASED_QUALITY.0 as u32, 0, windows::core::PCWSTR(face.as_ptr()));
        }
        let old = SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(b.fg));
        // E922 = Maximize, E923 = Restore (the glyphs Windows uses on caption buttons).
        let mut glyph: Vec<u16> = vec![if IsZoomed(main).as_bool() { 0xE923 } else { 0xE922 }];
        DrawTextW(hdc, &mut glyph, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
        SelectObject(hdc, old);
        let _ = DeleteObject(font);
    }
}

#[cfg(windows)]
fn apply_max_button_hole(main_hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, InvalidateRect, SetWindowRgn, RGN_DIFF, RGN_OR};
    let host = chrome_host_of(main_hwnd);
    if host == 0 {
        return;
    }
    let b = with_max_button(main_hwnd, |b| *b);
    if let Some([x, y, w, h]) = b.note {
        unsafe {
            SetWindowRgn(HWND(host), CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, h, h), true);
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
            CombineRgn(all, all, strip, RGN_OR);
            let _ = DeleteObject(strip);
        }
        if b.active && b.rect.2 > b.rect.0 && b.rect.3 > b.rect.1 {
            let hole = CreateRectRgn(b.rect.0, b.rect.1, b.rect.2, b.rect.3);
            CombineRgn(all, all, hole, RGN_DIFF);
            let _ = DeleteObject(hole);
        }
        // The system owns the region after this call. No repaint of the exposed area is requested: a
        // popover closing exposes the page view, which draws itself, and a forced repaint of the
        // parent first filled that area with the frame colour (the flash when a menu closed).
        SetWindowRgn(HWND(host), all, false);
        if let Some(r) = max_button_client_rect(HWND(main_hwnd)) {
            let _ = InvalidateRect(HWND(main_hwnd), Some(&r), false);
        }
    }
}
#[cfg(not(windows))]
fn apply_max_button_hole(_main_hwnd: isize) {}

/// Proxy for the window procedure to report WM_SETTINGCHANGE("ImmersiveColorSet").
/// "Darken All Sites" as it was when the browser started (the setting applies at next start).
/// (provider, custom address) the running engine was started with.
static DNS_AT_START: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
thread_local! {
    /// The event being handled came from a page, not from the user (see push_chrome_state).
    static PUSH_FROM_PAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Windows (keys) with a toolbar update on its way.
    static PUSH_PENDING: std::cell::RefCell<std::collections::HashSet<u64>> = std::cell::RefCell::new(std::collections::HashSet::new());
    /// Per window: hash of the bookmarks and history its toolbar has.
    static LISTS_SENT: std::cell::RefCell<HashMap<u64, u64>> = std::cell::RefCell::new(HashMap::new());
    /// Sites that showed a wrong certificate since the start. The user may have gone on to them.
    static CERT_ERRORS: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
    /// The next state goes out even if nothing in it changed (a toolbar page that loaded again).
    static PUSH_ALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static FORCE_DARK_AT_START: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static THEME_PROXY: std::sync::OnceLock<std::sync::Mutex<EventLoopProxy<AppEvent>>> = std::sync::OnceLock::new();

fn page_theme(dark: bool) -> wry::Theme {
    if dark { wry::Theme::Dark } else { wry::Theme::Light }
}

/// The theme in use, for what shows under a page that has not drawn yet.
static DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Apply light/dark everywhere: window frame, pages' preferred colour scheme.
fn apply_theme(window: &Window, tabs: &[BrowserTab], dark: bool) {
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
fn page_background(dark: bool) -> (u8, u8, u8, u8) {
    if dark { (0x21, 0x22, 0x25, 255) } else { (255, 255, 255, 255) }
}

/// What shows under a page: the theme's colour until it has drawn something, then white, as in every
/// browser. A page that sets no background counts on that; one with a dark colour scheme gets its dark
/// from the engine.
#[cfg(windows)]
fn page_base(controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller, drawn: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_COLOR, ICoreWebView2Controller2};
    use windows::core::Interface;
    let (r, g, b, a) = page_background(!drawn && DARK.load(Ordering::Relaxed));
    if let Ok(c) = controller.cast::<ICoreWebView2Controller2>() {
        let _ = unsafe { c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: a, R: r, G: g, B: b }) };
    }
}

fn install_native_win32_window_features(window: &Window, chrome_wv: &WebView) {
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
    let hwnd = HWND(window.hwnd() as isize);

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
            HWND(0),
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
                            cache.push((want, h.0));
                            h.0
                        }),
                    };
                    if let Some(h) = hicon {
                        SetClassLongPtrW(hwnd, class_slot, h);
                        let _ = SendMessageW(hwnd, WM_SETICON, WPARAM(which as usize), LPARAM(h));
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
                0x0047 /* WM_WINDOWPOSCHANGED */ => window_shape::update(hwnd, is_fullscreen_hwnd(hwnd.0)),
                0x0113 /* WM_TIMER */ if wparam.0 == window_shape::TIMER => {
                    window_shape::timer(hwnd, is_fullscreen_hwnd(hwnd.0));
                    return LRESULT(0);
                }
                0x0002 /* WM_DESTROY */ => window_shape::detach(hwnd),
                // A window with a region has no frame from the desktop compositor, so Windows would
                // draw the old grey caption and border over ours.
                0x0085 /* WM_NCPAINT */ | 0x00AE | 0x00AF /* draw caption, draw frame */ if window_shape::is_cut(hwnd) => return LRESULT(0),
                0x0086 /* WM_NCACTIVATE */ => {
                    window_shape::set_active(hwnd, wparam.0 != 0, is_fullscreen_hwnd(hwnd.0));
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
                    let mem = CreateCompatibleDC(hdc);
                    let bmp = if w > 0 && h > 0 { CreateCompatibleBitmap(hdc, w, h) } else { Default::default() };
                    let buffered = !mem.is_invalid() && !bmp.is_invalid();
                    let target = if buffered { mem } else { hdc };
                    let old_bmp = if buffered { SelectObject(mem, bmp) } else { Default::default() };
                    if buffered {
                        let _ = SetViewportOrgEx(mem, -rc.left, -rc.top, None);
                    }
                    let brush = CreateSolidBrush(COLORREF(window_shape::under(FRAME_COLOR.load(Ordering::Relaxed), window_shape::dim(hwnd))));
                    FillRect(target, &rc, brush);
                    let _ = DeleteObject(brush);
                    paint_max_button(hwnd, target);
                    if buffered {
                        let _ = SetViewportOrgEx(mem, 0, 0, None);
                        let _ = BitBlt(hdc, rc.left, rc.top, w, h, mem, 0, 0, SRCCOPY);
                        SelectObject(mem, old_bmp);
                        let _ = DeleteObject(bmp);
                    }
                    if !mem.is_invalid() {
                        let _ = DeleteDC(mem);
                    }
                    let _ = EndPaint(hwnd, &ps);
                    return LRESULT(0);
                }
                0x0113 /* WM_TIMER */ if wparam.0 == MAXBTN_FADE_TIMER => {
                    let done = with_max_button(hwnd.0, |b| {
                        let done = b.fade_progress(tick_ms()) >= 1.0;
                        if done {
                            b.fade_ms = 0;
                        }
                        done
                    });
                    invalidate_max_button(hwnd);
                    if done {
                        let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, MAXBTN_FADE_TIMER);
                    }
                    return LRESULT(0);
                }
                // Native maximize button (Windows 11): hover tracking and clicks. Mouse-move still goes
                // to the default handler so Windows can show Snap Layouts.
                0x00A0 /* WM_NCMOUSEMOVE */ => {
                    let over = wparam.0 == HTMAXBUTTON as usize;
                    let changed = with_max_button(hwnd.0, |b| {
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
                    with_max_button(hwnd.0, |b| {
                        b.hover = false;
                        b.pressed = false;
                    });
                    invalidate_max_button(hwnd);
                }
                0x00A1 /* WM_NCLBUTTONDOWN */ | 0x00A3 /* WM_NCLBUTTONDBLCLK */ if wparam.0 == HTMAXBUTTON as usize => {
                    with_max_button(hwnd.0, |b| b.pressed = true);
                    invalidate_max_button(hwnd);
                    return LRESULT(0);
                }
                0x00A2 /* WM_NCLBUTTONUP */ if wparam.0 == HTMAXBUTTON as usize => {
                    let was_pressed = with_max_button(hwnd.0, |b| std::mem::replace(&mut b.pressed, false));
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
                        if IsZoomed(hwnd).as_bool() && !is_fullscreen_hwnd(hwnd.0) {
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
            let prev_ptr = orig_wndproc_for(hwnd.0).unwrap_or_else(|| ORIG_WNDPROC.load(Ordering::Relaxed));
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
        if orig_wndproc_for(hwnd.0).is_none() {
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours);
            if prev != 0 && prev != ours {
                ORIG_WNDPROC.store(prev, Ordering::Relaxed);
                ORIG_WNDPROCS.lock().unwrap_or_else(|e| e.into_inner()).push((hwnd.0, prev));
            }
            window_shape::attach(hwnd, FRAME_COLOR.load(Ordering::Relaxed));
        }
    }
}

#[cfg(not(windows))]
fn install_native_win32_window_features(_window: &Window, _chrome_wv: &WebView) {}

/// Window order of the pages and the toolbar view: `pages` from the front to the back, and the
/// toolbar view above all of them. The toolbar view is always on top and shows only the part
/// `clip_chrome_view` leaves, so a popover or the New Tab page is only a change of that part.
#[cfg(windows)]
fn stack_views(chrome_wv: &WebView, pages: &[&WebView]) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    use wry::WebViewExtWindows;
    let hwnd_of = |wv: &WebView| -> Option<HWND> {
        let mut h = HWND::default();
        unsafe { wv.controller().ParentWindow(&mut h).ok().filter(|_| h.0 != 0).map(|_| h) }
    };
    let Some(chrome) = hwnd_of(chrome_wv) else { return };
    unsafe {
        for wv in pages.iter().rev() {
            if let Some(h) = hwnd_of(wv) {
                if h.0 != chrome.0 {
                    let _ = SetWindowPos(h, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
        }
        let _ = SetWindowPos(chrome, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
#[cfg(not(windows))]
fn stack_views(_chrome_wv: &WebView, _pages: &[&WebView]) {}

thread_local! {
    /// What layout_webviews last applied to each tab's web view: (visible, x, y, w, h). Every call
    /// used to resize and hide every tab, tens of window calls per click with many tabs open.
    static TAB_APPLIED: std::cell::RefCell<std::collections::HashMap<usize, (bool, [f64; 4])>> = std::cell::RefCell::new(std::collections::HashMap::new());
    static LAST_SCALE: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    /// Tab ids whose web views layout_webviews left visible.
    static TAB_SHOWN: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The current tab, and the one before it (kept on screen under the current one).
    static TAB_LAST_ACTIVE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static TAB_WARM_PREV: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// A newly shown tab waiting to be raised over the previous one.
    static TAB_RAISE_PENDING: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The current tab has been brought to the front after its wait (no further wait for it).
    static TAB_RAISE_DONE: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// The New Tab page (the grown toolbar view) is what is on screen.
    static HOME_SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The tab switching state of one window. The six thread locals above hold the current window's;
/// they are swapped with the window (a second window must not see or disturb the first one's).
#[derive(Default)]
struct TabFlow {
    shown: Vec<usize>,
    last_active: Option<usize>,
    warm_prev: Option<usize>,
    raise_pending: Option<usize>,
    raise_done: Option<usize>,
    home_shown: bool,
    /// The bounds layout_webviews last applied to this window's tabs.
    applied: std::collections::HashMap<usize, (bool, [f64; 4])>,
}
/// Installs `new` as the current window's tab switching state and returns what it replaces.
fn swap_tab_flow(new: TabFlow) -> TabFlow {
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



fn layout_webviews(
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
fn bring_webview_to_top(wv: &WebView) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    use wry::WebViewExtWindows;
    unsafe {
        let mut h = HWND::default();
        if wv.controller().ParentWindow(&mut h).is_ok() && h.0 != 0 {
            let _ = SetWindowPos(h, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
#[cfg(not(windows))]
fn bring_webview_to_top(_wv: &WebView) {}

fn main() -> wry::Result<()> {
    set_explicit_app_user_model_id();

    // Extensions: every WebView2 environment sharing the profile folder must use the same options,
    // so this is set once, before the first web view.
    #[cfg(windows)]
    webview2_com::DEFAULT_BROWSER_EXTENSIONS_ENABLED.store(true, Ordering::Relaxed);

    // Profile first: every data path below depends on it.
    // One Shunno per profile: a second launch (e.g. a link clicked in another app) hands its link over.
    let start_url = little::url_from_args(std::env::args());
    {
        let explicit = std::env::args().any(|a| a.starts_with("--profile="));
        let arg = explicit.then(|| state::profile_from_args(std::env::args()));
        state::set_profile(&state::choose_launch_profile(
            arg.as_deref(),
            start_url.is_some(),
            &BrowserStorage::load_links_profile(),
            BrowserStorage::load_last_profile().as_deref(),
            &BrowserStorage::load_profiles(),
        ));
    }
    let restart = state::restart_args(std::env::args());
    if let Some(pid) = restart.after {
        wait_for_process(pid);
    }
    if little::hand_off_to_running_instance(start_url.as_deref()) {
        return Ok(());
    }

    // Store WebView2 user profile cleanly inside %LOCALAPPDATA%\ShunnoBrowser\WebView2
    // so ShunnoBrowser.exe stays 100% standalone with zero folder beside the executable.
    crashlog::install(BrowserStorage::app_data_dir());
    let wv2_data_dir = BrowserStorage::app_data_dir().join("WebView2");
    let _ = fs::create_dir_all(&wv2_data_dir);
    let at_once = crashlog::begin(&BrowserStorage::app_data_dir());
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &wv2_data_dir);
    // Extension updates that wait, while nothing uses their folders yet.
    {
        let mut reg = extensions::load_registry();
        if reg.values().any(|m| m.next.is_some()) {
            extensions::apply_updates(&mut reg);
            extensions::save_registry(&reg);
        }
    }
    let mut web_context = WebContext::new(Some(wv2_data_dir.clone()));

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to start Tokio runtime");
    let rt_handle = rt.handle().clone();

    let ipc_token = generate_ipc_token();
    let mut global_settings = BrowserStorage::load_global_settings();
    secure_dns::apply(&wv2_data_dir, &global_settings.dns_provider, &global_settings.dns_custom);
    let _ = DNS_AT_START.set((global_settings.dns_provider.clone(), global_settings.dns_custom.clone()));
    // The first layout already leaves room for the tab rail (the chrome UI confirms it later).
    if global_settings.vertical_tabs {
        VTABS_W.store(if global_settings.vertical_tabs_open { 232 } else { 48 }, Ordering::Relaxed);
    }
    // full_dark_mode is the effective theme for this run (System follows Windows).
    global_settings.full_dark_mode = state::effective_dark(&global_settings.theme_mode, system_prefers_dark());
    DARK.store(global_settings.full_dark_mode, Ordering::Relaxed);
    https_guard::global().set_enabled(global_settings.https_only);
    let mut site_policies = BrowserStorage::load_site_policies();
    let mut bookmarks = BrowserStorage::load_bookmarks();
    if !global_settings.favorites_migrated {
        state::migrate_to_favorites(&mut bookmarks, &global_settings.quick_shortcuts, now_epoch_secs());
        BrowserStorage::save_bookmarks(&bookmarks);
        global_settings.favorites_migrated = true;
        BrowserStorage::save_global_settings(&global_settings);
    }
    let mut history = BrowserStorage::load_history();
    let engine = Arc::new(NativeDownloadEngine::new(
        global_settings.speed_limit_bps,
        global_settings.auto_clean_completed,
        global_settings.max_concurrent_downloads,
    ));

    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut window = WindowBuilder::new()
        .with_title(window_title_for_profile(&BrowserStorage::load_profiles()))
        .with_decorations(false)
        .with_window_icon(load_embedded_window_icon())
        .with_inner_size(LogicalSize::new(1240.0, 780.0))
        .with_min_inner_size(LogicalSize::new(MIN_WINDOW_W, MIN_WINDOW_H))
        .build(&event_loop)
        .unwrap();

    let mut tries = 0;
    let mut chrome_wv = loop {
        let chrome_proxy = proxy.clone();
        #[allow(unused_mut)]
        let mut chrome_builder = WebViewBuilder::new_as_child(&window);
        #[cfg(windows)]
        {
            // Must match the tab web views' arguments: they share one WebView2 environment.
            use wry::WebViewBuilderExtWindows;
            chrome_builder = chrome_builder.with_additional_browser_args(state::browser_args(global_settings.force_dark_pages));
        }
        let chrome_builder = lock_own_page(chrome_builder);
        let built = chrome_builder
            .with_web_context(&mut web_context)
            .with_bounds(Rect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: LogicalSize::new(1240.0, CHROME_BAR_HEIGHT).into(),
            })
            .with_transparent(true)
            .with_html(ui_chrome::chrome_html())
            .with_ipc_handler(move |req| {
                let _ = chrome_proxy.send_event(AppEvent::ChromeIpcW(1, req.body().clone()));
            })
            .build();
        match built {
            Ok(wv) => break wv,
            // The engine of a Shunno that has just ended can hold the profile folder a little longer.
            Err(_) if tries < 10 && wry::webview_version().is_ok() => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(e) => {
                crashlog::write("start", &format!("the web engine did not start: {e}"));
                engine_message(if wry::webview_version().is_ok() {
                    "The web engine Shunno runs on (Microsoft Edge WebView2) did not start.\n\nRestart Windows and try again. If it goes on, repair \"Microsoft Edge WebView2 Runtime\" in Windows Settings, Apps."
                } else {
                    "Shunno needs the Microsoft Edge WebView2 Runtime, which is part of Windows 11 but missing on this PC.\n\nInstall it from https://developer.microsoft.com/microsoft-edge/webview2/ and start Shunno again."
                });
                return Err(e);
            }
        }
    };

    install_native_win32_window_features(&window, &chrome_wv);
    #[cfg(windows)]
    unsafe {
        // The engine's default User-Agent, for tabs leaving a "mobile site" host.
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings2;
        use windows::core::Interface;
        use wry::WebViewExtWindows;
        if let Ok(s2) = chrome_wv.controller().CoreWebView2().and_then(|c| c.Settings()).and_then(|s| s.cast::<ICoreWebView2Settings2>()) {
            let mut p = windows::core::PWSTR::null();
            if s2.UserAgent(&mut p).is_ok() {
                let ua = webview2_com::take_pwstr(p);
                if !ua.is_empty() {
                    let _ = DESKTOP_UA.set(ua);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        little::publish_main_window(window.hwnd() as isize);
        little::register_hotkey(window.hwnd() as isize);
    }
    set_frame_theme(&window, global_settings.full_dark_mode);
    let _ = THEME_PROXY.set(std::sync::Mutex::new(proxy.clone()));
    FORCE_DARK_AT_START.store(global_settings.force_dark_pages, Ordering::Relaxed);
    SNAP_NATIVE.store(windows_build() >= 22000, Ordering::Relaxed);
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_STYLE, WS_MAXIMIZEBOX};
        use wry::WebViewExtWindows;
        let mut host = windows::Win32::Foundation::HWND::default();
        if chrome_wv.controller().ParentWindow(&mut host).is_ok() {
            use tao::platform::windows::WindowExtWindows;
            set_chrome_host(window.hwnd() as isize, host.0);
        }
        if SNAP_NATIVE.load(Ordering::Relaxed) {
            // Windows only offers Snap Layouts for windows that have a maximize box.
            use tao::platform::windows::WindowExtWindows;
            let h = windows::Win32::Foundation::HWND(window.hwnd() as isize);
            let st = GetWindowLongPtrW(h, GWL_STYLE);
            SetWindowLongPtrW(h, GWL_STYLE, st | WS_MAXIMIZEBOX.0 as isize);
        }
    }
    attach_accelerator_hook(&chrome_wv, proxy.clone(), None);
    watch_engine(&chrome_wv, "the toolbar", || Some(AppEvent::ToolbarGone(1)), proxy.clone());

    let next_tab_id = Arc::new(AtomicUsize::new(1));
    let mut tabs: Vec<BrowserTab> = Vec::new();
    let mut drawer_open = false;
    let mut engine_menu_open = false;
    let mut palette_open = false;
    let mut is_fullscreen = false;
    let mut last_fs_toggle = std::time::Instant::now() - Duration::from_secs(5);
    let mut split_tab_idx: Option<usize> = None;
    let mut blocked_count: usize = 0;
    let mut sniffed_streams: Vec<SniffedStreamItem> = Vec::new();
    let mut duplicate_alert: Option<DownloadTask> = None;
    let mut closed_tabs: Vec<SavedTab> = Vec::new();
    // Last imported password CSV, so the Passwords panel can offer to delete it.
    let mut pw_last_csv: Option<std::path::PathBuf> = None;
    let mut find_current: usize = 0;
    let mut find_total: usize = 0;
    let mut had_active_downloads = false;
    let mut site_data_cleared = false;
    // Tabs for which the user asked "Save page"; OFFLINE_HTML from any other tab is ignored.
    let mut pending_offline_saves: std::collections::HashSet<usize> = std::collections::HashSet::new();
    // Tabs for which the user pressed "Grab"; GRAB_RESULTS from any other tab is ignored.
    let mut pending_grabs: std::collections::HashSet<usize> = std::collections::HashSet::new();
    // Tabs where the user started the element picker; PICK_FILTER from any other tab is ignored.
    let mut pending_picks: std::collections::HashSet<usize> = std::collections::HashSet::new();
    // Windows whose toolbar page has a panel open.
    let mut panels: std::collections::HashSet<u64> = std::collections::HashSet::new();

    let saved_session = BrowserStorage::load_session();
    GROUPS.with(|g| *g.borrow_mut() = BrowserStorage::load_tab_groups());
    let known = |g: u32| GROUPS.with(|x| x.borrow().iter().any(|y| y.id == g));
    let mut saved_windows = state::session_windows(
        saved_session.into_iter().map(|t| SavedTab { group: t.group.filter(|&g| known(g)), ..t }).collect(),
    );
    let initial = if saved_windows.is_empty() {
        vec![SavedTab { title: "New Tab".into(), url: "shunno://newtab".into(), ..Default::default() }]
    } else {
        saved_windows.remove(0)
    };
    // The other windows are rebuilt once the event loop runs.
    for w in saved_windows {
        RESTORES_PENDING.with(|r| r.set(r.get() + 1));
        let _ = proxy.send_event(AppEvent::RestoreWindow(w));
    }

    let mut initial = initial;
    if (restart.again || at_once) && initial.get(state::front_tab(&initial)).is_none_or(|t| t.url != "shunno://newtab") {
        // The page in front may be the reason, so it is not loaded by itself.
        initial.iter_mut().for_each(|t| t.active = false);
        initial.insert(0, SavedTab { title: "New Tab".into(), url: "shunno://newtab".into(), active: true, ..Default::default() });
    }
    let mut active_tab_idx = state::front_tab(&initial);
    for (i, t) in initial.into_iter().enumerate() {
        let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
        set_tab_group(tid, t.group);
        let pol = site_policies.get(&extract_host(&t.url)).cloned().unwrap_or_default();
        let mut tab = restored_tab(tid, t, pol.zoom);
        if i == active_tab_idx {
            tab.webview = TabView(create_tab_webview(&window, &mut web_context, tid, &tab.url, &pol, &global_settings, &ipc_token, proxy.clone(), false).ok());
        }
        tabs.push(tab);
    }

    if let Some(u) = start_url.clone() {
        let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(0, u));
    }
    // Little Shunno (one at a time).
    struct Little {
        // Fields drop in this order: web views before the window that hosts them.
        bar: WebView,
        content: WebView,
        window: Window,
        id: usize,
        full: std::cell::Cell<LittleFull>,
    }
    #[derive(Clone, Copy, Default)]
    struct LittleFull {
        on: bool,
        /// By the page (a video's own button), not by F11.
        by_page: bool,
        /// The bar with the address still shows, as the notice who fills the screen.
        bar: bool,
        turn: u32,
    }
    let mut little: Option<Little> = None;
    const LITTLE_BAR_H: f64 = 44.0;
    /// Little Shunno asks in its own bar (it has no main toolbar).
    fn little_sync_permission(l: &Little) {
        let v = pending_prompt(l.id);
        let js = serde_json::to_string(&v).unwrap_or_else(|_| "null".into());
        let _ = l.bar.evaluate_script(&format!("window.__perm && window.__perm({js});"));
    }
    fn layout_little(l: &Little) {
        if l.window.is_minimized() {
            return; // as in layout_webviews
        }
        let size = l.window.inner_size().to_logical::<f64>(l.window.scale_factor());
        let full = l.full.get();
        let bar_h = if full.on && !full.bar { 0.0 } else { LITTLE_BAR_H };
        let _ = l.bar.set_visible(bar_h > 0.0);
        let _ = l.bar.set_bounds(Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(size.width, LITTLE_BAR_H).into() });
        let _ = l.content.set_bounds(Rect {
            position: LogicalPosition::new(0.0, bar_h).into(),
            size: LogicalSize::new(size.width, (size.height - bar_h).max(50.0)).into(),
        });
        let _ = l.content.set_visible(true);
    }
    /// Little Shunno fills the screen, or stops to.
    fn little_full(l: &Little, on: bool, by_page: bool, proxy: &EventLoopProxy<AppEvent>) {
        let turn = l.full.get().turn.wrapping_add(1);
        l.full.set(LittleFull { on, by_page: on && by_page, bar: on, turn });
        l.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        layout_little(l);
        if on {
            fullscreen_note_later(proxy, 0, turn, Note::Off, 4000);
        }
    }

    // Periodic queue scheduler pump & UI progress refresh
    let ticker_proxy = proxy.clone();
    let ticker_engine = engine.clone();
    let ticker_rt = rt_handle.clone();
    rt_handle.spawn(async move {
        let mut sleep_ticks: u32 = 0;
        let mut was_busy = false;
        loop {
            tokio::time::sleep(Duration::from_millis(750)).await;
            sleep_ticks = sleep_ticks.wrapping_add(1);
            if sleep_ticks % 80 == 0 {
                let _ = ticker_proxy.send_event(AppEvent::SleepCheck);
            }
            ticker_engine.pump_scheduler(&ticker_rt);
            let has_active_or_queued = ticker_engine
                .tasks
                .lock()
                .map(|l| {
                    l.iter().any(|t| {
                        t.status == "DOWNLOADING" || t.status == "MUXING" || t.status == "QUEUED"
                    })
                })
                .unwrap_or(false);
            let tool_busy = |m: &std::sync::Mutex<String>| {
                m.lock()
                    .map(|s| s.starts_with("Downloading") || s.starts_with("Verifying") || s.starts_with("Extracting"))
                    .unwrap_or(false)
            };
            let busy = has_active_or_queued
                || tool_busy(&ticker_engine.ffmpeg_install_status)
                || tool_busy(&ticker_engine.ytdlp_install_status);
            // Also refresh once on the busy -> idle edge; otherwise the final COMPLETED/FAILED
            // state never reaches the panel and the "when queue finishes" action never runs.
            if busy || was_busy {
                let _ = ticker_proxy.send_event(AppEvent::RefreshChrome);
            }
            was_busy = busy;
        }
    });

    // Updates: remove the EXE left by a previous update, then check shortly after start and daily.
    updater::global().cleanup_previous();
    if global_settings.auto_update {
        let px = proxy.clone();
        rt_handle.spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            loop {
                check_for_updates().await;
                let _ = px.send_event(AppEvent::RefreshChrome);
                tokio::time::sleep(Duration::from_secs(24 * 3600)).await;
            }
        });
    }

    if global_settings.auto_update {
        let (px, eng) = (proxy.clone(), engine.clone());
        rt_handle.spawn(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            loop {
                update_extensions(&eng, &px).await;
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }

    // Ad blocking: the cached engine at once, then whatever is due, for as long as Shunno is open
    // (a browser left open for days must not fall behind YouTube's changes).
    {
        let px = proxy.clone();
        rt_handle.spawn(async move {
            let _ = tokio::task::spawn_blocking(|| blocker::global().load_cache()).await;
            let _ = px.send_event(AppEvent::RefreshChrome);
            loop {
                if let Some(what) = blocker::global().due() {
                    refresh_filter_lists(what, false).await;
                    let _ = px.send_event(AppEvent::RefreshChrome);
                }
                tokio::time::sleep(Duration::from_secs(900)).await;
            }
        });
    }

    // Probe FFmpeg once asynchronously on Tokio so push_chrome_state NEVER spawns a blocking subprocess on the UI thread!
    let ffmpeg_available_flag = Arc::new(AtomicBool::new(false));
    {
        let ff_flag = ffmpeg_available_flag.clone();
        let ff_px = proxy.clone();
        rt_handle.spawn(async move {
            let found = BrowserStorage::find_ffmpeg().is_some();
            ff_flag.store(found, Ordering::Relaxed);
            if found {
                let _ = ff_px.send_event(AppEvent::RefreshChrome);
            }
        });
    }
    let cached_scripts = Arc::new(std::sync::Mutex::new(list_user_scripts(&global_settings.approved_script_hashes)));
    let push_proxy = proxy.clone();
    let push_rt = rt_handle.clone();
    let last_chrome_json = Arc::new(std::sync::Mutex::new(String::new()));
    let cached_scripts_for_push = cached_scripts.clone();
    let push_chrome_state = move |window: &Window,
                             chrome_wv: &WebView,
                             tabs: &[BrowserTab],
                             active_idx: usize,
                             split_tab: Option<usize>,
                             site_policies: &HashMap<String, SitePolicy>,
                             global_settings: &GlobalSettings,
                             blocked_count: usize,
                             sniffed_streams: &[SniffedStreamItem],
                             bookmarks: &[BookmarkEntry],
                             history: &[HistoryEntry],
                             duplicate_alert: &Option<DownloadTask>,
                             has_closed_tabs: bool,
                             find_current: usize,
                             find_total: usize,
                             site_data_cleared: bool,
                             is_fullscreen: bool,
                             engine: &NativeDownloadEngine| {
        // A page load reports its address, title, icon, sound and more one after another. Building
        // the toolbar state for each (5 to 15 ms on this thread, which also answers the page's
        // network requests) held the page up, so page events share one update after 60 ms. What the
        // user does is shown at once.
        let win_key = WINDOW_KEY.with(|k| k.get());
        if PUSH_FROM_PAGE.with(|c| c.get()) {
            if PUSH_PENDING.with(|p| p.borrow_mut().insert(win_key)) {
                let px = push_proxy.clone();
                push_rt.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    let _ = px.send_event(AppEvent::FlushChrome(win_key));
                });
            }
            return;
        }
        PUSH_PENDING.with(|p| p.borrow_mut().remove(&win_key));
        let mut active_url = tabs.get(active_idx).map(|t| t.url.clone()).unwrap_or_default();
        let active_loading = tabs.get(active_idx).is_some_and(|t| place(t.id, |p| p.loading));
        if active_loading && active_url == "about:blank" {
            active_url.clear(); // a page's new window: its address is not known before its page is there
        }
        let active_zoom = tabs.get(active_idx).map(|t| t.zoom).unwrap_or(1.0);
        let active_reader = tabs.get(active_idx).map(|t| t.reader_active).unwrap_or(false);
        let active_host = extract_host(&active_url);
        let site = site_policies.get(&active_host).cloned().unwrap_or_default();
        let downloads = engine.tasks.lock().map(|l| l.clone()).unwrap_or_default();
        let scripts = cached_scripts_for_push.lock().map(|s| s.clone()).unwrap_or_default();

        let ff_status = engine.ffmpeg_install_status.lock().map(|s| s.clone()).unwrap_or_default();
        if ff_status == "Installed!" || ff_status == "Ready" {
            ffmpeg_available_flag.store(true, Ordering::Relaxed);
        }
        // Bookmarks and history are most of the state and rarely change: sent only when they did.
        let lists_changed = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for b in bookmarks {
                (&b.url, &b.title, &b.folder).hash(&mut h);
            }
            history.len().hash(&mut h);
            for e in history.iter().take(HISTORY_IN_STATE) {
                (&e.url, &e.title, e.visited_at).hash(&mut h);
            }
            let v = h.finish();
            LISTS_SENT.with(|m| m.borrow_mut().insert(win_key, v)) != Some(v)
        };
        let snap = ChromeSnapshot {
            version: APP_VERSION,
            ffmpeg_available: ffmpeg_available_flag.load(Ordering::Relaxed),
            ffmpeg_status: ff_status,
            ytdlp_status: engine.ytdlp_install_status.lock().map(|s| s.clone()).unwrap_or_default(),
            adblock_status: blocker::global().status(),
            filters: blocker::global().view(),
            update_kind: update_kind_label().0.to_string(),
            update_label: update_kind_label().1,
            is_fullscreen,
            is_maximized: window.is_maximized(),
            import_sources: {
                if let (Ok(mut l), Some(e)) = (search_engine_label().lock(), global_settings.search_engines.get(global_settings.active_search_engine)) {
                    if *l != e.name {
                        *l = e.name.clone();
                    }
                }
                importer::ui_snapshot().0
            },
            pw_offer: passwords::global().offer.lock().map(|o| o.clone()).unwrap_or(None),
            passwords: passwords::global().with(|v| (v.views(), false)),
            pw_status: passwords::global().status.lock().map(|s| s.clone()).unwrap_or_default(),
            pw_csv_pending: passwords::global().csv_pending.load(std::sync::atomic::Ordering::Relaxed),
            force_dark_active: FORCE_DARK_AT_START.load(Ordering::Relaxed),
            dns_pending: DNS_AT_START.get().is_some_and(|(p, c)| *p != global_settings.dns_provider || (p == "custom" && *c != global_settings.dns_custom)),
            snap_native: SNAP_NATIVE.load(Ordering::Relaxed),
            perm_prompt: permission_prompt(tabs.get(active_idx).map(|t| t.id)),
            permissions: permissions::global().lock().map(|s| s.entries()).unwrap_or_default(),
            tab_groups: live_groups(tabs),
            window_key: WINDOW_KEY.with(|k| k.get()),
            extensions: EXTENSIONS.with(|e| e.borrow().clone()),
            ext_notice: EXT_NOTICE.with(|n| n.borrow_mut().take()),
            other_windows: OTHER_WINDOWS.with(|w| w.borrow().clone()),
            name_group: NEW_GROUP_TO_NAME.with(|n| n.take()),
            active_reader_available: tabs.get(active_idx).map(|t| READER_AVAILABLE.with(|r| r.borrow().contains(&t.id))).unwrap_or(false),
            peek: PEEK.with(|p| {
                p.borrow().as_ref().map(|k| PeekView {
                    url: k.webview.url().unwrap_or_default(),
                    rect: PEEK_RECT.with(|r| r.get()),
                })
            }),
            import_status: importer::ui_snapshot().1,
            has_closed_tabs,
            find_current,
            find_total,
            tabs: tabs
                .iter()
                .map(|t| TabSummary {
                    id: t.id,
                    title: t.title.clone(),
                    url: t.url.clone(),
                    incognito: t.incognito,
                    pinned: t.pinned,
                    playing_audio: t.playing_audio,
                    muted: t.muted,
                    sleeping: t.sleeping,
                    group: tab_group(t.id),
                    favicon: FAVICONS.with(|f| f.borrow().get(&t.id).cloned().unwrap_or_default()),
                })
                .collect(),
            menu_note: MENU_NOTE.with(|n| n.borrow().clone()),
            active_tab: active_idx,
            split_tab,
            insecure: is_insecure(&active_url),
            loading: active_loading,
            can_back: tabs.get(active_idx).is_some_and(|t| !t.past.is_empty() || t.webview.get().is_some_and(can_go_back)),
            can_forward: tabs.get(active_idx).and_then(|t| t.webview.get()).is_some_and(can_go_forward),
            active_site: sanitizer::site_name(&active_host).to_string(),
            active_url,
            active_host,
            active_zoom,
            active_reader,
            site_data_cleared,
            site,
            global: global_settings.clone(),
            blocked_count,
            streams: sniffed_streams.iter().filter(|s| tabs.get(active_idx).is_some_and(|t| t.id == s.tab_id)).cloned().collect(),
            bookmarks: lists_changed.then(|| bookmarks.to_vec()),
            history: lists_changed.then(|| history.iter().take(HISTORY_IN_STATE).cloned().collect()),
            userscripts: scripts,
            duplicate_alert: duplicate_alert.clone(),
            downloads,
        };

        if let Ok(json) = serde_json::to_string(&snap) {
            let anyway = PUSH_ALL.with(|c| c.take());
            if let Ok(mut prev) = last_chrome_json.lock() {
                if *prev == json && !anyway {
                    return;
                }
                *prev = json.clone();
            }
            let js = format!("if (window.renderChromeState) window.renderChromeState({});", json);
            let _ = chrome_wv.evaluate_script(&js);
        }
    };

    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);

    // Fill the toolbar's extension buttons.
    let _ = proxy.send_event(AppEvent::ChromeIpc("EXT_REFRESH".into()));

    // ------------------------------------------------------------ Multiple windows
    let mut parked: Vec<ParkedWindow> = Vec::new();
    let mut current_key: u64 = 1;
    let mut focused_key: u64 = 1;
    let mut next_window_key: u64 = 2;

    let started_at = std::time::Instant::now();
    if restart.crashed {
        let px = proxy.clone();
        rt_handle.spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let _ = px.send_event(AppEvent::AfterCrash);
        });
    }
    let mut session_on_disk: Vec<SavedTab> = Vec::new();
    let mut seen_guard_gen = state::guard_generation();
    let mut seen_view_count = 0usize;
    event_loop.run(move |event, elwt, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::LoopDestroyed = event {
            // Shunno is quitting: FFmpeg / yt-dlp runs end now, not after the process is gone.
            downloader::end_all_tools();
            save_history_if_due(None, &history);
            crashlog::end();
            return;
        }

        PUSH_FROM_PAGE.with(|c| {
            c.set(matches!(
                &event,
                Event::UserEvent(
                    AppEvent::ContentIpc(..)
                        | AppEvent::TabTitleChanged(..)
                        | AppEvent::TabUrlChanged(..)
                        | AppEvent::TabAudioChanged(..)
                        | AppEvent::TabFavicon(..)
                        | AppEvent::NativeStreamCaptured(..)
                        | AppEvent::StreamSizeResolved(..)
                )
            ))
        });

        // A site or browser setting changed: give every open tab (all windows, Little Shunno, Peek)
        // the new page script. It applies from each tab's next page load.
        if state::guard_generation() != seen_guard_gen {
            seen_guard_gen = state::guard_generation();
            let user_js = load_approved_user_scripts(&global_settings.approved_script_hashes);
            let script = build_content_init_script(&SitePolicy::default(), &global_settings, &ipc_token, &user_js);
            let mut views: Vec<(&WebView, usize)> = Vec::new();
            for t in tabs.iter().chain(parked.iter().flat_map(|p| p.tabs.iter())) {
                if let Some(wv) = t.webview.get() {
                    views.push((wv, t.id));
                }
            }
            for p in parked.iter().filter_map(|p| p.peek.as_ref()) {
                views.push((&p.webview, p.id));
            }
            if let Some(l) = little.as_ref() {
                views.push((&l.content, l.id));
            }
            // Extension pages (popups and options open in Peek) never get the page script or its token.
            let is_ext = |wv: &WebView| wv.url().map(|u| u.starts_with("chrome-extension://")).unwrap_or(false);
            for (wv, id) in views {
                if !is_ext(wv) {
                    install_content_guard(wv, id, &script, Then::Nothing);
                }
            }
            PEEK.with(|p| {
                if let Some(p) = p.borrow().as_ref() {
                    if !is_ext(&p.webview) {
                        install_content_guard(&p.webview, p.id, &script, Then::Nothing);
                    }
                }
            });
        }

        // Fewer web views than last time: drop per-tab bookkeeping of the ones that closed.
        {
            let mut live: std::collections::HashSet<usize> = tabs.iter().chain(parked.iter().flat_map(|p| p.tabs.iter())).map(|t| t.id).collect();
            live.extend(parked.iter().filter_map(|p| p.peek.as_ref()).map(|p| p.id));
            live.extend(little.as_ref().map(|l| l.id));
            live.extend(PEEK.with(|p| p.borrow().as_ref().map(|p| p.id)));
            if live.len() < seen_view_count {
                pending_picks.retain(|id| live.contains(id));
                pending_grabs.retain(|id| live.contains(id));
                pending_offline_saves.retain(|id| live.contains(id));
                READER_AVAILABLE.with(|m| m.borrow_mut().retain(|id| live.contains(id)));
                OPENERS.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                ASKED_LAST.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                sniffed_streams.retain(|s| live.contains(&s.tab_id));
                MAIN_NAV.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                PLACES.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                TAB_NET_POLICY.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                #[cfg(windows)]
                {
                    GUARD_IDS.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                    SCRIPTLETS.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                    TAB_NET_FILTERS.with(|m| m.borrow_mut().retain(|id, _| live.contains(id)));
                }
            }
            seen_view_count = live.len();
        }

        // Swap another window's state into the loop's locals (and the current one out).
        macro_rules! swap_window {
            ($p:expr) => {{
                let p: &mut ParkedWindow = $p;
                std::mem::swap(&mut window, &mut p.window);
                std::mem::swap(&mut chrome_wv, &mut p.chrome_wv);
                std::mem::swap(&mut tabs, &mut p.tabs);
                std::mem::swap(&mut active_tab_idx, &mut p.active_tab_idx);
                std::mem::swap(&mut split_tab_idx, &mut p.split_tab_idx);
                std::mem::swap(&mut drawer_open, &mut p.drawer_open);
                std::mem::swap(&mut engine_menu_open, &mut p.engine_menu_open);
                std::mem::swap(&mut palette_open, &mut p.palette_open);
                std::mem::swap(&mut is_fullscreen, &mut p.is_fullscreen);
                std::mem::swap(&mut find_current, &mut p.find_current);
                std::mem::swap(&mut find_total, &mut p.find_total);
                std::mem::swap(&mut site_data_cleared, &mut p.site_data_cleared);
                std::mem::swap(&mut current_key, &mut p.key);
                p.chrome_last_h = CHROME_LAST_H.with(|c| c.replace(p.chrome_last_h));
                p.sheet_open = SHEET_OPEN.with(|c| c.replace(p.sheet_open));
                p.chrome_bar_h = f64::from_bits(CHROME_BAR_H_BITS.swap(p.chrome_bar_h.to_bits(), Ordering::Relaxed));
                p.tab_flow = swap_tab_flow(std::mem::take(&mut p.tab_flow));
                PEEK.with(|k| std::mem::swap(&mut *k.borrow_mut(), &mut p.peek));
                p.peek_rect = PEEK_RECT.with(|c| c.replace(p.peek_rect));
                p.page_fs = PAGE_FS.with(|c| c.replace(p.page_fs));
            }};
        }
        macro_rules! leave_page_fullscreen {
            () => {{
                let was = PAGE_FS.with(|c| c.replace(PageFs { turn: c.get().turn, ..Default::default() }));
                if let Some(id) = was.tab {
                    eval_in_tab(&tabs, id, EXIT_FULLSCREEN_JS); // no effect if the page left by itself
                }
                if let (true, Some(other)) = (was.swapped, split_tab_idx) {
                    split_tab_idx = Some(active_tab_idx);
                    active_tab_idx = other;
                }
                is_fullscreen = was.by_f11;
                if !is_fullscreen {
                    apply_native_fullscreen(&window, false);
                }
                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                // The keyboard stays with the page (a video player's own keys).
                if let Some(wv) = was.tab.and_then(|id| tabs.iter().find(|t| t.id == id)).and_then(|t| t.webview.get()) {
                    focus_webview_programmatically(wv);
                }
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }};
        }
        // Another tab came to the front, or the tab was closed: the window is not full screen for it.
        if PAGE_FS.with(|c| c.get().tab).is_some_and(|id| tabs.get(active_tab_idx).map(|t| t.id) != Some(id)) {
            leave_page_fullscreen!();
        }
        // The browser closed a panel by itself: the toolbar page closes it as well.
        if !drawer_open && panels.remove(&current_key) {
            let _ = chrome_wv.evaluate_script("window.__panelGone && window.__panelGone()");
        }
        macro_rules! switch_to {
            ($k:expr) => {{
                let k: u64 = $k;
                if k != current_key {
                    if let Some(i) = parked.iter().position(|p| p.key == k) {
                        swap_window!(&mut parked[i]);
                    }
                }
            }};
        }
        // Every non-incognito tab of every window, for the saved session (this window first).
        macro_rules! session_tabs {
            () => {{
                let mut v: Vec<SavedTab> = Vec::new();
                let all = std::iter::once((&tabs, active_tab_idx)).chain(parked.iter().map(|p| (&p.tabs, p.active_tab_idx)));
                for (w, (ts, front)) in all.enumerate() {
                    for (i, t) in ts.iter().enumerate().filter(|(_, t)| !t.incognito) {
                        v.push(SavedTab { title: t.title.clone(), url: t.url.clone(), pinned: t.pinned, active: i == front, group: tab_group(t.id), window: w as u32 });
                    }
                }
                v
            }};
        }
        // A new, empty browser window (made current; the caller adds tabs).
        macro_rules! open_window {
            ($pos:expr) => {{
                let key = next_window_key;
                next_window_key += 1;
                let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                let mut wb = WindowBuilder::new()
                    .with_title(window_title_for_profile(&BrowserStorage::load_profiles()))
                    .with_decorations(false)
                    .with_window_icon(load_embedded_window_icon())
                    .with_inner_size(LogicalSize::new(size.width.max(640.0), size.height.max(420.0)))
                    .with_min_inner_size(LogicalSize::new(MIN_WINDOW_W, MIN_WINDOW_H));
                let pos: Option<(f64, f64)> = $pos;
                match pos {
                    Some((x, y)) => wb = wb.with_position(tao::dpi::PhysicalPosition::new(x, y)),
                    None => {
                        if let Some(p) = window.outer_position().ok().filter(|_| !window.is_minimized()) {
                            wb = wb.with_position(tao::dpi::PhysicalPosition::new(p.x + 36, p.y + 36));
                        }
                    }
                }
                match wb.build(elwt) {
                    Ok(nw) => {
                        let cp = proxy.clone();
                        #[allow(unused_mut)]
                        let mut cb = WebViewBuilder::new_as_child(&nw);
                        #[cfg(windows)]
                        {
                            use wry::WebViewBuilderExtWindows;
                            cb = cb.with_additional_browser_args(state::browser_args(FORCE_DARK_AT_START.load(Ordering::Relaxed)));
                        }
                        let cb = lock_own_page(cb);
                        let built = cb
                            .with_web_context(&mut web_context)
                            .with_bounds(Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(size.width, CHROME_BAR_HEIGHT).into() })
                            .with_transparent(true)
                            .with_html(ui_chrome::chrome_html())
                            .with_ipc_handler(move |req| {
                                let _ = cp.send_event(AppEvent::ChromeIpcW(key, req.body().clone()));
                            })
                            .build();
                        match built {
                            Ok(nc) => {
                                install_native_win32_window_features(&nw, &nc);
                                set_frame_theme(&nw, global_settings.full_dark_mode);
                                #[cfg(windows)]
                                unsafe {
                                    use tao::platform::windows::WindowExtWindows;
                                    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_STYLE, WS_MAXIMIZEBOX};
                                    use wry::WebViewExtWindows;
                                    let mut host = windows::Win32::Foundation::HWND::default();
                                    if nc.controller().ParentWindow(&mut host).is_ok() {
                                        set_chrome_host(nw.hwnd() as isize, host.0);
                                    }
                                    if SNAP_NATIVE.load(Ordering::Relaxed) {
                                        let h = windows::Win32::Foundation::HWND(nw.hwnd() as isize);
                                        let st = GetWindowLongPtrW(h, GWL_STYLE);
                                        SetWindowLongPtrW(h, GWL_STYLE, st | WS_MAXIMIZEBOX.0 as isize);
                                    }
                                }
                                attach_accelerator_hook(&nc, proxy.clone(), None);
                                watch_engine(&nc, "the toolbar", move || Some(AppEvent::ToolbarGone(key)), proxy.clone());
                                parked.push(ParkedWindow {
                                    key,
                                    window: nw,
                                    chrome_wv: nc,
                                    tabs: Vec::new(),
                                    active_tab_idx: 0,
                                    split_tab_idx: None,
                                    drawer_open: false,
                                    engine_menu_open: false,
                                    palette_open: false,
                                    is_fullscreen: false,
                                    find_current: 0,
                                    find_total: 0,
                                    site_data_cleared: false,
                                    chrome_last_h: 0.0,
                                    sheet_open: false,
                                    chrome_bar_h: chrome_bar_height(),
                                    peek: None,
                                    peek_rect: [0.0; 4],
                                    tab_flow: TabFlow::default(),
                                    page_fs: PageFs::default(),
                                });
                                switch_to!(key);
                                focused_key = key;
                                true
                            }
                            Err(_) => false,
                        }
                    }
                    Err(_) => false,
                }
            }};
        }
        // Move a live tab's web view under the current window (no reload).
        macro_rules! adopt_webview {
            ($wv:expr) => {{
                #[cfg(windows)]
                unsafe {
                    use tao::platform::windows::WindowExtWindows;
                    use windows::Win32::UI::WindowsAndMessaging::SetParent;
                    use wry::WebViewExtWindows;
                    let mut host = windows::Win32::Foundation::HWND::default();
                    if $wv.controller().ParentWindow(&mut host).is_ok() {
                        let _ = SetParent(host, windows::Win32::Foundation::HWND(window.hwnd() as isize));
                    }
                }
            }};
        }
        // Close the current window (others stay open): its tabs go to Recently Closed.
        macro_rules! close_current_window {
            () => {{
                let _ = close_peek();
                for t in tabs.drain(..) {
                    if !t.incognito && t.url != "shunno://newtab" {
                        closed_tabs.push(SavedTab { title: t.title.clone(), url: t.url.clone(), ..Default::default() });
                    }
                    set_tab_group(t.id, None);
                }
                #[cfg(windows)]
                let closing_hwnd = {
                    use tao::platform::windows::WindowExtWindows;
                    window.hwnd() as isize
                };
                little::hotkey_owner_closed();
                let mut next = parked.pop().expect("another window");
                swap_window!(&mut next);
                // Destroyed first, forgotten after: its WM_DESTROY still finds its own window procedure.
                drop(next);
                #[cfg(windows)]
                forget_window_native(closing_hwnd);
                focused_key = current_key;
                window.set_focus();
                #[cfg(windows)]
                {
                    use tao::platform::windows::WindowExtWindows;
                    little::publish_main_window(window.hwnd() as isize);
                    little::register_hotkey(window.hwnd() as isize);
                }
                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }};
        }

        // A new tab opened by the page or part of the browser with id `$opener`; `$behind`: the tab in
        // front stays there.
        macro_rules! open_tab {
            ($url:expr, $private:expr, $opener:expr, $behind:expr) => {{
                let (url, private): (String, bool) = ($url, $private);
                let pol = site_policies.get(&extract_host(&url)).cloned().unwrap_or_default();
                let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                if let Ok(wv) = create_tab_webview(&window, &mut web_context, tid, &url, &pol, &global_settings, &ipc_token, proxy.clone(), private) {
                    OPENERS.with(|o| o.borrow_mut().insert(tid, $opener));
                    tabs.push(BrowserTab {
                        id: tid,
                        title: url.clone(),
                        // A page's window is empty until its page is there, and that page can write in it.
                        url: if place(tid, |p| p.of_page) { "about:blank".into() } else { url },
                        incognito: private,
                        pinned: false,
                        playing_audio: false,
                        muted: false,
                        reader_active: false,
                        sleeping: false,
                        last_active_secs: now_epoch_secs(),
                        zoom: pol.zoom,
                        low_memory: false,
                        past: Vec::new(),
                        webview: TabView(Some(wv)),
                    });
                    if !$behind {
                        CAME_FROM.with(|c| c.borrow_mut().opened(tid, tabs.get(active_tab_idx).map(|t| t.id)));
                        active_tab_idx = tabs.len() - 1;
                    }
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                }
            }};
        }

        // Route the event to its window.
        if let Event::WindowEvent { window_id, .. } = &event {
            let ours = *window_id == window.id()
                || parked.iter().any(|p| p.window.id() == *window_id)
                || little.as_ref().map(|l| l.window.id()) == Some(*window_id);
            if !ours {
                return;
            }
        }
        let event = match event {
            Event::UserEvent(AppEvent::ChromeIpcW(k, m)) => {
                switch_to!(k);
                Event::UserEvent(AppEvent::ChromeIpc(m))
            }
            Event::UserEvent(AppEvent::FlushChrome(k)) => {
                switch_to!(k);
                Event::UserEvent(AppEvent::FlushChrome(k))
            }
            Event::UserEvent(AppEvent::ToolbarGone(k)) => {
                switch_to!(k);
                Event::UserEvent(AppEvent::ToolbarGone(k))
            }
            Event::UserEvent(AppEvent::FullscreenNote(k, turn, note)) => {
                switch_to!(k);
                Event::UserEvent(AppEvent::FullscreenNote(k, turn, note))
            }
            e => {
                let target = match &e {
                    Event::WindowEvent { window_id, .. } => {
                        if *window_id == window.id() {
                            Some(current_key)
                        } else {
                            parked.iter().find(|p| p.window.id() == *window_id).map(|p| p.key)
                        }
                    }
                    Event::UserEvent(ue) => Some(
                        event_tab_id(ue)
                            .and_then(|t| {
                                if tabs.iter().any(|x| x.id == t) || peek_id() == Some(t) {
                                    Some(current_key)
                                } else {
                                    parked
                                        .iter()
                                        .find(|p| p.tabs.iter().any(|x| x.id == t) || p.peek.as_ref().map(|k| k.id) == Some(t))
                                        .map(|p| p.key)
                                }
                            })
                            .unwrap_or(focused_key),
                    ),
                    _ => None,
                };
                if let Some(k) = target {
                    switch_to!(k);
                }
                e
            }
        };
        // Per-window values the toolbar snapshot reads; recomputed whenever another window is swapped in.
        macro_rules! refresh_window_locals {
            () => {{
                WINDOW_KEY.with(|k| k.set(current_key));
                OTHER_WINDOWS.with(|w| {
                    *w.borrow_mut() = parked
                        .iter()
                        .map(|p| WindowView { key: p.key, title: p.tabs.get(p.active_tab_idx).map(|t| t.title.clone()).unwrap_or_default() })
                        .collect()
                });
                OTHER_TAB_IDS.with(|o| *o.borrow_mut() = parked.iter().flat_map(|p| p.tabs.iter().map(|t| t.id)).collect());
            }};
        }
        refresh_window_locals!();

        // The tabs on screen are loaded and use normal memory, whichever way they got there.
        if let Event::MainEventsCleared = event {
            let wants = |tabs: &[BrowserTab], at: usize, split: Option<usize>| {
                [Some(at), split].into_iter().flatten().any(|i| tabs.get(i).is_some_and(|t| t.low_memory || t.sleeping || t.webview.get().is_none()))
            };
            if !wants(&tabs, active_tab_idx, split_tab_idx) {
                let Some(k) = parked.iter().find(|p| wants(&p.tabs, p.active_tab_idx, p.split_tab_idx)).map(|p| p.key) else { return };
                switch_to!(k);
                refresh_window_locals!();
            }
            let mut failed = false;
            for i in [Some(active_tab_idx), split_tab_idx].into_iter().flatten() {
                let Some(tab) = tabs.get_mut(i) else { continue };
                if let Some(wv) = tab.webview.get() {
                    if std::mem::take(&mut tab.low_memory) {
                        set_low_memory(wv, false);
                    }
                    if std::mem::take(&mut tab.sleeping) {
                        resume_tab_webview(wv);
                    }
                    continue;
                }
                let answer = TAB_ANSWERS.with(|a| a.borrow_mut().remove(&tab.id)).map(|x| x.0).unwrap_or_default();
                WAKE_SCRIPT.with(|w| *w.borrow_mut() = Some((tab.id, tab_memory::restore_script(&answer))));
                let pol = site_policies.get(&extract_host(&tab.url)).cloned().unwrap_or_default();
                match create_tab_webview(&window, &mut web_context, tab.id, &tab.url, &pol, &global_settings, &ipc_token, proxy.clone(), tab.incognito) {
                    Ok(wv) => {
                        if (tab.zoom - pol.zoom).abs() > 0.01 {
                            apply_tab_zoom(&wv, tab.zoom);
                        }
                        if tab.muted {
                            set_webview_muted(&wv, true);
                        }
                        tab.webview.0 = Some(wv);
                        // The layout made while the tab had no web view counts as applied: it was not.
                        TAB_APPLIED.with(|m| m.borrow_mut().remove(&tab.id));
                        tab.sleeping = false;
                        tab.last_active_secs = now_epoch_secs();
                    }
                    Err(e) => {
                        // Another tab is shown; this one is tried again when it is next opened.
                        eprintln!("[tabs] could not load the tab again: {e}");
                        active_tab_idx = tabs.iter().position(|t| t.webview.get().is_some()).unwrap_or(0);
                        split_tab_idx = None;
                        failed = true;
                        break;
                    }
                }
            }
            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
            // Not after a failure: the event would bring us straight back here.
            if !failed {
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }
            return;
        }

        // Little Shunno's own window events never reach the main window's handlers.
        if let Event::WindowEvent { window_id, event: ref wev, .. } = event {
            if little.as_ref().map(|l| l.window.id()) == Some(window_id) {
                match wev {
                    WindowEvent::CloseRequested => {
                        little = None;
                        sweep_permissions(&tabs, &[]);
                    }
                    WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                        if let Some(l) = little.as_ref() {
                            layout_little(l);
                        }
                    }
                    _ => {}
                }
                return;
            }
        }

        match event {
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                // Keeps the maximize/restore icon and corner radius in sync (state push is de-duplicated).
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::WindowEvent {
                event: WindowEvent::Focused(true),
                ..
            } => {
                // Remember this profile as the one in use (links and Ctrl+Alt+N follow it),
                // and take Ctrl+Alt+N if the window that held it has closed.
                BrowserStorage::save_last_profile(state::profile_id());
                // This window is now the one shortcuts, links and new tabs go to.
                let changed = focused_key != current_key;
                focused_key = current_key;
                #[cfg(windows)]
                {
                    use tao::platform::windows::WindowExtWindows;
                    little::register_hotkey(window.hwnd() as isize);
                    if changed {
                        little::publish_main_window(window.hwnd() as isize);
                    }
                }
                if changed {
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                }
            }

            Event::WindowEvent {
                event: WindowEvent::Focused(false),
                ..
            } => {
                if global_settings.auto_pip_on_blur {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        let _ = tab.webview.evaluate_script(&page_call("TogglePiP", ""));
                    }
                }
            }

            Event::WindowEvent {
                event: WindowEvent::KeyboardInput { event: key_ev, .. },
                ..
            } => {
                if key_ev.physical_key == KeyCode::F11 && key_ev.state == ElementState::Pressed {
                    let _ = proxy.send_event(AppEvent::ToggleFullscreen(None));
                }
            }

            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if !parked.is_empty() {
                    close_current_window!();
                    return;
                }
                let to_save: Vec<SavedTab> = session_tabs!();
                BrowserStorage::save_session(&to_save);
                save_groups();
                *control_flow = ControlFlow::Exit;
            }

            Event::UserEvent(AppEvent::PermissionRequest(id)) => {
                #[cfg(windows)]
                {
                    // Private? Answer now if a saved decision or a default applies; otherwise ask.
                    let found = PERM_PENDING.with(|q| {
                        let mut q = q.borrow_mut();
                        let p = q.iter_mut().find(|p| p.id == id)?;
                        let main_tab = tabs.iter().find(|t| t.id == p.tab_id);
                        p.private = match main_tab {
                            Some(t) => t.incognito,
                            None => PEEK.with(|k| k.borrow().as_ref().filter(|k| k.id == p.tab_id).map(|k| k.incognito)).unwrap_or(false),
                        };
                        Some((p.origin.clone(), p.kind, p.private))
                    });
                    if let Some((origin, kind, private)) = found {
                        let saved = permissions::global().lock().ok().and_then(|s| s.get(&origin, kind));
                        if let Some(d) = permissions::resolve(saved, kind, private) {
                            answer_permission(id, d, false);
                            return;
                        }
                    }
                }
                if let Some(l) = little.as_ref() {
                    little_sync_permission(l);
                }
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }

            Event::UserEvent(AppEvent::SleepCheck) => {
                sweep_permissions(&tabs, &little.as_ref().map(|l| vec![l.id]).unwrap_or_default());
                // Every window's tabs sleep and archive, not only the focused window's.
                let keys: Vec<u64> = std::iter::once(current_key).chain(parked.iter().map(|p| p.key)).collect();
                for key in keys {
                switch_to!(key);
                refresh_window_locals!();
                let now = now_epoch_secs();
                let mut changed = false;
                // Visible tabs are "in use": keep their clock fresh so switching away starts the idle timer.
                for (idx, tab) in tabs.iter_mut().enumerate() {
                    if idx == active_tab_idx || split_tab_idx == Some(idx) {
                        tab.last_active_secs = now;
                    }
                }
                // Arc-style auto-archive: close long-unused tabs; they stay reopenable (Ctrl+Shift+T) and in history.
                let probes: Vec<state::ArchiveProbe> = tabs
                    .iter()
                    .enumerate()
                    .map(|(idx, t)| state::ArchiveProbe {
                        last_active_secs: t.last_active_secs,
                        pinned: t.pinned,
                        playing_audio: t.playing_audio,
                        visible: idx == active_tab_idx || split_tab_idx == Some(idx),
                        incognito: t.incognito,
                    })
                    .collect();
                let doomed = state::tabs_to_archive(now, global_settings.auto_archive_hours, &probes);
                if !doomed.is_empty() {
                    let active_id = tabs.get(active_tab_idx).map(|t| t.id);
                    let split_id = split_tab_idx.and_then(|i| tabs.get(i)).map(|t| t.id);
                    for idx in doomed {
                        let removed = tabs.remove(idx);
                        set_tab_group(removed.id, None);
                        if removed.url != "shunno://newtab" {
                            closed_tabs.push(SavedTab { title: removed.title, url: removed.url, ..Default::default() });
                        }
                    }
                    active_tab_idx = active_id.and_then(|id| tabs.iter().position(|t| t.id == id)).unwrap_or(0);
                    split_tab_idx = split_id.and_then(|id| tabs.iter().position(|t| t.id == id));
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    changed = true;
                }
                for (idx, tab) in tabs.iter_mut().enumerate() {
                    let is_visible_pane = idx == active_tab_idx || split_tab_idx == Some(idx);
                    if !is_visible_pane
                        && !tab.pinned
                        && !tab.playing_audio
                        && !tab.sleeping
                        && tab.url != "shunno://newtab"
                        && now.saturating_sub(tab.last_active_secs) >= tab_memory::PAUSE_AFTER_SECS
                    {
                        if let Some(wv) = tab.webview.get() {
                            pause_tab(wv, tab.id);
                        }
                        tab.sleeping = true;
                        changed = true;
                    }
                }
                let downloads = webview_downloads_running();
                // A closed tab's note goes with it.
                TAB_ANSWERS.with(|a| {
                    a.borrow_mut().retain(|id, _| tabs.iter().chain(parked.iter().flat_map(|p| p.tabs.iter())).any(|t| t.id == *id))
                });
                for (idx, tab) in tabs.iter_mut().enumerate() {
                    let visible = idx == active_tab_idx || split_tab_idx == Some(idx);
                    let idle = now.saturating_sub(tab.last_active_secs);
                    if !visible && !tab.playing_audio && !tab.low_memory && idle >= tab_memory::LOW_AFTER_SECS {
                        if let Some(wv) = tab.webview.get() {
                            set_low_memory(wv, true);
                            tab.low_memory = true;
                        }
                    }
                    let probe = tab_memory::Probe {
                        idle_secs: idle,
                        visible,
                        pinned: tab.pinned,
                        playing_audio: tab.playing_audio,
                        incognito: tab.incognito,
                        paused: tab.sleeping,
                        safe: TAB_ANSWERS.with(|a| a.borrow().contains_key(&tab.id)),
                        url: &tab.url,
                    };
                    if !downloads && tab.webview.get().is_some() && tab_memory::may_unload(global_settings.unload_after_mins, &probe) {
                        // The answer stays for the day the tab is opened again; only its page list moves.
                        TAB_ANSWERS.with(|a| if let Some(x) = a.borrow_mut().get_mut(&tab.id) { tab.past.append(&mut x.1) });
                        tab.webview.0 = None;
                        tab.low_memory = false;
                        tab.reader_active = false;
                        forget_tab_view(tab.id);
                    }
                }
                if changed {
                    push_chrome_state(
                        &window,
                        &chrome_wv,
                        &tabs,
                        active_tab_idx,
                        split_tab_idx,
                        &site_policies,
                        &global_settings,
                        blocked_count,
                        &sniffed_streams,
                        &bookmarks,
                        &history,
                        &duplicate_alert,
                        !closed_tabs.is_empty(),
                        find_current,
                        find_total,
                        site_data_cleared,
                        is_fullscreen,
                        &engine,
                    );
                }
                }
                switch_to!(focused_key);
                refresh_window_locals!();
                crashlog::alive();
                // The open tabs, written when they changed: a crash, a power cut or a Windows restart
                // costs at most the last minute. Not while windows of the last session are still opening.
                if RESTORES_PENDING.with(|r| r.get()) == 0 {
                    let open: Vec<SavedTab> = session_tabs!();
                    if open != session_on_disk {
                        BrowserStorage::save_session(&open);
                        save_groups();
                        session_on_disk = open;
                    }
                }
            }

            Event::UserEvent(AppEvent::PageFullscreen(tab_id, on)) => {
                if let Some(l) = little.as_ref().filter(|l| l.id == tab_id) {
                    let full = l.full.get();
                    if on != full.on && (on || full.by_page) {
                        little_full(l, on, true, &proxy);
                    }
                    return;
                }
                let now = PAGE_FS.with(|c| c.get());
                if !on {
                    if now.tab == Some(tab_id) {
                        leave_page_fullscreen!();
                    }
                    return;
                }
                // A Peek is not a tab: its video fills the Peek.
                let Some(idx) = tabs.iter().position(|t| t.id == tab_id) else { return };
                if now.tab == Some(tab_id) {
                    return;
                }
                let swapped = split_tab_idx == Some(idx);
                if idx != active_tab_idx && !swapped {
                    eval_in_tab(&tabs, tab_id, EXIT_FULLSCREEN_JS); // not on screen
                    return;
                }
                if swapped {
                    split_tab_idx = Some(active_tab_idx);
                    active_tab_idx = idx;
                }
                let turn = now.turn.wrapping_add(1);
                PAGE_FS.with(|c| c.set(PageFs { tab: Some(tab_id), swapped, by_f11: is_fullscreen, note: Note::Drawing, turn }));
                is_fullscreen = true;
                drawer_open = false;
                apply_native_fullscreen(&window, true);
                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                let host = extract_host(&tabs[active_tab_idx].url);
                let _ = chrome_wv.evaluate_script(&format!("window.__fsNote && window.__fsNote({})", serde_json::json!(sanitizer::site_name(&host))));
                fullscreen_note_later(&proxy, current_key, turn, Note::On, 120);
                fullscreen_note_later(&proxy, current_key, turn, Note::Off, 4200);
                let _ = proxy.send_event(AppEvent::RefreshChrome);
                return;
            }

            Event::UserEvent(AppEvent::FullscreenNote(key, turn, note)) => {
                if key == 0 {
                    if let Some(l) = little.as_ref().filter(|l| l.full.get().on && l.full.get().turn == turn) {
                        l.full.set(LittleFull { bar: false, ..l.full.get() });
                        layout_little(l);
                    }
                    return;
                }
                let now = PAGE_FS.with(|c| c.get());
                if now.tab.is_some() && now.turn == turn {
                    PAGE_FS.with(|c| c.set(PageFs { note, ..now }));
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                }
                return;
            }

            Event::UserEvent(AppEvent::ToggleFullscreen(view)) => {
                if last_fs_toggle.elapsed() < Duration::from_millis(300) {
                    return;
                }
                last_fs_toggle = std::time::Instant::now();
                if let Some(l) = little.as_ref().filter(|l| Some(l.id) == view) {
                    if l.full.get().by_page {
                        let _ = l.content.evaluate_script(EXIT_FULLSCREEN_JS);
                    }
                    little_full(l, !l.full.get().on, false, &proxy);
                    return;
                }
                // F11 also ends what a page's video began.
                if PAGE_FS.with(|c| c.get().tab.is_some()) {
                    leave_page_fullscreen!();
                    if !is_fullscreen {
                        return;
                    }
                }
                drawer_open = false;
                is_fullscreen = !is_fullscreen;
                // Smooth transition: the window glides to its new frame in about a quarter second,
                // the pages re-laid out with it every frame (no jump, no blank strip), then the
                // final frame is set exactly. Skipped when Windows animation effects are off.
                #[cfg(windows)]
                if let Some((from, to)) = fullscreen_motion(&window, is_fullscreen) {
                    const DURATION: f64 = 0.26;
                    let started = std::time::Instant::now();
                    loop {
                        let t = (started.elapsed().as_secs_f64() / DURATION).min(1.0);
                        fullscreen_frame(&window, from, to, t);
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        if t >= 1.0 {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(8));
                    }
                }
                apply_native_fullscreen(&window, is_fullscreen);
                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                if is_fullscreen {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        if tab.url != "shunno://newtab" {
                            if let Some(wv) = tab.webview.get() {
                                focus_webview_programmatically(wv);
                            }
                        } else {
                            focus_webview_programmatically(&chrome_wv);
                        }
                    }
                } else {
                    focus_webview_programmatically(&chrome_wv);
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::FlushChrome(key)) => {
                // An update for the user meanwhile already carried it.
                if key == current_key && PUSH_PENDING.with(|p| p.borrow().contains(&key)) {
                    push_chrome_state(
                        &window,
                        &chrome_wv,
                        &tabs,
                        active_tab_idx,
                        split_tab_idx,
                        &site_policies,
                        &global_settings,
                        blocked_count,
                        &sniffed_streams,
                        &bookmarks,
                        &history,
                        &duplicate_alert,
                        !closed_tabs.is_empty(),
                        find_current,
                        find_total,
                        site_data_cleared,
                        is_fullscreen,
                        &engine,
                    );
                }
            }

            Event::UserEvent(AppEvent::RefreshChrome) => {
                let active_now = engine
                    .tasks
                    .lock()
                    .map(|l| l.iter().any(|t| t.status == "DOWNLOADING" || t.status == "MUXING" || t.status == "QUEUED"))
                    .unwrap_or(false);
                if active_now {
                    had_active_downloads = true;
                } else if had_active_downloads {
                    had_active_downloads = false;
                    match global_settings.on_queue_complete.as_str() {
                        "OPEN_FOLDER" => {
                            let dir = BrowserStorage::downloads_root_dir();
                            let _ = Command::new("explorer.exe").arg(dir).spawn();
                        }
                        "EXIT_APP" => {
                            *control_flow = ControlFlow::Exit;
                            return;
                        }
                        _ => {}
                    }
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::TabTitleChanged(tab_id, new_title)) if little.as_ref().map(|l| l.id) == Some(tab_id) => {
                if let Some(l) = little.as_ref() {
                    let t = new_title.trim();
                    l.window.set_title(&if t.is_empty() { "Little Shunno".to_string() } else { format!("{t} \u{2014} Little Shunno") });
                }
            }

            Event::UserEvent(AppEvent::TabTitleChanged(tab_id, new_title)) => {
                if !new_title.trim().is_empty() {
                    // (The engine calls Shunno's own New Tab page "about:blank".)
                    if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id && t.url != "shunno://newtab") {
                        tab.title = new_title;
                    }
                    push_chrome_state(
                        &window,
                        &chrome_wv,
                        &tabs,
                        active_tab_idx,
                        split_tab_idx,
                        &site_policies,
                        &global_settings,
                        blocked_count,
                        &sniffed_streams,
                        &bookmarks,
                        &history,
                        &duplicate_alert,
                        !closed_tabs.is_empty(),
                        find_current,
                        find_total,
                        site_data_cleared,
                        is_fullscreen,
                        &engine,
                    );
                }
            }

            Event::UserEvent(AppEvent::NotStarted(tab_id)) => {
                if place(tab_id, |p| p.not_started()) {
                    let view = tabs.iter().find(|t| t.id == tab_id).and_then(|t| t.webview.get());
                    let view = view.or(little.as_ref().filter(|l| l.id == tab_id).map(|l| &l.content));
                    if let Some(url) = view.and_then(|w| w.url().ok()) {
                        let _ = proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
                    }
                }
                return;
            }

            Event::UserEvent(AppEvent::TabUrlChanged(tab_id, source)) => {
                let (address, back) = place(tab_id, |p| (p.address(&source), p.went_back()));
                if let Some(l) = little.as_ref().filter(|l| l.id == tab_id) {
                    if let Some(a) = address {
                        show_in_little_bar(&l.bar, if a == "shunno://newtab" { "" } else { &a });
                    }
                    return;
                }
                let mut home = false;
                if let (Some(url), Some(tab)) = (address, tabs.iter_mut().find(|t| t.id == tab_id)) {
                    let h = extract_host(&url);
                    if tab.url != url {
                        // The picker belongs to the page it was started on.
                        pending_picks.remove(&tab_id);
                        home = (url == "shunno://newtab") != (tab.url == "shunno://newtab");
                        tab.url = url;
                    }
                    if let Some(title) = tab.webview.get().filter(|_| back).and_then(title_of) {
                        tab.title = title;
                    }
                    if tab.url == "shunno://newtab" {
                        tab.title = if tab.incognito { "Private Tab" } else { "New Tab" }.to_string();
                    } else if !h.is_empty() && (tab.title.is_empty() || tab.title == "New Tab" || tab.title.starts_with("http")) {
                        tab.title = h.clone();
                    }
                    if !h.is_empty() && place(tab_id, |p| p.new_site(&h)) {
                        let saved_zoom = site_policies.get(&h).map(|p| p.zoom).unwrap_or(1.0);
                        if (tab.zoom - saved_zoom).abs() > 0.01 {
                            tab.zoom = saved_zoom;
                            if let Some(wv) = tab.webview.get() {
                                apply_tab_zoom(wv, saved_zoom);
                            }
                        }
                    }
                }
                if home {
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::TabZoomChanged(tab_id, new_zoom)) => {
                if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.zoom = new_zoom;
                    let host = extract_host(&tab.url);
                    // The zoom of a site is kept with its name: not for a private tab.
                    if !host.is_empty() && tab.url != "shunno://newtab" && !tab.incognito {
                        let pol = site_policies.entry(host).or_default();
                        if (pol.zoom - new_zoom).abs() > 0.01 {
                            pol.zoom = new_zoom;
                            BrowserStorage::save_site_policies(&site_policies);
                        }
                    }
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::TabFavicon(tab_id, url)) => {
                let changed = FAVICONS.with(|f| {
                    let mut f = f.borrow_mut();
                    if f.len() > 400 {
                        // Long sessions: forget icons of tabs no longer in this window.
                        f.retain(|id, _| tabs.iter().any(|t| t.id == *id));
                    }
                    if url.is_empty() {
                        f.remove(&tab_id).is_some()
                    } else {
                        f.insert(tab_id, url.clone()).as_ref() != Some(&url)
                    }
                });
                if changed {
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                }
            }

            Event::UserEvent(AppEvent::TabAudioChanged(tab_id, playing)) => {
                if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.playing_audio = playing;
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::NativeStreamCaptured(tab_id, stream_url, ext, size_label)) => {
                if !sniffed_streams.iter().any(|s| s.tab_id == tab_id && s.url == stream_url) {
                    let tab_title = tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .map(|t| t.title.clone())
                        .filter(|t| !t.is_empty() && t != "New Tab")
                        .unwrap_or_else(|| "Media Stream".to_string());
                    let display_name = format!("{} ({})", tab_title, ext.trim_start_matches('.'));
                    sniffed_streams.insert(
                        0,
                        SniffedStreamItem {
                            url: stream_url.clone(),
                            name: display_name.clone(),
                            size_label: size_label.clone(),
                            tab_id,
                        },
                    );
                    // The newest 25 of each tab.
                    let mut n = 0;
                    sniffed_streams.retain(|s| s.tab_id != tab_id || { n += 1; n <= 25 });

                    if let Some(tab) = tabs.iter().find(|t| t.id == tab_id) {
                        let payload = serde_json::json!({
                            "url": stream_url,
                            "ext": ext,
                            "name": display_name,
                            "size_label": size_label,
                        });
                        if let Ok(js_arg) = serde_json::to_string(&payload) {
                            let _ = tab.webview.evaluate_script(&page_call("OnNativeStream", &js_arg));
                        }
                    }

                    push_chrome_state(
                        &window,
                        &chrome_wv,
                        &tabs,
                        active_tab_idx,
                        split_tab_idx,
                        &site_policies,
                        &global_settings,
                        blocked_count,
                        &sniffed_streams,
                        &bookmarks,
                        &history,
                        &duplicate_alert,
                        !closed_tabs.is_empty(),
                        find_current,
                        find_total,
                        site_data_cleared,
                        is_fullscreen,
                        &engine,
                    );
                }
            }

            Event::UserEvent(AppEvent::StreamSizeResolved(tab_id, probe)) => {
                if let Some(item) = sniffed_streams.iter_mut().find(|s| s.tab_id == tab_id && s.url == probe.url) {
                    item.size_label = probe.size_label.clone();
                    if let Some(ref rname) = probe.resolved_name {
                        item.name = rname.clone();
                    }
                }
                if let Some(tab) = tabs.iter().find(|t| t.id == tab_id) {
                    if let Ok(json) = serde_json::to_string(&probe) {
                        let _ = tab.webview.evaluate_script(&page_call("OnStreamProbed", &json));
                    }
                }
            }

            Event::UserEvent(AppEvent::NativeDownloadStarted {
                id,
                tab_id,
                url,
                file_name,
                saved_path,
                total_bytes,
            }) => {
                engine.register_native_download(id, url, file_name, saved_path, total_bytes, is_private_view(&tabs, tab_id));
                drawer_open = true;
                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                let _ = chrome_wv.evaluate_script("if (window.openDrawer) window.openDrawer('downloads');");
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::NativeDownloadProgress {
                id,
                received,
                total,
                speed_bps,
            }) => {
                engine.update_native_download_progress(id, received, total, speed_bps);
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::NativeDownloadFinished {
                id,
                ok,
                final_path,
                err_msg,
            }) => {
                // The checksum reads the whole file: on this thread a film would freeze every window.
                let (eng, px) = (engine.clone(), proxy.clone());
                rt_handle.spawn_blocking(move || {
                    eng.finish_native_download(id, ok, final_path, err_msg);
                    let _ = px.send_event(AppEvent::RefreshChrome);
                });
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::NativeDownloadPaused { id, reason }) => {
                engine.set_native_status(id, "PAUSED", reason);
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }

            Event::UserEvent(AppEvent::ImportDone(result)) => {
                match result {
                    Ok((browser, b, h)) => {
                        let nb = importer::merge_bookmarks(&mut bookmarks, b);
                        let nh = importer::merge_history(&mut history, h, state::HISTORY_CAP);
                        if nb > 0 {
                            BrowserStorage::save_bookmarks(&bookmarks);
                        }
                        if nh > 0 {
                            save_history_ordered(None, history.clone());
                        }
                        importer::set_status(format!(
                            "Imported {nb} bookmark{} and {nh} history entr{} from {browser}.",
                            if nb == 1 { "" } else { "s" },
                            if nh == 1 { "y" } else { "ies" }
                        ));
                    }
                    Err(e) => importer::set_status(e),
                }
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }

            Event::UserEvent(AppEvent::RaiseTab(tab_id)) => {
                if TAB_RAISE_PENDING.with(|c| c.get()) == Some(tab_id) {
                    TAB_RAISE_PENDING.with(|c| c.set(None));
                    TAB_RAISE_DONE.with(|c| c.set(Some(tab_id)));
                    if tabs.get(active_tab_idx).map(|t| t.id) == Some(tab_id) {
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    }
                }
            }

            Event::UserEvent(AppEvent::StartPicker(tab_id)) => {
                if let Some(tab) = tabs.iter().find(|t| t.id == tab_id && t.url.starts_with("http")) {
                    pending_picks.insert(tab_id);
                    let _ = tab.webview.evaluate_script(&page_call("Picker", "true"));
                }
            }

            Event::UserEvent(AppEvent::SearchSelection(source_tab, query)) => {
                // Opens next to the source like a link; a private tab's search stays private.
                let url = sanitizer::search_url(&query, &global_settings);
                let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(source_tab, url));
            }

            Event::UserEvent(AppEvent::PwAuthorized(action, id, ok, unavailable)) => {
                let vault = passwords::global();
                if !ok {
                    vault.set_status("Not verified.");
                } else {
                    vault.unlock_for(120);
                    if let Some(c) = vault.with(|v| (v.get(id).cloned(), false)) {
                        if action == "reveal" {
                            let _ = chrome_wv.evaluate_script(&format!("window.__pwReveal && window.__pwReveal({}, {});", id, serde_json::Value::String(c.password)));
                            vault.set_status(if unavailable { "Tip: set up Windows Hello (Settings > Accounts > Sign-in options) so passwords need your PIN or face to show." } else { "" });
                        } else if passwords::set_clipboard(&c.password) {
                            vault.set_status(if unavailable { "Password copied. Tip: set up Windows Hello to protect this." } else { "Password copied." });
                        }
                    }
                }
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }

            Event::UserEvent(AppEvent::PageShortcut(view, id)) => {
                if little.as_ref().map(|l| l.id) == Some(view) {
                    match id {
                        "close-tab" => little = None,
                        "focus-url" => {
                            if let Some(l) = little.as_ref() {
                                let _ = l.bar.focus();
                                let _ = l.bar.evaluate_script("window.__focus()");
                            }
                        }
                        // About a page or the tabs: not about those of the main window.
                        "find" | "reader" | "bookmark" | "save-page" | "next-tab" | "prev-tab" | "sleep-tabs" | "bookmarks-bar" => return,
                        // Opens something in the main window: the user should see it.
                        _ => {
                            window.set_minimized(false);
                            window.set_focus();
                            let _ = chrome_wv.focus();
                            let _ = chrome_wv.evaluate_script(&format!("window.__shunnoShortcut && window.__shunnoShortcut('{id}')"));
                        }
                    }
                    if little.is_none() {
                        sweep_permissions(&tabs, &[]);
                    }
                    return;
                }
                if PAGE_FS.with(|c| c.get().tab) == Some(view) {
                    leave_page_fullscreen!(); // the toolbar is about to be needed
                }
                if id == "close-tab" && peek_id() == Some(view) {
                    let _ = proxy.send_event(AppEvent::CloseSelf(view));
                    return;
                }
                // Run it through the toolbar's one shortcut handler; shortcuts that type into the
                // toolbar (address bar, palette, find) need it to have keyboard focus.
                if matches!(id, "focus-url" | "palette" | "settings" | "find" | "new-tab" | "bookmark" | "history" | "bookmarks" | "tab-search") {
                    let _ = chrome_wv.focus();
                }
                let _ = chrome_wv.evaluate_script(&format!("window.__shunnoShortcut && window.__shunnoShortcut('{id}')"));
            }

            Event::UserEvent(AppEvent::TakeoverCandidate { native_id, tab_id, url, file_name, total }) => {
                // IDM-style takeover: only normal tabs, only files worth accelerating.
                const MIN_TAKEOVER_BYTES: u64 = 2 * 1024 * 1024;
                if !global_settings.download_takeover || total.map(|t| t < MIN_TAKEOVER_BYTES).unwrap_or(false) {
                    return;
                }
                let Some(tab) = tabs.iter().find(|t| t.id == tab_id && !t.incognito) else { return };
                let Some(tab_view) = tab.webview.get() else { return };
                let referer = tab.webview.url().ok().filter(|u| u.starts_with("http"));
                let px = proxy.clone();
                let url_c = url.clone();
                collect_cookie_header(
                    tab_view,
                    &url,
                    Box::new(move |cookie| {
                        let _ = px.send_event(AppEvent::TakeoverCookies { native_id, url: url_c, referer, cookie, file_name, total });
                    }),
                );
                return;
            }

            Event::UserEvent(AppEvent::TakeoverCookies { native_id, url, referer, cookie, file_name, total }) => {
                let eng = engine.clone();
                let px = proxy.clone();
                rt_handle.spawn(async move {
                    let ok = eng.probe_takeover(&url, referer.clone(), cookie.clone(), total).await.is_some();
                    let _ = px.send_event(AppEvent::TakeoverDecision { native_id, url, referer, cookie, file_name, ok });
                });
                return;
            }

            Event::UserEvent(AppEvent::TakeoverDecision { native_id, url, referer, cookie, file_name, ok }) => {
                if !ok {
                    return; // WebView2 keeps the download.
                }
                // Still running in WebView2? (A fast download may already be finished: keep it.)
                let Some(op) = NATIVE_OPS.with(|ops| ops.borrow_mut().remove(&native_id)) else { return };
                #[cfg(windows)]
                unsafe {
                    let _ = op.Cancel();
                }
                #[cfg(not(windows))]
                let _ = op;
                engine.delete(native_id);
                // "UNIQUE": no duplicate prompt and no forced rename; a taken name becomes "name (1).ext" at the end.
                let _ = engine.enqueue_named(&rt_handle, url, global_settings.default_threads, referer, cookie, "UNIQUE", None, Some(file_name), false);
            }

            Event::UserEvent(AppEvent::ExternalOpen(raw)) => {
                // Any program on the desktop can send this message: accept only what a command line
                // may carry (http(s), file:///, a local page path), never javascript: or shunno:.
                let url = if raw.is_empty() || raw == little::LITTLE_PAYLOAD {
                    raw
                } else {
                    match little::url_from_arg(&raw) {
                        Some(u) => u,
                        None => return,
                    }
                };
                if url == little::LITTLE_PAYLOAD {
                    let _ = proxy.send_event(AppEvent::LittleOpen(None));
                } else if url.is_empty() {
                    window.set_minimized(false);
                    window.set_focus();
                } else if global_settings.little_for_links {
                    let _ = proxy.send_event(AppEvent::LittleOpen(Some(url)));
                } else {
                    window.set_minimized(false);
                    window.set_focus();
                    let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(0, url));
                }
                return;
            }

            Event::UserEvent(AppEvent::LittleOpen(url)) => {
                if let Some(l) = little.as_ref() {
                    if let Some(u) = url.as_deref() {
                        user_goes(l.id);
                        open_page(&l.content, l.id, u);
                        show_in_little_bar(&l.bar, u);
                    } else {
                        let _ = l.bar.focus();
                        let _ = l.bar.evaluate_script("window.__focus()");
                    }
                    l.window.set_minimized(false);
                    l.window.set_focus();
                    return;
                }
                let lw = match WindowBuilder::new()
                    .with_title("Little Shunno")
                    .with_window_icon(load_embedded_window_icon())
                    .with_inner_size(LogicalSize::new(980.0, 700.0))
                    .with_min_inner_size(LogicalSize::new(480.0, 320.0))
                    .build(elwt)
                {
                    Ok(w) => w,
                    Err(_) => return,
                };
                let lproxy = proxy.clone();
                #[allow(unused_mut)]
                let mut bar_builder = WebViewBuilder::new_as_child(&lw);
                #[cfg(windows)]
                {
                    use wry::WebViewBuilderExtWindows;
                    bar_builder = bar_builder
                        .with_additional_browser_args(state::browser_args(FORCE_DARK_AT_START.load(Ordering::Relaxed)))
                        .with_theme(page_theme(global_settings.full_dark_mode));
                }
                let bar_builder = lock_own_page(bar_builder);
                let bar = match bar_builder
                    .with_web_context(&mut web_context)
                    .with_bounds(Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(980.0, LITTLE_BAR_H).into() })
                    .with_html(little::BAR_HTML)
                    .with_ipc_handler(move |req| {
                        let _ = lproxy.send_event(AppEvent::LittleIpc(req.body().clone()));
                    })
                    .build()
                {
                    Ok(b) => b,
                    Err(_) => return,
                };
                let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                let start = url.clone().unwrap_or_else(|| "about:blank".to_string());
                let pol = site_policies.get(&extract_host(&start)).cloned().unwrap_or_default();
                watch_engine(&bar, "Little Shunno's bar", || None, proxy.clone());
                let Ok(content) = create_tab_webview(&lw, &mut web_context, tid, &start, &pol, &global_settings, &ipc_token, proxy.clone(), false) else { return };
                let _ = bar.evaluate_script(&format!("window.__setDark({})", global_settings.full_dark_mode));
                show_in_little_bar(&bar, &start);
                let l = Little { window: lw, bar, content, id: tid, full: Default::default() };
                layout_little(&l);
                if url.is_none() {
                    let _ = l.bar.focus();
                    let _ = l.bar.evaluate_script("window.__focus()");
                }
                l.window.set_focus();
                little = Some(l);
                return;
            }

            Event::UserEvent(AppEvent::LittleIpc(msg)) => {
                if msg == "OPEN" {
                    // Move the live page into the main window as a tab: no reload, so scroll position,
                    // half-filled forms, playing media and sign-ins carry over. Then close Little Shunno.
                    let Some(Little { window: lw, bar, content, id, .. }) = little.take() else { return };
                    let u = content.url().unwrap_or_default();
                    if u.starts_with("http") {
                        #[cfg(windows)]
                        unsafe {
                            use tao::platform::windows::WindowExtWindows;
                            use windows::Win32::UI::WindowsAndMessaging::SetParent;
                            use wry::WebViewExtWindows;
                            let mut host = windows::Win32::Foundation::HWND::default();
                            if content.controller().ParentWindow(&mut host).is_ok() {
                                let _ = SetParent(host, windows::Win32::Foundation::HWND(window.hwnd() as isize));
                            }
                        }
                        tabs.push(BrowserTab {
                            id,
                            title: extract_host(&u),
                            url: u,
                            incognito: false,
                            pinned: false,
                            playing_audio: false,
                            muted: false,
                            reader_active: false,
                            sleeping: false,
                            last_active_secs: now_epoch_secs(),
                            zoom: 1.0,
                            low_memory: false,
                            past: Vec::new(),
                            webview: TabView(Some(content)),
                        });
                        active_tab_idx = tabs.len() - 1;
                        drop(bar);
                        drop(lw);
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    } else {
                        drop(content);
                        drop(bar);
                        drop(lw);
                        let _ = proxy.send_event(AppEvent::ChromeIpc("NEW_TAB".into()));
                    }
                    window.set_minimized(false);
                    window.set_focus();
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                    return;
                }
                let Some(l) = little.as_ref() else { return };
                if let Some(text) = msg.strip_prefix("NAV:") {
                    if !text.trim().is_empty() {
                        let target = sanitize_url(text, &global_settings);
                        user_goes(l.id);
                        open_page(&l.content, l.id, &target);
                        let _ = l.content.focus();
                    }
                } else if msg == "BACK" {
                    go(&l.content, Go::Back);
                } else if let Some(arg) = msg.strip_prefix("PERM:") {
                    if let Some((id, d)) = arg.split_once('|') {
                        if let Ok(id) = id.parse::<u64>() {
                            if let Some((opener, url)) = answer_permission(id, if d == "allow" { permissions::Decision::Allow } else { permissions::Decision::Block }, true) {
                                let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(opener, url));
                            }
                        }
                    }
                    if let Some(l) = little.as_ref() {
                        little_sync_permission(l);
                    }
                } else if msg == "CLOSE" {
                    little = None;
                    sweep_permissions(&tabs, &[]);
                }
                return;
            }

            Event::UserEvent(AppEvent::ExtensionsListed(list)) => {
                let reg = extensions::load_registry();
                EXTENSIONS.with(|e| *e.borrow_mut() = extensions::entries(&list, &reg));
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }

            Event::UserEvent(AppEvent::ExtStoreReady(res)) => {
                match res {
                    Ok((dir, meta)) => ext_install(&chrome_wv, proxy.clone(), dir, meta),
                    Err(e) => {
                        let _ = proxy.send_event(AppEvent::ExtensionNotice(e));
                    }
                }
            }

            Event::UserEvent(AppEvent::ExtensionChecked(id, when, next)) => {
                let mut reg = extensions::load_registry();
                match (reg.get_mut(&id), next) {
                    (Some(m), next) => {
                        m.checked = when;
                        if let Some(old) = next.and_then(|n| m.next.replace(n)) {
                            extensions::delete_copy(&old.path);
                        }
                    }
                    // Removed in the meantime.
                    (None, Some(n)) => extensions::delete_copy(&n.path),
                    (None, None) => {}
                }
                extensions::save_registry(&reg);
                ext_refresh(&chrome_wv, proxy.clone());
                return;
            }

            Event::UserEvent(AppEvent::ExtensionNotice(text)) => {
                EXT_NOTICE.with(|n| *n.borrow_mut() = Some(text));
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }

            Event::UserEvent(AppEvent::RestoreWindow(list)) => {
                RESTORES_PENDING.with(|r| r.set(r.get().saturating_sub(1)));
                if open_window!(None) {
                    let front = state::front_tab(&list);
                    for t in list {
                        let zoom = site_policies.get(&extract_host(&t.url)).map(|p| p.zoom).unwrap_or(1.0);
                        let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                        set_tab_group(tid, t.group);
                        tabs.push(restored_tab(tid, t, zoom));
                    }
                    if tabs.is_empty() {
                        let _ = proxy.send_event(AppEvent::ChromeIpc("NEW_TAB".into()));
                    }
                    active_tab_idx = front;
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                }
            }

            Event::UserEvent(AppEvent::SystemThemeChanged) => {
                if global_settings.theme_mode == "system" {
                    let dark = system_prefers_dark();
                    if dark != global_settings.full_dark_mode {
                        global_settings.full_dark_mode = dark;
                        apply_theme(&window, &tabs, dark);
                        for p in &parked {
                            apply_theme(&p.window, &p.tabs, dark);
                        }
                        let _ = proxy.send_event(AppEvent::RefreshChrome);
                    }
                }
            }

            Event::UserEvent(AppEvent::AdBlocked) => {
                blocked_count += 1;
            }

            Event::UserEvent(AppEvent::NavigateTab(tab_id, target)) => {
                // Peek and Little Shunno use the same HTTPS-Only handler as tabs.
                with_view(&tabs, little.as_ref().filter(|l| l.id == tab_id).map(|l| &l.content), tab_id, |wv| open_page(wv, tab_id, &target));
            }

            Event::UserEvent(AppEvent::LeaveWarning(tab_id, target)) => {
                with_view(&tabs, little.as_ref().filter(|l| l.id == tab_id).map(|l| &l.content), tab_id, |wv| {
                    if place(tab_id, |p| p.is_warning()) {
                        replace_page(wv, tab_id, &target);
                    } else {
                        open_page(wv, tab_id, &target);
                    }
                });
            }

            Event::UserEvent(AppEvent::NavigationDone(tab_id, success, cancelled)) => {
                if let Some(tab) = tabs.iter().find(|t| t.id == tab_id) {
                    remove_wake_script(tab);
                }
                // A site that answers over HTTPS, if only "not found", has a secure connection.
                let failed = !success && place(tab_id, |p| p.failed);
                if let Some(insecure) = https_guard::global().on_navigation_done(tab_id, !failed, cancelled) {
                    let _ = proxy.send_event(AppEvent::HttpsInterstitial(tab_id, insecure, true));
                }
            }

            // `over`: the engine's error page is on screen. The warning is drawn into that, so that it
            // is not one more page in the tab's history.
            Event::UserEvent(AppEvent::HttpsInterstitial(tab_id, insecure, over)) => {
                if let Some(allow) = https_guard::global().issue_allow_link(&insecure) {
                    let html = https_guard::interstitial_html(&insecure, &allow);
                    with_view(&tabs, little.as_ref().filter(|l| l.id == tab_id).map(|l| &l.content), tab_id, |wv| {
                        if over {
                            place(tab_id, |p| p.covers(&insecure));
                            let _ = wv.evaluate_script(&https_guard::draw_over(&html));
                            let _ = proxy.send_event(AppEvent::TabUrlChanged(tab_id, insecure.clone()));
                        } else {
                            place(tab_id, |p| p.warn(&insecure));
                            show_html_in_tab(wv, &html);
                        }
                    });
                }
            }

            Event::UserEvent(AppEvent::DownloadIntercepted(src_tab, dl_url)) => {
                // The page that was right-clicked (split view, Little Shunno, Peek), not whichever tab is active.
                let threads = global_settings.default_threads;
                if let Some(l) = little.as_ref().filter(|l| l.id == src_tab) {
                    start_download(Some(&l.content), dl_url, threads, l.content.url().ok(), false, "CHECK", None, true, proxy.clone());
                } else if let Some(t) = tabs.iter().find(|t| t.id == src_tab) {
                    start_download(t.webview.get(), dl_url, threads, Some(t.url.clone()), t.incognito, "CHECK", None, true, proxy.clone());
                } else {
                    PEEK.with(|p| {
                        if let Some(k) = p.borrow().as_ref().filter(|k| k.id == src_tab) {
                            start_download(Some(&k.webview), dl_url, threads, k.webview.url().ok(), k.incognito, "CHECK", None, true, proxy.clone());
                        }
                    });
                }
                return;
            }

            Event::UserEvent(AppEvent::DownloadWithCookies {
                url,
                threads,
                referer,
                cookie,
                private,
                dup_mode,
                delay_secs,
                open_drawer,
            }) => {
                match engine.enqueue(&rt_handle, url, threads, referer, cookie, dup_mode, delay_secs, private) {
                    EnqueueOutcome::Started => { duplicate_alert = None; }
                    EnqueueOutcome::DuplicateDetected(existing) => { duplicate_alert = Some(existing); }
                }
                if open_drawer {
                    drawer_open = true;
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    let _ = chrome_wv.evaluate_script("if (window.openDrawer) window.openDrawer('downloads');");
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::EngineGone) => {
                let open: Vec<SavedTab> = session_tabs!();
                BrowserStorage::save_session(&open);
                save_groups();
                engine.save_queue();
                let again = started_at.elapsed() < Duration::from_secs(60);
                if again && restart.again {
                    // The third time without a page to blame: say so instead of going round.
                    engine_message("The web engine Shunno runs on (Microsoft Edge WebView2) keeps stopping. Your tabs are saved.\n\nRestart Windows and try again. If it goes on, repair \"Microsoft Edge WebView2 Runtime\" in Windows Settings, Apps.");
                } else if let Ok(exe) = std::env::current_exe() {
                    let next = [format!("--profile={}", state::profile_id()), format!("--after={}", std::process::id()), if again { "--crashed-again" } else { "--crashed" }.into()];
                    if let Err(e) = Command::new(exe).args(next).spawn() {
                        crashlog::write("start", &format!("Shunno could not start itself again: {e}"));
                    }
                }
                *control_flow = ControlFlow::Exit;
                return;
            }

            Event::UserEvent(AppEvent::ToolbarGone(_)) => {
                drawer_open = false;
                engine_menu_open = false;
                palette_open = false;
                SHEET_OPEN.with(|c| c.set(false));
                show_html_in_tab(&chrome_wv, ui_chrome::chrome_html()); // it asks for its state itself (REFRESH_UI)
                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                return;
            }

            Event::UserEvent(AppEvent::ScriptletsLate(tab_id, seq)) => {
                let late = SCRIPTLETS.with(|m| {
                    let mut m = m.borrow_mut();
                    m.get_mut(&tab_id).and_then(|have| have.iter_mut().find(|s| s.seq == seq)).map(|s| std::mem::take(&mut s.waiting))
                });
                late.into_iter().flatten().for_each(|go| go());
                return;
            }

            Event::UserEvent(AppEvent::SaveHistory) => {
                save_history_if_due(Some(&rt_handle), &history);
                return;
            }

            Event::UserEvent(AppEvent::AfterCrash) => {
                let _ = chrome_wv.evaluate_script(
                    "window.askNotice && window.askNotice('Shunno started again', 'The web engine (Microsoft Edge WebView2) stopped by itself. Your tabs are back; text typed into a page may be lost.')",
                );
                return;
            }

            #[cfg(not(windows))]
            Event::UserEvent(AppEvent::NewWindow(..)) => {}
            #[cfg(windows)]
            Event::UserEvent(AppEvent::NewWindow(id, opener_id)) => {
                // Dropping `w` lets the page's script go on: with no window, unless one was given to it.
                let Some(w) = NEW_WINDOWS.with(|q| {
                    let mut q = q.borrow_mut();
                    q.iter().position(|w| w.id == id).map(|i| q.remove(i))
                }) else { return };
                let from_little = little.as_ref().filter(|l| l.id == opener_id).map(|l| l.content.url().unwrap_or_default());
                // Its tab closed meanwhile: whether that one was private is no longer known.
                if from_little.is_none() && peek_id() != Some(opener_id) && !tabs.iter().any(|t| t.id == opener_id) {
                    return;
                }
                let private = is_private_view(&tabs, opener_id);
                let behind = w.behind || OPEN_BEHIND.with(|b| b.take()).is_some_and(|(t, at)| t == opener_id && at.elapsed() < Duration::from_secs(1));
                let origin = match from_little {
                    Some(u) => passwords::origin_of(&u),
                    None => tab_origin(&tabs, opener_id).map(|(o, _)| o),
                }
                .unwrap_or_default();
                let saved = permissions::global().lock().ok().and_then(|s| s.get(&origin, "popups"));
                match permissions::popup_rule(&w.url, w.clicked, global_settings.block_popups, permissions::resolve(saved, "popups", private)) {
                    permissions::Popup::Open => {
                        let clean = sanitize_url(&w.url, &global_settings);
                        let stripped = w.url.starts_with("http") && url::Url::parse(&w.url).is_ok_and(|u| u.as_str() != clean);
                        if stripped {
                            // A link with tracking parameters: opened without them, as an ordinary tab.
                            drop(w);
                            open_tab!(clean, private, opener_id, behind);
                        } else {
                            // The page gets this tab as its window: they can talk (sign in, payment,
                            // bank confirmation), and it can close itself.
                            let url = if w.url.is_empty() { "about:blank".to_string() } else { w.url.clone() };
                            ADOPT_WINDOW.with(|a| *a.borrow_mut() = Some(w));
                            open_tab!(url, private, opener_id, behind);
                            ADOPT_WINDOW.with(|a| a.borrow_mut().take()); // the tab could not be made
                        }
                    }
                    permissions::Popup::HandOver => {
                        let url = w.url.clone();
                        drop(w);
                        if let Some(wv) = tabs.iter().find(|t| t.id == opener_id).and_then(|t| t.webview.get()) {
                            let _ = wv.load_url(&url);
                        }
                        return;
                    }
                    permissions::Popup::Refuse => blocked_count += 1,
                    permissions::Popup::Ask => {
                        blocked_count += 1;
                        PERM_PENDING.with(|q| {
                            let mut q = q.borrow_mut();
                            // One question per tab, whatever number of windows it wants.
                            if !origin.is_empty() && !q.iter().any(|p| p.tab_id == opener_id && p.kind == "popups") {
                                q.push(PendingPermission { id, tab_id: opener_id, origin, kind: "popups", private, asked: Asked::Popup(w.url.clone()) });
                            }
                        });
                        if let Some(l) = little.as_ref() {
                            little_sync_permission(l);
                        }
                    }
                }
                let _ = proxy.send_event(AppEvent::RefreshChrome);
            }

            Event::UserEvent(AppEvent::CloseSelf(tab_id)) => {
                if peek_id() == Some(tab_id) {
                    close_peek();
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if let Some(idx) = tabs.iter().position(|t| t.id == tab_id) {
                    // Sent to this window by its key: the toolbar's own commands go to the focused one.
                    let tell = |cmd: String| {
                        let _ = proxy.send_event(AppEvent::ChromeIpcW(current_key, cmd));
                    };
                    if tabs.len() == 1 {
                        tell("NAV:shunno://newtab".into()); // a page does not close the browser
                    } else {
                        tell(format!("CLOSE_TAB:{idx}"));
                        let opener = OPENERS.with(|o| o.borrow().get(&tab_id).copied());
                        if let Some(back) = opener.filter(|_| idx == active_tab_idx).and_then(|o| tabs.iter().position(|t| t.id == o)) {
                            tell(format!("SWITCH_TAB:{}", if back > idx { back - 1 } else { back }));
                        }
                    }
                }
                let _ = proxy.send_event(AppEvent::RefreshChrome);
                return;
            }

            // Opened by the user or by Shunno itself (menus, other programs), never by a page.
            Event::UserEvent(AppEvent::NewWindowBlockedOrOpened(opener_id, popup_url)) => {
                // From a private tab or Peek it stays private; from one that has closed meanwhile it is
                // not known, so nothing opens. 0: from outside or from the browser itself.
                if opener_id != 0 && little.as_ref().map(|l| l.id) != Some(opener_id) && peek_id() != Some(opener_id) && !tabs.iter().any(|t| t.id == opener_id) {
                    return;
                }
                let opener_private = is_private_view(&tabs, opener_id);
                if popup_url.starts_with("http") || (opener_id == 0 && popup_url.starts_with("file:///")) {
                    // file:/// only from outside (Explorer, the command line), never from a page.
                    open_tab!(sanitize_url(&popup_url, &global_settings), opener_private, opener_id, false);
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::ContentIpc(tab_id, from, msg)) => {
                // `from`: the page that sent it; the tab may show another one by now.
                let msg = msg.as_str();

                // The mouse button went down on a link to another site.
                #[cfg(windows)]
                if let Some(site) = msg.strip_prefix("PREPARE:") {
                    use wry::WebViewExtWindows;
                    let core = tabs.iter().find(|t| t.id == tab_id).and_then(|t| t.webview.get()).and_then(|w| unsafe { w.controller().CoreWebView2() }.ok());
                    let few = SCRIPTLETS.with(|m| m.borrow().get(&tab_id).is_none_or(|v| v.len() < 12));
                    if let (Some(core), true) = (core, few) {
                        with_scriptlets(&core, tab_id, site, || {});
                    }
                    return;
                }

                if let Some(target) = msg.strip_prefix("PEEK:") {
                    let target = target.trim();
                    let from_peek = peek_id() == Some(tab_id);
                    if global_settings.peek_links && (target.starts_with("https://") || target.starts_with("http://")) {
                        let clean = sanitize_url(target, &global_settings);
                        if from_peek || peek_open() {
                            // Shift+click inside a Peek just navigates the Peek.
                            PEEK.with(|p| {
                                if let Some(k) = p.borrow().as_ref() {
                                    open_page(&k.webview, k.id, &clean);
                                }
                            });
                        } else if let Some(src) = tabs.iter().find(|t| t.id == tab_id) {
                            let incognito = src.incognito;
                            let pol = site_policies.get(&extract_host(&clean)).cloned().unwrap_or_default();
                            let pid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                            if let Ok(wv) = create_tab_webview(&window, &mut web_context, pid, &clean, &pol, &global_settings, &ipc_token, proxy.clone(), incognito) {
                                drawer_open = false;
                                engine_menu_open = false;
                                palette_open = false;
                                PEEK.with(|p| *p.borrow_mut() = Some(Peek { id: pid, webview: wv, incognito }));
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                            }
                        }
                    }
                } else if let Some(json) = msg.strip_prefix("PW_OFFER:") {
                    // Never offer in private tabs or when the manager is off.
                    if let (true, Some((_, false)), Some(origin)) = (global_settings.save_passwords, tab_origin(&tabs, tab_id), passwords::origin_of(&from)) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
                            let user = v.get("u").and_then(|x| x.as_str()).unwrap_or("").chars().take(256).collect::<String>();
                            let pass = v.get("p").and_then(|x| x.as_str()).unwrap_or("").to_string();
                            if pass.len() <= 1024 {
                                if let Some(kind) = passwords::global().with(|vd| (vd.offer_kind(&origin, &user, &pass), false)) {
                                    if let Ok(mut o) = passwords::global().offer.lock() {
                                        *o = Some(passwords::Offer { origin, username: user, password: pass, kind });
                                    }
                                }
                            }
                        }
                    }
                } else if msg == "PW_QUERY" {
                    if !global_settings.save_passwords {
                        return;
                    }
                    let Some((origin, _)) = tab_origin(&tabs, tab_id) else { return };
                    let list = passwords::global().with(|v| (v.accounts_for(&origin), false));
                    if list.is_empty() {
                        return;
                    }
                    let arr: Vec<serde_json::Value> = list.into_iter().map(|(id, u)| serde_json::json!({ "id": id, "u": u })).collect();
                    eval_in_tab(&tabs, tab_id, &page_call_on(&origin, "PwAccounts", &serde_json::Value::Array(arr).to_string()));
                    return;
                } else if let Some(id) = msg.strip_prefix("PW_FILL:") {
                    // Re-check the site at fill time: the page may have navigated since the menu opened.
                    let (Ok(id), Some((origin, _))) = (id.parse::<u64>(), tab_origin(&tabs, tab_id)) else { return };
                    let cred = passwords::global().with(|v| (v.get(id).cloned(), false));
                    if let Some(c) = cred.filter(|c| passwords::same_site(&c.origin, &origin)) {
                        let who = format!("{},{}", serde_json::Value::String(c.username), serde_json::Value::String(c.password));
                        eval_in_tab(&tabs, tab_id, &page_call_on(&origin, "PwFill", &who));
                    }
                    return;
                } else if msg == "KEY_ESC" {
                    if peek_id() == Some(tab_id) && close_peek() {
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    } else {
                        return;
                    }
                } else if let Some(fc) = msg.strip_prefix("FIND_COUNT:") {
                    if let Some((cur_s, tot_s)) = fc.split_once('|') {
                        find_current = cur_s.parse().unwrap_or(0);
                        find_total = tot_s.parse().unwrap_or(0);
                    }
                } else if msg.starts_with("SITE_DATA_CLEARED:") {
                    site_data_cleared = true;
                } else if msg == "NEW_PAGE" {
                    // A new document: not in Reader, and the media found on the one before is gone.
                    sniffed_streams.retain(|s| s.tab_id != tab_id);
                    pending_picks.remove(&tab_id);
                    if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.reader_active = false;
                    }
                } else if let Some(flag) = msg.strip_prefix("READER_AVAILABLE:") {
                    let changed = READER_AVAILABLE.with(|r| {
                        let mut r = r.borrow_mut();
                        if flag == "1" { r.insert(tab_id) } else { r.remove(&tab_id) }
                    });
                    if !changed || tabs.get(active_tab_idx).map(|t| t.id) != Some(tab_id) {
                        return;
                    }
                } else if let Some(json) = msg.strip_prefix("READER_PREFS:") {
                    if let Some(p) = state::valid_reader_prefs(json).filter(|p| *p != global_settings.reader_prefs) {
                        global_settings.reader_prefs = p;
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                    return;
                } else if let Some(r_flag) = msg.strip_prefix("READER_STATE:") {
                    if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                        tab.reader_active = r_flag == "1";
                    }
                } else if let Some(probe_json) = msg.strip_prefix("PROBE_STREAM:") {
                    // Size of the file the pointer is on: only its address is taken from the page.
                    let target = serde_json::from_str::<serde_json::Value>(probe_json).ok().and_then(|v| v.get("url").and_then(|u| u.as_str()).map(str::to_string)).unwrap_or_default();
                    if target.starts_with("http") && page_may_target(&from, &target) {
                        let eng = engine.clone();
                        let px = proxy.clone();
                        rt_handle.spawn(async move {
                            let res = eng.probe_stream_metadata(target).await;
                            let _ = px.send_event(AppEvent::StreamSizeResolved(tab_id, res));
                        });
                    }
                    return;
                } else if let Some(float_json) = msg.strip_prefix("FLOAT_DL:") {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(float_json) {
                        let dl_url = val.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        // "page": the player streams via blob:/MSE, so let yt-dlp resolve the page's address.
                        // "page-audio" / "page-flac": the same, extracting audio only.
                        let route_prefix = match val.get("via").and_then(|v| v.as_str()).unwrap_or("") {
                            "page" => Some(downloader::YTDLP_PREFIX),
                            "page-audio" => Some(downloader::YTDLP_AUDIO_PREFIX),
                            "page-flac" => Some(downloader::YTDLP_FLAC_PREFIX),
                            _ => None,
                        };
                        if dl_url.starts_with("http") && page_may_target(&from, &dl_url) {
                            let routed = match route_prefix { Some(p) => format!("{p}{dl_url}"), None => dl_url };
                            // The user's own number of connections; a page does not choose it.
                            let threads = global_settings.default_threads;
                            if let Some(t) = tabs.iter().find(|t| t.id == tab_id) {
                                start_download(t.webview.get(), routed, threads, Some(from), t.incognito, "CHECK", None, true, proxy.clone());
                            }
                        }
                    }
                    return;
                } else if let Some(key_cmd) = msg.strip_prefix("KEY:") {
                    match key_cmd {
                        "zoom_in" => {
                            if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                                tab.zoom = (tab.zoom + 0.1).min(3.0);
                                if let Some(wv) = tab.webview.get() {
                                    apply_tab_zoom(wv, tab.zoom);
                                }
                            }
                        }
                        "zoom_out" => {
                            if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                                tab.zoom = (tab.zoom - 0.1).max(0.4);
                                if let Some(wv) = tab.webview.get() {
                                    apply_tab_zoom(wv, tab.zoom);
                                }
                            }
                        }
                        "zoom_reset" => {
                            if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                                tab.zoom = 1.0;
                                if let Some(wv) = tab.webview.get() {
                                    apply_tab_zoom(wv, tab.zoom);
                                }
                            }
                        }
                        _ => {}
                    }
                } else if let Some(html_payload) = msg.strip_prefix("OFFLINE_HTML:") {
                    // Only honoured right after the user pressed "Save page" for this tab.
                    if !pending_offline_saves.remove(&tab_id) {
                        return;
                    }
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(html_payload) {
                        let title = val.get("title").and_then(|v| v.as_str()).unwrap_or("snapshot");
                        let html = val.get("html").and_then(|v| v.as_str()).unwrap_or("");
                        let safe_name = downloader::sanitize_download_filename(&format!("{}.html", title.replace(' ', "_")));
                        // Never overwrite an existing file; mark it as from the Internet (it is the page's own HTML).
                        if let Ok(out) = downloader::reserve_unique_path(&BrowserStorage::downloads_root_dir(), &safe_name) {
                            if fs::write(&out, html).is_ok() {
                                downloader::mark_of_the_web(&out, &from, None);
                            } else {
                                let _ = fs::remove_file(&out);
                            }
                        }
                    }
                } else if let Some(grab_json) = msg.strip_prefix("GRAB_RESULTS:") {
                    // Only right after the user pressed Grab for this tab (a page could call the grab itself).
                    if !pending_grabs.remove(&tab_id) {
                        return;
                    }
                    if let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(grab_json) {
                        for it in items.into_iter().rev() {
                            let u = it.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let nm = it.get("name").and_then(|v| v.as_str()).unwrap_or("Media Stream").to_string();
                            if u.starts_with("http") && page_may_target(&from, &u) && !sniffed_streams.iter().any(|s| s.tab_id == tab_id && s.url == u) {
                                sniffed_streams.insert(
                                    0,
                                    SniffedStreamItem {
                                        url: u.clone(),
                                        name: nm,
                                        size_label: "Probing...".to_string(),
                                        tab_id,
                                    },
                                );
                                let eng = engine.clone();
                                let px = proxy.clone();
                                rt_handle.spawn(async move {
                                    let res = eng.probe_stream_metadata(u).await;
                                    let _ = px.send_event(AppEvent::StreamSizeResolved(tab_id, res));
                                });
                            }
                        }
                        let mut n = 0;
                        sniffed_streams.retain(|s| s.tab_id != tab_id || { n += 1; n <= 40 });
                    }
                    drawer_open = true;
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    let _ = chrome_wv.evaluate_script("toggleDrawer('streams');");
                } else if let Some(pick_json) = msg.strip_prefix("PICK_FILTER:") {
                    // Only after the user started the picker in this tab, and only for this tab's own site.
                    if !pending_picks.remove(&tab_id) {
                        return;
                    }
                    let host = extract_host(&from);
                    let sel = serde_json::from_str::<serde_json::Value>(pick_json)
                        .ok()
                        .and_then(|v| v.get("selector").and_then(|x| x.as_str()).map(str::to_string))
                        .unwrap_or_default();
                    match blocker::picker_rule(&host, &sel) {
                        Some(rule) => {
                            let added = blocker::global().add_user_rules(&rule);
                            blocker::global().set_notice(if added > 0 {
                                format!("Added to My Filters: {}", rule)
                            } else {
                                format!("Already in My Filters: {}", rule)
                            });
                            apply_filter_change(&rt_handle, &proxy);
                        }
                        None => blocker::global().set_notice("That element cannot be hidden with a rule.".to_string()),
                    }
                    return;
                } else if msg == "BEHIND" {
                    OPEN_BEHIND.with(|b| b.set(Some((tab_id, std::time::Instant::now()))));
                    return;
                } else if msg == "PICK_DONE" {
                    pending_picks.remove(&tab_id);
                    return;
                } else if let Some(cos_json) = msg.strip_prefix("COSMETIC:") {
                    // Element hiding for the top frame: page-specific rules plus generic rules for the
                    // classes/ids the page actually uses. Page input only narrows which list rules apply.
                    let host = extract_host(&from);
                    let adblock_on = site_policies.get(&host).map(|p| p.adblock).unwrap_or(true);
                    if adblock_on && from.starts_with("http") {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(cos_json) {
                            let take = |k: &str| -> Vec<String> {
                                val.get(k)
                                    .and_then(|v| v.as_array())
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(|x| x.as_str())
                                            .filter(|x| x.len() <= 120)
                                            .take(2000)
                                            .map(|x| x.to_string())
                                            .collect()
                                    })
                                    .unwrap_or_default()
                            };
                            let claimed = val.get("url").and_then(|v| v.as_str()).unwrap_or("");
                            let match_url = if extract_host(claimed) == host { claimed.to_string() } else { from.clone() };
                            let first = val.get("first").and_then(|v| v.as_bool()).unwrap_or(false);
                            let c = blocker::global().cosmetic(&match_url, &take("classes"), &take("ids"), first);
                            if !c.css.is_empty() || !c.generic || !c.actions.is_empty() {
                                let args = [serde_json::json!(c.css), serde_json::json!(c.generic), serde_json::json!(c.actions)].map(|a| a.to_string());
                                let js = page_call("ApplyCosmetic", &args.join(","));
                                match little.as_ref().filter(|l| l.id == tab_id) {
                                    Some(l) => drop(l.content.evaluate_script(&js)),
                                    None => eval_in_tab(&tabs, tab_id, &js),
                                }
                            }
                        }
                    }
                    return;
                } else if let Some(meta_json) = msg.strip_prefix("META:") {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(meta_json) {
                        // The page writes this message, so only its own title is taken from it. The
                        // address comes from WebView2 (the page could claim any).
                        let title: String = val.get("title").and_then(|v| v.as_str()).unwrap_or("").chars().take(500).collect();
                        // Downloads use WebView2's own user agent (read at start), not one a page reports.
                        if let Some(ua) = DESKTOP_UA.get() {
                            engine.set_user_agent(ua);
                        }
                        if let Some(tab) = tabs.iter_mut().find(|t| t.id == tab_id) {
                            if !title.is_empty() && tab.url != "shunno://newtab" && tab.webview.url().is_ok_and(|u| u == from) {
                                tab.title = title.clone();
                            }
                            if state::belongs_in_history(&from, tab.incognito, place(tab_id, |p| p.failed)) {
                                state::note_visit(&mut history, &from, &title, now_epoch_secs());
                                // Written in five seconds, with whatever else comes until then.
                                if !HISTORY_DUE.swap(true, Ordering::SeqCst) {
                                    let px = proxy.clone();
                                    rt_handle.spawn(async move {
                                        tokio::time::sleep(Duration::from_secs(5)).await;
                                        let _ = px.send_event(AppEvent::SaveHistory);
                                    });
                                }
                            }
                        }
                    }
                }
                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            Event::UserEvent(AppEvent::ChromeIpc(cmd)) => {
                // Peek is transient: anything that changes the tab or opens a popover dismisses it.
                if peek_open()
                    && ["SWITCH_TAB:", "NAV:", "NAV_NEW_TAB:", "NEW_TAB", "NEW_INCOGNITO", "NEXT_TAB", "PREV_TAB", "CLOSE_TAB:",
                        "CLOSE_ACTIVE_TAB", "DRAWER_OPEN:", "PALETTE:", "TOGGLE_SPLIT_VIEW", "TOGGLE_FULLSCREEN"]
                        .iter()
                        .any(|p| cmd.starts_with(p))
                {
                    close_peek();
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                }
                if cmd == "PEEK_CLOSE" {
                    if close_peek() {
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    }
                } else if cmd == "PEEK_OPEN" {
                    // Promote the live preview to a real tab (keeps scroll position, logins, form state).
                    if let Some(peek) = PEEK.with(|p| p.borrow_mut().take()) {
                        let url = peek.webview.url().unwrap_or_default();
                        tabs.push(BrowserTab {
                            id: peek.id,
                            title: extract_host(&url),
                            url,
                            incognito: peek.incognito,
                            pinned: false,
                            playing_audio: false,
                            muted: false,
                            reader_active: false,
                            sleeping: false,
                            last_active_secs: now_epoch_secs(),
                            zoom: 1.0,
                            low_memory: false,
                            past: Vec::new(),
                            webview: TabView(Some(peek.webview)),
                        });
                        active_tab_idx = tabs.len() - 1;
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    }
                } else if cmd == "WIN_DRAG" {
                    let _ = window.drag_window();
                } else if cmd == "WIN_MINIMIZE" {
                    window.set_minimized(true);
                } else if cmd == "WIN_MAXIMIZE" {
                    window.set_maximized(!window.is_maximized());
                } else if cmd == "WIN_CLOSE" {
                    if !parked.is_empty() {
                        close_current_window!();
                        return;
                    }
                    let to_save: Vec<SavedTab> = session_tabs!();
                    BrowserStorage::save_session(&to_save);
                    save_groups();
                    *control_flow = ControlFlow::Exit;
                    return;
                } else if cmd == "ZOOM_IN" || cmd == "ZOOM_OUT" || cmd == "ZOOM_RESET" {
                    if let Some(tab) = tabs.get_mut(active_tab_idx) {
                        if cmd == "ZOOM_IN" {
                            tab.zoom = (tab.zoom + 0.1).min(3.0);
                        } else if cmd == "ZOOM_OUT" {
                            tab.zoom = (tab.zoom - 0.1).max(0.4);
                        } else {
                            tab.zoom = 1.0;
                        }
                        if let Some(wv) = tab.webview.get() {
                            apply_tab_zoom(wv, tab.zoom);
                        }
                        let host = extract_host(&tab.url);
                        if !host.is_empty() && tab.url != "shunno://newtab" && !tab.incognito {
                            site_policies.entry(host).or_default().zoom = tab.zoom;
                            BrowserStorage::save_site_policies(&site_policies);
                        }
                    }
                } else if let Some(payload) = cmd.strip_prefix("SHORTCUT_SAVE:") {
                    // New Tab shortcuts are their own list, not bookmarks (Firefox, Brave).
                    // {"idx": -1 for a new one, "title", "url"}; typed addresses are completed.
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(payload) {
                        let idx = v.get("idx").and_then(|x| x.as_i64()).unwrap_or(-1);
                        let url = sanitize_url(v.get("url").and_then(|x| x.as_str()).unwrap_or(""), &global_settings);
                        let mut title: String = v.get("title").and_then(|x| x.as_str()).unwrap_or("").trim().chars().take(80).collect();
                        if title.is_empty() {
                            title = extract_host(&url).trim_start_matches("www.").to_string();
                        }
                        let list = &mut global_settings.quick_shortcuts;
                        let dup = list.iter().position(|s| s.url == url);
                        if url.starts_with("http") && url.len() <= 2048 {
                            let entry = state::QuickShortcut { title, url };
                            if idx >= 0 && (idx as usize) < list.len() && dup.map_or(true, |d| d == idx as usize) {
                                list[idx as usize] = entry;
                            } else if idx < 0 && dup.is_none() && list.len() < state::MAX_SHORTCUTS {
                                list.push(entry);
                            }
                            BrowserStorage::save_global_settings(&global_settings);
                        }
                    }
                } else if let Some(idx_str) = cmd.strip_prefix("DEL_SHORTCUT:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if idx < global_settings.quick_shortcuts.len() {
                            global_settings.quick_shortcuts.remove(idx);
                            BrowserStorage::save_global_settings(&global_settings);
                        }
                    }
                } else if cmd == "TOGGLE_FULLSCREEN" {
                    let _ = proxy.send_event(AppEvent::ToggleFullscreen(None));
                } else if cmd.starts_with("DRAWER_OPEN:") {
                    drawer_open = true;
                    panels.insert(current_key);
                    if cmd == "DRAWER_OPEN:extensions" {
                        ext_refresh(&chrome_wv, proxy.clone());
                    }
                    if cmd == "DRAWER_OPEN:settings" {
                        if let Ok(mut cs) = cached_scripts.lock() {
                            *cs = list_user_scripts(&global_settings.approved_script_hashes);
                        }
                    }
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if cmd == "DRAWER_CLOSE" {
                    drawer_open = false;
                    panels.remove(&current_key);
                    site_data_cleared = false;
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if cmd == "TRIGGER_PIP" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        let _ = tab.webview.evaluate_script(&page_call("TogglePiP", ""));
                    }
                } else if cmd == "BACK" {
                    if let Some(tab) = tabs.get_mut(active_tab_idx) {
                        // Before an unload the tab had pages this web view does not know. Opened with
                        // replace(), so the page being left does not become the one before it.
                        if tab.webview.get().is_some_and(can_go_back) || tab.past.is_empty() {
                            if let Some(wv) = tab.webview.get() {
                                go(wv, Go::Back);
                            }
                        } else if let Some(u) = tab.past.pop() {
                            let _ = tab.webview.evaluate_script(&format!("location.replace({})", serde_json::to_string(&u).unwrap_or_default()));
                        }
                    }
                } else if cmd == "FORWARD" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        if let Some(wv) = tab.webview.get() {
                            go(wv, Go::Forward);
                        }
                    }
                } else if cmd == "STOP" {
                    if let Some(wv) = tabs.get(active_tab_idx).and_then(|t| t.webview.get()) {
                        go(wv, Go::Stop);
                    }
                } else if cmd == "RELOAD" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        if let Some(wv) = tab.webview.get() {
                            go(wv, Go::Reload);
                        }
                    }
                } else if let Some(raw_nav) = cmd.strip_prefix("NAV:") {
                    site_data_cleared = false;
                    drawer_open = false;
                    engine_menu_open = false;
                    palette_open = false;
                    let clean = sanitize_url(raw_nav, &global_settings);
                    if let Some(tab) = tabs.get_mut(active_tab_idx) {
                        sniffed_streams.retain(|s| s.tab_id != tab.id);
                        tab.url = clean.clone();
                        user_goes(tab.id);
                        if clean == "shunno://newtab" {
                            tab.title = "New Tab".to_string();
                            place(tab.id, |p| p.sent());
                            let _ = tab.webview.load_url("about:blank");
                        } else {
                            let h = extract_host(&clean);
                            if !h.is_empty() {
                                tab.title = h;
                            }
                            tab.playing_audio = false;
                            if let Some(wv) = tab.webview.get() {
                                open_page(wv, tab.id, &clean);
                            }
                        }
                    }
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if let Some(raw) = cmd.strip_prefix("NAV_NEW_TAB:") {
                    // Bookmarks open in a new tab; an empty New Tab page is reused instead of left behind.
                    drawer_open = false;
                    engine_menu_open = false;
                    palette_open = false;
                    let reuse = tabs.get(active_tab_idx).map(|t| t.url == "shunno://newtab").unwrap_or(false);
                    if reuse {
                        let _ = proxy.send_event(AppEvent::ChromeIpc(format!("NAV:{raw}")));
                    } else {
                        // Opener id 0 belongs to no tab, so the new tab is never private.
                        let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(0, raw.to_string()));
                    }
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if cmd == "NEW_TAB" || cmd == "NEW_INCOGNITO" {
                    let is_incog = cmd == "NEW_INCOGNITO";
                    // Draw the start page before the toolbar grows over the old page.
                    let _ = chrome_wv.evaluate_script("window.__showHomeNow && window.__showHomeNow()");
                    let start = "shunno://newtab".to_string();
                    let pol = SitePolicy::default();
                    let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                    if let Ok(wv) = create_tab_webview(&window, &mut web_context, tid, &start, &pol, &global_settings, &ipc_token, proxy.clone(), is_incog) {
                        tabs.push(BrowserTab {
                            id: tid,
                            title: if is_incog { "Private Tab".to_string() } else { "New Tab".to_string() },
                            url: start,
                            incognito: is_incog,
                            pinned: false,
                            playing_audio: false,
                            muted: false,
                            reader_active: false,
                            sleeping: false,
                            last_active_secs: now_epoch_secs(),
                            zoom: 1.0,
                            low_memory: false,
                            past: Vec::new(),
                            webview: TabView(Some(wv)),
                        });
                        CAME_FROM.with(|c| c.borrow_mut().opened(tid, tabs.get(active_tab_idx).map(|t| t.id)));
                        active_tab_idx = tabs.len() - 1;
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        // The new (hidden) page must not keep keyboard focus: give it to the start page,
                        // so typing searches and the next Ctrl+T works.
                        let _ = chrome_wv.focus();
                        let _ = chrome_wv.evaluate_script("window.__focusHomeSearch && window.__focusHomeSearch()");
                    }
                } else if cmd == "NEXT_TAB" || cmd == "PREV_TAB" {
                    if !tabs.is_empty() {
                        let n = tabs.len();
                        let idx = if cmd == "NEXT_TAB" { (active_tab_idx + 1) % n } else { (active_tab_idx + n - 1) % n };
                        active_tab_idx = idx.min(tabs.len() - 1);
                        CAME_FROM.with(|c| c.borrow_mut().switched());
                        // As SWITCH_TAB: wake a sleeping tab, restart its idle clock, open its group.
                        if split_tab_idx == Some(active_tab_idx) {
                            split_tab_idx = None;
                        }
                        let t = &mut tabs[active_tab_idx];
                        if t.sleeping {
                            if let Some(wv) = t.webview.get() {
                                resume_tab_webview(wv);
                            }
                            t.sleeping = false;
                        }
                        t.last_active_secs = now_epoch_secs();
                        if let Some(g) = tab_group(t.id) {
                            if group_mut(g, |x| std::mem::replace(&mut x.collapsed, false)) == Some(true) {
                                save_groups();
                            }
                        }
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    }
                } else if cmd == "REFRESH_UI" {
                    // The toolbar page has just loaded and knows nothing: everything is sent below,
                    // also when it is the same as the last time.
                    LISTS_SENT.with(|m| m.borrow_mut().clear());
                    PUSH_ALL.with(|c| c.set(true));
                } else if let Some(payload) = cmd.strip_prefix("REORDER_TAB:") {
                    if let Some((from_s, to_s)) = payload.split_once('|') {
                        if let (Ok(from), Ok(to)) = (from_s.parse::<usize>(), to_s.parse::<usize>()) {
                            if from < tabs.len() && to < tabs.len() && from != to {
                                let moved = tabs.remove(from);
                                tabs.insert(to, moved);
                                if active_tab_idx == from {
                                    active_tab_idx = to;
                                } else if from < active_tab_idx && active_tab_idx <= to {
                                    active_tab_idx -= 1;
                                } else if to <= active_tab_idx && active_tab_idx < from {
                                    active_tab_idx += 1;
                                }
                                // Tab groups: dropped inside a group joins it; dropped away from its group leaves it.
                                if !tabs[to].pinned {
                                    let gs: Vec<Option<u32>> = tabs.iter().map(|t| tab_group(t.id)).collect();
                                    set_tab_group(tabs[to].id, state::group_after_drop(&gs, to));
                                    regroup_tabs(&mut tabs, &mut active_tab_idx, &mut split_tab_idx);
                                }
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                            }
                        }
                    }
                } else if let Some(idx_str) = cmd.strip_prefix("SWITCH_TAB:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if idx < tabs.len() {
                            active_tab_idx = idx;
                            CAME_FROM.with(|c| c.borrow_mut().switched());
                            // A tab in a collapsed group opens its group.
                            if let Some(g) = tab_group(tabs[idx].id) {
                                if group_mut(g, |x| std::mem::replace(&mut x.collapsed, false)) == Some(true) {
                                    save_groups();
                                }
                            }
                            drawer_open = false;
                            engine_menu_open = false;
                            palette_open = false;
                            if split_tab_idx == Some(idx) {
                                split_tab_idx = None;
                            }
                            if tabs[idx].sleeping {
                                if let Some(wv) = tabs[idx].webview.get() {
                                resume_tab_webview(wv);
                            }
                                tabs[idx].sleeping = false;
                            }
                            tabs[idx].last_active_secs = now_epoch_secs();
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if let Some(idx_str) = cmd.strip_prefix("TOGGLE_MUTE_TAB:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if let Some(tab) = tabs.get_mut(idx) {
                            tab.muted = !tab.muted;
                            if let Some(wv) = tab.webview.get() {
                                set_webview_muted(wv, tab.muted);
                            }
                        }
                    }
                } else if cmd == "CLOSE_ACTIVE_TAB" {
                    // One code path for closing (split view handled there).
                    let _ = proxy.send_event(AppEvent::ChromeIpc(format!("CLOSE_TAB:{active_tab_idx}")));
                    return;
                } else if let Some(idx_str) = cmd.strip_prefix("CLOSE_TAB:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if tabs.len() <= 1 && !parked.is_empty() {
                            // Last tab of one of several windows: close just that window.
                            close_current_window!();
                            return;
                        } else if tabs.len() <= 1 {
                            BrowserStorage::save_session(&[]);
                            *control_flow = ControlFlow::Exit;
                            return;
                        } else if idx < tabs.len() {
                            let removed = tabs.remove(idx);
                            set_tab_group(removed.id, None);
                            if !removed.incognito && removed.url != "shunno://newtab" {
                                closed_tabs.push(SavedTab { title: removed.title, url: removed.url, ..Default::default() });
                            }
                            let back = CAME_FROM.with(|c| c.borrow_mut().closed(removed.id)).and_then(|id| tabs.iter().position(|t| t.id == id));
                            // Keep the same tab active when a tab to its left closes.
                            if idx < active_tab_idx {
                                active_tab_idx -= 1;
                            } else if let Some(back) = back.filter(|_| idx == active_tab_idx && split_tab_idx.is_none()) {
                                active_tab_idx = back;
                            }
                            split_tab_idx = match split_tab_idx {
                                Some(sp) if sp == idx => None,
                                Some(sp) if sp > idx => Some(sp - 1),
                                other => other,
                            };
                            if active_tab_idx >= tabs.len() {
                                active_tab_idx = tabs.len() - 1;
                            }
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if cmd == "CLOSED_TABS_GET" {
                    // Newest first, as the tab search lists them; index n here is what REOPEN_CLOSED_TAB:n takes.
                    let list: Vec<serde_json::Value> = closed_tabs
                        .iter()
                        .rev()
                        .take(15)
                        .map(|t| serde_json::json!({ "title": t.title, "url": t.url }))
                        .collect();
                    if let Ok(arg) = serde_json::to_string(&list) {
                        let _ = chrome_wv.evaluate_script(&format!("window.__setClosedTabs && window.__setClosedTabs({});", arg));
                    }
                } else if let Some(sel) = if cmd == "REOPEN_CLOSED_TAB" { Some(0) } else { cmd.strip_prefix("REOPEN_CLOSED_TAB:").and_then(|n| n.parse::<usize>().ok()) } {
                    let picked = if sel < closed_tabs.len() { Some(closed_tabs.remove(closed_tabs.len() - 1 - sel)) } else { None };
                    if let Some(saved) = picked {
                        let host = extract_host(&saved.url);
                        let pol = site_policies.get(&host).cloned().unwrap_or_default();
                        let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                        if let Ok(wv) = create_tab_webview(&window, &mut web_context, tid, &saved.url, &pol, &global_settings, &ipc_token, proxy.clone(), false) {
                            tabs.push(BrowserTab {
                                id: tid,
                                title: saved.title,
                                url: saved.url,
                                incognito: false,
                                pinned: false,
                                playing_audio: false,
                                muted: false,
                                reader_active: false,
                                sleeping: false,
                                last_active_secs: now_epoch_secs(),
                                zoom: pol.zoom,
                                low_memory: false,
                                past: Vec::new(),
                                webview: TabView(Some(wv)),
                            });
                            active_tab_idx = tabs.len() - 1;
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if let Some(idx_str) = cmd.strip_prefix("TOGGLE_PIN_TAB:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if idx < tabs.len() {
                            tabs[idx].pinned = !tabs[idx].pinned;
                            if tabs[idx].pinned {
                                set_tab_group(tabs[idx].id, None);
                            }
                            let active_id = tabs.get(active_tab_idx).map(|t| t.id);
                            let split_id = split_tab_idx.and_then(|k| tabs.get(k)).map(|t| t.id);
                            let tab_item = tabs.remove(idx);
                            let target_idx = if tab_item.pinned {
                                tabs.iter().take_while(|t| t.pinned).count()
                            } else {
                                tabs.len()
                            };
                            tabs.insert(target_idx, tab_item);
                            active_tab_idx = active_id.and_then(|id| tabs.iter().position(|t| t.id == id)).unwrap_or(target_idx);
                            split_tab_idx = split_id.and_then(|id| tabs.iter().position(|t| t.id == id));
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if let Some(idx_str) = cmd.strip_prefix("SET_SEARCH_ENGINE:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if idx < global_settings.search_engines.len() {
                            global_settings.active_search_engine = idx;
                            BrowserStorage::save_global_settings(&global_settings);
                        }
                    }
                } else if let Some(payload) = cmd.strip_prefix("ADD_SEARCH_ENGINE:") {
                    if let Some((name, qurl)) = payload.split_once('|') {
                        let clean_name = name.trim().to_string();
                        let mut clean_url = qurl.trim().to_string();
                        if !clean_name.is_empty() && clean_url.starts_with("http") {
                            if !clean_url.contains("%s") {
                                clean_url.push_str("%s");
                            }
                            global_settings.search_engines.push(SearchEngine {
                                name: clean_name,
                                query_url: clean_url,
                            });
                            global_settings.active_search_engine = global_settings.search_engines.len() - 1;
                            BrowserStorage::save_global_settings(&global_settings);
                        }
                    }
                } else if let Some(idx_str) = cmd.strip_prefix("DEL_SEARCH_ENGINE:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if global_settings.search_engines.len() > 1 && idx < global_settings.search_engines.len() {
                            global_settings.search_engines.remove(idx);
                            if global_settings.active_search_engine >= global_settings.search_engines.len() {
                                global_settings.active_search_engine = 0;
                            }
                            BrowserStorage::save_global_settings(&global_settings);
                        }
                    }
                } else if let Some(sha) = cmd.strip_prefix("TOGGLE_SCRIPT:") {
                    if let Some(pos) = global_settings.approved_script_hashes.iter().position(|h| h == sha) {
                        global_settings.approved_script_hashes.remove(pos);
                    } else {
                        global_settings.approved_script_hashes.push(sha.to_string());
                    }
                    BrowserStorage::save_global_settings(&global_settings);
                } else if let Some(gkey) = cmd.strip_prefix("TOGGLE_GLOBAL:") {
                    match gkey {
                        "full_dark" => {
                            // Legacy toggle (command palette): flip to an explicit light/dark.
                            global_settings.theme_mode = if global_settings.full_dark_mode { "light" } else { "dark" }.to_string();
                            global_settings.full_dark_mode = !global_settings.full_dark_mode;
                            apply_theme(&window, &tabs, global_settings.full_dark_mode);
                            for p in &parked {
                                apply_theme(&p.window, &p.tabs, global_settings.full_dark_mode);
                            }
                        }
                        "force_dark_pages" => {
                            global_settings.force_dark_pages = !global_settings.force_dark_pages;
                        }
                        "download_takeover" => global_settings.download_takeover = !global_settings.download_takeover,
                        "little_for_links" => global_settings.little_for_links = !global_settings.little_for_links,
                        "bg_audio" => global_settings.background_media_play = !global_settings.background_media_play,
                        "auto_pip" => global_settings.auto_pip_on_blur = !global_settings.auto_pip_on_blur,
                        "auto_clean" => {
                            global_settings.auto_clean_completed = !global_settings.auto_clean_completed;
                            engine.auto_clean_completed.store(global_settings.auto_clean_completed, Ordering::SeqCst);
                        }
                        "strip_tracking" => global_settings.strip_tracking_params = !global_settings.strip_tracking_params,
                        "block_popups" => global_settings.block_popups = !global_settings.block_popups,
                        "favorites_bar" => global_settings.show_favorites_bar = !global_settings.show_favorites_bar,
                        "vertical_tabs" => global_settings.vertical_tabs = !global_settings.vertical_tabs,
                        "vertical_tabs_open" => global_settings.vertical_tabs_open = !global_settings.vertical_tabs_open,
                        "peek_links" => {
                            global_settings.peek_links = !global_settings.peek_links;
                            let js = page_call("PeekOn", &global_settings.peek_links.to_string());
                            for t in &tabs {
                                let _ = t.webview.evaluate_script(&js);
                            }
                        }
                        "auto_update" => global_settings.auto_update = !global_settings.auto_update,
                        "https_only" => {
                            global_settings.https_only = !global_settings.https_only;
                            https_guard::global().set_enabled(global_settings.https_only);
                        }
                        "save_passwords" | "strict_tracking" => {
                            if gkey == "save_passwords" {
                                global_settings.save_passwords = !global_settings.save_passwords;
                            } else {
                                global_settings.strict_tracking = !global_settings.strict_tracking;
                            }
                            for tab in tabs.iter() {
                                if let Some(wv) = tab.webview.get() {
                                    apply_privacy_settings(wv, global_settings.save_passwords && !tab.incognito, global_settings.strict_tracking);
                                }
                            }
                        }
                        _ => {}
                    }
                    BrowserStorage::save_global_settings(&global_settings);
                } else if cmd == "RESET_SETTINGS" {
                    // Settings only: bookmarks, history, passwords, cookies, downloads, extensions,
                    // home shortcuts and approved user scripts stay.
                    global_settings = global_settings.reset_keeping_content();
                    global_settings.full_dark_mode = state::effective_dark(&global_settings.theme_mode, system_prefers_dark());
                    apply_theme(&window, &tabs, global_settings.full_dark_mode);
                    for p in &parked {
                        apply_theme(&p.window, &p.tabs, global_settings.full_dark_mode);
                    }
                    https_guard::global().set_enabled(global_settings.https_only);
                    engine.auto_clean_completed.store(global_settings.auto_clean_completed, Ordering::SeqCst);
                    engine.max_concurrent.store(global_settings.max_concurrent_downloads, Ordering::SeqCst);
                    engine.speed_limit_bps.store(global_settings.speed_limit_bps, Ordering::SeqCst);
                    let peek_js = page_call("PeekOn", &global_settings.peek_links.to_string());
                    for tab in tabs.iter().chain(parked.iter().flat_map(|p| p.tabs.iter())) {
                        if let Some(wv) = tab.webview.get() {
                            apply_privacy_settings(wv, global_settings.save_passwords && !tab.incognito, global_settings.strict_tracking);
                        }
                        if let Some(wv) = tab.webview.get() {
                            apply_tab_zoom(wv, 1.0);
                        }
                        let _ = tab.webview.evaluate_script(&peek_js);
                    }
                    // Per-site settings (switches and zoom) are settings too.
                    site_policies.clear();
                    BrowserStorage::save_site_policies(&site_policies);
                    BrowserStorage::save_global_settings(&global_settings);
                    blocker::global().reset_settings();
                    blocker::global().set_notice(String::new());
                    apply_filter_change(&rt_handle, &proxy);
                    state::bump_guard_generation();
                    engine.pump_scheduler(&rt_handle);
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                } else if cmd == "CHECK_UPDATES" {
                    let px = proxy.clone();
                    rt_handle.spawn(async move {
                        check_for_updates().await;
                        let _ = px.send_event(AppEvent::RefreshChrome);
                    });
                } else if cmd == "OPEN_RELEASES" {
                    let opener = tabs.get(active_tab_idx).map(|t| t.id).unwrap_or(0);
                    let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(opener, updater::RELEASES_PAGE.to_string()));
                } else if cmd == "RESTART_FOR_UPDATE" {
                    if matches!(updater::global().state(), updater::UpdateState::Ready { .. }) {
                        let to_save: Vec<SavedTab> = session_tabs!();
                        BrowserStorage::save_session(&to_save);
                        save_groups();
                        engine.save_queue();
                        if let Ok(exe) = std::env::current_exe() {
                            // Come back in the same profile.
                            let next = [format!("--profile={}", state::profile_id()), format!("--after={}", std::process::id())];
                            if Command::new(exe).args(next).spawn().is_ok() {
                                *control_flow = ControlFlow::Exit;
                                return;
                            }
                        }
                    }
                } else if cmd == "UPDATE_FILTERS" {
                    blocker::global().set_status("Updating filter lists...".to_string());
                    blocker::global().set_notice(String::new());
                    blocker::global().mark_busy();
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                    let px = proxy.clone();
                    rt_handle.spawn(async move {
                        refresh_filter_lists(blocker::Update::All, false).await;
                        let _ = px.send_event(AppEvent::RefreshChrome);
                    });
                } else if let Some(arg) = cmd.strip_prefix("FILTER_LIST:") {
                    if let Some((id, on)) = arg.split_once('|') {
                        if blocker::global().set_list(id, on == "1") {
                            blocker::global().set_notice(String::new());
                            apply_filter_change(&rt_handle, &proxy);
                        }
                    }
                } else if let Some(on) = cmd.strip_prefix("FILTER_AUTO:") {
                    blocker::global().set_auto_update(on == "1");
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                } else if let Some(days) = cmd.strip_prefix("FILTER_INTERVAL:") {
                    if let Ok(d) = days.parse::<u32>() {
                        blocker::global().set_interval(d);
                    }
                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                } else if cmd == "FILTERS_USER_GET" {
                    if let Ok(arg) = serde_json::to_string(&blocker::user_rules_text()) {
                        let _ = chrome_wv.evaluate_script(&format!("window.__setUserFilters && window.__setUserFilters({});", arg));
                    }
                } else if let Some(text) = cmd.strip_prefix("FILTERS_USER_SAVE:") {
                    let bad = blocker::global().save_user_rules(text);
                    let n = blocker::rule_lines(&blocker::user_rules_text()).count();
                    blocker::global().set_notice(match bad.first() {
                        None => format!("Saved {} rule{}.", n, if n == 1 { "" } else { "s" }),
                        Some((line, txt)) => format!(
                            "Saved. {} line{} not understood and skipped, first on line {}: {}",
                            bad.len(),
                            if bad.len() == 1 { " was" } else { "s were" },
                            line,
                            txt.chars().take(80).collect::<String>()
                        ),
                    });
                    apply_filter_change(&rt_handle, &proxy);
                } else if cmd == "FILTERS_IMPORT" || cmd == "FILTERS_EXPORT" {
                    #[cfg(windows)]
                    let hwnd = {
                        use tao::platform::windows::WindowExtWindows;
                        window.hwnd() as isize
                    };
                    #[cfg(not(windows))]
                    let hwnd = 0isize;
                    let save = cmd == "FILTERS_EXPORT";
                    if let Some(path) = filter_file_dialog(hwnd, save) {
                        let msg = if save {
                            match fs::write(&path, blocker::user_rules_text()) {
                                Ok(()) => format!("Exported to {}.", path.display()),
                                Err(e) => format!("Could not export: {e}"),
                            }
                        } else {
                            match fs::read(&path) {
                                Ok(bytes) if bytes.len() <= blocker::MAX_USER_BYTES => {
                                    let text = String::from_utf8_lossy(&bytes).to_string();
                                    if text.trim_start().starts_with('<') {
                                        "That file is not a list of filter rules.".to_string()
                                    } else {
                                        let added = blocker::global().add_user_rules(&text);
                                        apply_filter_change(&rt_handle, &proxy);
                                        let bad = blocker::invalid_rules(&blocker::user_rules_text()).len();
                                        let mut m = format!("Imported {} new rule{}.", added, if added == 1 { "" } else { "s" });
                                        if bad > 0 {
                                            m.push_str(&format!(" {} line{} in My Filters cannot be used.", bad, if bad == 1 { "" } else { "s" }));
                                        }
                                        m
                                    }
                                }
                                Ok(_) => "That file is larger than 1 MB; My Filters is for your own rules, not whole lists.".to_string(),
                                Err(e) => format!("Could not read the file: {e}"),
                            }
                        };
                        blocker::global().set_notice(msg);
                        if let Ok(arg) = serde_json::to_string(&blocker::user_rules_text()) {
                            let _ = chrome_wv.evaluate_script(&format!("window.__setUserFilters && window.__setUserFilters({});", arg));
                        }
                        let _ = proxy.send_event(AppEvent::RefreshChrome);
                    }
                } else if cmd == "PICK_ELEMENT" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        if tab.url.starts_with("http") {
                            pending_picks.insert(tab.id);
                            let _ = tab.webview.evaluate_script(&page_call("Picker", "false"));
                        }
                    }
                } else if cmd == "PW_SAVE" || cmd == "PW_NEVER" || cmd == "PW_DISMISS" {
                    let offer = passwords::global().offer.lock().ok().and_then(|mut o| o.take());
                    if let Some(o) = offer {
                        if cmd == "PW_SAVE" {
                            passwords::global().with(|v| {
                                v.upsert(&o.origin, &o.username, &o.password);
                                ((), true)
                            });
                        } else if cmd == "PW_NEVER" {
                            passwords::global().with(|v| {
                                v.add_never(&o.origin);
                                ((), true)
                            });
                        }
                    }
                } else if let Some(id) = cmd.strip_prefix("PW_DELETE:") {
                    if let Ok(id) = id.parse::<u64>() {
                        passwords::global().with(|v| {
                            let changed = v.remove(id);
                            ((), changed)
                        });
                    }
                } else if let Some(arg) = cmd.strip_prefix("PW_EDIT:") {
                    // PW_EDIT:<id>|{"u":..,"p":..}
                    if let Some((id, json)) = arg.split_once('|') {
                        if let (Ok(id), Ok(v)) = (id.parse::<u64>(), serde_json::from_str::<serde_json::Value>(json)) {
                            let u = v.get("u").and_then(|x| x.as_str()).unwrap_or("").to_string();
                            let p = v.get("p").and_then(|x| x.as_str()).unwrap_or("").to_string();
                            let ok = passwords::global().with(|vd| {
                                let ok = vd.edit(id, &u, &p);
                                (ok, ok)
                            });
                            passwords::global().set_status(if ok { "Saved." } else { "Not saved: empty password, or that username already exists for this site." });
                        }
                    }
                } else if let Some(id) = cmd.strip_prefix("PW_COPY_USER:") {
                    if let Some(c) = id.parse::<u64>().ok().and_then(|id| passwords::global().with(|v| (v.get(id).cloned(), false))) {
                        if passwords::set_clipboard(&c.username) {
                            passwords::global().set_status("Username copied.");
                        }
                    }
                } else if let Some((action, id)) = cmd
                    .strip_prefix("PW_REVEAL:")
                    .map(|i| ("reveal", i))
                    .or_else(|| cmd.strip_prefix("PW_COPY:").map(|i| ("copy", i)))
                {
                    if let Ok(id) = id.parse::<u64>() {
                        if passwords::global().is_unlocked() {
                            let _ = proxy.send_event(AppEvent::PwAuthorized(action, id, true, false));
                        } else {
                            // Windows Hello blocks until answered: ask on a worker thread.
                            #[cfg(windows)]
                            let hwnd = {
                                use tao::platform::windows::WindowExtWindows;
                                window.hwnd() as isize
                            };
                            #[cfg(not(windows))]
                            let hwnd = 0isize;
                            let px = proxy.clone();
                            std::thread::spawn(move || {
                                let r = passwords::verify_user(hwnd, "Shunno Browser wants to show a saved password.");
                                let (ok, unavailable) = match r {
                                    passwords::HelloResult::Verified => (true, false),
                                    passwords::HelloResult::Unavailable => (true, true),
                                    passwords::HelloResult::Denied => (false, false),
                                };
                                let _ = px.send_event(AppEvent::PwAuthorized(action, id, ok, unavailable));
                            });
                        }
                    }
                } else if cmd == "PW_IMPORT" {
                    #[cfg(windows)]
                    let hwnd = {
                        use tao::platform::windows::WindowExtWindows;
                        window.hwnd() as isize
                    };
                    #[cfg(not(windows))]
                    let hwnd = 0isize;
                    if let Some(path) = passwords::pick_csv(hwnd) {
                        let msg = match std::fs::read(&path) {
                            Ok(bytes) => match passwords::global().with(|v| {
                                let r = v.import_csv(&String::from_utf8_lossy(&bytes));
                                let dirty = r.as_ref().map(|(a, u, _)| a + u > 0).unwrap_or(false);
                                (r, dirty)
                            }) {
                                Ok((a, u, sk)) => {
                                    pw_last_csv = Some(path.clone());
                                    passwords::global().csv_pending.store(true, Ordering::Relaxed);
                                    format!("Imported {a} new, updated {u}, skipped {sk}. The CSV file holds your passwords in plain text: delete it.")
                                }
                                Err(e) => e,
                            },
                            Err(e) => format!("Could not read the file: {e}"),
                        };
                        passwords::global().set_status(msg);
                    }
                } else if cmd == "PW_DELETE_CSV" {
                    passwords::global().csv_pending.store(false, Ordering::Relaxed);
                    if let Some(path) = pw_last_csv.take() {
                        let msg = match std::fs::remove_file(&path) {
                            Ok(()) => format!("Deleted {}.", path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
                            Err(e) => format!("Could not delete the CSV: {e}"),
                        };
                        passwords::global().set_status(msg);
                    }
                } else if cmd == "CLEAR_PASSWORDS" {
                    if let Some(wv) = tabs.iter().filter(|t| !t.incognito).find_map(|t| t.webview.get()) {
                        clear_saved_passwords(wv);
                    }
                } else if let Some(skey) = cmd.strip_prefix("TOGGLE_SITE:") {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        let host = extract_host(&tab.url);
                        let pol = site_policies.entry(host.clone()).or_default();
                        match skey {
                            "adblock" => pol.adblock = !pol.adblock,
                            "js_enabled" => pol.js_enabled = !pol.js_enabled,
                            "images_enabled" => pol.images_enabled = !pol.images_enabled,
                            "mobile_ua" => pol.mobile_ua = !pol.mobile_ua,
                            "auto_reject_cookies" => pol.auto_reject_cookies = !pol.auto_reject_cookies,
                            "fp_protect" => pol.fp_protect = !pol.fp_protect,
                            _ => {}
                        }
                        let updated_pol = pol.clone();
                        BrowserStorage::save_site_policies(&site_policies);

                        let current_url = tab.url.clone();
                        let is_incog = tab.incognito;
                        let is_muted = tab.muted;
                        let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                        let old_id = tab.id;
                        if let Ok(new_wv) = create_tab_webview(&window, &mut web_context, tid, &current_url, &updated_pol, &global_settings, &ipc_token, proxy.clone(), is_incog) {
                            // The rebuilt tab keeps its group.
                            set_tab_group(tid, tab_group(old_id));
                            set_tab_group(old_id, None);
                            if is_muted { set_webview_muted(&new_wv, true); }
                            if (tab.zoom - 1.0).abs() > f64::EPSILON { apply_tab_zoom(&new_wv, tab.zoom); }
                            tabs[active_tab_idx] = BrowserTab {
                                id: tid,
                                title: tab.title.clone(),
                                url: current_url,
                                incognito: is_incog,
                                pinned: tab.pinned,
                                playing_audio: false,
                                muted: is_muted,
                                reader_active: false,
                                sleeping: false,
                                last_active_secs: now_epoch_secs(),
                                zoom: tab.zoom,
                                low_memory: false,
                                past: tab.past.clone(),
                                webview: TabView(Some(new_wv)),
                            };
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if let Some(spd) = cmd.strip_prefix("SET_PLAYBACK_SPEED:") {
                    // A number only: this text is placed into script run in the page.
                    let Some(spd) = spd.trim().parse::<f64>().ok().filter(|v| v.is_finite() && (0.0625..=16.0).contains(v)) else { return };
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        let js = format!("document.querySelectorAll('video,audio').forEach(m => m.playbackRate = {});", spd);
                        let _ = tab.webview.evaluate_script(&js);
                    }
                } else if cmd == "CLEAR_ALL_SITE_DATA" {
                    #[cfg(windows)]
                    {
                        use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE};
                        // Of the normal profile, which the toolbar's view belongs to; private tabs keep nothing.
                        clear_engine_data(&chrome_wv, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE);
                    }
                } else if cmd == "CLEAR_SITE_DATA" {
                    if let Some(tab) = tabs.get_mut(active_tab_idx) {
                        // Unloaded tabs of the site must not bring their stored data back.
                        let site = extract_host(&tab.url);
                        TAB_ANSWERS.with(|a| a.borrow_mut().values_mut().filter(|x| extract_host(&x.0.origin) == site).for_each(|x| x.0.session.clear()));
                        if let Some(wv) = tab.webview.get() {
                            clear_httponly_cookies_for_url(wv, &tab.url);
                        }
                        let _ = tab.webview.evaluate_script(&page_call("ClearSiteStorage", ""));
                    }
                } else if cmd == "READER_MODE" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        let _ = tab.webview.evaluate_script(&build_reader_script(&global_settings.reader_prefs));
                    }
                } else if let Some(em_flag) = cmd.strip_prefix("ENGINE_MENU:") {
                    engine_menu_open = em_flag == "1";
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if let Some(s_flag) = cmd.strip_prefix("SHEET:") {
                    // A question sheet is open in the toolbar: lay the toolbar over the page.
                    SHEET_OPEN.with(|c| c.set(s_flag == "1"));
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if let Some(p_flag) = cmd.strip_prefix("PALETTE:") {
                    palette_open = p_flag == "1";
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if cmd == "TOGGLE_SPLIT_VIEW" {
                    if split_tab_idx.is_some() {
                        split_tab_idx = None;
                    } else if tabs.len() >= 2 {
                        let peer = if active_tab_idx + 1 < tabs.len() { active_tab_idx + 1 } else { active_tab_idx - 1 };
                        if tabs[peer].sleeping {
                            if let Some(wv) = tabs[peer].webview.get() {
                                resume_tab_webview(wv);
                            }
                            tabs[peer].sleeping = false;
                        }
                        tabs[peer].last_active_secs = now_epoch_secs();
                        split_tab_idx = Some(peer);
                    }
                    drawer_open = false;
                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                } else if cmd == "SLEEP_INACTIVE_TABS" {
                    for (idx, tab) in tabs.iter_mut().enumerate() {
                        let is_visible_pane = idx == active_tab_idx || split_tab_idx == Some(idx);
                        if !is_visible_pane && !tab.pinned && !tab.playing_audio && !tab.sleeping && tab.url != "shunno://newtab" {
                            if let Some(wv) = tab.webview.get() {
                            pause_tab(wv, tab.id);
                        }
                            tab.sleeping = true;
                        }
                    }
                } else if cmd == "INSTALL_FFMPEG" {
                    engine.install_ffmpeg_bundle(&rt_handle);
                } else if cmd == "INSTALL_YTDLP" {
                    engine.install_ytdlp_bundle(&rt_handle);
                } else if let Some(v) = cmd.strip_prefix("DIM:") {
                    // The page is dimmed behind a dialog: the window's own edge follows (0 to 255).
                    #[cfg(windows)]
                    if let Ok(v) = v.trim().parse::<u8>() {
                        use tao::platform::windows::WindowExtWindows;
                        let h = windows::Win32::Foundation::HWND(window.hwnd() as isize);
                        window_shape::set_dim(h, v, is_fullscreen_hwnd(h.0));
                    }
                } else if let Some(arg) = cmd.strip_prefix("MAXBTN:") {
                    // MAXBTN:x|y|w|h|#bg|#fg|#hover|radius|glyph[|fade ms]  (physical px in the toolbar web view)
                    // With fade ms, the new colours are reached by a native fade timed like the page's
                    // theme cross-fade, instead of jumping (the button is not part of the page).
                    if SNAP_NATIVE.load(Ordering::Relaxed) {
                        let f: Vec<&str> = arg.split('|').collect();
                        if f.len() == 9 || f.len() == 10 {
                            let fade_ms = f.get(9).and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0).min(2000);
                            let n = |i: usize| f[i].trim().parse::<f64>().map(|v| v.round() as i32).unwrap_or(0);
                            #[cfg(windows)]
                            let moved = with_max_button({ use tao::platform::windows::WindowExtWindows; window.hwnd() as isize }, |b| {
                                let rect = (n(0), n(1), n(0) + n(2), n(1) + n(3));
                                let active = n(2) > 0 && n(3) > 0;
                                let moved = b.rect != rect || b.active != active;
                                b.rect = rect;
                                let now = tick_ms();
                                let shown = b.colors_at(now);
                                b.bg = colorref(f[4]).unwrap_or(0x00FFFFFF);
                                b.fg = colorref(f[5]).unwrap_or(0);
                                b.hover_bg = colorref(f[6]).unwrap_or(b.bg);
                                if fade_ms > 0 && shown != (b.bg, b.fg, b.hover_bg) {
                                    b.fade_from = shown;
                                    b.fade_start = now;
                                    b.fade_ms = fade_ms;
                                } else if fade_ms == 0 {
                                    b.fade_ms = 0;
                                }
                                b.radius = n(7);
                                b.glyph_px = n(8).max(8);
                                b.active = active;
                                moved
                            });
                            #[cfg(windows)]
                            {
                                use tao::platform::windows::WindowExtWindows;
                                let h = windows::Win32::Foundation::HWND(window.hwnd() as isize);
                                window_shape::set_colors(h, colorref(f[4]), None, is_fullscreen_hwnd(h.0));
                                if fade_ms > 0 {
                                    unsafe {
                                        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(
                                            windows::Win32::Foundation::HWND(window.hwnd() as isize),
                                            MAXBTN_FADE_TIMER,
                                            15,
                                            None,
                                        );
                                    }
                                }
                                if moved {
                                    apply_max_button_hole(window.hwnd() as isize);
                                } else {
                                    // Colours only (theme cross-fade frames): repaint the button, nothing else.
                                    if let Some(r) = max_button_client_rect(windows::Win32::Foundation::HWND(window.hwnd() as isize)) {
                                        unsafe {
                                            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(windows::Win32::Foundation::HWND(window.hwnd() as isize), Some(&r), false);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    return;
                } else if cmd == "SET_DEFAULT_BROWSER" {
                    let note = match little::register_as_browser() {
                        Ok(()) => "Windows Settings opened: choose Shunno Browser for HTTP and HTTPS.".to_string(),
                        Err(e) => format!("Could not register Shunno: {e}"),
                    };
                    MENU_NOTE.with(|n| *n.borrow_mut() = note);
                } else if cmd == "LITTLE_OPEN" {
                    let _ = proxy.send_event(AppEvent::LittleOpen(None));
                } else if cmd == "EXT_REFRESH" {
                    ext_refresh(&chrome_wv, proxy.clone());
                } else if let Some(page) = cmd.strip_prefix("EXT_STORE:") {
                    // "Add to Shunno" on a Chrome Web Store or Edge Add-ons page: fetch the package
                    // the store serves to Chromium browsers, unpack it, install it like a .crx file.
                    if let Some((store, id)) = extensions::store_extension(page) {
                        let ver = DESKTOP_UA.get().and_then(|ua| extensions::chrome_version_from_ua(ua)).unwrap_or_else(|| "131.0.0.0".into());
                        let crx_url = extensions::store_crx_url(store, &id, &ver);
                        let eng = engine.clone();
                        let p = proxy.clone();
                        let _ = proxy.send_event(AppEvent::ExtensionNotice("Downloading the extension from the store…".into()));
                        rt_handle.spawn(async move {
                            let res = fetch_extension(&eng, store, id, crx_url, true).await;
                            let _ = p.send_event(AppEvent::ExtStoreReady(res));
                        });
                    }
                } else if cmd == "EXT_ADD_FOLDER" || cmd == "EXT_ADD_FILE" {
                    // Pick, copy into the profile's extensions folder, read the manifest, install.
                    #[cfg(windows)]
                    {
                        use tao::platform::windows::WindowExtWindows;
                        if let Some(src) = extensions::pick(window.hwnd() as isize, cmd == "EXT_ADD_FOLDER") {
                            // Copying or unpacking (up to 500 MB) runs off the window's thread.
                            let is_folder = cmd == "EXT_ADD_FOLDER";
                            let p = proxy.clone();
                            let _ = proxy.send_event(AppEvent::ExtensionNotice("Installing the extension…".into()));
                            rt_handle.spawn_blocking(move || {
                                let res = (if is_folder { extensions::copy_folder(&src) } else { extensions::unpack_archive(&src) }).and_then(|dir| {
                                    match extensions::read_manifest(&dir) {
                                        Ok(m) => Ok((dir, m)),
                                        Err(e) => {
                                            extensions::delete_copy(&dir.to_string_lossy());
                                            Err(e)
                                        }
                                    }
                                });
                                let _ = p.send_event(AppEvent::ExtStoreReady(res));
                            });
                        }
                    }
                } else if let Some(arg) = cmd.strip_prefix("EXT_SET:") {
                    // EXT_SET:<id>|enable|disable|remove|update
                    if let Some((id, a)) = arg.split_once('|') {
                        let action: Option<&'static str> = match a {
                            "enable" => Some("enable"),
                            "disable" => Some("disable"),
                            "remove" => Some("remove"),
                            "update" => {
                                // The user allows what the waiting version asks for.
                                let mut reg = extensions::load_registry();
                                if let Some(m) = reg.get_mut(id) {
                                    if let Some(n) = m.next.as_mut() {
                                        n.asks.clear();
                                    }
                                }
                                extensions::save_registry(&reg);
                                ext_refresh(&chrome_wv, proxy.clone());
                                None
                            }
                            _ => None,
                        };
                        if let Some(action) = action {
                            ext_change(&chrome_wv, proxy.clone(), id.to_string(), action);
                        }
                    }
                } else if let Some(arg) = cmd.strip_prefix("EXT_OPEN:") {
                    // EXT_OPEN:<id>|popup|options: the page opens in Peek, like a popover over the tab.
                    if let Some((id, which)) = arg.split_once('|') {
                        let reg = extensions::load_registry();
                        if let Some(url) = reg.get(id).and_then(|m| extensions::page_url(id, m, which)) {
                            let _ = close_peek();
                            let pid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                            if let Ok(wv) = create_tab_webview(&window, &mut web_context, pid, &url, &SitePolicy::default(), &global_settings, &ipc_token, proxy.clone(), false) {
                                drawer_open = false;
                                engine_menu_open = false;
                                palette_open = false;
                                PEEK.with(|p| *p.borrow_mut() = Some(Peek { id: pid, webview: wv, incognito: false }));
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                            }
                        }
                    }
                } else if cmd == "NEW_WINDOW" {
                    if open_window!(None) {
                        window.set_focus();
                        let _ = proxy.send_event(AppEvent::ChromeIpc("NEW_TAB".into()));
                    }
                } else if let Some(arg) = cmd.strip_prefix("MOVE_TAB_NEW_WINDOW:") {
                    // MOVE_TAB_NEW_WINDOW:<tab index>[|<screen x>|<screen y>]: the live tab gets its own window.
                    let f: Vec<&str> = arg.split('|').collect();
                    if let Ok(i) = f[0].parse::<usize>() {
                        if i < tabs.len() && tabs.len() > 1 {
                            let pos = if f.len() == 3 {
                                match (f[1].parse::<f64>(), f[2].parse::<f64>()) {
                                    (Ok(x), Ok(y)) => Some((x - 120.0, y - 18.0)),
                                    _ => None,
                                }
                            } else {
                                None
                            };
                            let t = tabs.remove(i);
                            set_tab_group(t.id, None);
                            if split_tab_idx == Some(i) {
                                split_tab_idx = None;
                            }
                            if active_tab_idx >= i && active_tab_idx > 0 {
                                active_tab_idx -= 1;
                            }
                            split_tab_idx = split_tab_idx.map(|k| if k > i { k - 1 } else { k });
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                            let _ = proxy.send_event(AppEvent::RefreshChrome);
                            let mut t = Some(t);
                            if open_window!(pos) {
                                let t = t.take().expect("tab");
                                if let Some(wv) = t.webview.get() {
                                    adopt_webview!(wv);
                                }
                                tabs.push(t);
                                active_tab_idx = 0;
                                let _ = tabs[0].webview.set_visible(true);
                                TAB_APPLIED.with(|m| { m.borrow_mut().remove(&tabs[0].id); });
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                                window.set_focus();
                                let _ = proxy.send_event(AppEvent::RefreshChrome);
                            } else if let Some(t) = t.take() {
                                tabs.insert(i.min(tabs.len()), t);
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                            }
                        }
                    }
                } else if let Some(arg) = cmd.strip_prefix("MOVE_TAB_TO_WINDOW:") {
                    // MOVE_TAB_TO_WINDOW:<tab index>|<window key>
                    if let Some((i, k)) = arg.split_once('|') {
                        if let (Ok(i), Ok(k)) = (i.parse::<usize>(), k.parse::<u64>()) {
                            if i < tabs.len() && k != current_key && parked.iter().any(|p| p.key == k) {
                                let from_key = current_key;
                                let t = tabs.remove(i);
                                set_tab_group(t.id, None);
                                split_tab_idx = None;
                                if active_tab_idx >= i && active_tab_idx > 0 {
                                    active_tab_idx -= 1;
                                }
                                let emptied = tabs.is_empty();
                                if !emptied {
                                    layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                                    let _ = proxy.send_event(AppEvent::RefreshChrome);
                                }
                                switch_to!(k);
                                if let Some(wv) = t.webview.get() {
                                    adopt_webview!(wv);
                                }
                                tabs.push(t);
                                active_tab_idx = tabs.len() - 1;
                                focused_key = current_key;
                                window.set_focus();
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                                let _ = proxy.send_event(AppEvent::RefreshChrome);
                                if emptied {
                                    // Its last tab left: close the old window.
                                    switch_to!(from_key);
                                    close_current_window!();
                                    switch_to!(k);
                                    focused_key = k;
                                }
                            }
                        }
                    }
                } else if let Some(i) = cmd.strip_prefix("TAB_GROUP_NEW:") {
                    // TAB_GROUP_NEW:<tab index> → a new, unnamed group holding that tab.
                    if let Ok(i) = i.parse::<usize>() {
                        if i < tabs.len() && !tabs[i].pinned && !tabs[i].incognito {
                            let gid = GROUPS.with(|g| {
                                let mut g = g.borrow_mut();
                                let id = g.iter().map(|x| x.id).max().unwrap_or(0) + 1;
                                let color = state::GROUP_COLORS[g.len() % state::GROUP_COLORS.len()].to_string();
                                g.push(state::TabGroup { id, name: String::new(), color, collapsed: false });
                                id
                            });
                            move_into_group(&mut tabs, i, gid, &mut active_tab_idx, &mut split_tab_idx);
                            save_groups();
                            NEW_GROUP_TO_NAME.with(|n| n.set(Some(gid)));
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if let Some(arg) = cmd.strip_prefix("TAB_GROUP_ADD:") {
                    // TAB_GROUP_ADD:<tab index>|<group id>
                    if let Some((i, g)) = arg.split_once('|') {
                        if let (Ok(i), Ok(g)) = (i.parse::<usize>(), g.parse::<u32>()) {
                            let exists = GROUPS.with(|x| x.borrow().iter().any(|y| y.id == g));
                            if i < tabs.len() && exists && !tabs[i].pinned && !tabs[i].incognito {
                                move_into_group(&mut tabs, i, g, &mut active_tab_idx, &mut split_tab_idx);
                                save_groups();
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                            }
                        }
                    }
                } else if let Some(i) = cmd.strip_prefix("TAB_UNGROUP:") {
                    // Leave the group and sit just after it, so the tab does not jump away.
                    if let Ok(i) = i.parse::<usize>() {
                        if let Some(g) = tabs.get(i).and_then(|t| tab_group(t.id)) {
                            let id = tabs[i].id;
                            let active_id = tabs[active_tab_idx].id;
                            let split_id = split_tab_idx.and_then(|k| tabs.get(k)).map(|t| t.id);
                            set_tab_group(id, None);
                            let t = tabs.remove(i);
                            let at = tabs.iter().rposition(|x| tab_group(x.id) == Some(g)).map(|k| k + 1).unwrap_or(i.min(tabs.len()));
                            tabs.insert(at, t);
                            active_tab_idx = tabs.iter().position(|t| t.id == active_id).unwrap_or(0);
                            split_tab_idx = split_id.and_then(|sid| tabs.iter().position(|t| t.id == sid));
                            save_groups();
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if let Some(arg) = cmd.strip_prefix("GROUP_EDIT:") {
                    // GROUP_EDIT:<group id>|{"name":..,"color":..}
                    if let Some((g, json)) = arg.split_once('|') {
                        if let (Ok(g), Ok(v)) = (g.parse::<u32>(), serde_json::from_str::<serde_json::Value>(json)) {
                            let (name, color) = state::clean_group(v["name"].as_str().unwrap_or(""), v["color"].as_str().unwrap_or(""));
                            group_mut(g, |x| {
                                x.name = name;
                                x.color = color;
                            });
                            save_groups();
                        }
                    }
                } else if let Some(g) = cmd.strip_prefix("GROUP_TOGGLE:") {
                    if let Ok(g) = g.parse::<u32>() {
                        if let Some(now_collapsed) = group_mut(g, |x| {
                            x.collapsed = !x.collapsed;
                            x.collapsed
                        }) {
                            save_groups();
                            // Collapsing the group on screen moves to the nearest visible tab.
                            if now_collapsed && tabs.get(active_tab_idx).and_then(|t| tab_group(t.id)) == Some(g) {
                                let hidden = |t: &BrowserTab| {
                                    tab_group(t.id).is_some_and(|gg| GROUPS.with(|x| x.borrow().iter().any(|y| y.id == gg && y.collapsed)))
                                };
                                let pick = (active_tab_idx + 1..tabs.len())
                                    .chain((0..active_tab_idx).rev())
                                    .find(|&k| !hidden(&tabs[k]));
                                split_tab_idx = None;
                                match pick {
                                    Some(k) => active_tab_idx = k,
                                    None => {
                                        let _ = proxy.send_event(AppEvent::ChromeIpc("NEW_TAB".into()));
                                    }
                                }
                                layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                            }
                        }
                    }
                } else if let Some(g) = cmd.strip_prefix("GROUP_UNGROUP:") {
                    if let Ok(g) = g.parse::<u32>() {
                        for t in &tabs {
                            if tab_group(t.id) == Some(g) {
                                set_tab_group(t.id, None);
                            }
                        }
                        GROUPS.with(|x| x.borrow_mut().retain(|y| y.id != g));
                        save_groups();
                    }
                } else if let Some(g) = cmd.strip_prefix("GROUP_CLOSE:") {
                    // Close every tab of the group, last first so the earlier indices stay valid.
                    if let Ok(g) = g.parse::<u32>() {
                        let mut idx: Vec<usize> = (0..tabs.len()).filter(|&k| tab_group(tabs[k].id) == Some(g)).collect();
                        idx.reverse();
                        for k in idx {
                            let _ = proxy.send_event(AppEvent::ChromeIpc(format!("CLOSE_TAB:{k}")));
                        }
                    }
                } else if let Some(arg) = cmd.strip_prefix("PERM_DECIDE:") {
                    // PERM_DECIDE:<id>|allow|block
                    if let Some((id, d)) = arg.split_once('|') {
                        if let Ok(id) = id.parse::<u64>() {
                            let d = if d == "allow" { permissions::Decision::Allow } else { permissions::Decision::Block };
                            if let Some((opener, url)) = answer_permission(id, d, true) {
                                let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(opener, url));
                            }
                        }
                    }
                } else if let Some(arg) = cmd.strip_prefix("PERM_SET:") {
                    // PERM_SET:<origin>|<kind>|allow|block|reset
                    let f: Vec<&str> = arg.splitn(3, '|').collect();
                    if f.len() == 3 {
                        if let Ok(mut st) = permissions::global().lock() {
                            match f[2] {
                                "allow" => st.set(f[0], f[1], permissions::Decision::Allow),
                                "block" => st.set(f[0], f[1], permissions::Decision::Block),
                                _ => st.reset(f[0], Some(f[1])),
                            }
                            permissions::save(&st);
                        }
                    }
                } else if let Some(origin) = cmd.strip_prefix("PERM_RESET_SITE:") {
                    if let Ok(mut st) = permissions::global().lock() {
                        st.reset(origin, None);
                        permissions::save(&st);
                    }
                } else if let Some(mode) = cmd.strip_prefix("SET_THEME:") {
                    if matches!(mode, "system" | "light" | "dark") {
                        global_settings.theme_mode = mode.to_string();
                        global_settings.full_dark_mode = state::effective_dark(mode, system_prefers_dark());
                        apply_theme(&window, &tabs, global_settings.full_dark_mode);
                            for p in &parked {
                                apply_theme(&p.window, &p.tabs, global_settings.full_dark_mode);
                            }
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                } else if cmd == "STATE_FULL" {
                    // The toolbar missed the state that carried bookmarks and history (still loading).
                    LISTS_SENT.with(|m| m.borrow_mut().clear());
                } else if let Some(p) = cmd.strip_prefix("SET_DNS:") {
                    // "custom" is chosen only together with a valid address (SET_DNS_CUSTOM).
                    if p == "system" || secure_dns::PROVIDERS.iter().any(|(id, _)| *id == p) || (p == "custom" && !global_settings.dns_custom.is_empty()) {
                        global_settings.dns_provider = p.to_string();
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                } else if let Some(t) = cmd.strip_prefix("SET_DNS_CUSTOM:") {
                    if let Some(t) = secure_dns::valid_custom(t) {
                        global_settings.dns_custom = t;
                        global_settings.dns_provider = "custom".to_string();
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                } else if let Some(h) = cmd.strip_prefix("SET_AUTO_ARCHIVE:") {
                    if let Ok(h) = h.trim().parse::<u32>() {
                        global_settings.auto_archive_hours = h.min(24 * 30);
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                } else if let Some(m) = cmd.strip_prefix("SET_UNLOAD_AFTER:") {
                    if let Ok(m) = m.trim().parse::<u32>() {
                        global_settings.unload_after_mins = m.min(24 * 60);
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                } else if let Some(n) = cmd.strip_prefix("SET_DEFAULT_THREADS:") {
                    if let Ok(n) = n.trim().parse::<usize>() {
                        global_settings.default_threads = n.clamp(1, 32);
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                } else if let Some(mc_str) = cmd.strip_prefix("SET_MAX_CONCURRENT:") {
                    if let Ok(mc) = mc_str.parse::<usize>() {
                        global_settings.max_concurrent_downloads = mc.clamp(1, 8);
                        engine.max_concurrent.store(global_settings.max_concurrent_downloads, Ordering::SeqCst);
                        BrowserStorage::save_global_settings(&global_settings);
                        engine.pump_scheduler(&rt_handle);
                    }
                } else if let Some(oc_str) = cmd.strip_prefix("SET_ON_COMPLETE:") {
                    global_settings.on_queue_complete = oc_str.trim().to_string();
                    BrowserStorage::save_global_settings(&global_settings);
                } else if let Some(query) = cmd.strip_prefix("FIND:") {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        // A JSON string is a valid JS string literal for any text (quotes, newlines).
                        let arg = serde_json::Value::String(query.to_string());
                        let _ = tab.webview.evaluate_script(&page_call("FindOnPage", &format!("{arg},\"next\"")));
                    }
                } else if cmd == "FIND_NEXT" || cmd == "FIND_PREV" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        let dir = if cmd == "FIND_PREV" { "prev" } else { "next" };
                        let _ = tab.webview.evaluate_script(&page_call("FindOnPage", &format!("null,\"{dir}\"")));
                    }
                } else if cmd == "ADD_BOOKMARK" || cmd.starts_with("ADD_BOOKMARK:") {
                    let folder_name = cmd
                        .strip_prefix("ADD_BOOKMARK:")
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(state::FAVORITES)
                        .to_string();
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        if tab.url != "shunno://newtab" && !bookmarks.iter().any(|b| b.url == tab.url) {
                            let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                            bookmarks.insert(0, BookmarkEntry {
                                title: tab.title.clone(),
                                url: tab.url.clone(),
                                folder: folder_name,
                                created_at: now,
                            });
                            BrowserStorage::save_bookmarks(&bookmarks);
                        }
                    }
                } else if let Some(json) = cmd.strip_prefix("BOOKMARK_SAVE:") {
                    // {"orig_url","url","title","folder"}: Add Bookmark, Edit Bookmark, Library edit,
                    // New Tab "Add Favorite".
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
                        let g = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                        if state::save_bookmark(&mut bookmarks, &g("orig_url"), &g("url"), &g("title"), &g("folder"), now_epoch_secs()) {
                            BrowserStorage::save_bookmarks(&bookmarks);
                        }
                    }
                } else if let Some(url) = cmd.strip_prefix("BOOKMARK_REMOVE_URL:") {
                    let before = bookmarks.len();
                    bookmarks.retain(|b| b.url != url);
                    if bookmarks.len() != before {
                        BrowserStorage::save_bookmarks(&bookmarks);
                    }
                } else if let Some(payload) = cmd.strip_prefix("SET_BOOKMARK_FOLDER:") {
                    if let Some((idx_str, new_folder)) = payload.split_once('|') {
                        if let Ok(idx) = idx_str.parse::<usize>() {
                            if idx < bookmarks.len() && !new_folder.trim().is_empty() {
                                bookmarks[idx].folder = new_folder.trim().to_string();
                                BrowserStorage::save_bookmarks(&bookmarks);
                            }
                        }
                    }
                } else if let Some(payload) = cmd.strip_prefix("RENAME_BOOKMARK:") {
                    if let Some((idx_str, new_title)) = payload.split_once('|') {
                        if let Ok(idx) = idx_str.parse::<usize>() {
                            if idx < bookmarks.len() && !new_title.trim().is_empty() {
                                bookmarks[idx].title = new_title.trim().to_string();
                                BrowserStorage::save_bookmarks(&bookmarks);
                            }
                        }
                    }

                } else if let Some(idx_str) = cmd.strip_prefix("DEL_BOOKMARK:") {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if idx < bookmarks.len() {
                            bookmarks.remove(idx);
                            BrowserStorage::save_bookmarks(&bookmarks);
                        }
                    }
                } else if cmd == "EXPORT_TXT_BOOKMARKS" {
                    let _ = BrowserStorage::export_portable_txt_bookmarks(&bookmarks);
                } else if cmd == "IMPORT_TXT_BOOKMARKS" {
                    let _ = BrowserStorage::import_portable_txt_bookmarks(&mut bookmarks);
                } else if let Some(v) = cmd.strip_prefix("VTABS_W:") {
                    let w = vtabs_width_ok(v.trim().parse::<u32>().unwrap_or(0));
                    if VTABS_W.swap(w, Ordering::Relaxed) != w {
                        // Other windows take the new width when they are next brought forward.
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    }
                    return;
                } else if let Some(v) = cmd.strip_prefix("VTABS_OVER:") {
                    let w = v.trim().parse::<u32>().unwrap_or(0).min(400) as f64;
                    set_rail_overlay(&window, if VTABS_W.load(Ordering::Relaxed) > 0 && !is_fullscreen { w } else { 0.0 });
                    return;
                } else if let Some(h) = cmd.strip_prefix("CHROME_H:") {
                    if let Ok(h) = h.trim().parse::<f64>() {
                        let h = h.clamp(40.0, 200.0).round();
                        if (h - chrome_bar_height()).abs() >= 1.0 {
                            CHROME_BAR_H_BITS.store(h.to_bits(), Ordering::Relaxed);
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                    return;
                } else if cmd == "IMPORT_SCAN" {
                    importer::scan();
                } else if let Some(arg) = cmd.strip_prefix("IMPORT_BROWSER:") {
                    // IMPORT_BROWSER:<source index>:<b?><h?>
                    let mut it = arg.splitn(2, ':');
                    let idx = it.next().and_then(|x| x.parse::<usize>().ok());
                    let what = it.next().unwrap_or("");
                    let (wb, wh) = (what.contains('b'), what.contains('h'));
                    if let (Some(src), true) = (idx.and_then(importer::source_at), wb || wh) {
                        importer::set_status(format!("Importing from {}\u{2026}", src.browser));
                        let px = proxy.clone();
                        std::thread::spawn(move || {
                            let r = importer::load(&src, wb, wh, state::HISTORY_CAP)
                                .map(|(b, h)| (src.browser.clone(), b, h));
                            let _ = px.send_event(AppEvent::ImportDone(r));
                        });
                    }
                } else if cmd == "HISTORY_GET" {
                    if let Ok(all) = serde_json::to_string(&history) {
                        let _ = chrome_wv.evaluate_script(&format!("window.__setHistory && window.__setHistory({all})"));
                    }
                    return;
                } else if cmd == "CLEAR_HISTORY" {
                    for t in tabs.iter_mut().chain(parked.iter_mut().flat_map(|p| p.tabs.iter_mut())) {
                        t.past.clear();
                    }
                    TAB_ANSWERS.with(|a| a.borrow_mut().values_mut().for_each(|x| x.1.clear()));
                    history.clear();
                    // Ordered with background saves: an older snapshot finishing late must not bring it back.
                    save_history_ordered(None, Vec::new());
                    clear_engine_history(&chrome_wv); // the toolbar's view is always there and never private
                } else if cmd == "SAVE_OFFLINE_HTML" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        pending_offline_saves.insert(tab.id);
                        // content_guard posts the page itself; the IPC token never goes into evaluated script.
                        let _ = tab.webview.evaluate_script(&page_call("SaveOffline", ""));
                    }
                } else if cmd == "OPEN_SCRIPTS_FOLDER" {
                    let dir = user_scripts_dir();
                    let _ = Command::new("explorer.exe").arg(dir).spawn();
                } else if cmd == "OPEN_BIN_FOLDER" {
                    let dir = BrowserStorage::ffmpeg_bin_dir();
                    let _ = Command::new("explorer.exe").arg(dir).spawn();
                } else if cmd == "OPEN_DOWNLOADS_FOLDER" {
                    let dir = BrowserStorage::downloads_root_dir();
                    let _ = Command::new("explorer.exe").arg(dir).spawn();
                } else if cmd == "GRAB_PAGE_LINKS" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        pending_grabs.insert(tab.id);
                        let _ = tab.webview.evaluate_script(&page_call("GrabAllPageLinks", ""));
                    }
                } else if let Some(snap_payload) = cmd.strip_prefix("SNAP_WIN:") {
                    let parts: Vec<i32> = snap_payload.split('|').filter_map(|s| s.parse().ok()).collect();
                    if parts.len() == 4 {
                        engine_menu_open = false;
                        snap_window_to_fraction(&window, parts[0], parts[1], parts[2], parts[3]);
                        layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                    }
                } else if cmd == "PRINT_TO_PDF" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        if tab.url != "shunno://newtab" {
                            if let Some(wv) = tab.webview.get() {
                                print_tab_to_pdf(wv, &tab.title);
                            }
                        }
                    }
                } else if cmd == "CAPTURE_SCREENSHOT" {
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        if tab.url != "shunno://newtab" {
                            if let Some(wv) = tab.webview.get() {
                                capture_tab_screenshot_to_file(wv);
                            }
                        }
                    }
                } else if let Some(dir_str) = cmd.strip_prefix("SET_DOWNLOAD_DIR:") {
                    let trimmed = dir_str.trim();
                    if trimmed.is_empty() {
                        global_settings.custom_downloads_dir = None;
                    } else {
                        let _ = fs::create_dir_all(trimmed);
                        global_settings.custom_downloads_dir = Some(trimmed.to_string());
                    }
                    BrowserStorage::save_global_settings(&global_settings);
                } else if cmd == "EXPORT_DL_CSV" {
                    if let Ok(csv_path) = engine.export_history_csv() {
                        let _ = Command::new("explorer.exe")
                            .args(["/select,", &csv_path.to_string_lossy()])
                            .spawn();
                    }
                } else if cmd == "DUPLICATE_TAB" {
                    if let Some(src) = tabs.get(active_tab_idx) {
                        let dup_url = src.url.clone();
                        let dup_title = src.title.clone();
                        let dup_incog = src.incognito;
                        let dup_group = tab_group(src.id);
                        let host = extract_host(&dup_url);
                        let pol = site_policies.get(&host).cloned().unwrap_or_default();
                        let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                        if let Ok(wv) = create_tab_webview(&window, &mut web_context, tid, &dup_url, &pol, &global_settings, &ipc_token, proxy.clone(), dup_incog) {
                            let insert_at = (active_tab_idx + 1).min(tabs.len());
                            tabs.insert(insert_at, BrowserTab {
                                id: tid,
                                title: dup_title,
                                url: dup_url,
                                incognito: dup_incog,
                                pinned: false,
                                playing_audio: false,
                                muted: false,
                                reader_active: false,
                                sleeping: false,
                                last_active_secs: now_epoch_secs(),
                                zoom: pol.zoom,
                                low_memory: false,
                                past: Vec::new(),
                                webview: TabView(Some(wv)),
                            });
                            active_tab_idx = insert_at;
                            // A duplicate sits next to its source, so it joins the source's group.
                            set_tab_group(tid, dup_group);
                            layout_webviews(&window, &chrome_wv, &tabs, active_tab_idx, split_tab_idx, drawer_open, engine_menu_open, palette_open, is_fullscreen);
                        }
                    }
                } else if cmd == "CLEAR_COMPLETED_DL" || cmd == "CLEAR_FINISHED_DL" {
                    engine.clear_finished();
                } else if cmd == "DISMISS_DUP" {
                    duplicate_alert = None;
                } else if let Some((mode, url)) = cmd.strip_prefix("DUP_RENAME:").map(|u| ("RENAME", u)).or_else(|| cmd.strip_prefix("DUP_OVERWRITE:").map(|u| ("OVERWRITE", u))) {
                    let page = duplicate_alert.take().and_then(|t| t.referer);
                    let tab = tabs.get(active_tab_idx);
                    let private = tab.is_some_and(|t| t.incognito);
                    start_download(tab.and_then(|t| t.webview.get()), url.to_string(), global_settings.default_threads, page, private, mode, None, false, proxy.clone());
                } else if let Some((threads, delay_s, raw_urls)) = cmd
                    .strip_prefix("ENQUEUE_SCHED:")
                    .and_then(|p| {
                        let mut f = p.splitn(3, '|');
                        Some((f.next()?, f.next()?.parse::<u64>().ok().filter(|&d| d > 0), f.next()?))
                    })
                    .or_else(|| cmd.strip_prefix("ENQUEUE_DL:").and_then(|p| p.split_once('|')).map(|(t, u)| (t, None, u)))
                {
                    let threads = threads.parse::<usize>().unwrap_or(16);
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        // The box takes one address per line and patterns like track_[01-12].flac.
                        let urls = raw_urls.lines().map(str::trim).filter(|l| !l.is_empty()).flat_map(|l| expand_wildcard_range(l).unwrap_or_else(|| vec![l.to_string()]));
                        for url in urls {
                            // Media found on the page in front is fetched as from that page. An address the
                            // user typed or pasted has nothing to do with it, and its server is not told of it.
                            let page = sniffed_streams.iter().any(|s| s.tab_id == tab.id && s.url == url).then(|| tab.url.clone());
                            start_download(tab.webview.get(), url, threads, page, tab.incognito, "CHECK", delay_s, false, proxy.clone());
                        }
                    }
                } else if let Some(limit_str) = cmd.strip_prefix("SET_SPEED_LIMIT:") {
                    if let Ok(bps) = limit_str.parse::<u64>() {
                        global_settings.speed_limit_bps = bps;
                        engine.speed_limit_bps.store(bps, Ordering::SeqCst);
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                } else if let Some(payload) = cmd.strip_prefix("MUX_DASH:") {
                    if let (Some((v, a)), Some(tab)) = (payload.split_once('|'), tabs.get(active_tab_idx)) {
                        let (video, audio) = (v.trim().to_string(), a.trim().to_string());
                        let (eng, rt, title, private) = (engine.clone(), rt_handle.clone(), tab.title.clone(), tab.incognito);
                        let page = sniffed_streams.iter().any(|s| s.tab_id == tab.id && s.url == video).then(|| tab.url.clone());
                        let url = video.clone();
                        let start = move |cookie| eng.enqueue_dash_mux(&rt, video, audio, title, page, cookie, private);
                        match tab.webview.get() {
                            Some(v) => collect_cookie_header(v, &url, Box::new(start)),
                            None => start(None),
                        }
                    }
                } else if let Some(id_str) = cmd.strip_prefix("DL_PAUSE:") {
                    if let Ok(id) = id_str.parse::<u64>() {
                        let is_native = engine.task_kind(id).as_deref() == Some(downloader::KIND_NATIVE);
                        if is_native && native_op_call(id, "pause") {
                            engine.set_native_status(id, "PAUSED", None);
                        } else if !is_native {
                            engine.pause(id);
                        }
                    }
                } else if let Some(id_str) = cmd.strip_prefix("DL_RESUME:") {
                    if let Ok(id) = id_str.parse::<u64>() {
                        let is_native = engine.task_kind(id).as_deref() == Some(downloader::KIND_NATIVE);
                        if is_native && native_op_call(id, "resume") {
                            engine.set_native_status(id, "DOWNLOADING", None);
                        } else {
                            engine.resume_or_restart(&rt_handle, id, None);
                        }
                    }
                } else if let Some(payload) = cmd.strip_prefix("DL_FIX:") {
                    if let Some((id_str, new_url)) = payload.split_once('|') {
                        if let Ok(id) = id_str.parse::<u64>() {
                            native_op_call(id, "cancel");
                            engine.resume_or_restart(&rt_handle, id, Some(new_url.to_string()));
                        }
                    }
                } else if let Some(id_str) = cmd.strip_prefix("DL_DEL:") {
                    if let Ok(id) = id_str.parse::<u64>() {
                        native_op_call(id, "cancel");
                        engine.delete(id);
                    }
                } else if let Some(path) = cmd.strip_prefix("DL_OPEN:") {
                    // Open a finished download with its default app. Only files of a known, finished
                    // download; Windows still shows its Internet-file warning for marked files.
                    let known = engine
                        .tasks
                        .lock()
                        .map(|l| l.iter().any(|t| t.status == "COMPLETED" && t.saved_path.as_deref() == Some(path)))
                        .unwrap_or(false);
                    if known && std::path::Path::new(path).is_file() {
                        open_with_default_app(path);
                    } else if known {
                        let _ = chrome_wv.evaluate_script("window.askNotice && window.askNotice('File not found', 'That file is no longer where it was saved. It may have been moved or deleted.')");
                    }
                } else if let Some(path) = cmd.strip_prefix("DL_SHOW:") {
                    // Only reveal files that belong to a known download.
                    let known = engine
                        .tasks
                        .lock()
                        .map(|l| l.iter().any(|t| t.saved_path.as_deref() == Some(path)))
                        .unwrap_or(false);
                    if known && std::path::Path::new(path).exists() {
                        let _ = Command::new("explorer.exe").args(["/select,", path]).spawn();
                    }
                }

                push_chrome_state(
                    &window,
                    &chrome_wv,
                    &tabs,
                    active_tab_idx,
                    split_tab_idx,
                    &site_policies,
                    &global_settings,
                    blocked_count,
                    &sniffed_streams,
                    &bookmarks,
                    &history,
                    &duplicate_alert,
                    !closed_tabs.is_empty(),
                    find_current,
                    find_total,
                    site_data_cleared,
                    is_fullscreen,
                    &engine,
                );
            }

            _ => {}
        }
    });
}
