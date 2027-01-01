#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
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
mod translate;
mod ui_chrome;
mod userscripts;
mod tab_groups;
mod asking;
mod ext_host;
mod model;
mod fullscreen;
mod page_script;
mod tab_view;
mod dialogs;
mod engine_hooks;
mod page_rules;
mod window_frame;
mod layout;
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
use tab_groups::*;
use asking::*;
use ext_host::*;
use model::*;
use fullscreen::*;
use page_script::*;
use tab_view::*;
use dialogs::*;
use engine_hooks::*;
use page_rules::*;
use window_frame::*;
use layout::*;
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
/// "Shunno Browser" for the default profile, "Shunno Browser · Work" for others.
fn window_title_for_profile(list: &[state::Profile]) -> String {
    let me = state::profile_id();
    match list.iter().find(|p| p.id == me) {
        Some(p) if me != state::DEFAULT_PROFILE => format!("Shunno Browser \u{00b7} {}", p.name),
        _ => "Shunno Browser".to_string(),
    }
}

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

thread_local! {
    /// Which address each view (tab, Peek, Little Shunno) shows.
    static PLACES: std::cell::RefCell<HashMap<usize, state::Place>> = std::cell::RefCell::new(HashMap::new());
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
        // A list is rules the browser obeys: never taken over an unencrypted connection.
        .redirect(downloader::guarded_redirects())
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

/// DLLs asked for by name while the program runs come from Windows' own folder (and folders added
/// on purpose), never from the EXE's. The linker flag in build.rs covers only the ones linked in.
fn restrict_dll_folders() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetDefaultDllDirectories(flags: u32) -> i32;
        }
        const SYSTEM32: u32 = 0x800;
        const USER_DIRS: u32 = 0x400;
        unsafe {
            SetDefaultDllDirectories(SYSTEM32 | USER_DIRS);
        }
    }
}

fn main() -> wry::Result<()> {
    restrict_dll_folders();
    set_explicit_app_user_model_id();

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
    // Before anything slow, and beside it: no page opens until the filter lists are loaded.
    let lists = std::thread::spawn(|| blocker::global().load_cache());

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
    let mut backup_to_open: Option<std::sync::Arc<Vec<u8>>> = None;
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

    let mut window = frameless(WindowBuilder::new())
        .with_title(window_title_for_profile(&BrowserStorage::load_profiles()))
        .with_window_icon(load_embedded_window_icon())
        .with_inner_size(LogicalSize::new(1240.0, 780.0))
        .with_min_inner_size(LogicalSize::new(MIN_WINDOW_W, MIN_WINDOW_H))
        .build(&event_loop)
        .unwrap();

    let mut tries = 0;
    let mut chrome_wv = loop {
        let chrome_proxy = proxy.clone();
        #[allow(unused_mut)]
        let mut chrome_builder = WebViewBuilder::new_with_web_context(&mut web_context);
        #[cfg(windows)]
        {
            // Must match the tab web views' arguments: they share one WebView2 environment.
            use wry::WebViewBuilderExtWindows;
            chrome_builder = chrome_builder.with_browser_extensions_enabled(true).with_additional_browser_args(state::browser_args(global_settings.force_dark_pages));
        }
        let chrome_builder = lock_own_page(chrome_builder);
        let built = chrome_builder
            .with_bounds(Rect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: LogicalSize::new(1240.0, CHROME_BAR_HEIGHT).into(),
            })
            .with_transparent(true)
            .with_html(ui_chrome::chrome_html())
            .with_ipc_handler(move |req| {
                let _ = chrome_proxy.send_event(AppEvent::ChromeIpcW(1, req.body().clone()));
            })
            .build_as_child(&window);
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
            set_chrome_host(window.hwnd() as isize, host.0 as isize);
        }
        if SNAP_NATIVE.load(Ordering::Relaxed) {
            // Windows only offers Snap Layouts for windows that have a maximize box.
            use tao::platform::windows::WindowExtWindows;
            let h = windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _);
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
        let mut seen = 0;
        loop {
            tokio::time::sleep(Duration::from_millis(750)).await;
            sleep_ticks = sleep_ticks.wrapping_add(1);
            if sleep_ticks % 80 == 0 {
                let _ = ticker_proxy.send_event(AppEvent::SleepCheck);
            }
            ticker_engine.pump_scheduler(&ticker_rt);
            let (has_active_or_queued, mark) = ticker_engine
                .tasks
                .lock()
                .map(|l| {
                    let active = l.iter().any(|t| {
                        t.status == "DOWNLOADING" || t.status == "MUXING" || t.status == "QUEUED"
                    });
                    (active, downloader::list_mark(&l))
                })
                .unwrap_or((false, seen));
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
            // A small file can start and end between two looks: then only the list tells.
            if busy || was_busy || mark != seen {
                let _ = ticker_proxy.send_event(AppEvent::RefreshChrome);
            }
            was_busy = busy;
            seen = mark;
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
            let mut loading = tokio::task::spawn_blocking(move || lists.join().unwrap_or(false));
            let in_time = tokio::time::timeout(LISTS_WAIT, &mut loading).await;
            blocker::global().open_gate();
            let _ = px.send_event(AppEvent::RefreshChrome);
            let outdated = match in_time {
                Ok(r) => r,
                Err(_) => loading.await,
            };
            if outdated.unwrap_or(false) {
                let _ = tokio::task::spawn_blocking(|| blocker::global().rebuild()).await;
            }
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
            downloads_dir: BrowserStorage::downloads_dir_shown().to_string_lossy().into_owned(),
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
            downloads: downloader::for_toolbar(downloads),
            blocked: tabs.get(active_idx).map(|t| blocker::block_log().list(t.id)).unwrap_or_default(),
            paused_min: blocker::paused_seconds().div_ceil(60),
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
            let script = build_content_init_script(&SitePolicy::default(), &global_settings, &ipc_token);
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
                    install_content_guard(wv, id, &script, &user_js, Then::Nothing);
                }
            }
            PEEK.with(|p| {
                if let Some(p) = p.borrow().as_ref() {
                    if !is_ext(&p.webview) {
                        install_content_guard(&p.webview, p.id, &script, &user_js, Then::Nothing);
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
        // `global_settings` and `site_policies` have been replaced as a whole: put them to use and
        // keep them.
        macro_rules! use_new_settings {
            () => {{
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
                        apply_tab_zoom(wv, site_policies.get(&extract_host(&tab.url)).map_or(1.0, |p| p.zoom));
                    }
                    let _ = tab.webview.evaluate_script(&peek_js);
                }
                BrowserStorage::save_site_policies(&site_policies);
                BrowserStorage::save_global_settings(&global_settings);
                blocker::global().set_notice(String::new());
                apply_filter_change(&rt_handle, &proxy);
                state::bump_guard_generation();
                engine.pump_scheduler(&rt_handle);
                let _ = proxy.send_event(AppEvent::RefreshChrome);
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
                let mut wb = frameless(WindowBuilder::new())
                    .with_title(window_title_for_profile(&BrowserStorage::load_profiles()))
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
                        let mut cb = WebViewBuilder::new_with_web_context(&mut web_context);
                        #[cfg(windows)]
                        {
                            use wry::WebViewBuilderExtWindows;
                            cb = cb.with_browser_extensions_enabled(true).with_additional_browser_args(state::browser_args(FORCE_DARK_AT_START.load(Ordering::Relaxed)));
                        }
                        let cb = lock_own_page(cb);
                        let built = cb
                            .with_bounds(Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(size.width, CHROME_BAR_HEIGHT).into() })
                            .with_transparent(true)
                            .with_html(ui_chrome::chrome_html())
                            .with_ipc_handler(move |req| {
                                let _ = cp.send_event(AppEvent::ChromeIpcW(key, req.body().clone()));
                            })
                            .build_as_child(&nw);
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
                                        set_chrome_host(nw.hwnd() as isize, host.0 as isize);
                                    }
                                    if SNAP_NATIVE.load(Ordering::Relaxed) {
                                        let h = windows::Win32::Foundation::HWND(nw.hwnd() as isize as *mut _);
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
                        let _ = SetParent(host, Some(windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _)));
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
                #[cfg(windows)]
                {
                    open_waiting_pages();
                    let views = tabs.iter().chain(parked.iter().flat_map(|p| p.tabs.iter())).filter_map(|t| Some((t.id, t.webview.get()?)));
                    renew_scriptlets(views);
                }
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
                            let _ = Command::new(state::windows_program("explorer.exe")).arg(dir).spawn();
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
                        state::keep_zoom(&host, new_zoom);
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
                // A page event: it goes out with the others, at most every 60 ms.
                if !changed {
                    return;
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

            Event::UserEvent(AppEvent::TranslateSelection(source_tab, text)) => {
                let lang = translate::target(&global_settings.translate_to, &windows_language());
                let _ = proxy.send_event(AppEvent::NewWindowBlockedOrOpened(source_tab, translate::text_url(&text, lang)));
            }

            Event::UserEvent(AppEvent::BackupNote(title, text)) => {
                let _ = chrome_wv.evaluate_script(&format!("askNotice({}, {})", serde_json::json!(title), serde_json::json!(text)));
            }

            Event::UserEvent(AppEvent::BackupAllowed(password)) => {
                if let Some(path) = file_dialog(window_handle(&window), true, &backup_file_kind()) {
                    let vault = passwords::global().with(|v| (v.clone(), false));
                    let what = format!("{} and {}, your settings and filters", backup::count(vault.creds.len(), "password"), backup::count(bookmarks.len(), "bookmark"));
                    let b = backup::Backup {
                        app: APP_VERSION.trim_start_matches('v').to_string(),
                        created: now_epoch_secs(),
                        passwords: vault,
                        bookmarks: bookmarks.clone(),
                        settings: Some(global_settings.clone()),
                        sites: site_policies.clone(),
                        permissions: permissions::global().lock().map(|s| s.clone()).unwrap_or_default(),
                        filters: Some(blocker::load_settings()),
                        my_filters: blocker::user_rules_text(),
                        scripts: userscripts::script_texts(),
                    };
                    let px = proxy.clone();
                    rt_handle.spawn_blocking(move || {
                        // Read back before it is called a backup.
                        let made = backup::write(&b, &password).and_then(|bytes| {
                            state::write_atomic(&path, &bytes).map_err(|e| e.to_string())?;
                            let back = fs::read(&path).map_err(|e| e.to_string())?;
                            backup::read(&back, &password).map(|_| ())
                        });
                        let _ = px.send_event(match made {
                            Ok(()) => AppEvent::BackupNote("Backup saved", format!("It holds {what}. Keep the password: without it nobody can open the file, Shunno included.")),
                            Err(e) => AppEvent::BackupNote("No backup was made", e),
                        });
                    });
                }
            }

            Event::UserEvent(AppEvent::BackupOpened(Err(why))) => {
                let _ = chrome_wv.evaluate_script(&format!("window.__askBackupPassword({})", serde_json::json!(why)));
            }

            Event::UserEvent(AppEvent::BackupOpened(Ok(b))) => {
                backup_to_open = None;
                let b = *b;
                let mut trouble = String::new();
                let (added, updated) = passwords::global().with(|v| {
                    let n = backup::merge_passwords(v, b.passwords);
                    (n, true)
                });
                if let Some(e) = passwords::global().trouble() {
                    trouble = format!(" But: {e}");
                }
                let marks = backup::merge_bookmarks(&mut bookmarks, b.bookmarks);
                BrowserStorage::save_bookmarks(&bookmarks);
                if let Ok(mut store) = permissions::global().lock() {
                    store.add(b.permissions);
                    permissions::save(&store);
                }
                userscripts::add_scripts(&b.scripts);
                blocker::global().add_user_rules(&b.my_filters);
                if let Some(f) = b.filters {
                    blocker::global().use_choice(f);
                }
                if let Some(new) = b.settings {
                    let mut new = backup::fit_settings(new);
                    for h in &global_settings.approved_script_hashes {
                        if !new.approved_script_hashes.contains(h) {
                            new.approved_script_hashes.push(h.clone());
                        }
                    }
                    global_settings = new;
                    site_policies.extend(b.sites);
                }
                use_new_settings!();
                let renewed = if updated > 0 { format!(" {} changed to the newer one in the backup.", backup::count(updated, "password")) } else { String::new() };
                let text = format!(
                    "Added {} and {}.{renewed} Settings are as in the backup; DNS and the darkening of sites follow at the next start.{trouble}",
                    backup::count(added, "password"),
                    backup::count(marks, "bookmark"),
                );
                let _ = proxy.send_event(AppEvent::BackupNote("Backup restored", text));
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
                let mut bar_builder = WebViewBuilder::new_with_web_context(&mut web_context);
                #[cfg(windows)]
                {
                    use wry::WebViewBuilderExtWindows;
                    bar_builder = bar_builder
                        .with_browser_extensions_enabled(true)
                        .with_additional_browser_args(state::browser_args(FORCE_DARK_AT_START.load(Ordering::Relaxed)))
                        .with_theme(page_theme(global_settings.full_dark_mode));
                }
                let bar_builder = lock_own_page(bar_builder);
                let bar = match bar_builder
                    .with_bounds(Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(980.0, LITTLE_BAR_H).into() })
                    .with_html(little::BAR_HTML)
                    .with_ipc_handler(move |req| {
                        let _ = lproxy.send_event(AppEvent::LittleIpc(req.body().clone()));
                    })
                    .build_as_child(&lw)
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
                                let _ = SetParent(host, Some(windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _)));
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
                } else {
                    // The tabs must not be lost: they join this window.
                    for t in list {
                        let zoom = site_policies.get(&extract_host(&t.url)).map(|p| p.zoom).unwrap_or(1.0);
                        let tid = next_tab_id.fetch_add(1, Ordering::SeqCst);
                        set_tab_group(tid, t.group);
                        tabs.push(restored_tab(tid, t, zoom));
                    }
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
                    EnqueueOutcome::Started => {
                        duplicate_alert = None;
                        had_active_downloads |= delay_secs.is_none();
                    }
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
                            state::keep_zoom(&host, tab.zoom);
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
                        "gpc" => {
                            global_settings.gpc = !global_settings.gpc;
                        }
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
                    // Per-site settings (switches and zoom) are settings too.
                    site_policies.clear();
                    blocker::global().reset_settings();
                    use_new_settings!();
                } else if let Some(password) = cmd.strip_prefix("BACKUP_SAVE:") {
                    // The file will hold every password: Windows Hello first, as for showing one.
                    let password = password.to_string();
                    if passwords::global().is_unlocked() || passwords::global().with(|v| (v.creds.is_empty(), false)) {
                        let _ = proxy.send_event(AppEvent::BackupAllowed(password));
                    } else {
                        let (hwnd, px) = (window_handle(&window), proxy.clone());
                        std::thread::spawn(move || {
                            let _ = px.send_event(match passwords::verify_user(hwnd, "Shunno Browser wants to put your saved passwords into a backup.") {
                                passwords::HelloResult::Denied => AppEvent::BackupNote("No backup was made", "Windows Hello did not confirm that it is you.".into()),
                                _ => AppEvent::BackupAllowed(password),
                            });
                        });
                    }
                } else if cmd == "BACKUP_OPEN" {
                    if let Some(path) = file_dialog(window_handle(&window), false, &backup_file_kind()) {
                        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        match fs::read(&path).ok().filter(|b| size <= backup::MAX_FILE && backup::is_backup(b)) {
                            Some(bytes) => {
                                backup_to_open = Some(std::sync::Arc::new(bytes));
                                let _ = chrome_wv.evaluate_script("window.__askBackupPassword('')");
                            }
                            None => {
                                let _ = proxy.send_event(AppEvent::BackupNote("Nothing was restored", "This is not a Shunno backup file, or it cannot be read.".into()));
                            }
                        }
                    }
                } else if let Some(password) = cmd.strip_prefix("BACKUP_RESTORE:") {
                    if let Some(bytes) = backup_to_open.clone() {
                        let (password, px) = (password.to_string(), proxy.clone());
                        rt_handle.spawn_blocking(move || {
                            let _ = px.send_event(AppEvent::BackupOpened(backup::read(&bytes, &password).map(Box::new)));
                        });
                    }
                } else if cmd == "BACKUP_FORGET" {
                    backup_to_open = None;
                } else if cmd == "TRANSLATE" || cmd == "TRANSLATE:ok" {
                    if cmd.ends_with(":ok") && !global_settings.translate_ok {
                        global_settings.translate_ok = true;
                        BrowserStorage::save_global_settings(&global_settings);
                    }
                    if let Some(tab) = tabs.get(active_tab_idx) {
                        let lang = translate::target(&global_settings.translate_to, &windows_language());
                        if let Some(to) = translate::original_of(&tab.url).or_else(|| translate::page_url(&tab.url, lang)) {
                            let _ = proxy.send_event(AppEvent::ChromeIpc(format!("NAV:{to}")));
                        }
                    }
                } else if let Some(lang) = cmd.strip_prefix("SET_TRANSLATE_TO:") {
                    if lang == "system" || translate::is_lang(lang) {
                        global_settings.translate_to = lang.to_string();
                        BrowserStorage::save_global_settings(&global_settings);
                    }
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
                } else if let Some(host) = cmd.strip_prefix("BLOCKED_ALLOW:") {
                    let page = tabs.get(active_tab_idx).map(|t| extract_host(&t.url)).unwrap_or_default();
                    if let Some(rule) = blocker::allow_rule(host, &page) {
                        blocker::global().add_user_rules(&rule);
                        apply_filter_change(&rt_handle, &proxy);
                        MENU_NOTE.with(|n| *n.borrow_mut() = format!("Allowed {host} on this site. Reload the page."));
                    }
                } else if cmd == "BLOCK_PAUSE" {
                    // Again ends it early.
                    let on = blocker::paused_seconds() == 0;
                    blocker::pause_for(if on { 15 * 60 } else { 0 });
                    if let Some(wv) = tabs.get(active_tab_idx).and_then(|t| t.webview.get()) {
                        go(wv, Go::Reload);
                    }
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
                    let hwnd = window_handle(&window);
                    let save = cmd == "FILTERS_EXPORT";
                    let kind = FileKind { label: "Filter rules", ext: "txt", name: "shunno-my-filters.txt".into(), save: "Export My Filters", open: "Import Filter Rules" };
                    if let Some(path) = file_dialog(hwnd, save, &kind) {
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
                            let hwnd = window_handle(&window);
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
                    let hwnd = window_handle(&window);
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
                        // A private tab leaves no name on the disk.
                        if tab.incognito {
                            state::keep_off_disk(&host, site_policies.get(&host).cloned());
                        } else {
                            state::keep_on_disk(&host);
                        }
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
                        let h = windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _);
                        window_shape::set_dim(h, v, is_fullscreen_hwnd(h.0 as isize));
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
                                let h = windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _);
                                window_shape::set_colors(h, colorref(f[4]), None, is_fullscreen_hwnd(h.0 as isize));
                                if fade_ms > 0 {
                                    unsafe {
                                        let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(
                                            Some(windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _)),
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
                                    if let Some(r) = max_button_client_rect(windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _)) {
                                        unsafe {
                                            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(windows::Win32::Foundation::HWND(window.hwnd() as isize as *mut _)), Some(&r), false);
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
                    match BrowserStorage::export_portable_txt_bookmarks(&bookmarks) {
                        Ok(path) => {
                            let _ = Command::new(state::windows_program("explorer.exe")).args(["/select,", &path.to_string_lossy()]).spawn();
                        }
                        Err(e) => MENU_NOTE.with(|n| *n.borrow_mut() = format!("Bookmarks were not exported: {e}")),
                    }
                } else if cmd == "IMPORT_TXT_BOOKMARKS" {
                    // The user picks the file: one with an expected name could be a download.
                    let kind = FileKind { label: "Bookmarks, title | address", ext: "txt", name: "shunno_bookmarks.txt".into(), save: "Export Bookmarks", open: "Import Bookmarks" };
                    if let Some(file) = file_dialog(window_handle(&window), false, &kind) {
                        let added = BrowserStorage::import_portable_txt_bookmarks(&file, &mut bookmarks);
                        MENU_NOTE.with(|n| *n.borrow_mut() = format!("Bookmarks added: {added}"));
                    }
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
                    closed_tabs.clear();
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
                    let _ = Command::new(state::windows_program("explorer.exe")).arg(dir).spawn();
                } else if cmd == "OPEN_BIN_FOLDER" {
                    let dir = BrowserStorage::ffmpeg_bin_dir();
                    let _ = Command::new(state::windows_program("explorer.exe")).arg(dir).spawn();
                } else if cmd == "OPEN_DOWNLOADS_FOLDER" {
                    let dir = BrowserStorage::downloads_root_dir();
                    let _ = Command::new(state::windows_program("explorer.exe")).arg(dir).spawn();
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
                } else if cmd == "CHOOSE_DOWNLOAD_DIR" {
                    if let Some(dir) = folder_dialog(window_handle(&window), "Choose the folder for downloads", &BrowserStorage::downloads_dir_shown()) {
                        match downloader::can_save_in(&dir) {
                            Ok(()) => {
                                global_settings.custom_downloads_dir = Some(dir.to_string_lossy().into_owned());
                                BrowserStorage::save_global_settings(&global_settings);
                            }
                            Err(e) => {
                                let _ = proxy.send_event(AppEvent::BackupNote("This folder cannot be used", format!("Windows does not let Shunno save files there ({e}). Downloads still go to the folder from before.")));
                            }
                        }
                    }
                } else if cmd == "RESET_DOWNLOAD_DIR" {
                    global_settings.custom_downloads_dir = None;
                    BrowserStorage::save_global_settings(&global_settings);
                } else if cmd == "EXPORT_DL_CSV" {
                    match engine.export_history_csv() {
                        Ok(csv_path) => {
                            let _ = Command::new(state::windows_program("explorer.exe"))
                                .args(["/select,", &csv_path.to_string_lossy()])
                                .spawn();
                        }
                        Err(e) => MENU_NOTE.with(|n| *n.borrow_mut() = format!("The list was not exported: {e}")),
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
                        let _ = Command::new(state::windows_program("explorer.exe")).args(["/select,", path]).spawn();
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
