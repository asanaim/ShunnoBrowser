//! HTTPS-Only mode: upgrade top-level http:// navigations to https://, and show a warning page
//! when the secure version fails or redirects back to http.
//!
//! Security notes
//! - The "continue over http" link carries a one-time random nonce. Without it, any page could link
//!   to `http://bank.example#allow` and strip HTTPS for a man-in-the-middle.
//! - Exceptions last for the session only.
//! - Loopback, LAN, link-local and single-label hosts are never upgraded (routers, NAS, intranet).

use crate::sanitizer::is_public_http_url;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use url::Url;

const ALLOW_MARK: &str = "shunno-allow-http-";
const LOOP_WINDOW: Duration = Duration::from_secs(20);

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Cancel this navigation and load the https URL instead.
    Upgrade(String),
    /// Cancel and load this address: the user chose on the warning page to go on without encryption.
    Continue(String),
    /// Cancel and show the warning page for this http URL.
    Interstitial(String),
}

#[derive(Default)]
pub struct HttpsGuard {
    enabled: AtomicBool,
    allowed_hosts: Mutex<HashSet<String>>,
    nonces: Mutex<HashMap<String, String>>,          // nonce -> the address to go on to
    // (tab id, host) -> when we upgraded it. Per tab: two tabs opening the same http site at once
    // must not read each other's upgrade as a redirect loop.
    in_flight_hosts: Mutex<HashMap<(usize, String), Instant>>,
    in_flight_tabs: Mutex<HashMap<usize, String>>,    // tab id -> https URL we sent it to
}

pub fn global() -> &'static HttpsGuard {
    static G: OnceLock<HttpsGuard> = OnceLock::new();
    G.get_or_init(HttpsGuard::default)
}

impl HttpsGuard {
    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// The link of the warning page: what it stands for, once and only for its own site. The address
    /// comes from here, so the mark reaches neither the address bar and the history nor the site.
    fn consent(&self, link: &Url) -> Option<String> {
        let nonce = link.fragment()?.strip_prefix(ALLOW_MARK)?;
        let to = self.nonces.lock().ok()?.remove(nonce)?;
        let host = Url::parse(&to).ok()?.host_str()?.to_ascii_lowercase();
        if link.host_str()?.to_ascii_lowercase() != host {
            return None;
        }
        self.allowed_hosts.lock().ok()?.insert(host);
        Some(to)
    }

    /// Decide what to do with a top-level navigation in `tab_id`.
    pub fn decide(&self, tab_id: usize, raw: &str) -> Decision {
        let Ok(mut u) = Url::parse(raw) else {
            return Decision::Allow;
        };
        if let Some(to) = self.consent(&u) {
            return Decision::Continue(to);
        }
        if !self.is_enabled() {
            return Decision::Allow;
        }
        if u.scheme() != "http" || !is_public_http_url(raw) {
            return Decision::Allow;
        }
        // Non-standard ports (8080, 3000...) almost never serve TLS: leave them alone.
        if u.port().is_some_and(|p| p != 80) {
            return Decision::Allow;
        }
        let host = u.host_str().unwrap_or("").to_ascii_lowercase();

        if self.allowed_hosts.lock().map(|a| a.contains(&host)).unwrap_or(false) {
            return Decision::Allow;
        }

        // The secure page redirected straight back to http: the site does not really support https.
        let looped = self
            .in_flight_hosts
            .lock()
            .ok()
            .and_then(|mut m| m.remove(&(tab_id, host.clone())))
            .is_some_and(|t| t.elapsed() < LOOP_WINDOW);
        if looped {
            if let Ok(mut t) = self.in_flight_tabs.lock() {
                t.remove(&tab_id);
            }
            return Decision::Interstitial(strip_allow_mark(raw));
        }

        if u.port() == Some(80) {
            let _ = u.set_port(None);
        }
        if u.set_scheme("https").is_err() {
            return Decision::Allow;
        }
        let target = u.to_string();
        if let Ok(mut m) = self.in_flight_hosts.lock() {
            m.insert((tab_id, host), Instant::now());
        }
        if let Ok(mut t) = self.in_flight_tabs.lock() {
            t.insert(tab_id, target.clone());
        }
        Decision::Upgrade(target)
    }

    /// Is the secure address being tried in this tab? If that fails the warning comes.
    pub fn is_trying(&self, tab_id: usize) -> bool {
        self.in_flight_tabs.lock().is_ok_and(|t| t.contains_key(&tab_id))
    }

    /// Called when a tab's navigation finishes. Returns the http URL to warn about when an upgraded
    /// navigation failed (connection refused, timeout, certificate error...).
    pub fn on_navigation_done(&self, tab_id: usize, success: bool, cancelled: bool) -> Option<String> {
        if cancelled {
            return None; // our own cancel of the http attempt, or the user stopped the load
        }
        let https_url = self.in_flight_tabs.lock().ok()?.remove(&tab_id)?;
        if let Some(host) = Url::parse(&https_url).ok().and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase())) {
            if let Ok(mut m) = self.in_flight_hosts.lock() {
                m.remove(&(tab_id, host));
            }
        }
        if success {
            return None;
        }
        let mut u = Url::parse(&https_url).ok()?;
        u.set_scheme("http").ok()?;
        Some(u.to_string())
    }

    /// One-time permission for the user to continue to `http_url` over plain http.
    pub fn issue_allow_link(&self, http_url: &str) -> Option<String> {
        let to = strip_allow_mark(http_url);
        let mut u = Url::parse(&to).ok()?;
        u.host_str()?;
        let nonce = format!("{:016x}{:016x}", rand::random::<u64>(), rand::random::<u64>());
        self.nonces.lock().ok()?.insert(nonce.clone(), to);
        u.set_fragment(Some(&format!("{}{}", ALLOW_MARK, nonce)));
        Some(u.to_string())
    }
}

fn strip_allow_mark(raw: &str) -> String {
    match Url::parse(raw) {
        Ok(mut u) if u.fragment().is_some_and(|f| f.starts_with(ALLOW_MARK)) => {
            u.set_fragment(None);
            u.to_string()
        }
        _ => raw.to_string(),
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// The script that puts the page `html` in the place of the engine's error page.
pub fn draw_over(html: &str) -> String {
    format!("document.open();document.write({});document.close();", serde_json::json!(html))
}

/// Warning page shown when a site has no working https version.
pub fn interstitial_html(http_url: &str, allow_link: &str) -> String {
    let host = Url::parse(http_url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
        .unwrap_or_default();
    format!(
        r#"<!DOCTYPE html><html><head><meta charset="utf-8"><title>Not secure: {host}</title>
<style>
  body {{ font: 17px/1.47 "Segoe UI", system-ui, sans-serif; letter-spacing:-0.022em; background:#f0f0f3; color:#1c2024;
         display:flex; align-items:center; justify-content:center; min-height:100vh; margin:0; }}
  .card {{ max-width:520px; background:#fff; border:1px solid #d9d9e0; border-radius:16px; padding:32px; }}
  h1 {{ font-size:21px; margin:0 0 10px; }}
  p {{ margin:0 0 14px; color:#60646c; }}
  code {{ background:#f0f0f3; padding:2px 6px; border-radius:5px; word-break:break-all; }}
  .row {{ display:flex; gap:10px; margin-top:22px; }}
  a {{ text-decoration:none; padding:11px 22px; border-radius:9999px; }}
  .primary {{ background:#0062eb; color:#fff; }}
  .ghost {{ color:#ce2c31; border:1px solid #ce2c31; }}
  @media (prefers-color-scheme: dark) {{
    body {{ background:#18191b; color:#fff; }} .card {{ background:#212225; border-color:#363a3f; }} p {{ color:#b0b4ba; }} code {{ background:#363a3f; }} .ghost {{ color:#ff9592; border-color:#ff9592; }}
  }}
</style></head><body><div class="card">
<h1>This site has no secure connection</h1>
<p><code>{host}</code> did not load over HTTPS. Over plain HTTP, anyone on your network (public Wi-Fi, your ISP)
can read or change what you send and receive, including passwords.</p>
<p>Continue only if you trust this network and you will not enter anything private.</p>
<div class="row">
  <a class="primary" href="javascript:history.length > 1 ? history.back() : window.close()">Go back</a>
  <a class="ghost" href="{allow}">Continue to {host} (not secure)</a>
</div></div></body></html>"#,
        host = html_escape(&host),
        allow = html_escape(allow_link),
    )
}
