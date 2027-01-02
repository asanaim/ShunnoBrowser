# Shunno Browser: architecture (`v2.62.0`)

## 1. Process and window model
- **Window and event loop (`tao`):** a native Win32 window with two kinds of child web views (`wry`, Edge WebView2): the toolbar (`chrome_wv`) and one per loaded tab (`BrowserTab.webview`). One thread owns them all; whatever takes time runs on `tokio` workers and comes back as an `AppEvent`.
- **Design tokens (`:root` in `ui_chrome.rs`):** colours, corners and type; principles, sources and licences are in DESIGN.md.
- **Panels over the page (`layout_webviews`):** WebView2 child windows do not blend over each other, so while a panel, a menu, the palette or a sheet is open the toolbar web view is stretched over the whole window and draws the panel as a floating popover; the tab keeps its size underneath. When it closes the toolbar view shrinks back to the bar.
- **Window shape (`window_shape.rs`):** a region cuts the browser window to 16 px corners. Such a window gets no shadow from Windows and has stepped edges, so four thin click-through windows directly behind it draw the shadow and the partly covered pixels. No region while maximized, snapped or full screen.
- **Full screen:** F11 (`ToggleFullscreen`), or a page's own element (`PageFullscreen`). WebView2 makes such an element only as large as its view and tells Shunno, which makes the window the screen and shows a notice: the toolbar view, cut to that one rectangle (`PageFs`, `Note`).
- **Tab memory (`tab_memory.rs`):** the rules and page scripts for low memory, pause and unload. An unloaded tab is a `BrowserTab` whose `TabView` is empty; the tabs on screen are loaded at `MainEventsCleared`, whichever command showed them. The tabs of the last session start unloaded, but for the one in front.
- **Session:** the open tabs are written to `session.json` within a minute of a change and at the end.

## 2. When something fails
- `watch_engine` hears of every ended or hanging WebView2 process and writes it to `crash.log` (`crashlog.rs`; panics and native faults go there too).
- The whole engine ended: Shunno saves the session, starts itself again (`--after=<process id> --crashed`; the new one waits until the old one is gone) and says what happened. After less than a minute it starts with a New Tab in front; the third time it stops with a message.
- The toolbar's process ended: its page is loaded again and asks for its state (`REFRESH_UI`). A page's process: Reload works.
- Shunno itself ended within a minute of its start (`running` in the data folder, `crashlog::begin`): the next start puts a New Tab in front.
- WebView2 missing or not starting: a Windows message says what to do.

## 3. How a page is opened
1. `open_page`, or a new tab's `Then::Open` / `Then::Become`, asks `with_scriptlets` to put the filter lists' scriptlets for the site in the tab. That takes WebView2 5 to 80 ms; the page is opened when it is done. At the start both wait for the filter lists (`Blocker::ready`, at most 5 s), which are loaded on a thread of their own before the window is made. A link to another site announces it when the mouse button goes down (`PREPARE:`).
2. `NavigationStarting`: HTTPS only, the site's settings (`SitePolicy`), which requests are looked at (`NetFilters`), scriptlets of the last site out.
3. `WebResourceRequested`: `Blocker::verdict` lets a request go, blocks it, answers with the stand-in the rule names, or sends it to a cleaned address (`$removeparam`). A frame's request waits for its site's scriptlets (`hold_frame`).
4. At document start `content_guard.js` asks for the page's hiding rules (`COSMETIC:`) and gets a style sheet, plus the rules a style sheet cannot express. Frames get their hiding rules from the host (`hide_in_frames`, `frame_hide.js`). `$csp` rules travel with the site's scriptlets (`list_policy.js`).
5. `NewWindowRequested`: `permissions::popup_rule` decides; an allowed window becomes a tab and stays connected to its opener (`SetNewWindow`).

The address a tab shows is `state::Place`, fed by `NavigationStarting`, `SourceChanged`, `ContentLoading` and `NavigationCompleted`. Messages of the page script arrive through `listen_to_page`, not through `wry`, whose handler ends the program on addresses such as `blob:` and `file:///`.

## 4. Modules
- `src/main.rs`: start, event loop, the two message routers (toolbar, pages). What it works with is in `model.rs`; what it calls, by subject, in `engine_hooks.rs` (events of the web engine), `tab_view.rs`, `page_script.rs`, `page_rules.rs`, `layout.rs`, `window_frame.rs`, `fullscreen.rs`, `tab_groups.rs`, `asking.rs` (permissions, windows of pages), `ext_host.rs` and `dialogs.rs`.
- `src/backup.rs`: the backup file and merging it. `src/translate.rs`: addresses of translated pages and back.
- `src/state.rs`: settings, site policies, bookmarks, history, session, profiles; JSON in `%LOCALAPPDATA%\ShunnoBrowser\`, written through a temporary file.
- `src/sanitizer.rs`: what typed text means (address or search, public suffix list), tracking parameters, AMP, which addresses are public.
- `src/blocker.rs`: Brave's `adblock` engine, two of them as in Brave (lists with first party protection, all others). List catalog and conditions (`!#if`), downloads (compressed, only what changed; YouTube's lists every 8 hours, all daily), cache of the compiled engines with a build key. Disguised trackers are a set of hashes beside the engines (`HostSet`).
- `src/scriptlets.rs`: the wrapper around a site's scriptlets and Shunno's own small set, used until the published resources are there.
- `src/downloader.rs`: segmented HTTP downloads, HLS and DASH through FFmpeg, yt-dlp, queue, helper tools.
- `src/passwords.rs`, `src/permissions.rs`, `src/https_guard.rs`, `src/secure_dns.rs`, `src/extensions.rs` (packages, their signatures, updates that take their place at the next start), `src/importer.rs`, `src/updater.rs`, `src/userscripts.rs`, `src/little.rs` (Little Shunno, one instance per profile, default browser).
- `src/ui_chrome.rs`: the toolbar page, one HTML document, which `build.rs` packs into the EXE. `src/bin/sign_update.rs`: signer used by CI.
- `assets/js/content_guard.js`: the page script (hiding rules, download button, password menu, find, element picker, Peek). `scriptlet_page.js`, `stream_replace.js`, `reader.js`, `tab_*.js`, `offline_page.js`: see their first lines.

## 5. Tests
- `cargo test`: `tests/core_tests.rs` (rules, parsing, decisions) and `tests/fuzz_parsers.rs`.
- `python tests/page/run.py`: the page script and the toolbar page in a real Chrome.
- CI runs both; the EXE itself is tried by hand on Windows.
