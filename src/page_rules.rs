//! The filter lists at work in a tab: which requests are looked at, scriptlets, hiding in frames.

use super::*;

thread_local! {
    /// Each tab's current main-frame navigation target (fragment removed), from NavigationStarting.
    pub(crate) static MAIN_NAV: std::cell::RefCell<HashMap<usize, String>> = std::cell::RefCell::new(HashMap::new());
    /// Each tab's network policy for the site it is on: (ad blocking, images blocked). Set when the
    /// tab is made and again at every top-level navigation, so it follows the tab across sites.
    pub(crate) static TAB_NET_POLICY: std::cell::RefCell<HashMap<usize, (bool, bool)>> = std::cell::RefCell::new(HashMap::new());
    /// Which requests of each tab reach Shunno (set_net_filters).
    #[cfg(windows)]
    pub(crate) static TAB_NET_FILTERS: std::cell::RefCell<HashMap<usize, NetFilters>> = std::cell::RefCell::new(HashMap::new());
}

thread_local! {
    /// Per tab: the scriptlet scripts installed in it.
    pub(crate) static SCRIPTLETS: std::cell::RefCell<HashMap<usize, Vec<Scriptlets>>> = std::cell::RefCell::new(HashMap::new());
}

/// Which of a tab's requests WebView2 asks Shunno about. Each one asked about waits for this
/// thread, about 1 ms at best, so a page asks no more than its blocking needs.
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum NetFilters {
    /// Every request.
    All,
    /// YouTube: only the ad and tracking hosts its pages call. YouTube's own requests and the video
    /// are never blocked (Brave's lists leave them to scriptlets), so they go straight through.
    YouTube,
    /// Nothing to block on this site.
    None,
}

#[cfg(windows)]
pub(crate) const YOUTUBE_NET_FILTERS: &[&str] = &[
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
    pub(crate) fn for_page(uri: &str) -> NetFilters {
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
    pub(crate) fn patterns(self) -> &'static [&'static str] {
        match self {
            NetFilters::All => &["*"],
            NetFilters::YouTube => YOUTUBE_NET_FILTERS,
            NetFilters::None => &[],
        }
    }
}

#[cfg(windows)]
pub(crate) fn set_net_filters(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize, want: NetFilters) {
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
pub(crate) struct Scriptlets {
    pub(crate) host: String,
    /// Of the code: other after an update of the lists.
    pub(crate) hash: u64,
    pub(crate) seq: u64,
    /// WebView2 has said that it is in place (`id`), or that it could not do it.
    pub(crate) done: bool,
    pub(crate) id: Option<String>,
    /// What waits for that.
    pub(crate) waiting: Vec<Box<dyn FnOnce()>>,
}

/// Takes the scripts of the sites `which` picks out of the tab.
#[cfg(windows)]
pub(crate) fn drop_scriptlets(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize, which: impl Fn(&str) -> bool) {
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

pub(crate) const FRAME_HIDE_JS: &str = include_str!("../assets/js/frame_hide.js");

/// The lists' hiding rules in the frames of a tab's pages: when a frame's document begins, when it is
/// read, and when everything in it is there.
#[cfg(windows)]
pub(crate) fn hide_in_frames(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize) {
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

#[cfg(windows)]
type WaitingPage = (webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, usize, String, Box<dyn FnOnce()>);

#[cfg(windows)]
thread_local! {
    /// Pages asked for before the filter lists were loaded (the tabs of last time).
    static WAITING_PAGES: std::cell::RefCell<Vec<WaitingPage>> = const { std::cell::RefCell::new(Vec::new()) };
    static RENEWED_FOR: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Pages wait no longer than this for the filter lists.
pub(crate) const LISTS_WAIT: Duration = Duration::from_secs(5);

/// The filter lists are loaded: opens what waited for them.
#[cfg(windows)]
pub(crate) fn open_waiting_pages() {
    if blocker::global().ready() {
        let waiting = WAITING_PAGES.with(|w| std::mem::take(&mut *w.borrow_mut()));
        waiting.into_iter().for_each(|(core, tab_id, url, then)| with_scriptlets(&core, tab_id, &url, then));
    }
}

/// Other rules are in use since the last call: the open tabs get those of the site they are on now.
/// Asked for only when a page is loaded again, they came a moment after it had begun.
#[cfg(windows)]
pub(crate) fn renew_scriptlets<'a>(views: impl Iterator<Item = (usize, &'a WebView)>) {
    use wry::WebViewExtWindows;
    let now = blocker::global().generation();
    if !blocker::global().ready() || RENEWED_FOR.with(|r| r.replace(now)) == now {
        return;
    }
    for (tab_id, view) in views {
        let Ok(core) = (unsafe { view.controller().CoreWebView2() }) else { continue };
        let mut p = windows::core::PWSTR::null();
        if unsafe { core.Source(&mut p) }.is_ok() {
            with_scriptlets(&core, tab_id, &webview2_com::take_pwstr(p), || {});
        }
    }
}

/// Runs `then` when the scriptlets of the site of `url` are in place in the tab: at once if they are,
/// or if the site has none. A page that comes before its scriptlets runs without them.
#[cfg(windows)]
pub(crate) fn with_scriptlets(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, tab_id: usize, url: &str, then: impl FnOnce() + 'static) {
    use std::hash::{Hash, Hasher};
    use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
    static SEQ: AtomicUsize = AtomicUsize::new(1);
    let named = extract_host(url);
    let host = scriptlets::leads_to(&named);
    let on = url.starts_with("http") && state::site_policy_for(host).adblock;
    if on && !blocker::global().ready() {
        WAITING_PAGES.with(|w| w.borrow_mut().push((core.clone(), tab_id, url.to_string(), Box::new(then))));
        return;
    }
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
pub(crate) fn hold_frame(args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2WebResourceRequestedEventArgs, tab_id: usize, uri: &str) {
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
