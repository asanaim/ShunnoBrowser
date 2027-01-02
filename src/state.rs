use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

/// Stored history entries (newest first).
pub const HISTORY_CAP: usize = 5000;
/// The same page reported again within this time is the same visit.
const SAME_VISIT_SECS: u64 = 1800;

pub const APP_VERSION: &str = "v2.62.0";

/// Build a `Command` that never flashes a console window (this is a GUI subsystem app).
pub fn hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Where a tool of Windows itself is. Never started by a bare name: that looks in the EXE's own
/// folder first, and the EXE may well run from the folder downloads land in.
pub fn windows_program_in(windows: &std::path::Path, name: &str) -> PathBuf {
    if name.eq_ignore_ascii_case("explorer.exe") {
        windows.join(name)
    } else {
        windows.join("System32").join(name)
    }
}

pub fn windows_program(name: &str) -> PathBuf {
    windows_program_in(&windows_dir(), name)
}

#[cfg(windows)]
fn windows_dir() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetWindowsDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buf = [0u16; 260];
    let n = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return PathBuf::from(r"C:\Windows");
    }
    PathBuf::from(std::ffi::OsString::from_wide(&buf[..n]))
}

#[cfg(not(windows))]
fn windows_dir() -> PathBuf {
    PathBuf::from("/windows")
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchEngine {
    pub name: String,
    pub query_url: String,
}

fn default_site_zoom() -> f64 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SitePolicy {
    pub adblock: bool,
    pub js_enabled: bool,
    pub images_enabled: bool,
    /// Request the mobile version of the site (real HTTP User-Agent). Replaces the old
    /// desktop_ua switch, which only spoofed navigator.userAgent and did nothing on desktop.
    #[serde(default)]
    pub mobile_ua: bool,
    pub auto_reject_cookies: bool,
    /// Fingerprinting protection (per-site farbling of canvas, WebGL, audio, CPU count).
    #[serde(default = "default_true")]
    pub fp_protect: bool,
    #[serde(default = "default_site_zoom")]
    pub zoom: f64,
}

/// Copy of the per-site policies, readable from WebView2 event handlers (navigation starting,
/// document created) that have no access to the event loop's map.
static POLICY_MIRROR: std::sync::Mutex<Option<HashMap<String, SitePolicy>>> = std::sync::Mutex::new(None);

pub fn set_policy_mirror(map: &HashMap<String, SitePolicy>) {
    if let Ok(mut m) = POLICY_MIRROR.lock() {
        *m = Some(map.clone());
    }
    bump_guard_generation();
}

static GPC_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// For the request handler, which has no settings at hand.
pub fn gpc_on() -> bool {
    GPC_ON.load(std::sync::atomic::Ordering::Relaxed)
}

/// Sites changed in a private tab: what each had before (None: nothing of its own).
static PRIVATE_BEFORE: std::sync::Mutex<std::collections::BTreeMap<String, Option<SitePolicy>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn private_before() -> HashMap<String, Option<SitePolicy>> {
    PRIVATE_BEFORE.lock().map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default()
}

/// A change made in a private tab lasts for this run only.
pub fn keep_off_disk(host: &str, before: Option<SitePolicy>) {
    if let Ok(mut m) = PRIVATE_BEFORE.lock() {
        m.entry(host.to_string()).or_insert(before);
    }
}

/// A change made in a normal tab is kept, whatever a private tab did before.
pub fn keep_on_disk(host: &str) {
    if let Ok(mut m) = PRIVATE_BEFORE.lock() {
        m.remove(host);
    }
}

/// Zoom chosen in a normal tab is kept, on top of what the site had before a private tab.
pub fn keep_zoom(host: &str, zoom: f64) {
    if let Ok(mut m) = PRIVATE_BEFORE.lock() {
        if let Some(before) = m.get_mut(host) {
            before.get_or_insert_with(SitePolicy::default).zoom = zoom;
        }
    }
}

/// The site settings as they are written: without what was changed in private tabs.
pub fn policies_for_disk(now: &HashMap<String, SitePolicy>, before: &HashMap<String, Option<SitePolicy>>) -> HashMap<String, SitePolicy> {
    let mut out = now.clone();
    for (host, old) in before {
        match old {
            Some(p) => out.insert(host.clone(), p.clone()),
            None => out.remove(host),
        };
    }
    out
}

/// Changes whenever something baked into the page script changes (site policies, settings), so
/// the event loop can re-install the script in tabs that are already open.
static GUARD_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn bump_guard_generation() {
    GUARD_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

pub fn guard_generation() -> u64 {
    GUARD_GEN.load(std::sync::atomic::Ordering::SeqCst)
}

/// The policy for a page host (exact host, lower case, as `extract_host` gives it).
pub fn site_policy_for(host: &str) -> SitePolicy {
    POLICY_MIRROR
        .lock()
        .ok()
        .and_then(|m| m.as_ref().and_then(|m| m.get(host).cloned()))
        .unwrap_or_default()
}

/// The page-script flags of a policy, in the order content_guard.js reads them:
/// [adblock, auto_reject_cookies, images_disabled, fp_protect].
pub fn page_flags(p: &SitePolicy) -> [bool; 4] {
    [p.adblock, p.auto_reject_cookies, !p.images_enabled, p.fp_protect]
}

/// JSON object host -> page flags, for hosts whose flags differ from the defaults. The content
/// script picks its entry by the top-level page's host, so one injected script serves every site
/// a tab visits (it is installed once, when the tab is created).
pub fn page_policy_table_json() -> String {
    let default = page_flags(&SitePolicy::default());
    let table: std::collections::BTreeMap<String, [bool; 4]> = POLICY_MIRROR
        .lock()
        .ok()
        .and_then(|m| m.clone())
        .unwrap_or_default()
        .iter()
        .map(|(h, p)| (h.clone(), page_flags(p)))
        .filter(|(h, f)| !h.is_empty() && *f != default)
        .collect();
    serde_json::to_string(&table).unwrap_or_else(|_| "{}".to_string())
}

impl Default for SitePolicy {
    fn default() -> Self {
        Self {
            adblock: true,
            js_enabled: true,
            images_enabled: true,
            mobile_ua: false,
            auto_reject_cookies: true,
            fp_protect: true,
            zoom: 1.0,
        }
    }
}

/// Safari's model: the "Favorites" folder is what the Favorites bar and the New Tab page show.
pub const FAVORITES: &str = "Favorites";

fn default_bookmark_folder() -> String {
    FAVORITES.to_string()
}

/// One-time move to the Favorites model: the old default folder "General" becomes Favorites and
/// the New Tab shortcuts become Favorites bookmarks (one place for both, as in Safari).
pub fn migrate_to_favorites(bookmarks: &mut Vec<BookmarkEntry>, shortcuts: &[QuickShortcut], now: u64) {
    for b in bookmarks.iter_mut() {
        if b.folder.trim().is_empty() || b.folder == "General" {
            b.folder = FAVORITES.to_string();
        }
    }
    for (i, sc) in shortcuts.iter().enumerate() {
        let url = sc.url.trim();
        if url.is_empty() || bookmarks.iter().any(|b| b.url == url) {
            continue;
        }
        bookmarks.push(BookmarkEntry { title: sc.title.trim().to_string(), url: url.to_string(), folder: FAVORITES.to_string(), created_at: now + i as u64 });
    }
}

/// Add a bookmark or change the one at `orig_url`: Add Bookmark, Edit Bookmark, the Library's Edit.
/// New bookmarks go to the end, so Favorites keep the order they were added in.
pub fn save_bookmark(bookmarks: &mut Vec<BookmarkEntry>, orig_url: &str, url: &str, title: &str, folder: &str, now: u64) -> bool {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file:///")) || url.len() > 8192 {
        return false;
    }
    let title: String = if title.trim().is_empty() { url.to_string() } else { title.trim().chars().take(300).collect() };
    let folder: String = {
        let f: String = folder.trim().chars().filter(|c| !c.is_control()).take(60).collect();
        if f.is_empty() { FAVORITES.to_string() } else { f }
    };
    let at = bookmarks.iter().position(|b| b.url == orig_url).or_else(|| bookmarks.iter().position(|b| b.url == url));
    match at {
        Some(i) => {
            bookmarks[i].title = title;
            bookmarks[i].url = url.to_string();
            bookmarks[i].folder = folder;
            // Editing an address onto one that is already bookmarked: keep one entry.
            let keep = i;
            let mut idx = 0;
            bookmarks.retain(|b| {
                let dup = idx != keep && b.url == url;
                idx += 1;
                !dup
            });
        }
        None => bookmarks.push(BookmarkEntry { title, url: url.to_string(), folder, created_at: now }),
    }
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub title: String,
    pub url: String,
    #[serde(default = "default_bookmark_folder")]
    pub folder: String,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub title: String,
    pub url: String,
    pub visited_at: u64,
}

/// Notes a page in History, newest first. A page reports itself more than once while it loads
/// (address, then title, then a better title): that is one visit, updated in place.
pub fn note_visit(history: &mut Vec<HistoryEntry>, url: &str, title: &str, now: u64) {
    // An address can be 2 MB long, and a page can change it as often as it likes.
    if url.len() > 8_192 {
        return;
    }
    if let Some(h) = history.first_mut().filter(|h| h.url == url && now.saturating_sub(h.visited_at) <= SAME_VISIT_SECS) {
        if !title.is_empty() {
            h.title = title.to_string();
        }
        return;
    }
    let title = if title.is_empty() { url } else { title };
    history.insert(0, HistoryEntry { title: title.to_string(), url: url.to_string(), visited_at: now });
    history.truncate(HISTORY_CAP);
}

/// `failed`: the engine's own page about an address that did not load.
pub fn belongs_in_history(url: &str, private: bool, failed: bool) -> bool {
    !private && !failed && ["https://", "http://", "file:"].iter().any(|s| url.starts_with(s))
}

/// Versions before 2.56 wrote a visit several times. Newest first: the newest of a run stays.
pub fn join_repeats(history: &mut Vec<HistoryEntry>) {
    history.dedup_by(|older, kept| older.url == kept.url && kept.visited_at.saturating_sub(older.visited_at) <= SAME_VISIT_SECS);
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedTab {
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// The tab in front in its window.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub active: bool,
    /// Tab group id (see tab_groups.json), if the tab was in a group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
    /// Window the tab was in (0 = first window).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub window: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// Which address a tab shows: the one of the page on screen, as the engine gives it. Where a page
/// only starts to go does not count. Its content stays on screen meanwhile, so it could pose as any
/// site, and what comes may be a download. Where the *user* asks to go is shown at once, until that
/// page is there, its loading has ended, or something else loads instead.
#[derive(Default)]
pub struct Place {
    /// The user has asked for a page that is not there yet; its address is what the tab shows.
    ahead: bool,
    /// Nothing came of that: the page on screen is the one from before.
    back: bool,
    /// Requests of Shunno (typed, bookmark, warning ...) that the engine has not started yet.
    sent: u32,
    /// The newest navigation; None from the user's request until the engine starts one.
    latest: Option<u64>,
    /// `latest` is a request of Shunno.
    own: bool,
    /// The navigation that brought the document on screen.
    arrived: Option<u64>,
    /// What that document is, should the engine call it about:blank.
    blank: Blank,
    /// The address the next request of Shunno is a warning about.
    warn: Option<String>,
    /// Shunno has drawn its warning about this address into the engine's error page.
    over: Option<String>,
    /// A window that a page opened (window.open): that page can write in it while it is empty.
    pub of_page: bool,
    pub loading: bool,
    /// On screen is the engine's page about an address that did not load.
    pub failed: bool,
    /// The site whose zoom the view has.
    site: String,
}

/// The tab the user was in when a tab opened in front. Closing that one leads back there, until he goes
/// to another tab by himself (as in Chrome).
#[derive(Default)]
pub struct CameFrom(HashMap<usize, usize>);

impl CameFrom {
    pub fn opened(&mut self, tab: usize, from: Option<usize>) {
        if let Some(from) = from {
            self.0.insert(tab, from);
        }
    }

    pub fn switched(&mut self) {
        self.0.clear();
    }

    /// `tab` closes: where to go if it was in front. Tabs opened from it lead where it would have led.
    pub fn closed(&mut self, tab: usize) -> Option<usize> {
        let to = self.0.remove(&tab);
        match to {
            Some(to) => self.0.values_mut().filter(|v| **v == tab).for_each(|v| *v = to),
            None => self.0.retain(|_, v| *v != tab),
        }
        to
    }
}

#[derive(Default)]
enum Blank {
    /// A page's own.
    #[default]
    Page,
    NewTab,
    /// Shunno's warning about this address without encryption.
    Warning(String),
}

impl Place {
    /// The user asks for another page.
    pub fn ahead(&mut self) {
        self.ahead = true;
        self.latest = None;
        self.loading = true;
    }

    fn go_back(&mut self) {
        self.back |= self.ahead;
        self.ahead = false;
    }

    /// The tab shows the page from before again: its title is due, too. Says so once.
    pub fn went_back(&mut self) -> bool {
        std::mem::take(&mut self.back)
    }

    /// Shunno tells the engine to open something.
    pub fn sent(&mut self) {
        self.sent += 1;
    }

    /// ... its warning about `address`.
    pub fn warn(&mut self, address: &str) {
        self.warn = Some(address.to_string());
        self.sent();
    }

    /// Its warning about `address` covers the page on screen.
    pub fn covers(&mut self, address: &str) {
        self.over = Some(address.to_string());
    }

    /// Is the page on screen Shunno's warning?
    pub fn is_warning(&self) -> bool {
        self.over.is_some() || matches!(self.blank, Blank::Warning(_))
    }

    /// A navigation starts. `by_user`: a click, or a request of Shunno (WebView2's IsUserInitiated).
    /// `stopped`: by Shunno, which asks for the secure address instead.
    pub fn starts(&mut self, id: u64, by_user: bool, stopped: bool) {
        if self.latest == Some(id) {
            return; // redirected
        }
        let own = by_user && self.sent > 0;
        if own {
            self.sent -= 1;
        } else {
            self.go_back();
        }
        if !stopped {
            self.latest = Some(id);
            self.own = own;
            self.loading = true;
        }
    }

    /// Nothing came of the user's request within the time it takes (the page asked "Leave?" and the
    /// user stayed). True if there was one.
    pub fn not_started(&mut self) -> bool {
        let waiting = self.ahead && self.latest.is_none();
        if waiting {
            self.go_back();
            (self.loading, self.sent) = (false, 0);
        }
        waiting
    }

    /// A new document is on screen: by navigation `id`, or by the newest.
    pub fn arrives(&mut self, id: Option<u64>) {
        if self.latest.is_none() || id.is_some_and(|i| Some(i) != self.latest) {
            self.over = None;
            self.blank = Blank::Page; // of an older navigation, just before what the user asked for
            return;
        }
        if self.arrived != self.latest {
            self.arrived = self.latest;
            (self.ahead, self.back) = (false, false);
            self.over = None;
            self.blank = if self.own { self.warn.take().map_or(Blank::NewTab, Blank::Warning) } else { Blank::Page };
        }
    }

    /// The address has changed within the same document.
    pub fn moved(&mut self) {
        if self.sent > 0 {
            // The user asked for a place on this page: no navigation starts for that.
            self.go_back();
            (self.loading, self.sent) = (false, 0);
        }
    }

    pub fn ends(&mut self, id: u64) {
        if self.latest == Some(id) {
            self.go_back();
            self.loading = false;
        }
    }

    /// Is this another site than the one before it on screen?
    pub fn new_site(&mut self, host: &str) -> bool {
        let new = self.site != host;
        if new {
            self.site = host.to_string();
        }
        new
    }

    /// The address to show, given the engine's (`source`). None: the one the user asked for stays.
    pub fn address(&self, source: &str) -> Option<String> {
        if self.ahead {
            return None;
        }
        if let Some(a) = &self.over {
            return Some(a.clone());
        }
        if !source.is_empty() && source != "about:blank" {
            return Some(source.to_string());
        }
        Some(match &self.blank {
            Blank::Warning(a) => a.clone(),
            Blank::Page if self.of_page => "about:blank".to_string(),
            _ => "shunno://newtab".to_string(),
        })
    }
}

/// Which of a window's saved tabs was in front.
pub fn front_tab(tabs: &[SavedTab]) -> usize {
    tabs.iter().position(|t| t.active).unwrap_or(0)
}

/// What a Shunno tells the one it starts in its place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Restart {
    /// `--after=<process id>`: wait until this one has ended.
    pub after: Option<u32>,
    /// `--crashed`: its web engine stopped.
    pub crashed: bool,
    /// `--crashed-again`: after less than a minute.
    pub again: bool,
}

pub fn restart_args(args: impl Iterator<Item = String>) -> Restart {
    let mut r = Restart::default();
    for a in args {
        if let Some(pid) = a.strip_prefix("--after=") {
            r.after = pid.parse().ok();
        }
        r.again |= a == "--crashed-again";
        r.crashed |= a == "--crashed" || a == "--crashed-again";
    }
    r
}

/// Split a saved session into windows, in window order (window 0 first). Empty windows are dropped.
pub fn session_windows(tabs: Vec<SavedTab>) -> Vec<Vec<SavedTab>> {
    let mut idx: Vec<u32> = tabs.iter().map(|t| t.window).collect();
    idx.sort_unstable();
    idx.dedup();
    let mut out: Vec<Vec<SavedTab>> = idx.iter().map(|_| Vec::new()).collect();
    for t in tabs {
        if let Ok(k) = idx.binary_search(&t.window) {
            out[k].push(t);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Tab groups: named, coloured runs of tabs that can be collapsed.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: u32,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub collapsed: bool,
}

/// Radix Colors (MIT), step 9 of eight hues.
pub const GROUP_COLORS: &[&str] = &["#0090ff", "#30a46c", "#ffc53d", "#e93d82", "#8e4ec6", "#00a2c7", "#ffe629", "#8b8d98"];
/// The colours used up to v2.54, in the same order: groups and profiles saved with them keep their hue.
const OLD_COLORS: &[&str] = &["#0A84FF", "#30D158", "#FF9F0A", "#FF375F", "#BF5AF2", "#64D2FF", "#FFD60A", "#8E8E93"];

/// A known colour as it is, an older one as its successor, anything else as the first.
pub fn known_color(color: &str) -> &'static str {
    let at = |list: &[&str]| list.iter().position(|c| c.eq_ignore_ascii_case(color));
    GROUP_COLORS[at(GROUP_COLORS).or_else(|| at(OLD_COLORS)).unwrap_or(0)]
}

/// Trim a group name (may be empty: an unnamed group shows as a coloured dot) and check the colour.
pub fn clean_group(name: &str, color: &str) -> (String, String) {
    let n: String = name.trim().chars().take(30).collect();
    let c = known_color(color).to_string();
    (n, c)
}

/// A stable reordering that makes every group's tabs contiguous, gathered at the position of the
/// group's first tab. Input: each tab's group. Output: old indices in their new order.
pub fn group_contiguous_order(groups: &[Option<u32>]) -> Vec<usize> {
    let mut out = Vec::with_capacity(groups.len());
    let mut placed = vec![false; groups.len()];
    for i in 0..groups.len() {
        if placed[i] {
            continue;
        }
        match groups[i] {
            None => {
                out.push(i);
                placed[i] = true;
            }
            Some(g) => {
                for j in i..groups.len() {
                    if !placed[j] && groups[j] == Some(g) {
                        out.push(j);
                        placed[j] = true;
                    }
                }
            }
        }
    }
    out
}

/// After a tab is dragged to index `to`, which group should it be in? Dropped between two tabs of
/// one group: that group. Dropped next to a tab of its own group: unchanged. Otherwise: none.
pub fn group_after_drop(groups: &[Option<u32>], to: usize) -> Option<u32> {
    let left = to.checked_sub(1).and_then(|i| groups.get(i).copied().flatten());
    let right = groups.get(to + 1).copied().flatten();
    let own = groups.get(to).copied().flatten();
    if left.is_some() && left == right {
        return left;
    }
    match own {
        Some(g) if left == Some(g) || right == Some(g) => Some(g),
        _ => None,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuickShortcut {
    pub title: String,
    pub url: String,
}

fn default_max_concurrent() -> usize { 3 }
fn default_on_complete() -> String { "NONE".to_string() }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GlobalSettings {
    pub full_dark_mode: bool,
    pub background_media_play: bool,
    pub strip_tracking_params: bool,
    pub block_popups: bool,
    #[serde(default)]
    pub auto_pip_on_blur: bool,
    #[serde(default)]
    pub auto_clean_completed: bool,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent_downloads: usize,
    #[serde(default = "default_on_complete")]
    pub on_queue_complete: String,
    #[serde(default)]
    pub custom_downloads_dir: Option<String>,
    /// WebView2 built-in password manager (DPAPI-encrypted in the profile). Never active in private tabs.
    #[serde(default = "default_true")]
    pub save_passwords: bool,
    /// Check for signed updates daily.
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// Upgrade http:// navigations to https:// and warn when a site has no secure version.
    #[serde(default = "default_true")]
    pub https_only: bool,
    /// Edge tracking prevention: Strict when true, Balanced when false.
    #[serde(default)]
    pub strict_tracking: bool,
    /// Global Privacy Control: tells sites not to sell or share this visit.
    #[serde(default = "default_true")]
    pub gpc: bool,
    /// Close tabs unused for this many hours (Arc-style auto-archive). 0 = never.
    #[serde(default)]
    pub auto_archive_hours: u32,
    /// Unload background tabs unused for this many minutes (tab_memory.rs). 0 = never.
    #[serde(default = "default_unload_mins")]
    pub unload_after_mins: u32,
    /// Shift+click a link opens it in a floating Peek preview (Arc-style).
    #[serde(default = "default_true")]
    pub peek_links: bool,
    /// Safari's Favorites bar under the address bar on web pages (View > Show Favorites Bar).
    #[serde(default)]
    pub show_favorites_bar: bool,
    /// Tabs in a rail on the left (Chrome's "Show tabs to the side").
    #[serde(default)]
    pub vertical_tabs: bool,
    /// The rail shows titles (expanded); otherwise icons only.
    #[serde(default)]
    pub vertical_tabs_open: bool,
    /// The one-time move to the Favorites model has been done.
    #[serde(default)]
    pub favorites_migrated: bool,
    /// "system" (follow Windows), "light" or "dark".
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// Chromium auto dark mode for sites without a dark theme (applies at next start).
    #[serde(default)]
    pub force_dark_pages: bool,
    /// Hand page-started downloads to Shunno's multi-connection engine when it can fetch them.
    #[serde(default = "default_true")]
    pub download_takeover: bool,
    /// Reader appearance (JSON: size, font, theme, width), validated by the page script.
    #[serde(default = "default_reader_prefs")]
    pub reader_prefs: String,
    /// Links opened from other apps go to Little Shunno (Arc's Little Arc) instead of a main-window tab.
    #[serde(default = "default_true")]
    pub little_for_links: bool,
    /// Encrypted DNS for web pages: "system", an id from secure_dns::PROVIDERS or "custom"
    /// (applies at next start).
    #[serde(default = "default_dns")]
    pub dns_provider: String,
    #[serde(default)]
    pub dns_custom: String,
    #[serde(default)]
    pub approved_script_hashes: Vec<String>,
    /// Language pages are translated into: "system" or one of translate::LANGS.
    #[serde(default = "default_theme_mode")]
    pub translate_to: String,
    /// The user knows that Google does the translating.
    #[serde(default)]
    pub translate_ok: bool,
    /// New Tab shortcuts: their own list, apart from bookmarks (as in Firefox and Brave). Missing
    /// in the file: the defaults; an empty list stays empty (the user removed them).
    #[serde(default = "default_shortcuts")]
    pub quick_shortcuts: Vec<QuickShortcut>,
    pub default_threads: usize,
    pub speed_limit_bps: u64,
    pub active_search_engine: usize,
    pub search_engines: Vec<SearchEngine>,
}

fn default_dns() -> String {
    "system".to_string()
}

fn default_unload_mins() -> u32 {
    60
}
fn default_true() -> bool {
    true
}

/// Most shortcuts the New Tab page keeps.
pub const MAX_SHORTCUTS: usize = 24;

fn default_shortcuts() -> Vec<QuickShortcut> {
    vec![
                QuickShortcut { title: "DuckDuckGo".to_string(), url: "https://duckduckgo.com".to_string() },
                QuickShortcut { title: "YouTube".to_string(), url: "https://www.youtube.com".to_string() },
                QuickShortcut { title: "GitHub".to_string(), url: "https://github.com".to_string() },
                QuickShortcut { title: "Wikipedia".to_string(), url: "https://www.wikipedia.org".to_string() },
                QuickShortcut { title: "Internet Archive".to_string(), url: "https://archive.org".to_string() },
                QuickShortcut { title: "Krishi Bank".to_string(), url: "https://krishibank.org.bd".to_string() },
    ]
}

impl GlobalSettings {
    /// "Reset all settings to defaults": every setting back to its default. Kept, because they are
    /// the user's content rather than settings: home shortcuts, approved user scripts, and the
    /// record that the Favorites migration ran.
    pub fn reset_keeping_content(&self) -> GlobalSettings {
        GlobalSettings {
            quick_shortcuts: self.quick_shortcuts.clone(),
            approved_script_hashes: self.approved_script_hashes.clone(),
            favorites_migrated: self.favorites_migrated,
            ..GlobalSettings::default()
        }
    }
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            full_dark_mode: false,
            background_media_play: true,
            strip_tracking_params: true,
            block_popups: true,
            auto_pip_on_blur: false,
            auto_clean_completed: false,
            max_concurrent_downloads: 3,
            on_queue_complete: "NONE".to_string(),
            custom_downloads_dir: None,
            save_passwords: true,
            https_only: true,
            gpc: true,
            auto_update: true,
            translate_to: default_theme_mode(),
            translate_ok: false,
            strict_tracking: false,
            auto_archive_hours: 0,
            unload_after_mins: default_unload_mins(),
            peek_links: true,
            show_favorites_bar: false,
            vertical_tabs: false,
            vertical_tabs_open: false,
            favorites_migrated: false,
            theme_mode: default_theme_mode(),
            force_dark_pages: false,
            download_takeover: true,
            reader_prefs: default_reader_prefs(),
            little_for_links: true,
            dns_provider: default_dns(),
            dns_custom: String::new(),
            approved_script_hashes: Vec::new(),
            quick_shortcuts: default_shortcuts(),
            default_threads: 16,
            speed_limit_bps: 0,
            active_search_engine: 0,
            search_engines: vec![
                SearchEngine {
                    name: "DuckDuckGo".to_string(),
                    query_url: "https://duckduckgo.com/?q=%s".to_string(),
                },
                SearchEngine {
                    name: "Google".to_string(),
                    query_url: "https://www.google.com/search?q=%s".to_string(),
                },
                SearchEngine {
                    name: "Startpage".to_string(),
                    query_url: "https://www.startpage.com/sp/search?query=%s".to_string(),
                },
                SearchEngine {
                    name: "Bing".to_string(),
                    query_url: "https://www.bing.com/search?q=%s".to_string(),
                },
                SearchEngine {
                    name: "YouTube".to_string(),
                    query_url: "https://www.youtube.com/results?search_query=%s".to_string(),
                },
            ],
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Profiles (Safari-style): each profile is a separate Shunno process with its own data folder:
// cookies, logins, history, bookmarks, passwords, permissions, settings and downloads.
// The default profile keeps the original folder, so existing users need no migration.
// ---------------------------------------------------------------------------------------------

pub const DEFAULT_PROFILE: &str = "default";
static PROFILE_ID: OnceLock<String> = OnceLock::new();

/// A profile id is a short slug: lowercase ASCII letters, digits and '-', 1..=32 chars.
pub fn valid_profile_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && !id.starts_with('-')
}

/// `--profile=<id>` among the process arguments; anything invalid means the default profile.
pub fn profile_from_args<I: IntoIterator<Item = String>>(args: I) -> String {
    args.into_iter()
        .find_map(|a| a.strip_prefix("--profile=").map(|v| v.trim().to_string()))
        .filter(|v| valid_profile_id(v))
        .unwrap_or_else(|| DEFAULT_PROFILE.to_string())
}

/// Fix the profile for this process. Call once, before anything reads app data.
pub fn set_profile(id: &str) {
    let _ = PROFILE_ID.set(if valid_profile_id(id) { id.to_string() } else { DEFAULT_PROFILE.to_string() });
}

pub fn profile_id() -> &'static str {
    PROFILE_ID.get().map(|s| s.as_str()).unwrap_or(DEFAULT_PROFILE)
}

/// Data folder of a profile, relative to the shared folder.
pub fn profile_dir_in(shared: &std::path::Path, id: &str) -> PathBuf {
    if id == DEFAULT_PROFILE {
        shared.to_path_buf()
    } else {
        shared.join("Profiles").join(id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub color: String,
}

/// Swatches offered for profiles (also accepted when saved).
pub const PROFILE_COLORS: &[&str] = &["#0090ff", "#30a46c", "#ffc53d", "#e93d82", "#8e4ec6", "#00a2c7", "#8b8d98"];

pub fn default_profiles() -> Vec<Profile> {
    vec![Profile { id: DEFAULT_PROFILE.into(), name: "Personal".into(), color: PROFILE_COLORS[0].into() }]
}

/// Clean a profile list read from disk: valid unique ids, names 1..=40 chars, known colours,
/// and the default profile always present and first.
pub fn sanitize_profiles(list: Vec<Profile>) -> Vec<Profile> {
    let mut out: Vec<Profile> = Vec::new();
    for mut p in list {
        p.name = p.name.trim().chars().take(40).collect();
        if !valid_profile_id(&p.id) || p.name.is_empty() || out.iter().any(|q| q.id == p.id) {
            continue;
        }
        p.color = known_color(&p.color).into();
        if !PROFILE_COLORS.contains(&p.color.as_str()) {
            p.color = PROFILE_COLORS[0].into();
        }
        out.push(p);
    }
    match out.iter().position(|p| p.id == DEFAULT_PROFILE) {
        Some(0) => {}
        Some(i) => {
            let d = out.remove(i);
            out.insert(0, d);
        }
        None => out.insert(0, default_profiles().remove(0)),
    }
    out.truncate(12);
    out
}

/// Where links opened from other apps go: "last" (the profile used most recently) or a profile id.
pub const LINKS_LAST: &str = "last";

/// Pick the profile for a launch. An explicit `--profile=` wins. Otherwise a launch carrying a
/// link follows the links setting; a plain launch opens the default profile.
pub fn choose_launch_profile(arg_profile: Option<&str>, has_url: bool, links_pref: &str, last_used: Option<&str>, known: &[Profile]) -> String {
    let exists = |id: &str| known.iter().any(|p| p.id == id);
    if let Some(a) = arg_profile.filter(|a| valid_profile_id(a)) {
        return a.to_string();
    }
    if has_url {
        let want = if links_pref == LINKS_LAST { last_used.unwrap_or(DEFAULT_PROFILE) } else { links_pref };
        if valid_profile_id(want) && exists(want) {
            return want.to_string();
        }
    }
    DEFAULT_PROFILE.to_string()
}

/// A temporary path next to `path`, unique to this process: profiles run as separate processes
/// and share some folders (tools, block lists, the profile list), so fixed ".tmp" names collide.
pub fn unique_tmp(path: &std::path::Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    // Process id plus a per-process counter: two threads (or two profiles) never share a temp file.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    name.push(format!(".{}.{}.tmp", std::process::id(), n));
    path.with_file_name(name)
}

/// Write a file so that a crash or power cut leaves either the old or the new content, never a
/// truncated mix (temp file in the same folder, then rename over the original).
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    if unread().contains(path) {
        return Err(std::io::Error::other("the file could not be read, so it is not replaced"));
    }
    let tmp = unique_tmp(path);
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        // On the disk before it takes the name: a power cut leaves the old file or the new one.
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Files that are there but could not be read in this run (locked, disk error). What is in them is
/// not known, so nothing is written over them.
fn unread() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<PathBuf>> {
    static SET: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> = std::sync::Mutex::new(std::collections::BTreeSet::new());
    SET.lock().unwrap_or_else(|e| e.into_inner())
}

/// Read a JSON file. Missing: `None`. Present but unreadable as `T` (damaged, or from a newer
/// version): the file is kept as `<name>.unreadable-<time>` so a later save cannot destroy it, and
/// `None` is returned.
pub fn load_json<T: serde::de::DeserializeOwned>(path: &std::path::Path) -> Option<T> {
    let mut text = fs::read_to_string(path);
    // An antivirus or indexer holds a file only for a moment.
    for _ in 0..3 {
        match &text {
            Err(e) if !matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData) => {
                std::thread::sleep(std::time::Duration::from_millis(40));
                text = fs::read_to_string(path);
            }
            _ => break,
        }
    }
    let parsed = match text {
        Ok(t) => serde_json::from_str::<T>(&t).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => None,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                unread().insert(path.to_path_buf());
            }
            return None;
        }
    };
    unread().remove(path);
    match parsed {
        Some(v) => Some(v),
        None => {
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let mut aside = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
            aside.push(format!(".unreadable-{secs}"));
            let _ = fs::rename(path, path.with_file_name(aside));
            None
        }
    }
}

fn save_json<T: Serialize + ?Sized>(path: &std::path::Path, v: &T) {
    if let Ok(json) = serde_json::to_string_pretty(v) {
        let _ = write_atomic(path, json.as_bytes());
    }
}

/// The folder for downloads: the chosen one, otherwise Windows' own Downloads folder, wherever the
/// user has put it. Only a full path is a choice: another would depend on where Shunno was started.
pub fn choose_downloads_dir(chosen: Option<&str>, windows: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf {
    chosen
        .map(|c| PathBuf::from(c.trim()))
        .filter(|p| p.is_absolute())
        .or(windows)
        .or_else(|| home.map(|h| h.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub struct BrowserStorage;

impl BrowserStorage {
    /// Folder shared by every profile: helper tools, block lists and the profile list.
    pub fn shared_data_dir() -> PathBuf {
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("ShunnoBrowser");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// This process's profile folder.
    pub fn app_data_dir() -> PathBuf {
        let dir = profile_dir_in(&Self::shared_data_dir(), profile_id());
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn load_profiles() -> Vec<Profile> {
        let path = Self::shared_data_dir().join("profiles.json");
        let list = load_json(&path).unwrap_or_default();
        sanitize_profiles(list)
    }

    /// The links setting (shared by all profiles).
    pub fn load_links_profile() -> String {
        fs::read_to_string(Self::shared_data_dir().join("links_profile.txt"))
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| t == LINKS_LAST || valid_profile_id(t))
            .unwrap_or_else(|| LINKS_LAST.to_string())
    }
    /// The profile whose window was focused most recently.
    pub fn load_last_profile() -> Option<String> {
        fs::read_to_string(Self::shared_data_dir().join("last_profile.txt")).ok().map(|t| t.trim().to_string()).filter(|t| valid_profile_id(t))
    }
    pub fn save_last_profile(id: &str) {
        let p = Self::shared_data_dir().join("last_profile.txt");
        if fs::read_to_string(&p).ok().as_deref().map(str::trim) != Some(id) {
            let _ = fs::write(p, id);
        }
    }

    fn custom_dl_lock() -> &'static Mutex<Option<String>> {
        static CUSTOM_DL_DIR: OnceLock<Mutex<Option<String>>> = OnceLock::new();
        CUSTOM_DL_DIR.get_or_init(|| Mutex::new(None))
    }

    pub fn set_custom_downloads_dir(dir: Option<String>) {
        let cleaned = dir
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Ok(mut guard) = Self::custom_dl_lock().lock() {
            *guard = cleaned;
        }
    }

    pub fn downloads_root_dir() -> PathBuf {
        let dir = Self::downloads_dir_shown();
        if fs::create_dir_all(&dir).is_ok() {
            return dir;
        }
        // The chosen folder is on a drive that is not there now.
        let dir = choose_downloads_dir(None, dirs::download_dir(), dirs::home_dir());
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// The same folder as a setting, without touching the disk.
    pub fn downloads_dir_shown() -> PathBuf {
        let chosen = Self::custom_dl_lock().lock().ok().and_then(|g| g.clone());
        choose_downloads_dir(chosen.as_deref(), dirs::download_dir(), dirs::home_dir())
    }

    /// Helper tools (ffmpeg.exe, yt-dlp.exe) live in app data, so changing the
    /// downloads folder never "loses" them.
    pub fn ffmpeg_bin_dir() -> PathBuf {
        let dir = Self::shared_data_dir().join("bin");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// Shunno's own copy first; otherwise an installed copy found through PATH. Only absolute PATH
    /// entries are searched (never the EXE's or the current folder, where a downloaded file named
    /// ffmpeg.exe could sit), and the old Downloads\ShunnoBrowser\bin folder is no longer trusted.
    fn find_tool(exe_name: &str, probe_arg: &str) -> Option<PathBuf> {
        let local_exe = Self::ffmpeg_bin_dir().join(exe_name);
        if local_exe.is_file() {
            return Some(local_exe);
        }
        let path_var = std::env::var_os("PATH")?;
        let found = std::env::split_paths(&path_var).filter(|d| d.is_absolute()).map(|d| d.join(exe_name)).find(|p| p.is_file())?;
        let ok = hidden_command(&found).arg(probe_arg).output().map(|o| o.status.success()).unwrap_or(false);
        ok.then_some(found)
    }

    pub fn find_ffmpeg() -> Option<PathBuf> {
        Self::find_tool("ffmpeg.exe", "-version")
    }

    pub fn find_ytdlp() -> Option<PathBuf> {
        Self::find_tool("yt-dlp.exe", "--version")
    }

    pub fn load_global_settings() -> GlobalSettings {
        let path = Self::app_data_dir().join("global_settings.json");
        let mut cfg: GlobalSettings = load_json(&path).unwrap_or_default();
        if cfg.search_engines.is_empty() {
            cfg.search_engines = GlobalSettings::default().search_engines;
        }
        if cfg.active_search_engine >= cfg.search_engines.len() {
            cfg.active_search_engine = 0;
        }
        Self::set_custom_downloads_dir(cfg.custom_downloads_dir.clone());
        GPC_ON.store(cfg.gpc, std::sync::atomic::Ordering::Relaxed);
        cfg
    }

    pub fn save_global_settings(settings: &GlobalSettings) {
        Self::set_custom_downloads_dir(settings.custom_downloads_dir.clone());
        GPC_ON.store(settings.gpc, std::sync::atomic::Ordering::Relaxed);
        let path = Self::app_data_dir().join("global_settings.json");
        save_json(&path, settings);
        bump_guard_generation();
    }

    pub fn load_site_policies() -> HashMap<String, SitePolicy> {
        let path = Self::app_data_dir().join("site_policies.json");
        let map: HashMap<String, SitePolicy> = load_json(&path).unwrap_or_default();
        set_policy_mirror(&map);
        map
    }

    pub fn save_site_policies(policies: &HashMap<String, SitePolicy>) {
        set_policy_mirror(policies);
        let path = Self::app_data_dir().join("site_policies.json");
        save_json(&path, &policies_for_disk(policies, &private_before()));
    }

    pub fn load_bookmarks() -> Vec<BookmarkEntry> {
        let path = Self::app_data_dir().join("bookmarks.json");
        load_json(&path).unwrap_or_else(|| {
                vec![
                    BookmarkEntry {
                        title: "DuckDuckGo Search".to_string(),
                        url: "https://duckduckgo.com".to_string(),
                        folder: "Search".to_string(),
                        created_at: 1,
                    },
                    BookmarkEntry {
                        title: "YouTube".to_string(),
                        url: "https://www.youtube.com".to_string(),
                        folder: "Media".to_string(),
                        created_at: 2,
                    },
                    BookmarkEntry {
                        title: "Internet Archive".to_string(),
                        url: "https://archive.org".to_string(),
                        folder: "Media".to_string(),
                        created_at: 3,
                    },
                ]
            })
    }

    pub fn save_bookmarks(bookmarks: &[BookmarkEntry]) {
        let path = Self::app_data_dir().join("bookmarks.json");
        save_json(&path, bookmarks);
    }

    /// A new file in the downloads folder each time; an earlier one is never replaced.
    pub fn export_portable_txt_bookmarks(bookmarks: &[BookmarkEntry]) -> std::io::Result<PathBuf> {
        let out_path = crate::downloader::reserve_unique_path(&Self::downloads_root_dir(), "shunno_bookmarks.txt")?;
        let mut lines = Vec::with_capacity(bookmarks.len());
        for b in bookmarks {
            lines.push(format!("{} | {}", b.title.replace('|', "-"), b.url));
        }
        fs::write(&out_path, lines.join("\n"))?;
        Ok(out_path)
    }

    pub fn import_portable_txt_bookmarks(file: &std::path::Path, existing: &mut Vec<BookmarkEntry>) -> usize {
        // A list of links is small: anything big is not one.
        if fs::metadata(file).map(|m| m.len() > 4_000_000).unwrap_or(true) {
            return 0;
        }
        let Ok(content) = fs::read_to_string(file) else {
            return 0;
        };
        let mut added = 0;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (title, url) = if let Some((t, u)) = trimmed.split_once('|') {
                (t.trim().to_string(), u.trim().to_string())
            } else {
                (trimmed.to_string(), trimmed.to_string())
            };
            if url.starts_with("http") && !existing.iter().any(|b| b.url == url) {
                existing.insert(
                    0,
                    BookmarkEntry {
                        title,
                        url,
                        folder: FAVORITES.to_string(),
                        created_at: 0,
                    },
                );
                added += 1;
            }
        }
        if added > 0 {
            Self::save_bookmarks(existing);
        }
        added
    }

    pub fn load_history() -> Vec<HistoryEntry> {
        let path = Self::app_data_dir().join("history.json");
        let mut h: Vec<HistoryEntry> = load_json(&path).unwrap_or_default();
        join_repeats(&mut h);
        h
    }

    pub fn save_history(history: &[HistoryEntry]) {
        let path = Self::app_data_dir().join("history.json");
        let capped: Vec<HistoryEntry> = history.iter().take(HISTORY_CAP).cloned().collect();
        save_json(&path, &capped);
    }

    pub fn load_session() -> Vec<SavedTab> {
        let path = Self::app_data_dir().join("session.json");
        load_json(&path).unwrap_or_default()
    }

    pub fn load_tab_groups() -> Vec<TabGroup> {
        let path = Self::app_data_dir().join("tab_groups.json");
        // The file is read back as input: names and colours go through the same check as edits.
        let mut groups: Vec<TabGroup> = load_json(&path).unwrap_or_default();
        for g in groups.iter_mut() {
            let (n, c) = clean_group(&g.name, &g.color);
            g.name = n;
            g.color = c;
        }
        groups
    }
    pub fn save_tab_groups(groups: &[TabGroup]) {
        save_json(&Self::app_data_dir().join("tab_groups.json"), groups);
    }

    pub fn save_session(tabs: &[SavedTab]) {
        let path = Self::app_data_dir().join("session.json");
        save_json(&path, tabs);
    }
}

/// Inputs for one tab when deciding auto-archive.
pub struct ArchiveProbe {
    pub last_active_secs: u64,
    pub pinned: bool,
    pub playing_audio: bool,
    pub visible: bool,
    pub incognito: bool,
}

/// Indices of tabs to auto-archive, highest first (safe to remove in order).
/// Pinned, visible, audible and private tabs are never archived; at least one tab always stays.
pub fn tabs_to_archive(now: u64, hours: u32, tabs: &[ArchiveProbe]) -> Vec<usize> {
    if hours == 0 {
        return Vec::new();
    }
    let limit = hours as u64 * 3600;
    let mut out: Vec<usize> = tabs
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.pinned && !t.playing_audio && !t.visible && !t.incognito && now.saturating_sub(t.last_active_secs) >= limit)
        .map(|(i, _)| i)
        .collect();
    if out.len() >= tabs.len() {
        out.clear();
    }
    out.reverse();
    out
}

fn default_theme_mode() -> String {
    "system".to_string()
}

/// Whether the UI should be dark for a theme mode, given the Windows app mode.
pub fn effective_dark(theme_mode: &str, system_dark: bool) -> bool {
    match theme_mode {
        "dark" => true,
        "light" => false,
        _ => system_dark,
    }
}

/// WebView2 browser arguments. Every web view in a session must use the same string
/// (they share one environment), so this depends only on settings read at startup.
pub fn browser_args(force_dark_pages: bool) -> String {
    let mut a = String::from("--disable-features=msWebOOUI,msPdfOOUI");
    if force_dark_pages {
        // Chromium auto dark mode: perceptual (CIELAB) inversion, photos left alone.
        a.push_str(" --enable-features=WebContentsForceDark:inversion_method/cielab_based/image_behavior/selective_image_inversion");
    }
    a
}

fn default_reader_prefs() -> String {
    r#"{"size":19,"font":"serif","theme":"auto","width":"normal"}"#.to_string()
}

/// Reader preferences to store, or None if the JSON is not a small object.
pub fn valid_reader_prefs(json: &str) -> Option<String> {
    if json.len() > 300 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v.as_object()?;
    Some(v.to_string())
}
