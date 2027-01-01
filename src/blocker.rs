//! Ad and tracker blocking with Brave's `adblock` engine (MPL-2.0, used unmodified).
//!
//! - Filter lists are chosen from a fixed catalog and downloaded at runtime, so the EXE ships no
//!   list data. EasyList and EasyPrivacy are on by default.
//! - Each list's text is kept on disk, so turning a list off or editing "My filters" recompiles
//!   without a download. The compiled engine is cached with a key of what it was built from.
//! - "My filters" (filters/user.txt) holds the user's own rules, including those made with the
//!   element picker, in standard Adblock Plus / uBlock syntax.
//! - Until lists are available, the small built-in matcher (`sanitizer::is_blocked_ad_url`) is used.

use crate::sanitizer::is_blocked_ad_url;
use crate::state::BrowserStorage;
use adblock::cosmetic_filter_cache::ProceduralOrActionFilter;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct ListInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    /// Downloaded in this order and joined into one list file.
    pub urls: &'static [&'static str],
    pub default_on: bool,
    /// May use uBlock Origin's "trusted" scriptlets (resources with permission 1), as Brave allows
    /// for its default lists (list_catalog.json `permission_mask: 1`) and uBlock Origin for its own.
    pub trusted: bool,
    /// Brave's first-party protection (list_catalog.json `first_party_protections`): the list's
    /// network rules are not applied to requests to the page's own site (Brave's default
    /// "Standard" blocking). Cosmetic rules and scriptlets still apply.
    pub fpp: bool,
}

/// Brave's "Brave Default Adblock Filters" (brave/adblock-resources filter_lists/list_catalog.json,
/// checked 2026-12-22, commit 70528df4), sources in Brave's order.
pub const BRAVE_DEFAULT_ADBLOCK: &[&str] = &[
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2020.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2021.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2022.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2023.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2024.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2025.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-2026.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters-general.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/badware.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/resource-abuse.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/unbreak.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/quick-fixes.txt",
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/ubo-link-shorteners.txt",
    "https://easylist.to/easylist/easylist.txt",
    "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-agh-online.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-unbreak.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-specific.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-social.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-unbreak.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-android-specific.txt",
    "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-sugarcoat.txt",
];

/// The lists a user can choose from. Only well known, maintained lists; no free URL entry, so a
/// list cannot be pointed at an arbitrary server. The first five are the lists Brave turns on by
/// default (Brave's iOS-only list is left out); the others are contained in them or optional.
pub const CATALOG: &[ListInfo] = &[
    ListInfo { id: "brave-default", name: "Brave Default Adblock Filters", group: "Brave", urls: BRAVE_DEFAULT_ADBLOCK, default_on: true, trusted: true, fpp: true },
    ListInfo { id: "brave-privacy", name: "Brave Default Privacy Filters", group: "Brave", urls: &[
        "https://easylist.to/easylist/easyprivacy.txt",
        "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt",
    ], default_on: true, trusted: true, fpp: true },
    ListInfo { id: "brave-firstparty", name: "Brave First Party Adblock Filters", group: "Brave", urls: &[
        "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty.txt",
        "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty-regional.txt",
    ], default_on: true, trusted: true, fpp: false },
    ListInfo { id: "brave-cookies", name: "Cookie notice blocker (Brave)", group: "Brave", urls: &[
        "https://secure.fanboy.co.nz/fanboy-cookiemonster_ubo.txt",
        "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/annoyances-cookies.txt",
        "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-cookie-specific.txt",
        "https://raw.githubusercontent.com/brave/adblock-lists/refs/heads/master/brave-lists/brave-elc-resources.txt",
        "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-cookie-notice-blocker-exceptions.txt",
    ], default_on: true, trusted: true, fpp: false },
    ListInfo { id: "brave-mobile-promo", name: "Mobile app promo blocker (Brave)", group: "Brave", urls: &[
        "https://secure.fanboy.co.nz/fanboy-mobile-notifications.txt",
    ], default_on: true, trusted: true, fpp: false },
    ListInfo { id: "easylist", name: "EasyList", group: "Ads", urls: &["https://easylist.to/easylist/easylist.txt"], default_on: false, trusted: false, fpp: true },
    ListInfo { id: "ubo-filters", name: "uBlock filters", group: "Ads", urls: &["https://ublockorigin.github.io/uAssets/filters/filters.txt"], default_on: false, trusted: true, fpp: true },
    ListInfo { id: "peter-lowe", name: "Peter Lowe\u{2019}s Ad and tracking server list", group: "Ads", urls: &["https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=1&mimetype=plaintext"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "easyprivacy", name: "EasyPrivacy", group: "Privacy", urls: &["https://easylist.to/easylist/easyprivacy.txt"], default_on: false, trusted: false, fpp: true },
    ListInfo { id: "ubo-privacy", name: "uBlock filters: Privacy", group: "Privacy", urls: &["https://ublockorigin.github.io/uAssets/filters/privacy.txt"], default_on: false, trusted: true, fpp: true },
    ListInfo { id: DISGUISED, name: "AdGuard: trackers disguised as part of the site", group: "Privacy", urls: &["https://raw.githubusercontent.com/AdguardTeam/cname-trackers/master/data/combined_disguised_trackers.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "ubo-badware", name: "uBlock filters: Badware risks", group: "Security", urls: &["https://ublockorigin.github.io/uAssets/filters/badware.txt"], default_on: false, trusted: true, fpp: true },
    ListInfo { id: "cookies", name: "EasyList Cookie List", group: "Annoyances", urls: &["https://secure.fanboy.co.nz/fanboy-cookiemonster.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "social", name: "Fanboy\u{2019}s Social Blocking List", group: "Annoyances", urls: &["https://easylist.to/easylist/fanboy-social.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "annoyance", name: "Fanboy\u{2019}s Annoyance List", group: "Annoyances", urls: &["https://easylist.to/easylist/fanboy-annoyance.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "indianlist", name: "IndianList (Bengali, Hindi and more)", group: "Regional", urls: &["https://easylist-downloads.adblockplus.org/indianlist.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "ubo-unbreak", name: "uBlock filters: Unbreak", group: "Fixes", urls: &["https://ublockorigin.github.io/uAssets/filters/unbreak.txt"], default_on: false, trusted: true, fpp: true },
];

/// Catalog revision kept in settings.json: below this, the Brave default lists are added once
/// to an existing choice (the lists chosen before stay as they were).
/// Below 3: the "every 4 days" that was preset until v2.55.0 becomes the new preset.
pub const CATALOG_REV: u32 = 3;
pub const BRAVE_DEFAULT_IDS: &[&str] = &["brave-default", "brave-privacy", "brave-firstparty", "brave-cookies", "brave-mobile-promo"];

pub const INTERVALS: [u32; 4] = [1, 4, 7, 14];
const MAX_COSMETIC_SELECTORS: usize = 4000;
const MAX_LIST_BYTES: usize = 30 * 1024 * 1024;
pub const MAX_USER_BYTES: usize = 1024 * 1024;
// Serialized engines are only readable by the same crate version.
const CACHE_FILE: &str = "engine-adblock-0.13-v2.dat";
/// Scriptlet and redirect resources built the way Brave builds its "Ad Block Resources" component
/// (scripts/build_adblock_resources.mjs: uBlock Origin's scriptlets and redirect resources plus
/// Brave's resources.json), published by CI next to the EXE and signed with the update key.
pub const RESOURCES_URL: &str = "https://github.com/asanaim/ShunnoBrowser/releases/latest/download/adblock-resources.json";
pub const RESOURCES_SIG_URL: &str = "https://github.com/asanaim/ShunnoBrowser/releases/latest/download/adblock-resources.json.sig";
const RESOURCES_FILE: &str = "resources.json";
const MAX_RESOURCES_BYTES: usize = 8 * 1024 * 1024;
const KEY_FILE: &str = "engine.key";
/// Signature the saved resources came with: the same one again means nothing to download.
const RESOURCES_SIG_FILE: &str = "resources.sig";
const SETTINGS_FILE: &str = "settings.json";
const USER_FILE: &str = "user.txt";
/// Cache file = magic + SHA-256 of the engine bytes + engine bytes. The checksum is verified before
/// the engine library parses the bytes, so a damaged file (disk error, crash while writing) is
/// discarded instead of being handed to the deserializer at every start.
const CACHE_MAGIC: &[u8; 8] = b"SHUNADB1";

fn wrap_cache(bytes: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut out = Vec::with_capacity(bytes.len() + 40);
    out.extend_from_slice(CACHE_MAGIC);
    out.extend_from_slice(&Sha256::digest(bytes));
    out.extend_from_slice(bytes);
    out
}

/// The engine bytes from a cache file, if it is intact.
pub fn unwrap_cache(file: &[u8]) -> Option<&[u8]> {
    use sha2::{Digest, Sha256};
    let rest = file.strip_prefix(CACHE_MAGIC.as_slice())?;
    let (sum, body) = (rest.get(..32)?, rest.get(32..)?);
    (Sha256::digest(body).as_slice() == sum && !body.is_empty()).then_some(body)
}

fn default_enabled() -> Vec<String> {
    CATALOG.iter().filter(|l| l.default_on).map(|l| l.id.to_string()).collect()
}
fn default_true() -> bool {
    true
}
/// Every day, as uBlock Origin does. An update asks each server only for what changed since the last.
fn default_interval() -> u32 {
    1
}
/// uBlock Origin's and Brave's own small lists declare "Expires: 8 hours": YouTube's rules are in them.
const QUICK_SECS: u64 = 8 * 3600;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct FilterSettings {
    #[serde(default = "default_enabled")]
    pub enabled: Vec<String>,
    #[serde(default = "default_true")]
    pub auto_update: bool,
    #[serde(default = "default_interval")]
    pub interval_days: u32,
    /// Unix seconds of the last successful download; 0 = never (the cache file's age is used).
    #[serde(default)]
    pub last_update: u64,
    /// Unix seconds of the last look at the small lists alone (`is_quick_source`).
    #[serde(default)]
    pub last_quick: u64,
    /// `CATALOG_REV` this choice was last brought up to date with (0 = before v2.49.6).
    #[serde(default)]
    pub catalog_rev: u32,
}

impl Default for FilterSettings {
    fn default() -> Self {
        FilterSettings { enabled: default_enabled(), auto_update: true, interval_days: default_interval(), last_update: 0, last_quick: 0, catalog_rev: CATALOG_REV }
    }
}

/// Lists whose rules another list already contains (EasyList: Fanboy's Annoyance List includes
/// EasyList Cookie List and Fanboy's Social Blocking List). With the container on, the contained
/// lists are not downloaded or compiled: the same rules would be parsed twice.
/// Brave's default lists contain EasyList, EasyPrivacy and uBlock Origin's lists.
pub const INCLUDED_IN: &[(&str, &str)] = &[
    ("cookies", "annoyance"),
    ("social", "annoyance"),
    ("easylist", "brave-default"),
    ("ubo-filters", "brave-default"),
    ("ubo-badware", "brave-default"),
    ("ubo-unbreak", "brave-default"),
    ("easyprivacy", "brave-privacy"),
    ("ubo-privacy", "brave-privacy"),
];

/// The list that already contains `id` and is switched on, if any.
pub fn included_in(settings: &FilterSettings, id: &str) -> Option<&'static str> {
    INCLUDED_IN.iter().find(|(inner, outer)| *inner == id && settings.is_on(outer)).map(|(_, outer)| *outer)
}

impl FilterSettings {
    /// Enabled lists minus those another enabled list already contains (what is downloaded and compiled).
    pub fn effective(&self) -> Vec<&'static str> {
        CATALOG.iter().filter(|l| self.is_on(l.id) && included_in(self, l.id).is_none()).map(|l| l.id).collect()
    }
    /// Unknown ids dropped, catalog order, interval one of `INTERVALS`. A choice from before the
    /// Brave lists gets them added once (unless no list at all was chosen).
    pub fn normalized(mut self) -> Self {
        if self.catalog_rev < CATALOG_REV {
            if self.interval_days == 4 {
                self.interval_days = default_interval();
            }
            if self.catalog_rev < 2 && !self.enabled.is_empty() {
                for id in BRAVE_DEFAULT_IDS {
                    if !self.is_on(id) {
                        self.enabled.push(id.to_string());
                    }
                }
            }
            self.catalog_rev = CATALOG_REV;
        }
        self.enabled = CATALOG.iter().filter(|l| self.enabled.iter().any(|e| e == l.id)).map(|l| l.id.to_string()).collect();
        if !INTERVALS.contains(&self.interval_days) {
            self.interval_days = default_interval();
        }
        self
    }
    pub fn is_on(&self, id: &str) -> bool {
        self.enabled.iter().any(|e| e == id)
    }
}

/// What an automatic update has to look at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Update {
    /// Every source of every list in use.
    All,
    /// Only the small, hourly changing ones.
    Quick,
}

/// Is an automatic update due at `now` (Unix seconds)?
pub fn update_due(s: &FilterSettings, now: u64) -> Option<Update> {
    if !s.auto_update {
        return None;
    }
    // A time ahead of the clock says nothing: look again.
    let since = |t: u64| if t == 0 || t > now { u64::MAX } else { now - t };
    if since(s.last_update) >= s.interval_days as u64 * 86_400 {
        Some(Update::All)
    } else if since(s.last_quick.max(s.last_update)) >= QUICK_SECS {
        Some(Update::Quick)
    } else {
        None
    }
}

/// The small files that uBlock Origin and Brave change several times a day.
pub fn is_quick_source(url: &str) -> bool {
    ["/uAssets/master/filters/quick-fixes.txt", "/uAssets/master/filters/filters.txt", "/uAssets/master/filters/unbreak.txt"].iter().any(|e| url.ends_with(e))
        || (url.contains("/brave/adblock-lists/") && ["/brave-unbreak.txt", "/brave-specific.txt"].iter().any(|e| url.ends_with(e)))
}

#[derive(Serialize, Clone)]
pub struct ListView {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub on: bool,
    /// True when the list's text is on disk.
    pub have: bool,
    /// Name of the enabled list that already contains this one (then it is not loaded separately).
    pub included_in: Option<&'static str>,
}

#[derive(Serialize, Clone)]
pub struct FiltersView {
    pub lists: Vec<ListView>,
    pub auto_update: bool,
    pub interval_days: u32,
    pub user_rules: usize,
    pub status: String,
    pub notice: String,
    pub busy: bool,
}

#[derive(Default)]
pub struct Blocker {
    engine: RwLock<Option<Arc<Engines>>>,
    status: Mutex<String>,
    notice: Mutex<String>,
    busy: std::sync::atomic::AtomicBool,
    /// One compile or download at a time; later requests wait and then see the newest settings.
    work: Mutex<()>,
    /// One list download round at a time (an automatic update and "Update Now" can overlap).
    refresh_gate: tokio::sync::Mutex<()>,
    /// Refreshes running or waiting (the panel shows "Updating" until the last has finished).
    refreshing: std::sync::atomic::AtomicUsize,
    /// After an update in which something failed: Unix seconds before which none is tried again.
    retry_at: std::sync::atomic::AtomicU64,
    /// Pages may open: the lists on disk are loaded, or took too long.
    gate_open: std::sync::atomic::AtomicBool,
    /// One more with every engine put in use.
    generation: std::sync::atomic::AtomicU64,
}

/// Every read, change and write of settings.json goes through here, so two changes at once cannot
/// each start from the same old file and lose the other's.
static SETTINGS_LOCK: Mutex<()> = Mutex::new(());
fn update_settings(f: impl FnOnce(&mut FilterSettings)) {
    let _g = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load_settings();
    f(&mut s);
    save_settings(&s.normalized());
}

pub fn global() -> &'static Blocker {
    static B: OnceLock<Blocker> = OnceLock::new();
    B.get_or_init(Blocker::default)
}

fn filters_dir() -> PathBuf {
    let dir = BrowserStorage::shared_data_dir().join("filters");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn cache_path() -> PathBuf {
    filters_dir().join(CACHE_FILE)
}

fn list_path(id: &str) -> PathBuf {
    filters_dir().join(format!("list-{}.txt", id))
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn load_settings() -> FilterSettings {
    fs::read_to_string(filters_dir().join(SETTINGS_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<FilterSettings>(&t).ok())
        .unwrap_or_default()
        .normalized()
}

fn save_settings(s: &FilterSettings) {
    disk_changed();
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = crate::state::write_atomic(&filters_dir().join(SETTINGS_FILE), json.as_bytes());
    }
}

/// A rules file's text. No file: empty. A file that cannot be read is an error, not an empty one.
pub fn read_rules(path: &std::path::Path) -> std::io::Result<String> {
    match fs::read(path) {
        Ok(b) => Ok(String::from_utf8_lossy(&b).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

pub fn user_rules_text() -> String {
    read_rules(&filters_dir().join(USER_FILE)).unwrap_or_default()
}

/// Rule lines (not blank, not comments) in a filter text.
pub fn rule_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('['))
}

/// Lines of "My filters" the engine cannot use, as (line number, text).
pub fn invalid_rules(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('!') && !t.starts_with('[')
        })
        .filter(|(_, l)| adblock::lists::parse_filter(l.trim(), false, ParseOptions::default()).is_err())
        .map(|(i, l)| (i + 1, l.trim().to_string()))
        .collect()
}

/// Normalizes "My filters": LF line ends, no trailing spaces, size capped.
pub fn clean_user_text(text: &str) -> String {
    let mut out = String::new();
    for line in text.replace("\r\n", "\n").replace('\r', "\n").lines() {
        let l = line.trim_end();
        if out.len() + l.len() + 1 > MAX_USER_BYTES {
            break;
        }
        out.push_str(l);
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    if out.trim().is_empty() {
        String::new()
    } else {
        out
    }
}

/// A filter list download that is really a list, not an error page or captive portal.
pub fn looks_like_list(text: &str) -> bool {
    let head: String = text.chars().take(2048).collect::<String>().to_ascii_lowercase();
    if head.trim_start().starts_with('<') || head.contains("<html") || head.contains("<!doctype") {
        return false;
    }
    rule_lines(text).take(20).count() >= 20
}

/// A hiding rule from the element picker: `host##selector`, refused if either part could escape
/// a CSS rule or name another kind of filter.
pub fn picker_rule(host: &str, selector: &str) -> Option<String> {
    let host = host.trim().trim_start_matches("www.").to_ascii_lowercase();
    let sel = selector.trim();
    let host_ok = !host.is_empty()
        && host.len() <= 253
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && host.contains('.');
    let sel_ok = !sel.is_empty()
        && sel.len() <= 600
        && !sel.contains(['{', '}', '<', '\n', '\r'])
        && !sel.contains("##")
        && !sel.contains("#@#")
        && !sel.contains("#?#")
        && !sel.contains("#$#")
        && !sel.contains("+js(")
        && !sel.starts_with('+');
    if !host_ok || !sel_ok {
        return None;
    }
    let rule = format!("{}##{}", host, sel);
    adblock::lists::parse_filter(&rule, false, ParseOptions::default()).ok()?;
    Some(rule)
}

/// What the cached engine was built from: enabled lists (with their file size and time) and the
/// user's rules. A different key means the cache is out of date.
fn build_key(settings: &FilterSettings, user: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for id in settings.effective() {
        h.update(id.as_bytes());
        let meta = fs::metadata(list_path(id)).ok();
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mt = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        h.update(format!("|{}|{};", len, mt).as_bytes());
    }
    // Changed whenever lists are compiled differently, so every older cache is built anew.
    h.update(b"#v3-conditions#");
    h.update(b"#user#");
    h.update(user.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

/// What each `!#if` condition of a filter list means for this browser: the answers Brave's own list
/// builder uses (brave/adblock-lists tooling, adBlockRustUtils.js `IF_CONDITIONS`). A condition not
/// named here is unknown, and then both parts are used, as in Brave.
const CONDITIONS: &[(&str, bool)] = &[
    ("ext_ublock", true),
    ("env_chromium", true),
    ("cap_user_stylesheet", true),
    ("adguard_ext_chromium", true),
    ("adguard_ext_opera", true),
    ("ext_devbuild", false),
    ("env_devbuild", false),
    ("env_edge", false),
    ("env_firefox", false),
    ("env_legacy", false),
    ("env_safari", false),
    ("cap_html_filtering", false),
    ("false", false),
    ("ext_abp", false),
    ("adguard", false),
    ("adguard_app_android", false),
    ("adguard_app_ios", false),
    ("adguard_app_mac", false),
    ("adguard_app_windows", false),
    ("adguard_ext_android_cb", false),
    ("adguard_ext_edge", false),
    ("adguard_ext_firefox", false),
    ("adguard_ext_safari", false),
];

/// Leaves out the parts of a filter list that are meant for other browsers (`!#if`, `!#else`,
/// `!#endif`), as Brave does before a list reaches its users. The engine itself takes these lines
/// for comments and would use every part. False: the marks do not pair up, so the text is damaged.
pub fn resolve_conditions(text: &str) -> (String, bool) {
    #[derive(Clone, Copy, PartialEq)]
    enum Part {
        Used,
        LeftOut,
        /// Unknown condition: this part and its `!#else` part are both used.
        Unknown,
    }
    let mut open: Vec<Part> = Vec::new();
    let mut balanced = true;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let l = line.trim();
        let left_out = open.last() == Some(&Part::LeftOut);
        if let Some(cond) = l.strip_prefix("!#if ") {
            let (negated, name) = cond.strip_prefix('!').map_or((false, cond), |c| (true, c));
            open.push(match CONDITIONS.iter().find(|(n, _)| *n == name) {
                _ if left_out => Part::LeftOut,
                None => Part::Unknown,
                Some((_, holds)) if *holds != negated => Part::Used,
                Some(_) => Part::LeftOut,
            });
        } else if l == "!#else" {
            let outer_left_out = open.len() > 1 && open[open.len() - 2] == Part::LeftOut;
            match open.last_mut() {
                Some(p) if !outer_left_out => {
                    *p = match *p {
                        Part::Used => Part::LeftOut,
                        Part::LeftOut => Part::Used,
                        Part::Unknown => Part::Unknown,
                    }
                }
                Some(_) => {}
                None => balanced = false,
            }
        } else if l == "!#endif" {
            balanced &= open.pop().is_some();
        } else if !left_out {
            out.push_str(line);
            out.push('\n');
        }
    }
    (out, balanced && open.is_empty())
}

/// Compiles filter list texts into one engine, no list trusted. Pure; used by tests.
#[allow(dead_code)]
pub fn build_engine(list_texts: &[String]) -> (Engine, usize) {
    let lists: Vec<(String, bool)> = list_texts.iter().map(|t| (t.clone(), false)).collect();
    build_one(&lists)
}

static DISK_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// To be called after writing any file the panel shows something of.
fn disk_changed() {
    DISK_GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

type OnDisk = (FilterSettings, Vec<bool>, usize);

/// What the panel shows from disk, read again after a change (or after a few seconds: another
/// Shunno process shares these files). The panel is built for every state the toolbar gets.
fn on_disk() -> OnDisk {
    static LAST: std::sync::Mutex<Option<(u64, std::time::Instant, OnDisk)>> = std::sync::Mutex::new(None);
    let gen = DISK_GEN.load(std::sync::atomic::Ordering::SeqCst);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((g, at, d)) = last.as_ref() {
        if *g == gen && at.elapsed() < Duration::from_secs(5) {
            return d.clone();
        }
    }
    let d = (load_settings(), CATALOG.iter().map(|l| list_path(l.id).exists()).collect(), rule_lines(&user_rules_text()).count());
    *last = Some((gen, std::time::Instant::now(), d.clone()));
    d
}

/// Hosts blocked per tab since its page began, for the panel. Kept in memory only.
#[derive(Default)]
pub struct BlockLog(std::collections::BTreeMap<usize, Vec<(String, u32)>>);

const LOG_HOSTS: usize = 100;

impl BlockLog {
    pub fn note(&mut self, tab: usize, url: &str) {
        let Some(host) = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)) else { return };
        let list = self.0.entry(tab).or_default();
        if let Some(i) = list.iter().position(|e| e.0 == host) {
            list[i].1 = list[i].1.saturating_add(1);
        } else if list.len() < LOG_HOSTS {
            list.push((host, 1));
        }
    }

    pub fn list(&self, tab: usize) -> Vec<(String, u32)> {
        self.0.get(&tab).cloned().unwrap_or_default()
    }

    pub fn clear(&mut self, tab: usize) {
        self.0.remove(&tab);
    }
}

pub fn block_log() -> std::sync::MutexGuard<'static, BlockLog> {
    static LOG: std::sync::Mutex<BlockLog> = std::sync::Mutex::new(BlockLog(std::collections::BTreeMap::new()));
    LOG.lock().unwrap_or_else(|e| e.into_inner())
}

/// The exception rule that lets `host` be loaded on `page`. None for anything but plain host names,
/// so that a name cannot add options or a second rule.
pub fn allow_rule(host: &str, page: &str) -> Option<String> {
    let plain = |h: &str| !h.is_empty() && h.len() <= 253 && h.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    (plain(host) && plain(page)).then(|| format!("@@||{host}^$domain={page}"))
}

static PAUSED_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Seconds left of a pause that ends at `until`.
pub fn pause_left(until: u64, now: u64) -> u64 {
    until.saturating_sub(now)
}

/// Stops the filter lists for so long; 0 starts them again. For this run only.
pub fn pause_for(seconds: u64) {
    PAUSED_UNTIL.store(if seconds == 0 { 0 } else { now_secs() + seconds }, std::sync::atomic::Ordering::SeqCst);
}

pub fn paused_seconds() -> u64 {
    pause_left(PAUSED_UNTIL.load(std::sync::atomic::Ordering::Relaxed), now_secs())
}

fn count_rules(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('!')).count()
}

/// Who writes rules that may use uBlock Origin's trusted scriptlets: uBlock Origin and Brave.
/// Other servers' files are read without that right, whatever list they are part of.
const TRUSTED_SOURCES: &[&str] = &[
    "https://raw.githubusercontent.com/uBlockOrigin/uAssets/",
    "https://ublockorigin.github.io/uAssets/",
    "https://raw.githubusercontent.com/brave/adblock-lists/",
];

/// A list's text as the parts it is made of, each with whether it may use trusted scriptlets.
pub fn trust_parts(text: &str, trusted: bool) -> Vec<(String, bool)> {
    let sources = split_sources(text);
    if sources.is_empty() {
        return vec![(text.to_string(), trusted)];
    }
    sources.into_iter().map(|s| (s.text, trusted && TRUSTED_SOURCES.iter().any(|t| s.url.starts_with(t)))).collect()
}

/// One engine from `(text, trusted)` lists. Trusted lists get permission 1 (uBlock Origin's
/// trusted scriptlets), as Brave gives its default lists `permission_mask: 1`.
pub fn build_one(lists: &[(String, bool)]) -> (Engine, usize) {
    use adblock::resources::PermissionMask;
    let mut set = FilterSet::new(false);
    let mut rules = 0usize;
    for (text, trusted) in lists.iter().flat_map(|(text, trusted)| trust_parts(text, *trusted)) {
        // Here, where every list passes: downloaded now, stored by an earlier version, or typed by the user.
        let text = resolve_conditions(&text).0;
        rules += count_rules(&text);
        let opts = ParseOptions {
            permissions: if trusted { PermissionMask::from_bits(1) } else { PermissionMask::default() },
            ..ParseOptions::default()
        };
        set.add_filter_list(text, opts);
    }
    (Engine::new_with_filter_set(set), rules)
}

/// What happens to a request.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    Block,
    /// Blocked, with a stand-in (type, content) that keeps the site working.
    Replace(String, Vec<u8>),
    /// Goes to this address instead (`$removeparam`).
    Rewrite(String),
}

/// The list of trackers that hide behind a name of the page's own site (a CNAME record).
pub const DISGUISED: &str = "adguard-cname";

/// Host names, kept as sorted hashes: 300 000 of them take 2.4 MB.
#[derive(Default)]
pub struct HostSet(Vec<u64>);

impl HostSet {
    fn hash(host: &str) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        host.hash(&mut h);
        h.finish()
    }
    /// From the lines `||host^` of a list.
    pub fn parse(text: &str) -> HostSet {
        let mut v: Vec<u64> = text.lines().filter_map(|l| l.trim().strip_prefix("||")?.strip_suffix('^')).filter(|h| !h.is_empty() && !h.contains(['/', '*', '^'])).map(HostSet::hash).collect();
        v.sort_unstable();
        v.dedup();
        v.shrink_to_fit();
        HostSet(v)
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// `host` or a domain above it is in the list.
    pub fn has(&self, host: &str) -> bool {
        let mut rest = Some(host);
        while let Some(h) = rest.filter(|h| h.contains('.')) {
            if self.0.binary_search(&HostSet::hash(h)).is_ok() {
                return true;
            }
            rest = h.split_once('.').map(|(_, up)| up);
        }
        false
    }
}

/// `data:<type>;base64,<content>`, as adblock-rust gives a stand-in.
fn stand_in(data_url: &str) -> Option<Verdict> {
    use base64::Engine as _;
    let (mime, content) = data_url.strip_prefix("data:")?.split_once(";base64,")?;
    Some(Verdict::Replace(mime.to_string(), base64::engine::general_purpose::STANDARD.decode(content).ok()?))
}

/// Brave keeps lists with first-party protection apart from the others so that, in its default
/// "Standard" mode, a request to the page's own site is checked only against the others.
pub struct Engines {
    /// Lists with `fpp` (Brave's default lists): not applied to first-party requests.
    pub fpp: Engine,
    /// Every other list and "My filters".
    pub rest: Engine,
    pub disguised: HostSet,
}

impl Engines {
    pub fn build(fpp: &[(String, bool)], rest: &[(String, bool)]) -> (Engines, usize) {
        let (a, n1) = build_one(fpp);
        let (b, n2) = build_one(rest);
        (Engines { fpp: a, rest: b, disguised: HostSet::default() }, n1 + n2)
    }
    /// Cache body: 8 byte little endian length of the first engine, then both engines.
    pub fn serialize(&self) -> Vec<u8> {
        let a = self.fpp.serialize();
        let b = self.rest.serialize();
        let mut out = Vec::with_capacity(8 + a.len() + b.len());
        out.extend_from_slice(&(a.len() as u64).to_le_bytes());
        out.extend_from_slice(&a);
        out.extend_from_slice(&b);
        out
    }
    pub fn deserialize(body: &[u8]) -> Option<Engines> {
        let n = u64::from_le_bytes(body.get(..8)?.try_into().ok()?) as usize;
        let a = body.get(8..8usize.checked_add(n)?)?;
        let b = body.get(8 + n..)?;
        let mut fpp = Engine::default();
        let mut rest = Engine::default();
        (fpp.deserialize(a).is_ok() && rest.deserialize(b).is_ok()).then_some(Engines { fpp, rest, disguised: HostSet::default() })
    }
    pub fn use_resources(&mut self, res: &[adblock::resources::Resource]) {
        self.fpp.use_resources(res.iter().cloned());
        self.rest.use_resources(res.iter().cloned());
    }
    /// Both engines together, as in Brave (AdBlockEngineWrapper::ShouldStartRequest). In its Standard
    /// mode the `fpp` lists do not block what comes from the page's own site. An exception counts
    /// for both, whichever has it, unless a rule is marked `$important`.
    ///
    /// Address rules count from the `rest` lists only: Brave has them in its first party list alone,
    /// for the video streams of some TV stations.
    pub fn check(&self, req: &Request) -> Verdict {
        let a = self.fpp.check_network_request_subset(req, false, true);
        let (matched, excepted) = (req.is_third_party && a.filter.is_some(), a.exception.is_some());
        let mut redirect = a.redirect.filter(|_| req.is_third_party);
        let mut blocked = req.is_third_party && a.important;
        let mut rewritten = None;
        if !blocked {
            let b = self.rest.check_network_request_subset(req, matched || excepted, !excepted);
            let hit = matched || (b.filter.is_some() && !excepted);
            blocked = b.important || (hit && !excepted && b.exception.is_none());
            redirect = b.redirect.or(redirect);
            rewritten = b.rewritten_url;
            blocked |= !excepted && b.exception.is_none() && !req.is_third_party && req.hostname_hashes != req.source_hostname_hashes && self.disguised.len() > 0 && self.disguised.has(&req.hostname);
        }
        if !blocked {
            return rewritten.map_or(Verdict::Allow, Verdict::Rewrite);
        }
        redirect.and_then(|r| stand_in(&r)).unwrap_or(Verdict::Block)
    }
    /// Policies (`$csp`) for the page `url`. One that only says "sandbox" has no effect from within a page.
    pub fn policies(&self, url: &str) -> Vec<String> {
        let Ok(req) = Request::new(url, url, "document", "GET") else { return Vec::new() };
        let all = [&self.fpp, &self.rest].into_iter().filter_map(|e| e.get_csp_directives(&req));
        all.flat_map(|d| d.split(',').map(|p| p.trim().to_string()).collect::<Vec<_>>()).filter(|p| !p.is_empty() && !p.starts_with("sandbox")).collect()
    }
    pub fn scriptlets(&self, page_url: &str) -> String {
        let mut code = scriptlet_code_for(&self.fpp, page_url);
        let more = scriptlet_code_for(&self.rest, page_url);
        if !more.is_empty() {
            code.push('\n');
            code.push_str(&more);
        }
        code
    }
    /// Element hiding for `page_url`. `first`: the page's own rules; later calls (classes and ids
    /// added to the page since) return only the generic rules for those, so no rule is sent twice.
    /// `generic`: false when the lists switch generic hiding off for this page (`$generichide`, as
    /// for YouTube). As in Brave, one engine saying so covers both.
    pub fn cosmetic(&self, page_url: &str, classes: &[String], ids: &[String], first: bool) -> Cosmetic {
        let engines = [&self.fpp, &self.rest];
        let res = engines.map(|e| e.url_cosmetic_resources(page_url));
        let generic = !res.iter().any(|r| r.generichide);
        let mut selectors: Vec<String> = Vec::new();
        let (mut styled, mut actions) = (Vec::new(), Vec::new());
        for (e, r) in engines.into_iter().zip(res) {
            if generic && (!classes.is_empty() || !ids.is_empty()) {
                selectors.extend(e.hidden_class_id_selectors(classes.iter().cloned(), ids.iter().cloned(), &r.exceptions));
            }
            if first {
                selectors.extend(r.hide_selectors);
                for a in r.procedural_actions {
                    // `:style(...)` on a plain selector is CSS; the rest is up to the page script.
                    match serde_json::from_str::<ProceduralOrActionFilter>(&a).map(|f| f.as_css()) {
                        Ok(Some(rule)) => styled.push(rule),
                        Ok(None) => actions.push(a),
                        Err(_) => {}
                    }
                }
            }
        }
        actions.sort();
        styled.sort();
        let mut css = hide_css(selectors);
        for (sel, style) in styled.into_iter().filter(|(sel, style)| !sel.contains(['{', '}', '<']) && is_plain_style(style)) {
            css.push_str(&format!("{sel}{{{style}}}\n"));
        }
        Cosmetic { css, generic, actions }
    }
}

/// The resources Brave's engine uses (downloaded, signature checked), else Shunno's own small
/// set of scriptlets so that the common `##+js` rules still work before the first download.
pub fn current_resources() -> Vec<adblock::resources::Resource> {
    fs::read(filters_dir().join(RESOURCES_FILE))
        .ok()
        .and_then(|b| parse_resources(&b))
        .unwrap_or_else(crate::scriptlets::resources)
}

/// Parses a resources.json; None unless it is a JSON array holding uBlock Origin's scriptlets.
pub fn parse_resources(bytes: &[u8]) -> Option<Vec<adblock::resources::Resource>> {
    let v: Vec<adblock::resources::Resource> = serde_json::from_slice(bytes).ok()?;
    (v.len() > 50 && v.iter().any(|r| r.name == "set-constant.js")).then_some(v)
}

/// Text signed for adblock-resources.json (src/bin/sign_update.rs `resources`).
pub fn resources_message(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("shunno-adblock-resources-v1\n{}", hex::encode(Sha256::digest(bytes)))
}

/// True when `sig_hex` is the update key's signature of `bytes`.
pub fn verify_resources(bytes: &[u8], sig_hex: &str, public_key_hex: &str) -> bool {
    use ed25519_dalek::{Signature, VerifyingKey};
    let (Ok(pk), Ok(sig)) = (hex::decode(public_key_hex.trim()), hex::decode(sig_hex.trim())) else {
        return false;
    };
    let (Ok(pk), Ok(sig)) = (<[u8; 32]>::try_from(pk.as_slice()), <[u8; 64]>::try_from(sig.as_slice())) else {
        return false;
    };
    let Ok(vk) = VerifyingKey::from_bytes(&pk) else {
        return false;
    };
    vk.verify_strict(resources_message(bytes).as_bytes(), &Signature::from_bytes(&sig)).is_ok()
}

/// The scriptlet code adblock-rust assembles for `page_url` (resources must have been added).
pub fn scriptlet_code_for(engine: &Engine, page_url: &str) -> String {
    engine.url_cosmetic_resources(page_url).injected_script
}

pub struct Cosmetic {
    pub css: String,
    pub generic: bool,
    /// Rules CSS cannot express (by text, by ancestor, with something to remove), as JSON for
    /// content_guard.js.
    pub actions: Vec<String>,
}

/// As uBlock Origin takes them: a style changes how things look and loads nothing.
fn is_plain_style(style: &str) -> bool {
    !style.contains(['{', '}', '<', '\\']) && !["url(", "//", "/*"].iter().any(|x| style.to_ascii_lowercase().contains(x))
}

/// Builds the CSS that hides ad elements. Each selector becomes its own rule so one invalid
/// selector cannot disable the rest.
fn hide_css(selectors: Vec<String>) -> String {
    let mut seen = HashSet::new();
    let mut css = String::new();
    for sel in selectors.into_iter().filter(|s| seen.insert(s.clone())).take(MAX_COSMETIC_SELECTORS) {
        // Filter lists are third-party input: refuse anything that could escape a rule body.
        if sel.contains(['{', '}', '<']) || sel.trim().is_empty() {
            continue;
        }
        css.push_str(&sel);
        css.push_str("{display:none !important}\n");
    }
    css
}

impl Blocker {
    pub fn set_status(&self, s: String) {
        if let Ok(mut st) = self.status.lock() {
            *st = s;
        }
    }

    pub fn status(&self) -> String {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// A one line result for the Content Blocker panel (import, export, picker).
    pub fn set_notice(&self, s: String) {
        if let Ok(mut n) = self.notice.lock() {
            *n = s;
        }
    }

    /// Shown as "Updating…" in the panel from the moment a change is requested.
    pub fn mark_busy(&self) {
        self.busy.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn has_lists(&self) -> bool {
        self.engine.read().map(|e| e.is_some()).unwrap_or(false)
    }

    pub fn view(&self) -> FiltersView {
        let (st, have, user_rules) = on_disk();
        FiltersView {
            lists: CATALOG
                .iter()
                .zip(have)
                .map(|(l, have)| ListView {
                    id: l.id,
                    name: l.name,
                    group: l.group,
                    on: st.is_on(l.id),
                    have,
                    included_in: included_in(&st, l.id).and_then(|o| CATALOG.iter().find(|c| c.id == o)).map(|c| c.name),
                })
                .collect(),
            auto_update: st.auto_update,
            interval_days: st.interval_days,
            user_rules,
            status: self.status(),
            notice: self.notice.lock().map(|n| n.clone()).unwrap_or_default(),
            busy: self.busy.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

    fn summary(&self, settings: &FilterSettings, rules: Option<usize>) -> String {
        let eff = settings.effective();
        let n = eff.len();
        let lists = match n {
            0 => "No lists".to_string(),
            1 => CATALOG.iter().find(|l| l.id == eff[0]).map(|l| l.name.to_string()).unwrap_or_default(),
            2 => eff
                .iter()
                .filter_map(|id| CATALOG.iter().find(|l| l.id == *id).map(|l| l.name))
                .collect::<Vec<_>>()
                .join(" + "),
            n => format!("{} lists", n),
        };
        let user = rule_lines(&user_rules_text()).count();
        let mut out = lists;
        if user > 0 {
            out.push_str(&format!(", {} of my filters", user));
        }
        let mut detail = Vec::new();
        if let Some(r) = rules {
            detail.push(format!("{} rules", r));
        }
        detail.push(updated_label(settings));
        format!("{} ({})", out, detail.join(", "))
    }

    /// Loads the cached engine from disk (fast, no network). Call off the UI thread. A cache built
    /// from other lists or other user rules is recompiled from the lists on disk when they are all
    /// there; otherwise the next refresh downloads what is missing.
    /// True: the engine now in use is of other lists or rules than the ones chosen, and can be built
    /// anew from what is on disk (`rebuild`). That takes seconds, and pages wait for this function.
    pub fn load_cache(&self) -> bool {
        let settings = load_settings();
        let user = user_rules_text();
        let key_now = build_key(&settings, &user);
        let key_file = fs::read_to_string(filters_dir().join(KEY_FILE)).ok();
        let key_ok = key_file.as_deref().map(str::trim) == Some(key_now.as_str());
        let can_rebuild = self.missing_lists(&settings).is_empty();
        let nothing_chosen = settings.effective().is_empty() && rule_lines(&user).next().is_none();
        if let Ok(bytes) = fs::read(cache_path()).and_then(|b| if nothing_chosen { Err(std::io::ErrorKind::NotFound.into()) } else { Ok(b) }) {
            if let Some(mut engine) = unwrap_cache(&bytes).and_then(Engines::deserialize) {
                engine.use_resources(&current_resources());
                engine.disguised = stored_disguised(&settings);
                self.put(Some(engine));
                self.set_status(self.summary(&settings, None));
                return !key_ok && can_rebuild;
            }
            let _ = fs::remove_file(cache_path());
        }
        if can_rebuild {
            if let Err(e) = self.rebuild() {
                self.set_status(format!("Built-in list in use: {}", e));
            }
        } else {
            self.set_status("Built-in list (downloading filter lists)".to_string());
        }
        false
    }

    /// Puts an engine in use for every page that opens from now on.
    pub fn put(&self, engine: Option<Engines>) {
        if let Ok(mut slot) = self.engine.write() {
            *slot = engine.map(Arc::new);
        }
        self.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }

    /// Changes when other rules are in use: open tabs then get the new ones for their next page.
    pub fn generation(&self) -> u64 {
        self.generation.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Whether pages may open. One that came before the lists are loaded would run without their
    /// rules, and a site like YouTube then stays that way: it never loads its page again.
    pub fn ready(&self) -> bool {
        self.gate_open.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn open_gate(&self) {
        self.gate_open.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn missing_lists(&self, settings: &FilterSettings) -> Vec<&'static ListInfo> {
        let eff = settings.effective();
        CATALOG.iter().filter(|l| eff.contains(&l.id) && !list_path(l.id).exists()).collect()
    }

    /// Brave's scriptlet resources are on disk (signature checked when saved).
    pub fn has_resources(&self) -> bool {
        filters_dir().join(RESOURCES_FILE).exists()
    }

    /// What a look at the clock says is due: everything when a list in use, the scriptlet resources
    /// or any engine at all is missing, else what the settings say (`update_due`). After a failed
    /// update the next try is an hour later.
    pub fn due(&self) -> Option<Update> {
        if now_secs() < self.retry_at.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let settings = load_settings();
        if settings.enabled.is_empty() {
            return None;
        }
        if !self.missing_lists(&settings).is_empty() || !self.has_lists() || !self.has_resources() {
            return Some(Update::All);
        }
        update_due(&settings, now_secs())
    }

    /// Compiles the enabled lists on disk plus "My filters", caches the engine and swaps it in.
    /// Blocking; call off the UI thread.
    pub fn rebuild(&self) -> Result<usize, String> {
        let _guard = self.work.lock().unwrap_or_else(|e| e.into_inner());
        self.rebuild_locked()
    }

    fn rebuild_locked(&self) -> Result<usize, String> {
        let settings = load_settings();
        let user = user_rules_text();
        // A list chosen but not downloaded yet (offline): keep the engine in use rather than replace
        // it with one that lacks that list. The next successful download recompiles.
        let missing = self.missing_lists(&settings);
        if !missing.is_empty() && self.has_lists() {
            let names: Vec<&str> = missing.iter().map(|l| l.name).collect();
            self.set_status(format!("Waiting to download {}; current rules stay in use", names.join(", ")));
            return Err(format!("not downloaded yet: {}", names.join(", ")));
        }
        let mut fpp: Vec<(String, bool)> = Vec::new();
        let mut rest: Vec<(String, bool)> = Vec::new();
        let disguised = stored_disguised(&settings);
        for l in CATALOG.iter().filter(|l| l.id != DISGUISED && settings.effective().contains(&l.id)) {
            if let Ok(t) = fs::read_to_string(list_path(l.id)) {
                if l.fpp { fpp.push((t, l.trusted)) } else { rest.push((t, l.trusted)) }
            }
        }
        if rule_lines(&user).next().is_some() {
            rest.push((user.clone(), false));
        }
        if fpp.is_empty() && rest.is_empty() && disguised.len() == 0 {
            // Nothing chosen: block nothing beyond the small built-in matcher.
            self.put(None);
            let _ = fs::remove_file(cache_path());
            let _ = fs::remove_file(filters_dir().join(KEY_FILE));
            self.set_status("No filter lists chosen (built-in list in use)".to_string());
            return Ok(0);
        }
        let key = build_key(&settings, &user);
        let (engine, rules) = Engines::build(&fpp, &rest);
        let bytes = engine.serialize();
        let _ = crate::state::write_atomic(&cache_path(), &wrap_cache(&bytes));
        let _ = crate::state::write_atomic(&filters_dir().join(KEY_FILE), key.as_bytes());
        // Swap in the compact deserialized form: much smaller than the freshly built engine.
        let mut engine = Engines::deserialize(&bytes).unwrap_or(engine);
        engine.use_resources(&current_resources());
        let rules = rules + disguised.len();
        engine.disguised = disguised;
        self.put(Some(engine));
        self.set_status(self.summary(&settings, Some(rules)));
        remove_unused_files(&settings);
        disk_changed();
        Ok(rules)
    }

    /// Brings the lists in use up to date and recompiles when anything changed. `only_missing`: the
    /// user changed the choice of lists, so only what is not on disk is downloaded.
    pub async fn refresh(&self, client: &reqwest::Client, what: Update, only_missing: bool) -> Result<usize, String> {
        use std::sync::atomic::Ordering::Relaxed;
        self.refreshing.fetch_add(1, Relaxed);
        self.busy.store(true, Relaxed);
        let gate = self.refresh_gate.lock().await;
        let r = self.refresh_inner(client, what, only_missing).await;
        self.retry_at.store(if r.is_err() { now_secs() + 3600 } else { 0 }, Relaxed);
        drop(gate);
        if self.refreshing.fetch_sub(1, Relaxed) == 1 {
            self.busy.store(false, Relaxed);
        }
        r
    }

    async fn refresh_inner(&self, client: &reqwest::Client, what: Update, only_missing: bool) -> Result<usize, String> {
        use futures_util::StreamExt;
        let settings = load_settings();
        let eff = settings.effective();
        let mut errors = Vec::new();
        let key_file = filters_dir().join(KEY_FILE);
        let in_step = fs::read_to_string(&key_file).is_ok_and(|k| k.trim() == build_key(&settings, &user_rules_text()));
        let mut changed = only_missing || !self.has_lists() || !in_step;
        for l in CATALOG.iter().filter(|l| eff.contains(&l.id)) {
            let stored = fs::read_to_string(list_path(l.id)).ok();
            if only_missing && stored.is_some() {
                continue;
            }
            let before = split_sources(stored.as_deref().unwrap_or(""));
            let mut looks = Vec::new();
            for &url in l.urls {
                let old = before.iter().find(|s| s.url == url).cloned();
                let skip = what == Update::Quick && old.is_some() && !is_quick_source(url);
                looks.push(update_source(client.clone(), url, old, skip));
            }
            // Several at a time, the results in the list's own order.
            let found: Vec<(Option<Source>, Option<String>)> = futures_util::stream::iter(looks).buffered(6).collect().await;
            let failed = found.iter().any(|(_, e)| e.is_some());
            let mut sources = Vec::new();
            for (source, error) in found {
                sources.extend(source);
                errors.extend(error);
            }
            if failed && before.is_empty() && stored.is_some() {
                continue; // a text from before v2.56.0: replaced once every part of it has arrived
            }
            let text = join_sources(&sources);
            // Guard against captive portals and error pages masquerading as lists.
            if stored.as_deref() != Some(text.as_str()) && looks_like_list(&text) {
                changed |= split_texts(&before) != split_texts(&sources);
                let _ = crate::state::write_atomic(&list_path(l.id), text.as_bytes());
            } else if stored.is_none() {
                errors.push(format!("{}: nothing usable was received", l.name));
            }
        }
        // Scriptlets and redirect resources, as Brave ships them (the lists above refer to them).
        if !(only_missing && self.has_resources()) && !settings.enabled.is_empty() {
            match fetch_resources(client).await {
                Ok(new) => changed |= new,
                Err(e) => errors.push(format!("Scriptlet resources: {}", e)),
            }
        }
        if errors.is_empty() && !only_missing {
            let now = now_secs();
            update_settings(|s| match what {
                Update::All => (s.last_update, s.last_quick) = (now, now),
                Update::Quick => s.last_quick = now,
            });
        }
        let built = if changed {
            tokio::task::spawn_blocking(|| global().rebuild()).await.map_err(|e| e.to_string())?
        } else {
            // The files may carry new version marks: the engine built from the same rules stays current.
            let _ = crate::state::write_atomic(&key_file, build_key(&settings, &user_rules_text()).as_bytes());
            self.set_status(self.summary(&load_settings(), None));
            Ok(0)
        };
        if !errors.is_empty() {
            let kept = if self.has_lists() { "what is there stays in use" } else { "built-in list in use" };
            let msg = format!("{} of the list files could not be updated ({}): {}", errors.len(), kept, errors.join("; "));
            self.set_status(msg.clone());
            return Err(msg);
        }
        built
    }

    /// Turns a catalog list on or off. Returns false for an unknown id.
    pub fn set_list(&self, id: &str, on: bool) -> bool {
        if !CATALOG.iter().any(|l| l.id == id) {
            return false;
        }
        update_settings(|s| {
            s.enabled.retain(|e| e != id);
            if on {
                s.enabled.push(id.to_string());
            }
        });
        true
    }

    /// Filter list choices, automatic updates and the interval back to their defaults. Downloaded
    /// lists and "My filters" are kept.
    pub fn reset_settings(&self) {
        update_settings(|s| {
            let d = FilterSettings::default();
            s.enabled = d.enabled;
            s.auto_update = d.auto_update;
            s.interval_days = d.interval_days;
        });
    }

    /// The choice of lists from a backup.
    pub fn use_choice(&self, from: FilterSettings) {
        let from = from.normalized();
        update_settings(|s| (s.enabled, s.auto_update, s.interval_days) = (from.enabled, from.auto_update, from.interval_days));
    }

    pub fn set_auto_update(&self, on: bool) {
        update_settings(|s| s.auto_update = on);
    }

    pub fn set_interval(&self, days: u32) {
        if INTERVALS.contains(&days) {
            update_settings(|s| s.interval_days = days);
        }
    }

    /// Replaces "My filters". Returns the lines the engine cannot use.
    pub fn save_user_rules(&self, text: &str) -> Vec<(usize, String)> {
        let clean = clean_user_text(text);
        let path = filters_dir().join(USER_FILE);
        if read_rules(&path).is_err() {
            return invalid_rules(&clean);
        }
        disk_changed();
        if clean.is_empty() {
            let _ = fs::remove_file(&path);
        } else {
            let _ = crate::state::write_atomic(&path, clean.as_bytes());
        }
        invalid_rules(&clean)
    }

    /// Adds rules to "My filters", skipping those already there. Returns how many were added.
    pub fn add_user_rules(&self, text: &str) -> usize {
        let Ok(current) = read_rules(&filters_dir().join(USER_FILE)) else { return 0 };
        let have: HashSet<String> = current.lines().map(|l| l.trim().to_string()).collect();
        let mut seen = HashSet::new();
        let new: Vec<String> = clean_user_text(text)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !have.contains(l) && seen.insert(l.clone()))
            .collect();
        if new.is_empty() {
            return 0;
        }
        let mut merged = current.trim_end().to_string();
        if !merged.is_empty() {
            merged.push('\n');
        }
        merged.push_str(&new.join("\n"));
        self.save_user_rules(&merged);
        new.iter().filter(|l| !l.starts_with('!')).count()
    }

    fn engine(&self) -> Option<Arc<Engines>> {
        self.engine.read().ok().and_then(|e| e.clone())
    }

    /// `req_type` uses adblock names: script, image, stylesheet, font, media, xmlhttprequest,
    /// websocket, ping, subdocument, other.
    /// `method`: the HTTP method, for rules limited with `$method=`.
    pub fn verdict(&self, url: &str, source_url: &str, req_type: &str, method: &str) -> Verdict {
        if paused_seconds() > 0 {
            return Verdict::Allow;
        }
        match self.engine() {
            Some(engine) => Request::new(url, source_url, req_type, method).map_or(Verdict::Allow, |req| engine.check(&req)),
            None if is_blocked_ad_url(url) => Verdict::Block,
            None => Verdict::Allow,
        }
    }

    /// The page's `$csp` rules.
    pub fn policies_for(&self, page_url: &str) -> Vec<String> {
        self.engine().filter(|_| paused_seconds() == 0).map(|e| e.policies(page_url)).unwrap_or_default()
    }

    /// Script for the page's `##+js(...)` rules (empty when none apply or no lists are loaded).
    pub fn scriptlets_for(&self, page_url: &str) -> String {
        match self.engine().filter(|_| paused_seconds() == 0) {
            Some(e) => e.scriptlets(page_url),
            None => String::new(),
        }
    }

    /// CSS hiding ad containers on `page_url`; empty when lists are not loaded yet.
    pub fn cosmetic(&self, page_url: &str, classes: &[String], ids: &[String], first: bool) -> Cosmetic {
        self.engine().filter(|_| paused_seconds() == 0)
            .map(|e| e.cosmetic(page_url, classes, ids, first))
            .unwrap_or(Cosmetic { css: String::new(), generic: true, actions: Vec::new() })
    }
}

/// The disguised trackers, if that list is on. Not part of the engine: as rules they would cost
/// some 30 MB of memory, and they only count on their own site.
fn stored_disguised(settings: &FilterSettings) -> HostSet {
    let on = settings.effective().contains(&DISGUISED);
    fs::read_to_string(list_path(DISGUISED)).ok().filter(|_| on).map(|t| HostSet::parse(&t)).unwrap_or_default()
}

/// Deletes list texts that are no longer used and engine caches of earlier versions (tens of MB
/// after a few changes of lists). A list switched on again is downloaded again.
fn remove_unused_files(settings: &FilterSettings) {
    let used = settings.effective();
    let Ok(dir) = fs::read_dir(filters_dir()) else { return };
    for f in dir.flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if is_unused_file(&name, &used) {
            let _ = fs::remove_file(f.path());
        }
    }
}

/// `used`: ids of the lists in use. Only names this module writes itself are ever named unused.
pub fn is_unused_file(name: &str, used: &[&str]) -> bool {
    if let Some(id) = name.strip_prefix("list-").and_then(|n| n.strip_suffix(".txt")) {
        return !used.contains(&id);
    }
    name.starts_with("engine-adblock-") && name.ends_with(".dat") && name != CACHE_FILE
}

/// One downloaded file of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub url: String,
    /// The server's mark for this version (ETag, else the date), sent back to ask "changed since?".
    pub version: String,
    pub text: String,
}

/// Starts a source inside a list's text. A comment to the engine.
const SOURCE_MARK: &str = "! shunno source ";

/// The text of a list from its sources, each after a line naming it.
pub fn join_sources(sources: &[Source]) -> String {
    let mut out = String::new();
    for s in sources {
        out.push_str(&format!("{SOURCE_MARK}{}\t{}\n", s.url, s.version));
        // A file cannot pass a part of itself off as another source.
        for line in s.text.lines().filter(|l| !l.starts_with(SOURCE_MARK)) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The sources in a stored list. None in a text without marks (from before v2.56.0).
pub fn split_sources(text: &str) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for line in text.lines() {
        if let Some(mark) = line.strip_prefix(SOURCE_MARK) {
            let (url, version) = mark.split_once('\t').unwrap_or((mark, ""));
            out.push(Source { url: url.to_string(), version: version.to_string(), text: String::new() });
        } else if let Some(s) = out.last_mut() {
            s.text.push_str(line);
            s.text.push('\n');
        }
    }
    out
}

fn split_texts(sources: &[Source]) -> Vec<&str> {
    sources.iter().map(|s| s.text.as_str()).collect()
}

/// Unpacks a gzip body of at most `cap` bytes; the size a file claims for itself is not believed.
pub fn unpack(packed: &[u8], cap: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = Vec::new();
    flate2::read::MultiGzDecoder::new(packed).take(cap as u64 + 1).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() > cap {
        return Err("too large".to_string());
    }
    Ok(out)
}

/// GET with a size limit, compressed when the server can (stops as soon as the total passes `cap`).
/// `version`: the mark of the copy already here; None when the server says it is still the same.
async fn fetch_capped(client: &reqwest::Client, url: &str, cap: usize, version: &str) -> Result<Option<(Vec<u8>, String)>, String> {
    let mut rb = client.get(url).header("Accept-Encoding", "gzip").timeout(Duration::from_secs(60));
    if !version.is_empty() {
        // An ETag is quoted; a date is not.
        rb = rb.header(if version.ends_with('"') { "If-None-Match" } else { "If-Modified-Since" }, version);
    }
    let mut resp = rb.send().await.map_err(|e| e.to_string())?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED && !version.is_empty() {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let head = |n: &str| resp.headers().get(n).and_then(|v| v.to_str().ok()).map(str::trim).unwrap_or("").to_string();
    let mark = Some(head("etag")).filter(|e| e.ends_with('"')).unwrap_or_else(|| head("last-modified"));
    let packed = head("content-encoding").eq_ignore_ascii_case("gzip");
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len() + chunk.len() > cap {
            return Err("too large".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    if packed {
        bytes = unpack(&bytes, cap)?;
    }
    Ok(Some((bytes, mark.replace(['\t', '\r', '\n'], " "))))
}

/// Not an HTML page (captive portal, error page). Used for each source of a list.
pub fn looks_like_source(text: &str) -> bool {
    let head: String = text.chars().take(2048).collect::<String>().to_ascii_lowercase();
    !(head.trim_start().starts_with('<') || head.contains("<html") || head.contains("<!doctype"))
}

/// The newest copy of one file of a list, or the one already here (`old`) with the reason.
async fn update_source(client: reqwest::Client, url: &'static str, old: Option<Source>, skip: bool) -> (Option<Source>, Option<String>) {
    if skip {
        return (old, None);
    }
    let version = old.as_ref().map(|o| o.version.clone()).unwrap_or_default();
    match fetch_source(&client, url, &version).await {
        Ok(Some(new)) => (Some(new), None),
        Ok(None) => (old, None),
        // One server that does not answer holds back only its own file.
        Err(e) => (old, Some(format!("{url}: {e}"))),
    }
}

/// One file of a list; None when it is the one already here (`version`).
async fn fetch_source(client: &reqwest::Client, url: &str, version: &str) -> Result<Option<Source>, String> {
    let Some((bytes, version)) = fetch_capped(client, url, MAX_LIST_BYTES, version).await? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    if !looks_like_source(&text) {
        return Err("the answer is not a filter list".to_string());
    }
    let (text, balanced) = resolve_conditions(&text);
    if !balanced {
        return Err("the list arrived damaged".to_string());
    }
    Ok(Some(Source { url: url.to_string(), version, text }))
}

/// Downloads adblock-resources.json and its signature; saves it only when the signature is the
/// update key's (the scripts in it run in every page).
/// False when the ones here are already the current ones.
async fn fetch_resources(client: &reqwest::Client) -> Result<bool, String> {
    let key = crate::updater::UPDATE_PUBLIC_KEY_HEX;
    if key.is_empty() {
        return Err("no signing key in this build".to_string());
    }
    let (file, sig_file) = (filters_dir().join(RESOURCES_FILE), filters_dir().join(RESOURCES_SIG_FILE));
    let get = |url: &'static str, cap: usize| async move { Ok::<_, String>(fetch_capped(client, url, cap, "").await?.map(|(b, _)| b).unwrap_or_default()) };
    let sig = String::from_utf8_lossy(&get(RESOURCES_SIG_URL, 1024).await?).trim().to_string();
    if file.exists() && fs::read_to_string(&sig_file).is_ok_and(|s| s.trim() == sig) {
        return Ok(false);
    }
    let body = get(RESOURCES_URL, MAX_RESOURCES_BYTES).await?;
    if !verify_resources(&body, &sig, key) {
        return Err("signature does not match".to_string());
    }
    if parse_resources(&body).is_none() {
        return Err("not a resources file".to_string());
    }
    crate::state::write_atomic(&file, &body).map_err(|e| e.to_string())?;
    let _ = crate::state::write_atomic(&sig_file, sig.as_bytes());
    Ok(true)
}

fn last_update_age(settings: &FilterSettings) -> Option<Duration> {
    let t = if settings.last_update > 0 {
        UNIX_EPOCH + Duration::from_secs(settings.last_update)
    } else {
        // Before the first full update: the oldest list on disk, else the (pre v2.31) cache file.
        settings
            .effective()
            .into_iter()
            .filter_map(|id| fs::metadata(list_path(id)).and_then(|m| m.modified()).ok())
            .min()
            .or_else(|| fs::metadata(cache_path()).and_then(|m| m.modified()).ok())?
    };
    SystemTime::now().duration_since(t).ok()
}

fn updated_label(settings: &FilterSettings) -> String {
    match last_update_age(settings).map(|d| d.as_secs() / 86_400) {
        None => "not downloaded yet".to_string(),
        Some(0) => "updated today".to_string(),
        Some(1) => "updated yesterday".to_string(),
        Some(n) => format!("updated {} days ago", n),
    }
}
