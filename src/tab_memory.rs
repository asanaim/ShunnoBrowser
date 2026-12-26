//! Freeing the memory of background tabs, in three steps:
//! 1. after a minute out of sight a tab is told to use little memory (WebView2's low memory target);
//! 2. after 15 minutes it is paused, and asked what would be lost if it were unloaded;
//! 3. after the time set in Settings, Tabs it is unloaded: its web view is closed, the tab stays,
//!    and the page loads again when the tab is opened, at the same place.
//!
//! What a tab keeps for step 3 (scroll position, session storage, place in a video) is held in
//! memory only and never written to disk.

use serde::{Deserialize, Serialize};

/// Lab only: times from files, so the test can walk through the steps.
pub fn lab(name: &str, normal: u64) -> u64 {
    std::fs::read_to_string(format!("lab_{name}.txt")).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(normal)
}
pub const LOW_AFTER_SECS: u64 = 60;
pub const PAUSE_AFTER_SECS: u64 = 900;
/// More session storage than this is not copied; such a tab stays loaded.
const MAX_SESSION: usize = 512 * 1024;

/// The page's answer to `PROBE_JS`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    /// Something would be lost: typed text, a call, a video in its own window.
    pub keep: bool,
    pub origin: String,
    pub x: f64,
    pub y: f64,
    pub session: Vec<(String, String)>,
    /// Place in, and length of, the page's video.
    pub at: f64,
    pub len: f64,
}

/// Asked just before a tab is paused; nothing changes in it afterwards. `__shunnoTyped` is the
/// content script's note of the fields the user typed in (content_guard.js).
pub const PROBE_JS: &str = include_str!("../assets/js/tab_probe.js");

/// The answer as ExecuteScript returns it: a JSON string holding JSON. None: no usable answer, so
/// the tab stays loaded.
pub fn read_answer(raw: &str) -> Option<Answer> {
    let inner: String = serde_json::from_str(raw).ok()?;
    let a: Answer = serde_json::from_str(&inner).ok()?;
    let size: usize = a.session.iter().map(|(k, v)| k.len() + v.len()).sum();
    (!a.keep && size <= MAX_SESSION && a.origin.starts_with("http")).then_some(a)
}

/// Runs before the page's own scripts on the first load after an unload, then is removed.
pub fn restore_script(a: &Answer) -> String {
    // `<` escaped as everywhere a value goes into script text.
    let data = serde_json::to_string(a).unwrap_or_else(|_| "null".into()).replace('<', "\\u003c");
    format!("({})({data});", include_str!("../assets/js/tab_restore.js").trim_end().trim_end_matches(';'))
}

/// Pages before the current one, oldest first, from CDP's Page.getNavigationHistory.
pub fn earlier_pages(raw: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(raw).unwrap_or_default();
    let cur = v["currentIndex"].as_u64().unwrap_or(0) as usize;
    let all: Vec<&str> = v["entries"].as_array().map(|e| e.iter().take(cur).filter_map(|x| x["url"].as_str()).collect()).unwrap_or_default();
    all.into_iter().filter(|u| u.starts_with("http://") || u.starts_with("https://")).map(str::to_string).collect()
}

pub struct Probe<'a> {
    pub idle_secs: u64,
    pub visible: bool,
    pub pinned: bool,
    pub playing_audio: bool,
    pub incognito: bool,
    pub paused: bool,
    /// The page answered that nothing would be lost.
    pub safe: bool,
    pub url: &'a str,
}

/// May this tab be unloaded now? A private tab never is: the last one closing ends its session.
pub fn may_unload(after_mins: u32, t: &Probe) -> bool {
    after_mins > 0
        && t.idle_secs >= lab("UNLOAD", 3600)
        && t.paused
        && t.safe
        && !(t.visible || t.pinned || t.playing_audio || t.incognito)
        && (t.url.starts_with("https://") || t.url.starts_with("http://"))
}
