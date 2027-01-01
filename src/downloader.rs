use crate::state::{hidden_command, BrowserStorage};
use futures_util::StreamExt;
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, COOKIE, RANGE, REFERER, USER_AGENT};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

/// A program Shunno fetches when it is first needed, and keeps at the newest release.
struct Tool {
    name: &'static str,
    exe: &'static str,
    /// The program, or a ZIP with it.
    url: &'static str,
    /// The SHA-256 of `url`, alone or in a list.
    sums: &'static str,
    /// The number of the newest version. Without one the program's own SHA-256 tells.
    version: Option<&'static str>,
    find: fn() -> Option<PathBuf>,
}
static FFMPEG: Tool = Tool {
    name: "FFmpeg",
    exe: "ffmpeg.exe",
    url: "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
    sums: "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256",
    version: Some("https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.ver"),
    find: BrowserStorage::find_ffmpeg,
};
static YTDLP: Tool = Tool {
    name: "yt-dlp",
    exe: "yt-dlp.exe",
    url: "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
    sums: "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS",
    version: None,
    find: BrowserStorage::find_ytdlp,
};

/// Task kinds. Empty string means a plain HTTP(S) file download.
pub const KIND_HTTP: &str = "";
pub const KIND_HLS: &str = "HLS";
pub const KIND_DASH: &str = "DASH";
pub const KIND_YTDLP: &str = "YTDLP";
/// yt-dlp, audio only, original codec (Opus or AAC; YouTube has no lossless audio).
pub const KIND_YTDLP_AUDIO: &str = "YTDLP_AUDIO";
/// yt-dlp, audio only, re-encoded to FLAC.
pub const KIND_YTDLP_FLAC: &str = "YTDLP_FLAC";
pub const KIND_NATIVE: &str = "NATIVE";

/// URL prefix that forces yt-dlp resolution of a web page (used by the floating bar for blob:/MSE players).
pub const YTDLP_PREFIX: &str = "ytdlp:";
pub const YTDLP_AUDIO_PREFIX: &str = "ytdlp-audio:";
pub const YTDLP_FLAC_PREFIX: &str = "ytdlp-flac:";

/// Split a routing prefix off a queued URL: (kind forced by the prefix, bare URL).
pub fn split_route_prefix(raw: &str) -> (Option<&'static str>, &str) {
    for (prefix, kind) in [(YTDLP_AUDIO_PREFIX, KIND_YTDLP_AUDIO), (YTDLP_FLAC_PREFIX, KIND_YTDLP_FLAC), (YTDLP_PREFIX, KIND_YTDLP)] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            return (Some(kind), rest);
        }
    }
    (None, raw)
}

/// Removes `cookies.txt` from every `*_ytdlp` job folder under `parts`; returns how many were removed.
fn purge_cookie_files_in(parts: &Path) -> usize {
    let Ok(rd) = fs::read_dir(parts) else { return 0 };
    let mut n = 0;
    for e in rd.flatten() {
        let is_job_dir = e.file_name().to_string_lossy().ends_with("_ytdlp") && e.path().is_dir();
        if is_job_dir && fs::remove_file(e.path().join("cookies.txt")).is_ok() {
            n += 1;
        }
    }
    n
}

mod sealed_cookie {
    use serde::{Deserialize, Deserializer, Serializer};
    const PREFIX: &str = "dpapi:";
    pub fn serialize<S: Serializer>(v: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
        match v.as_deref().and_then(crate::passwords::seal_secret) {
            Some(h) => s.serialize_some(&format!("{PREFIX}{h}")),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
        let o = Option::<String>::deserialize(d)?;
        // A queue file from an older version holds plain text; it is read once and sealed on the next save.
        Ok(o.and_then(|t| match t.strip_prefix(PREFIX) {
            Some(h) => crate::passwords::unseal_secret(h),
            None => Some(t),
        }))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadTask {
    pub id: u64,
    pub url: String,
    pub file_name: String,
    pub total_bytes: i64,
    pub downloaded_bytes: u64,
    pub status: String, // "DOWNLOADING", "QUEUED", "PAUSED", "COMPLETED", "FAILED", "MUXING"
    pub speed_bps: u64,
    pub threads: usize,
    pub category: String,
    pub supports_ranges: bool,
    pub referer: Option<String>,
    /// Session cookies for this download. Kept in memory as is; written to the queue file only
    /// DPAPI sealed, and dropped once the download completes.
    #[serde(default, with = "sealed_cookie")]
    pub cookie: Option<String>,
    pub sha256: Option<String>,
    pub saved_path: Option<String>,
    pub error_message: Option<String>,
    pub segment_map: String,
    #[serde(default)]
    pub scheduled_start_epoch: Option<u64>,
    /// "", "HLS", "DASH", "YTDLP" or "NATIVE"
    #[serde(default)]
    pub kind: String,
    /// Second input for DASH video+audio muxing.
    #[serde(default)]
    pub audio_url: Option<String>,
    /// Started in a private tab: listed while Shunno runs, never written to its files.
    #[serde(skip)]
    pub private: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StreamProbeResult {
    pub url: String,
    pub size_bytes: Option<u64>,
    pub size_label: String,
    pub resolved_name: Option<String>,
}

pub enum EnqueueOutcome {
    Started,
    DuplicateDetected(DownloadTask),
}

pub fn sanitize_download_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("download.bin")
        .split('?')
        .next()
        .unwrap_or("download.bin")
        .trim();

    let mut cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f' | '\u{7f}' => '_',
            _ => c,
        })
        // Bidirectional controls let "photo\u{202E}gpj.exe" display as "photoexe.jpg": drop them.
        .filter(|c| !matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .collect();

    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "_");
    }
    cleaned = cleaned.trim_matches(['.', ' ']).to_string();
    if cleaned.is_empty() {
        cleaned = "download.bin".to_string();
    }
    // Keep names well under MAX_PATH once joined with the downloads folder.
    if cleaned.chars().count() > 180 {
        let ext = Path::new(&cleaned)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{}", e))
            .unwrap_or_default();
        let stem: String = cleaned.chars().take(180usize.saturating_sub(ext.chars().count())).collect();
        cleaned = format!("{}{}", stem.trim_end(), ext);
    }

    // Prefix Windows reserved device names (CON, PRN, AUX, NUL, COM1-9, LPT1-9)
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let is_reserved = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "COM0" | "LPT0"
            | "COM\u{b9}" | "COM\u{b2}" | "COM\u{b3}" | "LPT\u{b9}" | "LPT\u{b2}" | "LPT\u{b3}"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    );
    if is_reserved {
        cleaned = format!("_{}", cleaned);
    }

    // Prevent writing into any scripts subdirectory
    // Nor a shortcut, a DLL redirection file or a shell class ("name.{...}"): Windows acts on these
    // by their ending alone, and Chrome renames them too.
    let low = cleaned.to_ascii_lowercase();
    let shell = low.rsplit_once('.').is_some_and(|(_, e)| matches!(e, "lnk" | "local") || (e.starts_with('{') && e.ends_with('}')));
    if low.ends_with(".js") || shell {
        cleaned.push_str(".download");
    }

    cleaned
}

pub fn format_human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn detect_download_category(file_name: &str) -> String {
    let ext = file_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "ts" | "m3u8" | "m4s" | "mpd" => "Videos".to_string(),
        "flac" | "alac" | "wav" | "aiff" | "aif" | "ape" | "wv" => "Lossless Audio".to_string(),
        "mp3" | "m4a" | "aac" | "ogg" | "oga" | "opus" | "wma" => "Audio".to_string(),
        "zip" | "rar" | "7z" | "tar" | "gz" | "iso" => "Archives".to_string(),
        "exe" | "msi" => "Programs".to_string(),
        _ => "Documents".to_string(),
    }
}

fn infer_extension_from_mime(mime: &str) -> Option<&'static str> {
    let m = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match m.as_str() {
        "video/mp4" => Some("mp4"),
        "video/webm" => Some("webm"),
        "video/x-matroska" => Some("mkv"),
        _ if m.ends_with("mpegurl") => Some("m3u8"),
        "audio/flac" | "audio/x-flac" => Some("flac"),
        "audio/mp4" | "audio/x-m4a" => Some("m4a"),
        "audio/mpeg" => Some("mp3"),
        "audio/wav" | "audio/x-wav" => Some("wav"),
        "audio/ogg" => Some("ogg"),
        "application/zip" => Some("zip"),
        "application/x-7z-compressed" => Some("7z"),
        "application/x-rar-compressed" | "application/vnd.rar" => Some("rar"),
        "application/pdf" => Some("pdf"),
        "application/x-msdownload" => Some("exe"),
        _ => None,
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        // Byte-wise: slicing the &str here could split a multi-byte character and panic.
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    let mut plain: Option<String> = None;
    for part in header_val.split(';') {
        let trimmed = part.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("filename*=") {
            if let Some((_, val)) = trimmed.split_once('=') {
                // RFC 5987: charset'lang'percent-encoded
                let v = val.trim().trim_matches('"');
                let encoded = v.splitn(3, '\'').nth(2).unwrap_or(v);
                let cleaned = percent_decode(encoded);
                if !cleaned.trim().is_empty() {
                    // filename* takes precedence over filename
                    return Some(sanitize_download_filename(&cleaned));
                }
            }
        } else if lower.starts_with("filename=") && plain.is_none() {
            if let Some((_, val)) = trimmed.split_once('=') {
                let cleaned = val.trim().trim_matches('"').trim_matches('\'').to_string();
                if !cleaned.is_empty() {
                    plain = Some(sanitize_download_filename(&cleaned));
                }
            }
        }
    }
    plain
}

/// Parses `Content-Range: bytes START-END/TOTAL` (TOTAL may be `*`).
pub fn parse_content_range(v: &str) -> Option<(u64, u64, Option<u64>)> {
    let rest = v.trim().strip_prefix("bytes")?.trim();
    let (range, total) = rest.split_once('/')?;
    let (s, e) = range.trim().split_once('-')?;
    let start = s.trim().parse::<u64>().ok()?;
    let end = e.trim().parse::<u64>().ok()?;
    let total = total.trim().parse::<u64>().ok();
    if end < start {
        return None;
    }
    Some((start, end, total))
}

/// URLs that need the yt-dlp extractor instead of a plain HTTP transfer.
pub fn is_ytdlp_url(url_str: &str) -> bool {
    let Ok(u) = url::Url::parse(url_str) else {
        return false;
    };
    let host = u.host_str().unwrap_or("").trim_start_matches("www.").to_ascii_lowercase();
    let path = u.path().to_ascii_lowercase();
    let yt = host == "youtube.com" || host == "m.youtube.com" || host == "music.youtube.com";
    if yt && (path == "/watch" || path.starts_with("/shorts/") || path.starts_with("/live/") || path.starts_with("/embed/")) {
        return true;
    }
    if host == "youtu.be" && path.len() > 1 {
        return true;
    }
    // DASH manifests need segment assembly plus merging; yt-dlp handles them generically.
    path.ends_with(".mpd")
}

pub fn is_hls_url(url_str: &str) -> bool {
    let path = url_str.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    path.ends_with(".m3u8") || path.ends_with(".m3u")
}

#[derive(Debug, Default, PartialEq)]
pub struct HlsPlaylist {
    /// (bandwidth, url) for master playlists
    pub variants: Vec<(u64, url::Url)>,
    pub init_segment: Option<url::Url>,
    pub segments: Vec<url::Url>,
    pub encrypted: bool,
    pub byte_ranges: bool,
    /// Other URIs the playlist makes a player fetch: alternative renditions (#EXT-X-MEDIA, audio
    /// and subtitles, themselves playlists), keys (#EXT-X-KEY, #EXT-X-SESSION-KEY) and I-frame playlists.
    pub media: Vec<url::Url>,
    pub keys: Vec<url::Url>,
}

pub fn parse_hls_playlist(text: &str, base: &url::Url) -> HlsPlaylist {
    let mut pl = HlsPlaylist::default();
    let mut pending_bw: Option<u64> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("#EXT-X-STREAM-INF") {
            let bw = attr_value(line, "BANDWIDTH").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            pending_bw = Some(bw);
        } else if upper.starts_with("#EXT-X-KEY") || upper.starts_with("#EXT-X-SESSION-KEY") {
            let method = attr_value(line, "METHOD").unwrap_or_default().to_ascii_uppercase();
            if method != "NONE" && !method.is_empty() && upper.starts_with("#EXT-X-KEY") {
                pl.encrypted = true;
            }
            if let Some(u) = attr_value(line, "URI").and_then(|uri| base.join(&uri).ok()) {
                pl.keys.push(u);
            }
        } else if upper.starts_with("#EXT-X-MEDIA") || upper.starts_with("#EXT-X-I-FRAME-STREAM-INF") {
            if let Some(u) = attr_value(line, "URI").and_then(|uri| base.join(&uri).ok()) {
                pl.media.push(u);
            }
        } else if upper.starts_with("#EXT-X-MAP") {
            if let Some(uri) = attr_value(line, "URI") {
                pl.init_segment = base.join(&uri).ok();
            }
            if attr_value(line, "BYTERANGE").is_some() {
                pl.byte_ranges = true;
            }
        } else if upper.starts_with("#EXT-X-BYTERANGE") {
            pl.byte_ranges = true;
        } else if line.starts_with('#') {
            continue;
        } else if let Ok(u) = base.join(line) {
            if let Some(bw) = pending_bw.take() {
                pl.variants.push((bw, u));
            } else {
                pl.segments.push(u);
            }
        }
    }
    pl
}

fn attr_value(line: &str, key: &str) -> Option<String> {
    let attrs = line.split_once(':')?.1;
    let mut rest = attrs;
    while !rest.is_empty() {
        let (k, after_k) = rest.split_once('=')?;
        let (val, next) = if let Some(stripped) = after_k.strip_prefix('"') {
            let end = stripped.find('"')?;
            let v = &stripped[..end];
            let after = &stripped[end + 1..];
            (v, after.strip_prefix(',').unwrap_or(after))
        } else {
            match after_k.split_once(',') {
                Some((v, n)) => (v, n),
                None => (after_k, ""),
            }
        };
        if k.trim().eq_ignore_ascii_case(key) {
            return Some(val.trim().to_string());
        }
        rest = next;
    }
    None
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn new_task_id() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1)
        .wrapping_mul(1000)
        + rand::random::<u16>() as u64 % 1000
}

fn update_task<F: FnOnce(&mut DownloadTask)>(tasks: &Arc<Mutex<Vec<DownloadTask>>>, id: u64, f: F) {
    if let Ok(mut list) = tasks.lock() {
        if let Some(t) = list.iter_mut().find(|i| i.id == id) {
            f(t);
        }
    }
}

/// What the server of `target` is told about the page a download started on: the site's name, as
/// browsers tell another site, and nothing when that would leave https. Never the page's own
/// address (it can hold an order number or a sign in token), not even to the page's own server:
/// that one may pass the request on to any other.
pub fn referer_for(page: &str, target: &str) -> Option<String> {
    let (p, t) = (url::Url::parse(page).ok()?, url::Url::parse(target).ok()?);
    if !matches!(p.scheme(), "http" | "https") || (p.scheme() == "https" && t.scheme() != "https") {
        return None;
    }
    Some(format!("{}/", p.origin().ascii_serialization()))
}

/// The cookies of a download were collected for one address (`owner`) and go to that server only. A
/// playlist's segments, a key or a sound track on another server never receive them.
pub fn cookie_for<'a>(cookie: &'a Option<String>, owner: &str, target: &str) -> Option<&'a str> {
    let c = cookie.as_deref().filter(|c| !c.is_empty())?;
    (url::Url::parse(owner).ok()?.origin() == url::Url::parse(target).ok()?.origin()).then_some(c)
}

fn plain_headers(rb: RequestBuilder, ua: &str) -> RequestBuilder {
    rb.header(USER_AGENT, ua).header("Accept", "*/*")
}

/// Headers for `target`, asked for on behalf of `task`.
fn with_headers(rb: RequestBuilder, ua: &str, target: &str, task: &DownloadTask) -> RequestBuilder {
    let mut rb = plain_headers(rb, ua);
    if let Some(r) = task.referer.as_deref().and_then(|p| referer_for(p, target)) {
        rb = rb.header(REFERER, r);
    }
    if let Some(c) = cookie_for(&task.cookie, &task.url, target) {
        rb = rb.header(COOKIE, c);
    }
    rb
}

async fn throttle(limit: &AtomicU64, bytes: usize, share: u64) {
    let max_bps = limit.load(Ordering::Relaxed);
    if max_bps == 0 {
        return;
    }
    let per = (max_bps / share.max(1)).max(4096);
    let ms = (bytes as u64 * 1000) / per;
    if ms > 0 {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return None,
        }
    }
    Some(hex::encode(hasher.finalize()))
}

fn sha256_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Shared state for one running job.
#[derive(Clone)]
struct JobCtx {
    client: Client,
    ua: String,
    running: Arc<AtomicBool>,
    speed_limit: Arc<AtomicU64>,
    tasks: Arc<Mutex<Vec<DownloadTask>>>,
    ffmpeg_status: Arc<Mutex<String>>,
    ytdlp_status: Arc<Mutex<String>>,
}

impl JobCtx {
    fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }
}

/// Redirect policy for every download request: at most 20 hops, and a request that started at a
/// public address may not be redirected to a local one (router, localhost, intranet).
pub fn guarded_redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > 20 {
            return attempt.error("too many redirects");
        }
        let started_public = attempt.previous().first().map(|u| crate::sanitizer::is_public_http_url(u.as_str())).unwrap_or(true);
        if started_public && !crate::sanitizer::is_public_http_url(attempt.url().as_str()) {
            attempt.error("redirect to a local address refused")
        } else {
            attempt.follow()
        }
    })
}

/// DNS for requests a page caused on its own (size probes): a public host name must resolve to
/// public addresses only, so a name pointing at 127.0.0.1 or the LAN cannot reach local services.
pub struct PublicOnlyResolver;

impl reqwest::dns::Resolve for PublicOnlyResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || {
                use std::net::ToSocketAddrs;
                (host.as_str(), 0u16).to_socket_addrs().map(|it| it.collect::<Vec<_>>())
            })
            .await
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> { Box::new(e) })??;
            let public: Vec<std::net::SocketAddr> = found.into_iter().filter(|a| crate::sanitizer::is_public_ip(a.ip())).collect();
            if public.is_empty() {
                return Err("host resolves only to local addresses".into());
            }
            Ok(Box::new(public.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

pub struct NativeDownloadEngine {
    client: Client,
    /// For automatic probes of addresses a page supplied: public-only DNS and redirects.
    probe_client: Client,
    pub tasks: Arc<Mutex<Vec<DownloadTask>>>,
    active_flags: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
    pub speed_limit_bps: Arc<AtomicU64>,
    pub auto_clean_completed: Arc<AtomicBool>,
    pub max_concurrent: Arc<AtomicUsize>,
    pub ffmpeg_install_status: Arc<Mutex<String>>,
    pub ytdlp_install_status: Arc<Mutex<String>>,
    pub user_agent: Arc<Mutex<String>>,
}

impl NativeDownloadEngine {
    pub fn new(initial_speed_limit_bps: u64, initial_auto_clean: bool, initial_max_concurrent: usize) -> Self {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(25))
            .read_timeout(Duration::from_secs(60))
            .redirect(guarded_redirects())
            .referer(false) // on a redirect it would name the address before, tokens and all
            .pool_max_idle_per_host(64)
            .build()
            .unwrap_or_else(|_| Client::new());
        let probe_client = Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(30))
            .redirect(guarded_redirects())
            .referer(false) // on a redirect it would name the address before, tokens and all
            .dns_resolver(Arc::new(PublicOnlyResolver))
            .build()
            .unwrap_or_else(|_| client.clone());

        let stored = Self::load_queue();
        // Without a list it is not known which pieces are still wanted.
        let list_known = stored.is_some();
        let mut loaded = stored.unwrap_or_default();
        // "Auto-clean finished": finished items stay visible for the session and are dropped at the next start.
        if initial_auto_clean {
            loaded.retain(|t| t.status != "COMPLETED");
        }
        let tasks = Arc::new(Mutex::new(loaded));
        if list_known {
            remove_forgotten_parts(&tasks);
        }
        Self {
            client,
            probe_client,
            tasks,
            active_flags: Arc::new(Mutex::new(HashMap::new())),
            speed_limit_bps: Arc::new(AtomicU64::new(initial_speed_limit_bps)),
            auto_clean_completed: Arc::new(AtomicBool::new(initial_auto_clean)),
            max_concurrent: Arc::new(AtomicUsize::new(initial_max_concurrent.clamp(1, 8))),
            ffmpeg_install_status: Arc::new(Mutex::new(String::new())),
            ytdlp_install_status: Arc::new(Mutex::new(String::new())),
            user_agent: Arc::new(Mutex::new(DEFAULT_UA.to_string())),
        }
    }

    pub fn install_ffmpeg_bundle(&self, rt: &tokio::runtime::Handle) {
        let client = self.client.clone();
        let status = self.ffmpeg_install_status.clone();
        rt.spawn(async move {
            let _ = ensure_tool(&client, &status, &FFMPEG).await;
        });
    }

    pub fn install_ytdlp_bundle(&self, rt: &tokio::runtime::Handle) {
        let client = self.client.clone();
        let status = self.ytdlp_install_status.clone();
        rt.spawn(async move {
            let _ = ensure_tool(&client, &status, &YTDLP).await;
        });
    }

    /// The tab's real navigator.userAgent, so CDNs that bind tokens to the UA accept engine requests.
    pub fn set_user_agent(&self, ua: &str) {
        let trimmed = ua.trim();
        if !trimmed.is_empty() && trimmed.is_ascii() && !trimmed.contains(['\r', '\n']) {
            if let Ok(mut guard) = self.user_agent.lock() {
                *guard = trimmed.to_string();
            }
        }
    }

    pub fn current_user_agent(&self) -> String {
        self.user_agent.lock().map(|g| g.clone()).unwrap_or_else(|_| DEFAULT_UA.to_string())
    }

    fn job_ctx(&self, running: Arc<AtomicBool>) -> JobCtx {
        JobCtx {
            client: self.client.clone(),
            ua: self.current_user_agent(),
            running,
            speed_limit: self.speed_limit_bps.clone(),
            tasks: self.tasks.clone(),
            ffmpeg_status: self.ffmpeg_install_status.clone(),
            ytdlp_status: self.ytdlp_install_status.clone(),
        }
    }

    pub fn task_kind(&self, id: u64) -> Option<String> {
        self.tasks.lock().ok()?.iter().find(|t| t.id == id).map(|t| t.kind.clone())
    }

    // ---------------- WebView2 native (browser-owned) downloads ----------------

    pub fn register_native_download(&self, id: u64, url: String, file_name: String, saved_path: String, total_bytes: i64, private: bool) {
        let safe_name = sanitize_download_filename(&file_name);
        let category = detect_download_category(&safe_name);
        let task = DownloadTask {
            id,
            url,
            file_name: safe_name,
            total_bytes,
            downloaded_bytes: 0,
            status: "DOWNLOADING".to_string(),
            speed_bps: 0,
            threads: 1,
            category,
            supports_ranges: false,
            referer: None,
            cookie: None,
            sha256: None,
            saved_path: Some(saved_path),
            error_message: None,
            segment_map: "[Browser Native]".to_string(),
            scheduled_start_epoch: None,
            kind: KIND_NATIVE.to_string(),
            audio_url: None,
            private,
        };
        if let Ok(mut list) = self.tasks.lock() {
            list.insert(0, task);
        }
        self.save_queue();
    }

    pub fn update_native_download_progress(&self, id: u64, received: u64, total: i64, speed_bps: u64) {
        update_task(&self.tasks, id, |t| {
            t.downloaded_bytes = received;
            if total > 0 {
                t.total_bytes = total;
            }
            t.speed_bps = speed_bps;
            if t.status == "PAUSED" || t.status == "FAILED" {
                t.status = "DOWNLOADING".to_string();
                t.error_message = None;
            }
        });
    }

    pub fn set_native_status(&self, id: u64, status: &str, err: Option<String>) {
        update_task(&self.tasks, id, |t| {
            t.status = status.to_string();
            t.speed_bps = 0;
            t.error_message = err;
        });
        self.save_queue();
    }

    pub fn finish_native_download(&self, id: u64, ok: bool, final_path: Option<String>, err_msg: Option<String>) {
        let sha_hex = if ok { final_path.as_deref().and_then(|p| sha256_file(Path::new(p))) } else { None };
        let final_size = final_path.as_ref().and_then(|p| fs::metadata(p).ok().map(|m| m.len()));
        if let Ok(mut list) = self.tasks.lock() {
            if let Some(t) = list.iter_mut().find(|i| i.id == id) {
                t.speed_bps = 0;
                if ok {
                    t.status = "COMPLETED".to_string();
                    t.cookie = None;
                    if let Some(sz) = final_size {
                        t.total_bytes = sz as i64;
                        t.downloaded_bytes = sz;
                    }
                    t.sha256 = sha_hex;
                    if let Some(p) = final_path {
                        t.saved_path = Some(p);
                    }
                } else {
                    t.status = "FAILED".to_string();
                    t.error_message = err_msg.or_else(|| Some("Interrupted".to_string()));
                }
            }
        }
        self.save_queue();
    }

    // ---------------- Queue persistence & housekeeping ----------------

    pub fn export_history_csv(&self) -> Result<PathBuf, String> {
        let list = self.tasks.lock().map_err(|e| e.to_string())?;
        let mut csv = String::from("ID,FileName,Category,Status,TotalBytes,SHA256,SavedPath,URL\n");
        // Quote every field and neutralise spreadsheet formula injection.
        let esc = |s: &str| {
            let guarded = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{}", s) } else { s.to_string() };
            format!("\"{}\"", guarded.replace('"', "\"\""))
        };
        for t in list.iter().filter(|t| !t.private) {
            csv.push_str(&format!(
                "{},{},{},{},{},{},{},{}\n",
                t.id,
                esc(&t.file_name),
                esc(&t.category),
                esc(&t.status),
                t.total_bytes,
                esc(t.sha256.as_deref().unwrap_or("")),
                esc(t.saved_path.as_deref().unwrap_or("")),
                esc(&t.url),
            ));
        }
        let out_path = reserve_unique_path(&BrowserStorage::downloads_root_dir(), "download_history.csv").map_err(|e| e.to_string())?;
        fs::write(&out_path, csv).map_err(|e| e.to_string())?;
        Ok(out_path)
    }

    /// Removes finished entries (completed, failed) from the list. Finished files are never touched;
    /// the pieces of failed downloads go, since nothing can continue them any more.
    pub fn clear_finished(&self) -> usize {
        let removed = if let Ok(mut list) = self.tasks.lock() {
            let before = list.len();
            list.retain(|t| t.status != "COMPLETED" && t.status != "FAILED");
            before.saturating_sub(list.len())
        } else {
            0
        };
        if removed > 0 {
            self.save_queue();
            remove_forgotten_parts(&self.tasks);
        }
        removed
    }

    pub fn pump_scheduler(&self, rt: &tokio::runtime::Handle) {
        let now = now_secs();
        let max_conc = self.max_concurrent.load(Ordering::Relaxed).max(1);

        let to_start: Vec<DownloadTask> = if let Ok(mut list) = self.tasks.lock() {
            let active_count = list
                .iter()
                .filter(|t| (t.status == "DOWNLOADING" || t.status == "MUXING") && t.kind != KIND_NATIVE)
                .count();
            if active_count >= max_conc {
                Vec::new()
            } else {
                let slots = max_conc - active_count;
                let mut picked = Vec::new();
                for t in list.iter_mut().rev() {
                    if picked.len() >= slots {
                        break;
                    }
                    if t.status == "QUEUED" {
                        let due = t.scheduled_start_epoch.map(|ep| now >= ep).unwrap_or(true);
                        if due {
                            t.status = "DOWNLOADING".to_string();
                            t.scheduled_start_epoch = None;
                            if t.segment_map == "[Scheduled]" {
                                t.segment_map.clear();
                            }
                            picked.push(t.clone());
                        }
                    }
                }
                picked
            }
        } else {
            Vec::new()
        };

        if !to_start.is_empty() {
            self.save_queue();
            for task in to_start {
                self.spawn_worker(rt, task);
            }
        }
    }

    /// Can Shunno's engine fetch this browser download itself? True only if a ranged GET with the
    /// page's cookies returns 206 for the same file (same total size when the browser knows it) and
    /// not an HTML page. Anything else (POST forms, one-time links, sign-in walls) stays with WebView2.
    pub async fn probe_takeover(&self, url: &str, referer: Option<String>, cookie: Option<String>, expected_total: Option<u64>) -> Option<u64> {
        let ua = self.current_user_agent();
        // One retry: a pooled connection the server already closed fails the first send.
        let mut resp = None;
        for _ in 0..2 {
            let mut rb = plain_headers(self.client.get(url), &ua).header(RANGE, "bytes=0-0");
            if let Some(r) = referer.as_deref().and_then(|p| referer_for(p, url)) {
                rb = rb.header(REFERER, r);
            }
            if let Some(c) = cookie.as_deref() {
                rb = rb.header(COOKIE, c); // collected for this very address
            }
            if let Ok(r) = rb.timeout(Duration::from_secs(12)).send().await {
                resp = Some(r);
                break;
            }
        }
        let resp = resp?;
        if resp.status() != StatusCode::PARTIAL_CONTENT {
            return None;
        }
        if resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|t| t.to_ascii_lowercase().starts_with("text/html"))
            .unwrap_or(false)
        {
            return None;
        }
        let total = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range)
            .and_then(|(start, _, total)| if start == 0 { total } else { None })?;
        match expected_total {
            Some(e) if e != total => None,
            _ if total == 0 => None,
            _ => Some(total),
        }
    }

    /// Size and name of a file the user points at or grabbed from a page. Asked without cookies and
    /// without naming the page: pointing at a link must not tell its server who the user is.
    pub async fn probe_stream_metadata(&self, url: String) -> StreamProbeResult {
        let ua = self.current_user_agent();
        let mut size_bytes: Option<u64> = None;
        let mut resolved_name: Option<String> = None;

        // A public address supplied by a page is probed with public-only DNS; a page may still probe
        // its own local host (e.g. a router's page probing its own files) through the normal client.
        let c = if crate::sanitizer::is_public_http_url(&url) { &self.probe_client } else { &self.client };
        let head = plain_headers(c.head(&url), &ua);
        if let Ok(resp) = head.timeout(Duration::from_secs(20)).send().await {
            if resp.status().is_success() {
                size_bytes = resp
                    .headers()
                    .get(CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|&n| n > 0);
                if let Some(cd) = resp.headers().get("content-disposition").and_then(|v| v.to_str().ok()) {
                    resolved_name = parse_content_disposition_filename(cd);
                }
            }
        }

        if size_bytes.is_none() {
            let rb = plain_headers(c.get(&url), &ua).header(RANGE, "bytes=0-0");
            if let Ok(resp) = rb.timeout(Duration::from_secs(20)).send().await {
                if resp.status() == StatusCode::PARTIAL_CONTENT {
                    size_bytes = resp
                        .headers()
                        .get(CONTENT_RANGE)
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_content_range)
                        .and_then(|(_, _, total)| total)
                        .filter(|&n| n > 0);
                }
                if resolved_name.is_none() {
                    if let Some(cd) = resp.headers().get("content-disposition").and_then(|v| v.to_str().ok()) {
                        resolved_name = parse_content_disposition_filename(cd);
                    }
                }
            }
        }

        let size_label = match size_bytes {
            Some(b) => format_human_size(b),
            None => "Stream".to_string(),
        };

        StreamProbeResult { url, size_bytes, size_label, resolved_name }
    }

    pub fn parts_dir() -> PathBuf {
        let dir = BrowserStorage::app_data_dir().join("parts");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    fn queue_file_path() -> PathBuf {
        BrowserStorage::app_data_dir().join("downloads_queue.json")
    }

    /// A yt-dlp job writes the tab's session cookies to `parts/<id>_ytdlp/cookies.txt` and removes the
    /// file when it ends. A crash or forced shutdown can leave it behind, so every start removes any left.
    pub fn purge_stale_cookie_files() -> usize {
        purge_cookie_files_in(&Self::parts_dir())
    }

    /// None: there is no list yet, or the file is damaged (it is then moved aside, not silently
    /// replaced by an empty list on the next save).
    fn load_queue() -> Option<Vec<DownloadTask>> {
        Self::purge_stale_cookie_files();
        let mut items = crate::state::load_json::<Vec<DownloadTask>>(&Self::queue_file_path())?;
        for it in &mut items {
            if it.status == "DOWNLOADING" || it.status == "MUXING" {
                // Browser-native transfers cannot survive a restart; engine jobs resume from .offset files.
                it.status = "PAUSED".to_string();
                it.speed_bps = 0;
            }
            if it.kind.is_empty() && is_hls_url(&it.url) {
                it.kind = KIND_HLS.to_string();
            }
        }
        Some(items)
    }

    pub fn save_queue(&self) {
        save_queue_of(&self.tasks);
    }

    pub fn pause(&self, id: u64) {
        if let Ok(mut map) = self.active_flags.lock() {
            if let Some(flag) = map.remove(&id) {
                flag.store(false, Ordering::SeqCst);
            }
        }
        update_task(&self.tasks, id, |t| {
            if t.status == "DOWNLOADING" || t.status == "MUXING" || t.status == "QUEUED" {
                t.status = "PAUSED".to_string();
                t.speed_bps = 0;
            }
        });
        self.save_queue();
    }

    pub fn delete(&self, id: u64) {
        self.pause(id);
        let part_prefix = format!("{}_", id);
        if let Ok(entries) = fs::read_dir(Self::parts_dir()) {
            for e in entries.flatten() {
                if let Some(name) = e.file_name().to_str() {
                    if name.starts_with(&part_prefix) {
                        // yt-dlp works in a folder (`<id>_ytdlp`), the other engines in files.
                        let p = e.path();
                        let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
                    }
                }
            }
        }
        if let Ok(mut list) = self.tasks.lock() {
            list.retain(|i| i.id != id);
        }
        self.save_queue();
    }

    pub fn resume_or_restart(&self, rt: &tokio::runtime::Handle, id: u64, new_url: Option<String>) {
        let task_opt = if let Ok(mut list) = self.tasks.lock() {
            if let Some(t) = list.iter_mut().find(|i| i.id == id) {
                // Never restart a finished item: the native branch below deletes saved_path.
                if t.status == "DOWNLOADING" || t.status == "MUXING" || t.status == "COMPLETED" {
                    None
                } else {
                    if let Some(u) = new_url.filter(|u| {
                        let (_, bare) = split_route_prefix(u.trim());
                        bare.starts_with("http://") || bare.starts_with("https://")
                    }) {
                        let u = u.trim().to_string();
                        if u != t.url {
                            use_new_link(t, &u);
                            // A new mirror invalidates partial data: segment boundaries depend on its size.
                            remove_parts(&Self::parts_dir(), t.id);
                        }
                    }
                    if t.kind == KIND_NATIVE {
                        // The WebView2 operation is gone (cancelled or app restarted): re-fetch with the engine.
                        t.kind = KIND_HTTP.to_string();
                        t.segment_map.clear();
                        // WebView2 writes under another name until the end: a file with content that
                        // has this name now belongs to someone else.
                        if let Some(p) = t.saved_path.take() {
                            if fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() == 0) {
                                let _ = fs::remove_file(p);
                            }
                        }
                    }
                    if t.kind == KIND_HTTP && is_hls_url(&t.url) {
                        t.kind = KIND_HLS.to_string();
                    }
                    t.status = "DOWNLOADING".to_string();
                    t.error_message = None;
                    Some(t.clone())
                }
            } else {
                None
            }
        } else {
            None
        };

        if let Some(task) = task_opt {
            self.save_queue();
            self.spawn_worker(rt, task);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enqueue(
        &self,
        rt: &tokio::runtime::Handle,
        url: String,
        threads: usize,
        referer: Option<String>,
        cookie: Option<String>,
        dup_mode: &str, // "CHECK", "RENAME", "OVERWRITE"
        delay_secs: Option<u64>,
        private: bool,
    ) -> EnqueueOutcome {
        self.enqueue_named(rt, url, threads, referer, cookie, dup_mode, delay_secs, None, private)
    }

    /// As `enqueue`, but plain HTTP downloads are saved under `name_hint` (the name the page or
    /// server chose, e.g. from a browser download) instead of one derived from the URL.
    #[allow(clippy::too_many_arguments)]
    pub fn enqueue_named(
        &self,
        rt: &tokio::runtime::Handle,
        url: String,
        threads: usize,
        referer: Option<String>,
        cookie: Option<String>,
        dup_mode: &str,
        delay_secs: Option<u64>,
        name_hint: Option<String>,
        private: bool,
    ) -> EnqueueOutcome {
        let raw = url.trim();
        let (forced_kind, trimmed_u) = split_route_prefix(raw);
        let trimmed_u = trimmed_u.trim();
        let normalized_url = if trimmed_u.starts_with("http://") || trimmed_u.starts_with("https://") {
            trimmed_u.to_string()
        } else {
            format!("https://{}", trimmed_u)
        };

        let kind = if let Some(k) = forced_kind {
            k
        } else if is_ytdlp_url(&normalized_url) {
            KIND_YTDLP
        } else if is_hls_url(&normalized_url) {
            KIND_HLS
        } else {
            KIND_HTTP
        };

        let mut raw_name = if kind == KIND_YTDLP {
            "Video (resolving title).mp4".to_string()
        } else if kind == KIND_YTDLP_AUDIO {
            "Audio (resolving title).m4a".to_string()
        } else if kind == KIND_YTDLP_FLAC {
            "Audio (resolving title).flac".to_string()
        } else if let Some(n) = name_hint.as_deref().map(sanitize_download_filename).filter(|n| kind == KIND_HTTP && !n.is_empty()) {
            n
        } else {
            normalized_url
                .split(['?', '#'])
                .next()
                .and_then(|p| p.rsplit('/').next())
                .map(percent_decode)
                .filter(|s| !s.is_empty() && s.contains('.'))
                .map(|s| sanitize_download_filename(&s))
                .unwrap_or_else(|| format!("shunno_download_{}.bin", now_secs() % 100_000))
        };
        if kind == KIND_HLS {
            let stem = raw_name.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(raw_name.clone());
            raw_name = format!("{}.mp4", stem);
        }

        let category = detect_download_category(&raw_name);

        if dup_mode == "CHECK" {
            if let Ok(list) = self.tasks.lock() {
                if let Some(existing) = list.iter().find(|t| {
                    // Video and audio of the same page are different downloads.
                    // Only the same link counts as a duplicate. Another file that happens to share
                    // the name is simply saved as "name (1).ext" when it finishes, as browsers do.
                    let same = t.url == normalized_url && t.kind == kind;
                    same && (t.status == "DOWNLOADING"
                        || t.status == "QUEUED"
                        || t.status == "MUXING"
                        || t.status == "PAUSED"
                        || (t.status == "COMPLETED"
                            && t.saved_path.as_ref().map(|p| Path::new(p).exists()).unwrap_or(false)))
                }) {
                    return EnqueueOutcome::DuplicateDetected(existing.clone());
                }
            }
        } else if dup_mode == "OVERWRITE" {
            // Only the file an earlier download of this link made, and only as it was made: the folder
            // is the user's, and another file there can have the same name.
            let stale: Vec<(u64, Option<PathBuf>)> = self
                .tasks
                .lock()
                .map(|l| l.iter().filter(|t| t.url == normalized_url && t.kind == kind).map(|t| (t.id, own_finished_file(t))).collect())
                .unwrap_or_default();
            for (id, file) in stale {
                self.delete(id);
                if let Some(p) = file {
                    let _ = fs::remove_file(p);
                }
            }
        }
        // "RENAME" (Keep Both) needs no work here: the finished file takes "name (1).ext" if the name is taken.

        let sched_epoch = delay_secs.filter(|&d| d > 0).map(|d| now_secs() + d);
        let id = new_task_id();

        let max_conc = self.max_concurrent.load(Ordering::Relaxed).max(1);
        let active_now = self
            .tasks
            .lock()
            .map(|l| {
                l.iter()
                    .filter(|t| (t.status == "DOWNLOADING" || t.status == "MUXING") && t.kind != KIND_NATIVE)
                    .count()
            })
            .unwrap_or(0);

        let should_queue = sched_epoch.is_some() || active_now >= max_conc;

        let task = DownloadTask {
            id,
            url: normalized_url,
            file_name: raw_name,
            total_bytes: -1,
            downloaded_bytes: 0,
            status: if should_queue { "QUEUED".to_string() } else { "DOWNLOADING".to_string() },
            speed_bps: 0,
            threads: threads.clamp(1, 32),
            category,
            supports_ranges: kind == KIND_HTTP,
            referer,
            cookie,
            sha256: None,
            saved_path: None,
            error_message: None,
            segment_map: if sched_epoch.is_some() { "[Scheduled]".to_string() } else { String::new() },
            scheduled_start_epoch: sched_epoch,
            kind: kind.to_string(),
            audio_url: None,
            private,
        };

        if let Ok(mut list) = self.tasks.lock() {
            list.insert(0, task.clone());
        }
        self.save_queue();
        if !should_queue {
            self.spawn_worker(rt, task);
        }
        EnqueueOutcome::Started
    }

    pub fn enqueue_dash_mux(
        &self,
        rt: &tokio::runtime::Handle,
        video_url: String,
        audio_url: String,
        output_title: String,
        referer: Option<String>,
        cookie: Option<String>,
        private: bool,
    ) {
        let clean_title = sanitize_download_filename(&output_title.replace(' ', "_"));
        let base_name = if clean_title.is_empty() || clean_title == "download.bin" {
            format!("shunno_muxed_{}", now_secs() % 100_000)
        } else {
            clean_title.trim_end_matches(".mp4").to_string()
        };

        let task = DownloadTask {
            id: new_task_id(),
            url: video_url,
            file_name: format!("{}.mp4", base_name),
            total_bytes: -1,
            downloaded_bytes: 0,
            status: "DOWNLOADING".to_string(),
            speed_bps: 0,
            threads: 16,
            category: "Videos".to_string(),
            supports_ranges: true,
            referer,
            cookie,
            sha256: None,
            saved_path: None,
            error_message: None,
            segment_map: "[DASH Video+Audio]".to_string(),
            scheduled_start_epoch: None,
            kind: KIND_DASH.to_string(),
            audio_url: Some(audio_url),
            private,
        };

        if let Ok(mut list) = self.tasks.lock() {
            list.insert(0, task.clone());
        }
        self.save_queue();
        self.spawn_worker(rt, task);
    }

    fn spawn_worker(&self, rt: &tokio::runtime::Handle, task: DownloadTask) {
        // Stop any previous worker for this id; remember whether one existed so we let it release the files.
        let superseded = if let Ok(mut map) = self.active_flags.lock() {
            map.remove(&task.id).map(|f| f.store(false, Ordering::SeqCst)).is_some()
        } else {
            false
        };

        let running = Arc::new(AtomicBool::new(true));
        if let Ok(mut map) = self.active_flags.lock() {
            map.insert(task.id, running.clone());
        }
        update_task(&self.tasks, task.id, |t| {
            t.status = "DOWNLOADING".to_string();
            t.error_message = None;
        });

        let ctx = self.job_ctx(running.clone());
        let flags_ref = self.active_flags.clone();
        let mut task = task;
        if task.kind.is_empty() && is_hls_url(&task.url) {
            task.kind = KIND_HLS.to_string();
        }

        rt.spawn(async move {
            if superseded {
                tokio::time::sleep(Duration::from_millis(600)).await;
            }
            let res = match task.kind.as_str() {
                KIND_YTDLP | KIND_YTDLP_AUDIO | KIND_YTDLP_FLAC => run_ytdlp(&ctx, &task).await,
                KIND_DASH => run_dash(&ctx, &task).await,
                KIND_HLS => run_hls(&ctx, &task).await,
                _ => run_http(&ctx, &task).await,
            };

            // Only touch shared state if this worker was not replaced by a newer one.
            let still_owner = flags_ref
                .lock()
                .map(|m| m.get(&task.id).map(|f| Arc::ptr_eq(f, &running)).unwrap_or(true))
                .unwrap_or(true);

            if still_owner {
                if let Err(err) = res {
                    let paused = !running.load(Ordering::SeqCst) || err == "Paused";
                    update_task(&ctx.tasks, task.id, |t| {
                        t.speed_bps = 0;
                        if paused {
                            if t.status != "COMPLETED" {
                                t.status = "PAUSED".to_string();
                            }
                        } else {
                            t.status = "FAILED".to_string();
                            t.error_message = Some(err);
                        }
                    });
                }
                if let Ok(mut map) = flags_ref.lock() {
                    if map.get(&task.id).map(|f| Arc::ptr_eq(f, &running)).unwrap_or(false) {
                        map.remove(&task.id);
                    }
                }
            }
            save_queue_of(&ctx.tasks);
        });
    }
}

/// The queue file's text: every download but those of private tabs.
pub fn queue_json(tasks: &[DownloadTask]) -> String {
    serde_json::to_string_pretty(&tasks.iter().filter(|t| !t.private).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into())
}

fn save_queue_of(tasks: &Mutex<Vec<DownloadTask>>) {
    // One writer at a time, so that an older list cannot finish after a newer one.
    static ORDER: Mutex<()> = Mutex::new(());
    let _order = ORDER.lock().unwrap_or_else(|e| e.into_inner());
    let json = tasks.lock().ok().map(|l| queue_json(&l));
    if let Some(json) = json {
        write_atomic(&NativeDownloadEngine::queue_file_path(), json.as_bytes());
    }
}

/// Names in the parts folder that belong to no download in the list (`known`). Only names Shunno
/// makes itself count: a download's number (13 digits of time and 3 more), `_`, and the piece.
/// Numbers from `before` on are left alone: downloads that started since `known` was read.
pub fn forgotten_parts<'a>(names: impl Iterator<Item = &'a str>, known: &[u64], before: u64) -> Vec<&'a str> {
    names
        .filter(|n| {
            n.split_once('_').is_some_and(|(id, rest)| {
                id.len() == 16 && !rest.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && id.parse::<u64>().is_ok_and(|id| id < before && !known.contains(&id))
            })
        })
        .collect()
}

/// Deletes the pieces of downloads that are in no list any more. On a thread of its own: there can
/// be many gigabytes.
fn remove_forgotten_parts(tasks: &Mutex<Vec<DownloadTask>>) {
    let before = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64 * 1000).unwrap_or(0);
    let Ok(known) = tasks.lock().map(|l| l.iter().map(|t| t.id).collect::<Vec<_>>()) else { return };
    std::thread::spawn(move || remove_parts_except(&known, before));
}

fn remove_parts_except(known: &[u64], before: u64) {
    let Ok(dir) = fs::read_dir(NativeDownloadEngine::parts_dir()) else { return };
    let names: Vec<String> = dir.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    for n in forgotten_parts(names.iter().map(String::as_str), known, before) {
        let p = NativeDownloadEngine::parts_dir().join(n);
        // yt-dlp works in a folder (`<id>_ytdlp`), the other engines in files.
        let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) {
    // Worker threads and the UI thread save the queue concurrently: each write uses its own temp file.
    if crate::state::write_atomic(path, bytes).is_err() {
        // Rename can fail while another process holds the file open; a direct write beats losing the update.
        let _ = fs::write(path, bytes);
    }
}

#[cfg(windows)]
fn write_positioned(file: &File, mut buf: &[u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = file.seek_write(buf, offset)?;
        if n == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::WriteZero, "zero write"));
        }
        buf = &buf[n..];
        offset += n as u64;
    }
    Ok(())
}

#[cfg(not(windows))]
fn write_positioned(file: &File, buf: &[u8], offset: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.write_all_at(buf, offset)
}

// =====================================================================
// HTTP engine: probe, segmented multi-connection transfer, resumable.
// =====================================================================

struct ProbeInfo {
    total: u64,
    supports_range: bool,
    /// A live 200 response when the server ignored `Range`; reused to avoid a second request.
    full_response: Option<Response>,
    /// Identifies this version of the file: a strong ETag, else Last-Modified. Sent as If-Range so
    /// a file changed on the server is never stitched onto parts of the old one.
    validator: Option<String>,
}

/// A strong ETag or a Last-Modified date from response headers (weak ETags cannot be used with If-Range).
fn resume_validator(h: &reqwest::header::HeaderMap) -> Option<String> {
    let get = |n: &str| h.get(n).and_then(|v| v.to_str().ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && !s.contains(['\r', '\n']));
    get("etag").filter(|e| !e.starts_with("W/")).or_else(|| get("last-modified"))
}

async fn probe_target(ctx: &JobCtx, task: &DownloadTask, url: &str, rename_from_headers: bool) -> ProbeInfo {
    let rb = with_headers(ctx.client.get(url), &ctx.ua, url, task).header(RANGE, "bytes=0-0");
    let mut info = ProbeInfo { total: 0, supports_range: false, full_response: None, validator: None };
    let Ok(resp) = rb.send().await else {
        return info;
    };
    let status = resp.status();
    if !(status.is_success()) {
        return info;
    }

    if rename_from_headers {
        let cd_name = resp
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_disposition_filename);
        let ct_ext = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .and_then(infer_extension_from_mime);
        update_task(&ctx.tasks, task.id, |t| {
            if let Some(n) = cd_name {
                t.file_name = n;
                t.category = detect_download_category(&t.file_name);
            } else if t.file_name.ends_with(".bin") {
                if let Some(ext) = ct_ext {
                    t.file_name = format!("{}.{}", &t.file_name[..t.file_name.len() - 4], ext);
                    t.category = detect_download_category(&t.file_name);
                }
            }
        });
    }

    info.validator = resume_validator(resp.headers());
    if status == StatusCode::PARTIAL_CONTENT {
        if let Some((0, _, Some(total))) = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(parse_content_range)
        {
            if total > 0 {
                info.total = total;
                info.supports_range = true;
            }
        }
    } else {
        info.total = resp
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        info.full_response = Some(resp);
    }
    info
}

fn offset_path(key: &str, idx: usize) -> PathBuf {
    NativeDownloadEngine::parts_dir().join(format!("{}_t{}.offset", key, idx))
}

fn single_offset_path(key: &str) -> PathBuf {
    NativeDownloadEngine::parts_dir().join(format!("{}_s.offset", key))
}

fn validator_path(key: &str) -> PathBuf {
    // Not ".offset": a fallback to one connection clears offsets but the file identity still holds.
    NativeDownloadEngine::parts_dir().join(format!("{}_v.ident", key))
}

/// Data first, then the offset that claims it: after a power cut the saved offset is never ahead
/// of what is really on disk (a resumed file has no zero-filled gap).
fn save_offset(file: &File, path: &Path, offset: u64) {
    let _ = file.sync_data();
    let _ = fs::write(path, offset.to_string());
}

/// Saved parts may be resumed only if the server still has the same file: same size and same
/// validator. Otherwise they are discarded. Returns the validator to send as If-Range.
fn check_resume_identity(key: &str, part_path: &Path, total: u64, validator: Option<&str>) -> Option<String> {
    let identity = format!("{}\n{}", total, validator.unwrap_or(""));
    let saved = fs::read_to_string(validator_path(key)).ok();
    if saved.as_deref() != Some(identity.as_str()) {
        // A different file (or parts from a version without this record): start over.
        if saved.is_some() || validator.is_some() {
            clear_offsets(key);
            let _ = fs::remove_file(part_path);
        }
        let _ = fs::create_dir_all(NativeDownloadEngine::parts_dir());
        let _ = fs::write(validator_path(key), &identity);
    }
    validator.map(|v| v.to_string())
}

fn clear_offsets(key: &str) {
    let prefix = format!("{}_", key);
    if let Ok(entries) = fs::read_dir(NativeDownloadEngine::parts_dir()) {
        for e in entries.flatten() {
            if let Some(name) = e.file_name().to_str() {
                if name.starts_with(&prefix) && name.ends_with(".offset") {
                    let _ = fs::remove_file(e.path());
                }
            }
        }
    }
}

/// Downloads `url` into `part_path`. `key` namespaces the resume sidecar files.
async fn download_http(
    ctx: &JobCtx,
    task: &DownloadTask,
    url: &str,
    part_path: &Path,
    key: &str,
    rename_from_headers: bool,
) -> Result<(), String> {
    let probe = probe_target(ctx, task, url, rename_from_headers).await;
    let total = probe.total;
    let if_range = if probe.supports_range { check_resume_identity(key, part_path, total, probe.validator.as_deref()) } else { None };
    let threads = if probe.supports_range && total > 512 * 1024 { task.threads.clamp(1, 32) } else { 1 };

    update_task(&ctx.tasks, task.id, |t| {
        t.total_bytes = if total > 0 { total as i64 } else { -1 };
        t.supports_ranges = threads > 1;
        t.threads = threads;
    });

    if threads > 1 {
        let mut result = download_segmented(ctx, task, url, part_path, key, total, threads, if_range.clone()).await;
        if matches!(&result, Err(e) if e != "Paused") && ctx.is_running() {
            // One more pass: offsets are persisted, so only the missing ranges are fetched again.
            tokio::time::sleep(Duration::from_secs(3)).await;
            if ctx.is_running() {
                result = download_segmented(ctx, task, url, part_path, key, total, threads, if_range.clone()).await;
            }
        }
        match result {
            Ok(()) => return Ok(()),
            Err(e) if e == "Paused" || !ctx.is_running() => return Err("Paused".to_string()),
            // What is here stays, to go on from later.
            Err(e) if !range_refused(&e, ctx.tasks.lock().ok().and_then(|l| l.iter().find(|t| t.id == task.id).map(|t| t.downloaded_bytes)).unwrap_or(0)) => return Err(format!("{e} (resumable)")),
            Err(e) => {
                // The server refused parallel ranges: restart cleanly on one connection.
                clear_offsets(key);
                update_task(&ctx.tasks, task.id, |t| {
                    t.threads = 1;
                    t.supports_ranges = false;
                    t.segment_map = format!("[1T Fallback: {}]", e);
                });
                let _ = fs::remove_file(part_path);
                return download_single(ctx, task, url, part_path, key, total, false, None, None).await;
            }
        }
    }
    download_single(ctx, task, url, part_path, key, total, probe.supports_range, probe.full_response, if_range).await
}

#[allow(clippy::too_many_arguments)]
async fn download_segmented(
    ctx: &JobCtx,
    task: &DownloadTask,
    url: &str,
    part_path: &Path,
    key: &str,
    total: u64,
    threads: usize,
    if_range: Option<String>,
) -> Result<(), String> {
    // Saved offsets are only valid if the preallocated part file still has the expected size.
    let part_ok = fs::metadata(part_path).map(|m| m.len() == total).unwrap_or(false);
    if !part_ok {
        clear_offsets(key);
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .read(true)
        .truncate(false)
        .open(part_path)
        .map_err(|e| e.to_string())?;
    if !part_ok {
        file.set_len(total).map_err(|e| e.to_string())?;
    }
    let shared_file = Arc::new(file);
    let chunk = total / (threads as u64);
    let progress: Arc<Vec<AtomicU64>> = Arc::new((0..threads).map(|_| AtomicU64::new(0)).collect());
    let mut seg_totals = vec![0u64; threads];
    let mut bounds = Vec::with_capacity(threads);

    for (i, seg_total) in seg_totals.iter_mut().enumerate() {
        let start = (i as u64) * chunk;
        let end = if i == threads - 1 { total - 1 } else { start + chunk - 1 };
        let seg_len = end - start + 1;
        *seg_total = seg_len;
        bounds.push((start, end));
        if let Ok(txt) = fs::read_to_string(offset_path(key, i)) {
            if let Ok(saved) = txt.trim().parse::<u64>() {
                progress[i].store(saved.saturating_sub(start).min(seg_len), Ordering::SeqCst);
            }
        }
    }

    let done_flag = Arc::new(AtomicBool::new(false));
    let mon = {
        let progress = progress.clone();
        let tasks = ctx.tasks.clone();
        let done_flag = done_flag.clone();
        let task_id = task.id;
        tokio::spawn(async move {
            let mut last: u64 = progress.iter().map(|a| a.load(Ordering::Relaxed)).sum();
            let mut last_t = Instant::now();
            while !done_flag.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let cur: u64 = progress.iter().map(|a| a.load(Ordering::Relaxed)).sum();
                let ms = last_t.elapsed().as_millis().max(1) as u64;
                let speed = cur.saturating_sub(last) * 1000 / ms;
                last = cur;
                last_t = Instant::now();
                let mut bar = String::with_capacity(seg_totals.len() + 2);
                bar.push('[');
                for (idx, tot) in seg_totals.iter().enumerate() {
                    let r = if *tot > 0 { progress[idx].load(Ordering::Relaxed) as f64 / *tot as f64 } else { 1.0 };
                    bar.push(if r >= 0.999 { '█' } else if r >= 0.5 { '▓' } else if r > 0.05 { '▒' } else { '░' });
                }
                bar.push(']');
                update_task(&tasks, task_id, |t| {
                    t.downloaded_bytes = cur;
                    t.speed_bps = speed;
                    t.segment_map = bar;
                });
            }
        })
    };

    let mut workers = Vec::with_capacity(threads);
    for (i, &(start, end)) in bounds.iter().enumerate() {
        let mut offset = start + progress[i].load(Ordering::SeqCst);
        let ctx = ctx.clone();
        let url = url.to_string();
        let task = task.clone();
        let f = shared_file.clone();
        let prog = progress.clone();
        let off_path = offset_path(key, i);
        let if_range = if_range.clone();

        workers.push(tokio::spawn(async move {
            let mut last_err = String::new();
            for attempt in 0..4u32 {
                if offset > end {
                    save_offset(&f, &off_path, offset);
                    return Ok::<(), String>(());
                }
                if !ctx.is_running() {
                    save_offset(&f, &off_path, offset);
                    return Err("Paused".to_string());
                }
                if attempt > 0 {
                    tokio::time::sleep(Duration::from_secs(1u64 << attempt)).await;
                }

                let mut rb = with_headers(ctx.client.get(&url), &ctx.ua, &url, &task)
                    .header(RANGE, format!("bytes={}-{}", offset, end));
                if let Some(v) = &if_range {
                    // Changed on the server: it answers 200 with the new file instead of a range.
                    rb = rb.header("If-Range", v.as_str());
                }
                let resp = match rb.send().await {
                    Ok(r) => r,
                    Err(e) => {
                        last_err = e.to_string();
                        continue;
                    }
                };
                let st = resp.status();
                if st != StatusCode::PARTIAL_CONTENT {
                    // 200 here means the server sent the WHOLE file: writing it at `offset` would corrupt the output.
                    let msg = format!("HTTP {} on ranged request", st.as_u16());
                    if st.is_server_error() || st == StatusCode::TOO_MANY_REQUESTS || st == StatusCode::REQUEST_TIMEOUT {
                        last_err = msg;
                        continue;
                    }
                    save_offset(&f, &off_path, offset);
                    return Err(msg);
                }
                let range_ok = resp
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_range)
                    .map(|(s, _, _)| s == offset)
                    .unwrap_or(false);
                if !range_ok {
                    save_offset(&f, &off_path, offset);
                    return Err("Server returned a mismatched Content-Range".to_string());
                }

                let mut stream = resp.bytes_stream();
                let mut since_save = 0usize;
                let mut stream_err: Option<String> = None;
                while let Some(chunk_res) = stream.next().await {
                    if !ctx.is_running() {
                        save_offset(&f, &off_path, offset);
                        return Err("Paused".to_string());
                    }
                    match chunk_res {
                        Ok(bytes) => {
                            // Never write past this segment's end even if the server over-delivers.
                            let room = (end + 1).saturating_sub(offset) as usize;
                            let slice = &bytes[..bytes.len().min(room)];
                            write_positioned(&f, slice, offset).map_err(|e| e.to_string())?;
                            offset += slice.len() as u64;
                            prog[i].fetch_add(slice.len() as u64, Ordering::Relaxed);
                            since_save += slice.len();
                            if since_save >= 4 * 1024 * 1024 {
                                save_offset(&f, &off_path, offset);
                                since_save = 0;
                            }
                            throttle(&ctx.speed_limit, slice.len(), threads as u64).await;
                            if offset > end {
                                break;
                            }
                        }
                        Err(e) => {
                            stream_err = Some(e.to_string());
                            break;
                        }
                    }
                }
                save_offset(&f, &off_path, offset);
                if let Some(err_msg) = stream_err {
                    last_err = err_msg;
                    continue;
                }
                if offset <= end {
                    last_err = "Connection closed before segment completed".to_string();
                    continue;
                }
                return Ok(());
            }
            Err(last_err)
        }));
    }

    let mut first_err: Option<String> = None;
    for w in workers {
        match w.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if first_err.is_none() || e == "Paused" {
                    first_err = Some(e);
                }
            }
            Err(e) => {
                first_err.get_or_insert(e.to_string());
            }
        }
    }
    done_flag.store(true, Ordering::Relaxed);
    let _ = mon.await;
    let _ = shared_file.sync_all();

    match first_err {
        None => {
            // Only a fully successful transfer discards resume data.
            clear_offsets(key);
            let _ = fs::remove_file(validator_path(key));
            update_task(&ctx.tasks, task.id, |t| {
                t.downloaded_bytes = total;
                t.speed_bps = 0;
            });
            Ok(())
        }
        Some(e) => Err(e),
    }
}

#[allow(clippy::too_many_arguments)]
async fn download_single(
    ctx: &JobCtx,
    task: &DownloadTask,
    url: &str,
    part_path: &Path,
    key: &str,
    total: u64,
    supports_range: bool,
    reuse: Option<Response>,
    if_range: Option<String>,
) -> Result<(), String> {
    let side = single_offset_path(key);
    let mut resume_from: u64 = 0;
    if supports_range && total > 0 {
        let saved = fs::read_to_string(&side).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0);
        let on_disk = fs::metadata(part_path).map(|m| m.len()).unwrap_or(0);
        resume_from = saved.min(on_disk);
        if resume_from >= total {
            let _ = fs::remove_file(&side);
            return Ok(());
        }
    }

    let (resp, mut written) = if resume_from > 0 {
        let mut rb = with_headers(ctx.client.get(url), &ctx.ua, url, task)
            .header(RANGE, format!("bytes={}-", resume_from));
        if let Some(v) = &if_range {
            rb = rb.header("If-Range", v.as_str());
        }
        let r = rb.send().await.map_err(|e| e.to_string())?;
        let ok = r.status() == StatusCode::PARTIAL_CONTENT
            && r.headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_content_range)
                .map(|(s, _, _)| s == resume_from)
                .unwrap_or(false);
        if ok {
            (r, resume_from)
        } else if r.status().is_success() {
            (r, 0) // server restarted from zero
        } else {
            return Err(format!("HTTP {}", r.status()));
        }
    } else if let Some(r) = reuse {
        (r, 0)
    } else {
        let r = with_headers(ctx.client.get(url), &ctx.ua, url, task)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("HTTP {}", r.status()));
        }
        (r, 0)
    };

    let mut out = if written > 0 {
        let mut f = OpenOptions::new().write(true).open(part_path).map_err(|e| e.to_string())?;
        f.set_len(written).map_err(|e| e.to_string())?;
        f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
        f
    } else {
        File::create(part_path).map_err(|e| e.to_string())?
    };

    let expected_total = if total > 0 {
        total
    } else {
        resp.content_length().map(|l| l + written).unwrap_or(0)
    };
    if expected_total > 0 {
        update_task(&ctx.tasks, task.id, |t| t.total_bytes = expected_total as i64);
    }

    let mut stream = resp.bytes_stream();
    let mut last_tick = Instant::now();
    let mut bytes_tick = 0u64;
    let mut since_save = 0u64;
    while let Some(chunk_res) = stream.next().await {
        if !ctx.is_running() {
            let _ = out.flush();
            if supports_range {
                save_offset(&out, &side, written);
            }
            return Err("Paused".to_string());
        }
        let bytes = match chunk_res {
            Ok(b) => b,
            Err(e) => {
                let _ = out.flush();
                if supports_range {
                    save_offset(&out, &side, written);
                }
                return Err(format!("{} (resumable)", e));
            }
        };
        out.write_all(&bytes).map_err(|e| e.to_string())?;
        written += bytes.len() as u64;
        bytes_tick += bytes.len() as u64;
        since_save += bytes.len() as u64;
        if supports_range && since_save >= 4 * 1024 * 1024 {
            let _ = out.flush();
            save_offset(&out, &side, written);
            since_save = 0;
        }
        throttle(&ctx.speed_limit, bytes.len(), 1).await;
        let elapsed = last_tick.elapsed().as_millis() as u64;
        if elapsed >= 500 {
            let speed = (bytes_tick * 1000) / elapsed.max(1);
            last_tick = Instant::now();
            bytes_tick = 0;
            update_task(&ctx.tasks, task.id, |t| {
                t.downloaded_bytes = written;
                t.speed_bps = speed;
            });
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    if expected_total > 0 && written < expected_total && supports_range {
        save_offset(&out, &side, written);
    }
    drop(out);

    if expected_total > 0 && written < expected_total {
        return Err(format!(
            "Connection closed early ({} of {})",
            format_human_size(written),
            format_human_size(expected_total)
        ));
    }
    let _ = fs::remove_file(&side);
    let _ = fs::remove_file(validator_path(key));
    update_task(&ctx.tasks, task.id, |t| {
        t.downloaded_bytes = written;
        t.speed_bps = 0;
    });
    Ok(())
}

async fn run_http(ctx: &JobCtx, task: &DownloadTask) -> Result<(), String> {
    let key = task.id.to_string();
    // Name-independent part path, so a Content-Disposition rename never orphans resume data.
    let part_path = NativeDownloadEngine::parts_dir().join(format!("{}_data.part", task.id));
    download_http(ctx, task, &task.url, &part_path, &key, true).await?;
    finalize_completed(ctx, task.id, &part_path, None).await
}

/// Puts another address on a download. Cookies and referrer belong to the server they came from.
pub fn use_new_link(t: &mut DownloadTask, url: &str) {
    let origin = |u: &str| url::Url::parse(split_route_prefix(u).1).ok().map(|u| u.origin().ascii_serialization());
    if origin(&t.url) != origin(url) {
        t.cookie = None;
        t.referer = None;
    }
    t.url = url.to_string();
}

/// Removes the pieces of download `id`, files and folders alike.
pub fn remove_parts(dir: &Path, id: u64) {
    let prefix = format!("{id}_");
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    for e in entries.filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(&prefix))) {
        let p = e.path();
        let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
    }
}

/// Whether a server refused to send the file in pieces, so that it is worth starting over with one
/// connection. A lost connection is not that. `done`: bytes already here, not thrown away for a
/// refusal that may only be for now.
pub fn range_refused(error: &str, done: u64) -> bool {
    let code = |c: u16| error.contains(&format!("HTTP {c} on ranged request"));
    error.contains("mismatched Content-Range") || code(200) || (done == 0 && (code(403) || code(429) || code(503)))
}

/// A private tab's cookies are never written to a file.
pub fn takes_cookie_file(t: &DownloadTask) -> bool {
    !t.private && t.cookie.is_some()
}

/// The list as the toolbar gets it: it never shows cookies, and sealing them for every push would
/// cost time and make each state look new.
pub fn for_toolbar(mut list: Vec<DownloadTask>) -> Vec<DownloadTask> {
    list.iter_mut().for_each(|t| t.cookie = None);
    list
}

/// Changes whenever a download is added, goes or changes its status.
pub fn list_mark(list: &[DownloadTask]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    list.iter().for_each(|t| (t.id, &t.status).hash(&mut h));
    h.finish()
}

/// The file a finished download made, if it is still there with the size it had.
fn own_finished_file(t: &DownloadTask) -> Option<PathBuf> {
    let p = PathBuf::from(t.saved_path.as_ref().filter(|_| t.status == "COMPLETED")?);
    fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() as i64 == t.total_bytes).then_some(p)
}

/// Moves the finished part into the downloads folder, hashes it and marks the task COMPLETED.
async fn finalize_completed(ctx: &JobCtx, task_id: u64, part_path: &Path, name_override: Option<String>) -> Result<(), String> {
    let current_name = ctx
        .tasks
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|t| t.id == task_id).map(|t| t.file_name.clone()))
        .unwrap_or_else(|| "download.bin".to_string());
    let final_name = sanitize_download_filename(&name_override.unwrap_or(current_name));
    let part = part_path.to_path_buf();
    // Marked before it gets its place: the mark moves with the file, and there is no moment in the
    // downloads folder without it (reading a large file takes a while).
    let mark = ctx.tasks.lock().ok().and_then(|l| l.iter().find(|i| i.id == task_id).map(|t| (t.url.clone(), t.referer.clone(), t.private)));

    let (dest, sha, size) = tokio::task::spawn_blocking(move || -> Result<(PathBuf, Option<String>, u64), String> {
        let target_dir = BrowserStorage::downloads_root_dir();
        let dest = reserve_unique_path(&target_dir, &final_name).map_err(|e| e.to_string())?;
        if let Some((url, referer, private)) = &mark {
            // The mark says where a file is from; for a private tab only that it is from the Internet.
            let (_, bare) = split_route_prefix(url);
            mark_of_the_web(&part, if *private { "about:internet" } else { bare }, referer.as_deref().filter(|_| !*private));
        }
        // `dest` is our own empty placeholder now, so replacing it can never destroy another file.
        if fs::rename(&part, &dest).is_err() {
            if let Err(e) = fs::copy(&part, &dest) {
                let _ = fs::remove_file(&dest);
                return Err(e.to_string());
            }
            let _ = fs::remove_file(&part);
        }
        let sha = sha256_file(&dest);
        let size = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        Ok((dest, sha, size))
    })
    .await
    .map_err(|e| e.to_string())??;

    mark_completed(ctx, task_id, &dest, sha, size);
    Ok(())
}

/// Claims `<dir>/<name>`, or `<stem> (n).<ext>` if taken, by creating it empty with create_new, so two
/// downloads finishing at once (or a file the user just made) can never be overwritten by the rename.
pub fn reserve_unique_path(dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file").to_string();
    let ext = p.extension().and_then(|s| s.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    for n in 0..10_000u32 {
        let candidate = if n == 0 { dir.join(name) } else { dir.join(format!("{stem} ({n}){ext}")) };
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no free file name"))
}

/// Whether a file can really be made in `dir`. Nothing stays there.
pub fn can_save_in(dir: &Path) -> std::io::Result<()> {
    fs::remove_file(reserve_unique_path(dir, "shunno folder check.tmp")?)
}

/// Windows "Mark of the Web": tag a downloaded file as coming from the Internet (NTFS alternate data
/// stream `Zone.Identifier`, as every browser does), so SmartScreen and Office's Protected View
/// check it before it runs or opens. Best effort: FAT/exFAT drives have no streams.
pub fn zone_identifier(host_url: &str, referrer: Option<&str>) -> String {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>();
    let mut text = String::from("[ZoneTransfer]\r\nZoneId=3\r\n");
    if let Some(r) = referrer.filter(|r| r.starts_with("http")) {
        text.push_str(&format!("ReferrerUrl={}\r\n", clean(r)));
    }
    if host_url.starts_with("http") {
        text.push_str(&format!("HostUrl={}\r\n", clean(host_url)));
    }
    text
}

pub fn mark_of_the_web(path: &Path, host_url: &str, referrer: Option<&str>) {
    if cfg!(windows) {
        let mut ads = path.as_os_str().to_os_string();
        ads.push(":Zone.Identifier");
        let _ = fs::write(PathBuf::from(ads), zone_identifier(host_url, referrer));
    }
}

fn mark_completed(ctx: &JobCtx, task_id: u64, dest: &Path, sha: Option<String>, size: u64) {
    if let Ok(mut list) = ctx.tasks.lock() {
        if let Some(t) = list.iter_mut().find(|i| i.id == task_id) {
            t.file_name = dest.file_name().and_then(|s| s.to_str()).unwrap_or("download.bin").to_string();
            t.category = detect_download_category(&t.file_name);
            t.total_bytes = size as i64;
            t.downloaded_bytes = size;
            t.status = "COMPLETED".to_string();
            t.cookie = None;
            t.speed_bps = 0;
            t.sha256 = sha;
            t.saved_path = Some(dest.to_string_lossy().to_string());
            t.error_message = None;
            if t.segment_map.starts_with('[') && t.segment_map.contains('░') {
                t.segment_map.clear();
            }
        }
    }
}

// =====================================================================
// External tools: verified install, hidden execution, cancellation.
// =====================================================================

fn set_status(status: &Arc<Mutex<String>>, text: &str) {
    if let Ok(mut s) = status.lock() {
        *s = text.to_string();
    }
}

fn tool_busy(status: &Arc<Mutex<String>>) -> bool {
    status
        .lock()
        .map(|s| s.starts_with("Downloading") || s.starts_with("Verifying") || s.starts_with("Extracting"))
        .unwrap_or(false)
}

async fn find_tool_async(f: fn() -> Option<PathBuf>) -> Option<PathBuf> {
    tokio::task::spawn_blocking(f).await.ok().flatten()
}

impl NativeDownloadEngine {
    /// A web store package (.crx), at most `cap` bytes, through the engine's client (its proxy and
    /// redirect rules).
    pub async fn fetch_store_package(&self, url: &str, cap: usize) -> Result<Vec<u8>, String> {
        let mut resp = self
            .client
            .get(url)
            .header(USER_AGENT, DEFAULT_UA)
            .timeout(Duration::from_secs(300))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if resp.status().as_u16() == 204 || resp.status().as_u16() == 404 {
            return Err("The store has no package of this extension for Shunno's engine (it may be unlisted, paid, or for an older Chrome).".into());
        }
        if !resp.status().is_success() {
            return Err(format!("The store answered HTTP {}.", resp.status()));
        }
        let mut out = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            out.extend_from_slice(&chunk);
            if out.len() > cap {
                return Err("The extension package is too large.".into());
            }
        }
        Ok(out)
    }
}

async fn fetch_bytes(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let resp = client
        .get(url)
        .header(USER_AGENT, DEFAULT_UA)
        .header("Accept", "*/*")
        .timeout(Duration::from_secs(900))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if resp.url().scheme() != "https" {
        return Err(format!("{} was sent on to an unencrypted address", url));
    }
    if !resp.status().is_success() {
        return Err(format!("HTTP {} from {}", resp.status(), url));
    }
    // Read in chunks and stop at the cap: a server that streams without end must not fill memory
    // before the SHA-256 check gets a chance to reject the file.
    if resp.content_length().is_some_and(|n| n > MAX_HELPER_DOWNLOAD) {
        return Err(format!("{} is larger than {} MB", url, MAX_HELPER_DOWNLOAD / 1_000_000));
    }
    let mut out: Vec<u8> = Vec::new();
    let mut resp = resp;
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        if out.len() as u64 + chunk.len() as u64 > MAX_HELPER_DOWNLOAD {
            return Err(format!("{} is larger than {} MB", url, MAX_HELPER_DOWNLOAD / 1_000_000));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// Largest helper download (yt-dlp, ffmpeg and their checksum files) kept in memory.
const MAX_HELPER_DOWNLOAD: u64 = 400_000_000;

/// The SHA-256 of `file` in a checksum file: a lone hash, or lines of "hash  name".
pub fn sum_for(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let mut words = l.split_whitespace();
        let hash = words.next().filter(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit()))?;
        words.next().is_none_or(|n| n.trim_start_matches('*') == file).then(|| hash.to_ascii_lowercase())
    })
}

/// Is the FFmpeg that says `says` the `published` version? An answer that is no version number (an
/// error page) counts as yes: there is nothing to do.
pub fn is_ffmpeg(says: &str, published: &str) -> bool {
    let v = published.trim();
    let is_version = v.len() < 24 && v.starts_with(|c: char| c.is_ascii_digit()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
    !is_version || says.strip_prefix("ffmpeg version ").and_then(|r| r.strip_prefix(v)).is_some_and(|r| r.starts_with(['-', ' ']))
}

/// Moves the program `new` to `to`. One that is running cannot be overwritten, only renamed.
pub fn put_in_place(new: &Path, to: &Path) -> std::io::Result<()> {
    if fs::rename(new, to).is_ok() {
        return Ok(());
    }
    let old = to.with_extension("old");
    let _ = fs::remove_file(&old);
    fs::rename(to, &old)?;
    fs::rename(new, to).inspect_err(|_| {
        let _ = fs::rename(&old, to);
    })
}

/// Is there a newer release than Shunno's own copy of the tool? Asked when it is about to be used, at
/// most once a day while Shunno is open; without an answer the copy is used as it is.
async fn has_newer_release(client: &Client, tool: &'static Tool, exe: PathBuf) -> bool {
    static ASKED: Mutex<Vec<(&'static str, Instant)>> = Mutex::new(Vec::new());
    {
        let Ok(mut asked) = ASKED.lock() else { return false };
        asked.retain(|(_, at)| at.elapsed() < Duration::from_secs(86_400));
        if asked.iter().any(|(t, _)| *t == tool.exe) {
            return false;
        }
        asked.push((tool.exe, Instant::now()));
    }
    let _ = fs::remove_file(exe.with_extension("old"));
    // The user's download waits for the answer, so not for long.
    let Ok(Ok(published)) = tokio::time::timeout(Duration::from_secs(10), fetch_text(client, tool.version.unwrap_or(tool.sums))).await else { return false };
    tokio::task::spawn_blocking(move || {
        if tool.version.is_some() {
            hidden_command(&exe).arg("-version").output().is_ok_and(|o| !is_ffmpeg(&String::from_utf8_lossy(&o.stdout), &published))
        } else {
            sum_for(&published, tool.exe).is_some_and(|sum| sha256_file(&exe).is_some_and(|have| have != sum))
        }
    })
    .await
    .unwrap_or(false)
}

async fn fetch_text(client: &Client, url: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&fetch_bytes(client, url).await?).into_owned())
}

/// Downloads the newest release into Shunno's own folder, checked against its published SHA-256.
async fn install_tool(client: &Client, status: &Arc<Mutex<String>>, tool: &'static Tool) -> Result<PathBuf, String> {
    set_status(status, &format!("Downloading {}...", tool.name));
    let file = tool.url.rsplit('/').next().unwrap_or_default();
    let expected = sum_for(&fetch_text(client, tool.sums).await?, file).ok_or("Checksum file unreadable")?;
    let bytes = fetch_bytes(client, tool.url).await?;
    set_status(status, &format!("Verifying {}...", tool.name));
    if sha256_bytes(&bytes) != expected {
        return Err("SHA-256 mismatch, download rejected".to_string());
    }
    set_status(status, &format!("Extracting {}...", tool.exe));
    tokio::task::spawn_blocking(move || {
        let out_exe = BrowserStorage::ffmpeg_bin_dir().join(tool.exe);
        let tmp = crate::state::unique_tmp(&out_exe);
        let written = if tool.url.ends_with(".zip") { unzip_one(bytes, tool.exe, &tmp) } else { fs::write(&tmp, &bytes).map_err(|e| e.to_string()) };
        written.and_then(|_| put_in_place(&tmp, &out_exe).map_err(|e| e.to_string())).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })?;
        Ok(out_exe)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Writes the file `name` from anywhere in the ZIP to `out`.
fn unzip_one(zip: Vec<u8>, name: &str, out: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let path = entry.name().map_err(|e| e.to_string())?.replace('\\', "/");
        if path.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return File::create(out).and_then(|mut f| std::io::copy(&mut entry, &mut f)).map(|_| ()).map_err(|e| e.to_string());
        }
    }
    Err(format!("{name} not found in archive"))
}

/// A usable copy of the tool: an installed one, brought up to date, or one installed now.
async fn ensure_tool(client: &Client, status: &Arc<Mutex<String>>, tool: &'static Tool) -> Result<PathBuf, String> {
    let deadline = Instant::now() + Duration::from_secs(1200);
    loop {
        if let Some(p) = find_tool_async(tool.find).await {
            // A copy found through PATH is the user's, and stays as it is.
            if p.starts_with(BrowserStorage::ffmpeg_bin_dir()) && has_newer_release(client, tool, p.clone()).await {
                let (c, s) = (client.clone(), status.clone());
                let update = async move {
                    let _ = install_tool(&c, &s, tool).await; // if it fails, the copy that is there still works
                    set_status(&s, "Ready");
                };
                // An outdated yt-dlp is why most of its downloads fail: worth waiting for (18 MB).
                // FFmpeg (120 MB) is for the next time.
                if tool.version.is_none() {
                    update.await;
                } else {
                    tokio::spawn(update);
                }
                return Ok(p);
            }
            set_status(status, "Ready");
            return Ok(p);
        }
        if !tool_busy(status) {
            break;
        }
        if Instant::now() > deadline {
            return Err(format!("Timed out waiting for the {} install", tool.name));
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
    let res = install_tool(client, status, tool).await;
    match &res {
        Ok(_) => set_status(status, "Installed!"),
        Err(e) => set_status(status, &format!("Failed: {}", e)),
    }
    res
}

struct ToolOutcome {
    success: bool,
    stderr_tail: String,
}

fn kill_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        // PyInstaller builds (yt-dlp.exe) run a child process; kill the whole tree.
        let _ = hidden_command(crate::state::windows_program("taskkill.exe"))
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// Put a tool's process in a job that Windows kills when Shunno exits (or crashes), so FFmpeg or
/// yt-dlp never keeps writing a part file that the next start resumes.
#[cfg(windows)]
fn end_with_browser(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    static JOB: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        match CreateJobObjectW(None, windows::core::PCWSTR::null()) {
            Ok(h) => {
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                // The handle stays open for the life of the process: closing it is what ends the job.
                if set.is_ok() { h.0 as isize } else { 0 }
            }
            Err(_) => 0,
        }
    });
    if job != 0 {
        unsafe {
            let _ = AssignProcessToJobObject(HANDLE(job as *mut _), HANDLE(child.as_raw_handle()));
        }
    }
}
#[cfg(not(windows))]
fn end_with_browser(_child: &std::process::Child) {}

/// Resume every thread of a process started with CREATE_SUSPENDED.
#[cfg(windows)]
fn resume_process(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
    use windows::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return false };
        let mut e = THREADENTRY32 { dwSize: std::mem::size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut resumed = false;
        let mut ok = Thread32First(snap, &mut e).is_ok();
        while ok {
            if e.th32OwnerProcessID == pid {
                if let Ok(t) = OpenThread(THREAD_SUSPEND_RESUME, false, e.th32ThreadID) {
                    if ResumeThread(t) != u32::MAX {
                        resumed = true;
                    }
                    let _ = CloseHandle(t);
                }
            }
            ok = Thread32Next(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        resumed
    }
}
#[cfg(not(windows))]
fn resume_process(_pid: u32) -> bool {
    true
}

/// Process ids of FFmpeg / yt-dlp runs still going.
fn live_tools() -> &'static Mutex<std::collections::HashSet<u32>> {
    static S: std::sync::OnceLock<Mutex<std::collections::HashSet<u32>>> = std::sync::OnceLock::new();
    S.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

/// On exit: end every running tool with its whole process tree (the job object also does this
/// when Shunno's process ends; this covers a process that left the job).
pub fn end_all_tools() {
    let pids: Vec<u32> = live_tools().lock().map(|s| s.iter().copied().collect()).unwrap_or_default();
    #[cfg(windows)]
    for pid in pids {
        let _ = hidden_command(crate::state::windows_program("taskkill.exe")).args(["/PID", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    #[cfg(not(windows))]
    let _ = pids;
}

/// Runs a tool without a console window, feeding each stdout line to `on_line`.
/// Clearing `running` kills the process tree.
fn run_tool_blocking<F: FnMut(&str)>(mut cmd: Command, running: Arc<AtomicBool>, mut on_line: F) -> Result<ToolOutcome, String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Started suspended and put in the job before it runs one instruction: yt-dlp.exe starts a
    // second process (and that one starts FFmpeg) almost at once, and a process started before its
    // parent joined the job would not belong to it, so it would outlive Shunno.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_SUSPENDED: u32 = 0x0000_0004;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Could not start tool: {}", e))?;
    end_with_browser(&child);
    if !resume_process(child.id()) {
        let _ = child.kill();
        return Err("Could not start tool: it did not resume".into());
    }
    live_tools().lock().unwrap_or_else(|e| e.into_inner()).insert(child.id());
    struct Forget(u32);
    impl Drop for Forget {
        fn drop(&mut self) {
            live_tools().lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
        }
    }
    let _forget = Forget(child.id());
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let child = Arc::new(Mutex::new(child));
    let finished = Arc::new(AtomicBool::new(false));

    let killer = {
        let child = child.clone();
        let finished = finished.clone();
        let running = running.clone();
        std::thread::spawn(move || {
            while !finished.load(Ordering::Relaxed) {
                if !running.load(Ordering::Relaxed) {
                    if let Ok(mut c) = child.lock() {
                        kill_tree(&mut c);
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        })
    };

    let err_reader = std::thread::spawn(move || {
        let mut tail: Vec<String> = Vec::new();
        if let Some(se) = stderr {
            let mut r = BufReader::new(se);
            let mut buf = Vec::new();
            while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
                let line = String::from_utf8_lossy(&buf).trim().to_string();
                if !line.is_empty() {
                    tail.push(line);
                    if tail.len() > 12 {
                        tail.remove(0);
                    }
                }
                buf.clear();
            }
        }
        tail
    });

    if let Some(so) = stdout {
        let mut r = BufReader::new(so);
        let mut buf = Vec::new();
        while r.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
            let line = String::from_utf8_lossy(&buf);
            for part in line.split('\r') {
                let p = part.trim();
                if !p.is_empty() {
                    on_line(p);
                }
            }
            buf.clear();
        }
    }

    let status = loop {
        let polled = child.lock().map_err(|e| e.to_string())?.try_wait().map_err(|e| e.to_string())?;
        if let Some(s) = polled {
            break s;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    finished.store(true, Ordering::Relaxed);
    let _ = killer.join();
    let tail = err_reader.join().unwrap_or_default();
    let tail_txt = tail
        .iter()
        .rev()
        .find(|l| l.starts_with("ERROR") || l.contains("rror"))
        .or_else(|| tail.last())
        .cloned()
        .unwrap_or_default();
    Ok(ToolOutcome { success: status.success(), stderr_tail: tail_txt })
}

/// FFmpeg reads the playlist, its keys and every segment by itself, from whatever servers they are
/// on. `-headers` would go to all of them, so the cookies are given as `-cookies` with the name of
/// the server they belong to, which FFmpeg checks for every request.
pub fn ffmpeg_identity_args(url: &str, page: Option<&str>, cookie: Option<&str>) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(r) = page.and_then(|p| referer_for(p, url)) {
        args.extend(["-headers".to_string(), format!("Referer: {r}\r\n")]);
    }
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    let jar: Vec<String> = cookie
        .unwrap_or("")
        .split(';')
        .map(str::trim)
        .filter(|c| c.contains('=') && !c.contains(|ch: char| ch.is_control()))
        .map(|c| format!("{c}; path=/; domain={host};"))
        .collect();
    if !jar.is_empty() && !host.is_empty() {
        args.extend(["-cookies".to_string(), jar.join("\n")]);
    }
    args
}

/// Polls an output file's size into the task while an external tool writes it.
fn spawn_size_monitor(tasks: Arc<Mutex<Vec<DownloadTask>>>, task_id: u64, path: PathBuf, stop: Arc<AtomicBool>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last = 0u64;
        let mut last_t = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(600)).await;
            let cur = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let ms = last_t.elapsed().as_millis().max(1) as u64;
            let speed = cur.saturating_sub(last) * 1000 / ms;
            last = cur;
            last_t = Instant::now();
            update_task(&tasks, task_id, |t| {
                t.downloaded_bytes = cur;
                t.speed_bps = speed;
            });
        }
    })
}

// =====================================================================
// HLS (.m3u8)
// =====================================================================

const MAX_PLAYLIST_BYTES: usize = 10 * 1024 * 1024;
/// One media segment (seconds of video); a larger answer is refused rather than held in memory.
const MAX_HLS_SEGMENT_BYTES: usize = 256 * 1024 * 1024;

/// Reads a response body into memory, refusing bodies over `cap` bytes.
async fn read_capped(mut r: reqwest::Response, cap: usize) -> Result<Vec<u8>, String> {
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
        if body.len() + chunk.len() > cap {
            return Err("Response too large".to_string());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
const MAX_HLS_SUBLISTS: usize = 24;

async fn run_hls(ctx: &JobCtx, task: &DownloadTask) -> Result<(), String> {
    let out_name = {
        let n = ctx
            .tasks
            .lock()
            .ok()
            .and_then(|l| l.iter().find(|t| t.id == task.id).map(|t| t.file_name.clone()))
            .unwrap_or_else(|| task.file_name.clone());
        let stem = n.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(n);
        stem
    };

    let base = url::Url::parse(&task.url).map_err(|e| e.to_string())?;
    let get_text = |u: url::Url| {
        let rb = with_headers(ctx.client.get(u.as_str()), &ctx.ua, u.as_str(), task);
        async move {
            let mut r = rb.send().await.map_err(|e| e.to_string())?;
            if !r.status().is_success() {
                return Err(format!("HTTP {} for playlist", r.status()));
            }
            // Playlists are text of a few hundred KB at most; a larger body is refused, not buffered.
            let mut body: Vec<u8> = Vec::new();
            while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
                if body.len() + chunk.len() > MAX_PLAYLIST_BYTES {
                    return Err("Playlist too large".to_string());
                }
                body.extend_from_slice(&chunk);
            }
            Ok(String::from_utf8_lossy(&body).into_owned())
        }
    };

    // A public playlist may not point FFmpeg (or the fallback) at the user's own network. FFmpeg
    // reads the playlists itself, so they are checked here first: every variant and every segment.
    if crate::sanitizer::is_public_http_url(&task.url) {
        let local = || Err("Playlist points at a local address; refused".to_string());
        let master = parse_hls_playlist(&get_text(base.clone()).await?, &base);
        // Every playlist FFmpeg may open: variants and renditions. Too many to check is refused
        // rather than checked in part.
        let subs: Vec<url::Url> = master.variants.iter().map(|(_, u)| u.clone()).chain(master.media.iter().cloned()).collect();
        if subs.len() > MAX_HLS_SUBLISTS {
            return Err(format!("Playlist has more than {MAX_HLS_SUBLISTS} variants and renditions; refused"));
        }
        if subs.iter().chain(master.keys.iter()).any(|u| !crate::sanitizer::is_public_http_url(u.as_str())) {
            return local();
        }
        let mut lists = vec![master];
        for v in subs {
            lists.push(parse_hls_playlist(&get_text(v.clone()).await?, &v));
        }
        if lists.iter().any(|pl| {
            pl.init_segment.iter().chain(pl.segments.iter()).chain(pl.keys.iter()).chain(pl.media.iter()).any(|u| !crate::sanitizer::is_public_http_url(u.as_str()))
        }) {
            return local();
        }
        // Not covered: FFmpeg fetches the playlists again (a server could answer differently),
        // and it follows HTTP redirects and resolves names itself.
    }

    // FFmpeg handles encryption, byte ranges, discontinuities and remuxes to a real MP4.
    update_task(&ctx.tasks, task.id, |t| t.segment_map = "[HLS: preparing FFmpeg]".to_string());
    if let Ok(ffmpeg) = ensure_tool(&ctx.client, &ctx.ffmpeg_status, &FFMPEG).await {
        let part_path = NativeDownloadEngine::parts_dir().join(format!("{}_hls.part", task.id));
        let _ = fs::remove_file(&part_path);
        update_task(&ctx.tasks, task.id, |t| {
            t.segment_map = "[HLS via FFmpeg]".to_string();
            t.threads = 1;
            t.supports_ranges = false;
        });
        let mut cmd = hidden_command(&ffmpeg);
        cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-nostdin"]);
        cmd.args(["-user_agent", &ctx.ua]);
        // A playlist may list file: or other local-protocol segment URLs; network protocols only.
        cmd.args(["-protocol_whitelist", "http,https,tls,tcp,crypto,data"]);
        cmd.args(ffmpeg_identity_args(&task.url, task.referer.as_deref(), task.cookie.as_deref()));
        cmd.args(["-i", &task.url, "-map", "0:v?", "-map", "0:a?", "-c", "copy", "-f", "mp4"]);
        cmd.arg(&part_path);

        let stop = Arc::new(AtomicBool::new(false));
        let mon = spawn_size_monitor(ctx.tasks.clone(), task.id, part_path.clone(), stop.clone());
        let running = ctx.running.clone();
        let outcome = tokio::task::spawn_blocking(move || run_tool_blocking(cmd, running, |_| {}))
            .await
            .map_err(|e| e.to_string())?;
        stop.store(true, Ordering::Relaxed);
        let _ = mon.await;
        let outcome = outcome?;
        if !ctx.is_running() {
            let _ = fs::remove_file(&part_path);
            return Err("Paused".to_string());
        }
        if outcome.success && part_path.exists() {
            return finalize_completed(ctx, task.id, &part_path, Some(format!("{}.mp4", out_name))).await;
        }
        let _ = fs::remove_file(&part_path);
        return Err(format!("FFmpeg HLS download failed: {}", outcome.stderr_tail));
    }

    // Fallback without FFmpeg: plain (unencrypted) segment concatenation.
    let mut pl = parse_hls_playlist(&get_text(base.clone()).await?, &base);
    if !pl.variants.is_empty() {
        let best = pl.variants.iter().max_by_key(|(bw, _)| *bw).map(|(_, u)| u.clone()).ok_or("No variant")?;
        pl = parse_hls_playlist(&get_text(best.clone()).await?, &best);
    }
    if pl.encrypted || pl.byte_ranges {
        return Err("This HLS stream is encrypted or byte-ranged; FFmpeg is required (install failed)".to_string());
    }
    if pl.segments.is_empty() {
        return Err("No media segments in M3U8 playlist".to_string());
    }
    // A public playlist may not point the engine at the user's own network (router, intranet).
    if crate::sanitizer::is_public_http_url(&task.url)
        && pl.init_segment.iter().chain(pl.segments.iter()).any(|u| !crate::sanitizer::is_public_http_url(u.as_str()))
    {
        return Err("Playlist points at a local address; refused".to_string());
    }

    let fmp4 = pl.init_segment.is_some();
    let part_path = NativeDownloadEngine::parts_dir().join(format!("{}_hls.part", task.id));
    let mut out = File::create(&part_path).map_err(|e| e.to_string())?;
    let mut all: Vec<url::Url> = Vec::new();
    if let Some(init) = pl.init_segment.clone() {
        all.push(init);
    }
    all.extend(pl.segments.iter().cloned());
    let n = all.len();
    let mut done = 0u64;
    let started = Instant::now();
    for (idx, seg) in all.iter().enumerate() {
        if !ctx.is_running() {
            return Err("Paused".to_string());
        }
        let mut attempt = 0;
        let bytes = loop {
            let rb = with_headers(ctx.client.get(seg.as_str()), &ctx.ua, seg.as_str(), task);
            match rb.send().await {
                Ok(r) if r.status().is_success() => match read_capped(r, MAX_HLS_SEGMENT_BYTES).await {
                    Ok(b) => break b,
                    Err(e) if attempt >= 3 => return Err(e.to_string()),
                    Err(_) => {}
                },
                Ok(r) if attempt >= 3 => return Err(format!("HTTP {} for segment {}", r.status(), idx + 1)),
                Err(e) if attempt >= 3 => return Err(e.to_string()),
                _ => {}
            }
            attempt += 1;
            tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
        };
        out.write_all(&bytes).map_err(|e| e.to_string())?;
        done += bytes.len() as u64;
        throttle(&ctx.speed_limit, bytes.len(), 1).await;
        let est = (done * n as u64) / (idx as u64 + 1);
        let speed = done * 1000 / (started.elapsed().as_millis().max(1) as u64);
        update_task(&ctx.tasks, task.id, |t| {
            t.downloaded_bytes = done;
            t.total_bytes = est as i64;
            t.speed_bps = speed;
            t.segment_map = format!("[HLS {}/{}]", idx + 1, n);
        });
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    // Raw MPEG-TS segments are a .ts file, not an .mp4; fMP4 segments with an init header are .mp4.
    let ext = if fmp4 { "mp4" } else { "ts" };
    finalize_completed(ctx, task.id, &part_path, Some(format!("{}.{}", out_name, ext))).await
}

// =====================================================================
// DASH video+audio pair -> FFmpeg mux
// =====================================================================

async fn run_dash(ctx: &JobCtx, task: &DownloadTask) -> Result<(), String> {
    let audio_url = task
        .audio_url
        .clone()
        .ok_or("Missing audio URL for DASH task; remove it and mux again")?;
    let final_name = task.file_name.clone();

    update_task(&ctx.tasks, task.id, |t| t.segment_map = "[DASH: preparing FFmpeg]".to_string());
    let ffmpeg = ensure_tool(&ctx.client, &ctx.ffmpeg_status, &FFMPEG)
        .await
        .map_err(|e| format!("FFmpeg is required to merge video and audio: {}", e))?;

    let parts = NativeDownloadEngine::parts_dir();
    let vid_part = parts.join(format!("{}_video.part", task.id));
    let aud_part = parts.join(format!("{}_audio.part", task.id));
    let vid_done = parts.join(format!("{}_video.done", task.id));
    let aud_done = parts.join(format!("{}_audio.done", task.id));
    let muxed = parts.join(format!("{}_muxed.mp4", task.id));

    for (label, url, part, done, key) in [
        ("video", task.url.clone(), &vid_part, &vid_done, format!("{}_v", task.id)),
        ("audio", audio_url, &aud_part, &aud_done, format!("{}_a", task.id)),
    ] {
        if done.exists() && part.exists() {
            continue;
        }
        update_task(&ctx.tasks, task.id, |t| t.segment_map = format!("[DASH {}]", label));
        download_http(ctx, task, &url, part, &key, false).await?;
        let _ = fs::write(done, b"ok");
    }

    update_task(&ctx.tasks, task.id, |t| {
        t.status = "MUXING".to_string();
        t.segment_map = "[FFmpeg Muxing...]".to_string();
        t.speed_bps = 0;
    });
    let mut cmd = hidden_command(&ffmpeg);
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-nostdin", "-i"])
        .arg(&vid_part)
        .arg("-i")
        .arg(&aud_part)
        .args(["-map", "0:v:0", "-map", "1:a:0", "-c", "copy", "-f", "mp4"])
        .arg(&muxed);
    let running = ctx.running.clone();
    let outcome = tokio::task::spawn_blocking(move || run_tool_blocking(cmd, running, |_| {}))
        .await
        .map_err(|e| e.to_string())??;
    if !ctx.is_running() {
        let _ = fs::remove_file(&muxed);
        return Err("Paused".to_string());
    }
    if !(outcome.success && muxed.exists()) {
        // Keep the downloaded parts so Resume retries the mux without downloading again.
        let _ = fs::remove_file(&muxed);
        return Err(format!("FFmpeg muxing failed: {}", outcome.stderr_tail));
    }
    for p in [&vid_part, &aud_part, &vid_done, &aud_done] {
        let _ = fs::remove_file(p);
    }
    finalize_completed(ctx, task.id, &muxed, Some(final_name)).await
}

// =====================================================================
// yt-dlp (YouTube and DASH manifests)
// =====================================================================

fn parse_num(s: &str) -> Option<u64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).map(|v| v as u64)
}

async fn run_ytdlp(ctx: &JobCtx, task: &DownloadTask) -> Result<(), String> {
    update_task(&ctx.tasks, task.id, |t| {
        t.segment_map = "[yt-dlp: preparing]".to_string();
        t.threads = 1;
        t.supports_ranges = false;
    });
    let ytdlp = ensure_tool(&ctx.client, &ctx.ytdlp_status, &YTDLP)
        .await
        .map_err(|e| format!("yt-dlp unavailable: {}", e))?;
    // FFmpeg lets yt-dlp merge the best video and audio; without it we fall back to a single progressive file.
    let ffmpeg = ensure_tool(&ctx.client, &ctx.ffmpeg_status, &FFMPEG).await.ok();
    let audio_only = task.kind == KIND_YTDLP_AUDIO || task.kind == KIND_YTDLP_FLAC;
    if audio_only && ffmpeg.is_none() {
        return Err("FFmpeg is required to save audio; install it from Downloads settings".to_string());
    }

    // yt-dlp finishes in a folder of its own; the file then moves like any other download. So it can
    // neither take a file already in the downloads folder for its own nor replace one.
    let temp_dir = NativeDownloadEngine::parts_dir().join(format!("{}_ytdlp", task.id));
    let done_dir = temp_dir.join("done");
    fs::create_dir_all(&done_dir).map_err(|e| e.to_string())?;

    let mut cmd = hidden_command(&ytdlp);
    // yt-dlp looks for helpers (a JavaScript runtime) in the folder it is started in.
    cmd.current_dir(&temp_dir);
    cmd.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    // Only what is given here: a yt-dlp configuration file elsewhere on the PC could add commands.
    cmd.arg("--ignore-config");
    // Logged-in sites (Facebook, Instagram, Vimeo private) need the tab's session. Not sent for YouTube:
    // yt-dlp documents that using account cookies there can get the account flagged.
    let cookie_file = temp_dir.join("cookies.txt");
    let host = url::Url::parse(&task.url).ok().and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase())).unwrap_or_default();
    let is_youtube = host.ends_with("youtube.com") || host == "youtu.be";
    if let (Some(c), false) = (task.cookie.as_ref().filter(|_| takes_cookie_file(task)), is_youtube || host.is_empty()) {
        if let Some(jar) = netscape_cookie_jar(&host, c, task.url.starts_with("https://")) {
            if fs::write(&cookie_file, jar).is_ok() {
                cmd.arg("--cookies").arg(&cookie_file);
            }
        }
    }
    cmd.args(["--encoding", "utf-8", "--newline", "--no-colors", "--no-playlist", "--no-mtime", "--progress"]);
    cmd.args(["--retries", "10", "--fragment-retries", "10", "--concurrent-fragments", "4"]);
    cmd.args(["--user-agent", &ctx.ua]);
    if let Some(r) = task.referer.as_deref().filter(|_| !is_ytdlp_url(&task.url)).and_then(|p| referer_for(p, &task.url)) {
        cmd.args(["--referer", &r]);
    }
    let limit = ctx.speed_limit.load(Ordering::Relaxed);
    if limit > 0 {
        cmd.args(["--limit-rate", &limit.to_string()]);
    }
    if let Some(ff) = ffmpeg.as_ref().filter(|f| f.is_absolute()) {
        cmd.arg("--ffmpeg-location").arg(ff);
    }
    match (task.kind.as_str(), &ffmpeg) {
        // Best audio stream, kept in its original codec (no generational loss).
        (KIND_YTDLP_AUDIO, _) => {
            cmd.args(["-f", "ba/b", "-x", "--audio-format", "best"]);
        }
        // Best audio stream re-encoded losslessly to FLAC. Bit-exact to the decoded source; adds no detail.
        (KIND_YTDLP_FLAC, _) => {
            cmd.args(["-f", "ba/b", "-x", "--audio-format", "flac"]);
        }
        (_, Some(_)) => {
            cmd.args(["-f", "bv*+ba/b", "-S", "res,ext:mp4:m4a", "--merge-output-format", "mp4"]);
        }
        (_, None) => {
            cmd.args(["-f", "b"]);
        }
    }
    cmd.arg("-P").arg(&done_dir);
    cmd.arg("-P").arg(format!("temp:{}", temp_dir.to_string_lossy()));
    cmd.args(["-o", "%(title).150B [%(id)s].%(ext)s"]);
    cmd.args([
        "--progress-template",
        "download:SHUNNO %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s %(progress.speed)s",
    ]);
    cmd.args(["--print", "after_move:SHUNNOFILE %(filepath)s"]);
    cmd.arg("--").arg(&task.url);

    let tasks = ctx.tasks.clone();
    let task_id = task.id;
    let running = ctx.running.clone();
    let outcome_and_path = tokio::task::spawn_blocking(move || {
        let mut final_path: Option<String> = None;
        let mut phase = 0u32;
        let mut last_dl = 0u64;
        let outcome = run_tool_blocking(cmd, running, |line| {
            if let Some(rest) = line.strip_prefix("SHUNNOFILE ") {
                final_path = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("SHUNNO ") {
                let f: Vec<&str> = rest.split_whitespace().collect();
                let dl = f.first().and_then(|s| parse_num(s)).unwrap_or(0);
                let total = f.get(1).and_then(|s| parse_num(s)).or_else(|| f.get(2).and_then(|s| parse_num(s)));
                let speed = f.get(3).and_then(|s| parse_num(s)).unwrap_or(0);
                if dl + 1024 < last_dl {
                    phase += 1; // video finished, audio stream started
                }
                last_dl = dl;
                update_task(&tasks, task_id, |t| {
                    t.downloaded_bytes = dl;
                    t.total_bytes = total.map(|v| v as i64).unwrap_or(-1);
                    t.speed_bps = speed;
                    t.segment_map = if phase == 0 { "[yt-dlp]".to_string() } else { format!("[yt-dlp stream {}]", phase + 1) };
                });
            } else if line.starts_with("[ExtractAudio]") {
                update_task(&tasks, task_id, |t| {
                    t.status = "MUXING".to_string();
                    t.segment_map = "[Converting audio]".to_string();
                    t.speed_bps = 0;
                });
            } else if line.starts_with("[Merger]") || line.starts_with("[VideoRemuxer]") {
                update_task(&tasks, task_id, |t| {
                    t.status = "MUXING".to_string();
                    t.segment_map = "[FFmpeg Muxing...]".to_string();
                    t.speed_bps = 0;
                });
            }
        });
        (outcome, final_path)
    })
    .await;
    // The session cookies must not stay on disk, whatever happened.
    let _ = fs::remove_file(&cookie_file);
    let (outcome, final_path) = outcome_and_path.map_err(|e| e.to_string())?;
    let outcome = outcome?;
    if !ctx.is_running() {
        return Err("Paused".to_string());
    }
    if !outcome.success {
        let msg = if outcome.stderr_tail.is_empty() { "yt-dlp failed".to_string() } else { outcome.stderr_tail };
        let hint = if msg.contains("Unsupported URL") {
            " (this site is not supported by yt-dlp; try Grab or the stream list)"
        } else {
            ""
        };
        return Err(format!("{}{}", msg, hint));
    }

    let path = final_path
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| newest_file(&done_dir))
        .ok_or("yt-dlp finished but the output file was not found")?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    finalize_completed(ctx, task.id, &path, name).await?;
    let _ = fs::remove_dir_all(&temp_dir);
    Ok(())
}

/// Builds a Netscape cookies.txt for one host from a `Cookie:` header value.
/// `secure`: the cookies came from an https page, so the jar marks them Secure and yt-dlp sends
/// them only over https (a `Cookie:` header does not say which cookies were Secure).
pub fn netscape_cookie_jar(host: &str, cookie_header: &str, secure: bool) -> Option<String> {
    let host = host.trim().trim_start_matches('.');
    if host.is_empty() {
        return None;
    }
    let base = host.strip_prefix("www.").unwrap_or(host);
    let mut out = String::from("# Netscape HTTP Cookie File\n");
    let mut n = 0;
    for pair in cookie_header.split(';') {
        let Some((name, value)) = pair.trim().split_once('=') else { continue };
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty() || name.contains(['\t', '\n', '\r']) || value.contains(['\t', '\n', '\r']) {
            continue;
        }
        let sec = if secure { "TRUE" } else { "FALSE" };
        out.push_str(&format!(".{}\tTRUE\t/\t{}\t0\t{}\t{}\n", base, sec, name, value));
        n += 1;
    }
    (n > 0).then_some(out)
}

fn newest_file(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let md = e.metadata().ok()?;
            let m = md.modified().ok()?;
            md.is_file().then(|| (m, e.path()))
        })
        .max_by_key(|(m, _)| *m)
        .map(|(_, p)| p)
}

#[cfg(test)]
mod cookie_tests {
    use super::*;

    fn task_json(cookie: &str) -> String {
        format!(r#"{{"id":1,"url":"https://a.example/b","file_name":"b","total_bytes":1,"downloaded_bytes":0,"status":"PAUSED","speed_bps":0,"threads":1,"category":"x","supports_ranges":true,"referer":null,"cookie":{cookie},"sha256":null,"saved_path":null,"error_message":null,"segment_map":""}}"#)
    }

    #[test]
    fn plain_cookie_never_reaches_the_queue_file() {
        let t: DownloadTask = serde_json::from_str(&task_json(r#""sid=SECRET""#)).unwrap();
        assert_eq!(t.cookie.as_deref(), Some("sid=SECRET"), "an old plain queue still loads");
        let out = serde_json::to_string(&t).unwrap();
        assert!(!out.contains("SECRET"), "plain text on disk: {out}");
    }

    #[test]
    fn a_cookie_that_cannot_be_unsealed_is_dropped() {
        let t: DownloadTask = serde_json::from_str(&task_json(r#""dpapi:00ff00""#)).unwrap();
        assert_eq!(t.cookie, None);
        let t: DownloadTask = serde_json::from_str(&task_json(r#""dpapi:not hex""#)).unwrap();
        assert_eq!(t.cookie, None);
    }

    /// DPAPI round trip: only meaningful (and only possible) on Windows, which CI runs.
    #[cfg(windows)]
    #[test]
    fn sealed_cookie_round_trips_through_the_queue_file() {
        let t: DownloadTask = serde_json::from_str(&task_json(r#""sid=SECRET; other=VALUE""#)).unwrap();
        let out = serde_json::to_string(&t).unwrap();
        assert!(!out.contains("SECRET") && !out.contains("VALUE"));
        assert!(out.contains("\"cookie\":\"dpapi:"));
        let back: DownloadTask = serde_json::from_str(&out).unwrap();
        assert_eq!(back.cookie.as_deref(), Some("sid=SECRET; other=VALUE"));
    }

    /// Where sealing is impossible nothing is stored (not the plain value).
    #[cfg(not(windows))]
    #[test]
    fn without_dpapi_no_cookie_is_stored() {
        let t: DownloadTask = serde_json::from_str(&task_json(r#""sid=SECRET""#)).unwrap();
        assert!(serde_json::to_string(&t).unwrap().contains(r#""cookie":null"#));
    }

    #[test]
    fn leftover_ytdlp_cookie_files_are_removed_at_start() {
        let dir = std::env::temp_dir().join(format!("shunno_cookie_purge_{}", std::process::id()));
        let job = dir.join("7_ytdlp");
        fs::create_dir_all(&job).unwrap();
        fs::write(job.join("cookies.txt"), "x").unwrap();
        fs::write(job.join("keep.part"), "y").unwrap();
        assert_eq!(purge_cookie_files_in(&dir), 1);
        assert!(!job.join("cookies.txt").exists() && job.join("keep.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
