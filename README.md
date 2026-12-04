# Shunno Browser (শূন্য ব্রাউজার) — v2.46.0

**Shunno Browser** is a lightweight, fast desktop web browser and multi-threaded download manager for Windows 10 & 11 built in pure **Rust** (`tao` + `wry` Edge WebView2 + `tokio` + `reqwest` with native Windows TLS / SChannel).

## Direct Download
- **[Download ShunnoBrowser.exe](https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe)**

---

## Key Features

### 1. Downloads Multi-Threaded Download Engine (`1–32 Threads`)
- **32-Thread HTTP Range Acceleration:** Verifies `206 Partial Content` + `Content-Range` before splitting downloads across up to **32 concurrent async Tokio streams** with live segment progress bars (`[████▓▓▒▒]`) and graceful single-stream fallback on `200 OK` servers.
- **Duplicate Detection & Auto-Cleanup:** Detects existing active or completed files before creating duplicate tasks (offering one-click **Open** or **Download Again**), plus **🧹 Clean** and **Auto-Clean Done** switches.
- **Trusted-Types Safe Floating Media Pill + Picture-in-Picture (`📺 PiP`):** Hovering over YouTube videos, HTML5 `<video>`/`<audio>` players, or downloadable links floats an isolated Shadow-DOM **`0↓ Download`** pill with live HTTP `HEAD`/`Range` file-size probing (`MB`/`GB`), stream quality selector, and a one-click **`📺 PiP`** button.
- **HLS (`.m3u8`) & DASH:** HLS is downloaded through FFmpeg (encrypted, byte-ranged and fMP4 streams included) with a plain segment fallback; split DASH video + audio are muxed losslessly (`-c copy`). FFmpeg is auto-installed on first use (SHA-256 verified) into `%LOCALAPPDATA%\ShunnoBrowser\bin\`, or picked up from `PATH`.
- **YouTube via yt-dlp:** YouTube watch/shorts/live pages and `.mpd` manifests are routed to yt-dlp (auto-installed, SHA-256 verified), which merges the best video and audio into MP4 with live progress, pause and resume.
- **Real Pause/Resume:** multi-connection and single-connection transfers resume from `.offset` sidecars; browser-native (WebView2) downloads are paused/resumed through `ICoreWebView2DownloadOperation`.

### 2. Tab Audio Mute Indicators, Ad-Free Browsing & Speed
- **Tab Audio Mute Indicators (`🔊` / `🔇`):** Detects playing audio via native `ICoreWebView2_8` and HTML5 media events, letting you mute/unmute individual tabs with one click.
- **YouTube Pre-Roll Ad Stripper & Debounced Cleaner:** Strips `adPlacements` and `playerAds` from YouTube player JSON before playback starts, blocks ad requests natively in `WebResourceRequested`, and uses a `MutationObserver` (zero idle polling) for ad skipping and cookie banner rejection.
- **Background Media Playback & Video Speed (`0.75×` – `4.0×`):** Keeps media playing in background tabs and adjusts playback speed on any webpage.

### 3. Docked Controls, Dark Mode & Hardened Security
- **Popover Menu, Library & Downloads (`•••`, `⭐`, `↓`):** Each opens as a floating panel under its toolbar button and closes with Esc or a click outside.
- **Full Dark Mode & Custom Search Engines:** Toggle Dark Mode across both browser UI and webpages, switch between DuckDuckGo, Google, Startpage, Bing, and YouTube, or add custom `%s` search engines.
- **Cryptographic IPC Token & Explicit User-Script Approval:** Protects `postMessage` with a per-launch random token and requires explicit SHA-256 approval for scripts in `%LOCALAPPDATA%\ShunnoBrowser\scripts\`.

### 4. Keyboard Shortcuts
- **`F11`** — Toggle Borderless Full Screen
- **`Ctrl + T`** — New Tab (`+` sits right next to the active tab)
- **`Ctrl + W`** — Close Active Tab (exits cleanly when closing the final tab)
- **`Ctrl + L`** — Focus Address Bar
- **`Ctrl + F`** — Find in Page
- **`Ctrl + J`** — Open Downloads
- **`Ctrl + R`** — Reload Page
- **`Ctrl + +` / `Ctrl + -` / `Ctrl + 0`** — Zoom In / Out / Reset (also Ctrl + mouse wheel)
- **`Ctrl + S`** — Save Page
- **`Ctrl + Shift + S`** — Sleep background tabs (suspends every unpinned, silent tab you are not viewing)
- **`F9`** — Reader
- **`Ctrl + Alt + N`** — Little Shunno (small quick window, works from any app)
- **`Ctrl + K`** — Command Palette
- **`Ctrl + H`** — History · **`Ctrl + Shift + O`** — Bookmarks · **`Ctrl + Shift + A`** — Search Tabs (as in Chrome)
- **`Esc`** — Close Side Panel


## Requirements and limits

- Windows 10 or 11, 64 bit. The Microsoft Edge WebView2 Runtime must be installed (it is not bundled; Windows 11 and current Windows 10 installs normally have it).
- Pages are rendered by the installed Edge WebView2 engine, so site compatibility, updates and extension support follow that engine. Shunno is not an independent engine, and extension support is limited to what WebView2 offers.
- Bookmarks, passwords and history are stored on this PC only; there is no account sync.
- The release executable is not code signed, so Windows SmartScreen may warn on first run. The auto update manifest is signed and verified separately.
- Ad blocking is Brave's adblock-rust engine with the filter lists you choose, plus Shunno's own scriptlets for `##+js(...)` rules (17 common ones, see `src/scriptlets.rs`). It is weaker than Brave Shields or Firefox with uBlock Origin in three ways: uBlock's "trusted" scriptlets and response rewriting are not supported, CNAME uncloaking is not available (WebView2 does not report the DNS name a request resolved through), and filter lists update every 1 to 14 days, not continuously.
- YouTube changes its ad delivery often and answers blockers with playback errors. Shunno's YouTube code is maintained by hand and can fall behind; when the player reports an error, Shunno turns its YouTube ad removal off for six hours and reloads, so the video plays with ads instead of not at all.
- Shunno has not been audited by a third party, and has one maintainer.

## License
Free to use. Proprietary, closed source: Copyright (c) 2026 Sayed Naim. All rights reserved. The source is visible for transparency; it is not open source. See `LICENSE`.
