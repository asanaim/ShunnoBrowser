//! The events of a tab's web engine: navigation, requests, menus, downloads, keys.

use super::*;

/// The engine's own desktop User-Agent (read from the toolbar web view at start), restored when a
/// tab leaves a site set to "mobile site".
pub(crate) static DESKTOP_UA: std::sync::OnceLock<String> = std::sync::OnceLock::new();

// Live WebView2 download operations, keyed by Shunno task id. WebView2 raises all of its
// events on the UI thread, which is also the event loop thread, so a thread_local is sufficient.
#[cfg(windows)]
thread_local! {
    pub(crate) static NATIVE_OPS: std::cell::RefCell<HashMap<u64, webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation>> =
        std::cell::RefCell::new(HashMap::new());
}

#[cfg(windows)]
thread_local! {
    /// Destinations (lower case) promised to WebView2 downloads still running.
    pub(crate) static NATIVE_DESTS: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

#[cfg(windows)]
pub(crate) fn native_op_call(id: u64, action: &str) -> bool {
    NATIVE_OPS.with(|ops| {
        let mut ops = ops.borrow_mut();
        let Some(op) = ops.get(&id).cloned() else {
            return false;
        };
        let ok = unsafe {
            match action {
                "pause" => op.Pause().is_ok(),
                "resume" => op.Resume().is_ok(),
                "cancel" => op.Cancel().is_ok(),
                _ => false,
            }
        };
        if action == "cancel" {
            ops.remove(&id);
        }
        ok
    })
}

#[cfg(not(windows))]
pub(crate) fn native_op_call(_id: u64, _action: &str) -> bool {
    false
}

/// Messages of the page script. Not through wry: it reads the page's address with a parser that
/// refuses blob:, file:/// and very long ones, and ends the program then.
#[cfg(windows)]
pub(crate) fn listen_to_page(webview: &WebView, tab_id: usize, ipc_token: &str, proxy: EventLoopProxy<AppEvent>) {
    use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
    use windows::core::PWSTR;
    use wry::WebViewExtWindows;
    let token = ipc_token.to_string();
    let controller = webview.controller();
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut from, mut text) = (PWSTR::null(), PWSTR::null());
        unsafe {
            if args.Source(&mut from).is_err() || args.TryGetWebMessageAsString(&mut text).is_err() {
                return Ok(());
            }
        }
        let (from, text) = (take_pwstr(from), take_pwstr(text));
        // Every message must carry the per-launch token. There is deliberately no exception: a page
        // reaches this channel too, so a message without it is a message from any site.
        if let Some((_, msg)) = text.split_once('|').filter(|(t, _)| constant_time_eq(t, &token)) {
            if msg == "PAINTED" {
                page_base(&controller, true);
            } else {
                let _ = proxy.send_event(AppEvent::ContentIpc(tab_id, from, msg.to_string()));
            }
        }
        Ok(())
    }));
    if let Ok(core) = unsafe { webview.controller().CoreWebView2() } {
        let mut token = Default::default();
        let _ = unsafe { core.add_WebMessageReceived(&handler, &mut token) };
    }
}

#[cfg(not(windows))]
pub(crate) fn listen_to_page(_webview: &WebView, _tab_id: usize, _ipc_token: &str, _proxy: EventLoopProxy<AppEvent>) {}

#[cfg(windows)]
/// Browser shortcut pressed inside a page, as the id the toolbar's shortcut handler understands.
/// Pages get their keystrokes first; WebView2 reports these here so they work whichever web view
/// has focus. (In the toolbar web view itself, its own keydown handler deals with them.)
pub(crate) fn page_shortcut_id(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    if !ctrl || alt {
        return None;
    }
    Some(match (vk, shift) {
        (0x54, false) => "new-tab",       // Ctrl+T
        (0x54, true) => "reopen-tab",     // Ctrl+Shift+T
        (0x57, false) => "close-tab",     // Ctrl+W
        (0x09, false) => "next-tab",      // Ctrl+Tab
        (0x09, true) => "prev-tab",       // Ctrl+Shift+Tab
        (0x4C, false) => "focus-url",     // Ctrl+L
        (0x4B, false) => "palette",       // Ctrl+K
        (0xBC, false) => "settings",      // Ctrl+, (Settings, as in macOS apps)
        (0x4A, false) => "downloads",     // Ctrl+J
        (0x46, false) => "find",          // Ctrl+F
        (0x4E, false) => "new-window",    // Ctrl+N
        (0x44, false) => "bookmark",      // Ctrl+D (Add Bookmark)
        (0x53, false) => "save-page",     // Ctrl+S (Save Page, as in Chrome)
        (0x53, true) => "sleep-tabs",     // Ctrl+Shift+S (Sleep background tabs)
        (0x48, false) => "history",       // Ctrl+H (History, as in Chrome)
        (0x42, true) => "bookmarks-bar",  // Ctrl+Shift+B (Bookmarks bar, as in Chrome)
        (0x4F, true) => "bookmarks",      // Ctrl+Shift+O (Bookmarks, as in Chrome)
        (0x41, true) => "tab-search",     // Ctrl+Shift+A (Search tabs, as in Chrome)
        _ => return None,
    })
}

/// Keys of a page (`page`: its view) or of a toolbar (None).
#[cfg(windows)]
pub(crate) fn attach_accelerator_hook(webview: &WebView, proxy: EventLoopProxy<AppEvent>, page: Option<usize>) {
    fn ctrl_down() -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
        unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 }
    }
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    };
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        let mut token = Default::default();
        let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
            if let Some(args) = args {
                let mut kind = Default::default();
                let mut vk = 0u32;
                if args.KeyEventKind(&mut kind).is_ok() && args.VirtualKey(&mut vk).is_ok() {
                    let down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
                    if vk == 0x7A && down {
                        let _ = args.SetHandled(true);
                        let _ = proxy.send_event(AppEvent::ToggleFullscreen(page));
                    } else if let (0x1B, true, Some(view)) = (vk, down, page) {
                        // Esc ends a page's full screen. The engine does that itself; should the page
                        // hang, the window comes back all the same.
                        let px = proxy.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(Duration::from_millis(250));
                            let _ = px.send_event(AppEvent::PageFullscreen(view, false));
                        });
                    } else if page.is_none() && kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && (vk == 0x74 || (vk == 0x52 && ctrl_down())) {
                        // F5 and Ctrl+R while the toolbar has the keyboard: the page, not the toolbar.
                        let _ = args.SetHandled(true);
                        let _ = proxy.send_event(AppEvent::ChromeIpc("RELOAD".into()));
                    } else if let (true, Some(view)) = (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, page) {
                        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
                        let pressed = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| GetKeyState(k.0 as i32) < 0;
                        // F9: Reader (as in Edge).
                        let id = if vk == 0x78 { Some("reader") } else { page_shortcut_id(vk, pressed(VK_CONTROL), pressed(VK_SHIFT), pressed(VK_MENU)) };
                        if let Some(id) = id {
                            // Ignore auto-repeat so holding Ctrl+T opens one tab.
                            let mut status = Default::default();
                            let repeat = args.PhysicalKeyStatus(&mut status).is_ok() && status.WasKeyDown.as_bool();
                            let _ = args.SetHandled(true);
                            if !repeat {
                                let _ = proxy.send_event(AppEvent::PageShortcut(view, id));
                            }
                        }
                    }
                }
            }
            Ok(())
        }));
        let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

#[cfg(not(windows))]
pub(crate) fn attach_accelerator_hook(_webview: &WebView, _proxy: EventLoopProxy<AppEvent>, _page: Option<usize>) {}

/// Notices when a process of the web engine ends or hangs behind this view, notes it in crash.log
/// (never a page's address) and, when it was more than one page, brings Shunno back.
#[cfg(windows)]
pub(crate) fn watch_engine(webview: &WebView, whose: &'static str, page_gone: impl Fn() -> Option<AppEvent> + 'static, proxy: EventLoopProxy<AppEvent>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::ProcessFailedEventHandler;
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        unsafe {
            let _ = args.ProcessFailedKind(&mut kind);
            let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0i32);
            if let Ok(a2) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                let _ = a2.Reason(&mut reason);
                let _ = a2.ExitCode(&mut code);
            }
            let what = match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "the whole engine ended",
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "the page's process ended",
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "the page does not answer",
                COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => "a frame's process ended",
                COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => "the graphics process ended",
                _ => "a helper process ended",
            };
            crashlog::write("web engine", &format!("{what} ({whose}), reason {}, exit code 0x{code:08x}", reason.0));
        }
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                // Every view reports it.
                static ONCE: AtomicBool = AtomicBool::new(false);
                if !ONCE.swap(true, Ordering::SeqCst) {
                    let _ = proxy.send_event(AppEvent::EngineGone);
                }
            }
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
                if let Some(e) = page_gone() {
                    let _ = proxy.send_event(e);
                }
            }
            _ => {}
        }
        Ok(())
    }));
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let mut token = Default::default();
            let _ = core.add_ProcessFailed(&handler, &mut token);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn watch_engine(_webview: &WebView, _whose: &'static str, _page_gone: impl Fn() -> Option<AppEvent> + 'static, _proxy: EventLoopProxy<AppEvent>) {}

#[cfg(windows)]
thread_local! {
    /// The web engine as the first view started it.
    static ENGINE: std::cell::RefCell<Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment>> = const { std::cell::RefCell::new(None) };
}

/// Every view runs in the one web engine of this profile. The first one starts it, with the options
/// it keeps until Shunno ends; the others join it, which saves asking for it again each time.
#[cfg(windows)]
pub(crate) fn in_shared_engine(b: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    use wry::WebViewBuilderExtWindows;
    match ENGINE.with(|e| e.borrow().clone()) {
        Some(engine) => b.with_environment(engine),
        None => b.with_browser_extensions_enabled(true).with_additional_browser_args(state::browser_args(FORCE_DARK_AT_START.load(Ordering::Relaxed))),
    }
}
#[cfg(windows)]
pub(crate) fn share_engine_of(first: &WebView) {
    use wry::WebViewExtWindows;
    ENGINE.with(|e| *e.borrow_mut() = Some(first.environment()));
}

/// For the pages Shunno is made of (its toolbars): they stay the page they were made with, open no
/// windows, and have none of a web page's keys (F5 would empty the toolbar, Ctrl+P print it).
pub(crate) fn lock_own_page(b: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    let b = b
        .with_navigation_handler(|url| url.starts_with("data:text/html") || url == "about:blank")
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny);
    #[cfg(windows)]
    let b = {
        use wry::WebViewBuilderExtWindows;
        b.with_browser_accelerator_keys(false)
    };
    b
}

#[cfg(windows)]
pub(crate) fn attach_native_webview2_hooks(
    webview: &WebView,
    tab_id: usize,
    adblock_enabled: bool,
    block_images: bool,
    proxy: EventLoopProxy<AppEvent>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, ICoreWebView2_8,
    };
    use webview2_com::{IsDocumentPlayingAudioChangedEventHandler, WebResourceRequestedEventHandler};
    use windows::core::{w, Interface, PCWSTR};
    use windows::core::BOOL;
    use windows::Win32::System::Com::IStream;
    use wry::WebViewExtWindows;

    let controller = webview.controller();
    unsafe {
        // 0. Native Ctrl+Wheel / Pinch Zoom Synchronization
        use webview2_com::ZoomFactorChangedEventHandler;
        let mut zoom_token = Default::default();
        let zoom_proxy = proxy.clone();
        let zoom_handler = ZoomFactorChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(ctrl) = sender {
                let mut z = 1.0f64;
                if ctrl.ZoomFactor(&mut z).is_ok() {
                    let _ = zoom_proxy.send_event(AppEvent::TabZoomChanged(tab_id, z));
                }
            }
            Ok(())
        }));
        let _ = controller.add_ZoomFactorChanged(&zoom_handler, &mut zoom_token);

        let Ok(core) = controller.CoreWebView2() else {
            return;
        };

        // 0a. Navigation outcome (HTTPS-Only needs to know when an upgraded load failed)
        use webview2_com::NavigationCompletedEventHandler;
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
        let mut nav_done_token = Default::default();
        let nav_done_proxy = proxy.clone();
        let nc_controller = controller.clone();
        let nav_done_handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
            page_base(&nc_controller, true);
            if let Some(args) = args.as_ref() {
                let mut id = 0u64;
                if args.NavigationId(&mut id).is_ok() {
                    place(tab_id, |p| p.ends(id));
                }
            }
            // A navigation that was cancelled leaves the old page in place: back to its filters and address.
            if let Some(wv) = sender {
                if let Some(url) = source_of(&wv) {
                    set_net_filters(&wv, tab_id, NetFilters::for_page(&url));
                    let _ = nav_done_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
                }
            }
            if let Some(args) = args {
                let mut ok = BOOL::default();
                let _ = args.IsSuccess(&mut ok);
                let mut status = Default::default();
                let _ = args.WebErrorStatus(&mut status);
                let cancelled = status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
                let _ = nav_done_proxy.send_event(AppEvent::NavigationDone(tab_id, ok.as_bool(), cancelled));
            }
            Ok(())
        }));
        let _ = core.add_NavigationCompleted(&nav_done_handler, &mut nav_done_token);

        // 0a2. Windows a page wants to open, and pages that close themselves.
        {
            use webview2_com::{NewWindowRequestedEventHandler, WindowCloseRequestedEventHandler};
            use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_SHIFT};
            let nw_proxy = proxy.clone();
            let nw_handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                // Never a window of WebView2's own: it would have no address bar and no blocker.
                let _ = args.SetHandled(true);
                let mut p = windows::core::PWSTR::null();
                let url = if args.Uri(&mut p).is_ok() { webview2_com::take_pwstr(p) } else { String::new() };
                let mut clicked = BOOL::default();
                let _ = args.IsUserInitiated(&mut clicked);
                let Ok(deferral) = args.GetDeferral() else { return Ok(()) };
                let id = PERM_NEXT_ID.fetch_add(1, Ordering::Relaxed);
                let held = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) < 0;
                let behind = held(VK_CONTROL) && !held(VK_SHIFT);
                NEW_WINDOWS.with(|w| w.borrow_mut().push(NewWindow { id, url, clicked: clicked.as_bool(), behind, args, deferral }));
                let _ = nw_proxy.send_event(AppEvent::NewWindow(id, tab_id));
                Ok(())
            }));
            let mut nw_token = Default::default();
            let _ = core.add_NewWindowRequested(&nw_handler, &mut nw_token);
            let cl_proxy = proxy.clone();
            let cl_handler = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = cl_proxy.send_event(AppEvent::CloseSelf(tab_id));
                Ok(())
            }));
            let mut cl_token = Default::default();
            let _ = core.add_WindowCloseRequested(&cl_handler, &mut cl_token);
        }

        // 0a3. A wrong certificate: the engine shows its warning page and lets the user go on. The
        // address bar keeps saying so afterwards.
        if let Ok(c14) = core.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_14>() {
            let cert = webview2_com::ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut p = windows::core::PWSTR::null();
                if args.RequestUri(&mut p).is_ok() {
                    let host = extract_host(&webview2_com::take_pwstr(p));
                    CERT_ERRORS.with(|c| c.borrow_mut().insert(host));
                }
                Ok(())
            }));
            let mut cert_token = Default::default();
            let _ = c14.add_ServerCertificateErrorDetected(&cert, &mut cert_token);
        }

        // 0b. The address: of every new document, and of changes within one (pushState).
        use webview2_com::{ContentLoadingEventHandler, SourceChangedEventHandler};
        let mut src_token = Default::default();
        let src_proxy = proxy.clone();
        let src_handler = SourceChangedEventHandler::create(Box::new(move |sender, args| {
            let mut new_document = BOOL::default();
            if let Some(args) = args {
                let _ = args.IsNewDocument(&mut new_document);
            }
            place(tab_id, |p| if new_document.as_bool() { p.arrives(None) } else { p.moved() });
            if let Some(url) = sender.and_then(|wv| source_of(&wv)) {
                let _ = src_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
            }
            Ok(())
        }));
        let _ = core.add_SourceChanged(&src_handler, &mut src_token);
        // Back and Forward in the toolbar follow the page's history.
        let mut hc_token = Default::default();
        let hc_proxy = proxy.clone();
        let hc_handler = webview2_com::HistoryChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(url) = sender.and_then(|wv| source_of(&wv)) {
                let _ = hc_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
            }
            Ok(())
        }));
        let _ = core.add_HistoryChanged(&hc_handler, &mut hc_token);
        // A new document at the same address, too.
        let mut cl_token = Default::default();
        let cl_proxy = proxy.clone();
        let cl_controller = controller.clone();
        let cl_handler = ContentLoadingEventHandler::create(Box::new(move |sender, args| {
            page_base(&cl_controller, false);
            let (mut id, mut failed) = (0u64, windows::core::BOOL(0));
            if args.is_some_and(|a| a.NavigationId(&mut id).is_ok() && a.IsErrorPage(&mut failed).is_ok()) {
                place(tab_id, |p| {
                    p.arrives(Some(id));
                    p.failed = failed.as_bool();
                });
            }
            if let Some(url) = sender.and_then(|wv| source_of(&wv)) {
                let _ = cl_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
            }
            Ok(())
        }));
        let _ = core.add_ContentLoading(&cl_handler, &mut cl_token);

        // 0c. A video goes full screen: the engine makes it as large as its own view and leaves the
        // rest to Shunno.
        {
            use webview2_com::ContainsFullScreenElementChangedEventHandler;
            let mut fs_token = Default::default();
            let fs_proxy = proxy.clone();
            let fs_handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                let mut on = BOOL::default();
                if sender.is_some_and(|wv| wv.ContainsFullScreenElement(&mut on).is_ok()) {
                    let _ = fs_proxy.send_event(AppEvent::PageFullscreen(tab_id, on.as_bool()));
                }
                Ok(())
            }));
            let _ = core.add_ContainsFullScreenElementChanged(&fs_handler, &mut fs_token);
        }

        // 1. Native Tab Audio Playing State Listener (ICoreWebView2_8)
        if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
            let mut audio_token = Default::default();
            let audio_proxy = proxy.clone();
            let audio_handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    if let Ok(wv8) = wv.cast::<ICoreWebView2_8>() {
                        let mut playing = BOOL::default();
                        if wv8.IsDocumentPlayingAudio(&mut playing).is_ok() {
                            let _ = audio_proxy.send_event(AppEvent::TabAudioChanged(tab_id, playing.as_bool()));
                        }
                    }
                }
                Ok(())
            }));
            let _ = core8.add_IsDocumentPlayingAudioChanged(&audio_handler, &mut audio_token);
        }

        // 1b. Site icon for the tab strip (ICoreWebView2_15): fetched as PNG whenever it changes.
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_15, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG};
            use webview2_com::{FaviconChangedEventHandler, GetFaviconCompletedHandler};
            if let Ok(core15) = core.cast::<ICoreWebView2_15>() {
                let mut fav_token = Default::default();
                let fav_proxy = proxy.clone();
                let fav_handler = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                    let Some(wv) = sender else { return Ok(()) };
                    let Ok(wv15) = wv.cast::<ICoreWebView2_15>() else { return Ok(()) };
                    let px = fav_proxy.clone();
                    let done = GetFaviconCompletedHandler::create(Box::new(move |hr, stream| {
                        let mut url = String::new();
                        if let (true, Some(stream)) = (hr.is_ok(), stream) {
                            let bytes = read_stream_capped(&stream, 64 * 1024);
                            if !bytes.is_empty() && bytes.len() <= 64 * 1024 && bytes.starts_with(b"\x89PNG") {
                                url = format!("data:image/png;base64,{}", extensions::base64(&bytes));
                            }
                        }
                        let _ = px.send_event(AppEvent::TabFavicon(tab_id, url));
                        Ok(())
                    }));
                    let _ = wv15.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done);
                    Ok(())
                }));
                let _ = core15.add_FaviconChanged(&fav_handler, &mut fav_token);
            }
        }

        // 2. Native AdBlocker & Stream Sniffer (ICoreWebView2_2)
        let Ok(core2) = core.cast::<ICoreWebView2_2>() else {
            return;
        };
        let Ok(env) = core2.Environment() else {
            return;
        };

        // Only intercept known ad/tracker URL patterns so 99% of page traffic runs at full native Chromium speed
        // Request policy: Brave's adblock engine for every request (all frames and workers), plus
        // image blocking when images are off for this site. One handler re-checks each request.
        TAB_NET_POLICY.with(|m| m.borrow_mut().insert(tab_id, (adblock_enabled, block_images)));
        // Site settings that WebView2 applies per navigation: set them for the site being opened.
        // Changes made inside NavigationStarting apply to that navigation (WebView2 settings docs).
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings2;
            use webview2_com::NavigationStartingEventHandler;
            let mut ns_token = Default::default();
            let ns_proxy = proxy.clone();
            let ns_controller = controller.clone();
            let ns_handler = NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut p = windows::core::PWSTR::null();
                if args.Uri(&mut p).is_err() {
                    return Ok(());
                }
                let uri = webview2_com::take_pwstr(p);
                let (mut id, mut by_user, mut stopped) = (0u64, BOOL::default(), BOOL::default());
                let _ = (args.NavigationId(&mut id), args.IsUserInitiated(&mut by_user), args.Cancel(&mut stopped));
                // (Shunno's warning page is a data: address, which no page can open in a tab.)
                place(tab_id, |p| p.starts(id, by_user.as_bool() || uri.starts_with("data:"), stopped.as_bool()));
                if let Some(url) = source_of(&sender) {
                    let _ = ns_proxy.send_event(AppEvent::TabUrlChanged(tab_id, url));
                }
                // A zoom made with the wheel ends with the page, and its end is reported like a wish of the
                // user. As the host's own zoom it stays, until the next site's is set.
                let mut zoom = 0.0;
                if ns_controller.ZoomFactor(&mut zoom).is_ok() {
                    let _ = ns_controller.SetZoomFactor(zoom);
                }
                let host = extract_host(&uri);
                let pol = state::site_policy_for(&host);
                TAB_NET_POLICY.with(|m| m.borrow_mut().insert(tab_id, (pol.adblock, !pol.images_enabled)));
                set_net_filters(&sender, tab_id, NetFilters::for_page(&uri));
                // Scriptlets of the filter lists (##+js rules) for the page being opened: all sites,
                // YouTube included, as in Brave.
                drop_scriptlets(&sender, tab_id, |h| h != scriptlets::leads_to(&host));
                with_scriptlets(&sender, tab_id, &uri, || {});
                if let Ok(settings) = sender.Settings() {
                    let _ = settings.SetIsScriptEnabled(pol.js_enabled);
                    if let (Some(desktop), Ok(s2)) = (DESKTOP_UA.get(), settings.cast::<ICoreWebView2Settings2>()) {
                        let want = if pol.mobile_ua { MOBILE_UA } else { desktop.as_str() };
                        let _ = s2.SetUserAgent(&windows::core::HSTRING::from(want));
                    }
                }
                Ok(())
            }));
            let _ = core.add_NavigationStarting(&ns_handler, &mut ns_token);
            // Its frames bring sites of their own: a video of another site in the page.
            let fs_handler = NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut p = windows::core::PWSTR::null();
                if args.Uri(&mut p).is_ok() {
                    let uri = webview2_com::take_pwstr(p);
                    if TAB_NET_POLICY.with(|m| m.borrow().get(&tab_id).is_some_and(|p| p.0)) {
                        with_scriptlets(&sender, tab_id, &uri, || {});
                    }
                }
                Ok(())
            }));
            let mut fs_token = Default::default();
            let _ = core.add_FrameNavigationStarting(&fs_handler, &mut fs_token);
            hide_in_frames(&core, tab_id);
        }
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
            };
            // Every request until the first page says otherwise (set_net_filters).
            set_net_filters(&core, tab_id, NetFilters::All);

            let mut token = Default::default();
            let env_for_ad = env.clone();
            let ad_proxy = proxy.clone();
            let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut uri = String::new();
                let mut method = String::from("GET");
                let mut origin = String::new();
                if let Ok(req) = args.Request() {
                    let mut p = windows::core::PWSTR::null();
                    if req.Uri(&mut p).is_ok() {
                        uri = webview2_com::take_pwstr(p);
                    }
                    let mut m = windows::core::PWSTR::null();
                    if req.Method(&mut m).is_ok() {
                        method = webview2_com::take_pwstr(m);
                    }
                    let mut o = windows::core::PWSTR::null();
                    if req.Headers().is_ok_and(|h| h.GetHeader(w!("Origin"), &mut o).is_ok()) {
                        origin = webview2_com::take_pwstr(o);
                    }
                }
                let mut ctx = Default::default();
                let _ = args.ResourceContext(&mut ctx);
                let (adblock_enabled, block_images) = TAB_NET_POLICY.with(|m| m.borrow().get(&tab_id).copied()).unwrap_or((true, false));
                let is_blocked_image = block_images && ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE;

                let mut verdict = if is_blocked_image { blocker::Verdict::Block } else { blocker::Verdict::Allow };
                let (mut req_type, mut is_main_document) = ("image", false);
                if adblock_enabled && !is_blocked_image && uri.starts_with("http") {
                    let mut page = String::new();
                    if let Some(wv) = sender.as_ref() {
                        let mut p = windows::core::PWSTR::null();
                        if wv.Source(&mut p).is_ok() {
                            page = webview2_com::take_pwstr(p);
                        }
                    }
                    req_type = match ctx {
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                            || c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                        _ => "other",
                    };
                    // Never block the page itself (a main-frame document); Brave shows an
                    // interstitial there, a blank tab would just look broken.
                    // Source still names the previous page while the next one is requested, so the
                    // main-frame target recorded at NavigationStarting is checked too.
                    is_main_document = ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                        && (page.is_empty() || page == uri || MAIN_NAV.with(|m| m.borrow().get(&tab_id).is_some_and(|n| *n == uri)));
                    if !is_main_document {
                        let source = if page.starts_with("http") { page.as_str() } else { uri.as_str() };
                        verdict = blocker::global().verdict(&uri, source, req_type, &method);
                    }
                }
                if let blocker::Verdict::Rewrite(to) = &verdict {
                    // The engine sends the request to the new address; the page does not notice.
                    if let Ok(req) = args.Request() {
                        let _ = req.SetUri(&windows::core::HSTRING::from(to.as_str()));
                    }
                    return Ok(());
                }
                let (mime, body): (String, Vec<u8>) = match verdict {
                    blocker::Verdict::Allow | blocker::Verdict::Rewrite(_) => {
                        if req_type == "subdocument" && !is_main_document {
                            hold_frame(&args, tab_id, &uri);
                        }
                        return Ok(()); // no response set: the request goes on
                    }
                    blocker::Verdict::Replace(mime, body) => (mime, body),
                    // An advertisement's frame is left empty: an error page would be drawn in it.
                    blocker::Verdict::Block if req_type == "subdocument" => ("text/html".into(), Vec::new()),
                    blocker::Verdict::Block => (String::new(), Vec::new()),
                };
                let answer = if mime.is_empty() {
                    env_for_ad.CreateWebResourceResponse(None::<&IStream>, 403, w!("Forbidden"), PCWSTR::null())?
                } else {
                    // Any page may read a stand-in, also one asked for with the site's cookies.
                    let who = if origin.is_empty() || origin.contains(['\r', '\n']) { "*" } else { origin.as_str() };
                    let headers = format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: {who}\r\nAccess-Control-Allow-Credentials: true\r\nTiming-Allow-Origin: *");
                    let content = windows::Win32::UI::Shell::SHCreateMemStream(Some(&body));
                    env_for_ad.CreateWebResourceResponse(content.as_ref(), 200, w!("OK"), &windows::core::HSTRING::from(headers))?
                };
                let _ = args.SetResponse(&answer);
                if !is_blocked_image {
                    let _ = ad_proxy.send_event(AppEvent::AdBlocked);
                }
                Ok(())
            }));

            let _ = core.add_WebResourceRequested(&handler, &mut token);
        }



        // 2b. Native IDM-Class HTTP Response Media Sniffer (ICoreWebView2_2::add_WebResourceResponseReceived)
        use webview2_com::WebResourceResponseReceivedEventHandler;
        let mut resp_token = Default::default();
        let resp_proxy = proxy.clone();
        let resp_handler = WebResourceResponseReceivedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else { return Ok(()); };
            let Ok(req) = args.Request() else { return Ok(()); };
            let mut uri_ptr = windows::core::PWSTR::null();
            if req.Uri(&mut uri_ptr).is_err() { return Ok(()); }
            let raw_uri = webview2_com::take_pwstr(uri_ptr);
            if !raw_uri.starts_with("http") { return Ok(()); }

            let Ok(resp) = args.Response() else { return Ok(()); };
            let Ok(headers) = resp.Headers() else { return Ok(()); };

            let mut ct_ptr = windows::core::PWSTR::null();
            let content_type = if headers.GetHeader(w!("content-type"), &mut ct_ptr).is_ok() {
                webview2_com::take_pwstr(ct_ptr).to_ascii_lowercase()
            } else {
                String::new()
            };

            let mut cl_ptr = windows::core::PWSTR::null();
            let content_len: u64 = if headers.GetHeader(w!("content-length"), &mut cl_ptr).is_ok() {
                webview2_com::take_pwstr(cl_ptr).trim().parse::<u64>().unwrap_or(0)
            } else {
                0
            };

            let lower_uri = raw_uri.to_ascii_lowercase();
            let is_media_ct = content_type.starts_with("video/")
                || content_type.starts_with("audio/")
                || content_type.contains("mpegurl")
                || content_type.contains("dash+xml")
                || content_type.contains("x-matroska");

            let is_large_enough = content_len == 0 || content_len >= 65_536 || content_type.contains("mpegurl") || content_type.contains("dash+xml");

            if is_media_ct && is_large_enough {
                let mut clean_uri = raw_uri;
                if lower_uri.contains("googlevideo.com/videoplayback") {
                    // Strip transient MSE byte-range parameters so NativeDownloadEngine downloads the complete stream
                    let mut parts: Vec<&str> = Vec::new();
                    if let Some((base, q)) = clean_uri.split_once('?') {
                        for kv in q.split('&') {
                            if !kv.starts_with("range=") && !kv.starts_with("rbuf=") && !kv.starts_with("rn=") {
                                parts.push(kv);
                            }
                        }
                        clean_uri = format!("{}?{}", base, parts.join("&"));
                    }
                }
                let ext = if content_type.contains("mpegurl") {
                    ".M3U8"
                } else if content_type.contains("dash+xml") {
                    ".MPD"
                } else if content_type.contains("webm") {
                    ".WEBM"
                } else if content_type.contains("matroska") {
                    ".MKV"
                } else if content_type.starts_with("audio/") {
                    ".M4A"
                } else {
                    ".MP4"
                };
                let size_label = if content_len > 0 {
                    downloader::format_human_size(content_len)
                } else {
                    "Stream".to_string()
                };
                let _ = resp_proxy.send_event(AppEvent::NativeStreamCaptured(
                    tab_id,
                    clean_uri,
                    ext.to_string(),
                    size_label,
                ));
            }
            Ok(())
        }));
        let _ = core2.add_WebResourceResponseReceived(&resp_handler, &mut resp_token);


        // 2b. Permissions: hold every request (deferral) and let Shunno answer from saved decisions
        //     or by asking in the toolbar. WebView2 must not keep its own copy of the decision.
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2PermissionRequestedEventArgs3, COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_STATE_DENY,
            };
            use webview2_com::PermissionRequestedEventHandler;
            let perm_proxy = proxy.clone();
            let perm_handler = PermissionRequestedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                let _ = args.PermissionKind(&mut kind);
                let mut uri_ptr = windows::core::PWSTR::null();
                let uri = if args.Uri(&mut uri_ptr).is_ok() { webview2_com::take_pwstr(uri_ptr) } else { String::new() };
                if let Ok(a3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                    let _ = a3.SetSavesInProfile(false);
                }
                let Some(origin) = passwords::origin_of(&uri) else {
                    let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
                    return Ok(());
                };
                let Ok(deferral) = args.GetDeferral() else { return Ok(()) };
                let id = PERM_NEXT_ID.fetch_add(1, Ordering::Relaxed);
                PERM_PENDING.with(|q| {
                    q.borrow_mut().push(PendingPermission { id, tab_id, origin, kind: permission_key(kind), private: false, asked: Asked::Engine(args.clone(), deferral) })
                });
                let _ = perm_proxy.send_event(AppEvent::PermissionRequest(id));
                Ok(())
            }));
            let mut perm_token = Default::default();
            let _ = core.add_PermissionRequested(&perm_handler, &mut perm_token);
        }

        // 2c. No connection: WebView2's own error page carries the Edge logo. Replace it, once the
        //     navigation has failed for a network reason, with a plain page. Certificate and other
        //     errors keep the built in page (it is the warning for those).
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::*;
            use webview2_com::{ExecuteScriptCompletedHandler, NavigationCompletedEventHandler};
            let nav_handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut ok = windows::core::BOOL(1);
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                let _ = args.IsSuccess(&mut ok);
                if ok.as_bool() || args.WebErrorStatus(&mut status).is_err() {
                    return Ok(());
                }
                let offline = status == COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET;
                if offline && !https_guard::global().is_trying(tab_id) {
                    let js = windows::core::HSTRING::from(OFFLINE_PAGE_JS);
                    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
                    let _ = sender.ExecuteScript(&js, &done);
                }
                Ok(())
            }));
            let mut nav_token = Default::default();
            let _ = core.add_NavigationCompleted(&nav_handler, &mut nav_token);
        }

        // 3. Native WebView2 Download Engine Bridge (ICoreWebView2_4::add_DownloadStarting)
        // Keeps WebView2's native download stream alive (100% compatible with Cloudflare, GDrive, HubCloud, POST, blob:)
        // while routing files cleanly into ShunnoBrowser\<Category> and displaying live progress in Shunno's Downloads panel.
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED,
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED, ICoreWebView2_4,
        };
        use webview2_com::{
            BytesReceivedChangedEventHandler, DownloadStartingEventHandler,
            StateChangedEventHandler,
        };
        if let Ok(core4) = core.cast::<ICoreWebView2_4>() {
            let mut dl_token = Default::default();
            let dl_proxy = proxy.clone();
            let dl_handler = DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()); };
                let Ok(op) = args.DownloadOperation() else { return Ok(()); };

                // Hide Edge's default popup while keeping the native download running
                let _ = args.SetHandled(true);

                let mut uri_ptr = windows::core::PWSTR::null();
                let uri = if op.Uri(&mut uri_ptr).is_ok() {
                    webview2_com::take_pwstr(uri_ptr)
                } else {
                    String::new()
                };

                let mut default_path_ptr = windows::core::PWSTR::null();
                let default_name = if args.ResultFilePath(&mut default_path_ptr).is_ok() {
                    let p = webview2_com::take_pwstr(default_path_ptr);
                    std::path::Path::new(&p)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("download.bin")
                        .to_string()
                } else {
                    "download.bin".to_string()
                };

                let safe_name = downloader::sanitize_download_filename(&default_name);
                let category = downloader::detect_download_category(&safe_name);
                let target_dir = BrowserStorage::downloads_root_dir().join(&category);
                let _ = fs::create_dir_all(&target_dir);
                // WebView2 writes to a temporary file until the end, so a name can be free on disk yet
                // already promised to another running download: both are checked.
                let stem = std::path::Path::new(&safe_name).file_stem().and_then(|s| s.to_str()).unwrap_or("file").to_string();
                let ext = std::path::Path::new(&safe_name).extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
                let mut dest_path = target_dir.join(&safe_name);
                let mut n = 1;
                while dest_path.exists() || NATIVE_DESTS.with(|d| d.borrow().contains(&dest_path.to_string_lossy().to_lowercase())) {
                    dest_path = target_dir.join(format!("{stem} ({n}){ext}"));
                    n += 1;
                }
                let dest_str = dest_path.to_string_lossy().to_string();
                let dest_key = dest_str.to_lowercase();
                NATIVE_DESTS.with(|d| d.borrow_mut().insert(dest_key.clone()));
                let wide_dest: Vec<u16> = dest_str.encode_utf16().chain(Some(0)).collect();
                let _ = args.SetResultFilePath(PCWSTR::from_raw(wide_dest.as_ptr()));

                let mut total_bytes: i64 = -1;
                let _ = op.TotalBytesToReceive(&mut total_bytes);

                let dl_id = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(1)
                    .wrapping_mul(1000)
                    + rand::random::<u16>() as u64 % 1000;
                // Keep the operation so the Downloads panel can really pause, resume and cancel it.
                NATIVE_OPS.with(|ops| {
                    ops.borrow_mut().insert(dl_id, op.clone());
                });

                if uri.starts_with("https://") || uri.starts_with("http://") {
                    let _ = dl_proxy.send_event(AppEvent::TakeoverCandidate {
                        native_id: dl_id,
                        tab_id,
                        url: uri.clone(),
                        file_name: safe_name.clone(),
                        total: u64::try_from(total_bytes).ok().filter(|&t| t > 0),
                    });
                }
                let _ = dl_proxy.send_event(AppEvent::NativeDownloadStarted {
                    id: dl_id,
                    tab_id,
                    url: uri,
                    file_name: safe_name,
                    saved_path: dest_str.clone(),
                    total_bytes,
                });

                let mut b_token = Default::default();
                let b_proxy = dl_proxy.clone();
                let last_time = std::sync::Mutex::new((std::time::Instant::now(), 0u64));
                let b_handler = BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(dl_op) = sender {
                        let mut rec: i64 = 0;
                        let mut tot: i64 = -1;
                        let _ = dl_op.BytesReceived(&mut rec);
                        let _ = dl_op.TotalBytesToReceive(&mut tot);
                        let rec_u = rec.max(0) as u64;
                        if let Ok(mut guard) = last_time.lock() {
                            let elapsed_ms = guard.0.elapsed().as_millis() as u64;
                            if elapsed_ms >= 300 {
                                let spd = (rec_u.saturating_sub(guard.1) * 1000) / elapsed_ms.max(1);
                                *guard = (std::time::Instant::now(), rec_u);
                                let _ = b_proxy.send_event(AppEvent::NativeDownloadProgress {
                                    id: dl_id,
                                    received: rec_u,
                                    total: tot,
                                    speed_bps: spd,
                                });
                            }
                        }
                    }
                    Ok(())
                }));
                let _ = op.add_BytesReceivedChanged(&b_handler, &mut b_token);

                let mut s_token = Default::default();
                let s_proxy = dl_proxy.clone();
                let final_p = dest_str;
                let s_handler = StateChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(dl_op) = sender {
                        let mut st = Default::default();
                        if dl_op.State(&mut st).is_ok() {
                            if st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                                NATIVE_DESTS.with(|d| d.borrow_mut().remove(&dest_key));
                                NATIVE_OPS.with(|ops| {
                                    ops.borrow_mut().remove(&dl_id);
                                });
                                let _ = s_proxy.send_event(AppEvent::NativeDownloadFinished {
                                    id: dl_id,
                                    ok: true,
                                    final_path: Some(final_p.clone()),
                                    err_msg: None,
                                });
                            } else if st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                                let mut reason = Default::default();
                                let _ = dl_op.InterruptReason(&mut reason);
                                let mut can_resume = windows::core::BOOL::default();
                                let _ = dl_op.CanResume(&mut can_resume);
                                if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                                    // Pause() reports itself as an interruption; it is not a failure.
                                    let _ = s_proxy.send_event(AppEvent::NativeDownloadPaused { id: dl_id, reason: None });
                                } else if reason != COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED && can_resume.as_bool() {
                                    let _ = s_proxy.send_event(AppEvent::NativeDownloadPaused {
                                        id: dl_id,
                                        reason: Some(format!("Interrupted (reason {}), press Resume", reason.0)),
                                    });
                                } else {
                                    NATIVE_DESTS.with(|d| d.borrow_mut().remove(&dest_key));
                                    NATIVE_OPS.with(|ops| {
                                        ops.borrow_mut().remove(&dl_id);
                                    });
                                    let msg = if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                                        "Cancelled".to_string()
                                    } else {
                                        format!("Download interrupted (reason {})", reason.0)
                                    };
                                    let _ = s_proxy.send_event(AppEvent::NativeDownloadFinished {
                                        id: dl_id,
                                        ok: false,
                                        final_path: None,
                                        err_msg: Some(msg),
                                    });
                                }
                            }
                        }
                    }
                    Ok(())
                }));
                let _ = op.add_StateChanged(&s_handler, &mut s_token);

                Ok(())
            }));
            let _ = core4.add_DownloadStarting(&dl_handler, &mut dl_token);
        }

        // 4. Native WebView2 ContextMenuRequested Hook:
        //    - Replace "Open link in new window" with "Open link in new tab"
        //    - Add "Download link with Shunno" on all HTTP(S) webpage links
        //    - Add "Download media with Shunno" on right-clicked media/image sources
        use webview2_com::ContextMenuRequestedEventHandler;
        use webview2_com::CustomItemSelectedEventHandler;
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, ICoreWebView2Environment9, ICoreWebView2_11,
        };
        if let (Ok(core11), Ok(env9)) = (core.cast::<ICoreWebView2_11>(), env.cast::<ICoreWebView2Environment9>()) {
            let mut ctx_token = Default::default();
            let ctx_proxy = proxy.clone();
            let ctx_handler = ContextMenuRequestedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else { return Ok(()); };
                let Ok(target) = args.ContextMenuTarget() else { return Ok(()); };
                let Ok(items) = args.MenuItems() else { return Ok(()); };

                let mut insert_pos = 0u32;
                let mut added_link_uri = String::new();

                // Selected text: "Search <engine> for “…”" at the top of the menu.
                let mut has_sel = windows::core::BOOL::default();
                let _ = target.HasSelection(&mut has_sel);
                if has_sel.as_bool() {
                    let mut sel_ptr = windows::core::PWSTR::null();
                    if target.SelectionText(&mut sel_ptr).is_ok() {
                        let text = webview2_com::take_pwstr(sel_ptr);
                        let query = sanitizer::selection_query(&text);
                        if !query.is_empty() {
                            let engine = search_engine_label().lock().map(|g| g.clone()).unwrap_or_default();
                            let shown: String = if query.chars().count() > 28 {
                                format!("{}\u{2026}", query.chars().take(27).collect::<String>().trim_end())
                            } else {
                                query.clone()
                            };
                            let label = windows::core::HSTRING::from(format!("Search {engine} for \u{201C}{shown}\u{201D}"));
                            if let Ok(search_item) = env9.CreateContextMenuItem(&label, None::<&IStream>, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND) {
                                let mut s_token = Default::default();
                                let s_proxy = ctx_proxy.clone();
                                let s_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = s_proxy.send_event(AppEvent::SearchSelection(tab_id, query.clone()));
                                    Ok(())
                                }));
                                let _ = search_item.add_CustomItemSelected(&s_handler, &mut s_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &search_item);
                                insert_pos += 1;
                            }
                            if let Ok(item) = env9.CreateContextMenuItem(w!("Translate Selection"), None::<&IStream>, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND) {
                                let mut token = Default::default();
                                let px = ctx_proxy.clone();
                                let chosen = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = px.send_event(AppEvent::TranslateSelection(tab_id, text.clone()));
                                    Ok(())
                                }));
                                let _ = item.add_CustomItemSelected(&chosen, &mut token);
                                let _ = items.InsertValueAtIndex(insert_pos, &item);
                                insert_pos += 1;
                            }
                        }
                    }
                }

                let mut has_link = windows::core::BOOL::default();
                let _ = target.HasLinkUri(&mut has_link);
                if has_link.as_bool() {
                    let mut link_ptr = windows::core::PWSTR::null();
                    if target.LinkUri(&mut link_ptr).is_ok() {
                        let link_uri = webview2_com::take_pwstr(link_ptr);
                        if link_uri.starts_with("http://") || link_uri.starts_with("https://") {
                            let mut count = 0u32;
                            let _ = items.Count(&mut count);
                            let mut idx = 0u32;
                            while idx < count {
                                if let Ok(item) = items.GetValueAtIndex(idx) {
                                    let mut name_ptr = windows::core::PWSTR::null();
                                    if item.Name(&mut name_ptr).is_ok() {
                                        let name = webview2_com::take_pwstr(name_ptr);
                                        if name.eq_ignore_ascii_case("openLinkInNewWindow") {
                                            let _ = items.RemoveValueAtIndex(idx);
                                            count -= 1;
                                            continue;
                                        }
                                    }
                                }
                                idx += 1;
                            }

                            if let Ok(new_tab_item) = env9.CreateContextMenuItem(
                                w!("Open link in new tab"),
                                None::<&IStream>,
                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                            ) {
                                let mut sel_token = Default::default();
                                let sel_proxy = ctx_proxy.clone();
                                let sel_uri = link_uri.clone();
                                let sel_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = sel_proxy.send_event(AppEvent::NewWindowBlockedOrOpened(tab_id, sel_uri.clone()));
                                    Ok(())
                                }));
                                let _ = new_tab_item.add_CustomItemSelected(&sel_handler, &mut sel_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &new_tab_item);
                                insert_pos += 1;
                            }

                            if let Ok(dl_link_item) = env9.CreateContextMenuItem(
                                w!("Download link with Shunno"),
                                None::<&IStream>,
                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                            ) {
                                let mut dl_sel_token = Default::default();
                                let dl_sel_proxy = ctx_proxy.clone();
                                let dl_sel_uri = link_uri.clone();
                                let dl_sel_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = dl_sel_proxy.send_event(AppEvent::DownloadIntercepted(tab_id, dl_sel_uri.clone()));
                                    Ok(())
                                }));
                                let _ = dl_link_item.add_CustomItemSelected(&dl_sel_handler, &mut dl_sel_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &dl_link_item);
                                insert_pos += 1;
                            }

                            added_link_uri = link_uri;
                        }
                    }
                }

                let mut has_src = windows::core::BOOL::default();
                let _ = target.HasSourceUri(&mut has_src);
                if has_src.as_bool() {
                    let mut src_ptr = windows::core::PWSTR::null();
                    if target.SourceUri(&mut src_ptr).is_ok() {
                        let src_uri = webview2_com::take_pwstr(src_ptr);
                        if (src_uri.starts_with("http://") || src_uri.starts_with("https://"))
                            && src_uri != added_link_uri
                        {
                            if let Ok(dl_media_item) = env9.CreateContextMenuItem(
                                w!("Download media with Shunno"),
                                None::<&IStream>,
                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                            ) {
                                let mut m_token = Default::default();
                                let m_proxy = ctx_proxy.clone();
                                let m_uri = src_uri.clone();
                                let m_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                                    let _ = m_proxy.send_event(AppEvent::DownloadIntercepted(tab_id, m_uri.clone()));
                                    Ok(())
                                }));
                                let _ = dl_media_item.add_CustomItemSelected(&m_handler, &mut m_token);
                                let _ = items.InsertValueAtIndex(insert_pos, &dl_media_item);
                            }
                        }
                    }
                }

                // Element picker (uBlock style), last in the menu, starting at the clicked element.
                if let Ok(pick_item) = env9.CreateContextMenuItem(w!("Hide Element on Page\u{2026}"), None::<&IStream>, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND) {
                    let mut p_token = Default::default();
                    let p_proxy = ctx_proxy.clone();
                    let p_handler = CustomItemSelectedEventHandler::create(Box::new(move |_s, _| {
                        let _ = p_proxy.send_event(AppEvent::StartPicker(tab_id));
                        Ok(())
                    }));
                    let _ = pick_item.add_CustomItemSelected(&p_handler, &mut p_token);
                    let mut count = 0u32;
                    let _ = items.Count(&mut count);
                    let _ = items.InsertValueAtIndex(count, &pick_item);
                }
                Ok(())
            }));
            let _ = core11.add_ContextMenuRequested(&ctx_handler, &mut ctx_token);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn attach_native_webview2_hooks(
    _webview: &WebView,
    _tab_id: usize,
    _adblock_enabled: bool,
    _block_images: bool,
    _proxy: EventLoopProxy<AppEvent>,
) {
}

pub(crate) fn create_tab_webview(
    window: &Window,
    web_context: &mut WebContext,
    tab_id: usize,
    url: &str,
    policy: &SitePolicy,
    global: &GlobalSettings,
    ipc_token: &str,
    proxy: EventLoopProxy<AppEvent>,
    incognito: bool,
) -> wry::Result<WebView> {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let content_h = (size.height - CHROME_BAR_HEIGHT).max(100.0);
    let user_js = load_approved_user_scripts(&global.approved_script_hashes);
    let init_script = build_content_init_script(policy, global, ipc_token, &user_js);

    let title_proxy = proxy.clone();
    let nav_proxy = proxy.clone();

    let mut builder = WebViewBuilder::new_with_web_context(web_context)
        // Painted in the theme colour until the page draws (no white flash on new tabs in dark mode),
        // and hidden until layout_webviews places it.
        .with_background_color(page_background(global.full_dark_mode))
        // wry turns WebView2's Ctrl+mouse wheel and pinch zoom off unless asked. The change comes
        // back through ZoomFactorChanged (TabZoomChanged), which keeps the toolbar and the per site zoom in step.
        .with_hotkeys_zoom(true)
        .with_visible(false);
    #[cfg(windows)]
    {
        use wry::WebViewBuilderExtWindows;
        builder = in_shared_engine(builder).with_theme(page_theme(global.full_dark_mode));
    }
    if policy.mobile_ua {
        // Real HTTP User-Agent (and navigator.userAgent), so servers send their mobile site.
        builder = builder.with_user_agent(MOBILE_UA);
    }
    let wv = builder
        .with_bounds(Rect {
            position: LogicalPosition::new(0.0, CHROME_BAR_HEIGHT).into(),
            size: LogicalSize::new(size.width.max(1.0), content_h).into(),
        })
        // No URL here: the page script is installed first (below), then the first page is opened.
        // Private tabs get a separate in-memory WebView2 InPrivate session: no shared cookies, storage, cache or passwords.
        .with_incognito(incognito)
        .with_document_title_changed_handler(move |new_title| {
            let _ = title_proxy.send_event(AppEvent::TabTitleChanged(tab_id, new_title));
        })
        .with_navigation_handler(move |nav_url| {
            match https_guard::global().decide(tab_id, &nav_url) {
                https_guard::Decision::Upgrade(to) => {
                    let _ = nav_proxy.send_event(AppEvent::NavigateTab(tab_id, to));
                    return false;
                }
                https_guard::Decision::Continue(to) => {
                    let _ = nav_proxy.send_event(AppEvent::LeaveWarning(tab_id, to));
                    return false;
                }
                https_guard::Decision::Interstitial(insecure) => {
                    let _ = nav_proxy.send_event(AppEvent::HttpsInterstitial(tab_id, insecure, false));
                    return false;
                }
                https_guard::Decision::Allow => {}
            }
            let target = nav_url.split('#').next().unwrap_or("").to_string();
            MAIN_NAV.with(|m| m.borrow_mut().insert(tab_id, target));
            true
        })
        .build_as_child(window)?;

    // A tab that was unloaded gets a new view, which counts its navigations from the beginning.
    PLACES.with(|p| p.borrow_mut().insert(tab_id, state::Place::default()));
    listen_to_page(&wv, tab_id, ipc_token, proxy.clone());
    attach_accelerator_hook(&wv, proxy.clone(), Some(tab_id));
    watch_engine(&wv, "a tab", move || Some(AppEvent::PageFullscreen(tab_id, false)), proxy.clone());
    attach_native_webview2_hooks(&wv, tab_id, policy.adblock, !policy.images_enabled, proxy);
    apply_privacy_settings(&wv, global.save_passwords && !incognito, global.strict_tracking);
    apply_site_settings(&wv, policy);

    if (policy.zoom - 1.0).abs() > f64::EPSILON {
        apply_tab_zoom(&wv, policy.zoom);
    }
    let first = if url == "shunno://newtab" { "about:blank" } else { url };
    if url.starts_with("chrome-extension://") {
        // An extension's own page is not a web page: no page script (it carries the IPC token and
        // hooks that would break the extension's interface).
        place(tab_id, |p| {
            p.ahead();
            p.sent();
        });
        let _ = wv.load_url(url);
    } else {
        install_wake_script(&wv, tab_id);
        #[cfg(windows)]
        let then = match ADOPT_WINDOW.with(|a| a.borrow_mut().take()) {
            Some(w) => {
                place(tab_id, |p| p.of_page = true);
                {
                    use wry::WebViewExtWindows;
                    page_base(&wv.controller(), true); // its opener can write in it as it is
                }
                Then::Become(w)
            }
            None => {
                place(tab_id, |p| p.ahead());
                Then::Open(first.to_string())
            }
        };
        #[cfg(not(windows))]
        let then = Then::Open(first.to_string());
        install_content_guard(&wv, tab_id, &init_script, then);
    }
    let _ = wv.set_visible(true);
    Ok(wv)
}
