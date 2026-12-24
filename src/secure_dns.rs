//! Encrypted DNS (DNS over HTTPS) for web pages.
//!
//! Chromium has no command line switch for this any more: it reads `dns_over_https.mode` and
//! `dns_over_https.templates` from the engine's `Local State` file when it starts. Shunno writes
//! those two values before the first WebView2 is created, so a change applies at the next start.
//! "secure" has no fallback to unencrypted DNS, as when a provider is chosen in Chrome.
//! Limits: Chromium ignores the setting on PCs joined to a Windows domain or managed by policy,
//! and Shunno's own downloads and list updates use Windows DNS.

use std::path::Path;

/// (id, address template), in the form Chromium's own provider list uses (net/dns/public/
/// doh_provider_entry.cc): `{?dns}` means GET. CleanBrowsing does not answer POST.
/// "system" (no entry here) leaves DNS to the engine and Windows.
pub const PROVIDERS: &[(&str, &str)] = &[
    ("cloudflare", "https://cloudflare-dns.com/dns-query"),
    ("google", "https://dns.google/dns-query{?dns}"),
    ("quad9", "https://dns.quad9.net/dns-query"),
    ("adguard", "https://dns.adguard-dns.com/dns-query"),
    ("opendns", "https://doh.opendns.com/dns-query{?dns}"),
    ("cleanbrowsing", "https://doh.cleanbrowsing.org/doh/family-filter{?dns}"),
];

/// A custom server address, cleaned; None unless it is one https URL without credentials.
/// Only the standard `{?dns}` template variable may follow it.
pub fn valid_custom(text: &str) -> Option<String> {
    let t = text.trim();
    let base = t.strip_suffix("{?dns}").unwrap_or(t);
    if base.is_empty() || t.len() > 300 || base.contains(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '{' | '}' | '"' | '\\')) {
        return None;
    }
    let u = url::Url::parse(base).ok()?;
    (u.scheme() == "https" && u.host_str().is_some() && u.username().is_empty() && u.password().is_none() && u.fragment().is_none())
        .then(|| t.to_string())
}

/// The server template for a choice; None means the system's DNS.
pub fn template(provider: &str, custom: &str) -> Option<String> {
    if provider == "custom" {
        return valid_custom(custom);
    }
    PROVIDERS.iter().find(|(id, _)| *id == provider).map(|(_, t)| t.to_string())
}

/// `Local State` with the choice set, every other value kept. None when nothing has to change or
/// the file is not a JSON object (it is then left alone).
pub fn updated_local_state(current: Option<&str>, template: Option<&str>) -> Option<String> {
    let mut v: serde_json::Value = match current {
        Some(t) => serde_json::from_str(t).ok()?,
        None => serde_json::json!({}),
    };
    let root = v.as_object_mut()?;
    let want = template.map(|t| serde_json::json!({ "mode": "secure", "templates": t }));
    match want {
        Some(w) => {
            let same = root.get("dns_over_https").is_some_and(|d| d.get("mode") == w.get("mode") && d.get("templates") == w.get("templates"));
            if same {
                return None;
            }
            root.insert("dns_over_https".to_string(), w);
        }
        None => {
            root.remove("dns_over_https")?;
        }
    }
    serde_json::to_string(&v).ok()
}

/// Writes the choice into the WebView2 data folder. Call before the first web view is created.
pub fn apply(webview2_dir: &Path, provider: &str, custom: &str) {
    let dir = webview2_dir.join("EBWebView");
    let file = dir.join("Local State");
    let current = match std::fs::read_to_string(&file) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return,
    };
    if let Some(text) = updated_local_state(current.as_deref(), template(provider, custom).as_deref()) {
        let _ = std::fs::create_dir_all(&dir);
        let _ = crate::state::write_atomic(&file, text.as_bytes());
    }
}
