# Shunno Browser — Architecture Overview (`v2.54.0`)

## 1. Process & Window Model
- **Window & Event Loop (`tao`):** Native Win32 window hosting two child `wry` Edge WebView2 surfaces (`chrome_wv` and active `BrowserTab.webview`).
- **Design tokens (`:root` in `ui_chrome.rs`):** colours, corners and type from DESIGN.md. Components use the names, not values; `the_interface_follows_the_design_tokens` in `tests/core_tests.rs` checks sizes, weights, shadows and gradients. Native colours that must match: `set_frame_theme`, `page_background` (main.rs) and `RADIUS` (window_shape.rs).
- **Tab memory (`tab_memory.rs`):** the rules and page scripts for low memory, pause and unload. An unloaded tab is a `BrowserTab` whose `TabView` is empty; the tabs on screen are loaded again at `MainEventsCleared`, whichever command showed them. What the page needs back is kept in memory only.
- **Window shape (`window_shape.rs`):** a region cuts the browser window to 18 px corners. Such a window gets no shadow from Windows and has stepped edges, so four thin click-through windows directly behind it draw the shadow and the partly covered pixels. No region while maximized, snapped or full screen.
- **Panels over the page (`layout_webviews`):** WebView2 child windows do not blend over each other, so while a panel (menu, Settings, Bookmarks and History, Downloads), a menu, the palette or a sheet is open the toolbar web view is stretched over the whole window and draws the panel as a floating popover; the tab keeps its size underneath. When it closes the toolbar view shrinks back to the bar.

## 2. Module Layout
- `src/main.rs`: Event loop, tab lifecycle, native `ICoreWebView2_2` / `ICoreWebView2_8` hooks, and authenticated IPC router.
- `src/state.rs`: Persistent JSON storage (`%LOCALAPPDATA%\ShunnoBrowser\`) for global settings, per-site policies, bookmarks, history, and session restore.
- `src/sanitizer.rs`: Tracking parameter removal (`utm_*`, `fbclid`, `gclid`, `si`, `igshid`) and AMP-to-canonical URL resolution.
- `src/userscripts.rs`: SHA-256 hash verification and `@match` domain gating for approved user-scripts.
- `src/downloader.rs`: 32-thread HTTP range downloader (`NativeDownloaderDesktop`) with `206 Partial Content` verification, duplicate detection, auto-cleanup, HLS `.m3u8` assembly, and optional FFmpeg DASH muxing.
- `src/blocker.rs`: Brave `adblock` engine. Filter list catalog, per list text cache (`filters/list-<id>.txt`), My Filters (`filters/user.txt`), settings (`filters/settings.json`), and the compiled engine cache with a build key (`filters/engine.key`) so a change recompiles without a download. Element picker rules are validated as `host##selector` for the tab's own host.
- `assets/js/content_guard.js`: Element picker (closed Shadow DOM, constructable stylesheet, trusted input only), Trusted-Types safe Shadow-DOM floating media pill (`PiP` + stream picker), debounced `MutationObserver` cleaner, and audio playback reporter.
- `src/secure_dns.rs`: Encrypted DNS. Writes `dns_over_https` into the engine's `Local State` file before the first web view is created; Chromium reads it only at start.
