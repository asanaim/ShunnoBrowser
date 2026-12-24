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
    ListInfo { id: "ubo-badware", name: "uBlock filters: Badware risks", group: "Security", urls: &["https://ublockorigin.github.io/uAssets/filters/badware.txt"], default_on: false, trusted: true, fpp: true },
    ListInfo { id: "cookies", name: "EasyList Cookie List", group: "Annoyances", urls: &["https://secure.fanboy.co.nz/fanboy-cookiemonster.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "social", name: "Fanboy\u{2019}s Social Blocking List", group: "Annoyances", urls: &["https://easylist.to/easylist/fanboy-social.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "annoyance", name: "Fanboy\u{2019}s Annoyance List", group: "Annoyances", urls: &["https://easylist.to/easylist/fanboy-annoyance.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "indianlist", name: "IndianList (Bengali, Hindi and more)", group: "Regional", urls: &["https://easylist-downloads.adblockplus.org/indianlist.txt"], default_on: false, trusted: false, fpp: false },
    ListInfo { id: "ubo-unbreak", name: "uBlock filters: Unbreak", group: "Fixes", urls: &["https://ublockorigin.github.io/uAssets/filters/unbreak.txt"], default_on: false, trusted: true, fpp: true },
];

/// Catalog revision kept in settings.json: below this, the Brave default lists are added once
/// to an existing choice (the lists chosen before stay as they were).
pub const CATALOG_REV: u32 = 2;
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
/// EasyList and EasyPrivacy declare "Expires: 4 days"; checking every 4 days follows the lists.
fn default_interval() -> u32 {
    4
}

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
    /// `CATALOG_REV` this choice was last brought up to date with (0 = before v2.49.6).
    #[serde(default)]
    pub catalog_rev: u32,
}

impl Default for FilterSettings {
    fn default() -> Self {
        FilterSettings { enabled: default_enabled(), auto_update: true, interval_days: default_interval(), last_update: 0, catalog_rev: CATALOG_REV }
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
            if !self.enabled.is_empty() {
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
    if let Ok(json) = serde_json::to_string_pretty(s) {
        let _ = crate::state::write_atomic(&filters_dir().join(SETTINGS_FILE), json.as_bytes());
    }
}

pub fn user_rules_text() -> String {
    fs::read_to_string(filters_dir().join(USER_FILE)).unwrap_or_default()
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
    h.update(b"#v2-fpp-trust#");
    h.update(b"#user#");
    h.update(user.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

/// Compiles filter list texts into one engine, no list trusted. Pure; used by tests.
#[allow(dead_code)]
pub fn build_engine(list_texts: &[String]) -> (Engine, usize) {
    let lists: Vec<(String, bool)> = list_texts.iter().map(|t| (t.clone(), false)).collect();
    build_one(&lists)
}

fn count_rules(text: &str) -> usize {
    text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('!')).count()
}

/// One engine from `(text, trusted)` lists. Trusted lists get permission 1 (uBlock Origin's
/// trusted scriptlets), as Brave gives its default lists `permission_mask: 1`.
pub fn build_one(lists: &[(String, bool)]) -> (Engine, usize) {
    use adblock::resources::PermissionMask;
    let mut set = FilterSet::new(false);
    let mut rules = 0usize;
    for (text, trusted) in lists {
        rules += count_rules(text);
        let opts = ParseOptions {
            permissions: if *trusted { PermissionMask::from_bits(1) } else { PermissionMask::default() },
            ..ParseOptions::default()
        };
        set.add_filter_list(text.clone(), opts);
    }
    (Engine::new_with_filter_set(set), rules)
}

/// Brave keeps lists with first-party protection apart from the others so that, in its default
/// "Standard" mode, a request to the page's own site is checked only against the others.
pub struct Engines {
    /// Lists with `fpp` (Brave's default lists): not applied to first-party requests.
    pub fpp: Engine,
    /// Every other list and "My filters".
    pub rest: Engine,
}

impl Engines {
    pub fn build(fpp: &[(String, bool)], rest: &[(String, bool)]) -> (Engines, usize) {
        let (a, n1) = build_one(fpp);
        let (b, n2) = build_one(rest);
        (Engines { fpp: a, rest: b }, n1 + n2)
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
        (fpp.deserialize(a).is_ok() && rest.deserialize(b).is_ok()).then_some(Engines { fpp, rest })
    }
    pub fn use_resources(&mut self, res: &[adblock::resources::Resource]) {
        self.fpp.use_resources(res.iter().cloned());
        self.rest.use_resources(res.iter().cloned());
    }
    /// Brave Standard mode: first-party requests skip the `fpp` lists.
    pub fn check(&self, req: &Request) -> bool {
        (req.is_third_party && self.fpp.check_network_request(req).should_block()) || self.rest.check_network_request(req).should_block()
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
        for (e, r) in engines.into_iter().zip(res) {
            if generic && (!classes.is_empty() || !ids.is_empty()) {
                selectors.extend(e.hidden_class_id_selectors(classes.iter().cloned(), ids.iter().cloned(), &r.exceptions));
            }
            if first {
                selectors.extend(r.hide_selectors);
            }
        }
        Cosmetic { css: hide_css(selectors), generic }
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
        let st = load_settings();
        FiltersView {
            lists: CATALOG
                .iter()
                .map(|l| ListView {
                    id: l.id,
                    name: l.name,
                    group: l.group,
                    on: st.is_on(l.id),
                    have: list_path(l.id).exists(),
                    included_in: included_in(&st, l.id).and_then(|o| CATALOG.iter().find(|c| c.id == o)).map(|c| c.name),
                })
                .collect(),
            auto_update: st.auto_update,
            interval_days: st.interval_days,
            user_rules: rule_lines(&user_rules_text()).count(),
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
    pub fn load_cache(&self) {
        let settings = load_settings();
        let user = user_rules_text();
        let key_now = build_key(&settings, &user);
        let key_file = fs::read_to_string(filters_dir().join(KEY_FILE)).ok();
        // Before v2.31 there was no key: that cache holds EasyList + EasyPrivacy and no user rules.
        let legacy = key_file.is_none() && settings.enabled == default_enabled() && rule_lines(&user).next().is_none();
        let key_ok = key_file.as_deref().map(str::trim) == Some(key_now.as_str()) || legacy;
        let can_rebuild = self.missing_lists(&settings).is_empty();
        if !key_ok && can_rebuild {
            if let Err(e) = self.rebuild() {
                self.set_status(format!("Built-in list in use: {}", e));
            }
            return;
        }
        // Up to date, or out of date with a list still to download: the cached engine is used until
        // the download (is_stale is true then) recompiles.
        if let Ok(bytes) = fs::read(cache_path()) {
            if let Some(mut engine) = unwrap_cache(&bytes).and_then(Engines::deserialize) {
                engine.use_resources(&current_resources());
                if let Ok(mut slot) = self.engine.write() {
                    *slot = Some(Arc::new(engine));
                }
                self.set_status(self.summary(&settings, None));
                return;
            }
            let _ = fs::remove_file(cache_path());
        }
        self.set_status("Built-in list (downloading filter lists)".to_string());
    }

    fn missing_lists(&self, settings: &FilterSettings) -> Vec<&'static ListInfo> {
        let eff = settings.effective();
        CATALOG.iter().filter(|l| eff.contains(&l.id) && !list_path(l.id).exists()).collect()
    }

    /// Brave's scriptlet resources are on disk (signature checked when saved).
    pub fn has_resources(&self) -> bool {
        filters_dir().join(RESOURCES_FILE).exists()
    }

    /// True when a download is due: an enabled list is not on disk, nothing is loaded yet, the
    /// scriptlet resources are not on disk, or automatic updates are on and the interval has passed.
    pub fn is_stale(&self) -> bool {
        let settings = load_settings();
        if !self.missing_lists(&settings).is_empty() && !legacy_cache_covers(&settings) {
            return true;
        }
        if !self.has_lists() && !settings.enabled.is_empty() {
            return true;
        }
        // Lists are there but Brave's scriptlet resources are not (first download failed, or an
        // install from before v2.49.6 whose lists are still current): fetch them now.
        if !settings.enabled.is_empty() && !filters_dir().join(RESOURCES_FILE).exists() {
            return true;
        }
        if !settings.auto_update {
            return false;
        }
        last_update_age(&settings).map(|age| age > Duration::from_secs(settings.interval_days as u64 * 86_400)).unwrap_or(true)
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
        for l in CATALOG.iter().filter(|l| settings.effective().contains(&l.id)) {
            if let Ok(t) = fs::read_to_string(list_path(l.id)) {
                if l.fpp { fpp.push((t, l.trusted)) } else { rest.push((t, l.trusted)) }
            }
        }
        if rule_lines(&user).next().is_some() {
            rest.push((user.clone(), false));
        }
        if fpp.is_empty() && rest.is_empty() {
            // Nothing chosen: block nothing beyond the small built-in matcher.
            if let Ok(mut slot) = self.engine.write() {
                *slot = None;
            }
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
        if let Ok(mut slot) = self.engine.write() {
            *slot = Some(Arc::new(engine));
        }
        self.set_status(self.summary(&settings, Some(rules)));
        remove_unused_files(&settings);
        Ok(rules)
    }

    /// Downloads enabled lists (all of them, or only those not on disk) and recompiles. A list
    /// that fails to download keeps its previous text; the error is reported in the status.
    pub async fn refresh(&self, client: &reqwest::Client, only_missing: bool) -> Result<usize, String> {
        use std::sync::atomic::Ordering::Relaxed;
        self.refreshing.fetch_add(1, Relaxed);
        self.busy.store(true, Relaxed);
        let gate = self.refresh_gate.lock().await;
        let r = self.refresh_inner(client, only_missing).await;
        drop(gate);
        if self.refreshing.fetch_sub(1, Relaxed) == 1 {
            self.busy.store(false, Relaxed);
        }
        r
    }

    async fn refresh_inner(&self, client: &reqwest::Client, only_missing: bool) -> Result<usize, String> {
        let settings = load_settings();
        let mut errors = Vec::new();
        let mut fetched = 0usize;
        let eff = settings.effective();
        for l in CATALOG.iter().filter(|l| eff.contains(&l.id)) {
            if only_missing && list_path(l.id).exists() {
                continue;
            }
            match fetch_list(client, l).await {
                Ok(text) => {
                    let _ = crate::state::write_atomic(&list_path(l.id), text.as_bytes());
                    fetched += 1;
                }
                Err(e) => errors.push(format!("{}: {}", l.name, e)),
            }
        }
        // Scriptlets and redirect resources, as Brave ships them (the lists above refer to them).
        if !(only_missing && filters_dir().join(RESOURCES_FILE).exists()) {
            if let Err(e) = fetch_resources(client).await {
                errors.push(format!("Scriptlet resources: {}", e));
            }
        }
        if fetched > 0 && !only_missing {
            let now = now_secs();
            update_settings(|s| s.last_update = now);
        }
        let built = tokio::task::spawn_blocking(|| global().rebuild()).await.map_err(|e| e.to_string())?;
        if !errors.is_empty() {
            let kept = if self.has_lists() { "other lists in use" } else { "built-in list in use" };
            let msg = format!("Update failed for {} ({}): {}", errors.len(), kept, errors.join("; "));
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
        if clean.is_empty() {
            let _ = fs::remove_file(&path);
        } else {
            let _ = crate::state::write_atomic(&path, clean.as_bytes());
        }
        invalid_rules(&clean)
    }

    /// Adds rules to "My filters", skipping those already there. Returns how many were added.
    pub fn add_user_rules(&self, text: &str) -> usize {
        let current = user_rules_text();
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
    pub fn should_block(&self, url: &str, source_url: &str, req_type: &str, method: &str) -> bool {
        match self.engine() {
            Some(engine) => match Request::new(url, source_url, req_type, method) {
                Ok(req) => engine.check(&req),
                Err(_) => false,
            },
            None => is_blocked_ad_url(url),
        }
    }

    /// CSS hiding ad containers on `page_url`; empty when lists are not loaded yet.
    /// Script for the page's `##+js(...)` rules (empty when none apply or no lists are loaded).
    pub fn scriptlets_for(&self, page_url: &str) -> String {
        match self.engine() {
            Some(e) => e.scriptlets(page_url),
            None => String::new(),
        }
    }

    pub fn cosmetic(&self, page_url: &str, classes: &[String], ids: &[String], first: bool) -> Cosmetic {
        self.engine()
            .map(|e| e.cosmetic(page_url, classes, ids, first))
            .unwrap_or(Cosmetic { css: String::new(), generic: true })
    }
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

/// The pre v2.31 cache (EasyList + EasyPrivacy, no key) covers the default selection, so its
/// list texts not being on disk is no reason to download before the weekly refresh.
fn legacy_cache_covers(settings: &FilterSettings) -> bool {
    settings.enabled == default_enabled()
        && !filters_dir().join(KEY_FILE).exists()
        && cache_path().exists()
        && rule_lines(&user_rules_text()).next().is_none()
}

/// GET with the size cap, also for chunked responses (stops as soon as the total passes `cap`).
async fn fetch_capped(client: &reqwest::Client, url: &str, cap: usize) -> Result<Vec<u8>, String> {
    let resp = client.get(url).timeout(Duration::from_secs(60)).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    if resp.content_length().is_some_and(|n| n as usize > cap) {
        return Err("too large".to_string());
    }
    let mut resp = resp;
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        if bytes.len() + chunk.len() > cap {
            return Err("too large".to_string());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// Not an HTML page (captive portal, error page). Used for each source of a list.
pub fn looks_like_source(text: &str) -> bool {
    let head: String = text.chars().take(2048).collect::<String>().to_ascii_lowercase();
    !(head.trim_start().starts_with('<') || head.contains("<html") || head.contains("<!doctype"))
}

/// Downloads every source of `l` and joins them (one list file). Any source failing fails the
/// list; its previous text stays in use.
async fn fetch_list(client: &reqwest::Client, l: &ListInfo) -> Result<String, String> {
    let mut text = String::new();
    let mut total = 0usize;
    for url in l.urls {
        let bytes = fetch_capped(client, url, MAX_LIST_BYTES - total).await.map_err(|e| format!("{}: {}", url, e))?;
        total += bytes.len();
        let part = String::from_utf8_lossy(&bytes);
        if !looks_like_source(&part) {
            return Err(format!("{}: response is not a filter list", url));
        }
        text.push_str(&part);
        text.push('\n');
    }
    // Guard against captive portals and error pages masquerading as lists.
    if !looks_like_list(&text) {
        return Err("response is not a filter list".to_string());
    }
    Ok(text)
}

/// Downloads adblock-resources.json and its signature; saves it only when the signature is the
/// update key's (the scripts in it run in every page).
async fn fetch_resources(client: &reqwest::Client) -> Result<(), String> {
    let key = crate::updater::UPDATE_PUBLIC_KEY_HEX;
    if key.is_empty() {
        return Err("no signing key in this build".to_string());
    }
    let sig = fetch_capped(client, RESOURCES_SIG_URL, 1024).await?;
    let body = fetch_capped(client, RESOURCES_URL, MAX_RESOURCES_BYTES).await?;
    if !verify_resources(&body, &String::from_utf8_lossy(&sig), key) {
        return Err("signature does not match".to_string());
    }
    if parse_resources(&body).is_none() {
        return Err("not a resources file".to_string());
    }
    crate::state::write_atomic(&filters_dir().join(RESOURCES_FILE), &body).map_err(|e| e.to_string())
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
