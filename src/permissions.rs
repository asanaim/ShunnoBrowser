//! Per-site permissions (camera, microphone, location, notifications, ...).
//!
//! Decisions are Shunno's own (WebView2 is told not to save them in its profile), stored per
//! origin in `permissions.json`. Private tabs never save an "Allow" but do honour saved "Block"s.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Allow,
    Block,
}

/// Kinds Shunno knows: (key, label, icon). The key is what is stored.
pub const KINDS: &[(&str, &str, &str)] = &[
    ("camera", "use your camera", "📷"),
    ("microphone", "use your microphone", "🎙️"),
    ("location", "know your location", "📍"),
    ("notifications", "show notifications", "🔔"),
    ("clipboard", "read your clipboard", "📋"),
    ("sensors", "use motion sensors", "🧭"),
    ("downloads", "download multiple files", "⬇️"),
    ("files", "edit files on your PC", "📁"),
    ("fonts", "use your installed fonts", "🔤"),
    ("midi", "control MIDI devices", "🎹"),
    ("windows", "manage windows on your screens", "🪟"),
    ("autoplay", "play media automatically", "▶️"),
    ("popups", "open pop-up windows", "↗️"),
    ("other", "use a device feature", "⚙️"),
];

pub fn label(kind: &str) -> (&'static str, &'static str) {
    KINDS.iter().find(|k| k.0 == kind).map(|k| (k.1, k.2)).unwrap_or(("use a device feature", "⚙️"))
}

/// What to do without asking: autoplay is allowed (Shunno already limits background media);
/// everything else asks the first time.
pub fn default_decision(kind: &str) -> Option<Decision> {
    match kind {
        "autoplay" => Some(Decision::Allow),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    Open,
    Refuse,
    /// Refused now; the user is asked and the answer kept for the site.
    Ask,
    /// A link for another program (mail, phone): the page's own tab passes it on, no new tab.
    HandOver,
}

/// What to do with a window a page wants to open. `clicked`: the user's click or key asked for it.
/// `block`: the "Block pop-ups" setting. `saved`: the user's answer for this site.
pub fn popup_rule(url: &str, clicked: bool, block: bool, saved: Option<Decision>) -> Popup {
    let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
    if !url.is_empty() && !matches!(scheme.as_str(), "http" | "https" | "about" | "blob" | "data" | "javascript" | "file") {
        return if clicked { Popup::HandOver } else { Popup::Refuse };
    }
    if !block {
        return Popup::Open;
    }
    let host = crate::sanitizer::extract_host(url);
    if ["popads", "popcash", "propellerads", "doubleclick"].iter().any(|n| host.contains(n)) {
        return Popup::Refuse;
    }
    match saved {
        _ if clicked => Popup::Open,
        Some(Decision::Allow) => Popup::Open,
        Some(Decision::Block) => Popup::Refuse,
        None => Popup::Ask,
    }
}

/// Decision to apply now for a request, or None to ask.
pub fn resolve(saved: Option<Decision>, kind: &str, private: bool) -> Option<Decision> {
    match saved {
        Some(Decision::Block) => Some(Decision::Block),
        // A private tab does not inherit "Allow" for sensitive kinds; it asks again.
        Some(Decision::Allow) if !private => Some(Decision::Allow),
        _ => default_decision(kind),
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub sites: BTreeMap<String, BTreeMap<String, Decision>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub origin: String,
    pub kind: String,
    pub label: &'static str,
    pub icon: &'static str,
    pub decision: Decision,
}

impl Store {
    pub fn get(&self, origin: &str, kind: &str) -> Option<Decision> {
        self.sites.get(origin).and_then(|m| m.get(kind)).copied()
    }
    pub fn set(&mut self, origin: &str, kind: &str, d: Decision) {
        if origin.is_empty() || !KINDS.iter().any(|k| k.0 == kind) {
            return;
        }
        self.sites.entry(origin.to_string()).or_default().insert(kind.to_string(), d);
    }
    pub fn reset(&mut self, origin: &str, kind: Option<&str>) {
        match kind {
            Some(k) => {
                if let Some(m) = self.sites.get_mut(origin) {
                    m.remove(k);
                    if m.is_empty() {
                        self.sites.remove(origin);
                    }
                }
            }
            None => {
                self.sites.remove(origin);
            }
        }
    }
    /// Takes over the answers of `from` (a backup) for sites that have none here.
    pub fn add(&mut self, from: Store) {
        for (origin, kinds) in from.sites {
            for (kind, d) in kinds {
                if self.get(&origin, &kind).is_none() {
                    self.set(&origin, &kind, d);
                }
            }
        }
    }
    pub fn entries(&self) -> Vec<Entry> {
        let mut v = Vec::new();
        for (origin, m) in &self.sites {
            for (kind, d) in m {
                let (label, icon) = label(kind);
                v.push(Entry { origin: origin.clone(), kind: kind.clone(), label, icon, decision: *d });
            }
        }
        v
    }
}

fn path() -> std::path::PathBuf {
    crate::state::BrowserStorage::app_data_dir().join("permissions.json")
}

pub fn global() -> &'static Mutex<Store> {
    static S: std::sync::OnceLock<Mutex<Store>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        // A damaged file is kept aside (not overwritten by the next save), as for every settings file.
        let s: Store = crate::state::load_json(&path()).unwrap_or_default();
        Mutex::new(s)
    })
}

pub fn save(store: &Store) {
    if let Ok(t) = serde_json::to_string_pretty(store) {
        let _ = crate::state::write_atomic(&path(), t.as_bytes());
    }
}

/// A request waiting for the user (shown in the toolbar).
#[derive(Clone, Debug, Serialize)]
pub struct PromptView {
    pub id: u64,
    pub origin: String,
    pub host: String,
    pub kind: String,
    pub label: &'static str,
    pub icon: &'static str,
    pub private: bool,
}
