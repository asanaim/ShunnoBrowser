//! Extensions as WebView2 runs them: listing, adding, removing, updating (packages: extensions.rs).

use super::*;

// ---------------------------------------------------------------- Extensions (WebView2 profile)
thread_local! {
    pub(crate) static EXTENSIONS: std::cell::RefCell<Vec<extensions::Entry>> = const { std::cell::RefCell::new(Vec::new()) };
    pub(crate) static EXT_NOTICE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
pub(crate) fn ext_profile(wv: &WebView) -> Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile7> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Profile7, ICoreWebView2_13};
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    unsafe {
        let core = wv.controller().CoreWebView2().ok()?;
        let c13: ICoreWebView2_13 = core.cast().ok()?;
        c13.Profile().ok()?.cast::<ICoreWebView2Profile7>().ok()
    }
}

pub(crate) const EXT_UNSUPPORTED: &str = "Extensions need a newer Microsoft Edge WebView2 Runtime. Update it from Windows Update or microsoft.com/edge/webview2, then restart Shunno.";

/// Ask WebView2 for the installed extensions; the answer arrives as ExtensionsListed.
#[cfg(windows)]
pub(crate) fn ext_refresh(wv: &WebView, proxy: EventLoopProxy<AppEvent>) {
    use webview2_com::ProfileGetBrowserExtensionsCompletedHandler;
    let Some(prof) = ext_profile(wv) else {
        let _ = proxy.send_event(AppEvent::ExtensionsListed(Vec::new()));
        return;
    };
    let p2 = proxy.clone();
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |res, list| {
        let mut out = Vec::new();
        if let (Ok(()), Some(list)) = (res, list) {
            unsafe {
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    if let Ok(e) = list.GetValueAtIndex(i) {
                        let mut id = windows::core::PWSTR::null();
                        let mut name = windows::core::PWSTR::null();
                        let mut on = windows::Win32::Foundation::BOOL::default();
                        let _ = e.Id(&mut id);
                        let _ = e.Name(&mut name);
                        let _ = e.IsEnabled(&mut on);
                        out.push((webview2_com::take_pwstr(id), webview2_com::take_pwstr(name), on.as_bool()));
                    }
                }
            }
        }
        let _ = p2.send_event(AppEvent::ExtensionsListed(out));
        Ok(())
    }));
    unsafe {
        let _ = prof.GetBrowserExtensions(&h);
    }
}

#[cfg(not(windows))]
pub(crate) fn ext_refresh(_wv: &WebView, proxy: EventLoopProxy<AppEvent>) {
    let _ = proxy.send_event(AppEvent::ExtensionsListed(Vec::new()));
}

/// Install Shunno's copy at `dir`. On failure the copy is deleted.
#[cfg(windows)]
pub(crate) fn ext_install(wv: &WebView, proxy: EventLoopProxy<AppEvent>, dir: std::path::PathBuf, meta: extensions::Meta) {
    use webview2_com::ProfileAddBrowserExtensionCompletedHandler;
    let Some(prof) = ext_profile(wv) else {
        extensions::delete_copy(&dir.to_string_lossy());
        let _ = proxy.send_event(AppEvent::ExtensionNotice(EXT_UNSUPPORTED.into()));
        return;
    };
    let p2 = proxy.clone();
    let d2 = dir.clone();
    let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |res, ext| {
        match (res, ext) {
            (Ok(()), Some(e)) => {
                let mut id = windows::core::PWSTR::null();
                unsafe {
                    let _ = e.Id(&mut id);
                }
                let id = webview2_com::take_pwstr(id);
                let mut reg = extensions::load_registry();
                let name = meta.name.clone();
                let new_path = meta.path.clone();
                // Re-adding an installed extension: the previous copy is no longer used.
                if let Some(old) = reg.insert(id, meta) {
                    if let Some(n) = old.next {
                        extensions::delete_copy(&n.path);
                    }
                    if old.path != new_path {
                        extensions::delete_copy(&old.path);
                    }
                }
                extensions::save_registry(&reg);
                let _ = p2.send_event(AppEvent::ExtensionNotice(format!("Added {name}.")));
            }
            (r, _) => {
                extensions::delete_copy(&d2.to_string_lossy());
                let why = r.err().map(|e| e.message().to_string()).filter(|m| !m.is_empty()).unwrap_or_else(|| "unknown error".into());
                let _ = p2.send_event(AppEvent::ExtensionNotice(format!("WebView2 could not install it: {why}")));
            }
        }
        let _ = p2.send_event(AppEvent::ChromeIpc("EXT_REFRESH".into()));
        Ok(())
    }));
    let path = windows::core::HSTRING::from(dir.as_os_str());
    unsafe {
        if prof.AddBrowserExtension(&path, &h).is_err() {
            extensions::delete_copy(&dir.to_string_lossy());
            let _ = proxy.send_event(AppEvent::ExtensionNotice(EXT_UNSUPPORTED.into()));
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn ext_install(_wv: &WebView, _proxy: EventLoopProxy<AppEvent>, _dir: std::path::PathBuf, _meta: extensions::Meta) {}

/// Enable, disable or remove one installed extension by id.
#[cfg(windows)]
pub(crate) fn ext_change(wv: &WebView, proxy: EventLoopProxy<AppEvent>, id: String, action: &'static str) {
    use webview2_com::{BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler};
    let Some(prof) = ext_profile(wv) else { return };
    let p2 = proxy.clone();
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |res, list| {
        let (Ok(()), Some(list)) = (res, list) else { return Ok(()) };
        unsafe {
            let mut n = 0u32;
            let _ = list.Count(&mut n);
            for i in 0..n {
                let Ok(e) = list.GetValueAtIndex(i) else { continue };
                let mut eid = windows::core::PWSTR::null();
                let _ = e.Id(&mut eid);
                if webview2_com::take_pwstr(eid) != id {
                    continue;
                }
                let p3 = p2.clone();
                match action {
                    "remove" => {
                        let id2 = id.clone();
                        let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
                            if r.is_ok() {
                                let mut reg = extensions::load_registry();
                                if let Some(m) = reg.remove(&id2) {
                                    if let Some(n) = &m.next {
                                        extensions::delete_copy(&n.path);
                                    }
                                    extensions::delete_copy(&m.path);
                                    let _ = p3.send_event(AppEvent::ExtensionNotice(format!("Removed {}.", m.name)));
                                }
                                extensions::save_registry(&reg);
                            }
                            let _ = p3.send_event(AppEvent::ChromeIpc("EXT_REFRESH".into()));
                            Ok(())
                        }));
                        let _ = e.Remove(&done);
                    }
                    on => {
                        let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_r| {
                            let _ = p3.send_event(AppEvent::ChromeIpc("EXT_REFRESH".into()));
                            Ok(())
                        }));
                        let _ = e.Enable(windows::Win32::Foundation::BOOL::from(on == "enable"), &done);
                    }
                }
                break;
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = prof.GetBrowserExtensions(&h);
    }
}

#[cfg(not(windows))]
pub(crate) fn ext_change(_wv: &WebView, _proxy: EventLoopProxy<AppEvent>, _id: String, _action: &'static str) {}

/// An extension from its store: downloaded, its signature checked, unpacked.
pub(crate) async fn fetch_extension(engine: &NativeDownloadEngine, store: extensions::Store, id: String, crx_url: String, keyed: bool) -> Result<(std::path::PathBuf, extensions::Meta), String> {
    let bytes = engine.fetch_store_package(&crx_url, 200 * 1024 * 1024).await?;
    // Unpacking off the async workers.
    tokio::task::spawn_blocking(move || extensions::unpack_store(&bytes, store, &id, keyed)).await.map_err(|e| e.to_string())?
}

/// Looks once a day for newer versions of the extensions from a store. One is only put aside here:
/// it takes its place at the next start (`extensions::apply_updates`).
pub(crate) async fn update_extensions(engine: &NativeDownloadEngine, proxy: &EventLoopProxy<AppEvent>) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let ver = DESKTOP_UA.get().and_then(|ua| extensions::chrome_version_from_ua(ua)).unwrap_or_else(|| "131.0.0.0".into());
    for (own_id, m) in extensions::load_registry().into_iter().filter(|(_, m)| extensions::update_is_due(m, now)) {
        let Some((stores, id)) = extensions::store_of(&m) else { continue };
        let (mut answered, mut next) = (false, None);
        for store in stores {
            let Ok(xml) = engine.fetch_store_package(&extensions::update_query(store, &id, &m.version, &ver), 256 * 1024).await else { continue };
            answered = true;
            let Some(v) = extensions::offered_version(&String::from_utf8_lossy(&xml), &id) else { continue };
            if !extensions::newer(&v, &m.version) || m.next.as_ref().is_some_and(|n| !extensions::newer(&v, &n.version)) {
                break;
            }
            match fetch_extension(engine, store, id.clone(), extensions::store_crx_url(store, &id, &ver), own_id == id).await {
                // The package itself is signed, the answer is not: only its own version counts.
                Ok((_, new)) if extensions::newer(&new.version, &m.version) => {
                    let asks = extensions::asks_for(std::path::Path::new(&m.path), std::path::Path::new(&new.path));
                    next = Some(extensions::Next { version: new.version, path: new.path, asks });
                }
                Ok((_, same)) => extensions::delete_copy(&same.path),
                Err(_) => answered = false,
            }
            break;
        }
        if answered {
            let _ = proxy.send_event(AppEvent::ExtensionChecked(own_id, now, next));
        }
    }
}
