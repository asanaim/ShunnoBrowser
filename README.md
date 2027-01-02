# Shunno Browser (শূন্য ব্রাউজার) — v2.62.0

A light desktop browser for Windows 10 and 11, written in Rust. One EXE of about 5 MB, a built-in ad and tracker blocker, and a download manager that uses several connections per file. No account and no telemetry of its own.

**[Download ShunnoBrowser.exe](https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe)** (64 bit). Double click to run; there is no installer.

> Windows may show "Windows protected your PC" because the EXE is not code signed. Choose **More info**, then **Run anyway**. Updates are signed separately and checked before they are installed.

<img src="docs/images/settings.png" width="640" alt="Settings, General: default browser, translation, backup and restore">

## What it does

**Browsing**
- Tab groups, pinned tabs, split view, and vertical tabs in a bar on the left.
- Peek: Shift+click a link to preview it. Ctrl+click opens it behind the page. Little Window: a small quick window from any app (Ctrl+Alt+N).
- Reader (F9), find in page, command palette (Ctrl+K), PDF export, Picture in Picture, playback speed.
- Light and dark appearance, or follow Windows.
- Background tabs use little memory after a minute, pause after 15 and unload after an hour (Settings, Tabs). They can also sleep at once (Ctrl+Shift+S) or close after a time you choose.
- Your tabs come back after a crash, a power cut or a restart of Windows; only the one in front is loaded until you open the others.
- Backup and restore (Settings, General): passwords, bookmarks, settings, site settings, filters and user scripts in one file, locked with a password you choose. Without that password nobody can open it.
- Translation of pages and selected text through Google, when you ask for it.
- User scripts of your own, and zoom remembered per site.
- Import from other browsers. Extensions from the Chrome Web Store and Edge Add-ons, as far as WebView2 supports them, checked and kept up to date.

**Privacy**
- Content blocker built on [Brave's adblock-rust engine](https://github.com/brave/adblock-rust) with Brave's default filter lists, read as Brave reads them, your own rules and an element picker. The lists are brought up to date every day while Shunno is open, YouTube's every 8 hours.
- On YouTube, Brave's lists and uBlock Origin's scriptlets do the work. Shunno does not add its own ad code there.
- Encrypted DNS: Cloudflare, Google, Quad9, AdGuard, OpenDNS, CleanBrowsing or your own server.
- HTTPS only mode, a mark on pages that are not secure, tracking parameters removed from links, cookie banners rejected, permissions per site.
- Pop-ups open only after a click; otherwise Shunno asks. A page that fills the screen is named.
- Password manager encrypted for your Windows account, with Windows Hello before a password is shown.
- Private tabs with their own temporary session.

**Downloads**
- Up to 32 connections per file, with pause and resume, a queue, a speed limit and duplicate detection.
- Files go to the Downloads folder of Windows, or to a folder you choose (Settings, Downloads).
- "This site" shows what was blocked, allows a host there, and pauses the filter lists for 15 minutes. Global Privacy Control is on by default.
- HLS and DASH video through FFmpeg, and streaming sites through yt-dlp. Both are downloaded on first use, checked against their SHA-256 and kept up to date.

## Requirements

- Windows 10 or 11, 64 bit.
- Microsoft Edge WebView2 Runtime. Windows 11 and current Windows 10 have it.

## Shortcuts

| Action | Keys | Action | Keys |
|---|---|---|---|
| New tab | Ctrl+T | Settings | Ctrl+, |
| Close tab | Ctrl+W | Command palette | Ctrl+K |
| Reopen closed tab | Ctrl+Shift+T | Downloads | Ctrl+J |
| Search tabs | Ctrl+Shift+A | History | Ctrl+H |
| Address bar | Ctrl+L | Bookmarks | Ctrl+Shift+O |
| Find in page | Ctrl+F | Reader | F9 |
| Zoom | Ctrl + / − / 0 | Full screen | F11 |
| New window | Ctrl+N | Bookmark this page | Ctrl+D |

## Security

- Every package Shunno is built from is checked for known security problems daily, on GitHub.
- Details and what is not covered: [Security](docs/SECURITY.md).

## Known limits

- Pages are drawn by the installed Edge WebView2 engine, so compatibility and engine updates follow Edge.
- On YouTube only known ad and tracking hosts are checked at network level, as long as you have no rules of your own; its ads are removed by scriptlets.
- YouTube changes its ad delivery often. When it does, ads or warnings can appear until the filter lists catch up.
- The blocker does a little less than Brave's: trackers disguised as part of a site are known from an optional list only, and frames inside frames get no hiding rules.
- Encrypted DNS covers web pages only, not Shunno's own downloads and list updates, and applies after a restart. The engine ignores it on PCs managed by an organisation.
- No sync between devices: use a backup to move bookmarks, passwords and settings to another PC. History, cookies and extensions are not in it.
- Pages you are signed in to, and pages in the local network, cannot be translated.
- Extensions added from a file or folder are not updated by themselves; those from a store are.
- One maintainer, and no independent security audit.

## Privacy

Shunno sends no usage data. It contacts GitHub for updates and scriptlets, the filter list publishers for lists, and the publishers of FFmpeg and yt-dlp when those are first needed. If you added extensions from the Chrome Web Store or Edge Add-ons, it asks that store for newer versions once a day. Translation sends the page address or the selected text to Google, only when you ask for it. WebView2 is a Microsoft component with its own [privacy statement](https://www.microsoft.com/privacy/privacystatement). Data is stored in `%LOCALAPPDATA%\ShunnoBrowser`; delete that folder to remove everything.

## Build from source

Needs [Rust](https://rustup.rs) (stable) and the Visual Studio C++ build tools on Windows.

```
cargo test --release --locked
cargo build --release --locked
target\release\ShunnoBrowser.exe
```

After changing `assets/js/content_guard.js`, run `bash scripts/minify_js.sh` (needs Node). The page script and the toolbar have tests of their own in a real Chrome:

```
pip install playwright
python tests/page/run.py
```

More: [Architecture](docs/ARCHITECTURE.md), [Security](docs/SECURITY.md), [Releasing](docs/RELEASING.md), [Changelog](CHANGELOG.md).

## Problems and ideas

Open an [issue](https://github.com/asanaim/ShunnoBrowser/issues) with your Windows version, the Shunno version (Settings, About) and the page address. Report security problems [privately](https://github.com/asanaim/ShunnoBrowser/security/advisories/new), not in a public issue.

## License

Free to use. Proprietary: Copyright (c) 2026 Sayed Naim, all rights reserved. The source is visible for transparency; it is not open source. See [LICENSE](LICENSE). Components from others are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
