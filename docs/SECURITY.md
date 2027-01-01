# Shunno Browser: security and privacy

State: v2.61.0. What is protected, how, and what is not.

## Reporting a problem

Use [Security, Report a vulnerability](https://github.com/asanaim/ShunnoBrowser/security/advisories/new) (private; only the maintainer sees it). Please do not open a public issue. Name the version (Settings, About), the page or file that shows it, and what an attacker gains. Only the newest version gets fixes; installed copies update themselves within a day.

## Boundaries

| Who | May do |
|---|---|
| Web page, its frames | What any page may do in Microsoft Edge WebView2 (sandboxed renderer processes, site isolation, SmartScreen on) |
| Shunno's page script (`assets/js/content_guard.js`), one per page, runs in the page's own world | Report to the browser with a small set of messages; every message is untrusted input |
| Toolbar page (`src/ui_chrome.rs`) and Little Shunno's bar (`src/little.rs`) | Give commands to the browser |
| `ShunnoBrowser.exe` | Everything the Windows user may do |

The page's world is the page's: a script of the site can change any function the page script uses later. So nothing secret is handed to the page script before the user has chosen it, and what matters is checked again in the browser.

## Pages and the browser

1. **Messages from pages** carry a 128 bit token made at every start and compared in constant time. It keeps other scripts and frames from sending messages in the page script's name. It is no boundary against the site itself, so the browser checks every message: which page sent it is WebView2's word, never the message's, and addresses to be fetched may not be local ones (`sanitizer::is_public_http_url`) unless the page is local itself.
2. **Calls into pages** go through one property and a word made at every start. The property has the same name everywhere, so a page can tell that Shunno is there; calls without the word do nothing.
3. **The toolbar's pages** are complete in themselves: a policy (`default-src 'none'`) lets them load and send nothing, they cannot be navigated, open no windows and have none of a web page's keys. Text from pages is escaped before it is shown (`escapeHtml`, `encodeAttr`).
4. **Address bar.** The registered name of the site is stressed and never cut off. Pages without encryption, and sites whose certificate the user has overridden, are marked "Not secure". The address is the one WebView2 reports for the page on screen; where a page only starts to go is not shown, and neither is an address for a window that its opener can still write in. What the user asks for shows at once, until that page is there, its loading ends or something else loads instead (`state::Place`).
5. **Full screen.** When a page fills the screen, a notice over it names the site and how to leave, for four seconds. Esc ends it even if the page hangs, and so does another tab in front.
6. **Pop-ups.** A window opens only after a click; otherwise the user is asked, per site. It opens as a tab with address bar, blocker and permissions, and keeps its link to the page that opened it, which sign in and payment need.
7. **Permissions** (camera, location and so on) are asked in the toolbar, per site, and never remembered for private tabs.
8. **HTTPS only** (switch in Privacy) tries https first and asks before it falls back.

## Passwords

* **Storage.** `%LOCALAPPDATA%\ShunnoBrowser\passwords.vault`, encrypted with Windows DPAPI for the current Windows user. A copy on another PC or for another user cannot be opened. A program running as the same user can open it, as with every browser.
* **Matching.** Exact scheme, host and port; a leading `www.` is ignored. An `http://` page never gets a password saved for `https://`.
* **Filling.** The menu below a login field is drawn in a closed shadow root with functions taken before the page's first script ran. It accepts only a real click on a menu that has been completely visible for half a second. Only then is the password sent to the page, after another check of the site, which the script that carries it repeats. From that moment the page has it, as with any password typed there.
* **Saving** only after the user presses Save. Private tabs never offer it.
* **Showing and copying** asks for Windows Hello, where it is set up.
* WebView2's own password saver is off. "Old built-in passwords" in Settings removes what it kept before v2.17.

## Downloads

* A download gets the cookies WebView2 holds for its own address and no others, and at most the origin of the page as referrer. On a redirect to another site neither goes along. FFmpeg gets cookies bound to their domain.
* Addresses that a page supplies, and every redirect from them, must be public ones.
* File names lose path separators, control and direction characters and reserved Windows names. A finished file never replaces another one, and "Replace" deletes only the file that an earlier download of the same link made. Files get the mark of the web, so that SmartScreen and Office check them.
* The Windows parts the EXE needs are loaded from Windows' own folder, both those linked in and those asked for later. Windows' programs (Explorer, taskkill) are started by their full path.
* Update information is signed and carries an end date, signed too. Copies that get no current, signed information say so. A release has to follow at least every 180 days.
* Lists of others than uBlock Origin and Brave cannot use trusted scriptlets.
* Known limits: a user script you approve can still leave its wrapper (`@match` is then not a boundary), so approve only scripts you have read. Extensions that the engine lists under an unknown ID are not shown.
* Cookies of paused downloads are kept sealed with DPAPI and dropped at the end. Downloads of private tabs are kept in memory only.
* FFmpeg and yt-dlp come from their publishers, are checked against the SHA-256 published next to them, and are compared with the newest release before use, once a day at most. They end with the browser.

## Content blocking

* Filter lists are untrusted text. Conditions are read as Brave reads them. Only Brave's default lists may use uBlock Origin's `trusted-*` scriptlets, and those come from a file whose Ed25519 signature matches Shunno's update key.
* Scriptlets are installed for one site and check it themselves. The request for a page waits until they are in place. They run in the frames of their site too.
* Rules with `:style()` cannot load anything.

## Updates

* The manifest is signed with Ed25519, the EXE is checked against its SHA-256 and size, and downloads come from this repository only. Without a readable manifest Settings, About says so.
* Only a push to `main` publishes. Actions and the sources of the scriptlets are named by commit; the signing key is given to the signing steps alone.

## Backup

* The file is encrypted and authenticated with XChaCha20-Poly1305; the key comes from your password through Argon2id (64 MB, 3 passes). A wrong password or a changed byte restores nothing. Windows Hello is asked before saved passwords go into a backup.
* Whoever has the file can try passwords at home for as long as they like: choose a long one. Shunno cannot open a backup without it.
* Restoring takes over the user scripts of the backup and your approval of them.

## User scripts and extensions

* User scripts run only after the user has approved the SHA-256 of their text.
* Extensions are unpacked with size limits into Shunno's folder. Every `.crx` is checked as Chromium does it (CRX3): all signatures in it must be right, and one must be by the key its id is made from. A package from the Chrome Web Store must carry the store's own signature and the id that was asked for. Packages of the old kind (version 2) are refused. A `.zip` or a folder has no signature; it is your own choice.
* Extensions from a store are looked up there once a day. A newer version is checked in the same way and takes its place at the next start. If it asks for more than the one in use, it waits until you allow that in the Extensions panel. Extensions added from a file or folder are not updated.

## Translation

Google opens the page itself (`translate.google.com`), so it learns the address of a page you translate, and the text of a selection. Nothing goes there before you ask. Addresses in the local network are never sent, nor a name and password in an address.

## What stays on the PC

`%LOCALAPPDATA%\ShunnoBrowser`: settings, bookmarks, history (5,000 pages), open tabs, permissions, passwords, filter lists, WebView2's profile, `crash.log` (time, version and kind of failure, no addresses). "Clear History" also empties WebView2's own list of visited pages; "Cookies and cache" is in Settings, Privacy. Private tabs use a profile that WebView2 deletes.

## Known limits

* The EXE is not code signed; SmartScreen warns about new downloads of it.
* The engine is WebView2: its security depends on Microsoft's updates, and Shunno cannot do what it offers no interface for. Not done: `$replace` rules (Brave does not support them either). `$csp` rules are put into the page's head, where the directive `sandbox` has no effect. In frames inside frames, and for rules by text or ancestor in any frame, nothing is hidden. Trackers behind a name of the site itself (CNAME) are known from a list only, which is off by default.
* A program running as the same Windows user can read everything above.
* An attacker who can withhold the update manifest can keep a copy from learning about an update. After 14 days without one Shunno says so.
* One maintainer; no independent audit.

## Dependencies

`cargo audit`, run daily by `.github/workflows/security.yml`, on 28 December 2026: no known vulnerability in the 400 crates of `Cargo.lock`, about half of which are in the EXE or its build on Windows. Its only note is about `field-offset`, a withdrawn release that is not used on Windows.
