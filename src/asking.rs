//! What pages ask the user for: permissions, and windows of their own.

use super::*;

/// Permission requests held open (WebView2 deferral) until the user or a saved decision answers.
#[cfg(windows)]
pub(crate) struct PendingPermission {
    pub(crate) id: u64,
    pub(crate) tab_id: usize,
    pub(crate) origin: String,
    pub(crate) kind: &'static str,
    pub(crate) private: bool,
    pub(crate) asked: Asked,
}

#[cfg(windows)]
pub(crate) enum Asked {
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
    pub(crate) static PERM_PENDING: std::cell::RefCell<Vec<PendingPermission>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) static PERM_NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A window a page asked for (window.open, a link to a new tab). The page's script waits until the
/// deferral is completed, which dropping this does, whatever happened to the request.
#[cfg(windows)]
pub(crate) struct NewWindow {
    pub(crate) id: u64,
    pub(crate) url: String,
    pub(crate) clicked: bool,
    /// Asked for with Ctrl held: the page stays in front.
    pub(crate) behind: bool,
    pub(crate) args: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2NewWindowRequestedEventArgs,
    pub(crate) deferral: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Deferral,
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
    pub(crate) static NEW_WINDOWS: std::cell::RefCell<Vec<NewWindow>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The window that the tab being made now (create_tab_webview) is for.
    pub(crate) static ADOPT_WINDOW: std::cell::RefCell<Option<NewWindow>> = const { std::cell::RefCell::new(None) };
}

thread_local! {
    /// A page's link was clicked with the middle button or with Ctrl: (tab, when).
    pub(crate) static OPEN_BEHIND: std::cell::Cell<Option<(usize, std::time::Instant)>> = const { std::cell::Cell::new(None) };
    /// Tab -> the tab whose page opened it: where the user goes back to when it closes itself.
    pub(crate) static OPENERS: std::cell::RefCell<HashMap<usize, usize>> = std::cell::RefCell::new(HashMap::new());
    /// Where the user goes back to when he closes the tab in front.
    pub(crate) static CAME_FROM: std::cell::RefCell<state::CameFrom> = std::cell::RefCell::new(state::CameFrom::default());
}

#[cfg(windows)]
pub(crate) fn permission_key(kind: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PERMISSION_KIND) -> &'static str {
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
pub(crate) fn answer_permission(id: u64, decision: permissions::Decision, remember: bool) -> Option<(usize, String)> {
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
pub(crate) fn answer_permission(_id: u64, _decision: permissions::Decision, _remember: bool) -> Option<(usize, String)> {
    None
}

/// Refuse requests whose page is gone: tab closed, or navigated to another site.
#[cfg(windows)]
pub(crate) fn sweep_permissions(tabs: &[BrowserTab], extra_live: &[usize]) {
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
pub(crate) fn sweep_permissions(_tabs: &[BrowserTab], _extra_live: &[usize]) {}

/// The oldest request waiting from one web view.
#[cfg(windows)]
pub(crate) fn pending_prompt(tab_id: usize) -> Option<permissions::PromptView> {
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
pub(crate) fn pending_prompt(_tab_id: usize) -> Option<permissions::PromptView> {
    None
}

/// The request to show in the main toolbar: from an open Peek (it sits in front), else the visible tab.
pub(crate) fn permission_prompt(active_tab_id: Option<usize>) -> Option<permissions::PromptView> {
    peek_id().or(active_tab_id).and_then(pending_prompt)
}
