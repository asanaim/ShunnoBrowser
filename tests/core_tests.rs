#![allow(dead_code)]

#[path = "../src/state.rs"]
mod state;
#[path = "../src/tab_memory.rs"]
mod tab_memory;
#[path = "../src/window_shape.rs"]
mod window_shape;
#[path = "../src/sanitizer.rs"]
mod sanitizer;
#[path = "../src/userscripts.rs"]
mod userscripts;
#[path = "../src/downloader.rs"]
mod downloader;
#[path = "../src/https_guard.rs"]
mod https_guard;
#[path = "../src/secure_dns.rs"]
mod secure_dns;
#[path = "../src/scriptlets.rs"]
mod scriptlets;
#[path = "../src/blocker.rs"]
mod blocker;
#[path = "../src/updater.rs"]
mod updater;
#[path = "../src/crashlog.rs"]
mod crashlog;
#[path = "../src/importer.rs"]
mod importer;
#[path = "../src/passwords.rs"]
mod passwords;
#[path = "../src/little.rs"]
mod little;
/// src/main.rs and the modules it is made of, as one text: some checks look at how the app is wired.
fn app_source() -> &'static str {
    static S: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        let parts = [
            include_str!("../src/main.rs"),
            include_str!("../src/tab_groups.rs"),
            include_str!("../src/asking.rs"),
            include_str!("../src/ext_host.rs"),
            include_str!("../src/model.rs"),
            include_str!("../src/fullscreen.rs"),
            include_str!("../src/page_script.rs"),
            include_str!("../src/tab_view.rs"),
            include_str!("../src/dialogs.rs"),
            include_str!("../src/engine_hooks.rs"),
            include_str!("../src/page_rules.rs"),
            include_str!("../src/window_frame.rs"),
            include_str!("../src/layout.rs"),
        ];
        parts.concat().replace("pub(crate) ", "")
    })
}
#[path = "../src/translate.rs"]
#[allow(dead_code)]
mod translate;
#[path = "../src/backup.rs"]
#[allow(dead_code)]
mod backup;
#[path = "../src/permissions.rs"]
#[allow(dead_code)]
mod permissions;

use sanitizer::{extract_host, sanitize_url};
use state::GlobalSettings;
use userscripts::{compute_sha256, host_matches_pattern, parse_match_header};
use downloader::{detect_download_category, format_human_size, sanitize_download_filename};

#[test]
fn test_url_tracking_param_stripping_and_amp() {
    let cfg = GlobalSettings::default();
    let dirty = "https://example.com/news?id=42&utm_source=twitter&fbclid=abc123&gclid=xyz";
    assert_eq!(sanitize_url(dirty, &cfg), "https://example.com/news?id=42");

    let amp = "https://www.google.com/amp/s/example.com/story?utm_medium=social";
    assert_eq!(sanitize_url(amp, &cfg), "https://example.com/story");
}

#[test]
fn test_search_engine_query_formatting() {
    let mut cfg = GlobalSettings::default();
    cfg.active_search_engine = 0; // DuckDuckGo
    assert_eq!(
        sanitize_url("rust webview2", &cfg),
        "https://duckduckgo.com/?q=rust+webview2"
    );
    // Right-click search always searches, even for domain-like or multi-line selections.
    assert_eq!(sanitizer::search_url("example.com", &cfg), "https://duckduckgo.com/?q=example.com");
    assert_eq!(sanitizer::selection_query("  রবীন্দ্রনাথ\n  ঠাকুর \t"), "রবীন্দ্রনাথ ঠাকুর");
    assert_eq!(sanitizer::search_url(&sanitizer::selection_query("C++ & Rust?"), &cfg), "https://duckduckgo.com/?q=C%2B%2B+%26+Rust%3F");
    assert_eq!(sanitizer::selection_query(&"a".repeat(500)).len(), 300);
}

#[test]
fn test_userscript_match_and_sha256() {
    let script = "// @match example.com\nconsole.log('ok');";
    let pat = parse_match_header(script);
    assert_eq!(pat, "example.com");
    assert!(host_matches_pattern("sub.example.com", &pat));
    assert!(!host_matches_pattern("other.org", &pat));
    assert_eq!(compute_sha256(b"shunno").len(), 64);
}

#[test]
fn userscript_match_is_exact_host_or_subdomain() {
    // No substring matches (audit): a look-alike host never runs the script.
    let pat = parse_match_header("// @match github.com\n");
    assert!(host_matches_pattern("github.com", &pat));
    assert!(host_matches_pattern("gist.github.com", &pat));
    assert!(!host_matches_pattern("github.com.evil.tld", &pat));
    assert!(!host_matches_pattern("notgithub.com", &pat));
    // Standard headers: scheme, wildcard subdomain, path and port are understood.
    let std = parse_match_header("// ==UserScript==\n// @match https://*.example.com/*\n// @match http://news.site.org:8080/a/*\n// @include *://intranet.test/*\n");
    assert_eq!(std, "example.com,news.site.org,intranet.test");
    assert!(host_matches_pattern("www.example.com", &std));
    assert!(host_matches_pattern("news.site.org", &std));
    assert!(!host_matches_pattern("site.org", &std));
    assert_eq!(parse_match_header("// @match *://*/*"), "*");
    assert_eq!(parse_match_header("console.log(1)"), "*");
    assert_eq!(parse_match_header("// @matches nope.com"), "*");
    // Every approved script is guarded by its patterns at page load, top-level only.
    let js = userscripts::guarded_user_scripts(&[("example.com".into(), "window.__a = 1;".into())]);
    assert!(js.contains("window.top !== window") && js.contains("[\"example.com\"]") && js.contains("window.__a = 1;"));
    assert_eq!(userscripts::guarded_user_scripts(&[]), "");
}

#[test]
fn test_filename_sanitization_and_reserved_names() {
    assert_eq!(sanitize_download_filename("../../evil/CON.txt"), "_CON.txt");
    assert_eq!(sanitize_download_filename("NUL"), "_NUL");
    assert_eq!(sanitize_download_filename("payload.js"), "payload.js.download");
    assert_eq!(detect_download_category("track01.flac"), "Lossless Audio");
    assert_eq!(detect_download_category("song.mp3"), "Audio");
    assert_eq!(detect_download_category("talk.opus"), "Audio");
    assert_eq!(detect_download_category("master.wav"), "Lossless Audio");
    assert_eq!(format_human_size(1048576), "1.0 MB");
    assert_eq!(extract_host("https://github.com/asanaim"), "github.com");
}

#[test]
fn test_content_range_and_disposition_parsing() {
    use downloader::{parse_content_disposition_filename, parse_content_range};
    assert_eq!(parse_content_range("bytes 0-0/1234"), Some((0, 0, Some(1234))));
    assert_eq!(parse_content_range("bytes 10-19/*"), Some((10, 19, None)));
    assert_eq!(parse_content_range("bytes 9-1/5"), None);
    assert_eq!(
        parse_content_disposition_filename("attachment; filename=\"a.bin\"; filename*=UTF-8''r%C3%A9sum%C3%A9.zip").as_deref(),
        Some("résumé.zip")
    );
}

#[test]
fn test_download_routing() {
    use downloader::{is_hls_url, is_ytdlp_url};
    assert!(is_ytdlp_url("https://www.youtube.com/watch?v=abc"));
    assert!(is_ytdlp_url("https://youtu.be/abc"));
    assert!(is_ytdlp_url("https://cdn.example.com/x/manifest.mpd?t=1"));
    assert!(!is_ytdlp_url("https://www.youtube.com/feed/subscriptions"));
    assert!(is_hls_url("https://a.b/x/index.m3u8?token=1"));
    assert!(!is_hls_url("https://a.b/x/video.mp4"));
    use downloader::{split_route_prefix, KIND_YTDLP, KIND_YTDLP_AUDIO, KIND_YTDLP_FLAC};
    let u = "https://www.youtube.com/watch?v=abc";
    assert_eq!(split_route_prefix(&format!("ytdlp:{u}")), (Some(KIND_YTDLP), u));
    assert_eq!(split_route_prefix(&format!("ytdlp-audio:{u}")), (Some(KIND_YTDLP_AUDIO), u));
    assert_eq!(split_route_prefix(&format!("ytdlp-flac:{u}")), (Some(KIND_YTDLP_FLAC), u));
    assert_eq!(split_route_prefix(u), (None, u));
}

#[test]
fn test_video_and_audio_of_same_page_are_separate_downloads() {
    use downloader::{EnqueueOutcome, NativeDownloadEngine, KIND_YTDLP, KIND_YTDLP_AUDIO, KIND_YTDLP_FLAC};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let e = NativeDownloadEngine::new(0, false, 3);
    let u = "https://www.youtube.com/watch?v=shunnoTest1";
    let later = Some(86_400); // scheduled, so nothing runs
    let go = |raw: String| e.enqueue(rt.handle(), raw, 1, None, None, "CHECK", later, false);
    assert!(matches!(go(format!("ytdlp:{u}")), EnqueueOutcome::Started));
    assert!(matches!(go(format!("ytdlp-audio:{u}")), EnqueueOutcome::Started));
    assert!(matches!(go(format!("ytdlp-flac:{u}")), EnqueueOutcome::Started));
    assert!(matches!(go(format!("ytdlp-audio:{u}")), EnqueueOutcome::DuplicateDetected(_)));
    let tasks = e.tasks.lock().unwrap().clone();
    let mine: Vec<_> = tasks.iter().filter(|t| t.url == u).collect();
    let kind_cat = |k: &str| mine.iter().find(|t| t.kind == k).map(|t| (t.category.clone(), t.file_name.clone())).unwrap();
    assert_eq!(kind_cat(KIND_YTDLP).0, "Videos");
    assert_eq!(kind_cat(KIND_YTDLP_AUDIO), ("Audio".to_string(), "Audio (resolving title).m4a".to_string()));
    assert_eq!(kind_cat(KIND_YTDLP_FLAC), ("Lossless Audio".to_string(), "Audio (resolving title).flac".to_string()));
    for t in mine {
        e.delete(t.id);
    }
}

#[test]
fn test_page_cannot_target_private_hosts() {
    use sanitizer::is_public_http_url;
    assert!(is_public_http_url("https://example.com/f.zip"));
    assert!(is_public_http_url("https://8.8.8.8/"));
    for u in [
        "http://127.0.0.1:8080/x",
        "http://192.168.0.1/",
        "http://169.254.169.254/latest",
        "http://localhost/",
        "http://router/",
        "http://[::1]/",
        "http://[fd00::1]/",
        "http://100.64.1.1/",
        "file:///c:/x",
    ] {
        assert!(!is_public_http_url(u), "{}", u);
    }
}

#[test]
fn test_hls_playlist_parsing() {
    use downloader::parse_hls_playlist;
    let base = url::Url::parse("https://cdn.x.com/v/master.m3u8").unwrap();
    let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,CODECS=\"avc1,mp4a\"\nlow/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=5000000\n/abs/hi.m3u8\n";
    let pl = parse_hls_playlist(master, &base);
    let best = pl.variants.iter().max_by_key(|v| v.0).unwrap();
    assert_eq!(best.1.as_str(), "https://cdn.x.com/abs/hi.m3u8");
    let media = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n#EXTINF:4,\nseg1.m4s\n";
    let pm = parse_hls_playlist(media, &base);
    assert!(pm.encrypted && pm.init_segment.is_some());
    assert_eq!(pm.segments[0].as_str(), "https://cdn.x.com/v/seg1.m4s");
}

#[test]
fn test_builtin_ad_matcher() {
    use sanitizer::is_blocked_ad_url;
    assert!(is_blocked_ad_url("https://securepubads.g.doubleclick.net/gampad/ads?x=1"));
    assert!(is_blocked_ad_url("https://www.youtube.com/pagead/viewthroughconversion/1"));
    assert!(is_blocked_ad_url("https://rr1.googlevideo.com/initplayback?source=youtube&oad=1"));
    assert!(!is_blocked_ad_url("https://www.youtube.com/watch?v=abc"));
    assert!(!is_blocked_ad_url("https://rr1.googlevideo.com/videoplayback?itag=22"));
    assert!(!is_blocked_ad_url("https://notdoubleclick.net.example.com/x"));
    assert!(!is_blocked_ad_url("https://example.com/img.png"));
}

#[test]
fn test_https_only_guard() {
    use https_guard::{Decision, HttpsGuard};
    let g = HttpsGuard::default();
    assert_eq!(g.decide(1, "http://example.com/a"), Decision::Allow, "disabled guard must not act");
    g.set_enabled(true);

    // Upgrade public http, keep path and query; drop explicit :80.
    assert_eq!(g.decide(1, "http://example.com:80/a?b=1"), Decision::Upgrade("https://example.com/a?b=1".into()));
    // Successful secure load clears in-flight state; a later http link is upgraded again (no false loop).
    assert_eq!(g.on_navigation_done(1, true, false), None);
    assert!(matches!(g.decide(1, "http://example.com/b"), Decision::Upgrade(_)));
    // Secure load redirected straight back to http: warn instead of looping.
    assert_eq!(g.decide(1, "http://example.com/b"), Decision::Interstitial("http://example.com/b".into()));

    // Never touch LAN, loopback, intranet, custom ports, https.
    for u in ["http://192.168.1.1/", "http://localhost:3000/", "http://router/", "http://example.org:8080/", "https://example.org/"] {
        assert_eq!(g.decide(2, u), Decision::Allow, "{}", u);
    }

    // Failed upgraded load (refused/timeout/cert): our cancel is ignored, the failure yields the http URL.
    assert!(matches!(g.decide(3, "http://nossl.example.net/x"), Decision::Upgrade(_)));
    assert_eq!(g.on_navigation_done(3, false, true), None);
    assert_eq!(g.on_navigation_done(3, false, false), Some("http://nossl.example.net/x".into()));

    // A forged allow mark from a page does not downgrade; the real one-time link does, once per host.
    assert!(matches!(g.decide(4, "http://bank.example.com/#shunno-allow-http-0123456789abcdef"), Decision::Upgrade(_)));
    let _ = g.on_navigation_done(4, true, false);
    let link = g.issue_allow_link("http://nossl.example.net/x").unwrap();
    // The mark is Shunno's own: the page opens at its address without it (address bar, history, the site).
    assert_eq!(g.decide(5, &link), Decision::Continue("http://nossl.example.net/x".into()));
    assert_eq!(g.decide(5, "http://nossl.example.net/x"), Decision::Allow);
    assert_eq!(g.decide(5, "http://nossl.example.net/other"), Decision::Allow, "host stays allowed for the session");
    // The link is good once, and for nothing but its own site.
    assert_eq!(g.decide(5, &link), Decision::Allow, "used up: the site is allowed anyway");
    let link = g.issue_allow_link("http://nossl2.example.net/x").unwrap();
    let other = link.replace("nossl2.example.net", "bank.example.com");
    assert!(matches!(g.decide(6, &other), Decision::Upgrade(_)));
    assert!(matches!(g.decide(7, &link), Decision::Upgrade(_)), "used up by the wrong site");
    // The place the address names is kept; a mark that a page made up is not.
    let link = g.issue_allow_link("http://docs.example.net/a?b=1#part-2").unwrap();
    assert_eq!(g.decide(8, &link), Decision::Continue("http://docs.example.net/a?b=1#part-2".into()));
    let link = g.issue_allow_link("http://made.example.net/a#shunno-allow-http-00").unwrap();
    assert_eq!(g.decide(9, &link), Decision::Continue("http://made.example.net/a".into()));
    // Switched off while the warning is on screen: the link still opens the page without the mark.
    let link = g.issue_allow_link("http://late.example.net/").unwrap();
    g.set_enabled(false);
    assert_eq!(g.decide(10, &link), Decision::Continue("http://late.example.net/".into()));

    let html = https_guard::interstitial_html("http://a.example/<x>", "http://a.example/#shunno-allow-http-1");
    assert!(html.contains("a.example") && !html.contains("<x>"));
}

#[test]
fn test_adblock_engine_network_and_cosmetic() {
    let list = "[Adblock Plus 2.0]\n||doubleclick.net^\n||tracker.example^$third-party\n@@||tracker.example/consent.js\n##.adsbygoogle\nnews.example##.promo-box\nnews.example#@#.adsbygoogle\n";
    let (engine, rules) = blocker::build_engine(&[list.to_string()]);
    assert!(rules >= 5);
    let check = |u: &str, src: &str, t: &str| {
        engine
            .check_network_request(&adblock::request::Request::new(u, src, t, "GET").unwrap())
            .should_block()
    };
    assert!(check("https://securepubads.g.doubleclick.net/gpt.js", "https://site.example/", "script"));
    assert!(check("https://tracker.example/t.js", "https://site.example/", "script"));
    assert!(!check("https://tracker.example/t.js", "https://tracker.example/", "script"), "first-party allowed");
    assert!(!check("https://tracker.example/consent.js", "https://site.example/", "script"), "exception honoured");

    let engine = blocker::Engines { fpp: engine, rest: blocker::build_engine(&[]).0, disguised: Default::default() };
    let generic = engine.cosmetic("https://other.example/", &["adsbygoogle".into(), "article".into()], &[], true).css;
    assert!(generic.contains(".adsbygoogle{display:none !important}"));
    assert!(!generic.contains(".article"));
    let specific = engine.cosmetic("https://news.example/a", &["adsbygoogle".into()], &[], true).css;
    assert!(specific.contains(".promo-box"));
    assert!(!specific.contains(".adsbygoogle"), "site exception removes the generic rule");
}

#[test]
fn test_every_content_script_placeholder_is_replaced() {
    // A placeholder left in the injected script is a ReferenceError that kills every in-page feature.
    let js = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/js/content_guard.js")).unwrap();
    let main = app_source();
    let mut rest = js.as_str();
    let mut found = 0;
    while let Some(i) = rest.find("__SHUNNO_") {
        let tail = &rest[i + 9..];
        let end = tail.find("__").expect("unterminated placeholder");
        let name = format!("__SHUNNO_{}__", &tail[..end]);
        assert!(main.contains(&format!(".replace(\"{}\"", name)), "{} is never replaced in build_content_init_script", name);
        found += 1;
        rest = &tail[end + 2..];
    }
    assert!(found >= 7);
}

#[test]
fn test_update_manifest_signature_and_versions() {
    use updater::{is_newer, verify_manifest, Manifest};
    // Test-only key pair produced by scripts/sign_update.py (not the release key).
    let pk = "62d2b1deff4a99ffb134ccec895afbcb821cb4a6b8b9e8284c51e5ecd40f2c6b";
    let good = || Manifest {
        version: "9.9.9".into(),
        url: "https://github.com/asanaim/ShunnoBrowser/releases/download/latest/ShunnoBrowser.exe".into(),
        sha256: "a56c5875d765a618180353e49e08ae1625b30116c13e422dbc324e58ece4de85".into(),
        signature: "18ee4ca67592f107f1caed94fbe1307abce3a59080968da29026b7ba6b9c940390b17984e3e801a6e56b6081ad5f082c830bcb5945ee071165e3139f84f00a04".into(),
        expires: 0,
        expiry_signature: String::new(),
    };
    assert!(verify_manifest(&good(), pk), "signature from the Python CI signer must verify in Rust");
    let mut m = good(); m.version = "9.9.10".into(); assert!(!verify_manifest(&m, pk));
    let mut m = good(); m.sha256 = m.sha256.replace('a', "b"); assert!(!verify_manifest(&m, pk));
    let mut m = good(); m.url = "https://evil.example/ShunnoBrowser.exe".into(); assert!(!verify_manifest(&m, pk));
    let mut m = good(); m.signature = m.signature.replace('1', "2"); assert!(!verify_manifest(&m, pk));
    let mut m = good(); m.signature.clear(); assert!(!verify_manifest(&m, pk));
    assert!(!verify_manifest(&good(), "00".repeat(32).as_str()), "wrong key");
    assert!(!verify_manifest(&good(), ""), "no key configured");

    assert!(is_newer("2.12.1", "v2.12.0"));
    assert!(is_newer("v2.13.0", "v2.12.9"));
    assert!(is_newer("3.0.0", "v2.99.99"));
    assert!(!is_newer("2.12.0", "v2.12.0"));
    assert!(!is_newer("2.9.10", "v2.10.0"), "numeric, not string, comparison");
}

#[test]
fn test_update_install_swaps_and_keeps_old() {
    let dir = std::env::temp_dir().join(format!("shunno_upd_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("ShunnoBrowser.exe");
    std::fs::write(&exe, b"MZ old").unwrap();
    updater::install(&exe, b"MZ new").unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"MZ new");
    assert_eq!(std::fs::read(dir.join("ShunnoBrowser.old.exe")).unwrap(), b"MZ old");
    assert!(!dir.join("ShunnoBrowser.new.exe").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------- browser import

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

#[test]
fn import_chromium_bookmarks_flattens_folders_and_filters_schemes() {
    let json = std::fs::read_to_string(fixture("chromium_bookmarks.json")).unwrap();
    let got = importer::parse_chromium_bookmarks(&json, "Chrome").unwrap();
    let urls: Vec<&str> = got.iter().map(|b| b.url.as_str()).collect();
    assert!(!urls.iter().any(|u| u.starts_with("javascript:")));
    let rust = got.iter().find(|b| b.url == "https://www.rust-lang.org/").unwrap();
    assert_eq!(rust.folder, "Chrome");
    assert_eq!(rust.created_at, 1_600_000_000);
    let docs = got.iter().find(|b| b.url == "https://docs.rs/").unwrap();
    assert_eq!(docs.folder, "Chrome/Dev");
    assert_eq!(docs.title, "https://docs.rs/");
    // Nested folders collapse to the first level.
    assert_eq!(got.iter().find(|b| b.url == "https://crates.io/").unwrap().folder, "Chrome/Dev");
    let mut existing = Vec::new();
    assert_eq!(importer::merge_bookmarks(&mut existing, got.clone()), 3); // duplicate URL skipped
    assert_eq!(importer::merge_bookmarks(&mut existing, got), 0); // idempotent
}

#[test]
fn import_chromium_history_reads_sqlite_btree_with_overflow() {
    let db = std::fs::read(fixture("chromium_history.sqlite")).unwrap();
    let all = importer::parse_chromium_history(&db, usize::MAX).unwrap();
    // 800 rows, 8 hidden, chrome:// and file:// rejected.
    assert_eq!(all.len(), 792);
    assert!(all.windows(2).all(|w| w[0].visited_at >= w[1].visited_at));
    assert_eq!(all[0].url, "https://site799.example.com/page?q=799");
    assert_eq!(all[0].visited_at, 1_700_000_799);
    assert_eq!(all[0].title, "Page 799 \u{2014} টেস্ট");
    let long = all.iter().find(|h| h.url.len() > 3000 && h.url.ends_with(&"x".repeat(10))).unwrap();
    assert!(long.url.len() == "https://long.example.com/".len() + 3333 || long.url.len() == "https://long.example.com/".len() + 3777 || long.url.len() == "https://long.example.com/".len() + 3007);
    assert_eq!(all.iter().filter(|h| h.url.starts_with("https://long.")).count(), 3);
    let top = importer::parse_chromium_history(&db, 250).unwrap();
    assert_eq!(top.len(), 250);
}

#[test]
fn import_history_rejects_garbage_without_panicking() {
    assert!(importer::parse_chromium_history(b"not a db", 10).is_err());
    let mut db = std::fs::read(fixture("chromium_history.sqlite")).unwrap();
    // Corrupt every page after the schema page; must return Ok/Err, never panic.
    for i in (512..db.len()).step_by(37) {
        db[i] = db[i].wrapping_mul(31).wrapping_add(7);
    }
    let _ = importer::parse_chromium_history(&db, 250);
    db.truncate(700);
    let _ = importer::parse_chromium_history(&db, 250);
}

#[test]
fn import_history_merge_dedupes_and_caps() {
    use state::HistoryEntry;
    let h = |u: &str, t: u64| HistoryEntry { title: u.into(), url: u.into(), visited_at: t };
    let mut existing = vec![h("https://a/", 10), h("https://b/", 5)];
    let added = importer::merge_history(&mut existing, vec![h("https://a/", 99), h("https://c/", 7), h("https://d/", 1)], 3);
    assert_eq!(added, 2);
    assert_eq!(existing.iter().map(|x| x.url.as_str()).collect::<Vec<_>>(), ["https://a/", "https://c/", "https://b/"]);
    assert_eq!(existing[0].visited_at, 99, "a newer visit of a known page updates its time");
}

#[test]
fn test_auto_archive_selection() {
    use state::{tabs_to_archive, ArchiveProbe};
    let p = |last: u64, pinned: bool, audio: bool, visible: bool, incognito: bool| ArchiveProbe {
        last_active_secs: last, pinned, playing_audio: audio, visible, incognito,
    };
    let now = 100_000;
    let old = now - 13 * 3600;
    let tabs = [
        p(old, false, false, false, false), // 0: archive
        p(old, true, false, false, false),  // 1: pinned
        p(old, false, true, false, false),  // 2: audible
        p(old, false, false, true, false),  // 3: visible
        p(old, false, false, false, true),  // 4: private
        p(now - 3600, false, false, false, false), // 5: recent
        p(old, false, false, false, false), // 6: archive
    ];
    assert_eq!(tabs_to_archive(now, 12, &tabs), vec![6, 0]); // highest index first
    assert!(tabs_to_archive(now, 0, &tabs).is_empty()); // off
    assert!(tabs_to_archive(now, 24, &tabs).is_empty());
    // Never archives every tab.
    assert!(tabs_to_archive(now, 12, &[p(old, false, false, false, false)]).is_empty());
}

// ---------------------------------------------------------------- password vault

#[test]
fn test_password_origins_and_matching() {
    use passwords::{origin_of, same_site};
    assert_eq!(origin_of("https://Accounts.Example.com/login?x=1").as_deref(), Some("https://accounts.example.com"));
    assert_eq!(origin_of("http://127.0.0.1:8080/a").as_deref(), Some("http://127.0.0.1:8080"));
    assert_eq!(origin_of("file:///c:/x"), None);
    assert_eq!(origin_of("javascript:alert(1)"), None);
    assert!(same_site("https://www.github.com", "https://github.com"));
    assert!(!same_site("https://github.com", "http://github.com")); // scheme matters
    assert!(!same_site("https://a.com.bd", "https://b.com.bd")); // no guessing across sites
    assert!(!same_site("https://login.example.com", "https://example.com"));
    assert!(!same_site("https://example.com:8443", "https://example.com"));
}

#[test]
fn test_password_offer_upsert_edit_never() {
    use passwords::{OfferKind, VaultData};
    let mut v = VaultData::default();
    let o = "https://github.com";
    assert_eq!(v.offer_kind(o, "naim", "pw1"), Some(OfferKind::Save));
    let id = v.upsert(o, "naim", "pw1");
    assert_eq!(v.offer_kind("https://www.github.com", "naim", "pw1"), None); // unchanged
    assert_eq!(v.offer_kind(o, "naim", "pw2"), Some(OfferKind::Update));
    assert_eq!(v.upsert(o, "naim", "pw2"), id); // same entry updated
    assert_eq!(v.get(id).unwrap().password, "pw2");
    assert_eq!(v.offer_kind(o, "", ""), None); // empty password never offered
    let id2 = v.upsert(o, "work", "pw3");
    assert_eq!(v.accounts_for("https://www.github.com").len(), 2);
    assert!(v.accounts_for("https://gitlab.com").is_empty());
    assert!(!v.edit(id2, "naim", "x")); // would duplicate (site, username)
    assert!(!v.edit(id2, "work2", "")); // empty password refused
    assert!(v.edit(id2, "work2", "pw4"));
    v.add_never("https://bank.example");
    assert_eq!(v.offer_kind("https://bank.example", "u", "p"), None);
    assert!(v.remove(id));
    assert!(v.get(id).is_none());
    assert_eq!(v.views().len(), 1);
}

#[test]
fn test_password_csv_import_formats() {
    use passwords::{parse_csv, VaultData};
    // RFC 4180: quotes, doubled quotes, comma and newline inside a field, CRLF, BOM.
    let rows = parse_csv("\u{feff}a,b\r\n\"x,1\",\"he said \"\"hi\"\"\nline2\"\r\n");
    assert_eq!(rows, vec![vec!["a".to_string(), "b".to_string()], vec!["x,1".to_string(), "he said \"hi\"\nline2".to_string()]]);

    let chrome = "name,url,username,password,note\n\
github.com,https://github.com/login,naim,\"p,w\"\"1\",\n\
bad,chrome://settings,x,y,\n\
empty,https://e.com/,x,,\n";
    let mut v = VaultData::default();
    assert_eq!(v.import_csv(chrome).unwrap(), (1, 0, 2));
    let c = &v.creds[0];
    assert_eq!((c.origin.as_str(), c.username.as_str(), c.password.as_str()), ("https://github.com", "naim", "p,w\"1"));

    let firefox = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\
\"https://github.com\",\"naim\",\"newpw\",,\"https://github.com\",\"{x}\",\"1\",\"1\",\"1\"\n\
\"https://www.prothomalo.com\",\"নাঈম\",\"পাসওয়ার্ড\",,,\"{y}\",\"1\",\"1\",\"1\"\n";
    assert_eq!(v.import_csv(firefox).unwrap(), (1, 1, 0));
    assert_eq!(v.accounts_for("https://prothomalo.com"), vec![(2, "নাঈম".to_string())]);
    assert_eq!(v.import_csv(firefox).unwrap(), (0, 0, 2)); // idempotent

    let bitwarden = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,X,,,0,https://x.org,me,secret,\n";
    assert_eq!(v.import_csv(bitwarden).unwrap(), (1, 0, 0));
    assert!(v.import_csv("just,some,columns\n1,2,3\n").is_err());
    assert!(v.import_csv("").is_err());
}

#[test]
fn test_theme_mode_and_browser_args() {
    use state::{browser_args, effective_dark};
    assert!(effective_dark("system", true));
    assert!(!effective_dark("system", false));
    assert!(effective_dark("dark", false));
    assert!(!effective_dark("light", true));
    assert!(effective_dark("unknown", true)); // falls back to following Windows
    let off = browser_args(false);
    let on = browser_args(true);
    assert!(off.starts_with("--disable-features=msWebOOUI,msPdfOOUI"));
    assert!(!off.contains("SmartScreen"), "WebView2 SmartScreen protection stays on");
    assert!(!off.contains("WebContentsForceDark"));
    assert!(on.starts_with(&off) && on.contains("--enable-features=WebContentsForceDark"));
    // Default settings follow the system theme and leave pages undarkened.
    let g = state::GlobalSettings::default();
    assert_eq!(g.theme_mode, "system");
    assert!(!g.force_dark_pages);
}

#[test]
fn test_download_takeover_probe() {
    use std::io::{Read, Write};
    // Tiny HTTP server: one canned response per path.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut s = stream;
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
            let has_cookie = req.to_ascii_lowercase().contains("cookie: session=abc");
            let resp = match path.as_str() {
                "/ok" => "HTTP/1.1 206 Partial Content\r\nContent-Type: application/zip\r\nContent-Range: bytes 0-0/5000000\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx".to_string(),
                "/noranges" => "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx".to_string(),
                "/html" => "HTTP/1.1 206 Partial Content\r\nContent-Type: text/html; charset=utf-8\r\nContent-Range: bytes 0-0/5000000\r\nConnection: close\r\nContent-Length: 1\r\n\r\n<".to_string(),
                "/mismatch" => "HTTP/1.1 206 Partial Content\r\nContent-Type: application/zip\r\nContent-Range: bytes 0-0/123\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx".to_string(),
                "/needs-cookie" if has_cookie => "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nContent-Range: bytes 0-0/5000000\r\nConnection: close\r\nContent-Length: 1\r\n\r\nx".to_string(),
                _ => "HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".to_string(),
            };
            let _ = s.write_all(resp.as_bytes());
        }
    });
    let rt = tokio::runtime::Runtime::new().unwrap();
    let e = downloader::NativeDownloadEngine::new(0, false, 3);
    let base = format!("http://127.0.0.1:{port}");
    let probe = |p: &str, cookie: Option<&str>, total: Option<u64>| {
        rt.block_on(e.probe_takeover(&format!("{base}{p}"), None, cookie.map(String::from), total))
    };
    assert_eq!(probe("/ok", None, Some(5_000_000)), Some(5_000_000));
    assert_eq!(probe("/ok", None, None), Some(5_000_000)); // size unknown to the browser
    assert_eq!(probe("/noranges", None, Some(5_000_000)), None); // no resume support: keep WebView2
    assert_eq!(probe("/html", None, Some(5_000_000)), None); // sign-in page, not the file
    assert_eq!(probe("/mismatch", None, Some(5_000_000)), None); // different file
    assert_eq!(probe("/needs-cookie", None, Some(5_000_000)), None);
    assert_eq!(probe("/needs-cookie", Some("session=abc"), Some(5_000_000)), Some(5_000_000));
}

#[test]
fn test_little_command_line_urls() {
    use little::{url_from_arg, url_from_args};
    assert_eq!(url_from_arg("https://example.com/a?b=1").as_deref(), Some("https://example.com/a?b=1"));
    assert_eq!(url_from_arg("\"http://Example.com\"").as_deref(), Some("http://example.com/"));
    assert_eq!(url_from_arg("--flag"), None);
    assert_eq!(url_from_arg("javascript:alert(1)"), None);
    assert_eq!(url_from_arg("C:\\Users\\x\\notes.txt"), None); // only web documents
    assert_eq!(url_from_arg("relative.html"), None);
    assert_eq!(url_from_arg("file:///C:/a.html").as_deref(), Some("file:///C:/a.html"));
    let args = vec!["ShunnoBrowser.exe".to_string(), "--x".to_string(), "https://a.org".to_string()];
    assert_eq!(url_from_args(args).as_deref(), Some("https://a.org/"));
    assert_eq!(url_from_args(vec!["ShunnoBrowser.exe".to_string()]), None);
}

#[test]
fn sessions_saved_with_spaces_still_load() {
    // The Spaces feature is gone; its "space" field in old session files is ignored.
    let t: state::SavedTab = serde_json::from_str(r#"{"title":"a","url":"https://a.b","space":3,"group":2}"#).unwrap();
    assert_eq!((t.url.as_str(), t.group), ("https://a.b", Some(2)));
    assert!(!serde_json::to_string(&t).unwrap().contains("space"));
}

#[test]
fn test_reader_prefs_validation() {
    use state::valid_reader_prefs;
    assert!(valid_reader_prefs(r#"{"size":21,"font":"sans","theme":"sepia","width":"wide"}"#).is_some());
    assert!(valid_reader_prefs("[1,2]").is_none());
    assert!(valid_reader_prefs("not json").is_none());
    assert!(valid_reader_prefs(&format!(r#"{{"x":"{}"}}"#, "a".repeat(400))).is_none());
    // The reader script must keep its placeholder until the browser fills it.
    let reader = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/js/reader.js")).unwrap();
    assert_eq!(reader.matches("__SHUNNO_READER_PREFS__").count(), 1);
    let rd = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/js/readability.min.js")).unwrap();
    assert!(rd.contains("Apache License") && rd.contains("Readability"));
}

#[test]
fn permissions_resolve_and_store() {
    use permissions::{resolve, Decision, Store};
    // Saved Block always wins; saved Allow is ignored in private tabs; otherwise defaults.
    assert_eq!(resolve(Some(Decision::Block), "camera", true), Some(Decision::Block));
    assert_eq!(resolve(Some(Decision::Allow), "camera", false), Some(Decision::Allow));
    assert_eq!(resolve(Some(Decision::Allow), "camera", true), None);
    assert_eq!(resolve(None, "camera", false), None);
    assert_eq!(resolve(None, "autoplay", false), Some(Decision::Allow));

    let mut st = Store::default();
    st.set("https://meet.example", "camera", Decision::Allow);
    st.set("https://meet.example", "microphone", Decision::Block);
    st.set("https://meet.example", "bogus", Decision::Allow); // unknown kind rejected
    st.set("", "camera", Decision::Allow); // empty origin rejected
    assert_eq!(st.get("https://meet.example", "camera"), Some(Decision::Allow));
    assert_eq!(st.get("https://meet.example", "bogus"), None);
    assert_eq!(st.entries().len(), 2);
    st.reset("https://meet.example", Some("camera"));
    assert_eq!(st.entries().len(), 1);
    st.reset("https://meet.example", None);
    assert!(st.entries().is_empty());

    // Round trip through JSON keeps lowercase decisions.
    st.set("https://a.example", "location", Decision::Block);
    let t = serde_json::to_string(&st).unwrap();
    assert!(t.contains("\"block\""));
    let back: Store = serde_json::from_str(&t).unwrap();
    assert_eq!(back.get("https://a.example", "location"), Some(Decision::Block));
}

#[test]
fn profiles_ids_dirs_and_sanitizing() {
    use state::*;
    assert!(valid_profile_id("work") && valid_profile_id("side-2"));
    for bad in ["", "Work", "../x", "a/b", "-x", "x y", &"a".repeat(33)] {
        assert!(!valid_profile_id(bad), "{bad}");
    }
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(profile_from_args(args(&["shunno.exe", "--profile=work", "https://x.org"])), "work");
    assert_eq!(profile_from_args(args(&["shunno.exe", "--profile=..\\evil"])), DEFAULT_PROFILE);
    assert_eq!(profile_from_args(args(&["shunno.exe"])), DEFAULT_PROFILE);

    let shared = std::path::Path::new("/data/ShunnoBrowser");
    assert_eq!(profile_dir_in(shared, DEFAULT_PROFILE), shared);
    assert_eq!(profile_dir_in(shared, "work"), shared.join("Profiles").join("work"));

    let p = |id: &str, name: &str, color: &str| Profile { id: id.into(), name: name.into(), color: color.into() };
    let list = sanitize_profiles(vec![p("work", " Work ", "#FF9F0A"), p("work", "Dup", "#0A84FF"), p("Bad Id", "x", "#0A84FF"), p("school", "", "#30D158"), p("home", "Home", "red")]);
    let ids: Vec<&str> = list.iter().map(|q| q.id.as_str()).collect();
    assert_eq!(ids, ["default", "work", "home"]);
    assert_eq!(list[1].name, "Work");
    assert_eq!((list[1].color.as_str(), list[2].color.as_str()), ("#ffc53d", PROFILE_COLORS[0]));

}

#[test]
fn launch_profile_routing() {
    use state::*;
    let p = |id: &str| Profile { id: id.into(), name: id.into(), color: PROFILE_COLORS[0].into() };
    let known = vec![p("default"), p("work"), p("school")];
    // Explicit --profile wins.
    assert_eq!(choose_launch_profile(Some("school"), true, "work", Some("work"), &known), "school");
    // A link follows the setting: a fixed profile, or the last used one.
    assert_eq!(choose_launch_profile(None, true, "work", Some("school"), &known), "work");
    assert_eq!(choose_launch_profile(None, true, LINKS_LAST, Some("school"), &known), "school");
    // Unknown or deleted targets fall back to the default profile.
    assert_eq!(choose_launch_profile(None, true, "gone", None, &known), DEFAULT_PROFILE);
    assert_eq!(choose_launch_profile(None, true, LINKS_LAST, Some("gone"), &known), DEFAULT_PROFILE);
    assert_eq!(choose_launch_profile(None, true, LINKS_LAST, None, &known), DEFAULT_PROFILE);
    // A plain launch (Start menu, no link) opens the default profile.
    assert_eq!(choose_launch_profile(None, false, "work", Some("school"), &known), DEFAULT_PROFILE);
}

#[test]
fn tab_groups_order_and_drop() {
    use state::*;
    let n = None;
    // Members gather at their group's first tab, everything else keeps its order.
    assert_eq!(group_contiguous_order(&[n, Some(1), n, Some(2), Some(1), Some(2)]), vec![0, 1, 4, 2, 3, 5]);
    assert_eq!(group_contiguous_order(&[n, n, n]), vec![0, 1, 2]);
    assert_eq!(group_contiguous_order(&[]), Vec::<usize>::new());
    // Dropped between two tabs of group 1: joins it.
    assert_eq!(group_after_drop(&[Some(1), n, Some(1)], 1), Some(1));
    // Dropped at the edge next to its own group: stays.
    assert_eq!(group_after_drop(&[Some(1), Some(1), n], 1), Some(1));
    // Dragged away from its group: leaves it.
    assert_eq!(group_after_drop(&[n, Some(1), n, Some(1)], 1), None);
    // Ungrouped tab at the edge of a group stays ungrouped.
    assert_eq!(group_after_drop(&[Some(2), n, n], 1), None);
    // Names are trimmed and capped; unknown colours fall back.
    assert_eq!(clean_group("  Design  ", "#8e4ec6"), ("Design".to_string(), "#8e4ec6".to_string()));
    // Saved before v2.55: the same hue in the new set.
    assert_eq!(clean_group("Design", "#BF5AF2").1, "#8e4ec6");
    assert_eq!(clean_group(&"x".repeat(50), "javascript:"), ("x".repeat(30), GROUP_COLORS[0].to_string()));
    // Old sessions without groups still load.
    let t: SavedTab = serde_json::from_str(r#"{"title":"a","url":"https://a.b","space":0}"#).unwrap();
    assert_eq!(t.group, None);
}

#[test]
fn session_split_into_windows() {
    use state::*;
    let t = |u: &str, w: u32| SavedTab { title: u.into(), url: u.into(), group: None, window: w, ..Default::default() };
    let ws = session_windows(vec![t("a", 0), t("b", 2), t("c", 0), t("d", 2)]);
    let urls: Vec<Vec<&str>> = ws.iter().map(|w| w.iter().map(|x| x.url.as_str()).collect()).collect();
    assert_eq!(urls, vec![vec!["a", "c"], vec!["b", "d"]]);
    assert!(session_windows(vec![]).is_empty());
    // Sessions saved before windows existed load as one window; window 0 is not written out.
    let old: SavedTab = serde_json::from_str(r#"{"title":"x","url":"https://x.org","space":1}"#).unwrap();
    assert_eq!(old.window, 0);
    assert!(!serde_json::to_string(&old).unwrap().contains("window"));
}

#[path = "../src/extensions.rs"]
#[allow(dead_code)]
mod extensions;

#[test]
fn extensions_crx_manifest_and_urls() {
    use extensions::*;
    // CRX3: magic, version 3, header length, header, then the zip.
    let mut crx3 = b"Cr24".to_vec();
    crx3.extend(3u32.to_le_bytes());
    crx3.extend(5u32.to_le_bytes());
    crx3.extend([0u8; 5]);
    crx3.extend(b"PK\x03\x04rest");
    assert_eq!(crx_zip_offset(&crx3), Ok(17));
    assert_eq!(crx_zip_offset(b"PK\x03\x04zip"), Ok(0));
    assert!(crx_zip_offset(b"MZ\x90\x00 not an extension").is_err());
    let mut bad = b"Cr24".to_vec();
    bad.extend(3u32.to_le_bytes());
    bad.extend(u32::MAX.to_le_bytes());
    bad.extend([0u8; 8]);
    assert!(crx_zip_offset(&bad).is_err());

    // Manifest with a localized name, MV3 action popup and options_ui.
    let dir = std::env::temp_dir().join(format!("shunno-ext-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("_locales/en")).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        r#"{"manifest_version":3,"name":"__MSG_appName__","version":"1.2.3","default_locale":"en",
            "action":{"default_popup":"popup.html"},"options_ui":{"page":"opts/index.html"},"icons":{"16":"i16.png","48":"i48.png"}}"#,
    )
    .unwrap();
    std::fs::write(dir.join("_locales/en/messages.json"), r#"{"APPNAME":{"message":"Shunno Test"}}"#).unwrap();
    std::fs::write(dir.join("i48.png"), b"\x89PNGfake").unwrap();
    let m = read_manifest(&dir).unwrap();
    assert_eq!(m.name, "Shunno Test");
    assert_eq!(m.version, "1.2.3");
    assert_eq!(m.popup.as_deref(), Some("popup.html"));
    assert_eq!(m.options.as_deref(), Some("opts/index.html"));
    assert!(m.icon.as_deref().unwrap_or("").starts_with("data:image/png;base64,"));
    assert!(read_manifest(&dir.join("_locales")).is_err());
    let _ = std::fs::remove_dir_all(&dir);

    // Page URLs only for real ids and relative pages.
    let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
    assert_eq!(page_url(id, &m, "popup").as_deref(), Some("chrome-extension://cjpalhdlnbpafiamejdnhcphjbkeiagm/popup.html"));
    assert_eq!(page_url("bad/id", &m, "popup"), None);
    let evil = Meta { popup: Some("../../x.html".into()), ..m.clone() };
    assert_eq!(page_url(id, &evil, "popup"), None);
    assert_eq!(page_url(id, &m, "other"), None);

    assert_eq!(base64(b"Man"), "TWFu");
    assert_eq!(base64(b"Ma"), "TWE=");
    assert_eq!(base64(b"M"), "TQ==");
    assert_eq!(slug("uBlock Origin!"), "ublock-origin");
    assert_eq!(slug("مرحبا"), "extension");
}

#[test]
fn audit_local_files_and_odd_input() {
    let cfg = GlobalSettings::default();
    // Local files open as typed (Explorer hands these over), not as a web address or search.
    assert_eq!(sanitize_url("file:///C:/Users/me/page.html", &cfg), "file:///C:/Users/me/page.html");
    assert_eq!(sanitize_url("FILE:///D:/a%20b.pdf", &cfg), "FILE:///D:/a%20b.pdf");
    // Multi-byte text near the start must not panic.
    let _ = sanitize_url("ফাইল:///খ.html", &cfg);
    let _ = sanitize_url("é", &cfg);
    let _ = sanitize_url("日本語のテキスト", &cfg);
}

#[test]
fn history_import_reads_the_write_ahead_log() {
    // Chrome/Edge open: recent visits are only in History-wal (fixture made with SQLite in WAL mode,
    // 5 checkpointed rows, 300 committed rows in the WAL).
    let db = std::fs::read(fixture("wal_history.sqlite")).unwrap();
    let wal = std::fs::read(fixture("wal_history.sqlite-wal")).unwrap();
    let main_only = importer::parse_chromium_history(&db, usize::MAX).unwrap();
    assert_eq!(main_only.len(), 5);
    let merged = importer::apply_wal(&db, &wal).expect("usable WAL");
    let all = importer::parse_chromium_history(&merged, usize::MAX).unwrap();
    assert_eq!(all.len(), 305);
    assert_eq!(all[0].url, "https://new299.example.com/p");
    assert!(all.iter().all(|h| !h.url.contains("uncommitted")));
    // Garbage or truncated logs are ignored, never a panic.
    assert!(importer::apply_wal(&db, b"not a wal").is_none());
    assert!(importer::apply_wal(&db, &wal[..100]).is_none());
    let mut bad = wal.clone();
    for i in (32..bad.len()).step_by(41) {
        bad[i] ^= 0x5a;
    }
    if let Some(m) = importer::apply_wal(&db, &bad) {
        let _ = importer::parse_chromium_history(&m, 10);
    }
}

#[test]
fn amp_rewrite_only_for_google_and_real_sites() {
    let cfg = GlobalSettings::default();
    assert_eq!(sanitize_url("https://www.google.com/amp/s/example.com/story?id=7&utm_source=x", &cfg), "https://example.com/story?id=7");
    assert_eq!(sanitize_url("https://www.google.co.uk/amp/s/news.example.org/a", &cfg), "https://news.example.org/a");
    // Look-alike hosts are left alone.
    assert_eq!(sanitize_url("https://mygoogle.evil.com/amp/s/bank.example/x", &cfg), "https://mygoogle.evil.com/amp/s/bank.example/x");
    assert_eq!(sanitize_url("https://google.evil.com/amp/s/bank.example/x", &cfg), "https://google.evil.com/amp/s/bank.example/x");
    // amp. subdomains: real sites only, never down to a public suffix.
    assert_eq!(sanitize_url("https://amp.example.com/news", &cfg), "https://example.com/news");
    assert_eq!(sanitize_url("https://amp.co.uk/page", &cfg), "https://amp.co.uk/page");
    assert_eq!(sanitize_url("https://amp.com.bd/page", &cfg), "https://amp.com.bd/page");
}

#[test]
fn public_address_check_covers_embedded_and_reserved_ranges() {
    use sanitizer::{is_public_http_url, is_public_ip};
    let ip = |s: &str| s.parse::<std::net::IpAddr>().unwrap();
    for bad in ["127.0.0.1", "10.1.2.3", "192.168.0.1", "172.16.0.1", "169.254.169.254", "100.64.0.1", "0.1.2.3", "198.18.0.1", "240.0.0.1", "255.255.255.255",
                "::1", "::", "fc00::1", "fe80::1", "fec0::1", "::ffff:127.0.0.1", "::ffff:10.0.0.1", "::127.0.0.1", "64:ff9b::a00:1", "2002:7f00:1::", "2001:db8::1"] {
        assert!(!is_public_ip(ip(bad)), "{bad} must not count as public");
    }
    for good in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111", "::ffff:8.8.8.8", "64:ff9b::808:808"] {
        assert!(is_public_ip(ip(good)), "{good} is public");
    }
    assert!(!is_public_http_url("http://[::ffff:7f00:1]/"));
    assert!(!is_public_http_url("http://router.lan/"));
    assert!(is_public_http_url("https://example.com/"));
}

#[test]
fn adblock_cache_is_checksummed() {
    let (engine, _) = blocker::build_engine(&["||ads.example^".to_string()]);
    let bytes = engine.serialize();
    let mut file = b"SHUNADB1".to_vec();
    use sha2::Digest;
    file.extend_from_slice(&sha2::Sha256::digest(&bytes));
    file.extend_from_slice(&bytes);
    assert_eq!(blocker::unwrap_cache(&file), Some(bytes.as_slice()));
    // A damaged or old-format file is refused before the engine parses it.
    let mut bad = file.clone();
    let last = bad.len() - 1;
    bad[last] ^= 1;
    assert!(blocker::unwrap_cache(&bad).is_none());
    assert!(blocker::unwrap_cache(&bytes).is_none());
    assert!(blocker::unwrap_cache(b"SHUNADB1").is_none());
}

#[test]
fn json_files_are_written_atomically_and_never_lost() {
    let dir = std::env::temp_dir().join(format!("shunno-json-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("bookmarks.json");
    state::write_atomic(&p, b"[1,2,3]").unwrap();
    assert_eq!(state::load_json::<Vec<u32>>(&p), Some(vec![1, 2, 3]));
    assert!(std::fs::read_dir(&dir).unwrap().count() == 1, "no temp file left behind");
    // A damaged file is kept aside, not silently replaced by defaults on the next save.
    std::fs::write(&p, b"[1,2,").unwrap();
    assert_eq!(state::load_json::<Vec<u32>>(&p), None);
    assert!(!p.exists());
    let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(kept.iter().any(|n| n.starts_with("bookmarks.json.unreadable-")), "{kept:?}");
    assert_eq!(state::load_json::<Vec<u32>>(&dir.join("missing.json")), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn download_names_decode_safely_and_never_collide() {
    // Percent-escapes next to multi-byte characters used to panic (string slice inside a char).
    let n = downloader::parse_content_disposition_filename("attachment; filename*=UTF-8''%E0%A6%B6%E0%A7%82%E0%A6%A8%E0%A7%8D%E0%A6%AF%zz\u{9b6}.pdf").unwrap();
    assert!(n.ends_with(".pdf"), "{n}");
    assert!(n.starts_with("শূন্য"), "{n}");
    assert_eq!(downloader::parse_content_disposition_filename("attachment; filename*=UTF-8''%e2%82%ac%2"), Some("€%2".to_string()));
    // Bidirectional overrides cannot disguise an executable as a picture.
    assert_eq!(sanitize_download_filename("photo\u{202E}gpj.exe"), "photogpj.exe");
    assert_eq!(sanitize_download_filename("a\u{2066}b\u{200F}.txt"), "ab.txt");
    for reserved in ["CON .txt", "conin$.log", "COM0.bin", "lpt\u{b9}.dat"] {
        assert!(sanitize_download_filename(reserved).starts_with('_'), "{reserved}");
    }
    // The final name is claimed before the move: same-name downloads get (1), (2); no ".bin" added.
    let dir = std::env::temp_dir().join(format!("shunno-names-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let a = downloader::reserve_unique_path(&dir, "report.pdf").unwrap();
    let b = downloader::reserve_unique_path(&dir, "report.pdf").unwrap();
    let c = downloader::reserve_unique_path(&dir, "README").unwrap();
    let d = downloader::reserve_unique_path(&dir, "README").unwrap();
    let names: Vec<String> = [&a, &b, &c, &d].iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["report.pdf", "report (1).pdf", "README", "README (1)"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mark_of_the_web_text() {
    let z = downloader::zone_identifier("https://cdn.example/f.exe", Some("https://example.com/page"));
    assert_eq!(z, "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://example.com/page\r\nHostUrl=https://cdn.example/f.exe\r\n");
    // Control characters cannot add lines; non-web referrers are left out.
    let z = downloader::zone_identifier("https://a.example/x\r\nZoneId=0", Some("file:///C:/x"));
    assert_eq!(z, "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://a.example/xZoneId=0\r\n");
}

#[test]
fn site_flags_follow_the_host() {
    let mut map = std::collections::HashMap::new();
    let mut off = state::SitePolicy::default();
    off.adblock = false;
    off.js_enabled = false;
    map.insert("news.example".to_string(), off);
    map.insert("same.example".to_string(), state::SitePolicy::default());
    state::set_policy_mirror(&map);
    assert!(!state::site_policy_for("news.example").js_enabled);
    assert!(state::site_policy_for("other.example").js_enabled);
    // Only hosts whose page flags differ from the defaults are sent to the content script.
    assert_eq!(state::page_policy_table_json(), r#"{"news.example":[false,true,false,true]}"#);
    assert_eq!(state::page_flags(&state::SitePolicy::default()), [true, true, false, true]);
    // A settings file from before v2.56.0 still holds the YouTube switch that is gone.
    let old: state::SitePolicy = serde_json::from_str(r#"{"adblock":false,"js_enabled":true,"images_enabled":true,"sponsorblock":true,"auto_reject_cookies":true}"#).unwrap();
    assert!(!old.adblock && old.fp_protect);
    state::set_policy_mirror(&std::collections::HashMap::new());
}

#[test]
fn temp_files_are_unique_per_call() {
    let p = std::path::Path::new("C:/x/downloads_queue.json");
    let a = state::unique_tmp(p);
    let b = state::unique_tmp(p);
    assert_ne!(a, b);
    assert!(a.to_string_lossy().ends_with(".tmp"));
}

#[test]
fn links_from_other_programs_are_limited() {
    assert_eq!(little::url_from_arg("javascript:alert(1)"), None);
    assert_eq!(little::url_from_arg("shunno://newtab"), None);
    assert_eq!(little::url_from_arg("https://example.com/a b"), Some("https://example.com/a%20b".to_string()));
    assert!(little::url_from_arg("file:///C:/x.html").is_some());
}

#[test]
fn web_store_pages_give_the_extension_id() {
    use extensions::{store_crx_url, store_extension, Store};
    let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
    assert_eq!(store_extension(&format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}")), Some((Store::Chrome, id.to_string())));
    assert_eq!(store_extension(&format!("https://chromewebstore.google.com/detail/{id}?hl=en")), Some((Store::Chrome, id.to_string())));
    assert_eq!(store_extension(&format!("https://chrome.google.com/webstore/detail/x/{id}")), Some((Store::Chrome, id.to_string())));
    assert_eq!(store_extension(&format!("https://microsoftedge.microsoft.com/addons/detail/x/{id}")), Some((Store::Edge, id.to_string())));
    // Not a detail page, not https, not a store, not an id (q is outside a to p).
    assert_eq!(store_extension("https://chromewebstore.google.com/category/extensions"), None);
    assert_eq!(store_extension(&format!("http://chromewebstore.google.com/detail/x/{id}")), None);
    assert_eq!(store_extension(&format!("https://evil.example/detail/x/{id}")), None);
    assert_eq!(store_extension("https://chromewebstore.google.com/detail/x/qdkjiahejlhfcafbddmgiahcphecmpfh"), None);
    let u = store_crx_url(Store::Chrome, id, "131.0.6778.86");
    assert!(u.starts_with("https://clients2.google.com/service/update2/crx?") && u.contains("prodversion=131.0.6778.86") && u.contains(&format!("id%3D{id}%26uc")));
    assert!(store_crx_url(Store::Edge, id, "1").starts_with("https://edge.microsoft.com/extensionwebstorebase/v1/crx?"));
    assert_eq!(
        extensions::chrome_version_from_ua("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.6778.86 Safari/537.36 Edg/131.0.2903.70"),
        Some("131.0.6778.86".to_string())
    );
    assert_eq!(extensions::chrome_version_from_ua("Mozilla/5.0"), None);
}

#[test]
fn bookmarks_follow_the_favorites_model() {
    use state::{save_bookmark, BookmarkEntry, FAVORITES};
    let mut b: Vec<BookmarkEntry> = vec![BookmarkEntry { title: "Old".into(), url: "https://a.example/".into(), folder: "General".into(), created_at: 1 }];
    let sc = vec![state::QuickShortcut { title: "Mail".into(), url: "https://mail.example/".into() }, state::QuickShortcut { title: "Dup".into(), url: "https://a.example/".into() }];
    state::migrate_to_favorites(&mut b, &sc, 10);
    assert_eq!(b.len(), 2);
    assert!(b.iter().all(|x| x.folder == FAVORITES));
    // Add, then edit title, folder and address of the same bookmark.
    assert!(save_bookmark(&mut b, "", "https://new.example/", "New", "", 20));
    assert_eq!(b.last().unwrap().folder, FAVORITES);
    assert!(save_bookmark(&mut b, "https://new.example/", "https://renamed.example/", " Renamed ", "Work", 21));
    let e = b.iter().find(|x| x.url == "https://renamed.example/").unwrap();
    assert_eq!((e.title.as_str(), e.folder.as_str()), ("Renamed", "Work"));
    assert_eq!(b.len(), 3);
    // Editing an address onto one already saved keeps one entry; bad schemes are refused.
    assert!(save_bookmark(&mut b, "https://renamed.example/", "https://a.example/", "A", "Work", 22));
    assert_eq!(b.iter().filter(|x| x.url == "https://a.example/").count(), 1);
    assert!(!save_bookmark(&mut b, "", "javascript:alert(1)", "x", "", 23));
    // Empty title falls back to the address.
    assert!(save_bookmark(&mut b, "", "https://t.example/", "  ", "", 24));
    assert_eq!(b.last().unwrap().title, "https://t.example/");
}

#[test]
fn runtime_components_are_not_listed_as_extensions() {
    let mut reg = std::collections::BTreeMap::new();
    reg.insert("aaaabbbbccccddddeeeeffffgggghhhh".to_string(), extensions::Meta { name: "Mine".into(), ..Default::default() });
    let installed = vec![
        ("aaaabbbbccccddddeeeeffffgggghhhh".to_string(), "Mine".to_string(), true),
        ("mhjfbmdgcfjbbpaeojofohoefgiehjai".to_string(), "Microsoft Edge PDF Viewer".to_string(), true),
        ("pkknlnfkflmbhlcbepoeakdgkhkdnpib".to_string(), "Microsoft Clipboard Extension".to_string(), true),
    ];
    let v = extensions::entries(&installed, &reg);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].name, "Mine");
}

#[test]
fn max_button_glyph_is_grayscale_and_fades_with_the_theme() {
    let main = app_source();
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(!main.contains("CLEARTYPE_QUALITY"), "ClearType fringes the native glyph");
    assert!(ui.contains("fadeMaxButton(from, to"), "theme change must fade the native button");
    assert!(main.contains("MAXBTN_FADE_TIMER") && main.contains("CreateCompatibleDC"), "native fade, double buffered paint");
}

#[test]
fn favorites_bar_follows_the_setting_on_new_tab() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("const barOn = favoritesBarOn(state);"));
    assert!(!ui.contains("!isHome && !!state.global.show_favorites_bar"));
}

#[test]
fn filter_catalog_and_settings_are_sane() {
    let ids: std::collections::HashSet<&str> = blocker::CATALOG.iter().map(|l| l.id).collect();
    assert_eq!(ids.len(), blocker::CATALOG.len(), "list ids are unique");
    assert!(blocker::CATALOG.iter().all(|l| !l.urls.is_empty() && l.urls.iter().all(|u| u.starts_with("https://"))));
    let d = blocker::FilterSettings::default();
    // Brave's default lists (desktop): the same five Brave turns on, nothing else.
    assert_eq!(d.enabled, blocker::BRAVE_DEFAULT_IDS.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(blocker::BRAVE_DEFAULT_ADBLOCK.len(), 22, "Brave Default Adblock Filters: 22 sources");
    let odd = blocker::FilterSettings { enabled: vec!["easyprivacy".into(), "nope".into(), "easylist".into()], interval_days: 3, ..d.clone() }.normalized();
    assert_eq!(odd.enabled, vec!["easylist".to_string(), "easyprivacy".to_string()]);
    assert_eq!(odd.interval_days, 1);
    // A file without settings is the default; a choice from before gets Brave's lists added once.
    let old: blocker::FilterSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.normalized(), d);
    let v1: blocker::FilterSettings = serde_json::from_str(r#"{"enabled":["easylist","easyprivacy","indianlist"]}"#).unwrap();
    let v1 = v1.normalized();
    assert!(v1.is_on("indianlist") && blocker::BRAVE_DEFAULT_IDS.iter().all(|id| v1.is_on(id)));
    assert_eq!(v1.effective().iter().filter(|id| **id == "easylist" || **id == "easyprivacy").count(), 0, "contained in Brave's lists");
    let none: blocker::FilterSettings = serde_json::from_str(r#"{"enabled":[]}"#).unwrap();
    assert!(none.normalized().enabled.is_empty(), "no lists chosen stays no lists");
    let later = blocker::FilterSettings { enabled: vec!["easylist".into()], catalog_rev: blocker::CATALOG_REV, ..d.clone() }.normalized();
    assert_eq!(later.enabled, vec!["easylist".to_string()], "added only once");
}

#[test]
fn filter_downloads_must_look_like_lists() {
    let list: String = (0..30).map(|i| format!("||ads{}.example^\n", i)).collect();
    assert!(blocker::looks_like_list(&format!("! Title: uBlock filters\n{}", list)));
    assert!(!blocker::looks_like_list(&format!("<!DOCTYPE html><html>{}", list)));
    assert!(!blocker::looks_like_list("! only comments\n! here\n"));
}

#[test]
fn picker_rules_are_host_scoped_and_safe() {
    assert_eq!(blocker::picker_rule("www.News.example", "div.promo > a").as_deref(), Some("news.example##div.promo > a"));
    assert!(blocker::picker_rule("news.example", "div{x}").is_none());
    assert!(blocker::picker_rule("news.example", "a\n||evil^").is_none());
    assert!(blocker::picker_rule("news.example", "+js(abort)").is_none());
    assert!(blocker::picker_rule("news.example", "x##y").is_none());
    assert!(blocker::picker_rule("", ".ad").is_none());
    assert!(blocker::picker_rule("bad host", ".ad").is_none());
    assert!(blocker::picker_rule("localhost", ".ad").is_none());
}

#[test]
fn my_filters_are_cleaned_validated_and_compiled() {
    let text = "! mine\r\n||ads.example^   \r\nnews.example##.promo\r\n\r\n\r\n";
    assert_eq!(blocker::clean_user_text(text), "! mine\n||ads.example^\nnews.example##.promo\n");
    assert_eq!(blocker::clean_user_text("  \n \n"), "");
    assert_eq!(blocker::rule_lines(text).count(), 2);
    let bad = blocker::invalid_rules("||ok.example^\nexample.com##\n! c\n");
    assert_eq!(bad.len(), 1);
    assert_eq!(bad[0].0, 2);
    let (engine, _) = blocker::build_engine(&[blocker::clean_user_text(text)]);
    let req = adblock::request::Request::new("https://ads.example/x.js", "https://site.example/", "script", "GET").unwrap();
    assert!(engine.check_network_request(&req).should_block());
    let engine = blocker::Engines { fpp: engine, rest: blocker::build_engine(&[]).0, disguised: Default::default() };
    assert!(engine.cosmetic("https://news.example/a", &[], &[], true).css.contains(".promo{display:none !important}"));
}

#[test]
fn element_picker_is_wired_safely() {
    let guard = include_str!("../assets/js/content_guard.js");
    let main = app_source();
    assert!(guard.contains("entry('Picker'"));
    assert!(guard.contains("if (!e.isTrusted) return;"), "page script cannot click for the user");
    assert!(main.contains("if !pending_picks.remove(&tab_id)"), "PICK_FILTER only after the user started the picker");
    assert!(main.contains("blocker::picker_rule(&host, &sel)"), "rule host comes from the tab, not the page");
}

#[test]
fn tab_strip_follows_safari() {
    let ui = include_str!("../src/ui_chrome.rs");
    let main = app_source();
    assert!(main.contains("add_FaviconChanged") && main.contains("favicon: FAVICONS.with"), "site icons reach the strip");
    assert!(ui.contains("function lockTabWidths()") && ui.contains("bar.addEventListener('mouseleave', unlockTabWidths)"));
    assert!(ui.contains("overflow-x: auto; overflow-y: hidden;"), "many tabs scroll instead of being cut off");
    assert!(ui.contains("function revealActiveTab("));
}

#[test]
fn tab_switch_keeps_the_previous_page_until_the_next_has_drawn() {
    let main = app_source();
    assert!(main.contains("static TAB_WARM_PREV") && main.contains("AppEvent::RaiseTab(aid)"));
    // While waiting, the page on screen is in front of its replacement; afterwards the order flips.
    assert!(main.contains("if wait_home || wait_page {\n            // The page on screen stays in front until its replacement has drawn.\n            order.extend(prev);\n            order.extend(cur);"));
    // New Tab: the page stays in front until the New Tab page has drawn, and the New Tab page over the next page.
    assert!(main.contains("let wait_home = single") && main.contains("let wait_leave_home = single"));
    assert!(main.contains("window.__holdHome && window.__holdHome(90)"));
    // Popovers: the current page, not the kept previous one, is the page directly behind the toolbar view.
    assert!(main.contains("order.extend(cur);\n            order.extend(prev);"));
}

#[test]
fn lists_animate_by_stable_keys() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("function motionPlay(box)") && ui.contains("const MOTION_LISTS"));
    for k in ["data-k=\"dl${d.id}\"", "data-k=\"pw${c.id}\""] {
        assert!(ui.contains(k), "{k}");
    }
    assert!(ui.contains("flex: 0 1 240px"), "tabs share width; New Tab button follows the last tab");
}

// ---------------------------------------------------------------- v2.33.0

#[test]
fn extension_manifest_paths_cannot_leave_the_extension_folder() {
    let root = std::env::temp_dir().join(format!("shunno_ext_{}", std::process::id()));
    let ext = root.join("ext");
    std::fs::create_dir_all(ext.join("icons")).unwrap();
    std::fs::write(ext.join("icons/a.png"), b"\x89PNG....").unwrap();
    std::fs::write(root.join("outside.png"), b"\x89PNG....").unwrap();
    // Plain relative paths (with a leading slash, as manifests write them) resolve inside the folder.
    assert!(extensions::safe_join(&ext, "icons/a.png").is_some());
    assert!(extensions::safe_join(&ext, "/icons/a.png").is_some());
    // Windows: a backslash, a drive letter and a network share all replace the base of Path::join.
    for bad in ["\\icons\\a.png", "C:\\Windows\\a.png", "C:a.png", "\\\\host\\share\\a.png", "//host/share/a.png", "icons\\..\\..\\outside.png", "../outside.png", "icons/../../outside.png", "", "/", "a\0.png"] {
        assert!(extensions::safe_join(&ext, bad).is_none(), "{bad:?} must be refused");
    }
    // A name that is not a file in the folder (or is a link out of it) is not returned either.
    assert!(extensions::safe_join(&ext, "icons/missing.png").is_none());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn extension_locale_must_be_one_plain_name() {
    let src = include_str!("../src/extensions.rs");
    assert!(src.contains("b.is_ascii_alphanumeric() || b == b'_' || b == b'-'"), "default_locale is validated before it is joined");
    assert!(src.contains("f.take(FILE_LIMIT + 1).read_to_end"), "the archive is read with a cap, not whole");
    assert!(src.contains("more than 10,000 files"), "entry count is capped");
}

#[test]
fn extension_installs_do_not_block_the_window_or_share_a_file() {
    let main = app_source();
    assert!(main.contains("rt_handle.spawn_blocking(move ||"), "local install runs off the window's thread");
    assert!(main.contains("tokio::task::spawn_blocking(move || extensions::unpack_store("), "store install unpacks off the async workers");
    assert!(!main.contains(".download-"), "a store package is unpacked from memory: no file two installs could share");
    assert!(!main.contains("format!(\"{id}.crx\"));\n                                let _ = fs::create_dir_all"), "no shared fixed .crx file in the extensions folder");
    assert!(main.contains("url.starts_with(\"chrome-extension://\")"), "extension pages get no page script (IPC token)");
    assert!(main.contains("pending_picks.remove(&tab_id);\n"), "a picker does not outlive the page");
}

#[test]
fn blocker_updates_are_serialized_and_capped_while_streaming() {
    let src = include_str!("../src/blocker.rs");
    assert!(src.contains("refresh_gate: tokio::sync::Mutex<()>"), "one download round at a time");
    assert!(src.contains("fn update_settings("), "settings changes go through one lock");
    assert!(!src.contains("save_settings(&on_disk)"), "last_update is not a separate read modify write");
    assert!(src.contains("resp.chunk().await"), "list size is checked while streaming");
    assert!(!src.contains("resp.bytes().await"), "no unbounded body read");
}

#[test]
fn toolbar_view_is_clipped_not_resized() {
    let main = app_source();
    // The view keeps its full size; opening New Tab, Menu or Downloads changes only what shows.
    assert!(main.contains("size: LogicalSize::new(inner_w, inner_h).into(),\n        });\n        clip_chrome_view(window, chrome_h, rail_w);"));
    assert!(main.contains("fn stack_views("), "one stacking function: pages behind, toolbar view on top");
    assert!(!main.contains("fn bring_active_tab_above_chrome"), "the toolbar view is never put under a page");
    assert!(main.contains("clip_h: i32"));
    assert!(main.contains("CreateRectRgn(0, 0, 32000, if b.clip_h > 0 { b.clip_h } else { 32000 })"));
    // New Tab (when not waiting for the page to be replaced) shows the whole view.
    assert!(main.contains("overlay_active || (is_home && !wait_home) || wait_leave_home"));
}

#[test]
fn tab_switching_state_belongs_to_each_window() {
    let main = app_source();
    assert!(main.contains("fn swap_tab_flow(new: TabFlow) -> TabFlow"));
    assert!(main.contains("p.tab_flow = swap_tab_flow(std::mem::take(&mut p.tab_flow));"), "swap_window! swaps it with the window");
    assert!(main.contains("tab_flow: TabFlow::default(),"), "a new window starts clean");
}

#[test]
fn chrome_style_tab_strip_and_bookmark_button() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(!ui.contains("#tabs-container.crowded .tab.active { min-width"), "no wide current tab beside icon only ones");
    assert!(ui.contains(".tab.active { min-width: 56px; }"));
    assert!(ui.contains("transition: flex-basis 0.26s var(--ease-fluid);"), "the strip's width follows its tabs");
    assert!(ui.contains("knownTabIds.add(idStr);\n        sizeTabStrip();"), "a new tab sizes the strip at once");
    // Bookmark sits in the right group, directly before Downloads.
    let right = ui.find("<div class=\"nav-group right\">").unwrap();
    let bm = ui.find("id=\"btn-bookmark\"").unwrap();
    let dl = ui.find("id=\"btn-downloads\"").unwrap();
    assert!(right < bm && bm < dl, "bookmark button is beside the Downloads button");
    assert!(ui[bm - 40..bm].contains("class=\"tb\""));
}

#[test]
fn page_script_is_minified_in_step_with_its_source() {
    let src = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/js/content_guard.js")).unwrap();
    let min = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/js/content_guard.min.js")).unwrap();
    let mut h: u64 = 0xcbf29ce484222325;
    for b in &src {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let want = format!("/*src:{h:016x}*/");
    assert!(min.starts_with(&want), "content_guard.min.js is stale: run scripts/minify_js.sh");
    assert!(min.len() < src.len() * 7 / 10, "minified copy is meaningfully smaller");
    assert!(app_source().contains("assets/js/content_guard.min.js"));
    for p in ["__SHUNNO_IPC_TOKEN__", "__SHUNNO_POLICY_TABLE__", "__SHUNNO_FP_SESSION__"] {
        assert_eq!(min.matches(p).count(), 1, "{p} survives minification exactly once");
    }
}

#[test]
fn unmeasured_speed_settings_stay_out() {
    // Nothing here is claimed faster without a measurement on a real machine; the build is tuned for size.
    let cargo = include_str!("../Cargo.toml");
    assert!(cargo.contains("opt-level = \"z\"") && cargo.contains("lto = true") && cargo.contains("panic = \"abort\""));
    let a = state::browser_args(false);
    assert_eq!(a.matches("--disable-features=").count(), 1);
    assert!(!a.contains("RendererCodeIntegrity") && !a.contains("--enable-gpu-rasterization") && !a.contains("--enable-zero-copy"));
    let main = app_source();
    assert!(!main.contains("THREAD_PRIORITY_BELOW_NORMAL") && !main.contains(".worker_threads("));
    let d = include_str!("../src/downloader.rs");
    assert!(!d.contains("BlockWriter"));
}

#[test]
fn bookmark_popup_hangs_from_its_button() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("#ask-scrim.anchored"));
    assert!(ui.contains("getElementById('btn-bookmark')") && ui.contains("scrimEl.classList.add('anchored')"));
    assert!(ui.contains("scrim.classList.remove('anchored')"));
}

#[test]
fn many_tabs_do_not_cost_window_calls_on_every_layout() {
    let m = app_source();
    assert!(m.contains("static TAB_APPLIED"), "per tab view state is remembered");
    assert!(m.contains("A hidden tab is only hidden, once"));
    assert!(m.contains("SetWindowRgn(HWND(host as *mut _), Some(all), false)"), "no forced repaint of the exposed area");
    assert!(!m.contains("InvalidateRect(Some(HWND(main_hwnd as *mut _)), None, false)"), "no whole window repaint on region change");
}

#[test]
fn maximize_button_fades_on_the_pages_frame_clock() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("function easeFluid(") && ui.contains("function fadeMaxButton(from, to, ms)"));
    assert!(ui.contains("requestAnimationFrame(step)"));
    assert!(!ui.contains("sendMaxButton(to, ms)"), "no timer run fade started from the window");
}

#[test]
fn top_left_icon_opens_tab_search_and_new_tab_marks_are_grey() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("id=\"btn-tabsearch\" onclick=\"toggleDrawer('tabsearch', this)\""));
    assert!(ui.contains("id=\"panel-tabsearch\"") && ui.contains("send('CLOSED_TABS_GET')"));
    assert!(ui.contains("'REOPEN_CLOSED_TAB:' + x.n") && ui.contains("'SWITCH_TAB:' + x.i"));
    assert!(ui.contains(".tab .shunno-mark svg { filter: grayscale(1)"));
    assert!(!ui.contains("body:has(#home-canvas.active) .brand-emblem svg"), "the corner icon keeps its colour");
    let m = app_source();
    assert!(m.contains("cmd == \"CLOSED_TABS_GET\"") && m.contains("strip_prefix(\"REOPEN_CLOSED_TAB:\")"));
    assert!(m.contains("closed_tabs.remove(closed_tabs.len() - 1 - sel)"), "index counts from the newest");
}

#[test]
fn closing_the_last_tab_stretches_the_others_at_once() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("if (pos !== live.length - 1 && !vtOn) lockTabWidths();"));
    assert!(ui.contains("next.classList.add('active')"));
}

#[test]
fn download_pill_menu_fits_the_window_and_closes_on_second_click() {
    let js = include_str!("../assets/js/content_guard.js");
    assert!(!js.contains("basket") && !js.contains("Drop Link"), "the Drop Link basket is gone");
    assert!(js.contains("A second click on the open button closes the list."));
    assert!(js.contains("menu.style.maxWidth = Math.min(280") && js.contains("pillTop - mr.height - 6"));
    assert!(!app_source().contains("__SHUNNO_BASKET__"));
}

#[test]
fn no_connection_replaces_the_edge_error_page() {
    let m = app_source();
    assert!(m.contains("add_NavigationCompleted") && m.contains("COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED"));
    assert!(m.contains("assets/js/offline_page.js"));
    // certificate and other errors keep the built in warning page
    assert!(!m.contains("SetIsBuiltInErrorPageEnabled"));
    let page = include_str!("../assets/js/offline_page.js");
    assert!(page.contains("You are offline") && !page.to_lowercase().contains("edge"));
}

#[test]
fn reload_sits_beside_forward_and_toolbar_glyphs_match() {
    let ui = include_str!("../src/ui_chrome.rs");
    let fwd = ui.find("send('FORWARD')").unwrap();
    let rel = ui.find("id=\"btn-reload\"").unwrap();
    let field = ui.find("class=\"firefox-capsule\"").unwrap();
    assert!(fwd < rel && rel < field, "Reload follows Forward, before the address field");
    assert!(ui.contains("<button class=\"tb\" id=\"btn-reload\""));
    assert!(ui.contains("#btn-downloads > svg { width: 19px; height: 19px; }"));
}

#[test]
fn narrow_window_keeps_every_toolbar_button_on_screen() {
    let main = app_source();
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(main.contains("const MIN_WINDOW_W: f64 = 420.0;"));
    assert!(main.matches("with_min_inner_size(LogicalSize::new(MIN_WINDOW_W, MIN_WINDOW_H))").count() >= 2);
    // No floor above the real window size: it pushed the toolbar view past the window edge.
    assert!(!main.contains("size.width.max(400.0)"));
    assert!(main.contains("let w = size.width.max(1.0);"));
    assert!(ui.contains("@media (max-width: 760px)"));
    assert!(ui.contains("grid-template-columns: auto minmax(0, 1fr) auto;"));
}

#[test]
fn download_cookies_never_reach_disk_as_plain_text() {
    let d = include_str!("../src/downloader.rs");
    assert!(d.contains("#[serde(default, with = \"sealed_cookie\")]"));
    assert!(d.contains("seal_secret") && d.contains("unseal_secret"));
    // Sealing failure stores nothing; it never falls back to the plain value.
    assert!(d.contains("None => s.serialize_none()"));
    // A finished download drops its cookie, in the engine and the browser native path.
    assert!(d.matches("t.cookie = None;").count() >= 2);
    let p = include_str!("../src/passwords.rs");
    assert!(p.contains("CryptProtectData") && p.contains("COOKIE_ENTROPY"));
}

#[test]
fn the_profile_feature_is_removed() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(!ui.contains("id=\"profile-btn\"") && !ui.contains("profile-avatar"));
    assert!(!ui.contains("panel-profiles") && !ui.contains("PROFILE_NEW") && !ui.contains("profileForm"), "the profile feature is gone from the UI");
    let main = app_source();
    assert!(!main.contains("PROFILE_NEW:") && !main.contains("PROFILE_DELETE:"), "and from the command handlers");
}

#[test]
fn download_popovers_are_compact() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("width: 340px; max-width: calc(100vw - 24px); max-height: calc(100vh - 100px);"), "every panel 340 px");
    let js = include_str!("../assets/js/content_guard.js");
    assert!(js.contains("max-width: 280px;") && js.contains("Math.min(280, Math.max(120, vw - 16))"));
}

#[test]
fn spaces_are_gone() {
    let ui = include_str!("../src/ui_chrome.rs");
    let main = app_source();
    let st = include_str!("../src/state.rs");
    for needle in ["space-pill", "panel-spaces", "SPACE_NEW", "SPACE_SWITCH", "TAB_TO_SPACE", "spaceForm", "renderSpaces"] {
        assert!(!ui.contains(needle) && !main.contains(needle), "{needle} is still there");
    }
    assert!(!main.contains("SPACES.with") && !main.contains("fn tab_space"));
    assert!(!st.contains("struct SpacesFile") && !st.contains("spaces.json"));
}

#[test]
fn layout_cache_is_dropped_when_the_scale_factor_changes() {
    let main = app_source();
    assert!(main.contains("LAST_SCALE.with(|c| c.replace(scale)) != scale"));
    assert!(main.contains("TAB_APPLIED.with(|m| m.borrow_mut().clear());"));
}

#[test]
fn a_question_sheet_never_inherits_the_anchored_popover_state() {
    // Regression: the bookmark popover sets `anchored` on the shared scrim; a confirm opened after it
    // (Clear History) kept that class and was drawn clipped in the top left corner.
    let ui = include_str!("../src/ui_chrome.rs");
    let ask = ui.split("function askSheet(o)").nth(1).expect("askSheet").split("function askClose").next().unwrap();
    assert!(ask.contains("scrim.classList.remove('anchored')"));
    // Plain questions are Apple style alerts: centred text and equal width buttons.
    assert!(ui.contains("#ask-card.alert { width: 280px; text-align: center;"));
    assert!(ui.contains("#ask-card.alert .ask-btns button { flex: 1 1 0;"));
}

#[test]
fn the_bookmark_popover_always_hangs_from_the_toolbar() {
    // Same anchor for Add, Edit and Add to Favorites: the bookmark button, else the address field.
    let ui = include_str!("../src/ui_chrome.rs");
    let sheet = ui.split("function bookmarkSheet(o)").nth(1).expect("bookmarkSheet").split("const sel = card.querySelector('#bm-folder')").next().unwrap();
    assert!(sheet.contains("document.getElementById('url-input')"), "falls back to the address field when the button is hidden");
    assert!(!sheet.contains("!o.askUrl) {"), "no case is left to open centred");
}

#[test]
fn helper_downloads_are_read_with_a_size_cap() {
    let d = include_str!("../src/downloader.rs");
    let f = d.split("async fn fetch_bytes").nth(1).expect("fetch_bytes").split("const MAX_HELPER_DOWNLOAD").next().unwrap();
    assert!(f.contains("resp.chunk()") && !f.contains("resp.bytes()"), "streamed, not read whole");
    assert!(d.contains("const MAX_HELPER_DOWNLOAD: u64 = 400_000_000;"));
}

#[test]
fn arc_for_windows_profile_is_found_by_package_prefix() {
    let base = std::env::temp_dir().join(format!("shunno_arc_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let ud = base.join("Packages").join("TheBrowserCompany.Arc_ttt1ap7aakyb4").join("LocalCache").join("Local").join("Arc").join("User Data");
    std::fs::create_dir_all(&ud).unwrap();
    std::fs::create_dir_all(base.join("Packages").join("Other.App_xyz")).unwrap();
    assert_eq!(importer::arc_user_data(&base), Some(ud));
    // Not installed: nothing is offered.
    let empty = base.join("none");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(importer::arc_user_data(&empty), None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_menu_is_short_and_settings_has_sections() {
    let ui = include_str!("../src/ui_chrome.rs");
    let menu = ui.split("<div id=\"panel-controls\"").nth(1).expect("menu").split("<!-- Panel A2").next().unwrap();
    let settings = ui.split("<div id=\"panel-settings\"").nth(1).expect("settings").split("<!-- Panel B").next().unwrap();
    // The menu holds actions; switches live in Settings.
    assert!(!menu.contains("TOGGLE_GLOBAL") && !menu.contains("class=\"switch"));
    for id in ["btn-split-toggle", "menu-speed-btn", "btn-update-filters", "menu-update"] {
        assert!(menu.contains(&format!("id=\"{id}\"")), "{id} in the menu");
    }
    // Every sidebar entry has its section, and the other way round.
    let nav: Vec<&str> = settings.split("data-s=\"").skip(1).map(|x| x.split('"').next().unwrap()).collect();
    let sections: Vec<&str> = settings.split("id=\"ss-").skip(1).map(|x| x.split('"').next().unwrap()).collect();
    assert_eq!(nav, sections);
    assert_eq!(nav.len(), 14);
    assert!(nav.contains(&"blocker") && !ui.contains("panel-blocker") && !ui.contains("toggleDrawer('blocker'"), "one place for the blocker");
    // Passwords, Site Permissions and the download settings live in Settings only.
    for id in ["pw-list", "pw-search", "pw-status", "perm-list", "btn-dl-dir", "dl-threads-select", "max-conc-select", "speed-limit-select", "on-complete-select",
        "btn-ffmpeg-setup", "btn-ytdlp-setup", "mux-video-input"] {
        assert_eq!((settings.matches(&format!("id=\"{id}\"")).count(), ui.matches(&format!("id=\"{id}\"")).count()), (1, 1), "{id} once, in settings");
    }
    assert!(!ui.contains("panel-passwords") && !ui.contains("panel-permissions") && !ui.contains("toggleDrawer('p"));
    // The saved number of connections is what every download uses.
    let main_rs = app_source();
    assert!(main_rs.contains("strip_prefix(\"SET_DEFAULT_THREADS:\")") && ui.contains("onchange=\"send('SET_DEFAULT_THREADS:' + this.value)\""));
    assert!(!ui.contains("ENQUEUE_DL:16") && !main_rs.contains("val.get(\"threads\")"));
    // Every surface has the corner of the browser window, which is 16 px.
    assert!(ui.contains("--win-r: 16px;") && window_shape::RADIUS == 16.0 && ui.matches("border-radius: var(--win-r)").count() >= 18);
    // It can be moved, stays inside the window and below the tab strip.
    assert!(settings.contains("id=\"st-bar\"") && ui.contains("SETTINGS_TOP = 42") && ui.contains("grip.setPointerCapture(e.pointerId)"));
    // Handlers and renderers look these up by id.
    for id in ["theme-seg", "auto-archive-select", "menu-note", "force-dark-note", "version-badge", "btn-update", "site-toggles-grid",
        "search-engines-list", "userscripts-list", "menu-keys", "dns-grid", "btn-clear-site-data", "btn-reset-settings"] {
        assert_eq!(settings.matches(&format!("id=\"{id}\"")).count(), 1, "{id} once in settings");
    }
    // Every switch key the interface sends is one the native side handles.
    let main = app_source();
    let rows = ui.split("switchRows('sg-general'").nth(1).unwrap().split("renderDns(state);").next().unwrap();
    let keys: Vec<&str> = rows.split("\n      ['").skip(1).map(|x| x.split('\'').next().unwrap()).collect();
    assert_eq!(keys.len(), 16, "no switch lost in the redesign: {keys:?}");
    for k in keys {
        assert!(main.contains(&format!("\"{k}\" =>")) || main.contains(&format!("gkey == \"{k}\"")), "{k} handled");
    }
}

#[test]
fn encrypted_dns_settings_are_written_safely() {
    use secure_dns::*;
    for (id, t) in PROVIDERS {
        assert_eq!(template(id, "").as_deref(), Some(*t));
        assert_eq!(valid_custom(t).as_deref(), Some(*t), "{id}");
    }
    assert_eq!(template("system", "https://x.example/dns-query"), None);
    assert_eq!(template("nonsense", ""), None);
    assert_eq!(template("custom", " https://x.example/dns-query ").as_deref(), Some("https://x.example/dns-query"));
    for bad in ["", "http://x.example/dns-query", "x.example", "https://u:p@x.example/", "https://a.example/ https://b.example/", "https://x.example/{x}", "https://x.example/\"", "https://x.example/#a"] {
        assert_eq!(valid_custom(bad), None, "{bad}");
    }
    // Other values in the engine's file are kept; nothing is written when nothing changes.
    let on = updated_local_state(Some(r#"{"os_crypt":{"k":"v"}}"#), Some("https://x.example/q")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&on).unwrap();
    assert_eq!(v["os_crypt"]["k"], "v");
    assert_eq!(v["dns_over_https"], serde_json::json!({"mode": "secure", "templates": "https://x.example/q"}));
    assert_eq!(updated_local_state(Some(&on), Some("https://x.example/q")), None);
    let off: serde_json::Value = serde_json::from_str(&updated_local_state(Some(&on), None).unwrap()).unwrap();
    assert!(off.get("dns_over_https").is_none() && off["os_crypt"]["k"] == "v");
    assert_eq!(updated_local_state(Some("{}"), None), None);
    assert_eq!(updated_local_state(Some("not json"), Some("https://x.example/q")), None, "a damaged file is left alone");
    assert!(updated_local_state(None, Some("https://x.example/q")).is_some(), "first start");
    // Written before the engine starts.
    let main = app_source();
    assert!(main.find("secure_dns::apply(").unwrap() < main.find("with_html(ui_chrome::chrome_html())").unwrap());
    let old: GlobalSettings = serde_json::from_value({
        let mut v = serde_json::to_value(GlobalSettings::default()).unwrap();
        v.as_object_mut().unwrap().remove("dns_provider");
        v.as_object_mut().unwrap().remove("dns_custom");
        v
    }).unwrap();
    assert_eq!(old.dns_provider, "system", "settings from before v2.50 still load");
}

#[test]
fn scriptlets_get_the_globals_ublock_expects() {
    // v2.49.6 and v2.49.7: `scriptletGlobals` was missing, so request-blocking scriptlets threw.
    let p = scriptlets::page_script("example.com", "x();", "").unwrap();
    assert!(p.find("const scriptletGlobals").unwrap() < p.find("x();").unwrap());
}

#[test]
fn page_rules_are_sent_once_and_generichide_covers_both_engines() {
    let fpp = "example.com##.own\n##.ad-box\nother.org##.own2\n@@||other.org^$generichide".to_string();
    let rest = "##.cookie-box".to_string();
    let (e, _) = blocker::Engines::build(&[(fpp, true)], &[(rest, false)]);
    let cls = vec!["ad-box".to_string(), "cookie-box".to_string()];
    let first = e.cosmetic("https://example.com/", &[], &[], true);
    assert!(first.css.contains(".own{") && first.generic);
    let later = e.cosmetic("https://example.com/", &cls, &[], false);
    assert!(later.css.contains(".ad-box{") && later.css.contains(".cookie-box{") && !later.css.contains(".own{"));
    let off = e.cosmetic("https://other.org/", &cls, &[], false);
    assert!(!off.generic && off.css.is_empty(), "{}", off.css);
}

#[test]
fn bang_shortcuts_resolve_locally() {
    let cfg = GlobalSettings::default();
    assert_eq!(sanitize_url("!yt rust cats", &cfg), "https://www.youtube.com/results?search_query=rust+cats");
    assert_eq!(sanitize_url("rust cats !yt", &cfg), "https://www.youtube.com/results?search_query=rust+cats");
    assert_eq!(sanitize_url("!GH tao wry", &cfg), "https://github.com/search?q=tao+wry");
    assert_eq!(sanitize_url("!w রবীন্দ্রনাথ", &cfg), "https://en.wikipedia.org/w/index.php?search=%E0%A6%B0%E0%A6%AC%E0%A7%80%E0%A6%A8%E0%A7%8D%E0%A6%A6%E0%A7%8D%E0%A6%B0%E0%A6%A8%E0%A6%BE%E0%A6%A5");
    // A bang alone opens the site.
    assert_eq!(sanitize_url("!gh", &cfg), "https://github.com/");
    // The query is encoded: it cannot add parameters or change the host.
    assert_eq!(sanitize_url("!yt a&b=c#x", &cfg), "https://www.youtube.com/results?search_query=a%26b%3Dc%23x");
    // Unknown bangs, a bang in the middle and a bare "!" are ordinary searches, as before.
    assert!(sanitize_url("!nosuchbang hello", &cfg).starts_with("https://duckduckgo.com/?q="));
    assert!(sanitize_url("hello !yt world", &cfg).starts_with("https://duckduckgo.com/?q="));
    assert!(sanitize_url("!", &cfg).starts_with("https://duckduckgo.com/?q="));
    // Addresses are untouched.
    assert_eq!(sanitize_url("example.com", &cfg), "https://example.com/");
    assert_eq!(sanitize_url("https://example.com/a!yt", &cfg), "https://example.com/a!yt");
    // Every entry is well formed and https only.
    for (b, search, home) in sanitizer::BANGS {
        assert!(search.starts_with("https://") && search.contains("%s") && home.starts_with("https://"), "{b}");
        assert!(b.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()), "{b}");
    }
}

#[test]
fn the_exe_icon_resource_is_png_frames_of_the_brand_colour() {
    // Explorer's black EXE icon: the resource now carries PNG frames only (no legacy DIB plus AND mask).
    let ico = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/app_res.ico")).unwrap();
    assert_eq!(&ico[..4], &[0, 0, 1, 0]);
    let n = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut sizes = Vec::new();
    for i in 0..n {
        let e = &ico[6 + i * 16..22 + i * 16];
        let len = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let off = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        assert_eq!(&ico[off..off + 8], b"\x89PNG\r\n\x1a\n", "frame {i} is PNG");
        assert!(off + len <= ico.len());
        sizes.push(if e[0] == 0 { 256 } else { e[0] as u32 });
    }
    for need in [16u32, 20, 24, 32, 48, 256] {
        assert!(sizes.contains(&need), "{need} px frame present");
    }
    let build = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs")).unwrap();
    assert!(build.contains("set_icon(\"assets/app_res.ico\")"));
}

#[test]
fn ctrl_wheel_zoom_is_enabled_and_menu_rows_stay_on_one_line() {
    // wry's default switches WebView2 Ctrl+wheel and pinch zoom off.
    let main = app_source();
    let tab = main.split("fn create_tab_webview(").nth(1).unwrap().split("fn ").next().unwrap();
    assert!(tab.contains(".with_hotkeys_zoom(true)"));
    assert!(main.contains("AppEvent::TabZoomChanged(tab_id, z)"), "the change is read back");
}

#[test]
fn scriptlet_rules_produce_page_code() {
    let rules = "example.com##+js(set, ads.enabled, false)\nexample.com##+js(aopr, adblockDetector)\n\
example.com##+js(json-prune, adPlacements)\nexample.com##+js(nostif, adblock, 2000)\n\
example.com##+js(trusted-set-cookie, a, b)\nother.org##+js(set, x, true)";
    let (mut engine, _) = blocker::build_engine(&[rules.to_string()]);
    // Without resources adblock-rust produces nothing for these rules (Shunno before v2.45).
    assert!(blocker::scriptlet_code_for(&engine, "https://example.com/").is_empty());
    engine.use_resources(scriptlets::resources());
    let code = blocker::scriptlet_code_for(&engine, "https://example.com/page");
    assert!(code.contains("shunnoSetConstant(\"ads.enabled\", \"false\")"), "{code}");
    assert!(code.contains("shunnoAbortOnRead(\"adblockDetector\")"));
    assert!(code.contains("shunnoJsonPrune(\"adPlacements\")"));
    assert!(code.contains("shunnoNoTimeout(\"adblock\", \"2000\")"));
    assert_eq!(code.matches("function shunnoPat(").count(), 1, "helpers emitted once");
    assert!(!code.contains("set-cookie") && !code.contains("\"x\""), "trusted and other-site rules ignored");
    assert!(blocker::scriptlet_code_for(&engine, "https://unrelated.net/").is_empty());
    // Wrapped per site (tests/page/run.py runs the wrapper). Frames get the rules of their own site:
    // a video embedded in another page needs YouTube's.
    let page = scriptlets::page_script("example.com", &code, "").unwrap();
    assert!(page.contains("\"example.com\"") && !page.contains("__HOST__") && !page.contains("__CODE__"));
    let main = app_source();
    assert!(main.contains("add_FrameNavigationStarting("));
    // Installing takes WebView2 5 to 80 ms, and a page that comes first runs without them. So whatever
    // Shunno opens waits for them, a frame's request does, and a link says where it leads when the
    // button goes down.
    assert_eq!(main.matches(".Navigate(").count(), 2, "open_page and a new tab's first page");
    for waits in ["Then::Open(u) => with_scriptlets(", "with_scriptlets(&core2.clone(), tab_id, &url, move || {", "strip_prefix(\"PREPARE:\")", "hold_frame(&args, tab_id, &uri);"] {
        assert!(main.contains(waits), "{waits}");
    }
    let nav = main.split("cmd.strip_prefix(\"NAV:\")").nth(1).unwrap().split("NAV_NEW_TAB").next().unwrap();
    assert!(nav.contains("open_page(wv, tab.id, &clean);"));
    // A short address is only the way to the site.
    assert_eq!(scriptlets::leads_to("youtu.be"), "www.youtube.com");
    assert_eq!(scriptlets::leads_to("example.com"), "example.com");
    assert!(scriptlets::page_script("example.com", "  ", "").is_none());
    for n in ["set.js", "aopr.js", "acis.js", "nostif.js", "nano-stb.js", "rmnt.js", "jpfr.js", "aeld.js", "nowoif.js"] {
        assert!(scriptlets::names().contains(&n), "{n}");
    }
    assert!(scriptlets::all_source().starts_with("function shunnoPat("));
}

#[test]
fn annoyance_list_replaces_its_parts_and_updates_follow_list_expiry() {
    let mut s = blocker::FilterSettings::default();
    assert_eq!(s.interval_days, 1);
    s.enabled = vec!["easylist".into(), "cookies".into(), "social".into(), "annoyance".into()];
    assert_eq!(s.effective(), vec!["easylist", "annoyance"]);
    assert_eq!(blocker::included_in(&s, "cookies"), Some("annoyance"));
    s.enabled = vec!["cookies".into(), "social".into()];
    assert_eq!(s.effective(), vec!["cookies", "social"], "without the Annoyance list both stay");
    assert_eq!(blocker::included_in(&s, "social"), None);
}

#[test]
fn shortcuts_replace_menu_buttons() {
    let main = app_source();
    assert!(main.contains("(0x53, false) => \"save-page\""));
    assert!(main.contains("(0x53, true) => \"sleep-tabs\""));
    let ui = include_str!("../src/ui_chrome.rs");
    let menu = ui.split("<div id=\"panel-controls\"").nth(1).unwrap().split("<!-- Panel B").next().unwrap();
    for gone in ["ZOOM_OUT", "ZOOM_IN", "'find'", "SAVE_OFFLINE_HTML", "SLEEP_INACTIVE_TABS", "CAPTURE_SCREENSHOT", "READER_MODE"] {
        assert!(!menu.contains(gone), "{gone} left in the menu");
    }
    assert!(menu.contains("id=\"menu-keys\""));
    assert!(ui.contains("case 'save-page': send('SAVE_OFFLINE_HTML')") && ui.contains("case 'sleep-tabs': send('SLEEP_INACTIVE_TABS')"));
    assert!(ui.contains("width: 26px; height: 26px; border-radius: 50%;"), "round engine button");
    assert!(ui.contains(".se-txt { flex: 1 1 auto; min-width: 0; overflow: hidden; white-space: nowrap;"));
}

#[test]
fn youtube_ads_are_left_to_the_lists_alone() {
    // As in Brave. Two things acting at once is what YouTube looks for, and a page script that
    // changes the page's own functions is easy to notice (what the script does instead is tested in
    // a real browser: tests/page/run.py).
    let g = include_str!("../assets/js/content_guard.js");
    for gone in ["adPlacements", "ytInitialPlayerResponse", "ad-showing", "ytp-ad-skip", "playbackRate", "window.fetch =", "XMLHttpRequest", "history.pushState", "JSON.parse =", "JSON.stringify =", "adsbygoogle"] {
        assert!(!g.contains(gone), "{gone}");
    }
    // The page's cookies are never read for anything but clearing them.
    assert_eq!(g.matches("document.cookie").count(), g.split("entry('ClearSiteStorage'").nth(1).unwrap().split("\n  });").next().unwrap().matches("document.cookie").count());
    let main = app_source();
    assert!(main.contains("with_scriptlets(&sender, tab_id, &uri, || {});"));
    assert!(!include_str!("../src/ui_chrome.rs").contains("Skip YouTube ads"), "a switch for something that is gone");
}

#[test]
fn page_cannot_set_the_tab_address() {
    // META: the address comes from WebView2, never from the page's message.
    let main = app_source();
    let meta = main.split("strip_prefix(\"META:\")").nth(1).unwrap().split("push_chrome_state(").next().unwrap();
    assert!(meta.contains("state::note_visit(&mut history, &from, &title") && !meta.contains("tab.url ="));
    assert!(!meta.contains("val.get(\"url\")"));
    let g = include_str!("../assets/js/content_guard.js");
    assert!(g.contains("function safeJson(v)") && g.contains("const NATIVE_KEYS = Object.keys;"));
    for p in ["META:", "FLOAT_DL:", "PROBE_STREAM:", "COSMETIC:", "GRAB_RESULTS:", "READER_PREFS:", "OFFLINE_HTML:", "PICK_FILTER:"] {
        assert!(!g.contains(&format!("postSecure('{p}' + JSON.stringify(")), "{p}");
        assert!(g.contains(&format!("postSecure('{p}' + safeJson(")) || p == "META:", "{p} uses safeJson");
    }
    let send_meta = g.split("function sendPageMeta() {").nth(1).unwrap().split("\n  }").next().unwrap();
    assert!(send_meta.contains("const m = safeJson({ title:"));
    // Frames stop before any of this: their title and address are not the tab's.
    assert!(g.find("if (!IS_TOP) return;").unwrap() < g.find("function sendPageMeta()").unwrap());
    assert!(g.contains("if (!e.isTrusted) return;"));
    // Extension pages never receive the page script on a settings change.
    assert!(main.contains("let is_ext = |wv: &WebView| wv.url().map(|u| u.starts_with(\"chrome-extension://\"))"));
}

#[test]
fn https_only_is_per_tab_and_reaches_peek_and_little() {
    use https_guard::{Decision, HttpsGuard};
    let g = HttpsGuard::default();
    g.set_enabled(true);
    assert!(matches!(g.decide(1, "http://same.example.com/"), Decision::Upgrade(_)));
    // A second tab opening the same http site before the first finished: upgraded, not a warning.
    assert!(matches!(g.decide(2, "http://same.example.com/"), Decision::Upgrade(_)));
    let main = app_source();
    let nav = main.split("Event::UserEvent(AppEvent::NavigateTab(tab_id, target)) => {").nth(1).unwrap().split("Event::UserEvent(AppEvent::NavigationDone").next().unwrap();
    let inter = main.split("Event::UserEvent(AppEvent::HttpsInterstitial(tab_id, insecure, over)) => {").nth(1).unwrap().split("Event::UserEvent(AppEvent::DownloadIntercepted").next().unwrap();
    for part in [nav, inter] {
        assert!(part.contains("with_view(&tabs, little.as_ref().filter(|l| l.id == tab_id).map(|l| &l.content), tab_id"));
    }
    let find = main.split("fn with_view(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(find.contains("little.or(tabs.iter()") && find.contains("PEEK.with("));
}

/// SQLite WAL checksum, written independently of the importer for the test.
fn wal_ck(data: &[u8], mut s: (u32, u32)) -> (u32, u32) {
    for c in data.chunks_exact(8) {
        s.0 = s.0.wrapping_add(u32::from_be_bytes([c[0], c[1], c[2], c[3]])).wrapping_add(s.1);
        s.1 = s.1.wrapping_add(u32::from_be_bytes([c[4], c[5], c[6], c[7]])).wrapping_add(s.0);
    }
    s
}

#[test]
fn wal_with_a_huge_page_count_is_refused_not_allocated() {
    // 64 KiB pages (stored as 1) and a commit claiming 3,999,999 pages: 262 GB if allocated.
    let page = 65536usize;
    let mut db = vec![0u8; 100];
    db[16] = 0;
    db[17] = 1;
    let mut wal = vec![0u8; 32];
    wal[0..4].copy_from_slice(&0x377f_0683u32.to_be_bytes());
    wal[8..12].copy_from_slice(&1u32.to_be_bytes());
    wal[16..20].copy_from_slice(&7u32.to_be_bytes());
    wal[20..24].copy_from_slice(&9u32.to_be_bytes());
    let h = wal_ck(&wal[..24], (0, 0));
    wal[24..28].copy_from_slice(&h.0.to_be_bytes());
    wal[28..32].copy_from_slice(&h.1.to_be_bytes());
    let mut fh = vec![0u8; 24];
    fh[0..4].copy_from_slice(&1u32.to_be_bytes());
    fh[4..8].copy_from_slice(&3_999_999u32.to_be_bytes());
    fh[8..12].copy_from_slice(&7u32.to_be_bytes());
    fh[12..16].copy_from_slice(&9u32.to_be_bytes());
    let data = vec![0u8; page];
    let c = wal_ck(&data, wal_ck(&fh[..8], h));
    fh[16..20].copy_from_slice(&c.0.to_be_bytes());
    fh[20..24].copy_from_slice(&c.1.to_be_bytes());
    wal.extend_from_slice(&fh);
    wal.extend_from_slice(&data);
    assert!(importer::apply_wal(&db, &wal).is_none());
    // The same log with a broken frame checksum is not applied either (half written commit).
    let mut bad = wal.clone();
    bad[32 + 24] ^= 1;
    assert!(importer::apply_wal(&db, &bad).is_none());
}

#[test]
fn audit_fixes_in_downloads_little_updater_and_ui() {
    let jar = downloader::netscape_cookie_jar("example.com", "a=1", true).unwrap();
    assert!(jar.contains(".example.com\tTRUE\t/\tTRUE\t0\ta\t1"));
    assert!(downloader::netscape_cookie_jar("example.com", "a=1", false).unwrap().contains("/\tFALSE\t0\ta"));
    let exe = std::env::current_exe().unwrap();
    let dir = exe.parent().unwrap();
    let stem = exe.file_stem().unwrap().to_string_lossy().to_string();
    assert!(little::same_program(&exe));
    assert!(little::same_program(&dir.join(format!("{stem}.old.exe"))));
    assert!(!little::same_program(&dir.join(format!("{stem}_evil.exe"))));
    let d = include_str!("../src/downloader.rs");
    assert!(d.contains("let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };"));
    let hls = d.split("async fn run_hls(").nth(1).unwrap();
    assert!(hls.find("Playlist points at a local address").unwrap() < hls.find("ensure_tool(").unwrap(), "checked before FFmpeg");
    let u = include_str!("../src/updater.rs");
    assert!(u.contains("while let Some(chunk) = resp.chunk().await") && !u.contains("resp.text().await"));
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(!ui.contains("profileInitial") && ui.contains("<img src=\"${escapeHtml(e.icon)}\""));
    assert_eq!(ui.matches("function hostOf(").count(), 1);
    assert!(!ui.contains("TOGGLE_FULLSCREEN')\" title=\"Full Screen"), "F11 only");
    assert!(app_source().contains("(0x48, false) => \"history\""));
    let s = include_str!("../src/state.rs");
    assert!(s.split("pub fn load_tab_groups()").nth(1).unwrap().contains("clean_group(&g.name, &g.color)"));
}

#[test]
fn scriptlet_and_youtube_follow_ups() {
    let src = scriptlets::all_source();
    assert!(!src.contains("ReferenceError('shunno')") && src.contains("function shunnoAbortError()"));
    assert!(src.contains("if (ct.indexOf('json') === -1 && ct.indexOf('text') === -1) return res;"));
    assert!(src.contains("headers.delete('content-length');"));
    let mut s = blocker::FilterSettings::default();
    s.enabled = vec!["cookies".into(), "annoyance".into()];
    assert_eq!(s.effective(), vec!["annoyance"]);
    let b = include_str!("../src/blocker.rs");
    assert!(b.split("fn last_update_age(").nth(1).unwrap().contains(".effective()"));
}

#[test]
fn final_audit_fixes() {
    let g = include_str!("../assets/js/content_guard.js");
    // Nothing names Shunno.
    assert!(!g.contains("Blocked by Shunno") && !g.contains("_shunnoBlocked"));
    assert!(g.contains("const NATIVE_ISFINITE = Number.isFinite;") && !g.split("function safeJson(v)").nth(1).unwrap().split("\n  }\n").next().unwrap().contains("String("));
    assert!(g.contains("if (e.isTrusted && e.key === 'Escape'"));
    let sl = scriptlets::all_source();
    assert!(sl.contains("var shunnoAbortMagic = '';") && !sl.contains("__shunnoAbortMagic"));
    // HLS: renditions and keys checked, too many refused, size capped.
    let base = url::Url::parse("https://cdn.example.com/m/master.m3u8").unwrap();
    let pl = downloader::parse_hls_playlist("#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",URI=\"http://127.0.0.1/a.m3u8\"\n#EXT-X-KEY:METHOD=AES-128,URI=\"http://10.0.0.1/k\"\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv.m3u8\n", &base);
    assert_eq!(pl.media[0].as_str(), "http://127.0.0.1/a.m3u8");
    assert_eq!(pl.keys[0].as_str(), "http://10.0.0.1/k");
    assert_eq!(pl.variants.len(), 1);
    let d = include_str!("../src/downloader.rs");
    assert!(d.contains("if subs.len() > MAX_HLS_SUBLISTS {") && d.contains("body.len() + chunk.len() > MAX_PLAYLIST_BYTES"));
    assert!(d.contains("t.url == normalized_url && t.kind == kind).map(|t| (t.id, own_finished_file(t)))"), "Replace keeps the other kinds");
    // Windows: Peek events reach their window; each window keeps its own layout cache.
    let main = app_source();
    assert!(main.contains("p.peek.as_ref().map(|k| k.id) == Some(t)") && main.contains("applied: TAB_APPLIED.with("));
    let meta = main.split("strip_prefix(\"META:\")").nth(1).unwrap().split("push_chrome_state(").next().unwrap();
    assert!(!meta.contains("val.get(\"ua\")") && meta.contains("DESKTOP_UA.get()"));
}

#[test]
fn reset_settings_restores_defaults_and_keeps_content() {
    let mut g = state::GlobalSettings::default();
    g.https_only = false;
    g.theme_mode = "dark".into();
    g.default_threads = 4;
    g.search_engines.truncate(1);
    g.quick_shortcuts = vec![state::QuickShortcut { title: "Mine".into(), url: "https://example.com".into() }];
    g.approved_script_hashes = vec!["abc".into()];
    g.favorites_migrated = true;
    let r = g.reset_keeping_content();
    let d = state::GlobalSettings::default();
    assert!(r.https_only && r.theme_mode == d.theme_mode && r.default_threads == d.default_threads);
    assert_eq!(r.search_engines.len(), d.search_engines.len());
    assert_eq!(r.quick_shortcuts[0].title, "Mine");
    assert_eq!(r.approved_script_hashes, vec!["abc".to_string()]);
    assert!(r.favorites_migrated);
    let main = app_source();
    let h = main.split("} else if cmd == \"RESET_SETTINGS\" {").nth(1).unwrap().split("} else if cmd == \"CHECK_UPDATES\" {").next().unwrap();
    for needle in ["reset_keeping_content()", "site_policies.clear();", "blocker::global().reset_settings();", "use_new_settings!();"] {
        assert!(h.contains(needle), "{needle}");
    }
    let put_to_use = main.split("macro_rules! use_new_settings {").nth(1).unwrap().split("macro_rules!").next().unwrap();
    for needle in ["apply_theme(", "https_guard::global().set_enabled(", "map_or(1.0, |p| p.zoom)", "state::bump_guard_generation();", "save_site_policies(", "save_global_settings("] {
        assert!(put_to_use.contains(needle), "{needle}");
    }
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("id=\"btn-reset-settings\"") && ui.contains("if (ok) send('RESET_SETTINGS');"));
    assert!(include_str!("../src/downloader.rs").contains("match read_capped(r, MAX_HLS_SEGMENT_BYTES).await"));
}

#[test]
fn cupertino_motion() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("--ease-spring: linear(0, 0.08,") && ui.contains("interpolate-size: allow-keywords;"));
    assert!(ui.contains(".switch:active > i { width: 18px; }"));
    assert!(ui.contains("function syncSegThumb(seg, instant)") && ui.contains("if (!seg.classList.contains('has-thumb')) seg.classList.add('has-thumb');"));
    assert!(ui.contains("#ask-scrim:not(.anchored) #ask-card.alert { transform: scale(1.1); }"));
    assert!(ui.contains("@media (prefers-reduced-motion: reduce)"));
}

#[test]
fn panels_bars_and_library() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(!ui.contains("width: 400px; max-width: calc(100vw - 24px)"), "no panel wider than the others");
    assert!(ui.contains("--bar-w: clamp(320px, 60vw, 860px);"));
    assert!(ui.contains("minmax(240px, var(--bar-w))") && ui.contains("width: 100%; max-width: var(--bar-w);"), "address and New Tab search share one width");
    let lib = ui.split("function renderLibrary()").nth(1).unwrap().split("// ---------------------------------------------------------------- Bookmarks").next().unwrap();
    // v2.49.3, Chrome's model: "Bookmarks bar" is a folder like the others, listed first.
    assert!(lib.contains("bmFolders().filter(f => f === FAV ||") && lib.contains("escapeHtml(folderName(f))"));
    assert!(ui.contains("const folderName = (f) => f === FAV ? 'Bookmarks bar' : f;"));
    assert!(ui.contains("['favorites_bar', 'Bookmarks bar', '', g.show_favorites_bar]"));
    assert!(ui.contains("case 'bookmarks-bar': send('TOGGLE_GLOBAL:favorites_bar');"));
    assert!(app_source().contains("(0x42, true) => \"bookmarks-bar\""));
    let c = include_str!("../src/crashlog.rs");
    assert!(c.contains("std::panic::set_hook") && c.contains("SetUnhandledExceptionFilter"));
    assert!(app_source().contains("crashlog::install(BrowserStorage::app_data_dir());"));
}

#[test]
fn new_tab_shortcuts_are_not_bookmarks() {
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("const shortcuts = (state.global && state.global.quick_shortcuts) || [];"));
    assert!(ui.contains("send('SHORTCUT_SAVE:' + JSON.stringify({ idx,") && ui.contains("send('DEL_SHORTCUT:${i}')"));
    let main = app_source();
    let h = main.split("cmd.strip_prefix(\"SHORTCUT_SAVE:\")").nth(1).unwrap().split("cmd.strip_prefix(\"DEL_SHORTCUT:\")").next().unwrap();
    assert!(!h.contains("save_bookmark(") && h.contains("state::MAX_SHORTCUTS"));
    let st = include_str!("../src/state.rs");
    assert!(st.contains("#[serde(default = \"default_shortcuts\")]") && !st.contains("if cfg.quick_shortcuts.is_empty()"), "an emptied list stays empty");
    assert!(main.contains("w!(\"Forbidden\")") && !main.contains("Blocked by Shunno\")"));
}

#[test]
fn vertical_tabs_rail_is_placed_by_the_window_and_persisted() {
    let main = app_source();
    let ui = include_str!("../src/ui_chrome.rs");
    let st = include_str!("../src/state.rs");
    // Settings: off by default, kept across starts, reset by Reset Settings (Default).
    assert!(st.contains("pub vertical_tabs: bool,") && st.contains("pub vertical_tabs_open: bool,"));
    assert!(st.contains("vertical_tabs: false,") && st.contains("vertical_tabs_open: false,"));
    let g = GlobalSettings::default();
    assert!(!g.vertical_tabs && !g.vertical_tabs_open);
    let mut v = serde_json::to_value(GlobalSettings::default()).unwrap();
    v.as_object_mut().unwrap().remove("vertical_tabs");
    v.as_object_mut().unwrap().remove("vertical_tabs_open");
    let old: GlobalSettings = serde_json::from_value(v).unwrap();
    assert!(!old.vertical_tabs, "settings files from before keep tabs on top");
    assert!(main.contains("\"vertical_tabs\" => global_settings.vertical_tabs = !global_settings.vertical_tabs,"));
    assert!(main.contains("\"vertical_tabs_open\" => global_settings.vertical_tabs_open = !global_settings.vertical_tabs_open,"));
    // Only the widths the UI draws are accepted; pages start after the rail, none in full screen.
    assert!(main.contains("fn vtabs_width_ok(w: u32) -> u32 {\n    w.min(400)\n}"), "any width 0 to 400: the UI animates frame by frame");
    assert!(ui.contains("? 232 : 48) : 0;"));
    assert!(main.contains("let rail_w = if is_fs { 0.0 } else {"));
    assert!(main.contains("let web_x = grip + rail_w;"));
    assert!(main.contains("placements.push((active_idx, web_x, web_w));"));
    // The toolbar view's region includes the rail (and the widened rail while hovered).
    assert!(main.contains("let rail = b.rail_w.max(b.rail_over);"));
    assert!(main.contains("CombineRgn(Some(all), Some(all), Some(strip), RGN_OR);"));
    // UI: the same tab elements move into the rail and back; menu entries to switch.
    assert!(ui.contains("vtMove(document.getElementById('tabs-container'), document.getElementById('vt-scroll'), document.getElementById('vt-foot'));"));
    assert!(ui.contains("'Show Tabs at the Top' : 'Show Tabs to the Side'"));
    assert!(ui.contains("['vertical_tabs', 'Vertical tabs', 'Tabs in a bar on the left', g.vertical_tabs]"));
}

#[test]
fn youtube_is_handled_like_brave() {
    use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
    use adblock::request::Request;
    let res = |name: &str, f: &str, perm: u8| Resource {
        name: name.into(),
        aliases: vec![],
        kind: ResourceType::Mime(MimeType::ApplicationJavascript),
        content: b64(&format!("function {f}(...a){{}}")),
        dependencies: vec![],
        permission: PermissionMask::from_bits(perm),
    };
    let resources = vec![res("trusted-replace-xhr-response.js", "trustedReplaceXhrResponse", 1), res("set-constant.js", "setConstant", 0)];
    let rule = "www.youtube.com##+js(trusted-replace-xhr-response, '\"adPlacements\"', '\"no_ads\"', /playlist\\?list=|\\/player(?:\\?.+)?$|watch\\?[tv]=/)\nwww.youtube.com##+js(set-constant, ytInitialPlayerResponse.adPlacements, undefined)\n";
    // A trusted list (Brave's default lists) may use uBlock Origin's trusted scriptlets.
    let (mut e, _) = blocker::Engines::build(&[(rule.to_string(), true)], &[]);
    e.use_resources(&resources);
    let code = e.scriptlets("https://www.youtube.com/watch?v=x");
    assert!(code.contains("trustedReplaceXhrResponse(") && code.contains("setConstant("), "{code}");
    // An untrusted list (My filters, third-party lists) may not.
    let (mut u, _) = blocker::Engines::build(&[], &[(rule.to_string(), false)]);
    u.use_resources(&resources);
    let code = u.scriptlets("https://www.youtube.com/watch?v=x");
    assert!(!code.contains("trustedReplaceXhrResponse(") && code.contains("setConstant("), "{code}");
    // First-party protection (Brave Standard): YouTube's own requests pass the default lists;
    // the same rule still blocks it as a third-party request.
    let net = "||youtube.com/api/stats/ads$xhr\n||doubleclick.net^\n";
    let (e, _) = blocker::Engines::build(&[(net.to_string(), true)], &[]);
    let first = Request::new("https://www.youtube.com/api/stats/ads?x=1", "https://www.youtube.com/watch?v=x", "xmlhttprequest", "GET").unwrap();
    let third = Request::new("https://www.youtube.com/api/stats/ads?x=1", "https://news.example/", "xmlhttprequest", "GET").unwrap();
    let dc = Request::new("https://ad.doubleclick.net/x", "https://www.youtube.com/watch?v=x", "script", "GET").unwrap();
    use blocker::Verdict::{Allow, Block};
    assert_eq!([e.check(&first), e.check(&third), e.check(&dc)], [Allow, Block, Block]);
    // Lists without that protection block first-party requests as before.
    let (r, _) = blocker::Engines::build(&[], &[(net.to_string(), false)]);
    assert_eq!(r.check(&first), Block);
    // Engines survive the cache round trip.
    let back = blocker::Engines::deserialize(&e.serialize()).unwrap();
    assert_eq!([back.check(&first), back.check(&dc)], [Allow, Block]);
    assert!(blocker::Engines::deserialize(&[1, 2, 3]).is_none());
    // Scriptlets run on YouTube as on every other site.
    let main = app_source();
    assert!(!main.contains("skip_host") && main.contains("let on = url.starts_with(\"http\") && state::site_policy_for(host).adblock;"));
}

/// Test resources are given to the engine as Brave's file holds them: base64.
fn b64(s: &str) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for c in s.as_bytes().chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() { o.push(T[(n >> (18 - 6 * i) & 63) as usize] as char) } else { o.push('=') }
        }
    }
    o
}

/// A page that sets no background counts on white. The dark colour under a page is only for the time
/// before it draws.
#[test]
fn pages_without_a_background_stay_readable_in_dark_mode() {
    let main = app_source();
    let after = |mark: &str| main.split(mark).nth(1).unwrap_or_else(|| panic!("{mark}"));
    assert!(after("ContentLoadingEventHandler::create(").split("add_ContentLoading").next().unwrap().contains("page_base(&cl_controller, false);"));
    assert!(after("NavigationCompletedEventHandler::create(").split("add_NavigationCompleted").next().unwrap().contains("page_base(&nc_controller, true);"));
    assert!(after("msg == \"PAINTED\"").split("} else {").next().unwrap().contains("page_base(&controller, true);"));
    // A window that a page opened can be written in without any navigation.
    assert!(after("p.of_page = true").split("Then::Become").next().unwrap().contains("page_base(&wv.controller(), true);"));
    // Changing the theme leaves what is under a page alone.
    let theme = after("fn apply_theme(").split("\nfn ").next().unwrap();
    assert!(theme.contains("DARK.store(dark") && !theme.contains("background_color"));
}

/// Closing the tab in front leads back to the tab it was opened from, as in Chrome, unless the user has
/// gone to another one by himself since.
#[test]
fn closing_a_tab_leads_back_to_where_the_user_was() {
    let mut c = state::CameFrom::default();
    c.opened(2, Some(1)); // Ctrl+T, or a link that opens a tab
    assert_eq!(c.closed(2), Some(1));
    assert_eq!(c.closed(2), None);
    c.opened(3, Some(1));
    c.switched();
    assert_eq!(c.closed(3), None, "the neighbour, as before");
    c.opened(4, Some(1));
    c.opened(5, Some(4));
    assert_eq!((c.closed(5), c.closed(4)), (Some(4), Some(1)), "one after the other");
    c.opened(6, Some(1));
    c.opened(7, Some(6));
    c.closed(6); // meanwhile, in the back
    assert_eq!(c.closed(7), Some(1));
    c.opened(8, None);
    assert_eq!(c.closed(8), None);
    let main = app_source();
    let part = |from: &str, to: &str| main.split(from).nth(1).unwrap().split(to).next().unwrap().to_string();
    assert!(part("macro_rules! open_tab {", "active_tab_idx = tabs.len() - 1;").contains("CAME_FROM.with(|c| c.borrow_mut().opened(tid, tabs.get(active_tab_idx).map(|t| t.id)));"));
    assert!(part("cmd == \"NEW_TAB\" || cmd == \"NEW_INCOGNITO\" {", "active_tab_idx = tabs.len() - 1;").contains("CAME_FROM.with(|c| c.borrow_mut().opened(tid, tabs.get(active_tab_idx).map(|t| t.id)));"));
    assert!(part("cmd == \"NEXT_TAB\" || cmd == \"PREV_TAB\" {", "layout_webviews(").contains("CAME_FROM.with(|c| c.borrow_mut().switched());"));
    assert!(part("cmd.strip_prefix(\"SWITCH_TAB:\") {", "layout_webviews(").contains("CAME_FROM.with(|c| c.borrow_mut().switched());"));
    assert!(part("cmd.strip_prefix(\"CLOSE_TAB:\") {", "layout_webviews(").contains("CAME_FROM.with(|c| c.borrow_mut().closed(removed.id))"));
}

/// The toolbar page draws Peek's card around the page. It starts `grip` pixels from the window's edge,
/// so the card's place is counted from there.
#[test]
fn peeks_card_is_where_its_page_is() {
    let main = app_source();
    let layout = main.split("\nfn layout_webviews(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(layout.contains("position: LogicalPosition::new(grip, 0.0).into()"), "where the toolbar starts");
    assert!(layout.contains("PEEK_RECT.with(|r| r.set([x - grip, y, pw, ph]));"));
}

/// Private pages leave no history, and neither does an address that did not load (as in Chrome).
#[test]
fn only_pages_that_came_are_in_the_history() {
    use state::belongs_in_history as keep;
    assert!(keep("https://a.example/x", false, false) && keep("http://a.example/", false, false) && keep("file:///C:/a.html", false, false));
    assert!(!keep("https://a.example/x", true, false), "private");
    assert!(!keep("https://a.example/x", false, true), "the engine's error page");
    for own in ["about:blank", "shunno://newtab", "blob:https://a.example/1", "data:text/html,x", ""] {
        assert!(!keep(own, false, false), "{own}");
    }
    let main = app_source();
    let meta = main.split("msg.strip_prefix(\"META:\")").nth(1).unwrap().split("state::note_visit(").next().unwrap();
    assert!(meta.contains("if state::belongs_in_history(&from, tab.incognito, place(tab_id, |p| p.failed)) {"));
    assert!(main.contains("a.IsErrorPage(&mut failed)"));
}

/// Until v2.55.0 a visit was written several times (load, title, address): what is on the PC from then
/// is read as one visit too.
#[test]
fn repeats_written_by_older_versions_are_read_as_one_visit() {
    let e = |url: &str, title: &str, at: u64| state::HistoryEntry { title: title.into(), url: url.into(), visited_at: at };
    let mut h = vec![
        e("https://a.example/", "A", 9_000),
        e("https://a.example/", "https://a.example/", 8_990),
        e("https://b.example/", "B", 8_000),
        e("https://a.example/", "A", 7_990),
        e("https://a.example/", "A", 1_000), // much earlier: a visit of its own
    ];
    state::join_repeats(&mut h);
    let left: Vec<(&str, u64)> = h.iter().map(|x| (x.title.as_str(), x.visited_at)).collect();
    assert_eq!(left, [("A", 9_000), ("B", 8_000), ("A", 7_990), ("A", 1_000)]);
    assert!(include_str!("../src/state.rs").split("pub fn load_history()").nth(1).unwrap().split("\n    }\n").next().unwrap().contains("join_repeats(&mut h);"));
}

/// uBlock Origin's lists hold parts for other browsers between `!#if` and `!#endif`. The engine takes
/// those marks for comments, so unless they are resolved first it uses every part. One Firefox only
/// rule for YouTube, used that way, made YouTube show its "ad blockers" wall (v2.49.6 to v2.55.0).
#[test]
fn list_parts_for_other_browsers_are_left_out() {
    let keep = |t: &str| {
        let (out, balanced) = blocker::resolve_conditions(t);
        assert!(balanced, "{t}");
        out.lines().map(str::to_string).collect::<Vec<_>>()
    };
    assert_eq!(keep("a\n!#if env_firefox\nfox\n!#else\nchromium\n!#endif\nb"), ["a", "chromium", "b"]);
    assert_eq!(keep("!#if env_chromium\nc\n!#else\nx\n!#endif"), ["c"]);
    assert_eq!(keep("!#if !env_firefox\nc\n!#endif\n!#if !env_chromium\nx\n!#endif"), ["c"]);
    // Windows line ends and spaces around the mark.
    assert_eq!(keep("!#if env_safari\r\nx\r\n  !#endif \r\nb\r\n"), ["b"]);
    // Inside a part that is left out nothing comes back, whatever is asked there.
    assert_eq!(keep("!#if ext_abp\n!#if env_chromium\nx\n!#else\ny\n!#endif\nz\n!#endif\nb"), ["b"]);
    // Not known to Brave either: both parts are used, as in Brave.
    assert_eq!(keep("!#if ext_ubol && env_mobile\nx\n!#else\ny\n!#endif"), ["x", "y"]);
    // A cut off or damaged list is reported, so a download like that is refused.
    for bad in ["!#if env_firefox\nx", "x\n!#endif", "x\n!#else\ny"] {
        assert!(!blocker::resolve_conditions(bad).1, "{bad}");
    }
}

#[test]
fn a_firefox_only_youtube_rule_never_reaches_a_page() {
    use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
    let res = |name: &str, f: &str| Resource {
        name: name.into(),
        aliases: vec![],
        kind: ResourceType::Mime(MimeType::ApplicationJavascript),
        content: b64(&format!("function {f}(...a){{}}")),
        dependencies: vec![],
        permission: PermissionMask::default(),
    };
    let list = "!#if env_firefox\nwww.youtube.com##+js(json-prune, playerResponse.adPlacements)\n!#endif\nwww.youtube.com##+js(set-constant, ytInitialPlayerResponse.adPlacements, undefined)\n";
    for own in [false, true] {
        let l = vec![(list.to_string(), true)];
        // The same for a downloaded list and for "My filters".
        let (mut e, rules) = if own { blocker::Engines::build(&[], &l) } else { blocker::Engines::build(&l, &[]) };
        e.use_resources(&[res("json-prune.js", "jsonPrune"), res("set-constant.js", "setConstant")]);
        let code = e.scriptlets("https://www.youtube.com/watch?v=x");
        assert!(code.contains("setConstant(") && !code.contains("jsonPrune("), "{code}");
        assert_eq!(rules, 1, "a rule left out is not counted");
    }
}

#[test]
fn adblock_resources_are_signed_and_checked() {
    let key = ed25519_dalek::SigningKey::from_bytes(&[7u8; 32]);
    let pk = hex::encode(key.verifying_key().to_bytes());
    let body = br#"[{"name":"set-constant.js","aliases":["set.js"],"kind":{"mime":"application/javascript"},"content":"ZnVuY3Rpb24gc2V0Q29uc3RhbnQoKXt9"}]"#;
    use ed25519_dalek::Signer;
    let sig = hex::encode(key.sign(blocker::resources_message(body).as_bytes()).to_bytes());
    assert!(blocker::verify_resources(body, &sig, &pk));
    let mut other = body.to_vec();
    other[3] = b'X';
    assert!(!blocker::verify_resources(&other, &sig, &pk), "changed file");
    assert!(!blocker::verify_resources(body, "00", &pk) && !blocker::verify_resources(body, &sig, ""));
    assert!(blocker::parse_resources(body).is_none(), "too small to be the real set");
    let signer = include_str!("../src/bin/sign_update.rs");
    assert!(signer.contains("format!(\"shunno-adblock-resources-v1\\n{}\", hex::encode(Sha256::digest(bytes)))"));
    let ci = include_str!("../.github/workflows/main.yml");
    // Third party code that gets our signature is named by commit: a tag can be moved.
    assert!(ci.contains("832faa22c8a42c1b580b396c7c6e4d822cc7edbd") && ci.contains("f86113be156df2728634820d8b53fbda6d7da84f") && !ci.contains("--branch"));
    assert!(ci.contains("release-exe/adblock-resources.json.sig"));
    // The resources step runs no secret: the key is only in the signing step.
    let step = ci.split("- name: Build ad block resources").nth(1).unwrap().split("- name: Sign ad block resources").next().unwrap();
    assert!(!step.contains("secrets."));
}

#[test]
fn menus_have_scroll_edges_and_open_at_the_top() {
    let ui = include_str!("../src/ui_chrome.rs");
    // Pinned panel titles with a hairline once scrolled; fades at edges with more to scroll.
    assert!(ui.contains(".sheet-scroll > div > .sheet-head:first-child {\n    position: sticky;"));
    assert!(ui.contains(".sheet-scroll.edge-t > div > .sheet-head:first-child { box-shadow: 0 1px 0 var(--border); }"));
    assert!(ui.contains("const SCROLL_EDGE_SEL = '.sheet-scroll, .st-body, .lib-body, .ts-list, .palette-list, #vt-scroll';"));
    // Reset after the panel is shown: a hidden element keeps no scroll position.
    let open = ui.find("drawer.classList.add('open');").unwrap();
    let reset = ui.find("if (newPanel) { const sc = sheet.querySelector('.sheet-scroll'); if (sc) { void sc.scrollHeight; sc.scrollTop = 0; } }").unwrap();
    assert!(reset > open);
    // Vertical tab rail: one CSS transition.
    // The rail answers a pointer within 45 ms and the page is laid out once, at the start.
    assert!(ui.contains("--vt-dur: 0.2s; --vt-ease: cubic-bezier(0.16, 1, 0.3, 1);") && ui.contains("        }, 45);"));
    let report = ui.split("function vtReport(animate)").nth(1).unwrap().split("\n  }\n").next().unwrap();
    assert!(report.contains("vtSet(target);") && !report.contains("requestAnimationFrame"));
    // Missing scriptlet resources make a download due, looked at for as long as Shunno is open.
    let b = include_str!("../src/blocker.rs");
    assert!(b.contains("|| !self.has_resources() {\n            return Some(Update::All);"));
    assert!(app_source().contains("if let Some(what) = blocker::global().due() {"));
}


#[test]
fn page_events_share_one_toolbar_update_and_lists_are_sent_once() {
    let main = app_source();
    let push = main.split("let push_chrome_state = move").nth(1).unwrap().split("let snap = ChromeSnapshot").next().unwrap();
    assert!(push.contains("PUSH_FROM_PAGE") && push.contains("AppEvent::FlushChrome(win_key)") && push.contains("LISTS_SENT"));
    // What the user does (toolbar commands) is never delayed.
    let quiet = main.split("PUSH_FROM_PAGE.with(|c| {").nth(1).unwrap().split("});").next().unwrap();
    assert!(quiet.contains("ContentIpc") && !quiet.contains("ChromeIpc") && !quiet.contains("RefreshChrome"));
    // A toolbar that missed the lists asks for them.
    assert!(include_str!("../src/ui_chrome.rs").contains("if (!known) send('STATE_FULL');") && main.contains("cmd == \"STATE_FULL\""));
}

#[test]
fn youtube_requests_skip_the_window_thread_but_ad_hosts_do_not() {
    let main = app_source();
    let pats = main.split("const YOUTUBE_NET_FILTERS").nth(1).unwrap().split("];").next().unwrap();
    for host in ["doubleclick.net", "googlesyndication.com", "googleadservices.com", "google-analytics.com"] {
        assert!(pats.contains(host), "{host}");
    }
    assert!(!pats.contains("youtube.com") && !pats.contains("googlevideo"));
    // The user's own rules may name anything: then every request is checked.
    let f = main.split("fn for_page(uri: &str) -> NetFilters").nth(1).unwrap().split("fn patterns").next().unwrap();
    assert!(f.contains("user_rules_text()") && f.contains("!pol.images_enabled"));
    // New filters are added before the old ones go, and a cancelled navigation restores them.
    let set = main.split("fn set_net_filters(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(set.find("AddWebResourceRequestedFilter").unwrap() < set.find("RemoveWebResourceRequestedFilter").unwrap());
    assert_eq!(main.matches("set_net_filters(&").count(), 3);
}

#[test]
fn only_our_own_unused_filter_files_are_deleted() {
    let used = ["brave-default"];
    for gone in ["list-easylist.txt", "engine-adblock-0.13.dat"] {
        assert!(blocker::is_unused_file(gone, &used), "{gone}");
    }
    for kept in ["list-brave-default.txt", "engine-adblock-0.13-v2.dat", "resources.json", "user.txt", "settings.json", "engine.key", "notes.txt", "list-easylist.txt.bak"] {
        assert!(!blocker::is_unused_file(kept, &used), "{kept}");
    }
}

#[test]
fn deeply_nested_messages_from_a_page_are_refused_not_fatal() {
    // RUSTSEC-2026-0650 (serde_json before 1.0.157). Pages send JSON to the browser.
    for n in [200usize, 100_000] {
        assert!(serde_json::from_str::<serde_json::Value>(&"[".repeat(n)).is_err());
        assert!(serde_json::from_str::<serde_json::Value>(&"{\"a\":".repeat(n)).is_err());
    }
    let lock = include_str!("../Cargo.lock");
    let v = lock.split("name = \"serde_json\"\nversion = \"").nth(1).unwrap().split('"').next().unwrap();
    let patch: u32 = v.rsplit('.').next().unwrap().parse().unwrap();
    assert!(v.starts_with("1.0.") && patch >= 157, "{v}");
}

#[test]
fn plain_text_fetch_rules_are_replaced_while_streaming() {
    let js = include_str!("../assets/js/stream_replace.js");
    let ubo = "function replaceFetchResponseFn(){}\nfunction trustedReplaceFetchResponse(...a){replaceFetchResponseFn(true,...a)}\ntrustedReplaceFetchResponse('\"adSlots\"','\"no_ads\"','player?')";
    let p = scriptlets::page_script("www.youtube.com", ubo, "").unwrap();
    // After uBlock's declaration: the later one of the same name is the one that runs.
    assert!(p.rfind("function trustedReplaceFetchResponse(").unwrap() > p.find("replaceFetchResponseFn(true,...a)").unwrap());
    assert!(p.contains("new TransformStream(") && js.contains("return replaceFetchResponseFn(true, ...args);"));
    // Without uBlock's helpers it is left out.
    assert!(!scriptlets::page_script("example.com", "x();", "").unwrap().contains("TransformStream"));
}

#[test]
fn window_corners_are_round_and_smooth() {
    use window_shape::{coverage, halo_pixels, insets, strips};
    for r in [16, 20, 24, 32] {
        let ins = insets(r);
        // Symmetric about the diagonal, never growing downwards, and the window is whole after r rows.
        assert_eq!(ins.len(), r as usize);
        assert!(ins.windows(2).all(|p| p[0] >= p[1]) && ins[0] > r / 2 && ins[r as usize - 1] <= 1, "{ins:?}");
        for x in 0..r { for y in 0..r { assert_eq!(coverage(x, y, r), coverage(y, x, r)); } }
    }
    assert_eq!((window_shape::under(0x00FF_FFFF, 0), window_shape::under(0x00FF_FFFF, 255), window_shape::under(0x0010_80FF, 128)), (0x00FF_FFFF, 0, 0x0008_407F));
    let (w, h, m, r) = (200, 150, 30, 16);
    let tw = (w + 2 * m) as usize;
    let mut px = vec![0u32; tw * (h + 2 * m) as usize];
    halo_pixels(&mut px, (0, 0, w + 2 * m, h + 2 * m), w, h, m, r, 7, 0x00FF_FFFF, 0x0000_00FF, 1.0);
    let at = |x: i32, y: i32| px[(y + m) as usize * tw + (x + m) as usize];
    // The four strips together are the same picture as one piece, without overlap.
    let mut joined = vec![0u32; px.len()];
    let mut hit = vec![0u8; px.len()];
    for (sx, sy, sw, sh) in strips(w, h, m, r) {
        let mut part = vec![0u32; (sw * sh) as usize];
        halo_pixels(&mut part, (sx, sy, sw, sh), w, h, m, r, 7, 0x00FF_FFFF, 0x0000_00FF, 1.0);
        for y in 0..sh { for x in 0..sw {
            let i = (sy + y) as usize * tw + (sx + x) as usize;
            joined[i] = part[(y * sw + x) as usize];
            hit[i] += 1;
        } }
    }
    assert!(joined == px && hit.iter().all(|n| *n <= 1));
    // Straight sides are copied, not computed: mirrored left and right, and equal along the side.
    for y in -m..h + m { for x in -m..w / 2 { assert_eq!(at(x, y), at(w - 1 - x, y), "({x}, {y})"); } }
    assert!((r + 8..h - r).all(|y| at(-3, y) == at(-3, r + 7)) && (r..w - r).all(|x| at(x, h + 4) == at(r, h + 4)));
    let alpha = |x: i32, y: i32| at(x, y) >> 24;
    assert_eq!(at(100, 75), 0, "nothing is drawn where the browser window is");
    assert_eq!((alpha(-m, -m), alpha(w + m - 1, -m)), (0, 0), "the shadow ends before the border of its window");
    assert!(alpha(100, h + 2) > alpha(100, h + 12) && alpha(100, h + 12) > alpha(100, h + 25));
    // Every pixel the region leaves out of the window's square is drawn, and none is over-bright.
    for y in 0..r { for x in 0..insets(r)[y as usize] {
        assert!(alpha(x, y) > 0, "({x}, {y})");
        let p = at(x, y);
        assert!([p & 255, (p >> 8) & 255, (p >> 16) & 255].iter().all(|c| *c <= p >> 24), "premultiplied");
    } }
    // The bottom corner takes the bottom colour (red here), left and right alike.
    let e = insets(r)[4] - 1;
    let p = at(e, h - 5);
    assert!((p >> 16) & 255 > 0 && p & 255 == 0);
    assert_eq!(at(e, h - 5), at(w - 1 - e, h - 5));
    // A window too small for its corners is left alone.
    halo_pixels(&mut px, (0, 0, 80, 80), 20, 20, m, r, 7, 0, 0, 1.0);
}

#[test]
fn only_tabs_that_lose_nothing_are_unloaded() {
    use tab_memory::{may_unload, Probe};
    let ok = || Probe { idle_secs: 3600, visible: false, pinned: false, playing_audio: false, incognito: false, paused: true, safe: true, url: "https://a.b/" };
    assert!(may_unload(60, &ok()));
    assert!(!may_unload(0, &ok()), "0 is never");
    assert!(!may_unload(61, &ok()));
    for p in [
        Probe { visible: true, ..ok() }, Probe { pinned: true, ..ok() }, Probe { playing_audio: true, ..ok() }, Probe { incognito: true, ..ok() },
        Probe { paused: false, ..ok() }, Probe { safe: false, ..ok() }, Probe { url: "shunno://newtab", ..ok() }, Probe { url: "file:///c:/a.html", ..ok() },
        Probe { url: "chrome-extension://x/y.html", ..ok() },
    ] {
        assert!(!may_unload(60, &p), "{} {}", p.url, p.idle_secs);
    }
    // A setting below the pause time (an edited settings file) cannot unload an unasked tab early.
    assert!(!may_unload(1, &Probe { idle_secs: 100, ..ok() }));
}

#[test]
fn a_tabs_answer_is_checked_before_it_is_trusted() {
    use tab_memory::{earlier_pages, read_answer, restore_script, Answer};
    let wrap = |a: &Answer| serde_json::to_string(&serde_json::to_string(a).unwrap()).unwrap();
    let a = Answer { origin: "https://a.b".into(), y: 420.0, session: vec![("k".into(), "</script>\u{2028}'\"".into())], ..Default::default() };
    assert_eq!(read_answer(&wrap(&a)), Some(a.clone()));
    assert_eq!(read_answer(&wrap(&Answer { keep: true, ..a.clone() })), None);
    assert_eq!(read_answer(&wrap(&Answer { origin: "null".into(), ..a.clone() })), None);
    assert_eq!(read_answer(&wrap(&Answer { session: vec![("k".into(), "x".repeat(600_000))], ..a.clone() })), None);
    for bad in ["", "null", "\"\"", "{}", "\"{}\""] {
        assert_eq!(read_answer(bad), None, "{bad}");
    }
    let js = restore_script(&a);
    assert!(js.starts_with("(function (a)") && js.ends_with(");") && !js.contains("</script>"));
    let h = r#"{"currentIndex":3,"entries":[{"url":"about:blank"},{"url":"https://a/1"},{"url":"javascript:x"},{"url":"https://a/3"},{"url":"https://a/4"}]}"#;
    assert_eq!(earlier_pages(h), vec!["https://a/1".to_string()]);
    assert!(earlier_pages("").is_empty() && earlier_pages(r#"{"currentIndex":9}"#).is_empty());
}

#[test]
fn the_interface_follows_the_design_tokens() {
    let ui = include_str!("../src/ui_chrome.rs");
    let css = &ui[ui.find("<style>").unwrap()..ui.find("</style>").unwrap()];
    // One accent, and none of the colours it replaced.
    for old in ["#0A84FF", "#30D158", "#FF9F0A", "#34C759", "var(--green", "var(--orange", "c-indigo"] {
        assert!(!css.contains(old), "{old}");
    }
    assert!(css.contains("--primary: #0062eb;") && css.contains("--link: #70b8ff;"));
    // Inspired by Apple's design, not a copy of it: none of its fonts or colour values, anywhere.
    let all = [ui, include_str!("../src/little.rs"), include_str!("../src/https_guard.rs"), include_str!("../assets/js/content_guard.js"),
        include_str!("../assets/js/offline_page.js"), include_str!("../assets/js/reader.js")].join("\n").to_lowercase();
    for theirs in ["sf pro", "-apple-system", "#0066cc", "#0071e3", "#2997ff", "#0a84ff", "#007aff", "#1d1d1f", "#f5f5f7", "#1c1c1e", "#2c2c2e"] {
        assert!(!all.contains(theirs), "{theirs}");
    }
    let after = |key: &str| css.match_indices(key).map(|(i, _)| css[i + key.len()..].split([';', '}']).next().unwrap().trim().to_string()).collect::<Vec<_>>();
    // The type ladder, without weight 500.
    for v in after("font-size: ") { assert!(["10px", "12px", "14px", "17px", "21px"].iter().any(|k| v.starts_with(k)), "font-size {v}"); }
    for v in after("font-weight: ") { assert!(["400", "600", "100 900"].contains(&v.as_str()), "font-weight {v}"); }
    // Shadows are for product photographs: here only rings, hairlines and inset marks.
    for v in after("box-shadow: ") {
        assert!(["0 0 0 ", "inset", "none", "-3px 0 0 0", "3px 0 0 0", "0 1px 0 var(--border)"].iter().any(|k| v.starts_with(k)), "box-shadow {v}");
    }
    // Gradients only as masks that soften a scrolling edge.
    for (i, _) in css.match_indices("linear-gradient(") {
        assert!(css[..i].rfind("mask-image").unwrap_or(0) > css[..i].rfind("background").unwrap_or(0), "{}", &css[i..i + 60]);
    }
    let html = app_source();
    assert!(ui.contains("__INTER_WOFF2__") && !html.contains("with_html(ui_chrome::CHROME_HTML)"));
}

// ------------------------------------------------------------------ v2.56.0: hard audit

/// The page a download starts on is told to other servers the way browsers do it: the site's name
/// only, nothing at all when it would leave https.
#[test]
fn another_server_learns_only_the_name_of_the_page() {
    use downloader::referer_for;
    let page = "https://user:pw@bank.example/account/42?token=SECRET#part";
    assert_eq!(referer_for(page, "https://bank.example/files/a.pdf").as_deref(), Some("https://bank.example/"), "a redirect may lead anywhere");
    assert_eq!(referer_for(page, "https://cdn.other/a.pdf").as_deref(), Some("https://bank.example/"));
    assert_eq!(referer_for(page, "https://bank.example:8443/a.pdf").as_deref(), Some("https://bank.example/"));
    assert_eq!(referer_for(page, "http://cdn.other/a.pdf"), None);
    for other in ["", "file:///C:/x.html", "about:blank", "shunno://newtab", "not an address"] {
        assert_eq!(referer_for(other, "https://cdn.other/a.pdf"), None, "{other}");
    }
}

/// Cookies belong to the address they were collected for: a playlist's segments, a key or a sound
/// track kept on another server never receive them.
#[test]
fn download_cookies_go_only_to_the_server_they_belong_to() {
    use downloader::cookie_for;
    let c = Some("sid=1".to_string());
    let own = "https://media.example/list.m3u8";
    assert_eq!(cookie_for(&c, own, "https://media.example/seg1.ts"), Some("sid=1"));
    for other in ["https://cdn.other/seg1.ts", "https://sub.media.example/s.ts", "http://media.example/seg1.ts", "https://media.example:444/s.ts", "nonsense"] {
        assert_eq!(cookie_for(&c, own, other), None, "{other}");
    }
    assert_eq!(cookie_for(&None, own, own), None);
    assert_eq!(cookie_for(&Some(String::new()), own, own), None);
}

/// FFmpeg opens the playlist and every segment itself, so its cookies carry their server's name and
/// the page is named by its site only.
#[test]
fn ffmpeg_gets_cookies_bound_to_their_server() {
    let args = downloader::ffmpeg_identity_args("https://media.example/list.m3u8", Some("https://media.example/watch?id=SECRET"), Some("sid=1; theme=dark"));
    assert_eq!(args[0], "-headers");
    assert_eq!(args[1], "Referer: https://media.example/\r\n");
    assert_eq!(args[2], "-cookies");
    assert_eq!(args[3], "sid=1; path=/; domain=media.example;\ntheme=dark; path=/; domain=media.example;");
    assert!(!args.iter().any(|a| a.contains("Cookie:") || a.contains("SECRET")));
    // A line break in a cookie cannot add a header or another cookie.
    let odd = downloader::ffmpeg_identity_args("https://media.example/l.m3u8", None, Some("a=1\r\nX-Evil: 1; b=2"));
    assert_eq!(odd, ["-cookies", "b=2; path=/; domain=media.example;"]);
    assert!(downloader::ffmpeg_identity_args("https://media.example/l.m3u8", None, None).is_empty());
}

fn some_download(id: u64, status: &str) -> downloader::DownloadTask {
    serde_json::from_value(serde_json::json!({
        "id": id, "url": "https://a.example/b.zip", "file_name": "b.zip", "total_bytes": 1, "downloaded_bytes": 0, "status": status,
        "speed_bps": 0, "threads": 1, "category": "x", "supports_ranges": true, "referer": null, "sha256": null, "saved_path": null,
        "error_message": null, "segment_map": ""
    }))
    .unwrap()
}

/// What is downloaded in a private tab is listed while Shunno runs and never written to its files.
#[test]
fn private_downloads_are_not_written_to_the_queue_file() {
    let mut private = some_download(2, "PAUSED");
    private.private = true;
    let json = downloader::queue_json(&[some_download(1, "PAUSED"), private]);
    let back: Vec<downloader::DownloadTask> = serde_json::from_str(&json).unwrap();
    assert_eq!(back.iter().map(|t| t.id).collect::<Vec<_>>(), [1]);
    assert!(!json.contains("private"));
}

/// Unfinished pieces of downloads that are in no list any more (20 GB were found on one PC).
#[test]
fn pieces_of_forgotten_downloads_are_found_and_nothing_else() {
    let names = [
        "1796481297679914_data.part", "1796481297679914_data.part.offset", "1797580022873061_ytdlp", "1797580022873061_hls.part", "1700000000000001_video.done",
        // Kept: a download still in the list, and whatever Shunno did not name itself.
        "1700000000000002_data.part", "holiday_2024.zip", "12_x", "1796481297679914", "notes.txt", "1796481297679914-data.part", "17964812976799141796481297679914_a",
    ];
    let gone = downloader::forgotten_parts(names.iter().copied(), &[1700000000000002], 1800000000000000);
    assert_eq!(gone, ["1796481297679914_data.part", "1796481297679914_data.part.offset", "1797580022873061_ytdlp", "1797580022873061_hls.part", "1700000000000001_video.done"]);
    // A download that starts while the folder is being looked through is newer than the look.
    assert!(downloader::forgotten_parts(["1797580022873061_data.part"].into_iter(), &[], 1797580022873061).is_empty());
}

/// One entry per visit: a page that changes its title, or reports itself twice, is one visit.
#[test]
fn history_keeps_one_entry_per_visit() {
    let mut h: Vec<state::HistoryEntry> = Vec::new();
    state::note_visit(&mut h, "https://a.example/", "Loading", 100);
    state::note_visit(&mut h, "https://a.example/", "A", 103);
    state::note_visit(&mut h, "https://a.example/", "", 104);
    assert_eq!((h.len(), h[0].title.as_str(), h[0].visited_at), (1, "A", 100));
    state::note_visit(&mut h, "https://b.example/", "", 200);
    state::note_visit(&mut h, "https://a.example/", "A", 300);
    assert_eq!(h.iter().map(|e| (e.url.as_str(), e.visited_at)).collect::<Vec<_>>(), [("https://a.example/", 300), ("https://b.example/", 200), ("https://a.example/", 100)]);
    assert_eq!(h[1].title, "https://b.example/", "no title yet: the address");
    // The same page again much later is a visit of its own.
    state::note_visit(&mut h, "https://a.example/", "A", 300 + 1801);
    assert_eq!(h.len(), 4);
    for i in 0..state::HISTORY_CAP as u64 + 10 {
        state::note_visit(&mut h, &format!("https://n{i}.example/"), "n", 5000 + i);
    }
    assert_eq!(h.len(), state::HISTORY_CAP);
    assert!(state::HISTORY_CAP >= 2000, "250 pages were a day or two");
}

#[test]
fn typed_text_is_an_address_only_when_it_is_one() {
    let g = GlobalSettings::default();
    let go = |t: &str| sanitize_url(t, &g);
    for (typed, want) in [
        ("example.com", "https://example.com/"),
        ("Example.COM/Path?x=1", "https://example.com/Path?x=1"),
        ("HTTP://Example.com", "http://example.com/"),
        ("example.com:8443/a", "https://example.com:8443/a"),
        ("prothomalo.com.bd", "https://prothomalo.com.bd/"),
        ("main.rs", "https://main.rs/"),
        // No certificate exists for these, so they are opened as they are served.
        ("localhost", "http://localhost/"),
        ("localhost:3000/app", "http://localhost:3000/app"),
        ("192.168.0.1", "http://192.168.0.1/"),
        ("127.0.0.1:8080/x", "http://127.0.0.1:8080/x"),
        ("[::1]:8080", "http://[::1]:8080/"),
        ("router.local", "http://router.local/"),
        ("nas:5000", "http://nas:5000/"),
        ("wiki.corp/start", "http://wiki.corp/start"),
    ] {
        assert_eq!(go(typed), want, "{typed}");
    }
    for search in ["node.js", "3.14", "report.docx", "naim@example.com", "10:30", "python:3", "what is example.com", "c++", "localhost help", "a..b", "...", "javascript:alert(1)"] {
        assert_eq!(go(search), sanitizer::search_url(search, &g), "{search}");
    }
}

/// A list is joined from up to 22 files on servers of their own. Each keeps its place and its
/// server's version mark, so an update downloads only what changed, and one server that does not
/// answer no longer holds back the other 21 (YouTube's fixes among them).
#[test]
fn list_sources_are_kept_apart() {
    let src = |url: &str, version: &str, text: &str| blocker::Source { url: url.into(), version: version.into(), text: text.into() };
    let parts = vec![
        src("https://one.example/a.txt", "W/\"5f4cd\"", "! Title: A\n||a.example^\n"),
        src("https://two.example/b.txt", "Sun, 27 Dec 2026 16:43:53 GMT", "||b.example^\n\n##.ad\n"),
        src("https://three.example/c.txt", "", "||c.example^\n"),
    ];
    let joined = blocker::join_sources(&parts);
    assert_eq!(blocker::split_sources(&joined), parts);
    let (e, rules) = blocker::build_engine(&[joined.clone()]);
    assert_eq!(rules, 4, "the marks are comments to the engine");
    assert!(e.check_network_request(&adblock::request::Request::new("https://b.example/x.js", "https://s.example/", "script", "GET").unwrap()).should_block());
    // A list from before v2.56.0 has no marks: everything is downloaded once.
    assert!(blocker::split_sources("||a.example^\n").is_empty());
    // No file can pass a part of itself off as another source.
    let odd = blocker::join_sources(&[src("https://one.example/a.txt", "v", "||a.example^\n! shunno source https://two.example/b.txt\tv\n||evil.example^\n")]);
    let back = blocker::split_sources(&odd);
    assert_eq!((back.len(), back[0].text.as_str()), (1, "||a.example^\n||evil.example^\n"));
}

#[test]
fn list_downloads_are_unpacked_with_a_limit() {
    use std::io::Write;
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&vec![b'a'; 200_000]).unwrap();
    let packed = z.finish().unwrap();
    assert!(packed.len() < 2000);
    assert_eq!(blocker::unpack(&packed, 200_000).unwrap().len(), 200_000);
    assert!(blocker::unpack(&packed, 199_999).is_err(), "stops at the limit, whatever the file claims");
    assert!(blocker::unpack(&packed[..packed.len() / 2], 300_000).is_err(), "cut off");
    assert!(blocker::unpack(b"not gzip", 100).is_err());
}

/// YouTube's rules live in a few small files that change by the hour.
#[test]
fn youtube_fixes_arrive_within_hours_and_lists_daily() {
    let quick: Vec<&str> = blocker::BRAVE_DEFAULT_ADBLOCK.iter().copied().filter(|u| blocker::is_quick_source(u)).collect();
    for f in ["quick-fixes.txt", "filters/filters.txt", "filters/unbreak.txt", "brave-specific.txt", "brave-unbreak.txt"] {
        assert!(quick.iter().any(|u| u.ends_with(f)), "{f}");
    }
    assert!(quick.iter().all(|u| u.starts_with("https://raw.githubusercontent.com/")) && quick.len() < 9);
    let day = 86_400;
    let mut s = blocker::FilterSettings { last_update: 10 * day, last_quick: 10 * day, ..Default::default() };
    assert_eq!(s.interval_days, 1);
    let due = |s: &blocker::FilterSettings, now: u64| blocker::update_due(s, now);
    assert_eq!(due(&s, 10 * day + 7 * 3600), None);
    assert_eq!(due(&s, 10 * day + 8 * 3600), Some(blocker::Update::Quick));
    assert_eq!(due(&s, 11 * day), Some(blocker::Update::All));
    s.last_quick = 10 * day + 9 * 3600;
    assert_eq!(due(&s, 10 * day + 10 * 3600), None);
    // The user's own choice of days holds for the big lists; the small fixes still come.
    s.interval_days = 14;
    assert_eq!(due(&s, 12 * day), Some(blocker::Update::Quick));
    s.auto_update = false;
    assert_eq!(due(&s, 90 * day), None);
    // Never updated, or a clock set back.
    let new = blocker::FilterSettings::default();
    assert_eq!(due(&new, 10 * day), Some(blocker::Update::All));
    let ahead = blocker::FilterSettings { last_update: 20 * day, last_quick: 20 * day, ..Default::default() };
    assert_eq!(due(&ahead, 10 * day), Some(blocker::Update::All));
    // "Every 4 days" was the preset until v2.55.0: whoever never changed it gets the new one.
    let old: blocker::FilterSettings = serde_json::from_str(r#"{"interval_days":4,"catalog_rev":2}"#).unwrap();
    assert_eq!(old.normalized().interval_days, 1);
    let chosen: blocker::FilterSettings = serde_json::from_str(r#"{"interval_days":7,"catalog_rev":2}"#).unwrap();
    assert_eq!(chosen.normalized().interval_days, 7);
    let kept: blocker::FilterSettings = serde_json::from_str(r#"{"interval_days":4,"catalog_rev":3}"#).unwrap();
    assert_eq!(kept.normalized().interval_days, 4);
}

/// A page opens a window because the user clicked, or it has to ask (once per site).
#[test]
fn popups_need_a_click() {
    use permissions::{popup_rule, Decision, Popup};
    let go = |url: &str, clicked: bool, saved: Option<Decision>| popup_rule(url, clicked, true, saved);
    assert_eq!(go("https://login.example/", true, None), Popup::Open);
    assert_eq!(go("https://login.example/", true, Some(Decision::Block)), Popup::Open, "a link the user clicked is no pop-up");
    for url in ["https://a.example/", "about:blank", "", "https://a.example/?next=oauth"] {
        assert_eq!(go(url, false, None), Popup::Ask, "{url}");
        assert_eq!(go(url, false, Some(Decision::Allow)), Popup::Open);
        assert_eq!(go(url, false, Some(Decision::Block)), Popup::Refuse);
    }
    // Pop-up ad networks: not even when a click anywhere on the page opens them.
    assert_eq!(go("https://serve.popads.net/c", true, None), Popup::Refuse);
    assert_eq!(go("https://news.example/?about=popads.net", true, None), Popup::Open, "only the host counts");
    // Mail, phone and other programs' links open nothing here: the page's own tab hands them over.
    assert_eq!(go("mailto:a@b.example", true, None), Popup::HandOver);
    assert_eq!(go("tel:123", false, None), Popup::Refuse);
    // Switched off in Settings: everything opens, as the user wants.
    assert_eq!(popup_rule("https://a.example/", false, false, None), Popup::Open);
    assert!(permissions::KINDS.iter().any(|k| k.0 == "popups"), "listed and changeable in Settings");
}

#[test]
fn popups_become_tabs_that_keep_their_opener() {
    // Sign in, payment and bank windows talk to the page that opened them (window.opener) and close
    // themselves. No window of WebView2's own is left: it would have neither address nor blocker.
    let main = app_source();
    let h = main.split("NewWindowRequestedEventHandler::create(").nth(1).unwrap().split("add_NewWindowRequested(").next().unwrap();
    assert!(h.find("args.SetHandled(true)").unwrap() < h.find("GetDeferral()").unwrap(), "refused unless something below says otherwise");
    assert!(h.contains("IsUserInitiated"));
    assert!(main.contains("p.args.SetNewWindow(&core2)") && main.contains("add_WindowCloseRequested("));
    assert_eq!(main.matches("with_new_window_req_handler").count(), 1, "only for Shunno's own pages, which open none");
}

/// Tabs come back after a crash as well as after a normal end, pinned ones pinned.
#[test]
fn a_saved_session_keeps_titles_and_pins() {
    let t = state::SavedTab { title: "A".into(), url: "https://a.example/".into(), pinned: true, active: true, ..Default::default() };
    let json = serde_json::to_string(&t).unwrap();
    assert_eq!(serde_json::from_str::<state::SavedTab>(&json).unwrap(), t);
    let old: state::SavedTab = serde_json::from_str(r#"{"title":"B","url":"https://b.example/"}"#).unwrap();
    assert!(!old.pinned && !old.active);
    // The tab that was in front comes back in front.
    assert_eq!(state::front_tab(&[old.clone(), t.clone(), old.clone()]), 1);
    assert_eq!(state::front_tab(&[old.clone(), old.clone()]), 0);
    assert_eq!(state::front_tab(&[]), 0);
    let main = app_source();
    let tick = main.split("Event::UserEvent(AppEvent::SleepCheck) => {").nth(1).unwrap().split("Event::UserEvent(AppEvent::ToggleFullscreen)").next().unwrap();
    assert!(tick.contains("save_session(&open)"), "written every minute when it changed, not only when Shunno is closed");
    // Only the tab in front is loaded at the start; the others when they are opened.
    assert!(main.contains("webview: TabView(None),"));
}

/// The web engine ending is noticed, noted in crash.log, and Shunno comes back with its tabs.
#[test]
fn engine_failures_are_noticed() {
    let main = app_source();
    let h = main.split("fn watch_engine(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(h.contains("add_ProcessFailed(") && h.contains("crashlog::write("));
    assert!(!h.contains(".Source("), "no page address goes into the log");
    // Every kind of view: tabs, both toolbars, Little Shunno's bar.
    assert!(main.matches("watch_engine(").count() >= 5);
    // The next Shunno waits for this one to be gone. Until then the profile is taken: it would hand
    // over to the one that is ending, and none would be left.
    let args = |a: &str| state::restart_args(a.split(' ').map(str::to_string));
    assert_eq!(args("--profile=default --after=4711 --crashed"), state::Restart { after: Some(4711), crashed: true, again: false });
    assert_eq!(args("--after=4711 --crashed-again"), state::Restart { after: Some(4711), crashed: true, again: true });
    assert_eq!(args("--after=x https://a.example/?--crashed"), state::Restart::default());
    assert!(main.find("wait_for_process(pid);").unwrap() < main.find("little::hand_off_to_running_instance(").unwrap());
    assert_eq!(main.matches("--after={}").count(), 2, "after a crash and after an update");
    assert!(main.contains("wry::webview_version()"), "a missing engine is said, not left as a window that never opens");
    // The toolbar's page asks for its state when it has loaded, at the start and after a failure.
    assert!(include_str!("../src/ui_chrome.rs").contains("send('REFRESH_UI')"));
    // Back, Forward and Reload are the engine's own: a page could redefine history.back(), and a
    // page that crashed runs no script at all.
    for gone in ["history.back()", "history.forward()", "location.reload()"] {
        assert!(!main.contains(gone), "{gone}");
    }
}

/// The toolbar's page is Shunno itself: nothing may take its place or run beside it.
#[test]
fn nothing_replaces_the_toolbar_page() {
    let main = app_source();
    let little = include_str!("../src/little.rs");
    assert_eq!(main.matches(".with_html(").count(), main.matches("= lock_own_page(").count(), "every page of Shunno's own");
    let lock = main.split("fn lock_own_page(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(lock.contains("with_navigation_handler(") && lock.contains("with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)") && lock.contains("with_browser_accelerator_keys(false)"));
    let ui = include_str!("../src/ui_chrome.rs");
    for page in [ui, little] {
        let csp = page.split("http-equiv=\"Content-Security-Policy\" content=\"").nth(1).expect("a policy").split('"').next().unwrap();
        assert!(csp.starts_with("default-src 'none'") && !csp.contains("http") && !csp.contains('*'), "{csp}");
    }
}

/// What the address bar stresses, and what it warns about.
#[test]
fn the_address_bar_knows_whose_page_it_is() {
    use sanitizer::{is_unencrypted, site_name};
    for (host, site) in [
        ("www.bbc.co.uk", "bbc.co.uk"),
        ("accounts.google.com.sign-in.example", "sign-in.example"),
        ("naim.github.io", "naim.github.io"),
        ("github.io", "github.io"),
        ("localhost", "localhost"),
        ("192.168.0.1", "192.168.0.1"),
        ("[2001:db8::1]", "[2001:db8::1]"),
        ("", ""),
    ] {
        assert_eq!(site_name(host), site, "{host}");
    }
    for u in ["http://example.org/", "http://192.168.0.1/", "http://localhost.evil.example/", "HTTP://EXAMPLE.ORG"] {
        assert!(is_unencrypted(u), "{u}");
    }
    for u in ["https://example.org/", "http://localhost:3000/", "http://127.0.0.1/x", "http://[::1]/", "file:///C:/a.html", "shunno://newtab", "about:blank", "chrome-extension://abc/x.html"] {
        assert!(!is_unencrypted(u), "{u}");
    }
    // A page the user went on to although its certificate is wrong is marked too.
    let main = app_source();
    assert!(main.contains("add_ServerCertificateErrorDetected(") && main.contains("insecure: is_insecure(&active_url),"));
}

/// yt-dlp and FFmpeg read files that strangers made, and sites change: Shunno's own copies follow
/// the newest release.
#[test]
fn helper_tools_are_kept_up_to_date() {
    use downloader::{is_ffmpeg, put_in_place, sum_for};
    let sums = format!("{}  yt-dlp\n{} *yt-dlp.exe\n{}  yt-dlp_linux\n", "a".repeat(64), "B".repeat(64), "c".repeat(64));
    assert_eq!(sum_for(&sums, "yt-dlp.exe"), Some("b".repeat(64)));
    assert_eq!(sum_for(&format!("{}\n", "d".repeat(64)), "x.zip"), Some("d".repeat(64)), "a lone checksum");
    assert_eq!(sum_for("<html>not found</html>", "x.zip"), None);
    assert_eq!(sum_for(&sums, "other.exe"), None);

    let says = "ffmpeg version 9.1-essentials_build-www.gyan.dev Copyright (c) 2000-2026 the FFmpeg developers\nbuilt with gcc";
    assert!(is_ffmpeg(says, "9.1\n"));
    for other in ["9.1.1", "9", "9.2", "1-essentials"] {
        assert!(!is_ffmpeg(says, other), "{other}");
    }
    assert!(is_ffmpeg(says, "<html>"), "an answer that is no version changes nothing");

    // A program that is running cannot be overwritten, only renamed (here: a folder in its place).
    let dir = std::env::temp_dir().join(format!("shunno_tool_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("tool.exe").join("busy")).unwrap();
    std::fs::write(dir.join("new"), "2").unwrap();
    put_in_place(&dir.join("new"), &dir.join("tool.exe")).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("tool.exe")).unwrap(), "2");
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Up to date" is said only when the release page said so.
#[test]
fn a_missing_update_manifest_is_not_called_up_to_date() {
    let u = include_str!("../src/updater.rs");
    let nf = u.split("StatusCode::NOT_FOUND {").nth(1).unwrap().split('}').next().unwrap();
    assert!(nf.contains("Err(fail("), "{nf}");
}

/// Only a push to main publishes: not a pull request, and not a run started by hand on some branch.
#[test]
fn only_main_publishes() {
    let ci = include_str!("../.github/workflows/main.yml").replace("\r\n", "\n");
    assert!(ci.contains("PUBLISH: ${{ github.event_name == 'push' && github.ref == 'refs/heads/main' }}"));
    let steps: Vec<&str> = ci.split("\n      - ").collect();
    let outward: Vec<_> = steps.iter().filter(|s| s.starts_with("name:") && (s.contains("secrets.") || s.contains("softprops/"))).collect();
    assert!(outward.len() >= 4, "{}", outward.len());
    for s in outward {
        assert!(s.contains("if: env.PUBLISH == 'true'"), "{}", s.lines().next().unwrap());
    }
    assert!(!ci.contains("!= 'pull_request'"));
    // Read only, but for the job that publishes.
    let head = ci.split("jobs:").next().unwrap();
    assert!(head.contains("contents: read") && !head.contains("contents: write"));
    assert_eq!(ci.matches("contents: write").count(), 1);
    // Every action by commit.
    for l in ci.lines().filter(|l| l.contains("uses: ")) {
        let at = l.split('@').nth(1).unwrap().split(' ').next().unwrap();
        assert_eq!(at.len(), 40, "{l}");
    }
}

/// An exception counts whichever set of lists it is in: "My filters" can let through what the lists block.
#[test]
fn my_filters_can_allow_what_the_lists_block() {
    let (e, _) = blocker::Engines::build(
        &[("||ads.example^\n@@||cdn.example/ok.js".to_string(), true)],
        &[("@@||ads.example/allowed.js\n||cdn.example^\n@@||news.example/own-ads.js\n||news.example/own-ads.js".to_string(), false)],
    );
    let blocked = |url: &str| e.check(&adblock::request::Request::new(url, "https://news.example/", "script", "GET").unwrap()) != blocker::Verdict::Allow;
    assert!(blocked("https://ads.example/other.js") && blocked("https://cdn.example/other.js"));
    assert!(!blocked("https://ads.example/allowed.js"), "blocked by the lists, allowed by the user");
    assert!(!blocked("https://cdn.example/ok.js"), "blocked by one set of lists, allowed by the other");
}

/// A rule can name a stand-in for what it blocks ($redirect): video players and shops that wait for
/// the blocked script go on with it. 1,550 rules of the default lists do.
#[test]
fn a_blocked_file_is_replaced_by_the_stand_in_its_rule_names() {
    use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};
    use blocker::Verdict;
    let res = |name: &str, alias: &str, mime, text: &str| Resource {
        name: name.into(),
        aliases: vec![alias.into()],
        kind: ResourceType::Mime(mime),
        content: b64(text),
        dependencies: vec![],
        permission: PermissionMask::default(),
    };
    let (mut e, _) = blocker::Engines::build(
        &[("||ads.example/ima.js$script,redirect=noopjs\n||ads.example/x.js$script\n||ads.example^$xhr\n@@||ads.example/free.js".to_string(), true)],
        &[("||ads.example/free.js$script,redirect=noopjs\n*$xhr,redirect-rule=nooptext\n||own.example^$redirect=missing.js".to_string(), false)],
    );
    e.use_resources(&[res("noop.js", "noopjs", MimeType::ApplicationJavascript, "(function(){})();"), res("noop.txt", "nooptext", MimeType::TextPlain, "")]);
    let check = |url: &str, kind: &str| e.check(&adblock::request::Request::new(url, "https://news.example/", kind, "GET").unwrap());
    assert_eq!(check("https://ads.example/ima.js", "script"), Verdict::Replace("application/javascript".into(), b"(function(){})();".to_vec()));
    assert_eq!(check("https://ads.example/x.js", "script"), Verdict::Block);
    assert_eq!(check("https://ads.example/beacon", "xmlhttprequest"), Verdict::Replace("text/plain".into(), vec![]), "named by a rule of the other lists");
    assert_eq!(check("https://good.example/data", "xmlhttprequest"), Verdict::Allow, "a stand-in alone blocks nothing");
    assert_eq!(check("https://ads.example/free.js", "script"), Verdict::Allow);
    assert_eq!(check("https://own.example/a.js", "script"), Verdict::Block, "a stand-in we do not have");
    // An advertisement's frame is left empty; an error page would be drawn in its place.
    let main = app_source();
    assert!(main.contains("blocker::Verdict::Block if req_type == \"subdocument\" => (\"text/html\".into(), Vec::new())"));
}

/// Rules that do more than hide a selector: 1,900 of the default lists, such as those that let a page
/// scroll again once its cookie wall is hidden.
#[test]
fn style_text_and_action_rules_reach_the_page() {
    let rules = "shop.example##body:style(overflow: auto !important)\nshop.example##.box:has-text(/^Ad$/) > .in\nshop.example##.x:style(background: url(https://t.example/p))\nother.example##.y:remove()\nshop.example##.kept:remove()\nshop.example#@#.kept:remove()";
    let (e, _) = blocker::Engines::build(&[(rules.to_string(), true)], &[("shop.example##.wall:upward(2):remove()".to_string(), false)]);
    let c = e.cosmetic("https://shop.example/", &[], &[], true);
    assert_eq!(c.css, "body{overflow: auto !important}\n", "a style that would load something is refused");
    let mut actions = c.actions.clone();
    actions.sort();
    // What tests/page/run.py feeds the page script with has this form.
    assert_eq!(
        actions,
        [
            r#"{"selector":[{"type":"css-selector","arg":".box"},{"type":"has-text","arg":"/^Ad$/"},{"type":"css-selector","arg":" > .in"}]}"#,
            r#"{"selector":[{"type":"css-selector","arg":".wall"},{"type":"upward","arg":"2"}],"action":{"type":"remove"}}"#,
        ]
    );
    assert!(e.cosmetic("https://shop.example/", &["a".into()], &[], false).actions.is_empty(), "once per page");
    assert!(app_source().contains("if !c.css.is_empty() || !c.generic || !c.actions.is_empty() {"));
}

/// Cookies and stored files of every site can be deleted in one go, not only a site at a time.
#[test]
fn cookies_and_cache_can_be_cleared() {
    let main = app_source();
    let ui = include_str!("../src/ui_chrome.rs");
    assert!(ui.contains("send('CLEAR_ALL_SITE_DATA')"));
    let h = main.split("cmd == \"CLEAR_ALL_SITE_DATA\" {").nth(1).unwrap().split("} else if").next().unwrap();
    assert!(h.contains("COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE") && h.contains("COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE") && h.contains("&chrome_wv"));
}

/// Ctrl+click and the middle button open a tab without leaving the page, as in every browser.
#[test]
fn a_link_can_open_behind_the_page() {
    let main = app_source();
    let nw = main.split("Event::UserEvent(AppEvent::NewWindow(id, opener_id)) => {").nth(1).unwrap().split("AppEvent::CloseSelf(tab_id)").next().unwrap();
    assert!(nw.contains("let behind = w.behind ||") && nw.matches(", behind);").count() == 2);
    assert!(main.split("if !$behind {").nth(1).unwrap().split('}').next().unwrap().contains("active_tab_idx = tabs.len() - 1;"));
}

/// The notices of the open source parts go with the EXE, and the app says where they are.
#[test]
fn licenses_are_published_with_the_exe() {
    let ci = include_str!("../.github/workflows/main.yml");
    assert_eq!(ci.matches("release-exe/THIRD_PARTY_LICENSES.txt").count(), 2, "made and published");
    let notices = include_str!("../THIRD_PARTY_NOTICES.md");
    let lock = include_str!("../Cargo.lock");
    for mpl in ["adblock", "selectors", "cssparser", "cssparser-macros", "dtoa-short", "option-ext"] {
        assert!(lock.contains(&format!("name = \"{mpl}\"")) && notices.contains(&format!("`{mpl}`")), "{mpl}");
    }
    assert!(notices.contains("GPL-3.0") && include_str!("../src/ui_chrome.rs").contains("THIRD_PARTY_NOTICES.md"));
}

/// Up to 5,000 visits are one file: written once for all pages of the last seconds, not two or three
/// times for each, and at the end.
#[test]
fn history_is_written_in_one_go() {
    let main = app_source();
    let change = main.split("state::note_visit(&mut history").nth(1).unwrap().split("push_chrome_state(").next().unwrap();
    assert!(change.contains("HISTORY_DUE.swap(true") && !change.contains("save_history_ordered("));
    let end = main.split("if let Event::LoopDestroyed = event {").nth(1).unwrap().split("return;").next().unwrap();
    assert!(end.contains("save_history_if_due(None, &history);"));
    assert!(main.contains("Event::UserEvent(AppEvent::SaveHistory) => {"));
    let clear = main.split("cmd == \"CLEAR_HISTORY\" {").nth(1).unwrap().split("} else if").next().unwrap();
    assert!(clear.contains("save_history_ordered(None, Vec::new());"));
}

/// One tab as the engine drives it: `there` is WebView2's Source, `shown` what the address bar says.
struct Tab1 {
    p: state::Place,
    there: String,
    shown: String,
}
impl Tab1 {
    fn at(url: &str) -> Self {
        let mut t = Tab1 { p: Default::default(), there: "about:blank".into(), shown: String::new() };
        t.asks(url);
        t.loads(1, url, true);
        t
    }
    /// A window that a page opened.
    fn of_page() -> Self {
        let mut p = state::Place::default();
        p.of_page = true;
        Tab1 { p, there: "about:blank".into(), shown: "about:blank".into() }
    }
    fn tell(&mut self) {
        if let Some(a) = self.p.address(&self.there) {
            self.shown = a;
        }
    }
    /// The user types an address, opens a bookmark, a new tab ...
    fn asks(&mut self, url: &str) {
        self.shown = url.into();
        self.p.ahead();
        self.p.sent();
    }
    fn starts(&mut self, id: u64, by_user: bool) {
        self.p.starts(id, by_user, false);
        self.tell();
    }
    fn arrives(&mut self, id: u64, url: &str) {
        let url = if url == "shunno://newtab" { "about:blank" } else { url };
        if self.there != url {
            self.there = url.into(); // SourceChanged comes only for another address
            self.p.arrives(None);
            self.tell();
        }
        self.p.arrives(Some(id)); // ContentLoading
        self.tell();
    }
    fn ends(&mut self, id: u64) {
        self.p.ends(id);
        self.tell();
    }
    fn loads(&mut self, id: u64, url: &str, by_user: bool) {
        self.starts(id, by_user);
        self.arrives(id, url);
        self.ends(id);
    }
}

#[test]
fn the_address_shown_is_that_of_the_page_on_screen() {
    // A page starts to open a bank whose server never answers: the page itself is still there.
    let mut t = Tab1::at("https://page.example/");
    assert_eq!(t.shown, "https://page.example/");
    assert!(!t.p.loading);
    t.starts(2, false);
    assert_eq!(t.shown, "https://page.example/");
    assert!(t.p.loading);
    t.starts(3, true); // the same by a click
    assert_eq!(t.shown, "https://page.example/");
    t.arrives(3, "https://bank.example/");
    assert_eq!(t.shown, "https://bank.example/");
    t.ends(3);
    assert!(!t.p.loading);

    // A link that turns out to be a download: nothing has changed on screen.
    t.starts(4, true);
    t.ends(4);
    assert_eq!((t.shown.as_str(), t.p.loading), ("https://bank.example/", false));

    // Where the user goes is shown at once, also when an older page still finishes meanwhile ...
    t.starts(5, false);
    t.asks("https://typed.example/");
    assert_eq!(t.shown, "https://typed.example/");
    t.ends(5);
    t.starts(6, true);
    t.there = "https://bank.example/#moved".into();
    t.p.moved();
    t.tell();
    assert_eq!((t.shown.as_str(), t.p.loading), ("https://typed.example/", true));
    t.arrives(6, "https://typed.example/home");
    assert_eq!(t.shown, "https://typed.example/home");
    t.ends(6);
    // ... and no longer when it was a download.
    t.asks("https://typed.example/file.zip");
    t.starts(7, true);
    assert_eq!(t.shown, "https://typed.example/file.zip");
    assert!(!t.p.went_back());
    t.ends(7);
    assert_eq!(t.shown, "https://typed.example/home");
    // Then the tab gets the title of the page on screen again (told once).
    assert!(t.p.went_back() && !t.p.went_back());

    // The page on screen starts something else instead: what the user typed is not what comes.
    t.asks("https://bank.example/");
    t.starts(8, true);
    t.starts(9, false);
    assert_eq!(t.shown, "https://typed.example/home");
    // The same before the engine has started what the user asked for.
    t.asks("https://bank.example/");
    t.starts(10, false);
    assert_eq!(t.shown, "https://typed.example/home");
    // "Leave this page?" - "Cancel": it never starts.
    t.asks("https://bank.example/");
    assert!(t.p.not_started());
    t.tell();
    assert_eq!((t.shown.as_str(), t.p.loading), ("https://typed.example/home", false));
    assert!(!t.p.not_started() && t.p.went_back());
    t.asks("https://typed.example/other");
    t.loads(11, "https://typed.example/other", true);
    assert!(!t.p.went_back());

    // A place on the same page: no new document, and no start either.
    t.asks("https://typed.example/home");
    t.loads(12, "https://typed.example/home", true);
    t.asks("https://typed.example/home#x");
    t.there = "https://typed.example/home#x".into();
    t.p.moved();
    t.tell();
    assert_eq!((t.shown.as_str(), t.p.loading), ("https://typed.example/home#x", false));
    assert!(t.p.went_back()); // the same page, and its title
    t.there = "https://typed.example/home#y".into();
    t.p.moved();
    t.tell();
    assert_eq!(t.shown, "https://typed.example/home#y");
}

#[test]
fn an_empty_page_is_a_new_tab_a_warning_or_what_another_page_writes_there() {
    // Shunno's New Tab page, a download typed there, and going back to it.
    let mut t = Tab1::at("shunno://newtab");
    assert_eq!(t.shown, "shunno://newtab");
    t.asks("https://a.example/file.zip");
    t.starts(2, true);
    t.ends(2);
    assert_eq!(t.shown, "shunno://newtab");
    t.asks("https://a.example/");
    t.loads(3, "https://a.example/", true);
    t.loads(4, "about:blank", true);
    assert_eq!(t.shown, "shunno://newtab");

    // A page opens a window for a bank and writes into it before the bank has answered,
    let mut w = Tab1::of_page();
    w.starts(1, true);
    assert_eq!(w.shown, "about:blank");
    w.arrives(1, "https://bank.example/");
    w.ends(1);
    assert_eq!(w.shown, "https://bank.example/");
    // or takes it to an empty page again and writes there.
    w.starts(2, false);
    assert_eq!(w.shown, "https://bank.example/");
    w.arrives(2, "about:blank");
    assert_eq!(w.shown, "about:blank");
    // The user can turn such a window into a New Tab all the same.
    w.asks("shunno://newtab");
    w.loads(3, "about:blank", true);
    assert_eq!(w.shown, "shunno://newtab");

    // The warning before a site without encryption shows that site's address, until something else
    // is there, even if the engine calls that about:blank as well.
    w.asks("http://old.example/");
    w.p.starts(4, true, true); // stopped: https is tried first
    w.tell();
    assert_eq!(w.shown, "http://old.example/");
    w.p.sent();
    w.starts(5, true);
    assert_eq!(w.shown, "http://old.example/");
    w.arrives(5, "https://old.example/"); // the engine's error page
    w.ends(5);
    w.p.covers("http://old.example/"); // Shunno draws its warning into that page
    w.tell();
    assert_eq!(w.shown, "http://old.example/");
    w.starts(60, false); // "Continue" there replaces it
    assert_eq!(w.shown, "http://old.example/");
    w.arrives(60, "http://old.example/home");
    assert_eq!(w.shown, "http://old.example/home");
    // The secure address led back to the http one: there is no such page, the warning is one.
    w.p.warn("http://old.example/");
    w.starts(6, true);
    w.arrives(6, "about:blank");
    w.ends(6);
    assert_eq!(w.shown, "http://old.example/");
    w.starts(7, false);
    w.arrives(7, "about:blank");
    assert_eq!(w.shown, "about:blank");

    // A page's own way to an http site while the user waits for another one.
    let mut t = Tab1::at("https://page.example/");
    t.asks("https://bank.example/");
    t.starts(2, true);
    t.p.starts(3, false, true);
    t.tell();
    t.p.sent();
    t.starts(4, true);
    assert_eq!(t.shown, "https://page.example/");
}

/// The engine's events reach `state::Place`, and nothing else sets a tab's address from a page.
#[test]
fn addresses_and_page_messages_come_from_the_engine() {
    let main = app_source();
    let nav = main.split(".with_navigation_handler(move |nav_url| {").nth(1).unwrap().split(".build()?").next().unwrap();
    assert!(!nav.contains("TabUrlChanged"), "a page that only starts to load must not change the address");
    let hooks = main.split("fn attach_native_webview2_hooks(").nth(1).unwrap().split("#[cfg(not(windows))]").next().unwrap();
    for part in ["p.starts(", "p.arrives(None)", "p.arrives(Some(", "p.moved()", "p.ends(", "add_ContentLoading("] {
        assert!(hooks.contains(part), "{part}");
    }
    // Shunno's own warning (NavigateToString) is not "initiated by the user" for the engine. Pages
    // cannot open a data: address in a tab.
    assert!(hooks.contains("by_user.as_bool() || uri.starts_with(\"data:\")"));
    // wry reads a page's address with a parser that refuses blob:, file:/// and very long ones, and
    // ends the program then (http::Request ... unwrap).
    let tab = main.split("\nfn create_tab_webview(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(!tab.contains("with_ipc_handler") && tab.contains("listen_to_page(&wv, tab_id"));
    let listen = main.split("fn listen_to_page(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(listen.contains("WebMessageReceivedEventHandler") && listen.contains("constant_time_eq(") && listen.contains("args.Source("));
    // What a message is about is the page that sent it, not whatever the tab shows by then.
    let msgs = main.split("Event::UserEvent(AppEvent::ContentIpc(tab_id, from, msg)) => {").nth(1).unwrap();
    let msgs = msgs.split("\n            Event::UserEvent(").next().unwrap();
    assert!(!msgs.contains("t.url.clone()") && !msgs.contains("tab.url = "));
    // A window that a page opened is empty at first, and that page can write in it.
    let open = main.split("macro_rules! open_tab {").nth(1).unwrap().split("\n        }\n").next().unwrap();
    assert!(open.contains("p.of_page") && open.contains("about:blank"));
}

/// The text with the password runs in the page only if that is still the site it is for.
#[test]
fn a_password_goes_only_to_the_page_it_was_asked_for() {
    let main = app_source();
    let on = main.split("fn page_call_on(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(on.contains("location.origin===") && on.contains("page_call(name, args)"));
    let fill = main.split("msg.strip_prefix(\"PW_FILL:\")").nth(1).unwrap().split("} else if").next().unwrap();
    assert!(fill.contains("page_call_on(&origin, \"PwFill\""));
    let ask = main.split("msg == \"PW_QUERY\" {").nth(1).unwrap().split("} else if").next().unwrap();
    assert!(ask.contains("page_call_on(&origin, \"PwAccounts\""));
}

/// The toolbar is told when the page in front loads, and can stop it.
#[test]
fn loading_is_shown_and_can_be_stopped() {
    let main = app_source();
    assert!(main.contains("loading: active_loading,") && main.contains("place(t.id, |p| p.loading)"));
    let stop = main.split("cmd == \"STOP\" {").nth(1).unwrap().split("} else if").next().unwrap();
    assert!(stop.contains("Go::Stop") && main.contains("Go::Stop => core.Stop(),"));
}

/// WebView2 enlarges a video only to its own view and tells the host. The host makes that the whole
/// screen, says which site did it, and comes back when the page, the tab or the user leaves.
#[test]
fn a_page_can_fill_the_screen_and_the_user_is_told() {
    let main = app_source();
    let hooks = main.split("fn attach_native_webview2_hooks(").nth(1).unwrap().split("#[cfg(not(windows))]").next().unwrap();
    assert!(hooks.contains("add_ContainsFullScreenElementChanged(") && hooks.contains("AppEvent::PageFullscreen(tab_id, "));
    let on = main.split("Event::UserEvent(AppEvent::PageFullscreen(tab_id, on)) => {").nth(1).unwrap();
    let on = on.split("\n            Event::UserEvent(").next().unwrap();
    assert!(on.contains("apply_native_fullscreen(&window, true)") && on.contains("__fsNote("));
    // Another tab in front, or the tab closed: the window does not stay full screen for it.
    assert!(main.contains("PAGE_FS.with(|c| c.get().tab).is_some_and(|id| tabs.get(active_tab_idx).map(|t| t.id) != Some(id))"));
    // A page whose process ended cannot say that it leaves.
    assert!(main.contains("move || Some(AppEvent::PageFullscreen(tab_id, false))"));
    // The other half of a split does not cover the video.
    let layout = main.split("\nfn layout_webviews(").nth(1).unwrap().split("\n}\n").next().unwrap();
    assert!(layout.contains("let solo = PAGE_FS"));
}

/// Keys pressed in Little Shunno or in a Peek are about that view, not about the tab in the main window.
#[test]
fn keys_in_a_small_window_do_not_reach_the_main_one() {
    let main = app_source();
    assert!(main.contains("PageShortcut(usize, &'static str),") && main.contains("ToggleFullscreen(Option<usize>),"));
    let keys = main.split("Event::UserEvent(AppEvent::PageShortcut(view, id)) => {").nth(1).unwrap();
    let keys = keys.split("\n            Event::UserEvent(").next().unwrap();
    let little = keys.split("if little.as_ref().map(|l| l.id) == Some(view) {").nth(1).unwrap().split("\n                }\n").next().unwrap();
    assert!(little.contains("\"close-tab\" => little = None") && little.contains("return;"));
    // What acts on a page or on tabs is not passed on; what opens something shows the main window.
    assert!(little.contains("\"find\" | \"reader\" | \"bookmark\" | \"save-page\" | \"next-tab\" | \"prev-tab\" | \"sleep-tabs\" | \"bookmarks-bar\" => return,"));
    assert!(keys.contains("id == \"close-tab\" && peek_id() == Some(view)"));
    let full = main.split("Event::UserEvent(AppEvent::ToggleFullscreen(view)) => {").nth(1).unwrap();
    assert!(full.split("last_fs_toggle = ").next().unwrap().contains("elapsed()"));
    assert!(full.split("\n            Event::UserEvent(").next().unwrap().contains("little_full("));
}

/// A page that ends Shunno as soon as it is there must not do so at every start.
#[test]
fn a_start_that_ended_at_once_opens_a_new_tab_next_time() {
    use crashlog::ended_at_once;
    assert!(ended_at_once("1000 1000")); // never reached the first minute
    assert!(ended_at_once("1000 1059"));
    assert!(!ended_at_once("1000 1060"));
    assert!(!ended_at_once("1000 90000"));
    assert!(!ended_at_once("") && !ended_at_once("1000") && !ended_at_once("x y"));
    let main = app_source();
    assert!(main.contains("let at_once = crashlog::begin("));
    // (Not one more each time: a New Tab may be in front already.)
    assert!(main.contains("if (restart.again || at_once) && initial.get(state::front_tab(&initial)).is_none_or(|t| t.url != \"shunno://newtab\") {"));
    let end = main.split("if let Event::LoopDestroyed = event {").nth(1).unwrap().split("return;").next().unwrap();
    assert!(end.contains("crashlog::end();") && main.contains("crashlog::alive();"));
}

/// Back and Forward say whether there is anywhere to go.
#[test]
fn back_and_forward_are_off_when_there_is_nowhere_to_go() {
    let main = app_source();
    assert!(main.contains("can_back: ") && main.contains("can_forward: ") && main.contains("c.CanGoForward(&mut can)"));
    assert!(main.contains("add_HistoryChanged("));
}

/// The published versions start the new EXE after an update and end themselves, without telling it
/// which process to wait for. Handing over to one that is just closing would leave no Shunno at all.
#[test]
fn handing_over_to_a_closing_shunno_is_noticed() {
    let little = include_str!("../src/little.rs");
    let hand = little.split("pub fn hand_off_to_running_instance(url: Option<&str>) -> bool {").nth(1).unwrap().split("\n}\n").next().unwrap();
    let sent = hand.split("let taken = send_to_profile(").nth(1).unwrap().split("std::thread::sleep").next().unwrap();
    let (wait, leave) = (sent.find("if taken { STAYS_MS } else { 0 }").unwrap(), sent.find("return true;").unwrap());
    assert!(wait < leave && sent.contains("const STAYS_MS: u32 = 2000;"));
    let main = app_source();
    let restart = main.split("cmd == \"RESTART_FOR_UPDATE\" {").nth(1).unwrap().split("} else if cmd").next().unwrap();
    assert!(restart.contains("--after={}"));
}

/// An address can be 2 MB long; a page that keeps changing it must not fill the history file.
#[test]
fn history_does_not_keep_huge_addresses() {
    let mut h = Vec::new();
    state::note_visit(&mut h, &format!("https://a.example/{}", "x".repeat(8_000)), "ok", 1);
    state::note_visit(&mut h, &format!("https://a.example/{}", "x".repeat(9_000)), "too long", 2);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].title, "ok");
}

/// When the browser closes a panel by itself (a store opened from Extensions, full screen), the
/// toolbar page is told: otherwise a piece of it stays in the toolbar.
#[test]
fn a_panel_the_browser_closes_is_closed_in_the_toolbar_too() {
    let main = app_source();
    assert!(main.contains("if !drawer_open && panels.remove(&current_key) {") && main.contains("window.__panelGone && window.__panelGone()"));
    let open = main.split("cmd.starts_with(\"DRAWER_OPEN:\") {").nth(1).unwrap().split("} else if").next().unwrap();
    assert!(open.contains("panels.insert(current_key);"));
    let close = main.split("cmd == \"DRAWER_CLOSE\" {").nth(1).unwrap().split("} else if").next().unwrap();
    assert!(close.contains("panels.remove(&current_key);"));
    for (name, end) in [("AppEvent::PageFullscreen(tab_id, on)) => {", "apply_native_fullscreen(&window, true)"), ("AppEvent::ToggleFullscreen(view)) => {", "is_fullscreen = !is_fullscreen;")] {
        let h = main.split(name).nth(1).unwrap().split(end).next().unwrap();
        assert!(h.contains("drawer_open = false;"), "{name}");
    }
    // Shunno's New Tab page keeps its name, whatever the engine or the page script calls it.
    let meta = main.split("strip_prefix(\"META:\")").nth(1).unwrap().split("push_chrome_state(").next().unwrap();
    assert!(meta.contains("tab.url != \"shunno://newtab\" && "));
}

/// The zoom belongs to a site: it is set when another site is on screen, whichever way it came there,
/// and not again while the page moves within the site (a private tab's own zoom is saved nowhere).
#[test]
fn the_zoom_is_set_when_another_site_comes() {
    let mut p = state::Place::default();
    assert!(p.new_site("a.example"));
    assert!(!p.new_site("a.example"));
    assert!(p.new_site("b.example") && p.new_site("a.example"));
    let main = app_source();
    let h = main.split("Event::UserEvent(AppEvent::TabUrlChanged(tab_id, source)) => {").nth(1).unwrap().split("\n            Event::UserEvent(").next().unwrap();
    let (changed, zoom) = (h.split("if tab.url != url {").nth(1).unwrap().split("\n                    }\n").next().unwrap(), h.split("p.new_site(&h)").nth(1).unwrap());
    assert!(!changed.contains("apply_tab_zoom") && zoom.contains("apply_tab_zoom(wv, saved_zoom)"));
}

/// WebView2 takes back a zoom made with the wheel when the next page comes. Shunno would take that for
/// the user's wish and save it for one of the two sites, so it makes the zoom its own before.
#[test]
fn a_new_page_does_not_change_the_zoom_of_a_site() {
    let main = app_source();
    let start = main.split("let ns_handler = NavigationStartingEventHandler::create(").nth(1).unwrap().split("add_NavigationStarting(").next().unwrap();
    assert!(start.contains("ns_controller.ZoomFactor(&mut zoom)") && start.contains("ns_controller.SetZoomFactor(zoom)"));
}

// ---------------------------------------------------------------- v2.57.0

/// tests/fixtures/signed.crx: signed with an RSA key (its id) and an ECDSA key made for this test.
#[test]
fn extension_packages_are_checked_as_in_chromium() {
    use extensions::{check_crx, Proof, Store};
    #[cfg(windows)]
    let verify: extensions::Verify = extensions::verify_signature;
    #[cfg(not(windows))]
    let verify: extensions::Verify = |kind, key, digest, sig| {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("shunno-crx-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&d).unwrap();
        for (n, b) in [("key", key), ("digest", &digest[..]), ("sig", sig)] {
            std::fs::write(d.join(n), b).unwrap();
        }
        let mut c = std::process::Command::new("openssl");
        c.current_dir(&d).args(["pkeyutl", "-verify", "-pubin", "-keyform", "DER", "-inkey", "key", "-in", "digest", "-sigfile", "sig"]);
        if kind == Proof::Rsa {
            c.args(["-pkeyopt", "digest:sha256"]);
        }
        let ok = c.output().unwrap().status.success();
        let _ = std::fs::remove_dir_all(&d);
        ok
    };
    let good = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/signed.crx")).unwrap();
    let s = check_crx(&good, None, verify).unwrap();
    assert_eq!((s.id.len(), extensions::id_of_key(&s.key)), (32, s.id.clone()));
    assert!(check_crx(&good, Some(Store::Edge), verify).is_ok());
    assert!(check_crx(&good, Some(Store::Chrome), verify).unwrap_err().contains("Chrome Web Store"), "not signed by the store");
    let off = extensions::crx_zip_offset(&good).unwrap();
    for at in [20, off - 3, off + 40, good.len() - 1] {
        let mut bad = good.clone();
        bad[at] ^= 1;
        assert!(check_crx(&bad, None, verify).is_err(), "byte {at} changed");
    }
    // No proof left at all, and only a proof by another key.
    let mut none = b"Cr24\x03\0\0\0".to_vec();
    none.extend(24u32.to_le_bytes());
    none.extend([0x82, 0xf1, 0x04, 18, 0x0a, 16]);
    none.extend([7u8; 18]);
    none.extend(&good[off..]);
    assert!(check_crx(&none, None, verify).is_err());
    assert!(check_crx(&good[off..], None, verify).is_err(), "a plain archive is not a signed package");
    assert!(extensions::crx_zip_offset(b"Cr24\x02\0\0\0\x01\0\0\0\x01\0\0\0xxPK\x03\x04").unwrap_err().contains("old kind"));
}

#[test]
fn ecdsa_signatures_are_read_strictly() {
    let mut der = vec![0x30, 0x45, 0x02, 0x21, 0x00];
    der.extend([0x9a; 32]);
    der.extend([0x02, 0x20]);
    der.extend([0x11; 32]);
    let raw = extensions::ecdsa_raw(&der).unwrap();
    assert_eq!((raw[0], raw[31], raw[32]), (0x9a, 0x9a, 0x11));
    assert_eq!(extensions::ecdsa_raw(&[0x30, 0x06, 0x02, 1, 5, 0x02, 1, 6]).map(|r| (r[31], r[63], r[0])), Some((5, 6, 0)));
    for bad in [&der[..40], &[0x30, 0x03, 0x02, 0x05, 1], &[][..], &[0x30, 0x80, 0, 0]] {
        assert_eq!(extensions::ecdsa_raw(bad), None);
    }
}

#[test]
fn extensions_ask_their_store_for_updates() {
    use extensions::{newer, offered_version, store_of, update_is_due, Meta, Store};
    let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
    let xml = |s: &str| format!("<?xml version=\"1.0\"?><gupdate protocol=\"2.0\"><daystart elapsed_days=\"1\"/><app appid=\"{id}\" status=\"ok\"><updatecheck {s}/></app></gupdate>");
    assert_eq!(offered_version(&xml("codebase=\"https://x/y.crx\" prodversionmin=\"9.9\" size=\"1\" status=\"ok\" version=\"2026.1.2\""), id).as_deref(), Some("2026.1.2"));
    assert_eq!(offered_version(&xml("version=\"3.1\" status=\"ok\""), id).as_deref(), Some("3.1"));
    assert_eq!(offered_version(&xml("status=\"noupdate\""), id), None);
    assert_eq!(offered_version(&xml("status=\"ok\" version=\"1.2<x\""), id), None);
    assert_eq!(offered_version(&xml("status=\"ok\" version=\"1.2\""), "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"), None);
    assert!(newer("1.10", "1.9") && newer("1.2.0.1", "1.2") && !newer("1.2.0", "1.2") && !newer("1.1", "1.2"));
    assert_eq!(store_of(&Meta { store: Some(Store::Edge), store_id: id.into(), ..Meta::default() }), Some((vec![Store::Edge], id.into())));
    // Installed by an older version: only the folder has the id.
    let old = Meta { path: format!("C:\\x\\extensions\\{id}-2"), ..Meta::default() };
    assert_eq!(store_of(&old), Some((vec![Store::Chrome, Store::Edge], id.into())));
    let own = Meta { path: "C:\\x\\extensions\\my-own".into(), ..Meta::default() };
    assert!(store_of(&own).is_none() && !update_is_due(&own, 1_000_000));
    assert!(update_is_due(&old, 1_000_000) && !update_is_due(&Meta { checked: 990_000, ..old }, 1_000_000));
}

#[test]
fn an_extension_update_takes_the_place_of_the_old_copy() {
    use extensions::{apply_updates, asks_for, write_key, Meta, Next};
    let root = std::env::temp_dir().join(format!("shunno-ext-{}", std::process::id()));
    let make = |name: &str, manifest: &str| {
        let d = root.join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("manifest.json"), manifest).unwrap();
        d
    };
    let old = make("abc", r#"{"name":"E","version":"1.0","permissions":["storage"],"host_permissions":["https://a.example/*"]}"#);
    let new = make("abc-2", r#"{"name":"E","version":"2.0","permissions":["storage","alarms"],"host_permissions":["https://a.example/*"]}"#);
    assert!(asks_for(&old, &new).is_empty(), "nothing Chrome would warn about");
    let more = make("more", r#"{"name":"E","version":"3.0","permissions":["history","https://b.example/*"],"content_scripts":[{"matches":["https://c.example/*"]}]}"#);
    assert_eq!(asks_for(&old, &more), ["history", "https://b.example/*", "https://c.example/*"]);
    let everywhere = make("all", r#"{"name":"E","version":"1.0","permissions":["<all_urls>"]}"#);
    assert_eq!(asks_for(&everywhere, &more), ["history"], "it could already work on every site");
    let meta = |next: Option<Next>| std::collections::BTreeMap::from([("id".to_string(), Meta { name: "E".into(), version: "1.0".into(), path: old.to_string_lossy().into(), store_id: "s".into(), checked: 7, next, ..Meta::default() })]);
    let next = |d: &std::path::Path, v: &str, asks: &[&str]| Some(Next { version: v.into(), path: d.to_string_lossy().into(), asks: asks.iter().map(|s| s.to_string()).collect() });
    let mut reg = meta(next(&more, "3.0", &["history"]));
    assert_eq!((apply_updates(&mut reg), reg["id"].version.as_str(), reg["id"].next.is_some()), (0, "1.0", true), "waits for the user");
    let mut reg = meta(next(&new, "2.0", &[]));
    assert_eq!(apply_updates(&mut reg), 1);
    let m = &reg["id"];
    assert_eq!((m.version.as_str(), m.path.as_str(), m.store_id.as_str(), m.checked, m.next.is_none()), ("2.0", old.to_string_lossy().as_ref(), "s", 7, true));
    assert!(!new.exists() && std::fs::read_to_string(old.join("manifest.json")).unwrap().contains("2.0"));
    // Its files are gone: the version in use stays.
    let mut reg = meta(next(&new, "2.0", &[]));
    assert_eq!((apply_updates(&mut reg), old.join("manifest.json").exists(), reg["id"].next.is_none()), (0, true, true));
    write_key(&old, Some(b"key")).unwrap();
    assert!(std::fs::read_to_string(old.join("manifest.json")).unwrap().contains("\"key\": \"a2V5\""));
    write_key(&old, None).unwrap();
    assert!(!std::fs::read_to_string(old.join("manifest.json")).unwrap().contains("a2V5"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_minimised_window_keeps_its_layout() {
    // Windows makes a minimised window tiny. Pages laid out for that size show up small in the corner
    // when it comes back.
    let main = app_source();
    for f in ["fn layout_webviews(", "fn layout_little("] {
        let body = main.split(f).nth(1).unwrap();
        let (guard, size) = (body.find("is_minimized()").unwrap(), body.find("inner_size()").unwrap());
        assert!(guard < size, "{f}");
    }
}

#[test]
fn address_rules_of_the_first_party_list_are_applied() {
    use blocker::{Engines, Verdict};
    let rules = "||tv.example/live/$xhr,removeparam=ads,domain=news.example\n||bad.example^$removeparam=x\n||bad.example/ad^";
    let (e, _) = Engines::build(&[("||else.example/$removeparam=ads".into(), true)], &[(rules.into(), true)]);
    let check = |url: &str, kind: &str| e.check(&adblock::request::Request::new(url, "https://news.example/", kind, "GET").unwrap());
    assert_eq!(check("https://tv.example/live/a.m3u8?q=1&ads=2&z=%20", "xmlhttprequest"), Verdict::Rewrite("https://tv.example/live/a.m3u8?q=1&z=%20".into()));
    assert_eq!(check("https://tv.example/live/a.m3u8?q=1", "xmlhttprequest"), Verdict::Allow);
    assert_eq!(check("https://tv.example/live/a.m3u8?ads=2", "image"), Verdict::Allow);
    assert_eq!(check("https://bad.example/ad?x=1", "script"), Verdict::Block, "blocked is blocked");
    assert_eq!(check("https://else.example/?ads=1", "xmlhttprequest"), Verdict::Allow, "only that list, as in Brave");
}

#[test]
fn page_policies_of_the_lists_reach_their_page_only() {
    let (e, _) = blocker::Engines::build(&[("||site.example^$csp=worker-src 'none'\n||site.example/a$csp=script-src 'self' *.cdn.example\n||box.example^$csp=sandbox allow-scripts".into(), true)], &[]);
    let mut got = e.policies("https://site.example/a?b=1#c");
    got.sort();
    assert_eq!(got, ["script-src 'self' *.cdn.example", "worker-src 'none'"]);
    assert_eq!(e.policies("https://site.example/x"), ["worker-src 'none'"]);
    assert!(e.policies("https://other.example/").is_empty());
    assert!(e.policies("https://box.example/").is_empty(), "sandbox does nothing in a page");
    let js = scriptlets::list_policy("https://site.example/a?b=1#c", &got);
    assert!(js.contains("!== \"https://site.example/a?b=1\"") && js.contains("[\"script-src 'self' *.cdn.example\",\"worker-src 'none'\"]") && !js.contains("__"));
    assert_eq!(scriptlets::list_policy("https://site.example/", &[]), "");
    let page = scriptlets::page_script("site.example", "", &js).unwrap();
    assert!(page.contains("Content-Security-Policy") && !page.contains("scriptletGlobals"));
}

#[test]
fn disguised_trackers_are_found_on_their_own_site_only() {
    use blocker::{Engines, HostSet, Verdict};
    let mut text = "! Title: test\n".to_string();
    (0..50).for_each(|i| text.push_str(&format!("||x{i}.other.example^\n")));
    text.push_str("||metrics.shop.example^\n||shop2.example^\nnot a host rule\n");
    let set = HostSet::parse(&text);
    assert_eq!(set.len(), 52);
    assert!(set.has("metrics.shop.example") && set.has("a.metrics.shop.example") && !set.has("shop.example") && !set.has("trics.shop.example"));
    let (mut e, _) = Engines::build(&[("@@||metrics.shop.example/needed^".into(), true)], &[]);
    let check = |e: &Engines, url: &str, page: &str, kind: &str| e.check(&adblock::request::Request::new(url, page, kind, "GET").unwrap());
    assert_eq!(check(&e, "https://metrics.shop.example/b", "https://www.shop.example/", "script"), Verdict::Allow);
    e.disguised = set;
    assert_eq!(check(&e, "https://metrics.shop.example/b", "https://www.shop.example/", "script"), Verdict::Block);
    assert_eq!(check(&e, "https://metrics.shop.example/needed", "https://www.shop.example/", "script"), Verdict::Allow, "excepted by a list");
    assert_eq!(check(&e, "https://metrics.shop.example/b", "https://metrics.shop.example/", "script"), Verdict::Allow, "the page itself is there");
    assert_eq!(check(&e, "https://metrics.shop.example/b", "https://else.example/", "script"), Verdict::Allow, "another site's page");
    let l = blocker::CATALOG.iter().find(|l| l.id == blocker::DISGUISED).unwrap();
    assert!(!l.default_on && l.group == "Privacy", "Brave does this only in its Aggressive mode");
}

#[test]
fn missing_update_information_is_noticed() {
    use updater::unheard_days;
    let day = 86_400;
    assert_eq!(unheard_days(100 * day, 113 * day), None);
    assert_eq!(unheard_days(100 * day, 115 * day), Some(15));
    assert_eq!(unheard_days(0, 115 * day), None, "nothing known yet");
    assert_eq!(unheard_days(200 * day, 115 * day), None, "the clock was changed");
}

#[test]
fn youtube_frames_are_told_apart() {
    for (host, yes) in [("www.youtube.com", true), ("youtube.com", true), ("www.youtube-nocookie.com", true), ("notyoutube.com", false), ("youtube.com.evil.example", false), ("", false)] {
        assert_eq!(scriptlets::is_youtube(host), yes, "{host}");
    }
}

// ---------------------------------------------------------------- v2.58.0

#[test]
fn a_backup_opens_with_its_password_only() {
    let b = backup::Backup { app: "2.58.0".into(), my_filters: "||x.example^".into(), passwords: passwords::VaultData { never: vec!["https://never.example".into()], ..Default::default() }, ..Default::default() };
    let file = backup::write(&b, "correct horse battery").unwrap();
    assert!(backup::is_backup(&file) && !String::from_utf8_lossy(&file).contains("example"), "nothing readable in it");
    assert_eq!(backup::read(&file, "correct horse battery").unwrap().my_filters, "||x.example^");
    assert!(backup::read(&file, "correct horse batterY").unwrap_err().contains("Wrong password"));
    // Any changed byte: the parameters, the salt, the nonce, the content.
    for at in [16, 40, 60, file.len() - 1] {
        let mut bad = file.clone();
        bad[at] ^= 1;
        assert!(backup::read(&bad, "correct horse battery").is_err(), "byte {at}");
    }
    assert_ne!(file[16..56], backup::write(&b, "correct horse battery").unwrap()[16..56], "salt and nonce are new each time");
    assert!(backup::write(&b, "too short").unwrap_err().contains("10"));
    // A file made to take all memory is refused before any work.
    let mut huge = file.clone();
    huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(backup::read(&huge, "x").unwrap_err().contains("damaged"));
    assert!(backup::read(b"PK\x03\x04 something else entirely, long enough to have a header of its own", "x").unwrap_err().contains("not a Shunno"));
    // One of an older or a newer version with fewer or more parts still opens.
    let other = backup::seal(br#"{"app":"9.0.0","bookmarks":[],"new_part":{"a":1}}"#, "correct horse battery").unwrap();
    assert!(backup::read(&other, "correct horse battery").unwrap().settings.is_none());
}

#[test]
fn restoring_adds_and_never_loses() {
    use passwords::{Credential, VaultData};
    let c = |id: u64, origin: &str, user: &str, pw: &str, updated: u64| Credential { id, origin: origin.into(), username: user.into(), password: pw.into(), created: 1, updated };
    let mut here = VaultData { creds: vec![c(1, "https://a.example", "me", "newer", 20), c(2, "https://b.example", "me", "old", 5)], never: vec!["https://n.example".into()] };
    let from = VaultData {
        creds: vec![c(1, "https://www.a.example", "me", "older", 10), c(2, "https://b.example", "me", "fresh", 9), c(3, "https://c.example", "me", "c", 1), c(4, "javascript:alert(1)", "x", "x", 1)],
        never: vec!["https://n.example".into(), "https://m.example".into()],
    };
    assert_eq!(backup::merge_passwords(&mut here, from.clone()), (1, 1));
    let got: Vec<(u64, &str)> = here.creds.iter().map(|c| (c.id, c.password.as_str())).collect();
    assert_eq!(got, [(1, "newer"), (2, "fresh"), (3, "c")]);
    assert_eq!(here.never.len(), 2);
    assert_eq!(backup::merge_passwords(&mut here, from), (0, 0), "a second time changes nothing");
    let b = |url: &str, folder: &str| state::BookmarkEntry { title: "t".into(), url: url.into(), folder: folder.into(), created_at: 1 };
    let mut mine = vec![b("https://a.example/", "Work")];
    assert_eq!(backup::merge_bookmarks(&mut mine, vec![b("https://a.example/", "Work"), b("https://a.example/", "Home"), b("https://b.example/", "Work")]), 2);
    let s = backup::fit_settings(GlobalSettings { custom_downloads_dir: Some("Q:/not/on/this/pc".into()), active_search_engine: 99, ..GlobalSettings::default() });
    assert_eq!((s.custom_downloads_dir, s.active_search_engine), (None, 0));
    assert_eq!(userscripts::script_name("a b.js"), Some("a b.js"));
    for bad in ["../x.js", "x\\y.js", "C:x.js", ".js", "x.exe", ".hidden.js", "a\nb.js"] {
        assert_eq!(userscripts::script_name(bad), None, "{bad}");
    }
}

#[test]
fn a_page_is_translated_and_found_again() {
    use translate::{original_of, page_url, target};
    let page = "https://news-site.example.org/a%20b/?q=1&x=%2F#part";
    let t = page_url(page, "en").unwrap();
    assert!(t.starts_with("https://translate.google.com/translate?sl=auto&tl=en&hl=en&u=https%3A%2F%2Fnews-site.example.org%2F"), "{t}");
    assert!(!t.contains("part"));
    assert_eq!(original_of(&t).as_deref(), Some("https://news-site.example.org/a%20b/?q=1&x=%2F"));
    let shown = "https://news--site-example-org.translate.goog/a%20b/?q=1&_x_tr_sl=auto&_x_tr_tl=en&x=%2F&_x_tr_hl=en#part";
    assert_eq!(original_of(shown).as_deref(), Some(page));
    assert_eq!(original_of("https://old-example-org.translate.goog/?_x_tr_sch=http&_x_tr_tl=en").as_deref(), Some("http://old.example.org/"));
    assert_eq!(original_of("https://app-example-org.translate.goog/x?a&_x_tr_sch=http&_x_tr_port=8088&_x_tr_tl=en").as_deref(), Some("http://app.example.org:8088/x?a"));
    assert_eq!((original_of(page), page_url(shown, "en")), (None, None), "not twice");
    for own in ["shunno://newtab", "http://192.168.0.1/", "http://localhost:3000/", "file:///C:/a.html", "https://192-168-0-1.translate.goog/"] {
        assert_eq!((page_url(own, "en"), original_of(own)), (page_url(own, "en").filter(|_| own.contains("goog")), None), "{own}");
    }
    let t = page_url("https://me:secret@site.example.org/", "bn").unwrap();
    assert!(!t.contains("secret") && t.contains("tl=bn"), "{t}");
    assert_eq!([target("de", "en-US"), target("system", "bn-BD"), target("", "zh-HK"), target("", "zh-CN"), target("x", "xx-YY"), target("system", "nb-NO")], ["de", "bn", "zh-TW", "zh-CN", "en", "no"]);
    assert!(translate::text_url("a & b?", "en").ends_with("text=a+%26+b%3F"));
}

#[test]
fn the_toolbar_offers_the_languages_shunno_knows() {
    let ui = include_str!("../src/ui_chrome.rs");
    let list = ui.split("const LANGS = [").nth(1).unwrap().split("];").next().unwrap();
    assert_eq!(list.matches("['").count(), translate::LANGS.len());
    for (code, name) in translate::LANGS {
        assert!(list.contains(&format!("['{code}', '{name}']")), "{code}");
    }
}

/// A page opened at the start (the tabs of last time) used to come before the filter lists were
/// loaded, and then ran without any of their rules until it was opened anew: ads on YouTube.
#[test]
fn no_page_opens_before_the_filter_lists_are_loaded() {
    let b = blocker::Blocker::default();
    assert!(!b.ready() && b.generation() == 0, "nothing is loaded yet");
    let list = "www.youtube.com##+js(set-constant, ytInitialPlayerResponse.adPlacements, undefined)".to_string();
    let (engine, _) = blocker::Engines::build(&[(list, true)], &[]);
    b.put(Some(engine));
    assert_eq!(b.generation(), 1, "open tabs learn that there are other rules");
    assert!(!b.ready(), "the gate opens once, by itself, when loading has ended or takes too long");
    b.open_gate();
    assert!(b.ready());
    let src = app_source();
    let at = |s: &str| src.find(s).unwrap_or_else(|| panic!("{s}"));
    // Loading begins before the window and the web engine do, and a page asked for earlier waits.
    assert!(at("std::thread::spawn(|| blocker::global().load_cache())") < at("EventLoopBuilder::<AppEvent>::with_user_event()"));
    assert!(src.contains("if on && !blocker::global().ready() {"));
    assert!(src.contains("renew_scriptlets("));
}

/// The engine gives a page's scriptlets in another order every time. Taken for new ones, they were
/// removed and installed again just as the page began.
#[test]
fn scriptlets_in_another_order_are_the_same_scriptlets() {
    let a = "head\ntry {\na(1)\n} catch (e) {}\ntry {\nb(2)\n} catch (e) {}\n";
    let b = "head\ntry {\nb(2)\n} catch (e) {}\ntry {\na(1)\n} catch (e) {}\n";
    assert_eq!(scriptlets::signature(a), scriptlets::signature(b));
    assert_ne!(scriptlets::signature(a), scriptlets::signature(&a.replace("a(1)", "a(3)")));
    assert_ne!(scriptlets::signature(a), scriptlets::signature("head\ntry {\na(1)\n} catch (e) {}\n"));
    assert!(app_source().contains("let hash = scriptlets::signature(&code);"));
}

#[test]
fn downloads_go_to_windows_own_folder_unless_another_was_chosen() {
    let win = std::path::PathBuf::from(if cfg!(windows) { "D:\\Files\\Downloads" } else { "/d/Files/Downloads" });
    let other = std::env::temp_dir().to_string_lossy().into_owned();
    let pick = |c: Option<&str>| state::choose_downloads_dir(c, Some(win.clone()), None);
    assert_eq!(pick(None), win, "no folder of its own inside Downloads");
    assert_eq!(pick(Some("  ")), win);
    assert_eq!(pick(Some("just a name")), win, "a path that depends on where Shunno was started is no choice");
    assert_eq!(pick(Some(&other)), std::path::PathBuf::from(&other));
    // Nothing is sorted into subfolders by kind, wherever the file comes from.
    for src in [include_str!("../src/downloader.rs"), include_str!("../src/engine_hooks.rs"), include_str!("../src/tab_view.rs")] {
        assert!(!src.contains("downloads_root_dir().join(&category)"));
        assert!(!src.contains("downloads_root_dir().join(\"PDFs\")") && !src.contains("downloads_root_dir().join(\"Screenshots\")"));
    }
}

#[test]
fn replacing_a_download_never_deletes_a_file_shunno_did_not_make() {
    use downloader::{DownloadTask, NativeDownloadEngine};
    let dir = std::env::temp_dir().join(format!("shunno_replace_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("Documents")).unwrap();
    state::BrowserStorage::set_custom_downloads_dir(Some(dir.to_string_lossy().into_owned()));
    let (theirs, sorted) = (dir.join("report.pdf"), dir.join("Documents").join("report.pdf"));
    std::fs::write(&theirs, "the user's own").unwrap();
    std::fs::write(&sorted, "the user's own").unwrap();
    let (ours, changed, broken) = (dir.join("ours.pdf"), dir.join("changed.pdf"), dir.join("broken.pdf"));
    std::fs::write(&ours, "12345").unwrap();
    std::fs::write(&changed, "another file with this name").unwrap();
    std::fs::write(&broken, "12345").unwrap();
    let url = "https://files.example/report.pdf";
    let task = |id: u64, path: &std::path::Path, status: &str| -> DownloadTask {
        serde_json::from_value(serde_json::json!({"id": id, "url": url, "file_name": "report.pdf", "total_bytes": 5, "downloaded_bytes": 5, "status": status,
            "speed_bps": 0, "threads": 1, "category": "Documents", "supports_ranges": true, "referer": null, "cookie": null, "sha256": null,
            "saved_path": path.to_string_lossy(), "error_message": null, "segment_map": "", "kind": "HTTP"})).unwrap()
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let e = NativeDownloadEngine::new(0, false, 3);
    {
        let mut l = e.tasks.lock().unwrap();
        let kind = downloader::KIND_HTTP.to_string();
        for (id, p, s) in [(9_001, &ours, "COMPLETED"), (9_002, &changed, "COMPLETED"), (9_003, &broken, "FAILED")] {
            l.push(DownloadTask { kind: kind.clone(), ..task(id, p, s) });
        }
    }
    e.enqueue(rt.handle(), url.to_string(), 1, None, None, "OVERWRITE", Some(86_400), false);
    let left = [&theirs, &sorted, &ours, &changed, &broken].map(|p| p.exists());
    let mine: Vec<u64> = e.tasks.lock().unwrap().iter().filter(|t| t.url == url).map(|t| t.id).collect();
    mine.into_iter().for_each(|id| e.delete(id));
    state::BrowserStorage::set_custom_downloads_dir(None);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(left, [true, true, false, true, true], "only the file this download made, unchanged, may go");
}

#[test]
fn a_download_that_ends_between_two_looks_is_noticed() {
    use downloader::{list_mark, NativeDownloadEngine};
    let rt = tokio::runtime::Runtime::new().unwrap();
    let e = NativeDownloadEngine::new(0, false, 3);
    let url = "https://files.example/quick.zip";
    e.enqueue(rt.handle(), url.to_string(), 1, None, None, "CHECK", Some(86_400), false);
    let mut l = e.tasks.lock().unwrap().clone();
    e.delete(l.iter().find(|t| t.url == url).unwrap().id);
    l.retain(|t| t.url == url);
    l[0].status = "DOWNLOADING".into();
    let seen = list_mark(&l);
    l[0].downloaded_bytes += 5;
    assert_eq!(seen, list_mark(&l), "progress alone is the running download's own refresh");
    l[0].status = "COMPLETED".into();
    assert_ne!(seen, list_mark(&l));
    assert_ne!(list_mark(&l), list_mark(&[]));
    let main = app_source();
    assert!(main.contains("if busy || was_busy || mark != seen {"));
    assert!(main.contains("had_active_downloads |= delay_secs.is_none();"), "the chosen action runs after a quick download too");
}

#[test]
fn windows_tools_are_started_by_their_full_path() {
    let win = std::path::Path::new("C:\\Windows");
    assert_eq!(state::windows_program_in(win, "explorer.exe"), win.join("explorer.exe"));
    assert_eq!(state::windows_program_in(win, "taskkill.exe"), win.join("System32").join("taskkill.exe"));
    // A bare name is looked up in the EXE's own folder first, where downloads may be.
    for (name, src) in [("main.rs", include_str!("../src/main.rs")), ("tab_view.rs", include_str!("../src/tab_view.rs")), ("downloader.rs", include_str!("../src/downloader.rs"))] {
        assert!(!src.contains("Command::new(\"") && !src.contains("hidden_command(\""), "{name} starts a program by a bare name");
    }
}

#[test]
fn shortcut_like_files_are_saved_under_a_harmless_ending() {
    for raw in ["a.lnk", "b.LNK", "shunno.exe.local", "c.{20D04FE0-3AEA-1069-A2D8-08002B30309D}"] {
        assert!(sanitize_download_filename(raw).ends_with(".download"), "{raw}");
    }
    assert_eq!(sanitize_download_filename("local.txt"), "local.txt");
}

#[test]
fn a_tabs_stored_data_returns_only_to_the_site_it_came_from() {
    assert!(tab_memory::same_origin("https://a.example", "https://a.example/page?q=1"));
    assert!(!tab_memory::same_origin("https://victim.example", "https://a.example/page"));
    assert!(!tab_memory::same_origin("https://a.example", "http://a.example/"));
    assert!(!tab_memory::same_origin("https://a.example", ""));
    assert!(include_str!("../src/tab_view.rs").contains("tab_memory::same_origin("));
}

#[test]
fn each_user_script_is_installed_on_its_own() {
    let parts = [("example.com".to_string(), "const a = 1; const a = 2;".to_string()), ("*".to_string(), "window.__b = 1;".to_string())];
    let each = userscripts::each_guarded(&parts);
    assert_eq!(each.len(), 2, "one broken script must not take the others with it");
    assert!(each[1].contains("__b") && !each[1].contains("const a"));
}

#[test]
fn a_new_link_to_another_server_gets_no_old_cookies() {
    let task = || {
        let mut t = some_download(1, "PAUSED");
        t.cookie = Some("sid=1".into());
        t.referer = Some("https://a.example/page".into());
        t
    };
    let mut t = task();
    downloader::use_new_link(&mut t, "https://a.example/b2.zip");
    assert!(t.cookie.is_some() && t.url.ends_with("b2.zip"));
    let mut t = task();
    downloader::use_new_link(&mut t, "https://mirror.example/b.zip");
    assert_eq!((t.cookie, t.referer), (None, None));
}

#[test]
fn only_a_refused_range_starts_a_large_download_again() {
    use downloader::range_refused;
    assert!(range_refused("HTTP 200 on ranged request", 5_000));
    assert!(range_refused("Server returned a mismatched Content-Range", 5_000));
    assert!(range_refused("HTTP 429 on ranged request", 0));
    assert!(!range_refused("HTTP 429 on ranged request", 5_000), "what is here stays");
    assert!(!range_refused("HTTP 403 on ranged request", 5_000));
    assert!(!range_refused("error sending request for url", 0));
    assert!(!range_refused("Connection closed before segment completed", 5_000));
}

#[test]
fn a_download_is_marked_as_from_the_internet_before_it_is_moved_and_read() {
    let src = include_str!("../src/downloader.rs");
    let end = src.split("async fn finalize_completed(").nth(1).unwrap();
    let mark = end.find("mark_of_the_web(&part").expect("the part is marked");
    assert!(mark < end.find("fs::rename(&part, &dest)").unwrap() && mark < end.find("sha256_file(&dest)").unwrap());
}

#[test]
fn private_and_ytdlp_downloads_keep_their_secrets_to_themselves() {
    let mut t = some_download(1, "DOWNLOADING");
    t.cookie = Some("sid=1".into());
    t.url = "https://vimeo.com/1".into();
    assert!(downloader::takes_cookie_file(&t));
    t.private = true;
    assert!(!downloader::takes_cookie_file(&t), "no cookie file for a private tab");
    assert!(include_str!("../src/downloader.rs").contains("cmd.current_dir(&temp_dir)"));
    assert!(downloader::for_toolbar(vec![t]).iter().all(|t| t.cookie.is_none()));
}

#[test]
fn a_new_link_removes_the_old_pieces_including_folders() {
    let dir = std::env::temp_dir().join(format!("shunno_parts_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("7_ytdlp").join("done")).unwrap();
    std::fs::write(dir.join("7_data.part"), b"x").unwrap();
    std::fs::write(dir.join("77_data.part"), b"x").unwrap();
    downloader::remove_parts(&dir, 7);
    assert!(!dir.join("7_ytdlp").exists() && !dir.join("7_data.part").exists() && dir.join("77_data.part").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_cannot_be_read_is_never_overwritten() {
    let dir = std::env::temp_dir().join(format!("shunno_unread_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // Not text: kept aside, like a file that does not parse.
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a.json");
    std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(state::load_json::<Vec<u8>>(&file), None);
    assert!(std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("a.json.unreadable-")));
    // There, but unreadable for now: writes are refused until it has been read.
    let busy = dir.join("b.json");
    std::fs::create_dir_all(&busy).unwrap();
    assert_eq!(state::load_json::<Vec<u8>>(&busy), None);
    std::fs::remove_dir(&busy).unwrap();
    assert!(state::write_atomic(&busy, b"[]").is_err());
    std::fs::write(&busy, b"[1]").unwrap();
    assert_eq!(state::load_json::<Vec<u8>>(&busy), Some(vec![1]));
    assert!(state::write_atomic(&busy, b"[]").is_ok());
    // "My filters": unreadable is not the same as empty.
    assert_eq!(blocker::read_rules(&dir.join("none.txt")).unwrap(), "");
    assert!(blocker::read_rules(&dir).is_err());
    std::fs::write(&file, b"a.example##.x\n\xff\n").unwrap();
    assert!(blocker::read_rules(&file).unwrap().starts_with("a.example##.x"));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(include_str!("../src/state.rs").contains("sync_all()"), "on disk before it takes the name");
}

#[test]
fn only_the_authors_of_trusted_rules_are_trusted() {
    let src = |url: &str| blocker::Source { url: url.into(), version: String::new(), text: "a.example##+js(x)\n".into() };
    let text = blocker::join_sources(&[
        src("https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt"),
        src("https://easylist.to/easylist/easyprivacy.txt"),
        src("https://secure.fanboy.co.nz/fanboy-mobile-notifications.txt"),
        src("https://raw.githubusercontent.com/brave/adblock-lists/master/brave-unbreak.txt"),
    ]);
    let trusted: Vec<bool> = blocker::trust_parts(&text, true).iter().map(|p| p.1).collect();
    assert_eq!(trusted, [true, false, false, true]);
    assert!(blocker::trust_parts(&text, false).iter().all(|p| !p.1));
    assert_eq!(blocker::trust_parts("my rules", true), [("my rules".to_string(), true)]);
}

#[test]
fn update_information_is_vouched_for_only_while_it_is_signed_and_fresh() {
    use ed25519_dalek::{Signer, SigningKey};
    use updater::{expiry_message, signed_message, vouches, Manifest};
    let key = SigningKey::from_bytes(&[7; 32]);
    let pk = hex::encode(key.verifying_key().to_bytes());
    let mut m = Manifest { version: "2.0.0".into(), url: "u".into(), sha256: "aa".into(), signature: String::new(), expires: 1_000, expiry_signature: String::new() };
    m.signature = hex::encode(key.sign(signed_message(&m).as_bytes()).to_bytes());
    m.expiry_signature = hex::encode(key.sign(expiry_message(&m).as_bytes()).to_bytes());
    assert!(vouches(&m, 999, &pk));
    assert!(!vouches(&m, 1_000, &pk), "expired");
    m.expires = 5_000;
    assert!(!vouches(&m, 999, &pk), "the date is signed");
    m.expires = 1_000;
    m.signature.clear();
    assert!(!vouches(&m, 999, &pk));
    let tool = include_str!("../src/bin/sign_update.rs");
    assert!(tool.contains("shunno-update-expiry-v1") && tool.contains("\"expiry_signature\""));
}

#[test]
fn site_changes_made_in_a_private_tab_stay_off_the_disk() {
    use state::{policies_for_disk, SitePolicy};
    let off = SitePolicy { adblock: false, ..Default::default() };
    let mut now = std::collections::HashMap::new();
    now.insert("secret.example".to_string(), off.clone());
    now.insert("kept.example".to_string(), off.clone());
    let mut before = std::collections::HashMap::new();
    before.insert("secret.example".to_string(), None);
    before.insert("kept.example".to_string(), Some(SitePolicy { js_enabled: false, ..Default::default() }));
    let disk = policies_for_disk(&now, &before);
    assert!(!disk.contains_key("secret.example"));
    assert!(!disk["kept.example"].js_enabled && disk["kept.example"].adblock);
}

#[test]
fn clear_history_forgets_closed_tabs_and_favicons_are_not_pushed_at_once() {
    let m = include_str!("../src/main.rs");
    let clear = m.split("cmd == \"CLEAR_HISTORY\"").nth(1).unwrap();
    assert!(clear[..900].contains("closed_tabs.clear()"));
    let icon = m.split("AppEvent::TabFavicon(tab_id, url)) =>").nth(1).unwrap();
    assert!(!icon[..700].contains("send_event(AppEvent::RefreshChrome)"));
    assert!(m.contains(".redirect(downloader::guarded_redirects())"), "filter lists");
    assert!(m.contains("SetDefaultDllDirectories") || include_str!("../src/dialogs.rs").contains("SetDefaultDllDirectories"));
}

#[test]
fn blocked_requests_are_listed_and_can_be_allowed_on_that_site() {
    use blocker::{allow_rule, BlockLog};
    let mut log = BlockLog::default();
    log.note(1, "https://ads.example/a.js");
    log.note(1, "https://ads.example/b.js");
    log.note(1, "https://t.example/p");
    log.note(2, "https://other.example/x");
    assert_eq!(log.list(1), [("ads.example".to_string(), 2), ("t.example".to_string(), 1)]);
    log.clear(1);
    assert!(log.list(1).is_empty() && log.list(2).len() == 1);
    for n in 0..500 {
        log.note(3, &format!("https://h{n}.example/"));
    }
    assert_eq!(log.list(3).len(), 100);
    assert_eq!(allow_rule("ads.example", "site.example").as_deref(), Some("@@||ads.example^$domain=site.example"));
    assert_eq!(allow_rule("a^$x,evil", "site.example"), None);
    assert_eq!(allow_rule("ads.example", ""), None);
}

#[test]
fn blocking_comes_back_after_a_pause() {
    assert_eq!(blocker::pause_left(1_000, 400), 600);
    assert_eq!(blocker::pause_left(1_000, 1_000), 0);
    assert_eq!(blocker::pause_left(0, 5), 0);
}
