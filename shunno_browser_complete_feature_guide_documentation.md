# Shunno Browser (`v2.61.0`)

**Shunno Browser** is a fast, lightweight, privacy-first Windows desktop web browser built in **Rust** (`tao` + `wry` / Microsoft Edge WebView2 + `tokio` + `reqwest`) with an integrated **multi-connection download accelerator (1 to 32 connections)**, **live media stream sniffer**, **floating media download pill**, and **optional FFmpeg DASH HD muxer**.

---

## Key Features

### 1. Multi-Threaded Download Engine & Media Sniffer
* **Up to 32 Parallel HTTP Range Connections:** Probes `Accept-Ranges` and splits large downloads across 1 to 32 connections (16 by default).
* **Your folder:** files, PDFs and screenshots go straight to the Downloads folder of Windows, or to a folder you choose in Settings, Downloads.
* **What was blocked:** "This site" lists the blocked hosts of the page, with "Allow here" for each, and pauses the filter lists for 15 minutes.
* **Global Privacy Control:** on by default, in Settings, Privacy.
* **Files behind a login:** a download gets the cookies the browser holds for the file's own site, and no others, so attachments and courses load without a second login.
* **Smart Filename & Extension Resolution:** Resolves clean filenames from HTTP `Content-Disposition` (`filename*=` UTF-8 and `filename=`), page/media titles, and MIME `Content-Type` headers—preventing tokenized CDN streams (`videoplayback`, hashes) from saving as garbled or extensionless files.
* **Floating Shadow-DOM Media Download Menu (`0↓ Download`):** Hovering over any HTML5 video player, `<audio>` player, or downloadable file link displays an isolated floating download pill with **live HTTP `HEAD` / `Range(0-0)` file size probing** (`MB` / `GB`).
* **Streams on the page:** video and audio that the page loads (`.mp4`, `.webm`, `.m3u8`, `.mpd`, `.mp3` and others, by their content type) are listed in the Downloads panel, for the tab they belong to.
* **Optional FFmpeg DASH Video + Audio Muxer:** Automatically pairs split DASH video and audio streams and muxes them losslessly into a single `.mp4` file (`ffmpeg -c copy`) with FFmpeg, which Shunno downloads on first use and keeps up to date (or finds in `PATH`).
* **Multi-Line Batch URL Downloader:** Paste dozens of URLs (separated by newlines, commas, or spaces) to deduplicate and queue all downloads concurrently.

### 2. Privacy and Ad Blocking
* **Network-Level Ad & Tracker Shield:** Blocks ad networks and tracking endpoints directly in WebView2 `WebResourceRequested` before requests leave your PC.
* **Content Blocker (Settings, Content Blocker):** Choose filter lists from a fixed catalog (Brave's default lists on by default; EasyList, EasyPrivacy, uBlock filters, Peter Lowe's list, uBlock Privacy and Badware, EasyList Cookie, Fanboy Social and Annoyance, IndianList, uBlock Unbreak), update them automatically every 1, 4, 7 or 14 days (every day by default) or with Update Now, and keep your own rules in **My Filters** (Adblock Plus / uBlock syntax, with Import and Export as `.txt`).
* **Element Picker:** Right click a page and choose **Hide Element on Page…**, or use **Hide an Element on This Page** in Settings, Content Blocker. Point, click, widen with Broader or Narrower, then **Hide Once** or **Hide Always** (saved as `site##selector` in My Filters).
* **YouTube:** Brave's default lists and uBlock Origin's scriptlets remove the ads, as in Brave. Shunno has no ad code of its own there.
* **Pop-ups:** a window opens only after a click. Otherwise Shunno asks, and remembers the answer per site.
* **Clearing:** Clear History (also WebView2's own list), cookies and cache of all sites (Settings, Privacy) or of one site.
* **Encrypted DNS (Settings, DNS):** Cloudflare, Google, Quad9, AdGuard, OpenDNS, CleanBrowsing or your own https server. Applies after a restart, to web pages only.
* **Per-Site Settings (`site_policies.json`):** Customize JavaScript, Images, Ad Shield, Mobile Site (User-Agent) and Page Zoom independently per domain.
* **Private / Incognito Tabs (`Ctrl + Shift + N`):** Browse without saving history or session tabs, plus one-click **Clear Site Data** (`localStorage`, `sessionStorage`, and site cookies).

### 3. Clean Interface, Full Dark Mode & Multi-Search
* **Decluttered Top Toolbar:** Minimal tab strip (`+` new tab, `✕` close tab — closing the final tab exits the browser cleanly) and compact navigation bar (`‹`, `›`, `↻`, Search Engine Selector, Omnibox, `⚡ Downloads`, `☰ Menu`).
* **Full Dark Mode (Settings, Appearance):** Transforms both the Shunno Browser interface and active webpages into a comfortable dark theme while preserving natural colors on images and videos.
* **Multiple Search Engines + Custom Engine Manager:** Switch instantly between **DuckDuckGo**, **Google**, **Startpage**, **Bing**, and **YouTube**, or add any custom `%s` search provider in Settings, Search.
* **True Live-DOM Offline HTML Snapshot:** Saves the live rendered DOM (`outerHTML`) as a standalone `.html` file instead of fetching a cold redirect stub.
* **Distraction-Free Reader Mode (`F9`):** Strips page clutter into clean typography for long-form reading.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + T` | Open New Tab |
| `Ctrl + W` | Close Active Tab (exits browser if last tab) |
| `Ctrl + Tab` / `Ctrl + Shift + Tab` | Switch to Next / Previous Tab |
| `Ctrl + L` | Focus Address Bar |
| `Ctrl + R` / `F5` | Reload Current Page |
| `Alt + Left` / `Alt + Right` | Navigate Back / Forward |
| `Ctrl + J` | Open Multi-Threaded Downloads & Sniffer Drawer |
| `Ctrl + D` | Bookmark Current Page |
| `F9` | Toggle Reader Mode |
| `F11` | Full Screen |
| `Ctrl + S` / `Ctrl + Shift + S` | Save Page / Sleep Background Tabs |
| `Ctrl + H` / `Ctrl + Shift + O` / `Ctrl + Shift + A` | History / Bookmarks / Search Tabs |
| `Ctrl + +` / `Ctrl + -` / `Ctrl + 0` | Zoom In / Zoom Out / Reset Zoom (100%) |

---

## Building on Windows

### Prerequisites
* Windows 10 or Windows 11 (x64) with Microsoft Edge WebView2 Runtime (pre-installed on Windows 10/11)
* [Rust toolchain](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`)

### Build Command
```powershell
cargo build --release --target x86_64-pc-windows-msvc
```
The compiled executable will be generated at `target/x86_64-pc-windows-msvc/release/ShunnoBrowser.exe`.