//! Backup and restore: one file with passwords, bookmarks and settings, locked with a password the
//! user chooses.
//!
//! The vault on this PC is sealed for one Windows account (DPAPI), so a new PC or a reinstalled Windows
//! cannot read it. This file can be opened anywhere, by whoever knows its password. Hence:
//!
//! * The key comes from the password through Argon2id (64 MB, 3 passes), so guessing is slow.
//! * The content is encrypted and authenticated with XChaCha20-Poly1305. The header is authenticated,
//!   too. A wrong password and a changed file both fail, and nothing is restored then.
//! * Nothing is written unencrypted, not even for a moment.

use crate::blocker::FilterSettings;
use crate::passwords::VaultData;
use crate::permissions;
use crate::state::{BookmarkEntry, GlobalSettings, SitePolicy};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const MAGIC: &[u8; 8] = b"SHUNNOB1";
/// Magic, memory in KiB, passes, salt, nonce.
const HEADER: usize = 8 + 4 + 4 + 16 + 24;
const MEMORY_KIB: u32 = 64 * 1024;
const PASSES: u32 = 3;
pub const MAX_FILE: u64 = 64 * 1024 * 1024;
pub const MIN_PASSWORD: usize = 10;
pub const EXTENSION: &str = "shunnobackup";

/// What a backup holds. Every part may be missing in a file of another version.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Backup {
    /// The Shunno that wrote it, and when (Unix seconds).
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub passwords: VaultData,
    #[serde(default)]
    pub bookmarks: Vec<BookmarkEntry>,
    #[serde(default)]
    pub settings: Option<GlobalSettings>,
    #[serde(default)]
    pub sites: HashMap<String, SitePolicy>,
    #[serde(default)]
    pub permissions: permissions::Store,
    #[serde(default)]
    pub filters: Option<FilterSettings>,
    #[serde(default)]
    pub my_filters: String,
    /// User scripts: file name and text.
    #[serde(default)]
    pub scripts: Vec<(String, String)>,
}

fn key(password: &str, salt: &[u8], memory: u32, passes: u32) -> Result<[u8; 32], String> {
    let params = Params::new(memory, passes, 1, Some(32)).map_err(|e| e.to_string())?;
    let mut out = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(password.as_bytes(), salt, &mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// The encrypted file for `plain`.
pub fn seal(plain: &[u8], password: &str) -> Result<Vec<u8>, String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!("The password needs at least {MIN_PASSWORD} characters."));
    }
    let mut out = Vec::with_capacity(HEADER + plain.len() + 16);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&MEMORY_KIB.to_le_bytes());
    out.extend_from_slice(&PASSES.to_le_bytes());
    let mut random = [0u8; 40];
    rand::rngs::OsRng.fill_bytes(&mut random);
    out.extend_from_slice(&random);
    let k = key(password, &random[..16], MEMORY_KIB, PASSES)?;
    let sealed = XChaCha20Poly1305::new(&k.into()).encrypt(XNonce::from_slice(&random[16..]), Payload { msg: plain, aad: &out }).map_err(|_| "Encryption failed.")?;
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Is this a backup of Shunno at all?
pub fn is_backup(file: &[u8]) -> bool {
    file.len() > HEADER && file.starts_with(MAGIC)
}

pub fn open(file: &[u8], password: &str) -> Result<Vec<u8>, String> {
    if !is_backup(file) {
        return Err("This is not a Shunno backup file.".into());
    }
    let (head, body) = file.split_at(HEADER);
    let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (memory, passes) = (number(8), number(12));
    // From the file, before it is known to be genuine: it must not take all memory or run for hours.
    if !(8 * 1024..=512 * 1024).contains(&memory) || !(1..=16).contains(&passes) {
        return Err("This backup file is damaged.".into());
    }
    let k = key(password, &head[16..32], memory, passes)?;
    XChaCha20Poly1305::new(&k.into())
        .decrypt(XNonce::from_slice(&head[32..56]), Payload { msg: body, aad: head })
        .map_err(|_| "Wrong password, or the file is damaged. Nothing was changed.".into())
}

pub fn write(b: &Backup, password: &str) -> Result<Vec<u8>, String> {
    seal(&serde_json::to_vec(b).map_err(|e| e.to_string())?, password)
}

pub fn read(file: &[u8], password: &str) -> Result<Backup, String> {
    serde_json::from_slice(&open(file, password)?).map_err(|_| "This backup was made by a newer version of Shunno. Update Shunno, then try again.".into())
}

// ------------------------------------------------------------------ restoring

/// Adds the logins of `from`. Where both have one for the same site and name, the one changed last
/// stays. Returns how many were added and how many updated.
pub fn merge_passwords(into: &mut VaultData, from: VaultData) -> (usize, usize) {
    let (mut added, mut updated) = (0, 0);
    for c in from.creds {
        if c.password.is_empty() || crate::passwords::origin_of(&c.origin).is_none() {
            continue;
        }
        match into.creds.iter_mut().find(|x| crate::passwords::same_site(&x.origin, &c.origin) && x.username == c.username) {
            Some(x) if x.password != c.password && c.updated > x.updated => {
                (x.password, x.updated) = (c.password, c.updated);
                updated += 1;
            }
            Some(_) => {}
            None => {
                let id = into.creds.iter().map(|x| x.id).max().unwrap_or(0) + 1;
                into.creds.push(crate::passwords::Credential { id, ..c });
                added += 1;
            }
        }
    }
    for n in from.never {
        into.add_never(&n);
    }
    (added, updated)
}

/// Adds the bookmarks not there yet (same address in the same folder). Returns how many.
pub fn merge_bookmarks(into: &mut Vec<BookmarkEntry>, from: Vec<BookmarkEntry>) -> usize {
    let before = into.len();
    for b in from {
        if !into.iter().any(|x| x.url == b.url && x.folder == b.folder) {
            into.push(b);
        }
    }
    into.len() - before
}

/// The settings as they fit this PC.
pub fn fit_settings(mut s: GlobalSettings) -> GlobalSettings {
    s.custom_downloads_dir = s.custom_downloads_dir.filter(|d| std::path::Path::new(d).is_dir());
    s.quick_shortcuts.truncate(crate::state::MAX_SHORTCUTS);
    if s.search_engines.is_empty() {
        s.search_engines = GlobalSettings::default().search_engines;
    }
    if s.active_search_engine >= s.search_engines.len() {
        s.active_search_engine = 0;
    }
    s
}

/// "1 password" or "3 passwords".
pub fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}
