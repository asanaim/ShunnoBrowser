//! What the event loop works with: its events, tabs and windows, and what the toolbar is told.

use super::*;

pub(crate) enum AppEvent {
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
    /// Right-click → Translate the selected text (tab id, text).
    TranslateSelection(usize, String),
    /// Windows Hello has let the user make a backup, locked with this password.
    BackupAllowed(String),
    /// A backup was opened with its password, or why not.
    BackupOpened(Result<Box<backup::Backup>, String>),
    /// What became of a backup: a title and a sentence.
    BackupNote(&'static str, String),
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

pub(crate) struct BrowserTab {
    pub(crate) id: usize,
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) incognito: bool,
    pub(crate) pinned: bool,
    pub(crate) playing_audio: bool,
    pub(crate) muted: bool,
    pub(crate) reader_active: bool,
    pub(crate) sleeping: bool,
    pub(crate) last_active_secs: u64,
    pub(crate) zoom: f64,
    /// Told to use little memory while out of sight.
    pub(crate) low_memory: bool,
    /// Pages before the ones in the web view's own history: that history ends when a tab is unloaded.
    pub(crate) past: Vec<String>,
    pub(crate) webview: TabView,
}

/// A tab's web view, or none while the tab is unloaded. The calls below do nothing then.
pub(crate) struct TabView(pub(crate) Option<WebView>);

impl TabView {
    pub(crate) fn get(&self) -> Option<&WebView> {
        self.0.as_ref()
    }
    pub(crate) fn evaluate_script(&self, js: &str) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.evaluate_script(js))
    }
    pub(crate) fn load_url(&self, url: &str) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.load_url(url))
    }
    pub(crate) fn set_visible(&self, on: bool) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.set_visible(on))
    }
    pub(crate) fn set_bounds(&self, b: Rect) -> wry::Result<()> {
        self.0.as_ref().map_or(Ok(()), |w| w.set_bounds(b))
    }
    pub(crate) fn url(&self) -> wry::Result<String> {
        self.0.as_ref().map_or(Ok(String::new()), |w| w.url())
    }
}

/// A tab of the last session. Its page is loaded when the tab is first shown, so a session of forty
/// tabs starts as fast as one.
pub(crate) fn restored_tab(id: usize, t: SavedTab, zoom: f64) -> BrowserTab {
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
pub(crate) struct ParkedWindow {
    pub(crate) key: u64,
    // Fields drop in this order: web views before the window that hosts them.
    pub(crate) peek: Option<Peek>,
    pub(crate) tabs: Vec<BrowserTab>,
    pub(crate) chrome_wv: WebView,
    pub(crate) window: Window,
    pub(crate) active_tab_idx: usize,
    pub(crate) split_tab_idx: Option<usize>,
    pub(crate) drawer_open: bool,
    pub(crate) engine_menu_open: bool,
    pub(crate) palette_open: bool,
    pub(crate) is_fullscreen: bool,
    pub(crate) find_current: usize,
    pub(crate) find_total: usize,
    pub(crate) site_data_cleared: bool,
    pub(crate) chrome_last_h: f64,
    /// Per window: a sheet open in one window must not stretch another window's toolbar view,
    /// and each window measures its own toolbar height.
    pub(crate) sheet_open: bool,
    pub(crate) chrome_bar_h: f64,
    pub(crate) peek_rect: [f64; 4],
    pub(crate) tab_flow: TabFlow,
    pub(crate) page_fs: PageFs,
}

/// A page that fills the screen (a video's own button, not F11).
#[derive(Clone, Copy, Default)]
pub(crate) struct PageFs {
    pub(crate) tab: Option<usize>,
    /// It was the right half of a split; the halves were exchanged for it.
    pub(crate) swapped: bool,
    /// The window was full screen before (F11), and stays so afterwards.
    pub(crate) by_f11: bool,
    pub(crate) note: Note,
    /// Counts the notices, so that an old timer does not end a new one.
    pub(crate) turn: u32,
}

/// Which tab an event is about, if any (to route it to that tab's window).
pub(crate) fn event_tab_id(e: &AppEvent) -> Option<usize> {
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
        | AppEvent::TranslateSelection(t, _)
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
pub(crate) struct WindowView {
    pub(crate) key: u64,
    pub(crate) title: String,
}

thread_local! {
    pub(crate) static OTHER_WINDOWS: std::cell::RefCell<Vec<WindowView>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Tab ids living in the other windows (so groups and permission requests there stay alive).
    pub(crate) static OTHER_TAB_IDS: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    pub(crate) static WINDOW_KEY: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    /// Saved windows not yet rebuilt at startup.
    pub(crate) static RESTORES_PENDING: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Serialize)]
pub(crate) struct SniffedStreamItem {
    pub(crate) url: String,
    pub(crate) name: String,
    pub(crate) size_label: String,
    /// Shown only while this tab is in front: another tab's (or a private tab's) media is not its.
    #[serde(skip)]
    pub(crate) tab_id: usize,
}

#[derive(Serialize)]
pub(crate) struct TabSummary {
    pub(crate) id: usize,
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) incognito: bool,
    pub(crate) pinned: bool,
    pub(crate) playing_audio: bool,
    pub(crate) muted: bool,
    pub(crate) sleeping: bool,
    pub(crate) group: Option<u32>,
    /// PNG data URL of the site's icon; empty when there is none (the strip draws a letter tile).
    pub(crate) favicon: String,
}

#[derive(Serialize)]
pub(crate) struct ChromeSnapshot {
    pub(crate) version: &'static str,
    pub(crate) ffmpeg_available: bool,
    pub(crate) ffmpeg_status: String,
    pub(crate) ytdlp_status: String,
    pub(crate) adblock_status: String,
    pub(crate) filters: blocker::FiltersView,
    /// "", "uptodate", "available", "ready", "failed"
    pub(crate) update_kind: String,
    pub(crate) update_label: String,
    pub(crate) is_fullscreen: bool,
    pub(crate) is_maximized: bool,
    pub(crate) import_sources: Vec<importer::ImportSource>,
    pub(crate) menu_note: String,
    pub(crate) peek: Option<PeekView>,
    pub(crate) pw_offer: Option<passwords::Offer>,
    pub(crate) passwords: Vec<passwords::CredentialView>,
    pub(crate) pw_status: String,
    pub(crate) pw_csv_pending: bool,
    pub(crate) force_dark_active: bool,
    /// The folder downloads go to, as shown in Settings.
    pub(crate) downloads_dir: String,
    /// The DNS choice differs from the one the running engine started with.
    pub(crate) dns_pending: bool,
    pub(crate) snap_native: bool,
    pub(crate) perm_prompt: Option<permissions::PromptView>,
    pub(crate) tab_groups: Vec<state::TabGroup>,
    pub(crate) window_key: u64,
    pub(crate) extensions: Vec<extensions::Entry>,
    pub(crate) ext_notice: Option<String>,
    pub(crate) other_windows: Vec<WindowView>,
    pub(crate) name_group: Option<u32>,
    pub(crate) permissions: Vec<permissions::Entry>,
    pub(crate) active_reader_available: bool,
    pub(crate) import_status: String,
    pub(crate) has_closed_tabs: bool,
    pub(crate) find_current: usize,
    pub(crate) find_total: usize,
    pub(crate) tabs: Vec<TabSummary>,
    pub(crate) active_tab: usize,
    pub(crate) split_tab: Option<usize>,
    pub(crate) active_url: String,
    pub(crate) active_host: String,
    /// The registered part of `active_host`, which the address bar stresses.
    pub(crate) active_site: String,
    /// Not encrypted, or its certificate is wrong.
    pub(crate) insecure: bool,
    pub(crate) loading: bool,
    pub(crate) can_back: bool,
    pub(crate) can_forward: bool,
    pub(crate) active_zoom: f64,
    pub(crate) active_reader: bool,
    pub(crate) site_data_cleared: bool,
    pub(crate) site: SitePolicy,
    pub(crate) global: GlobalSettings,
    pub(crate) blocked_count: usize,
    /// Hosts blocked on the active tab's page, and how often.
    pub(crate) blocked: Vec<(String, u32)>,
    /// Minutes left of a pause of the filter lists; 0: they are on.
    pub(crate) paused_min: u64,
    pub(crate) streams: Vec<SniffedStreamItem>,
    /// None: unchanged since this toolbar last received them.
    pub(crate) bookmarks: Option<Vec<BookmarkEntry>>,
    pub(crate) history: Option<Vec<HistoryEntry>>,
    pub(crate) userscripts: Vec<UserScriptInfo>,
    pub(crate) duplicate_alert: Option<DownloadTask>,
    pub(crate) downloads: Vec<DownloadTask>,
}
