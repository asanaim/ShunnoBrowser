# Shunno Browser (শূন্য ব্রাউজার) — v2.55.0

A light desktop browser for Windows 10 and 11, written in Rust. One EXE of about 4.5 MB, a built-in ad and tracker blocker, and a download manager that uses several connections per file. No account and no telemetry of its own.

**[Download ShunnoBrowser.exe](https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe)** (64 bit). Double click to run; there is no installer.

> Windows may show "Windows protected your PC" because the EXE is not code signed. Choose **More info**, then **Run anyway**. Updates are signed separately and checked before they are installed.

![Settings](docs/images/settings.png)

## What it does

**Browsing**
- Tab groups, pinned tabs, split view, and vertical tabs in a bar on the left.
- Peek: Shift+click a link to preview it. Little Window: a small quick window from any app (Ctrl+Alt+N).
- Reader (F9), find in page, command palette (Ctrl+K), PDF export, Picture in Picture, playback speed.
- Light and dark appearance, or follow Windows.
- Background tabs use little memory after a minute, pause after 15 and unload after an hour (Settings, Tabs). They can also sleep at once (Ctrl+Shift+S) or close after a time you choose.
- Import from other browsers. Chrome extensions as far as WebView2 supports them.

**Privacy**
- Content blocker built on [Brave's adblock-rust engine](https://github.com/brave/adblock-rust) with Brave's default filter lists, your own rules and an element picker.
- On YouTube, Brave's lists and uBlock Origin's scriptlets do the work. Shunno does not add its own ad code there.
- Encrypted DNS: Cloudflare, Google, Quad9, AdGuard, OpenDNS, CleanBrowsing or your own server.
- HTTPS only mode, tracking parameters removed from links, cookie banners rejected, permissions per site.
- Password manager encrypted for your Windows account, with Windows Hello before a password is shown.
- Private tabs with their own temporary session.

**Downloads**
- Up to 32 connections per file, with pause and resume, a queue, a speed limit and duplicate detection.
- HLS and DASH video through FFmpeg, and streaming sites through yt-dlp. Both are downloaded on first use and checked against their SHA-256.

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

## Known limits

- Pages are drawn by the installed Edge WebView2 engine, so compatibility and engine updates follow Edge.
- On YouTube only known ad and tracking hosts are checked at network level, as long as you have no rules of your own; its ads are removed by scriptlets.
- YouTube changes its ad delivery often. When it does, ads or warnings can appear until the filter lists catch up.
- The blocker is weaker than Brave or Firefox with uBlock Origin: no CNAME uncloaking and no rewriting of network responses (`$replace`), because WebView2 offers neither.
- Encrypted DNS covers web pages only, not Shunno's own downloads and list updates, and applies after a restart. The engine ignores it on PCs managed by an organisation.
- No sync: bookmarks, passwords and history stay on this PC.
- One maintainer, and no independent security audit.

## Privacy

Shunno sends no usage data. It contacts GitHub for updates and scriptlets, the filter list publishers for lists, and the publishers of FFmpeg and yt-dlp when those are first needed. WebView2 is a Microsoft component with its own [privacy statement](https://www.microsoft.com/privacy/privacystatement). Data is stored in `%LOCALAPPDATA%\ShunnoBrowser`; delete that folder to remove everything.

## Build from source

Needs [Rust](https://rustup.rs) (stable) and the Visual Studio C++ build tools on Windows.

```
cargo test --release --locked
cargo build --release --locked
target\release\ShunnoBrowser.exe
```

After changing `assets/js/content_guard.js`, run `bash scripts/minify_js.sh` (needs Node).

More: [Architecture](docs/ARCHITECTURE.md), [Security](docs/SECURITY.md), [Releasing](docs/RELEASING.md), [Changelog](CHANGELOG.md).

## Problems and ideas

Open an [issue](https://github.com/asanaim/ShunnoBrowser/issues) with your Windows version, the Shunno version (Settings, About) and the page address. Report security problems through **Security, Report a vulnerability** if it is available on the repository, and not in a public issue.

## License

Free to use. Proprietary: Copyright (c) 2026 Sayed Naim, all rights reserved. The source is visible for transparency; it is not open source. See [LICENSE](LICENSE). Components from others are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
