//! Browser extensions (WebView2 `AddBrowserExtension`).
//!
//! WebView2 installs unpacked extensions only and does not update them. Shunno fetches packages from
//! the stores, checks their signatures, and looks for newer versions itself. It copies every extension
//! it adds into its own folder (`<profile>/extensions/<slug>`), so the original can be deleted and
//! a `.crx` or `.zip` can be added as well. WebView2 keeps the installed list in the profile; this
//! module adds what the toolbar shows (version, icon, popup and options pages) from manifest.json.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// What the toolbar knows about one extension, beyond WebView2's id, name and enabled state.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Meta {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// Folder Shunno installed it from (inside the profile's extensions folder).
    #[serde(default)]
    pub path: String,
    /// Popup page relative to the extension root (action / browser_action default_popup).
    #[serde(default)]
    pub popup: Option<String>,
    /// Options page relative to the extension root (options_ui.page or options_page).
    #[serde(default)]
    pub options: Option<String>,
    /// Small icon as a data: URL (PNG, at most 48 KB).
    #[serde(default)]
    pub icon: Option<String>,
    /// The store it came from and its id there: where updates are looked for.
    #[serde(default)]
    pub store: Option<Store>,
    #[serde(default)]
    pub store_id: String,
    /// Unix seconds of the last look for an update.
    #[serde(default)]
    pub checked: u64,
    /// A newer version, unpacked, that takes the place of this one at the next start.
    #[serde(default)]
    pub next: Option<Next>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Next {
    pub version: String,
    pub path: String,
    /// What it wants to do that the version in use cannot. It waits until the user has allowed that.
    #[serde(default)]
    pub asks: Vec<String>,
}

/// One row of the Extensions panel.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub store_id: String,
    pub enabled: bool,
    pub version: String,
    pub description: String,
    pub icon: Option<String>,
    pub popup: bool,
    pub options: bool,
    /// The version that waits, and what it asks for in addition.
    pub next: String,
    pub asks: Vec<String>,
}

pub fn root_dir() -> PathBuf {
    crate::state::BrowserStorage::app_data_dir().join("extensions")
}

fn registry_path() -> PathBuf {
    crate::state::BrowserStorage::app_data_dir().join("extensions.json")
}

pub fn load_registry() -> BTreeMap<String, Meta> {
    // A damaged file is kept aside and an unreadable one is not written over.
    let mut reg: BTreeMap<String, Meta> = crate::state::load_json(&registry_path()).unwrap_or_default();
    // Entries saved by older versions (or with an icon too large then) get their icon now.
    let mut changed = false;
    for m in reg.values_mut() {
        if m.icon.is_none() && !m.path.is_empty() {
            if let Ok(fresh) = read_manifest(Path::new(&m.path)) {
                if fresh.icon.is_some() {
                    m.icon = fresh.icon;
                    changed = true;
                }
            }
        }
    }
    if changed {
        save_registry(&reg);
    }
    reg
}

pub fn save_registry(r: &BTreeMap<String, Meta>) {
    if let Ok(t) = serde_json::to_string_pretty(r) {
        let _ = crate::state::write_atomic(&registry_path(), t.as_bytes());
    }
}

/// Join WebView2's list (id, name, enabled) with what Shunno read from the manifests. Only the
/// extensions the user added are listed: WebView2 also reports its own built-in components (the
/// PDF viewer, the clipboard helper), which are part of the runtime, not something to manage.
pub fn entries(installed: &[(String, String, bool)], reg: &BTreeMap<String, Meta>) -> Vec<Entry> {
    let mut v: Vec<Entry> = installed
        .iter()
        .filter(|(id, _, _)| reg.contains_key(id))
        .map(|(id, name, enabled)| {
            let m = reg.get(id).cloned().unwrap_or_default();
            Entry {
                id: id.clone(),
                store_id: store_of(&m).map(|s| s.1).unwrap_or_default(),
                name: if m.name.is_empty() { name.clone() } else { m.name },
                enabled: *enabled,
                version: m.version,
                description: m.description,
                icon: m.icon,
                popup: m.popup.is_some(),
                options: m.options.is_some(),
                next: m.next.as_ref().map(|n| n.version.clone()).unwrap_or_default(),
                asks: m.next.map(|n| n.asks).unwrap_or_default(),
            }
        })
        .collect();
    v.sort_by_key(|e| e.name.to_lowercase());
    v
}

/// `chrome-extension://<id>/<page>` for a popup or options page, when the extension has one.
pub fn page_url(id: &str, meta: &Meta, which: &str) -> Option<String> {
    let page = match which {
        "popup" => meta.popup.as_deref(),
        "options" => meta.options.as_deref(),
        _ => None,
    }?;
    let ok_id = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if !ok_id || page.contains("..") || page.contains("://") || page.contains('\\') || page.contains(':') {
        return None;
    }
    Some(format!("chrome-extension://{id}/{}", page.trim_start_matches('/')))
}

// ------------------------------------------------------------------ manifest.json

/// Resolve "__MSG_key__" names from _locales/<default_locale>/messages.json.
fn localize(dir: &Path, default_locale: Option<&str>, s: &str) -> String {
    let Some(key) = s.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) else {
        return s.to_string();
    };
    let locale = default_locale.unwrap_or("en");
    // One plain folder name (a locale such as "en" or "pt_BR"): never a path.
    if locale.is_empty() || locale.len() > 32 || !locale.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return key.to_string();
    }
    let file = dir.join("_locales").join(locale).join("messages.json");
    let msgs: serde_json::Value = fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    // Message keys are case-insensitive.
    msgs.as_object()
        .and_then(|o| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
        .and_then(|(_, v)| v.get("message"))
        .and_then(|m| m.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| key.to_string())
}

/// A path from a manifest, resolved inside `dir` and nowhere else. On Windows `Path::join` replaces
/// the base for "\\x", "C:\\x" and "\\\\host\\share\\x" (a network share would be contacted and
/// the user's credentials offered), so only plain relative components are accepted, and the file
/// that results must really lie in `dir`.
pub fn safe_join(dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.trim_start_matches('/');
    if rel.is_empty() || rel.contains(':') || rel.contains('\\') || rel.contains('\0') {
        return None;
    }
    let p = Path::new(rel);
    if !p.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
        return None;
    }
    let full = dir.join(p);
    let real = full.canonicalize().ok()?;
    real.starts_with(dir.canonicalize().ok()?).then_some(real)
}

/// Read what the panel needs from an extension folder's manifest.json.
pub fn read_manifest(dir: &Path) -> Result<Meta, String> {
    let text = fs::read_to_string(dir.join("manifest.json")).map_err(|_| "This folder has no manifest.json, so it is not an extension.".to_string())?;
    let text = text.trim_start_matches('\u{feff}');
    let m: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("manifest.json could not be read: {e}"))?;
    let locale = m.get("default_locale").and_then(|v| v.as_str());
    let s = |k: &str| m.get(k).and_then(|v| v.as_str()).map(|v| localize(dir, locale, v)).unwrap_or_default();
    let name = s("name");
    if name.is_empty() {
        return Err("manifest.json has no name.".into());
    }
    let action = m.get("action").or_else(|| m.get("browser_action")).or_else(|| m.get("page_action"));
    let popup = action.and_then(|a| a.get("default_popup")).and_then(|v| v.as_str()).filter(|p| !p.is_empty()).map(str::to_string);
    let options = m
        .get("options_ui")
        .and_then(|o| o.get("page"))
        .or_else(|| m.get("options_page"))
        .and_then(|v| v.as_str())
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let icon = icon_candidates(&m, action).into_iter().find_map(|rel| safe_join(dir, &rel).and_then(|f| icon_data_url(&f)));
    Ok(Meta {
        name: name.chars().take(60).collect(),
        version: s("version").chars().take(20).collect(),
        description: s("description").chars().take(140).collect(),
        path: dir.to_string_lossy().into_owned(),
        popup,
        options,
        icon,
        ..Meta::default()
    })
}

/// PNG icons from "icons" and the action's default_icon, closest to 48 px first (larger wins a tie):
/// sharp at the toolbar's 20 px on high-DPI screens and at 36 px in the panel.
fn icon_candidates(m: &serde_json::Value, action: Option<&serde_json::Value>) -> Vec<String> {
    let mut cands: Vec<(u32, String)> = Vec::new();
    for src in [m.get("icons"), action.and_then(|a| a.get("default_icon"))].into_iter().flatten() {
        if let Some(o) = src.as_object() {
            for (k, v) in o {
                if let (Ok(n), Some(p)) = (k.parse::<u32>(), v.as_str()) {
                    cands.push((n, p.to_string()));
                }
            }
        } else if let Some(p) = src.as_str() {
            cands.push((32, p.to_string()));
        }
    }
    cands.sort_by_key(|(n, _)| ((*n as i64 - 48).abs(), -(*n as i64)));
    cands.into_iter().map(|(_, p)| p).filter(|p| p.to_ascii_lowercase().ends_with(".png") && !p.contains("..")).collect()
}

fn icon_data_url(file: &Path) -> Option<String> {
    let bytes = fs::read(file).ok()?;
    if bytes.len() > 128 * 1024 || !bytes.starts_with(b"\x89PNG") {
        return None;
    }
    Some(format!("data:image/png;base64,{}", base64(&bytes)))
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

// ------------------------------------------------------------------ installing files

/// Folder name for an extension copy: its name as a slug plus a number to keep it unique.
pub fn slug(name: &str) -> String {
    let s: String = name.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    let s: String = s.chars().take(40).collect();
    if s.is_empty() {
        "extension".into()
    } else {
        s
    }
}

fn fresh_dir(name: &str) -> PathBuf {
    let root = root_dir();
    let base = slug(name);
    let mut n = 1;
    loop {
        let d = root.join(if n == 1 { base.clone() } else { format!("{base}-{n}") });
        if !d.exists() {
            return d;
        }
        n += 1;
    }
}

/// Byte offset of the ZIP inside a .crx (CRX2 or CRX3), or 0 for a plain .zip.
pub fn crx_zip_offset(b: &[u8]) -> Result<usize, String> {
    if b.starts_with(b"PK\x03\x04") {
        return Ok(0);
    }
    if !b.starts_with(b"Cr24") || b.len() < 16 {
        return Err("This is not a .crx or .zip extension file.".into());
    }
    let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    let off = match u(4) {
        2 => return Err("This .crx is of the old kind (version 2), which Chrome does not accept any more either.".into()),
        3 => 12usize.checked_add(u(8)),
        v => return Err(format!("Unsupported .crx version {v}.")),
    }
    .ok_or("Damaged .crx header.")?;
    if off + 4 > b.len() || &b[off..off + 4] != b"PK\x03\x04" {
        return Err("Damaged .crx file.".into());
    }
    Ok(off)
}

// ------------------------------------------------------------------ signatures of packages

/// The two kinds of proof in a .crx file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Proof {
    /// RSA, PKCS #1 v1.5, SHA-256.
    Rsa,
    /// ECDSA P-256, SHA-256, signature in DER.
    Ecdsa,
}

/// Checks one signature: kind, public key (SubjectPublicKeyInfo), SHA-256 of the message, signature.
pub type Verify = fn(Proof, &[u8], &[u8; 32], &[u8]) -> bool;

/// SHA-256 of the key the Chrome Web Store signs every package with (Chromium, crx_verifier.cc).
const CHROME_STORE_KEY: &str = "61f7f2a6bfcf74cd0bc1fe2497cc9b04254c658f79f2145392867ea8366367cf";

/// Who signed a package: its id and the key that id is made from.
#[derive(Debug, PartialEq)]
pub struct Signed {
    pub id: String,
    pub key: Vec<u8>,
}

/// The length-delimited fields of a protocol buffer message; None if it is damaged.
fn fields(mut b: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    fn varint(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for i in 0..10 {
            let (&x, rest) = b.split_first()?;
            *b = rest;
            v |= ((x & 0x7f) as u64).checked_shl(7 * i)?;
            if x < 0x80 {
                return Some(v);
            }
        }
        None
    }
    let mut out = Vec::new();
    while !b.is_empty() {
        let tag = varint(&mut b)?;
        match tag & 7 {
            0 => drop(varint(&mut b)?),
            2 => {
                let n = usize::try_from(varint(&mut b)?).ok()?;
                out.push((tag >> 3, b.get(..n)?));
                b = &b[n..];
            }
            _ => return None,
        }
    }
    Some(out)
}

/// An extension's id: the first 16 bytes of the key's SHA-256, in the letters a to p.
pub fn id_of_key(key: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    letters(&Sha256::digest(key)[..16])
}

fn letters(b: &[u8]) -> String {
    b.iter().flat_map(|x| [x >> 4, x & 15]).map(|n| (b'a' + n) as char).collect()
}

/// Checks a .crx as Chromium does: every signature in it must be right, and one must be by the key
/// its id is made from. `store`: the store it comes from; the Chrome Web Store signs as well.
pub fn check_crx(b: &[u8], store: Option<Store>, verify: Verify) -> Result<Signed, String> {
    use sha2::{Digest, Sha256};
    const BAD: &str = "The signature of this extension package is not valid. It was damaged or changed.";
    let off = crx_zip_offset(b)?;
    if off == 0 {
        return Err("This package is not signed.".into());
    }
    let head = fields(&b[12..off]).ok_or(BAD)?;
    let data = head.iter().find(|(n, _)| *n == 10_000).ok_or(BAD)?.1;
    let id = fields(data).ok_or(BAD)?.iter().find(|(n, v)| *n == 1 && v.len() == 16).map(|(_, v)| letters(v)).ok_or(BAD)?;
    let mut h = Sha256::new();
    h.update(b"CRX3 SignedData\0");
    h.update((data.len() as u32).to_le_bytes());
    h.update(data);
    h.update(&b[off..]);
    let digest: [u8; 32] = h.finalize().into();
    let (mut own, mut by_store) = (None, false);
    for (n, p) in head.iter().filter(|(n, _)| *n == 2 || *n == 3) {
        let p = fields(p).ok_or(BAD)?;
        let part = |k: u64| p.iter().find(|(n, _)| *n == k).map(|(_, v)| *v).ok_or(BAD);
        let (key, sig) = (part(1)?, part(2)?);
        if !verify(if *n == 2 { Proof::Rsa } else { Proof::Ecdsa }, key, &digest, sig) {
            return Err(BAD.into());
        }
        by_store |= hex::encode(Sha256::digest(key)) == CHROME_STORE_KEY;
        if id_of_key(key) == id {
            own = Some(key.to_vec());
        }
    }
    let key = own.ok_or(BAD)?;
    if store == Some(Store::Chrome) && !by_store {
        return Err("This package does not carry the signature of the Chrome Web Store.".into());
    }
    Ok(Signed { id, key })
}

/// r and s of an ECDSA signature in DER, 32 bytes each, as Windows takes them.
pub fn ecdsa_raw(der: &[u8]) -> Option<[u8; 64]> {
    let body = der.strip_prefix(&[0x30])?;
    let (&n, body) = body.split_first()?;
    if n as usize != body.len() || n >= 0x80 {
        return None;
    }
    let mut out = [0u8; 64];
    let mut rest = body;
    for half in out.chunks_mut(32) {
        let (&n, r) = rest.strip_prefix(&[0x02])?.split_first()?;
        let v = r.get(..n as usize)?;
        rest = &r[n as usize..];
        let v = &v[v.iter().position(|x| *x != 0).unwrap_or(v.len())..];
        half.get_mut(32usize.checked_sub(v.len())?..)?.copy_from_slice(v);
    }
    rest.is_empty().then_some(out)
}

/// With Windows' own cryptography.
#[cfg(windows)]
pub fn verify_signature(kind: Proof, key: &[u8], digest: &[u8; 32], sig: &[u8]) -> bool {
    use windows::core::w;
    use windows::Win32::Security::Cryptography::*;
    let raw;
    let sig = match kind {
        Proof::Rsa => sig,
        Proof::Ecdsa => match ecdsa_raw(sig) {
            Some(r) => {
                raw = r;
                &raw[..]
            }
            None => return false,
        },
    };
    unsafe {
        let mut n = 0u32;
        // 8 byte aligned: the answer is a structure that points into itself.
        if CryptDecodeObjectEx(X509_ASN_ENCODING, X509_PUBLIC_KEY_INFO, key, 0, None, None, &mut n).is_err() {
            return false;
        }
        let mut buf = vec![0u64; (n as usize).div_ceil(8)];
        if CryptDecodeObjectEx(X509_ASN_ENCODING, X509_PUBLIC_KEY_INFO, key, 0, None, Some(buf.as_mut_ptr().cast()), &mut n).is_err() {
            return false;
        }
        let info = &*buf.as_ptr().cast::<CERT_PUBLIC_KEY_INFO>();
        let is_rsa = info.Algorithm.pszObjId.to_string().is_ok_and(|o| o == "1.2.840.113549.1.1.1");
        if is_rsa != (kind == Proof::Rsa) {
            return false;
        }
        let mut h = BCRYPT_KEY_HANDLE::default();
        if CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, CRYPT_IMPORT_PUBLIC_KEY_FLAGS(0), None, &mut h).is_err() {
            return false;
        }
        let pad = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: w!("SHA256") };
        let (pad, flags) = if is_rsa { (Some(&pad as *const _ as *const core::ffi::c_void), BCRYPT_PAD_PKCS1) } else { (None, BCRYPT_FLAGS(0)) };
        let ok = BCryptVerifySignature(h, pad, digest, sig, flags).is_ok();
        let _ = BCryptDestroyKey(h);
        ok
    }
}
#[cfg(not(windows))]
pub fn verify_signature(_: Proof, _: &[u8], _: &[u8; 32], _: &[u8]) -> bool {
    false
}

/// Gives an unpacked extension the key its store id is made from, so that WebView2 runs it under that
/// id wherever the folder is. Without one (`None`) the id comes from the folder's path.
pub fn write_key(dir: &Path, key: Option<&[u8]>) -> Result<(), String> {
    let file = dir.join("manifest.json");
    let text = fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let mut m: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let o = m.as_object_mut().ok_or("manifest.json is not an object.")?;
    match key {
        Some(k) => drop(o.insert("key".into(), base64(k).into())),
        None => drop(o.remove("key")),
    }
    fs::write(&file, serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ updates

const CHECK_EVERY: u64 = 86_400;

/// The store and id to ask about an installed extension. Versions before 2.57 only named the folder
/// after the id; such an id belongs to one of the two stores.
pub fn store_of(m: &Meta) -> Option<(Vec<Store>, String)> {
    if is_extension_id(&m.store_id) {
        return Some((m.store.map_or(vec![Store::Chrome, Store::Edge], |s| vec![s]), m.store_id.clone()));
    }
    let id = m.path.split(['/', '\\']).rev().find_map(|p| Some(p.split('-').next()?).filter(|p| is_extension_id(p)))?;
    Some((vec![Store::Chrome, Store::Edge], id.to_string()))
}

pub fn update_is_due(m: &Meta, now: u64) -> bool {
    store_of(m).is_some() && (m.checked > now || now - m.checked >= CHECK_EVERY)
}

/// Asks the store whether there is a version after `version`.
pub fn update_query(store: Store, id: &str, version: &str, chrome_version: &str) -> String {
    let base = match store {
        Store::Chrome => format!("https://clients2.google.com/service/update2/crx?response=updatecheck&prodversion={chrome_version}&acceptformat=crx3"),
        Store::Edge => format!("https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=updatecheck&prodversion={chrome_version}&acceptformat=crx3"),
    };
    let version: String = version.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    format!("{base}&x=id%3D{id}%26v%3D{version}%26uc")
}

/// The version the store's answer (XML) offers for `id`; None when there is none.
pub fn offered_version(xml: &str, id: &str) -> Option<String> {
    let app = xml.split("<app ").skip(1).find(|a| a.split('>').next().is_some_and(|t| t.contains(&format!("appid=\"{id}\""))))?;
    let app = app.split("</app>").next()?;
    let tag = app.split("<updatecheck ").nth(1)?.split('>').next()?;
    let attr = |k: &str| tag.split(&format!("{k}=\"")).nth(1).and_then(|v| v.split('"').next());
    if attr("status") != Some("ok") {
        return None;
    }
    // " version=": there is a "prodversionmin", too.
    let v = format!(" {tag}").split(" version=\"").nth(1)?.split('"').next()?.to_string();
    (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')).then_some(v)
}

/// Up to four numbers, as Chrome compares versions.
pub fn newer(candidate: &str, current: &str) -> bool {
    let p = |v: &str| {
        let mut n = [0u64; 4];
        v.split('.').take(4).enumerate().for_each(|(i, x)| n[i] = x.parse().unwrap_or(0));
        n
    };
    p(candidate) > p(current)
}

/// Permissions Chrome does not warn about.
const QUIET: &[&str] = &[
    "activeTab", "alarms", "contextMenus", "cookies", "declarativeContent", "declarativeNetRequestFeedback", "declarativeNetRequestWithHostAccess", "fontSettings",
    "gcm", "identity", "idle", "menus", "offscreen", "power", "scripting", "sidePanel", "storage", "unlimitedStorage", "webRequest", "webRequestBlocking", "webRequestAuthProvider",
];

/// What an extension may do: its permissions and the sites it works on.
fn wants(dir: &Path) -> (Vec<String>, Vec<String>) {
    let m: serde_json::Value = fs::read_to_string(dir.join("manifest.json")).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default();
    let list = |v: Option<&serde_json::Value>| -> Vec<String> { v.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default() };
    let mut hosts = list(m.get("host_permissions"));
    for c in m.get("content_scripts").and_then(|c| c.as_array()).into_iter().flatten() {
        hosts.extend(list(c.get("matches")));
    }
    let (sites, perms): (Vec<String>, Vec<String>) = list(m.get("permissions")).into_iter().partition(|p| p.contains("://") || p == "<all_urls>");
    hosts.extend(sites);
    (perms, hosts)
}

/// What the extension in `new` asks for beyond the one in `old`.
pub fn asks_for(old: &Path, new: &Path) -> Vec<String> {
    let ((p0, h0), (p1, h1)) = (wants(old), wants(new));
    let all = |h: &[String]| h.iter().any(|x| x == "<all_urls>" || x == "*://*/*") || (h.iter().any(|x| x == "https://*/*") && h.iter().any(|x| x == "http://*/*"));
    let mut out: Vec<String> = p1.into_iter().filter(|p| !p0.contains(p) && !QUIET.contains(&p.as_str())).collect();
    if !all(&h0) {
        out.extend(h1.into_iter().filter(|h| !h0.contains(h)));
    }
    out.sort();
    out.dedup();
    out
}

/// Puts the folder `new` where `current` is. On failure everything is as before.
pub fn replace_copy(current: &Path, new: &Path) -> std::io::Result<()> {
    let aside = current.with_file_name(format!(".old-{}", std::process::id()));
    let _ = fs::remove_dir_all(&aside);
    fs::rename(current, &aside)?;
    if let Err(e) = fs::rename(new, current) {
        let _ = fs::rename(&aside, current);
        return Err(e);
    }
    let _ = fs::remove_dir_all(&aside);
    Ok(())
}

/// At the start, before the web engine reads the extensions: the versions that wait take their places.
pub fn apply_updates(reg: &mut BTreeMap<String, Meta>) -> usize {
    let mut n = 0;
    for m in reg.values_mut() {
        let Some(next) = m.next.clone().filter(|n| n.asks.is_empty()) else { continue };
        let (current, new) = (PathBuf::from(&m.path), PathBuf::from(&next.path));
        let ready = read_manifest(&new).is_ok_and(|x| x.version == next.version);
        if !ready {
            delete_copy(&next.path);
        }
        if ready && replace_copy(&current, &new).is_err() {
            continue; // still in use: at the next start
        }
        m.next = None;
        if let (true, Ok(fresh)) = (ready, read_manifest(&current)) {
            *m = Meta { store: m.store, store_id: std::mem::take(&mut m.store_id), checked: m.checked, ..fresh };
            n += 1;
        }
    }
    n
}

/// Checks and unpacks a store package. `keyed`: it runs under its store id. (Installed before v2.57
/// it has another one, which its settings belong to, and an update must keep that.)
pub fn unpack_store(bytes: &[u8], store: Store, id: &str, keyed: bool) -> Result<(PathBuf, Meta), String> {
    let signed = check_crx(bytes, Some(store), verify_signature)?;
    if signed.id != id {
        return Err("The store sent the package of another extension.".into());
    }
    let dir = unpack_bytes(bytes, id)?;
    let done = (|| {
        write_key(&dir, keyed.then_some(&signed.key[..]))?;
        read_manifest(&dir)
    })();
    match done {
        Ok(m) => Ok((dir, Meta { store: Some(store), store_id: id.to_string(), ..m })),
        Err(e) => {
            delete_copy(&dir.to_string_lossy());
            Err(e)
        }
    }
}

/// Unpack a .crx (its signature must be right) or .zip into a new folder under the extensions folder.
pub fn unpack_archive(file: &Path) -> Result<PathBuf, String> {
    const FILE_LIMIT: u64 = 200 * 1024 * 1024;
    let mut bytes = Vec::new();
    // Read at most one byte past the limit: a huge file must not be loaded before it is refused.
    fs::File::open(file)
        .and_then(|f| f.take(FILE_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Could not read the file: {e}"))?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err("The extension file is larger than 200 MB.".into());
    }
    if crx_zip_offset(&bytes)? > 0 {
        check_crx(&bytes, None, verify_signature)?;
    }
    unpack_bytes(&bytes, &file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
}

fn unpack_bytes(bytes: &[u8], name: &str) -> Result<PathBuf, String> {
    let off = crx_zip_offset(bytes)?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes[off..])).map_err(|e| format!("The archive could not be opened: {e}"))?;
    let dest = fresh_dir(name);
    const LIMIT: u64 = 500 * 1024 * 1024;
    let extract = |zip: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>| -> Result<(), String> {
        let mut total: u64 = 0;
        if zip.len() > 10_000 {
            return Err("The extension has more than 10,000 files.".into());
        }
        for i in 0..zip.len() {
            let f = zip.by_index(i).map_err(|e| e.to_string())?;
            // enclosed_name() refuses absolute paths and "..": nothing can land outside `dest`.
            let Some(rel) = f.enclosed_name() else { continue };
            let out = dest.join(rel);
            if f.is_dir() {
                fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                continue;
            }
            if let Some(p) = out.parent() {
                fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let mut w = fs::File::create(&out).map_err(|e| e.to_string())?;
            // Count what is really written (the sizes in the archive can lie).
            let room = LIMIT - total;
            let n = std::io::copy(&mut f.take(room + 1), &mut w).map_err(|e| e.to_string())?;
            total += n;
            if total > LIMIT {
                return Err("The extension unpacks to more than 500 MB.".into());
            }
        }
        Ok(())
    };
    if let Err(e) = extract(&mut zip) {
        let _ = fs::remove_dir_all(&dest);
        return Err(e);
    }
    // Some archives wrap everything in one top folder.
    let dest = if dest.join("manifest.json").exists() {
        dest
    } else {
        let only: Vec<PathBuf> = fs::read_dir(&dest).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        match only.as_slice() {
            [one] if one.join("manifest.json").exists() => one.clone(),
            _ => dest,
        }
    };
    Ok(dest)
}

/// Web stores whose extensions WebView2 can run (Chromium extensions): the Chrome Web Store (which
/// Brave also uses) and Microsoft Edge Add-ons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Store {
    Chrome,
    Edge,
}

fn is_extension_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The store and extension id of a store detail page, e.g.
/// https://chromewebstore.google.com/detail/ublock-origin-lite/ddkjiahejlhfcafbddmgiahcphecmpfh
pub fn store_extension(url: &str) -> Option<(Store, String)> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    let segs: Vec<&str> = u.path_segments()?.filter(|s| !s.is_empty()).collect();
    let (store, rest): (Store, &[&str]) = match host.as_str() {
        "chromewebstore.google.com" if segs.first() == Some(&"detail") => (Store::Chrome, &segs[1..]),
        "chrome.google.com" if segs.len() > 2 && segs[0] == "webstore" && segs[1] == "detail" => (Store::Chrome, &segs[2..]),
        "microsoftedge.microsoft.com" if segs.len() > 2 && segs[0] == "addons" && segs[1] == "detail" => (Store::Edge, &segs[2..]),
        _ => return None,
    };
    // The id is the last 32-letter (a to p) segment: /detail/<name>/<id> or /detail/<id>.
    rest.iter().rev().find(|s| is_extension_id(s)).map(|id| (store, id.to_string()))
}

/// Where the store serves the packaged extension (.crx) for `id`. `chrome_version` is the engine's
/// Chromium version; the Chrome Web Store needs it to pick a compatible package.
pub fn store_crx_url(store: Store, id: &str, chrome_version: &str) -> String {
    match store {
        Store::Chrome => format!(
            "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={chrome_version}&acceptformat=crx2,crx3&x=id%3D{id}%26uc"
        ),
        Store::Edge => format!("https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=redirect&x=id%3D{id}%26installsource%3Dondemand%26uc"),
    }
}

/// The Chromium version in a User-Agent string ("Chrome/131.0.6778.86" gives "131.0.6778.86").
pub fn chrome_version_from_ua(ua: &str) -> Option<String> {
    let v = ua.split("Chrome/").nth(1)?.split_whitespace().next()?;
    (!v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| v.to_string())
}

/// Copy an unpacked extension folder (skipping .git and node_modules) into the extensions folder.
pub fn copy_folder(src: &Path) -> Result<PathBuf, String> {
    let meta = read_manifest(src)?;
    let dest = fresh_dir(&meta.name);
    fn walk(from: &Path, to: &Path, budget: &mut u64) -> std::io::Result<()> {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() {
            let name = e.file_name();
            let ft = e.file_type()?;
            if ft.is_symlink() || name == ".git" || name == "node_modules" {
                continue;
            }
            if ft.is_dir() {
                walk(&e.path(), &to.join(&name), budget)?;
            } else {
                let len = e.metadata()?.len();
                if len > *budget {
                    return Err(std::io::Error::other("too large"));
                }
                *budget -= len;
                fs::copy(e.path(), to.join(&name))?;
            }
        }
        Ok(())
    }
    let mut budget = 500 * 1024 * 1024;
    if let Err(e) = walk(src, &dest, &mut budget) {
        let _ = fs::remove_dir_all(&dest);
        return Err(format!("Could not copy the extension: {e}"));
    }
    Ok(dest)
}

/// Delete Shunno's copy of an extension (only ever inside the extensions folder).
pub fn delete_copy(path: &str) {
    let p = PathBuf::from(path);
    if let (Ok(p), Ok(root)) = (p.canonicalize(), root_dir().canonicalize()) {
        if p.starts_with(&root) && p != root {
            let _ = fs::remove_dir_all(&p);
            // An archive that wrapped everything in one folder left an empty parent: remove it too.
            let mut up = p.parent();
            while let Some(d) = up.filter(|d| *d != root && d.starts_with(&root)) {
                if fs::remove_dir(d).is_err() {
                    break; // not empty
                }
                up = d.parent();
            }
        }
    }
}

// ------------------------------------------------------------------ pickers

/// Native picker: a folder (unpacked extension) or a .crx/.zip file.
#[cfg(windows)]
pub fn pick(hwnd: isize, folder: bool) -> Option<PathBuf> {
    use windows::core::w;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        if folder {
            let opts = dlg.GetOptions().ok()?;
            let _ = dlg.SetOptions(opts | FOS_PICKFOLDERS);
            let _ = dlg.SetTitle(w!("Choose an unpacked extension folder (with manifest.json)"));
        } else {
            let filters = [
                COMDLG_FILTERSPEC { pszName: w!("Extension (*.crx, *.zip)"), pszSpec: w!("*.crx;*.zip") },
                COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
            ];
            let _ = dlg.SetFileTypes(&filters);
            let _ = dlg.SetTitle(w!("Add an extension file"));
        }
        dlg.Show(Some(HWND(hwnd as *mut _))).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
        s.map(PathBuf::from)
    }
}
#[cfg(not(windows))]
pub fn pick(_hwnd: isize, _folder: bool) -> Option<PathBuf> {
    None
}
