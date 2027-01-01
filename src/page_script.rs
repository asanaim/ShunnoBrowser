//! The page script and the Reader: put together, and installed in every tab.

use super::*;

/// Reader (Safari-style): Mozilla Readability + Shunno's reader UI, injected only when opened.
pub(crate) const READABILITY_JS: &str = include_str!("../assets/js/readability.min.js");

pub(crate) const READER_JS: &str = include_str!("../assets/js/reader.js");

pub(crate) fn build_reader_script(prefs_json: &str) -> String {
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
    pub(crate) static READER_AVAILABLE: std::cell::RefCell<std::collections::HashSet<usize>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

pub(crate) fn generate_ipc_token() -> String {
    let mut rng = rand::thread_rng();
    let a: u64 = rng.gen();
    let b: u64 = rng.gen();
    format!("{:016x}{:016x}", a, b)
}

/// Per-launch secret mixed into fingerprint farbling: values are stable per site within a session
/// and change on every restart.
pub(crate) fn fp_session_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| format!("{:016x}", rand::random::<u64>()))
}

/// Name of the one property the page script (content_guard.js) adds to a page, and the word that
/// makes it answer. The word is new at every start.
pub(crate) fn page_keys() -> &'static (String, String) {
    static KEYS: std::sync::OnceLock<(String, String)> = std::sync::OnceLock::new();
    // The name is the same everywhere: a random one could be read by pages and would tell one visitor
    // from another. The word is what keeps pages out, and they cannot read it.
    KEYS.get_or_init(|| ("_s9f4c2a7e1b0".to_string(), format!("{:016x}", rand::random::<u64>())))
}

/// Script text that calls `name` of the page script with at most two arguments (JavaScript text).
pub(crate) fn page_call(name: &str, args: &str) -> String {
    let (key, word) = page_keys();
    let sep = if args.is_empty() { "" } else { "," };
    format!("window.{key}&&window.{key}(\"{word}\",\"{name}\"{sep}{args})")
}

/// The same, run only if the page there is still one of `origin`. (It may leave in the moment between
/// Shunno's check and the script. `location` cannot be replaced by a page.)
pub(crate) fn page_call_on(origin: &str, name: &str, args: &str) -> String {
    format!("location.origin==={}&&{}", serde_json::json!(origin), page_call(name, args))
}

pub(crate) fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A page may only make the native engine contact private/LAN hosts when the page itself is on that host.
pub(crate) fn page_may_target(page_url: &str, target: &str) -> bool {
    if sanitizer::is_public_http_url(target) {
        return true;
    }
    let target_host = extract_host(target);
    !target_host.is_empty() && extract_host(page_url) == target_host
}

pub(crate) fn build_content_init_script(
    policy: &SitePolicy,
    global: &GlobalSettings,
    ipc_token: &str,
) -> String {
    let _ = policy; // site flags now come from the per-host table, looked up in the page
    let default_flags = serde_json::to_string(&state::page_flags(&SitePolicy::default())).unwrap_or_else(|_| "[true,true,false,true]".into());
    CONTENT_GUARD_JS
        .replace("__SHUNNO_IPC_TOKEN__", ipc_token)
        .replace("__SHUNNO_PAGE_KEY__", &page_keys().0)
        .replace("__SHUNNO_PAGE_WORD__", &page_keys().1)
        .replace("__SHUNNO_POLICY_TABLE__", &state::page_policy_table_json())
        .replace("__SHUNNO_POLICY_DEFAULT__", &default_flags)
        .replace("__SHUNNO_BG_MEDIA__", if global.background_media_play { "true" } else { "false" })
        .replace("__SHUNNO_FULL_DARK__", if global.full_dark_mode { "true" } else { "false" })
        .replace("__SHUNNO_PEEK__", if global.peek_links { "true" } else { "false" })
        .replace("__SHUNNO_GPC__", if global.gpc { "true" } else { "false" })
        .replace("__SHUNNO_FP_SESSION__", fp_session_key())
}

thread_local! {
    /// Per tab: (install sequence, ids of the scripts currently installed in it).
    pub(crate) static GUARD_IDS: std::cell::RefCell<HashMap<usize, (u64, Vec<String>)>> = std::cell::RefCell::new(HashMap::new());
}

/// What follows once a tab's page script is in place.
pub(crate) enum Then {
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
pub(crate) fn install_content_guard(wv: &WebView, tab_id: usize, script: &str, user_scripts: &[String], then: Then) {
    use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
    use wry::WebViewExtWindows;
    let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else { return };
    let seq = GUARD_IDS.with(|g| {
        let mut g = g.borrow_mut();
        let e = g.entry(tab_id).or_default();
        for old in e.1.drain(..) {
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
    // The page script first, then each user script by itself. WebView2 answers in the order asked,
    // so the page is opened once the last one is registered.
    let all: Vec<&str> = std::iter::once(script).chain(user_scripts.iter().map(String::as_str)).collect();
    let last = all.len() - 1;
    for (n, text) in all.into_iter().enumerate() {
        let (done, core3) = (next.clone(), core.clone());
        // Asynchronous on purpose: a sleeping (suspended) tab answers when it wakes.
        let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {
            if res.is_ok() {
                let current = GUARD_IDS.with(|g| {
                    let mut g = g.borrow_mut();
                    match g.get_mut(&tab_id) {
                        Some(e) if e.0 == seq => {
                            e.1.push(id.clone());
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
            if n == last {
                done();
            }
            Ok(())
        }));
        unsafe {
            if core.AddScriptToExecuteOnDocumentCreated(&windows::core::HSTRING::from(text), &handler).is_err() && n == last {
                next();
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn install_content_guard(wv: &WebView, _tab_id: usize, _script: &str, _user_scripts: &[String], then: Then) {
    if let Then::Open(u) = then {
        let _ = wv.load_url(&u);
    }
}
