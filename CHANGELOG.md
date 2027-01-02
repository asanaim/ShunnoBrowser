## v2.62.0

### Changed
- A smaller EXE: the toolbar page is stored compressed.
- The ad filter checks each request faster.
- The toolbar does much less work for each update: the downloads list is drawn only while its panel is open, and other lists only when they change.

## v2.61.0

### Added
- "This site" lists what was blocked on the page, with "Allow here" for each host.
- The filter lists can be paused for 15 minutes.
- Global Privacy Control, on by default (Settings, Privacy). The header goes with the requests Shunno checks; the page value is on every site.
- Each published EXE comes with a build attestation from GitHub: `gh attestation verify ShunnoBrowser.exe -R asanaim/ShunnoBrowser`.
- The signed update information now carries an end date of 180 days. Copies from this version on say so when what they get is out of date.

### Changed
- Bookmarks import asks for the file. An export never replaces an earlier one, and the same for the download list.

### Fixed
- Hardening of the page script, the password menu, downloads, user scripts, updates and the programs Shunno starts.
- Clear History also empties Recently Closed. Site switches changed in a private tab are not written to disk.
- A settings or rules file that cannot be read for a moment is no longer replaced by an empty one.
- An interrupted download keeps what it has.
- A page that keeps changing its icon no longer rebuilds the toolbar each time.

## v2.60.0

### Changed
- Downloads go straight to the Downloads folder of Windows, also when you have moved that folder. Up to now they went to a folder "ShunnoBrowser" inside it, sorted into subfolders by kind. PDFs, screenshots and saved pages go there too. Files downloaded earlier stay where they are, and the list still opens them.
- Settings, Downloads shows the folder in use. "Change" opens the folder dialog of Windows; before, the path had to be typed.

### Fixed
- "Replace" deletes only the file that an earlier download of the same link made, and only if it is unchanged. It used to delete any file with that name.
- A video from yt-dlp never takes the place of a file that is already in the folder.
- A small download that finished at once stayed "Downloading" in the list until something else happened.
- The Windows parts the EXE needs are loaded from Windows' own folder.

## v2.59.1

### Fixed
- YouTube showed ads when its tab was one of those opened again at the start: the page came before the filter lists were loaded and then stayed without their rules, for every video until it was opened anew. Pages now wait for the lists, which are loaded first of all, beside the window. That takes about a tenth of a second and does not delay the start.
- The rules of a site were taken out and put in again at every page, although nothing had changed. After an update of the lists, open tabs get the new rules at once.

## v2.59.0

### Changed
- The parts that make the window and hold the web engine (`tao`, `wry`, `webview2-com`, `windows`) are the newest ones: 18 releases of `wry` and 10 of `tao` at once. The project no longer needs a changed copy of one of them.

## v2.58.0

### Added
- Backup and restore (Settings, General): passwords, bookmarks, settings, site settings, filters and user scripts in one file, locked with a password you choose. It opens on any PC, also after Windows was installed anew. Restoring adds passwords and bookmarks and takes over the settings.
- Translate Page in the menu, and Translate Selection in the right click menu. Google does the translating, after asking you the first time. "Show Original" leads back. The language is in Settings, General.
- Every package Shunno is built from is checked for known security problems daily, on GitHub.

### Fixed
- A website could mark parts of its page as a title bar, so that dragging or double clicking there moved or maximised Shunno.

### Changed
- The largest source file was split into parts by subject. Nothing in the program changes by that.

## v2.57.0

### Fixed
- After bringing Shunno back from the taskbar the page stood in a small box in the corner for a moment. A minimised window keeps its layout now.
- The warning before a site without encryption is no longer a page of its own in the tab's history: Back leads straight to the page before it, also after "Continue".
- A site that has a secure connection but answers "not found" no longer gets that warning.

### Added
- Extensions from the Chrome Web Store and Edge Add-ons are kept up to date: looked up once a day, in use from the next start. If a new version asks for more permissions, it waits for you in the Extensions panel.
- The signature of every extension package is checked, as in Chrome.
- Content blocker: hiding rules work in frames, address rules clean the video streams of some TV stations, and page policies (`$csp`) are applied.
- An optional list against trackers that are disguised as part of the site (Settings, Content Blocker, Privacy).
- If no update information arrives for 14 days, Shunno says so.

## v2.56.0

### Fixed
- YouTube's "Ad blockers violate YouTube's Terms of Service" no longer comes up because of Shunno. Two causes: parts of the filter lists that are meant for Firefox only were applied, and Shunno's own ad skipper was recognised. The lists are now read as Brave reads them, and the ad skipper is gone.
- About 3,500 rules of the default lists that Shunno ignored now work as in Brave:
  - Stand-ins: many blocked scripts are replaced by a harmless copy, so video players and shops that wait for them go on.
  - Rules by text, by ancestor or with an action: sponsored posts, page scrolling after a cookie wall is hidden, YouTube's surveys.
  - Rules in frames: a YouTube video in another site gets YouTube's rules.
- "My filters" can allow (`@@`) what the lists block.
- A site's scriptlets are in place before its first page comes.
- The address bar could go on showing the previous page after a click into the address and back into the page.
- Large downloads no longer freeze the window at the end.
- Addresses: a router (`192.168.0.1`), `localhost:3000` and names in the local network open; `node.js` and `3.14` are searched.
- Files left over from failed downloads are removed at the next start. They could take many gigabytes.
- The open pinned tab lost its icon in a crowded or restored tab bar.
- Full screen from a page (the button of a video player) fills the screen, not only the page area. A short notice names the site; Esc or F11 leaves. Also in split view and in the Little Window.
- Pages that a site makes itself, such as PDF and invoice previews, and HTML files from your PC closed Shunno. They open now.
- The address bar changes when a page is there, not when it only starts to load. After a download, or when loading is stopped, it keeps the address and title of the page on screen. Going back to the start of a tab shows the New Tab page.
- Keys pressed in the Little Window acted on the main window: Ctrl+W closed a tab there. Now it closes the Little Window.
- The hiding rules of the filter lists work in Peek and in the Little Window.
- Names in the filter bar of Downloads were cut off (now All, Active, Done, Paused, Failed).
- After "Restart to Update" Shunno could stay closed.
- After "Continue" on a site without encryption, the address had a mark of Shunno's in it and had lost its own place (`#...`).
- Visits that older versions wrote several times into the history show once, and addresses that did not load are left out.
- Dark mode: pages that set no background of their own had black text on dark grey. They are white now, as in other browsers.
- A piece of a panel stayed in the toolbar after opening an extension store from it, or a bookmark with the middle button.
- Closing a tab leads back to the tab it was opened from, as in Chrome, unless you have gone to another one since.
- The frame of Peek sat three pixels beside its page.

### Added
- A thin line under the address while a page loads, and Reload becomes Stop. Back and Forward are dimmed when there is nowhere to go.
- Recovery: when the web engine stops, Shunno starts again with your tabs and says so. Failures are noted in `crash.log`, without addresses. If Shunno ends within a minute of its start, the next start opens a New Tab in front, so a page cannot do it again and again.
- The open tabs are saved while Shunno runs, not only at the end. Restored tabs load when you open them; the tab in front and pinned tabs come back as they were.
- "Not secure" in the address bar for pages without encryption or with a wrong certificate. The name of the site stands out in the address and is never cut off.
- Pop-ups open only after a click; otherwise Shunno asks, per site. A window a site opens stays connected to it (sign in, payment) and can close itself.
- Ctrl+click and the middle button open a link behind the page.
- Settings, Privacy: Cookies and cache, Clear.
- Tabs can be used with the keyboard (arrows, Enter, Delete) and say what they are to a screen reader.
- Settings, About: Licenses. The license texts of all open source parts are published with the EXE.

### Changed
- Security: the address bar, the password menu, the download helper, the toolbar page, pop-ups and the messages between pages and browser are hardened. docs/SECURITY.md describes the state.
- Filter lists are checked every day, YouTube's every 8 hours, also while Shunno stays open. Only what changed is downloaded, compressed: about 60 KB instead of 12 MB.
- yt-dlp and FFmpeg are compared with their newest release before use, once a day at most.
- History keeps 5,000 pages and no repeated entries, and is written every few seconds instead of for every page. Clear History also empties WebView2's own list of visited pages.
- Private tabs: downloads, streams found on pages and zoom levels are no longer kept or shown elsewhere.
- About says when the update information cannot be read, instead of "Up to date".
- The page script is smaller and changes nothing on YouTube's pages.

### Removed
- The switch "Skip YouTube ads" (see above).

## v2.55.0

### Changed
- Shunno's own look, inspired by Apple's design but not copied from it (docs/DESIGN.md):
  - The accent is the blue of Shunno's logo. Greys, reds and the colours of tab groups are Radix Colors. No Apple colour values or font names remain.
  - Every interface icon is from Lucide, in place of the earlier drawings.
  - Corners are 16 px again, the browser window included.
- Tab groups and profiles saved with the earlier colours keep their hue.

## v2.54.0

### Changed
- The interface follows the project's DESIGN.md:
  - One accent, Action Blue. Switches, progress and icons no longer use green, orange or coloured tiles. Red stays for errors and deleting, which DESIGN.md does not cover.
  - Inter in place of Segoe UI (the stand-in DESIGN.md names for SF Pro), in sizes 10, 12, 14, 17 and 21 and weights 400 and 600.
  - Surfaces have 18 px corners, the browser window included (before, 16). Compact controls 8 px, search fields and main actions are pills.
  - No shadows or gradients on the interface: layers are separated by colour and a hairline. The window keeps its shadow on the desktop.
  - Every button shrinks to 95 percent when pressed. Keyboard focus is a 2 px blue outline.
  - Dark mode uses its dark tile colours and Sky Link Blue; the tab strip is black.
- Parts of DESIGN.md that describe a shop website (product tiles, 56 px headlines, footer, 80 px spacing) have no counterpart in a browser and are not used.

## v2.53.0

### Added
- Background tabs give their memory back in three steps (src/tab_memory.rs):
  - After one minute out of sight, WebView2's low memory mode.
  - After 15 minutes the tab is paused, as before.
  - After one hour it is unloaded: its page is closed and loads again when you open the tab, at the same scroll position, with its session data and its earlier pages (toolbar Back button). Settings, Tabs: Never, 30 minutes, 1 hour or 4 hours.
- Never unloaded: tabs that are pinned, playing, private or on screen, tabs with text you typed, tabs in a call or in Picture in Picture, and any tab while WebView2 itself runs a download.

### Known limits
- After an unload, Alt+Left and Forward do not reach the pages from before it; the toolbar Back button does.

## v2.52.1

### Changed
- Every corner is 16 px: the browser window, Settings, panels, menus, dialogs, cards and groups. Windows 11 offers only 8 px for a window, so Shunno cuts its own shape and draws the shadow and the smooth edge itself (src/window_shape.rs). Maximized, snapped and full screen windows stay square. The Little Window keeps its Windows title bar and corners. Buttons, fields, tabs and icons keep their size-based corners.
- The window's edge and the maximize button dim with the page behind Settings and dialogs.

## v2.52.0

### Changed
- Passwords, Site Permissions and the download settings are sections of Settings. The menu is two rows shorter; the Downloads panel keeps the list and the link box, with the start time shown once a link is typed. Its settings button opens Settings, Downloads.
- Settings can be moved: drag its title bar or the empty part of its sidebar. It stays inside the browser window and below the tab strip, and keeps its place until Shunno closes. A double-click centres it.
- Settings and the tab strip have the same corner as the browser window (8 px, set by Windows 11; before, 16 and 12).

### Fixed
- "Connections per file" was not saved and applied only to links typed in the Downloads panel. It is now a saved setting for every download.
- Selecting text in Settings and letting go outside it closed Settings.

## v2.51.0

### Changed
- YouTube starts videos sooner:
  - The rule that renames YouTube's ad fields no longer holds a reply back until its last byte (uBlock Origin's version does, in Brave too). It replaces the text while the reply streams in (assets/js/stream_replace.js). Same rule, same result.
  - YouTube's own requests and the video no longer pass through Shunno's window thread. Only the ad and tracking hosts its pages call do. With any rule of your own in Content Blocker, every request is checked as before.
  - One page load made the toolbar rebuild about eleven times, 5 to 15 ms each, while the page's requests waited. Page events now share one update; bookmarks and history are sent only when they changed.
- Content Blocker is a section of Settings, in the same style.
- "Library" is gone (Safari has none). The toolbar button is Safari's open book from iPhone and iPad and opens Bookmarks and History; the menu has a row for each.
- Vertical tabs: New Tab and New Private Tab are filled bars as wide as the bar. The bar opens 45 ms after the pointer rests on it (was 150 ms) and is almost fully open 100 ms later. The page moves once, at the start, instead of on every frame.
- Command palette, search engine menu, settings sections and the dimmed background now fade and slide both in and out. Windows' "reduce motion" setting still turns this off.
- Filter lists that are switched off, and caches of older versions, are deleted from disk.

### Security
- serde_json 1.0.157 (RUSTSEC-2026-0650: a web page could crash the browser with deeply nested data), curve25519-dalek 5.1.0 and zip 9. `cargo audit` reports no known vulnerability.

## v2.50.0

### Added
- Encrypted DNS (Settings, DNS): Cloudflare, Google, Quad9, AdGuard, OpenDNS, CleanBrowsing or your own https server, without fallback to unencrypted DNS. System stays the default. Applies after a restart and to web pages only.
- Settings (Ctrl+,): a window with a sidebar and grouped lists. It holds every switch that was in the Controls popover, and all shortcuts.

### Changed
- The menu is a short list of actions. Per-site switches are under the site's name.
- README rewritten: it still described the YouTube code that v2.49.6 switched off.

### Fixed
- Filter list scriptlets that block requests (`prevent-xhr`, `prevent-fetch`) stopped with an error on every site, because the `scriptletGlobals` object uBlock Origin expects was never defined. On YouTube one of the 35 rules was affected: the one that holds back a playback check (`/api/stats/atr`).
- The cookie banner check read every button on the page on each frame in which anything changed, for as long as the page was open. It now runs at most every 0.6 s during the first 20 s.
- Element hiding rules of a page were added again with every page update, and the page's classes were collected even where the lists switch generic hiding off (YouTube). On a test page with YouTube's rules, Shunno's own script time fell from 230 to 330 ms to 40 to 55 ms over 5 seconds.
- Filter rules limited to a request method (`$method=`) saw every request as GET.

## v2.49.7

### Changed
- Vertical tabs: the rail now opens, closes and widens on hover with one CSS transition on the browser's own curve (0.13 s, was 0.15 s stepped from script), so it stays smooth however busy the window is; the page edge follows the rail's drawn width each frame.
- Menus: a panel's title row stays at the top while its contents scroll, over a blurred backdrop, with a hairline once content passes under it; lists without a title row (Library, tab search, palette, tab rail) fade out at an edge that has more to scroll instead of being cut. Controls got a title row like the other panels.

### Fixed
- A panel opened at the scroll position the previous panel was left at (for example Passwords opening half way down after Controls had been scrolled).
- YouTube ad blocker warning when Brave's scriptlet resources were never downloaded (their first download failed, for example in a build that ran before the release published the file): a missing resources file is now fetched at start and then every hour until it is there, instead of at the next list update (every 4 days).

## v2.49.6

### Changed
- YouTube and ad blocking now follow Brave's own setup (brave/adblock-resources list catalog and brave-core-crx-packager, checked 2026-12-22):
  - Brave's default lists are on by default: "Brave Default Adblock Filters" (uBlock Origin filters 2020 to 2026, general, badware, resource abuse, unbreak, quick fixes, link shorteners, EasyList, URLhaus, Brave unbreak, specific, social, Android, sugarcoat), "Brave Default Privacy Filters" (EasyPrivacy, uBlock Privacy), "Brave First Party Adblock Filters", Brave's cookie notice blocker and mobile app promo blocker. Existing choices get these added once; EasyList, EasyPrivacy and uBlock's lists show as contained in them. Brave's iOS-only list is left out.
  - Brave's default lists may use uBlock Origin's trusted scriptlets (Brave's `permission_mask: 1`); other lists and My filters may not.
  - Brave's first-party protection (its default Standard mode): the default lists do not block a site's own requests. On YouTube this lets YouTube's own statistics and ad pings through, as in Brave; third-party ad servers stay blocked.
  - Filter list scriptlets now run on YouTube (they were skipped there). Shunno's own YouTube ad code is switched off, and so are its extra exceptions; uBlock Origin's YouTube rules from Brave's lists do the work, as in Brave. The download button's stream detection and the ad skipper stay.
  - Scriptlets come from a resources file built the way Brave builds its "Ad Block Resources" component (uBlock Origin 1.78.0 scriptlets and redirect resources plus Brave's resources.json at a pinned commit). CI builds it on main, signs it with the update key and publishes it next to the EXE; the browser downloads it with the lists and uses it only if the signature matches. Until then Shunno's own smaller scriptlet set is used.
- Vertical tabs: the rail and the pages now move together, one step per frame, when the rail opens or closes (0.15 s); hovering the icon rail widens it after 0.15 s (was 0.4 s); titles fade instead of switching; New Tab and New Private Tab sit right after the last tab and scroll with the list.

## v2.49.5

### Added
- Vertical tabs, as in Chrome: switch on "Vertical Tabs" in the menu, or right click a tab and choose "Show Tabs to the Side" ("Show Tabs at the Top" switches back). Tabs move into a rail on the left under the toolbar; the tab strip row goes away and the window buttons end the toolbar row, whose empty space moves the window.
  - The button at the top of the rail switches between icons only (48 px) and icons with titles (232 px); pages move over to make room. Resting the pointer on the icon rail for 0.4 s widens it over the page with titles, without moving the page.
  - New Tab and New Private Tab sit under the list; the Shunno icon at the top is tab search. Drag tabs up or down to reorder; drag one out to the right to move it to a new window. Right-click menus and tab search open beside the rail.
  - Both choices are saved. Off by default; Reset Settings turns it off. Below 640 px of window width the rail shows icons only. In full screen the rail is hidden.
  - Other open windows take the change when they are next brought forward.

## v2.49.4

### Changed
- New Tab shortcuts are their own list, as in Firefox and Brave: they no longer come from bookmarks. Add a tile with "Add", edit one with a right click, remove one with ✕ (up to 24). New installs start with six (DuckDuckGo, YouTube, GitHub, Wikipedia, Internet Archive, Krishi Bank); an existing settings file keeps the list it has, and an emptied list stays empty. Bookmarks and the bookmarks bar are unchanged.

### Fixed
- YouTube "Ad blockers violate YouTube's Terms of Service" dialog: hidden and removed when it appears, its backdrop and scroll lock cleared, and the video resumed if it was playing (the sound kept playing under the dialog). Also, on YouTube the page CSS now hides only what uBlock Origin hides there, YouTube's own statistics pings are left to the filter lists instead of being blocked by the page script, and blocked requests answer a plain 403 "Forbidden" instead of naming Shunno. Tested on a simulated page only; live YouTube watch pages could not be checked here (Google serves this machine a captcha).

## v2.49.3

### Changed
- Bookmarks as in Chrome: the Library lists every folder as a folder, "Bookmarks bar" first (the folder formerly called Favorites; stored data unchanged), then your own folders. "Show bar" is back in the Library footer, and Ctrl+Shift+B shows or hides the bookmarks bar. The New Tab section is called Shortcuts; it still shows the bookmarks bar.

### Added
- Crash record: a panic or a native fault is written to `crash.log` in the app data folder (`%LOCALAPPDATA%\ShunnoBrowser`), with the code location or fault address. Release builds stop at once on a panic and showed nothing before; this is to trace the crash reported when uploading a file, which could not be reproduced here (no Windows). Nothing is sent anywhere.

## v2.49.2

### Changed
- Every panel is 340 px wide: the Content Blocker, Passwords, Extensions, Site Permissions and Tab Search panels were 400 px, wider than the Menu, Library and Downloads.
- The address field is wider (up to 860 px, 60 % of the window) and the New Tab search field always has exactly its width.
- Library shows bookmarks only: no Favorites folder (bookmarks in Favorites are listed plainly at the top, your own folders follow) and no Favorites Bar switch, which moved to the menu's settings. Favorites still feed the New Tab page and the Favorites bar.

## v2.49.1

### Fixed
- YouTube showed only grey placeholders (v2.49.0). The new hook on `Array.prototype.push` read properties of whatever YouTube pushed; YouTube pushes host objects whose getters throw "Illegal invocation", so YouTube's start up (`bindHistoryStateFunctions`) stopped. Found by loading the real YouTube home page in Chromium with and without Shunno's script: the error appeared only with it. The hook now checks the type with `ArrayBuffer.isView` (reads nothing) inside a `try`, and every YouTube hook, the fetch and XMLHttpRequest blockers included, can no longer throw into the page: on any failure the page gets the original call or response.
- The history hooks are Proxy wrappers too (pages that check for native functions see native ones).
- New test `yt_hooks_safe_test`: fails on v2.49.0 with the same error, passes now. Live YouTube home now loads without page errors here, as with Shunno's script off; watch pages could not be checked live (Google serves this machine a captcha).

## v2.49.0

### YouTube: Brave's approach
Brave runs uBlock Origin's YouTube rules for Chromium. Read against those rules (quick-fixes.txt, 10 December 2026), Shunno differed where it mattered:
- Shunno edited the page's own data on every load: it pruned every `JSON.parse` result and replaced the inline player response. uBlock does that only in Firefox; in Chromium it leaves the page's data alone. Shunno now does the same: no `JSON.parse` pruning (except Shorts ad entries, as uBlock), no inline edits, no deleting of server side ad configuration.
- In the player's network answers (player, get_watch, playlist, watch, resolve_url; fetch and XMLHttpRequest) the keys "adPlacements" and "adSlots" become "no_ads", as uBlock's rules do. Only those addresses are read; other responses pass untouched.
- Recovery now matches uBlock's rule: the error test reads both error formats (the message renderer and the newer interstitial) and requires both of YouTube's markers; the client variant is carried in the InnerTube user agent ("; oaeb", "; eafg", then none), the outgoing player request is adjusted to it, comment requests get it removed, and a stuck player is detected from YouTube's own signals. v2.46 checked one format only, so the error in the report was never retried.
- Ad media with a stale "expire" stamp from googlevideo is blocked (uBlock's rule uses a fixed date range; here it follows the clock), the `#player-ads` element is no longer hidden and the YouTube statistics request uBlock unblocks is not blocked: both are what YouTube's detection looks for.
- No JavaScript fingerprint changes on YouTube: its player attestation measures the same values and can notice changes made from JavaScript (Brave changes them inside the engine, where the page cannot see it).
- Kept: the 17 s timer, abnormality callback, fetch bypass fixes, stitched ad skip, the toast rule, and the six hour fallback (now after the last variant).
- Tested with a simulated player and simulated network answers in Chromium. Not tested against live YouTube: it refuses this test machine with "Sign in to confirm you're not a bot".

### Motion
- Small moving parts use a damped spring (about 2 % overshoot, as UIKit's default springs): switch knobs, segment thumbs, presses.
- Segmented controls (Appearance, Library, Downloads filter) have one thumb that slides to the chosen segment.
- Switches stretch their knob while pressed; setting rows give press feedback.
- Alerts zoom down into place as iOS alerts do; popovers keep their drop from the button.
- "Keyboard shortcuts" opens with its height and a turning arrow.
- Reduced motion in Windows settings still turns all of it off.

### Lighter
- On YouTube, less work per page: no hook on every JSON parse, no recursive walk of player data, response bodies read only for the five player addresses, and the recovery check runs at most every 250 ms however busy the page is.

## v2.48.0

### Added
- Settings: "Reset Settings" returns every setting to its default after a confirmation: switches, appearance, search engines, download options (folder, connections, speed limit, queue), reader appearance, per site settings and zoom, and filter list choices. Kept: bookmarks, history, passwords, cookies, downloads, extensions, home shortcuts, approved user scripts and "My filters". Takes effect at once, except "Darken All Sites", which applies at the next start as before.

### Fixed (final review)
- HLS without FFmpeg read each media segment fully into memory with no limit; a segment over 256 MB is now refused.

### Final review method and result
- Searched every source file for unbounded network reads, panics outside tests, and HTML built from values without escaping; ran `cargo clippy` for the Windows target. Found: the HLS segment read above (fixed). Clippy reports style lints only (redundant casts, `return` statements, argument counts), no correctness lints. The remaining `unwrap`/`expect` calls are at startup (window creation, Tokio runtime) or after a check that makes them safe. Every interpolated value in the toolbar UI is escaped or is a number, a fixed string or an id.
- Known limits, unchanged: not code signed; scriptlets can miss a site's first page load; FFmpeg fetches HLS playlists a second time; Peek and Little Shunno lack element hiding; YouTube recovery depends on YouTube internals.

## v2.47.0

### Changed
- The menu is regrouped: This page (speed, PiP, Split, PDF), Your data (Library, Passwords, Extensions), Privacy (Blocker, Site Permissions), Windows (New, Little, Palette), Appearance, Settings. The shortcut list folds away under "Keyboard shortcuts", one per line.

### Fixed (final audit)
- YouTube recovery: a retry waited for nothing, so all three client variants could be used up before the first had loaded; now one retry at a time with 6 seconds to settle. Opening another video resets the variants. The six hour fallback reacted to any UNPLAYABLE player response, which deleted, private and region locked videos also give (a regression from v2.45.0); it now reacts only to YouTube's playback error texts, as before v2.45.0.
- The rule hiding YouTube's "ad blockers" toast was never added (the page has no document element when Shunno's script starts); it is now added when the page is ready.
- HLS before FFmpeg: alternative renditions (#EXT-X-MEDIA) and key URLs are checked as well; a playlist with more than 24 variants and renditions is refused instead of checked in part; playlists over 10 MB are refused instead of read into memory. Still not covered: FFmpeg fetches the playlists again and follows redirects and name lookups itself.
- Replace (overwrite) on an audio download removed the video download of the same page too; it now replaces only the same kind.
- Events from a Peek in a background window went to the focused window and were lost. Each window keeps its own layout cache (the windows wiped each other's).
- The page script's fetch and XMLHttpRequest hooks are Proxy wrappers like the others, and a blocked request fails like a network error without Shunno's name. The scriptlet error marker is kept inside the script, not on window. The message serializer no longer calls the page's String or isFinite. Escape for Peek ignores synthetic key events.
- Downloads use WebView2's own user agent, not one the page reports.
- README and the feature guide: Tidy on Start, 32 connections, removed Drop Basket and old shortcuts (Ctrl+Shift+D, Alt+R, Alt+D, F6), current shortcut table.

### Review of the final audit
- All findings were checked against the code and were true. The HLS double fetch (FFmpeg reading a playlist a second time) is reduced, not closed: closing it means handing FFmpeg rewritten local copies of every playlist, which cannot be checked without Windows and FFmpeg.

## v2.46.0

### Security
- A page could set the address shown for its tab. Shunno's page script reported the address in a message built with the page's own `JSON.stringify`, which a page can replace, and the browser stored whatever address the message held: address bar spoofing, a false history entry, and a way around the local network check for download probes (that check compares against the tab's address). The address now comes from WebView2 only; the page message supplies title and cookies. The page script builds its messages with its own serializer from functions saved at start, ignores `Object.prototype.toJSON`, sends page details from the top frame only, and ignores synthetic key events (a page could dispatch Ctrl+W).
- Extension pages opened in Peek received the page script and its message token when a setting changed. They are now skipped.
- HLS through FFmpeg: a public playlist could point FFmpeg at the local network. Every variant playlist and segment is now checked before FFmpeg starts (as the built in fallback already did). Not covered: key URLs and redirects inside FFmpeg.
- yt-dlp cookie files mark cookies from https pages as Secure.
- History import: a crafted `History-wal` could request a 262 GB buffer (64 KiB pages times 4,000,000). Capped at 512 MB, and frames are now accepted only with a valid SQLite checksum, so a half written commit from a running browser is not applied.
- The update manifest is read with a 64 KiB cap even when the server sends no length.
- Only this EXE (or its `.old.exe` name during an update) counts as Shunno for link hand off; a file such as `ShunnoBrowser_evil.exe` beside it no longer does.

### Fixed
- Extensions without a PNG icon stopped the toolbar UI from updating (a leftover call to a function removed with Profiles).
- HTTPS-Only: http links in Peek and Little Shunno stayed blank (the upgrade and the warning page looked for the tab only among normal tabs).
- HTTPS-Only: two tabs opening the same http site at once showed a false "no secure connection" warning in the second.
- With several windows: a sheet open in one window stretched another window's toolbar view, windows shared one toolbar height, and a closed window's handle was forgotten before it was destroyed. Per tab bookkeeping of closed tabs is now released.
- Filter lists: the status line counted lists already contained in Fanboy's Annoyance List, and their age could keep an update pending.
- Scriptlets: json-prune-fetch-response read only JSON or text responses (not media) and drops stale length and encoding headers; remove-node-text also cleans scripts inside inserted elements and script text added after the element; aborted scripts throw a random per page marker instead of a fixed word, kept out of the page's error handlers.
- Downloads: deleting a yt-dlp download removes its work folder; Overwrite also replaces a copy that had been renamed from the server's file name.
- Reader: srcset values with data: URLs were dropped (split on every comma); pages that enforce Trusted Types get a named policy for the article parser where the page allows one.
- Library and tab search each have their own host helper (one silently replaced the other).
- Saved tab groups are checked on load like edited ones.

### YouTube
- When YouTube answers the removed ads with its generic "Something went wrong" (playability UNPLAYABLE, help article 3037019) or a player that never loads, Shunno now requests the video again with a different client variant (channel screen, then two request parameter values) and reloads it at the same position, the approach of uBlock Origin's current YouTube fixes, written as Shunno's own code. Also from those fixes: YouTube's anti blocker promise callback becomes a no op, the inline script that saves a clean `fetch` is emptied, iframes get the page's `fetch`, server side stitched ads are skipped to their end, Shorts ad entries are removed, and the anti blocker toast is hidden. Only when every variant has failed does the six hour fallback switch ad removal off. Tested with a simulated player in Chromium; not against live YouTube, and YouTube changes these internals often.

### Changed
- Full screen left the menu (F11). New Chrome shortcuts: Ctrl+H History, Ctrl+Shift+O Bookmarks, Ctrl+Shift+A Search Tabs.
- The minifier is pinned (terser 5.51.4). The release notes text no longer lists Spaces and profiles. README, ARCHITECTURE, the feature guide and THIRD_PARTY_NOTICES were corrected (panel layout, connection count, site settings file, filter list update interval).

### Review of the code audit
- True and fixed: findings 1 to 13 and the low items above, with these limits: Peek and Little Shunno still lack element hiding, the element picker and HttpOnly cookies for floating pill downloads (finding 3, second part); Readability itself still assigns HTML and can fail on Trusted Types pages (finding 12).
- True, not fixable here: scriptlets can miss a site's first page load. WebView2's NavigationStarting offers no deferral in this SDK, so registration cannot be awaited. How often this happens was not measured.
- Not verified: that a page's iframes could send the tab's messages (WebView2 delivers frame messages through separate frame events); the top frame check is in place either way.
- Not adopted: clippy and cargo audit in CI (clippy is not clean yet; the dependency advisories are listed in SECURITY.md).

## v2.45.0

### Added
- Scriptlet support for filter lists. Rules like `example.com##+js(set, ads.enabled, false)` were parsed but produced nothing, because adblock-rust needs the script bodies and Shunno gave it none; every such rule in uBlock filters, Privacy, Badware risks and Unbreak was ignored. Shunno now ships its own implementations of 17 common scriptlets (set-constant, abort-on-property-read/write, abort-current-script, json-prune, json-prune-fetch-response, no-setTimeout-if, no-setInterval-if, adjust-setTimeout, adjust-setInterval, no-fetch-if, addEventListener-defuser, no-window-open-if, noeval-if, remove-attr, remove-class, remove-node-text, with their usual short names). They run in the top frame of the site being opened, registered at each navigation. "trusted-*" scriptlets stay unsupported (adblock-rust refuses them for untrusted lists). YouTube is left to Shunno's own player code. Tested: the assembled code in Node and in Chromium (Playwright); not run in WebView2 on Windows.
- Shortcuts: Ctrl+S saves the page, Ctrl+Shift+S puts background tabs to sleep. A shortcut line in the menu lists the rest.

### Changed
- The menu drops the buttons that have shortcuts or a better place: zoom (Ctrl + / − / 0 and Ctrl+wheel), Find (Ctrl+F), Reader (F9 and the address bar icon), Save (Ctrl+S), Sleep Tabs (Ctrl+Shift+S) and Capture. Capture saved only the visible part of the page, which Windows' Win+Shift+S also does (with a region choice).
- Menu, Library, Downloads and the bookmark popover share one width (340 px).
- The search engine button in the address bar is a circle; in the menu each search engine takes one line (long addresses end with an ellipsis, full address in the tooltip).
- With Fanboy's Annoyance List on, EasyList Cookie List and Fanboy's Social Blocking List are no longer downloaded or compiled separately: the Annoyance List already contains both (easylist.to). The panel marks them "(in Fanboy's Annoyance List)".
- New installs check filter lists every 4 days instead of 7 (EasyList and EasyPrivacy declare "Expires: 4 days"). Existing settings are kept; 1 day can be chosen in the panel.
- YouTube: the JSON and Response hooks are now Proxy wrappers, so the page sees native functions, as with uBlock's scriptlets. YouTube's 17 second anti blocker timer runs at once (the timer uBlock's `nano-stb, [native code], 17000` rule targets). The six hour fallback (ad removal off, one reload) now also triggers when the player response says UNPLAYABLE or ERROR, not only on known error texts.

### YouTube "Something went wrong" (reported with Brave working)
- uBlock Origin's current YouTube fixes (quick-fixes.txt, 3 December 2026) include trusted scriptlets that rewrite YouTube's own inline script, change the InnerTube client context and retry the video when the player reports UNPLAYABLE. Brave runs those rules; Shunno cannot (they need the trusted scriptlet engine, and uBlock's code is GPL while Shunno is proprietary). Shunno's fallback is therefore to stop its YouTube ad removal when YouTube refuses playback. Not tested against live YouTube.

### Review of the filter list audit
- True and acted on: Fanboy's Annoyance List contains the Cookie and Social lists; uBlock specific scriptlets were skipped (all of them, not partly); no CNAME uncloaking; adblock-rust is 0.13.6; fingerprint farbling uses Proxy wrappers.
- Wrong: "Week, switch to Day if available". Day is available (1, 4, 7 or 14 days).
- Not verified (no measurement here): rule counts (135k, 250k to 300k), RAM (15 to 35 MB), "85 to 90% of Brave", and the statements about Brave, Firefox, Helium, Chrome and Safari in the comparison table.

### Review of the feature list
- Wrong: Shunno has no Spaces (removed in v2.38.0). Tab groups and Peek exist.
- Done: README and SECURITY now state the ad blocking ceiling, the YouTube limit, no third party audit and one maintainer.
- Not adopted: vertical tab rail and nested pinned folders (large, cannot be checked without Windows; declined before), sync through a file in OneDrive or Google Drive (needs an encryption and merge design shared with the Android app; a project of its own), a local CLI or MCP control bridge (any local program could then drive the browser and its signed in sessions).

## v2.44.0

### Fixed
- Ctrl plus mouse wheel (and pinch) did not zoom a page. The web view library switches WebView2's own zoom control off unless the builder asks for it; tabs now ask (`with_hotkeys_zoom(true)`). The zoom change is read back through the existing zoom event, so the toolbar percentage and the per site zoom stay in step. Ctrl plus, Ctrl minus and Ctrl 0 are still handled by the browser's own key handler as before.
- In the Controls menu, a card title and its button (Site Controls with Clear Site Data, UserScripts with Folder) and the Search Engines fields (Name, address, Add) now sit on one row. A long site name is cut with an ellipsis instead of pushing the button down.

## v2.43.0

### Fixed
- EXE icon shown black in Explorer. The icon file has not changed since v2.17.1 and its frames are valid and blue, so the cause could not be reproduced here (no Windows). The EXE resource used 32 bit bitmap frames for 16 to 64 px, the legacy format that depends on an alpha plus mask pair; it now carries PNG frames for every size (`assets/app_res.ico`, same artwork). The window and taskbar icon code still reads `assets/app.ico`. If an old file still shows a black icon after you run the new build, Explorer's icon cache is stale: restart Explorer, or run `ie4uinit.exe -show`.

### Changed
- The Controls menu is narrower (330 px instead of 400) and its buttons sit in an even 3 column grid with centred labels. Set as Default moved under Settings.

### Review of the browser list, second pass
- Nothing further is added from the list. Local bangs (v2.42.0) and Arc import (v2.40.0) were the items that fit. What remains (vertical tabs, encrypted sync, Windows 11 window material, a first launch with no network request) is either a large feature or cannot be checked without Windows, and is declined here for that reason.

## v2.42.0

### Added
- Bang shortcuts in the address bar, resolved on the device: `!yt cats`, `cats !yt` or `!gh` alone (opens the site). 25 built in: g, ddg, b, sp, yt, w, wbn (Bangla Wikipedia), wt, gh, so, r, maps, osm, a, imdb, npm, crates, docsrs, pypi, mdn, ia, wb, tr, scholar, ud. The query is percent encoded and goes only to the site named by the bang, never to your search engine. An unknown bang, or one in the middle of the text, is an ordinary search as before.

### Review of the "other lightweight browsers" list
- Adopted: local bangs (small, private, testable here). Arc import was added in v2.40.0.
- Not adopted: vertical tabs and layout presets, end to end encrypted sync with Android, Windows 11 Mica or Fluent window material (each is a large feature, and the window material cannot be checked without Windows), a first launch that makes no network request (it would change when filter lists and update checks run; say if you want it as an option), the 13,000 bang list (25 cover common use, no bulk data to ship), and splitting `main.rs` (see v2.41.0). The comparison's statements about other projects, their star counts and release plans were not verified.

## v2.41.0

### Changed
- The Controls menu is grouped instead of one wrapped row of 15 buttons: View (zoom, full screen, Split, Reader, appearance), This page (Find, PiP, speed, Capture, PDF, Save), Browser (Library, Passwords, Extensions, Content Blocker, Permissions, New Window, Little, Palette, Sleep Tabs, Set as Default) and Settings. The Site Controls card now holds only what acts on the current site (Clear Site Data and the per site switches); Passwords, Permissions, Extensions, New Window and Content Blocker moved out of it.

### Housekeeping
- Removed `vendor/webview2-com/.cargo-ok` (a Cargo extraction marker).

### Second audit review
- Already fixed and unchanged: the 6 earlier High and Medium findings (see v2.39.0), CI failing when `content_guard.min.js` differs from `content_guard.js` (a unit test, run by `cargo test --release --locked` in `main.yml`).
- The two "high risk" diffs it asked about were checked: the v2.39.0 change to `ui_chrome.rs` renders no new page controlled text (the question sheet still escapes title and message with `escapeHtml`), and the `downloader.rs` change only adds the size cap to helper downloads (redirect, file name, Range, Mark of the Web and yt-dlp argument handling are untouched).
- Not adopted: splitting `main.rs` and `ui_chrome.rs` (a large refactor with no defect behind it, untestable on Windows here), deleting `scripts/sign_update.py` (the documented key generator), and changes to README, SECURITY and ARCHITECTURE (the audit named no defect in them).

## v2.40.0

### Added
- Import from Arc for Windows: its Chromium profile (found under the Store package folder `TheBrowserCompany.Arc_*`) is offered in Import with the other browsers. Arc keeps pinned tabs in its own file, so history is what comes across; bookmarks only if the profile has a `Bookmarks` file.

### Comparison with Search Browser (macOS, WebKit), reviewed
- The comparison listed Spaces and Profiles as Shunno features. Both were removed in v2.37.0 and v2.38.0, so those rows were out of date. Its Search figures also differ from the project README (about 8 MB, not 10.7 MB, and Arc and Dia import covers saved passwords).
- Adopted: Arc import (Arc has a Windows build with a Chromium profile). Dia is macOS only, so it is not added.
- Not adopted now: lazy restoration of session tabs (needs the tab list to hold tabs without a web view, a change across the tab code that cannot be tested without Windows here; sleeping tabs already suspend after 15 minutes idle), vertical tabs with nested folders, rebindable shortcuts (each is a large feature on its own), and a winget manifest (needs a versioned, hashed installer URL per release, and winget review of an unsigned EXE is uncertain).

## v2.39.0

### Fixed
- Clear History (and every other question sheet) opened after a bookmark popover was drawn clipped in the top left corner: the popover left its anchored state on the shared sheet. A question is now always a centred Apple style alert with equal width Cancel and action buttons.
- The bookmark popover (Add, Edit, Add to Favorites) opened in different places: under the bookmark button when it was visible, in the middle of the window when it was not (New Tab page, sidebar). It now always hangs from the toolbar, as in Safari: under the bookmark button, or under the right end of the address field when the button is hidden.
- yt-dlp and ffmpeg helper downloads (and their checksum files) were read into memory whole before the SHA-256 check. They are now streamed with a 400 MB cap.

### Housekeeping
- Removed the unused `examples/sample.rs` from the vendored webview2-com copy.
- The feature guide at the repository root named v2.33.0; it now names the current version.

### Audit review
- A pasted audit of an older archive listed 15 points. These were already fixed in the source and are unchanged: extension path joins (`safe_join`, locale name check), zip and file size limits (`take(limit + 1)`, entry cap), streamed filter list fetch, per window tab reveal state, extension install off the UI thread, serialised blocker refresh and settings writes, no page script or IPC token on extension pages, a drift test for the minified content script, a parser fuzz test run by CI, no IPC token in the offline page, synthetic test fixtures.
- Not adopted: splitting `main.rs` into modules (a large refactor with no defect behind it, unverifiable on Windows here), and deleting `scripts/sign_update.py` (documented as the key generator in `docs/RELEASING.md`; CI signs with the Rust binary).

## v2.38.0

### Removed
- Spaces: the Space button next to the tab strip ("Personal"), the Spaces panel, New Space, moving tabs between Spaces, the palette entries and the commands, the Space tint on the tab bar, and `spaces.json` handling. There is one set of tabs. Ctrl+Tab and Ctrl+Shift+Tab step through all tabs. Sessions saved with Spaces still open (the old field is ignored); a leftover `spaces.json` file is not read.
- Leftover profile state sent to the toolbar (profile list, link routing).

### Fixed
- Moving the window to a monitor with a different display scaling left the pages at their old pixel size: the layout cache added in v2.34 compared logical sizes only. The cache is now cleared when the scale factor changes.

### Added
- A fuzz test (`tests/fuzz_parsers.rs`) that feeds random hostile strings to the URL, file name, header, rule list and manifest parsers and random bytes to the history database reader; none panicked.

### Audit result
- No other defects found by clippy (style notes only), by the fuzz test, by a syntax and undefined handler check of the toolbar script, or by the browser suites. See the notes in the pull request for what was and was not examined.

### Not verified
- Nothing ran on Windows. The DPI fix and the removal of Spaces were checked by compiling, source tests and the browser simulation only.

## v2.37.0

### Removed
- The profile feature: the Profiles button in the menu, the Profiles panel, New Profile, the palette entries and the commands behind them. The browser now runs as its one default profile. Data of profiles created earlier is left on disk untouched (`%LOCALAPPDATA%\\ShunnoBrowser\\Profiles`), and `--profile=` still opens one.

### Changed
- The Downloads list is a compact popover (300 px wide, was 400 px); the floating download pill menu is at most 280 px wide and 260 px tall (was 400 by 320).

### Security (from the 2.36.0 audit)
- A `cookies.txt` left behind by a crashed yt-dlp job is deleted at the next start. Documented in docs/SECURITY.md.
- Tests for the sealed cookie queue: no plain text in the saved queue, old plain queues still load, an unreadable sealed value is dropped, and (run by CI on Windows) a real DPAPI round trip.
- README states the WebView2 runtime requirement and the limits that follow from it.
- Not adopted: signing the executable (needs a code signing certificate the project does not have; the release workflow already signs when one is configured).

### Not verified
- Nothing ran on Windows here; the DPAPI round trip test runs in CI.

## v2.36.0

### Security
- WebView2 SmartScreen navigation protection is no longer disabled.
- Download session cookies are no longer stored in plain text in `downloads_queue.json`: they are DPAPI sealed, and dropped when the download completes. An old plain text queue is converted on the next save. After a restart a paused download that needs a login may have to be restarted from its page.
- `url` updated to 2.5.9.
- `zip` 2.6.1 advisories reviewed: no vulnerable call path; documented in docs/SECURITY.md.

### Removed
- The profile button on the toolbar. Profiles remain in the menu.

### Not verified
- Nothing ran on Windows; DPAPI sealing and SmartScreen behaviour were checked only by compiling and by source tests. The release executable is still not code signed.

## v2.35.0

### Fixed
- Narrow windows: the window had no minimum size and the layout never went below 400 px, so under that width the toolbar view stuck out past the window edge. Minimize, Maximize, Close, Bookmark, Downloads and Menu were cut off and the right edge could not be grabbed for resizing. The window now has a minimum size of 420 by 320 px, the layout uses the real window size, and below 760 px the address field shrinks while all buttons stay visible (extension icons are hidden below 760 px, the Reopen Tab button below 520 px).
- The Downloads list and the other popovers always fit inside the window width.
- The Downloads arrow is sized to match the Bookmark icon.
- The Reload icon was redrawn as a clean circular arrow.

### Not verified
- Nothing ran on Windows/WebView2. Narrow layouts were checked in a browser at 420, 480, 560, 700 and 1000 px wide; the minimum window size and the resize border depend on Windows and were checked only by compiling.

## v2.34.4

### Changed
- The Reload button moved from the address field to the toolbar, right after Forward.
- The Downloads arrow is drawn at the size of the bookmark glyph (both about 11 by 14 px).

### Fixed
- YouTube showing a playback error that only went away after clearing site data and switching the blockers off and on: the cause could not be reproduced here, so the page now recovers by itself. If the player shows "something went wrong" or "an error occurred" for more than 1.5 seconds while the ad fields are being pruned, pruning is switched off for six hours (per profile, stored in the site's local storage) and the page reloads once. Clearing site data resets it. The fallback ad skipper stays on. "Video unavailable" and private video messages do not trigger it.

### Not verified
- The YouTube recovery was tested against a simulated player error page, not against real YouTube; the real cause is still unknown.

## v2.34.3

### Removed
- The "Drop Link" basket in the bottom right corner of pages, and its Drop Basket switch in the menu.

### Fixed
- The download list opened from the floating download bar now stays inside the window at any size (it narrows, slides left and opens above the bar when needed), so the Get button can always be clicked.
- A second click on the open download button closes the list.
- With no connection the page no longer shows the Edge error page with the Edge logo in the corner; a plain "You are offline" page with Try again is shown instead (it retries on its own when the network returns). Certificate and other errors still show the built in warning.

### Not verified
- The offline page was not run on Windows (the error page replacement needs WebView2); the download list was tested in a browser at 1000x900, 420x360 and 330x300.

## v2.34.2

### Changed
- Tab widths follow Chrome's numbers: up to 240 px each, down to 28 px (icon only) for tabs that are not current, the current tab never below 56 px, and the close button on tabs that are not current from 84 px wide. Everything else in the tab strip is unchanged.

## v2.34.1

### Fixed
- The grey Shunno icon is the one on the New Tab tab in the tab strip. The icon at the top left and the one above the New Tab search box have their colour back (v2.34.0 greyed those by mistake).
- Closing the last of many tabs: the others stretch at once (their widths are only held when a tab in the middle is closed), and the tab that becomes current is marked current immediately instead of after the window's reply.

## v2.34.0

### Added
- The icon at the top left now opens tab search, as in Chrome: a search box, your open tabs (click to switch) and recently closed tabs (click to reopen, newest first, up to 15). Arrow keys and Enter work. It used to open the New Tab page.

### Changed
- On the New Tab page the Shunno icon at the top left and the one above the search box are grey.

### Not changed
- Tab widths, opening and closing already follow the Chrome behaviour of v2.33.0; no new tab strip changes in this version.

## v2.33.2

### Fixed
- Slow tabs with many tabs open: every layout pass resized and hid every tab's web view (about 60 window calls per click with 30 tabs, seen in a screen recording). Each tab's view state is remembered now and only changes are applied; a hidden tab is hidden once and sized when it is shown.
- Maximize button on light to dark and back: it no longer reaches its new colour before the toolbar does. The fade is stepped from the page's own frame clock (it was a window timer that ran ahead whenever the page animation started late).
- Closing a menu no longer forces a repaint of the whole window (the exposed area was first filled with the frame colour).

### Not verified
- Windows timings and the closing menu flash could not be measured from the build environment; the causes come from reading a screen recording and the code. Measured here: a state render with 30 tabs takes about 5 ms, so the tab strip page is not the slow part.

## v2.33.1

### Fixed
- The bookmark popup opens under the bookmark button, right aligned with a caret, like Menu and Downloads. It no longer opens in the middle of the window with a dimmed background.

### Reverted (v2.33.0 changes that were applied without measurement)
- Release profile back to `opt-level = "z"` (smaller executable). `lto`, `codegen-units = 1`, `panic = "abort"` and `strip` are unchanged.
- WebView2 arguments back to the v2.32.1 set: `--enable-gpu-rasterization`, `--enable-zero-copy` and `RendererCodeIntegrity` are no longer changed (the last one also weakened a browser protection).
- Tokio runtime back to its defaults (no worker limit, no lowered thread priority).
- Downloader writes per network chunk again (the 4 MiB block buffer is removed), the blocker's URL verdict cache is removed, and the page script no longer defers work to idle time.

### Kept
- `assets/js/content_guard.min.js` (50 KB instead of 83 KB; the size is a fact, regenerate with `scripts/minify_js.sh`).
- All v2.33.0 fixes: Chrome style tabs, the toolbar clip, extension and blocker audit fixes.

### Not verified
- Tab switching speed could not be measured on Windows from the build environment. If tabs still feel slow, the toolbar view that stays at full window size under a region (v2.33.0) is the first suspect; a timing capture on a Windows machine is needed before changing it.

## v2.33.0

### Fixed
- New Tab, Menu and Downloads flicker (also over YouTube): the toolbar view no longer changes size. It keeps the full window size and a window region decides how much of it shows, so opening a popover or the New Tab page is one instant change and no empty frame is drawn. The toolbar view always sits above the pages, and only the order of the pages changes on a tab switch.
- Tabs, as in Chrome: all tabs share the width equally and shrink together; the current tab is no longer kept wide beside icon only tabs (it only keeps room for its icon and close button). The New Tab button follows the last tab smoothly while tabs open and close, and the strip no longer jumps sideways when a tab opens.
- Bookmark button moved beside the Downloads button.

### Security (audit of v2.25.0 to v2.32.1)
- Extensions: icon and `_locales` paths from a manifest can no longer leave the extension folder. On Windows a path such as `\\host\share\x.png` or `C:\x.png` replaced the base folder (reading local files or contacting a network share); only plain relative paths inside the folder are accepted now.
- Extensions: a picked archive is read with a size cap before anything is loaded (a multi gigabyte file no longer exhausts memory), and an archive with more than 10,000 files is refused. Local installs run off the window's thread; store installs unpack off the async workers and each uses its own temporary folder (two clicks on Add no longer delete each other's file).
- Extension popup and options pages no longer receive the page script (it carries the IPC token and hooks that break an extension's interface).
- Content blocker: a list download is cut off as soon as it passes the size limit (chunked responses had no length up front); only one update round runs at a time; changes to the filter settings are serialized, so an update cannot drop another change.
- Element picker: a picker started on one page is cancelled when the tab navigates.
- Tab switching state is kept per window (a second window disturbed the first one's New Tab and tab reveal).

### Performance
- Release build: `opt-level = 3` (with `lto`, `codegen-units = 1`, `panic = "abort"` already set). The executable is larger than the size optimized builds.
- WebView2 gets `--enable-gpu-rasterization`, `--enable-zero-copy` and `RendererCodeIntegrity` disabled, in one `--disable-features` list (Chromium reads only the last one given).
- The page script is shipped minified (`assets/js/content_guard.min.js`, made by `scripts/minify_js.sh`; a test fails when it is out of date). The first scan of the page's classes and ids, and the media source scan, run when the page is idle.
- Blocker: recent verdicts for a URL on a page are kept in a bounded cache (cleared whenever the lists change).
- Downloads write in 4 MB blocks instead of one small write per network chunk; the download threads run below normal priority and leave one core free for the window.

### Not changed
- Web Push: WebView2 has no push service, so sites cannot subscribe to push messages. Notifications that a page shows while it is open work as before.

## v2.32.1

### Fixed
- Menu or Downloads opened over a page showed another tab's page (the tab kept drawn under the current one since v2.32.0 could end up on top beneath the popover). The current page is now always the one directly under the toolbar.
- Opening a New Tab no longer flashes: the page stays on top while the New Tab page draws at full size, then the New Tab page comes forward. Leaving the New Tab page for a tab works the same way the other way round (the New Tab page stays until the page has drawn).
- Tabs, as in Chrome: every tab with room shows its close button. A tight background tab drops it, so its title keeps the room and a click there selects the tab; the current tab always has it.

## v2.32.0

### Changed
- Tabs, Chrome layout: icon and title on the left (the title fades out at its end), close button on the right, on the current tab always and on others while hovered. All tabs share the width equally, and the New Tab and Private Tab buttons sit right after the last tab.
- Motion everywhere, on the curve of the tab animations: list rows (Downloads, Library, Passwords, Permissions, Extensions, Spaces, filter lists, Favorites, found media) glide to their new place when the list changes, new rows grow in, and download progress bars move smoothly. Moving between panels in an open popover resizes it smoothly and slides the new panel in. The New Tab page settles in (search, then Favorites). Notices fade in, and rows, tiles and buttons give slightly when pressed. Reduced motion turns it all off.

### Fixed
- Switching tabs no longer flashes. The tab you came from stays on screen under the new one. A page that was hidden is first shown underneath and brought to the front 70 ms later, after it has drawn (a web view that has just been shown draws an empty frame first). Switching back to the previous tab is instant.

## v2.31.1

### Fixed
- Maximize button on a light/dark switch: the window now fades the button itself, on the same curve and duration as the page cross-fade, from one message (the page used to send one message per frame, which arrived unevenly). The button is drawn off screen and copied in one step, so the glyph no longer flickers while it repaints.
- Switching tabs: the tab coming on screen is shown before the one leaving is hidden. Switching to a tab further right used to leave a frame with no page, which flashed. In the tab strip, switching changes no sizes and animates only colour.
- Downloads button: always in the toolbar again (since v2.28 it only appeared once there were downloads).

## v2.31.0

### Added
- Content Blocker panel (Site Controls, Content Blocker; also in the command palette).
- Filter lists: choose from a fixed catalog of maintained lists in six groups (Ads, Privacy, Security, Annoyances, Regional, Fixes). EasyList and EasyPrivacy stay on by default. Each list's text is kept on disk, so turning a list off, or editing My Filters, recompiles without downloading.
- Updates: automatic updates on or off, every 1, 4, 7 or 14 days, plus Update Now. A list that fails to download keeps its previous version; the status names the failed list. A list chosen while offline does not replace the rules in use until it arrives.
- My Filters: your own rules in Adblock Plus / uBlock syntax, with Save, Revert, Import (adds new rules, skips duplicates) and Export to a .txt file. Lines the engine cannot use are reported with their line number.
- Element picker: right click a page, Hide Element on Page…, or Hide an Element on This Page in the panel. Point and click, Broader and Narrower to choose a container, edit the selector, then Hide Once or Hide Always. Hide Always saves `site##selector` to My Filters.

### Changed
- Tab strip, Safari style: every tab shows its site's icon (or a lettered tile when the site has none) with a centered title. The close button sits at the left of the tab, on the current tab always and on others while hovered. The current tab keeps room for its title while others shrink to their icon. With many tabs the strip scrolls sideways (mouse wheel) with soft edges, and the current tab is always scrolled into view instead of being cut off. Tabs open by growing and close by folding away. While closing tabs with the mouse, the other tabs keep their width until the pointer leaves the strip, so the next close button lands under the pointer. Empty space in the strip moves the window. The New Tab button sits at the right end.

### Fixed
- YouTube: videos start at once instead of after a blocked ad. Ad fields are now removed from player data nested inside other responses (watch page data, `playerResponse` wrappers) and from `xhr.response`, and raw responses have their ad keys renamed before anything parses them, so the player never schedules an ad. When an ad still reaches the player, it is skipped as soon as the player marks it, and the video gets its sound and playback speed back afterwards (the shared video element used to stay muted or at 16x).

### Security
- The picker only reacts to real user input; a page cannot click for the user. The browser accepts a picked rule only from a tab where the user started the picker, builds the rule for that tab's own site, and refuses selectors that could escape a CSS rule or form another kind of filter.
- The picker's interface is built without HTML strings and styled with a constructable stylesheet, so it works on pages with strict CSP and Trusted Types.

## v2.30.0

### Fixed
- Maximize button: on a light/dark switch the native button now fades on the same curve and duration as the page cross-fade (0.38s) instead of jumping after it. Colour only updates repaint the button alone; the window region is rebuilt only when the button moves.
- Maximize button glyph is drawn with grayscale antialiasing, as Windows draws caption buttons, removing ClearType colour fringes.
- Favorites Bar: turning it on now shows it on the New Tab page as well as on web pages. Opening a New Tab keeps the bar as the setting has it, so it neither flashes nor vanishes. It still never shows as an empty strip.

## v2.29.0

* **Extension icons:** shown in their own colours at full strength (they were dimmed like the
  toolbar glyphs), taken from the 48 px icon so they stay sharp, and filled in for extensions saved
  by older versions. Extensions without an icon get a neutral grey letter instead of a blue square.
* **Extensions list shows only what you added.** WebView2's own built-in parts (Microsoft Edge PDF
  Viewer, Microsoft Clipboard Extension) are no longer listed; they belong to the runtime.
* **New Tab no longer flashes the Favorites bar** for a moment before the start page.
* **Many tabs:** a narrow tab no longer loses its close button. The current tab shows it in place
  of its icon (Safari); other narrow tabs select on click and close with a middle click.

## v2.28.0

Toolbar and bookmarks, rebuilt the way Safari does them.

### Toolbar
* **One button style.** Sidebar, Back, Forward, extensions, Downloads, profile and More are the same
  size with the same glyph size and no fill until hovered (filled while their popover is open).
* **Order as in Safari:** Sidebar (bookmarks and history) leads, then Back and Forward. Reload and
  Bookmark sit inside the address field as page actions. The Home button is gone (New Tab is the
  start page).
* **Downloads** appears once there are downloads; while some run, a ring shows their combined
  progress and a badge counts them.

### Bookmarks
* **Favorites** is the main folder: the New Tab page shows it as tiles (with Add), and the
  **Favorites Bar** shows it on web pages. The bar is off until you turn it on (Sidebar > Bookmarks),
  so there is no empty strip any more, on New Tab or elsewhere.
* **Add Bookmark (Ctrl+D or the bookmark in the address field):** choose the folder ("Add this page
  to", New Folder…) and the title. On a bookmarked page the filled icon opens **Edit Bookmark**:
  folder, title, address, Remove.
* **Sidebar popover:** Bookmarks / History switch, search, folders that open and close, edit and
  delete on hover; History grouped Today, Yesterday, Earlier; Clear History asks first.
* Existing bookmarks in "General" and the old New Tab shortcuts move into Favorites once.
* Right-click a favorite (bar or New Tab) to edit it; middle-click opens it in a new tab.

## v2.27.0

Fixes from testing v2.26.0.

### Downloads
* **Finished downloads open.** Click a file's name or icon in Downloads, or the new Open button, to
  open it with its default app (Windows still shows its warning for files from the Internet).
  "Show in folder" stays beside it.
* **A resumed download checks that the file has not changed** on the server: the size and the
  server's ETag or Last-Modified are recorded, and every range request carries If-Range. A changed
  file starts over instead of being stitched together from two versions.
* **No gaps after a power cut:** downloaded data is flushed to disk before the progress that
  claims it is saved.
* **Closing Shunno ends FFmpeg and yt-dlp.** They now start suspended and join the kill-on-close
  job before running, so the processes they start belong to it too; on quit Shunno also ends them
  directly.
* **Duplicate warning only for the same link.** Another file that merely has the same name is
  saved as `name (1).ext` without asking. The warning's choices are now Skip, Keep Both
  (`name (1).ext`) and Replace.

### Extensions
* **Install from the Chrome Web Store and Edge Add-ons** (Brave uses the Chrome Web Store). Open an
  extension's page and press **Add to Shunno** in the address bar; Shunno fetches the package the
  store serves to Chromium browsers and installs it. The Extensions panel links to both stores.
* Larger extension icons in the toolbar and the Extensions panel.

### Windows and dialogs
* **Add Bookmark and every other question no longer open under the page.** prompt/confirm dialogs
  were drawn inside the toolbar strip; they are now a sheet laid over the window (Add Bookmark with a
  folder list, rename, move, delete confirmations, "Use a new link").
* **F11 is smooth:** the window glides between its frame and full screen in about a quarter
  second with the page laid out every frame, instead of jumping and flashing. Turned off when
  Windows animation effects are off.
* **A changed site setting reaches every open tab**, from its next page load (the page script is
  now replaceable in tabs that are already open, in every window).

## v2.26.0

Full code audit, file by file, plus the findings of an external review. The version continues from
v2.25.0: installed copies only update to a higher number, so restarting at 1.0.0 would have left
every v2.x install without updates.

### Toolbar
* **Library and Bookmark buttons sit beside Downloads** in the address bar row. Library is an icon
  only (it opens the bookmarks and history popover under itself); Bookmark is filled when the page
  is already saved and hidden on the New Tab page.
* **Downloads is a compact icon** with a count badge that appears only while there are downloads.

### Security and privacy
* **Site settings follow the site, not the tab.** JavaScript off, mobile site, ad and image
  blocking used to be fixed when a tab was created, so a tab that moved to another site kept the
  first site's settings (ads unblocked everywhere after visiting an allowed site; scripts running on
  a site set to "JavaScript off"). They are now applied at every navigation.
* **User scripts ran on every site a tab visited**, chosen by the tab's first site. Each script now
  runs only on pages whose host matches its `@match` / `@include` lines, top frame only.
* **The IPC token could leak** into evaluated script (Save page) and through `window.ipc` in frames.
  Neither path exists any more; in-page entry points the browser calls cannot be replaced by the page.
* **Downloads get Mark of the Web**, so SmartScreen and Office check them; names lose
  right-to-left override characters that disguise `.exe` files; more Windows device names are refused.
* **Windows Hello no longer fails open** on errors; only a missing or unconfigured Hello proceeds.
* **Copied passwords stay out of clipboard history and cloud clipboard.**
* **Page-supplied addresses cannot reach your network**: redirects and DNS from public to local
  addresses are refused for page-started probes; IPv6 and embedded IPv4 forms are covered. A public
  HLS playlist cannot point at local addresses, and FFmpeg is limited to network protocols.
* **Links handed over by other programs** are accepted only as web, `file:///` or local page links.
* **Sign-in pop-up exception** is judged by host and path; a query string mentioning "oauth" no longer
  lets an ordinary pop-up through.
* **Permissions, downloads queue, settings and the password vault** are written atomically, and a
  damaged file is kept aside instead of being replaced by defaults.
* CI: secrets are given only to the steps that need them, actions are pinned to commits, and the
  release is signed by a Rust tool that refuses a key not matching the one built into the browser.
* Updates: manifest size limit, streamed and size-capped EXE download, no reinstall when another
  profile already installed the same version, staged file cleaned up on failure.

### Reliability
* **Two downloads with the same name could overwrite each other** (engine and WebView2 downloads).
  Final names are reserved before the move; the second becomes `name (1).ext`.
* **A file name with a non-ASCII character next to `%`** crashed the download thread.
* **Clear history could be undone** by a background save finishing later. Saves are now ordered.
* **Tabs in other windows never slept or archived**; all windows are checked now.
* **Ctrl+Tab to a sleeping tab** showed a frozen page; it wakes it, as clicking the tab does.
* **Restart to update could fail to reopen** (the new copy saw the old one still running and quit).
* **FFmpeg and yt-dlp could keep running after Shunno closed**; they now end with it.
* **A second launch could start the same profile twice** during start-up; it now waits or hands over.
* Session cookies given to yt-dlp are deleted whatever the outcome.
* The download queue file is never silently emptied when it cannot be read.
* Changing a site setting keeps the tab in its group and Space.
* Grab results, page saves and stream reports are accepted only when you asked for them.
* "Download link with Shunno" uses the right-clicked page's cookies and referrer, also in split view
  and Little Shunno. Taken-over browser downloads keep their file name.
* Two screenshots in the same second no longer overwrite each other; saved pages never overwrite a file.
* A downloaded filter list is refused if it fails either check (header or size; the test needed both to fail), checksummed filter cache, Chrome history imported from
  the write-ahead log, newest visit time kept on import, AMP links keep their query, per-window
  full-screen placement, per-window window procedure, icon handles reused instead of leaked.
* Little Shunno closes its web views before its window.

### Fixes from the earlier pass of this audit
* **Closing tabs from inside a page could wipe the saved session.** Ctrl+W, Ctrl+T, Ctrl+Tab, Ctrl+J and Ctrl+K sent by the page script used an old code path that ignored Spaces, split view, Recently Closed and other windows, and closing the last tab of one window quit Shunno and saved an empty session for every window. They now use the same path as the native shortcuts.
* **Zoom keys zoomed the wrong pane** in split view (always the left one). They now zoom the page you pressed them in.
* **Pinning a background tab jumped to it** and could leave split view pointing at the wrong tab. The active and split tabs now stay put.
* **Restored tabs forgot their zoom** (the page was zoomed but the zoom steps started from 100%). Restored, reopened and pop-up tabs now start from the site's saved zoom.
* **Opening a local .html or .pdf from Explorer did nothing**, and typing a `file:///` address turned it into a web search. Both now open the file. Pages still cannot open local files.
* **Deleting a Space left other windows showing it**, with their tabs in a Space that no longer existed. Those tabs and windows now move to the remaining Space.
* **Tab groups of restored second and later windows were lost** at startup, because groups were pruned before those windows were rebuilt.
* **A restored window could open on an empty tab bar** when its tabs were in a different Space; it now shows its own Space. Moving a tab out of a window keeps that window on a tab of its Space.
* **Window events for a window that had just closed** could act on another window; they are now ignored.
* Show in folder now passes paths with spaces and commas to Explorer the same way everywhere.
* Extension names with quotes showed backslashes in tooltips.

## v2.25.0

### Extensions
* **Chrome and Edge extensions** run in Shunno. Open the Extensions panel (🧩 in the Menu, the toolbar or the command palette) and choose **Add File…** for a `.crx` or `.zip`, or **Add Folder…** for an unpacked extension. Shunno keeps its own copy, so the original can be deleted.
* Extensions with a popup get a **toolbar button** (up to four, Safari-style); click it to open the popup over the page. The puzzle button opens the panel.
* Each extension has an **on/off switch**, **Open**, **Settings** (its options page) and **Remove** (with confirmation; its copy is deleted).
* Limits: the Chrome Web Store cannot install into Shunno directly; extensions run in normal tabs, not private ones; some that need Chrome-only APIs may not work. Needs a current Microsoft Edge WebView2 Runtime; Shunno says so if it is too old.
* Technical: WebView2 needs `AreBrowserExtensionsEnabled`, which wry 0.40 cannot set, so Shunno vendors `webview2-com` 0.30.0 with that option added (see THIRD_PARTY_NOTICES.md).

## v2.24.0

### Multiple windows
* **Ctrl+N** opens a new window (also in the Menu and the command palette). Each window has its own tabs, active tab, split view, Space and Peek; settings, bookmarks, history, downloads and the profile are shared.
* **Tear a tab off:** drag a tab out of the tab bar and drop it on the page area to give it its own window where you let go. Or right-click a tab: **Move Tab to New Window**, or **Move to Window** for another open window. The page moves live: no reload, nothing lost.
* Closing a window keeps the others open; its tabs go to Recently Closed (Ctrl+Shift+T). Closing the last tab of a window closes that window. The last window quits as before.
* **All windows are restored** with the session, each with its own tabs.
* Links from other apps, Ctrl+Alt+N and new tabs go to the window you used last; light/dark changes apply to every window.

## v2.23.0

### Tab Groups
* **Right-click a tab** for a compact menu: Pin, *Add Tab to New Group*, *Move to Group*, *Remove from Group*, Mute and Close.
* A group shows as a **coloured capsule** before its tabs, and its tabs take a light tint of the group colour. A new group opens its name field straight away; an unnamed group shows as a dot.
* **Click the capsule to collapse** the group (it shows how many tabs it holds); click again to expand. Collapsing the group you are in moves you to the nearest visible tab.
* **Right-click the capsule** to rename, recolour, collapse, ungroup or close the whole group.
* Drag a tab between two tabs of a group to add it; drag it away to take it out. Grouped tabs always stay together. Pinned and private tabs are not grouped; moving a tab to another Space takes it out of its group.
* Groups and collapsed state are restored with your session, per profile.

### Fixes
* *Restart to update* now reopens the same profile.

## v2.22.1

### Profiles
* **Links from other apps follow your profile.** New setting in the Profiles panel, *Open links from other apps in*: **Last used window** (default) or a chosen profile. A link starts that profile if it is not open.
* **Ctrl+Alt+N works from every profile.** It opens Little Shunno in the profile you used last, whichever window owns the shortcut, and another open profile takes the shortcut over when that window closes.

## v2.22.0

### Profiles (Safari-style)
* **Separate profiles** for work, school or personal browsing. Each profile opens in **its own window** with its own cookies and sign-ins, history, bookmarks, saved passwords, site permissions, settings, Spaces, session and download queue.
* A round, coloured **profile badge** appears in the toolbar once you have more than one profile; the window title shows the profile name. Also in the Menu (👤 Profiles) and the command palette.
* Create, rename, recolour and **Open/Show** profiles from the Profiles panel. A profile can be deleted only when it is closed (and never the default one); deleting erases its data folder after a confirmation.
* Your existing data becomes the default profile, **Personal**, with no migration. Helper tools (ffmpeg, yt-dlp) and block lists are shared, so they download once.
* Opening links from other apps still goes to the default profile.

## v2.21.1

### Site Permissions
* **Peek** asks in the main toolbar (its request is shown ahead of the tab behind it). **Little Shunno** asks with the same pill in its own bar, and a request still waiting when you choose *Open in Shunno* moves to the main toolbar with the page.
* A pending request is refused automatically when its tab, Peek or Little window closes, or when the tab navigates to another site.
* The Site Permissions panel note now says where each window asks.

## v2.21.0

### Site Permissions (Safari-style)
* When a site asks for the **camera, microphone, location, notifications**, clipboard, sensors, MIDI, file access, local fonts, multiple downloads or window management, a small **Allow / Block** prompt appears in the toolbar instead of the WebView2 dialog. The page keeps working while it waits.
* Your answer is **remembered per site** (stored in `permissions.json`, not in WebView2's profile). Saved Blocks apply everywhere.
* **Private tabs** always ask and never remember; a saved Allow does not carry into a private tab, a saved Block does.
* New **Site Permissions** panel (Menu, or the command palette): every site's decisions, an Allow/Block switch per permission, forget one, or **Reset** a whole site.
* A pending request is refused automatically when its tab closes or navigates to another site. Peek and Little windows have no toolbar, so undecided requests from them are blocked.

## v2.20.0

### Reader (Safari Reader-style)
* A **Reader button** appears in the address bar only when the page is an article (Mozilla's article check, re-run when single-page sites change article). Click it or press **F9**; **Esc** or F9 closes.
* Articles are extracted with **Mozilla Readability** (the engine behind Firefox Reader View): title, site, byline, reading time, headings, images (including lazy-loaded ones), links, lists, quotes, tables and code. Bangla text uses Nirmala UI / Noto.
* **Aa panel:** text size, Serif or Sans-serif, Narrow / Normal / Wide, and Auto / White / Sepia / Gray / Dark themes. Your choice is remembered.
* The page itself is never changed: Reader is an overlay, and the article is rebuilt from an allow-list of safe elements, so page scripts, event handlers, `javascript:` links, iframes and forms cannot run inside it.
* Readability (33 KB minified) is loaded only when you open Reader, not on every page.

## v2.19.1

* **Open in Shunno keeps the live page.** Little Shunno now moves the page itself into the main window instead of reloading its link, so scroll position, half-filled forms, playing media and sign-ins carry over.
* **Space colour across the tab bar.** With more than one Space, the whole tab bar takes a light tint of the current Space's colour (Arc-style), in light and dark mode.
* The native maximize button follows the tinted tab bar colour.

## v2.19.0

### Spaces (from Arc)
* Group tabs into **Spaces** (Work, Study, Personal...), each with a name, icon and colour. The Space button at the left of the tab strip switches Spaces; the tab strip shows only the current Space's tabs, and the current tab is underlined in the Space colour.
* Each Space remembers its last tab. New tabs open in the current Space; Ctrl+Tab and Ctrl+W stay within it; Ctrl+Shift+T reopens a tab into the Space it came from. Picking a tab from another Space in the command palette switches to that Space.
* Create, rename, recolour, delete (its tabs close and stay reopenable), and move the current tab to another Space from the Spaces popover or the palette. Up to 12 Spaces. Spaces share cookies and logins.

### Little Shunno (Arc's Little Arc)
* A small, quick window for a single page: **Ctrl+Alt+N from anywhere in Windows**, the Little button in the Menu, or links opened from other apps. Its own address bar searches or navigates; **Open in Shunno** moves the page into the main window as a tab.
* Shunno now runs as a single instance: opening a link from another app hands it to the running browser instead of starting a second copy. Setting: **Links in Little Window** (on); off opens them as tabs.
* **Set as Default** (Menu) registers Shunno as a Windows browser for this user and opens Windows Default apps, where you confirm the choice.

### Fixes
* Ctrl+W used its own close path that ignored split view; it now uses the same one as the tab's close button.
* The download takeover check retries once after a dropped connection.

## v2.18.0

### Downloads (IDM-style takeover)
* **Downloads started by pages now use Shunno's multi-connection engine** (up to your connection setting, default 16) with pause/resume across restarts, instead of WebView2's single connection.
* Safe by design: WebView2 starts the download as before; Shunno checks in the background that it can fetch the same file itself (your cookies for that site, the page as referrer, the browser's user agent, a resumable 206 response, same size, not an HTML page). Only then does it cancel the WebView2 copy and continue. Otherwise the browser download simply carries on.
* Not taken over: private tabs, files under 2 MB, `blob:`/`data:` downloads, POST form downloads and one-time links (these fail the check automatically).
* Menu switch: **Accelerate Downloads** (on by default).

## v2.17.4

### Window
* **Snap Layouts now appear exactly as in other apps (no zone numbers).** v2.17.2 opened them with Win+Z, which is the keyboard version and labels every zone with a number. On Windows 11 the maximize button is now a real window caption button: the window reports it to Windows (HTMAXBUTTON) and draws it, so hovering it shows the mouse version of Snap Layouts, the same as Notepad or Chrome. Click and double-click maximize/restore; hover and pressed states match the other buttons in both themes.
* Minimize, maximize/restore and close use Windows' own caption glyphs (Segoe Fluent Icons; Segoe MDL2 Assets on Windows 10).
* Windows 10 (no Snap Layouts) keeps Shunno's flyout.

## v2.17.3

### Keyboard
* **Ctrl+T works every time.** Shortcuts were handled only by the toolbar, so after the first new tab (when focus moved into a page) they stopped. Browser shortcuts are now caught natively in every page too: Ctrl+T, Ctrl+Shift+T, Ctrl+W, Ctrl+Tab / Ctrl+Shift+Tab, Ctrl+L, Ctrl+K, Ctrl+J, Ctrl+F. Holding a key does not repeat it.
* A new tab puts the cursor in the start page's search box.

### Build
* GitHub Actions moved to their Node 24 versions (checkout v5, upload-artifact v6, action-gh-release v3); removes the Node 20 deprecation warning.

## v2.17.2

### Window
* **Windows 11 Snap Layouts are now the real system flyout.** Hovering Maximize asks Windows to open its own Snap Layouts (the same flyout, zones, app thumbnails and keyboard numbers as every other app) instead of Shunno's imitation. It is only triggered when Shunno is the active window, so it never acts on another app; otherwise, and on Windows 10 (which has no Snap Layouts), Shunno's own flyout is used.

## v2.17.1

### Appearance
* **Follows Windows**: Menu, Appearance: System / Light / Dark (default System). With System, switching Windows between light and dark mode updates Shunno immediately.
* **True colours in dark mode.** The old page dark mode inverted every page with a CSS filter, which distorted colours. Pages are now told the preferred colour scheme natively, so sites with their own dark theme (YouTube, GitHub, Wikipedia, Google...) use it with their real colours; other sites stay as designed.
* **Darken All Sites** (optional, after restart): Chromium's built-in auto dark mode for sites without a dark theme. It uses perceptual colour inversion and leaves photos alone.

### Smoothness
* New tabs no longer flash: the start page is drawn before the toolbar grows, new web views stay hidden until placed, and they are painted in the theme colour before the page draws (no white flash in dark mode).
* Showing or hiding the start page, Menu, Downloads and Peek now reorders native steps so the bare window is never visible in between.
* Download filters (All, Downloading, Downloaded, Paused, Failed, file types) respond instantly; they no longer wait for a round trip to the browser core.
* Colour transitions shortened from 0.36 s to 0.18 s.

### Icon
* Larger taskbar icon: the tile now fills the icon area like other browsers' icons, with a bolder ring.

## v2.17.0

### Password manager
* **Saves** after you sign in: a small prompt in the toolbar, "Save password for github.com?", with Save, Never (this site) and Not now. It never blocks the page. Changed passwords offer **Update**. Private tabs never save.
* **Fills** from a menu under the login field listing your accounts for that site; the password goes into the page only when you pick one. Works with React and other script-driven forms.
* **Passwords panel** (Menu, Passwords): search, show, copy username, copy password, edit, delete. Show and copy ask for Windows Hello.
* **Import** CSV exports from Chrome, Edge, Brave, Opera, Vivaldi, Firefox and Bitwarden; the panel then offers to delete the plaintext CSV.
* Encrypted with your Windows account (DPAPI); exact-site matching only. Details in docs/SECURITY.md.
* WebView2's own password saver is turned off (one prompt, one store). Passwords it saved before cannot be exported; sign in once to save them to Shunno, or import a CSV.

## v2.16.1

### Context menu
* Select text, right-click: **Search <your default engine> for “…”** at the top of the menu. Opens in a new tab; from a private tab, a private tab. Always searches, even when the selection looks like a web address. Line breaks are collapsed; long selections are cut to 300 characters.

### Fixes
* The pop-up blocker matched ad-network names anywhere in a URL (so a search for one of them was blocked); it now matches the host only.

## v2.16.0

### Peek (from Arc)
* **Shift+click** any link to preview it in a floating panel over the current page, without leaving it.
* **Open in New Tab** keeps the live preview as a tab (scroll position, logins and form input are preserved). **Esc**, clicking outside, or the close button dismisses it.
* Shift+click inside a Peek navigates the Peek. Switching tabs, navigating, or opening Menu/Downloads closes it.
* The preview uses the same protections as tabs (ad blocking, HTTPS-only, fingerprint shield); a Peek opened from a private tab is private, and so are its pop-ups.
* Toggle: Menu, **Shift-Click Peek** (on by default).

## v2.15.1

### Downloads
* Finished downloads stay in the list. "Auto-Clean Done" is now **Tidy Finished on Start**: completed items are removed at the next launch, not the moment they finish (which emptied the list and hid the filters).
* The All / Downloading / Downloaded / Paused / Failed bar is always shown.

### Bookmarks bar
* Shown only on the New Tab page (Safari's Favorites behaviour). Web pages get the full height.
* The page now sits flush under the toolbar at its real height (reported by the toolbar), fixing a 1 to 2 px overlap, larger when maximized.

### Icon
* New app icon: blue rounded tile, white open ring for *shunno* (zero), amber dot. Sizes 16 to 256 px, small sizes as BMP, large as PNG. Source: `assets/brand/make_icon.py`.
* Taskbar and title-bar icons are chosen for the display DPI (32 px at 100%, 40 px at 125%, 48 px at 150%); previously a 48 px icon was downscaled, which blurred it.
* Toolbar logo updated to match.

## v2.15.0

### Tabs (from Arc)
* **Close unused tabs after** Never / 12 hours / 1 day / 7 days (Menu). Unpinned tabs not viewed for that long close themselves and stay reopenable (Ctrl+Shift+T) and in History. Pinned, playing, visible and private tabs are kept; the last tab is never closed. Default: Never.
* Closing a tab to the left of the current one no longer switches you to a different tab; split view follows correctly.

### UI
* Menu settings in two compact columns with smaller switches.
* Menu, Downloads and Library popovers share one width (400 px).

## v2.14.2

### Downloads
* Audio-only downloads from YouTube and other yt-dlp sites: the floating bar lists **Audio, original quality** (best stream, original codec, no re-encode) and **Audio as FLAC** (lossless re-encode of that stream). Requires FFmpeg, installed automatically.
* Audio categories split: **Audio** (MP3, M4A, AAC, Opus, Ogg) and **Lossless Audio** (FLAC, ALAC, WAV, AIFF, APE). Previously all audio was labelled lossless.
* Video and audio of the same page no longer count as duplicates of each other.

### UI
* Switches are blue when on.

## v2.14.1

### Fixes
* Dark lines along the window's left, right and bottom edges: the resize grip strips are now painted in the theme colour, and the toolbar no longer draws its own rounded corners (Windows 11 rounds the window).

### Bookmarks
* Bookmarks open in a new tab (bar, Library and command palette). An empty New Tab page is reused instead of left behind.

### Downloads (Safari-style)
* Status filter as a segmented control with counts: All, Downloading, Downloaded, Paused, Failed.
* Compact rows: file-type badge, thin progress bar, size, speed and time left; round icon buttons for Pause, Resume/Retry, New link, Show in folder, Remove.
* Header reduced to Clear plus three icons (find on page, folder, settings).

### UI
* Popovers resized: Menu 360 px, Downloads 400 px, Library 420 px. No close buttons inside popovers; click outside or press Esc.
* Settings are single-column rows with iOS-style switches instead of ON/OFF buttons.
* Grouped-inset card style inside popovers; font stack prefers Segoe UI Variable Text.

## v2.14.0

### Import
* Bookmarks and history import from Chrome, Edge, Brave, Vivaldi, Opera and Opera GX, per profile (Bookmarks → Import…).
* History is read with a built-in read-only SQLite reader (no SQLite library linked; binary size unchanged in practice). Inputs are bounds-checked; corrupt files fail cleanly.
* Imported folders are flattened to `<Browser>/<top folder>` so the folder bar stays short. Duplicate URLs are skipped; re-importing is idempotent.
* Import runs on a worker thread; the UI stays responsive on large profiles.
* Passwords are not read from browser profiles (Chromium 127+ app-bound encryption); CSV import comes with the password manager.

### Performance
* Bookmark library renders at most 300 rows; pick a folder to narrow.

## v2.13.1

### UI
* Menu and Downloads open as popovers anchored under their buttons, with a pointer; no detached gap.
* Motion follows one deceleration curve without bounce; popovers fade out on close instead of vanishing.
* Light and dark switch as a single cross-fade (View Transitions), in the toolbar and in pages.
* Maximized windows keep a top margin, use square corners, and show a Restore Down icon.
* Snap Layouts flyout waits 600 ms on hover, matching Windows.
* Respects the system Reduce Motion setting.

## v2.13.0 (2026-11-20)
- **Auto-update with signed manifests:** CI publishes `latest.json` (version, URL, SHA-256, Ed25519 signature) beside the EXE. The browser checks 20 s after start and daily, verifies the signature against the compiled-in public key and the EXE hash, swaps the EXE (old one kept until next start) and offers **Restart to update**. Tampered manifests, files or links are rejected; downloads are only accepted from this repository's releases.
- **Notify-only until configured:** with no signing key set, it only shows "Update available" linking to the release page. Setup in `docs/RELEASING.md` (free, one time).
- **Code signing in CI:** optional Authenticode step (runs when certificate secrets exist), ordered before the manifest so the signed hash matches.
- Controls: update button (Check / Update available / Restart to update) and Auto Update toggle.

## v2.12.0 (2026-11-20)
- **Fingerprint Shield (per site, on by default):** canvas exports and pixel reads, WebGL readPixels, audio samples and `hardwareConcurrency` get small changes that are stable per site within a session and different across sites and launches (Brave-style farbling). WebGL GPU vendor/renderer strings are generalised when a page asks for them. Trackers can no longer match one canvas/audio fingerprint across sites.
- Changes are invisible in practice: at most 48 pixels flip one colour bit; audio varies by under one part in ten million.
- Wrappers are Proxies over native functions, so `Function.prototype.toString` still reports native code.
- Known limits: Web Workers and some sandboxed blank frames are not covered (Brave does this in the engine).
- New test fails the build if any content-script placeholder is left unreplaced (a missing one silently disables every in-page feature).

## v2.11.0 (2026-11-20)
- **Real ad and tracker blocking:** Brave's `adblock` engine with EasyList + EasyPrivacy (135,151 rules on 2026-11-20) replaces the 16 hard-coded URL patterns. Every request is checked, including those from iframes and workers (`ICoreWebView2_22` source kinds), about 3 µs per request.
- **Element hiding:** page-specific and generic cosmetic rules hide empty ad containers. Applied with constructable stylesheets (works under strict CSP), one rule at a time so a bad list selector cannot break the rest; new elements are picked up as the page changes.
- **Lean by design:** lists are downloaded at runtime (EXE carries none), compiled once, cached (5.8 MB file) and loaded in ~6 ms at startup; refreshed weekly in the background; ~13 MB RAM shared by all tabs. Until the first download the built-in list is used.
- Controls: Update Block Lists button; list status in the site title tooltip.
- The main page document is never blocked (no blank tabs); only its subresources and frames.

## v2.10.0 (2026-11-20)
- **HTTPS Only (on by default):** top-level `http://` navigations are upgraded to `https://`. If the secure version fails or redirects back to http, a warning page explains the risk and offers Go back or Continue (not secure).
- The Continue link carries a one-time random code, so a hostile page cannot link to `http://yourbank` and skip the upgrade. Exceptions last for the session.
- Never applied to LAN, loopback, intranet (single-label) hosts or non-standard ports, so routers, NAS boxes and dev servers keep working.
- Toggle: Controls, HTTPS Only.

## v2.9.9 (2026-11-20)
- **JavaScript switch is real:** uses WebView2 `IsScriptEnabled` (page scripts no longer run). It used to delete `<script>` tags after they had already executed.
- **Images switch is real:** image requests are blocked at the network layer, saving data. It used to hide images with CSS after downloading them.
- **Mobile Site replaces Desktop UA:** sends a real mobile HTTP User-Agent so servers return their mobile pages. Desktop UA only changed `navigator.userAgent` and was meaningless on a desktop browser.
- **Reject Cookie Banners:** renamed to say what it does (clicks common "Reject all" buttons).
- Ad filter handler now re-checks every request, so the image rule and the ad rule can share one WebView2 event safely.

## v2.9.8 (2026-11-20)
- **Floating download bar never appeared (root cause):** `content_guard.js` crashed at document start on every page (`appendChild` on a null `<head>`), which aborted the whole script: floating bar, drop-basket handlers, page metadata (history titles, tab UA/cookies), find counts, audio state and in-page shortcuts never ran. Early DOM writes now wait for a root element.
- **IDM-style bar:** appears over every visible video/audio player, including `blob:`/MSE streaming players, and pops up once when a video starts playing. "This video" hands the page to yt-dlp (with the tab's session cookies, except on YouTube). Styling uses constructable stylesheets so strict-CSP sites cannot hide it.
- **Downloads panel simplified:** one link box, Clear, Find on page, folder, settings. Connections, schedule, queue, speed limit, folder, tools, CSV and DASH merge moved behind settings. Rows use plain language.
- **Clear works:** it removed only failed or missing items before; it now removes all finished and failed entries (files stay on disk).
- **Private tabs are actually private:** they shared the normal profile (cookies, logins, storage, cache). They now run in a WebView2 InPrivate session; popups from private tabs stay private.
- **Password manager:** WebView2's built-in password saving and autofill enabled (DPAPI-encrypted in the profile, off in private tabs), with Save Passwords toggle and Clear Passwords.
- **Tracking prevention:** Edge tracking prevention set to Balanced, with a Strict toggle.
- **Closed source, public repo:** proprietary `LICENSE` (Copyright Sayed Naim; source visible for transparency, no reuse rights) and `THIRD_PARTY_NOTICES.md`. The repo stays public so GitHub Actions minutes remain free; releases stay in this repo.

## v2.9.7 (2026-11-20)
**Download engine (`src/downloader.rs`), rebuilt so the IDM features actually work:**
- **Pause/Resume fixed:** `.offset` resume files were deleted on every pause, so Resume restarted from zero. They are now removed only after a fully successful transfer. Single-connection downloads also resume (new `_s.offset` sidecar plus `Range: bytes=N-`).
- **No more silent corruption:** segment requests now require `206 Partial Content` with a matching `Content-Range` start. Previously a server answering a ranged request with `200` had its whole body written at each segment offset.
- **gzip disabled for the engine:** transparent decompression made Range offsets refer to compressed bytes.
- **Tab User-Agent is used:** the UA captured from the page was stored and then ignored (every request sent a hardcoded Firefox UA).
- **Resilience:** a failed segmented pass retries only the missing ranges before falling back to one connection; 429/5xx/timeouts retry with backoff; truncated transfers are detected.
- **Speed limit** now applies to single-connection, HLS and yt-dlp jobs too.
- **Correct folder after rename:** `Content-Disposition` (including RFC 5987 `filename*`) renames now also update the category used on finalize; name collisions become `name (1).ext`.
- **HLS:** uses FFmpeg (auto-installed) for encrypted, byte-ranged and fMP4 streams and writes a real MP4. Fallback path sends UA/Referer/Cookie, resolves relative and absolute URIs, picks the highest-bandwidth variant, includes `#EXT-X-MAP`, retries segments, and saves raw MPEG-TS as `.ts`.
- **DASH mux:** FFmpeg is installed on demand instead of saving a video-only "MP4"; progress is shown; parts are kept on mux failure so Resume re-muxes without re-downloading; Resume of a DASH task works.
- **YouTube via yt-dlp:** YouTube watch/shorts/live pages and `.mpd` manifests are routed to yt-dlp (auto-installed), merging best video+audio to MP4 with live progress, pause (kills the process tree) and resume. Direct googlevideo URLs are signature/PO-token bound and usually return 403.
- **Verified tool installs:** ffmpeg (gyan.dev `.sha256`) and yt-dlp (`SHA2-256SUMS`) are SHA-256 checked before use. Tools now live in `%LOCALAPPDATA%\ShunnoBrowser\bin` (old location still detected) and never flash a console window.
- Hashing and file moves run off the async workers; queue file is written atomically; CSV export is protected against formula injection.

**Browser integration (`src/main.rs`):**
- **UI never froze at the last download:** the ticker only refreshed while something was active, so the final COMPLETED state and the "when queue finishes" action were never delivered. It now refreshes on the busy to idle edge.
- **WebView2 native downloads** can really be paused, resumed and cancelled from the panel (`ICoreWebView2DownloadOperation`), and a user pause is no longer reported as "Download interrupted".
- The **Get** box now expands batch patterns like `track_[01-12].flac` (only the stream list did before).
- New **yt-dlp** button and status in the Downloads panel.

**Security:**
- **Critical:** content IPC accepted any message prefixed `INTERNAL|` without the token, so any website could drive page-level commands. The prefix is gone; native ad-block counts use a dedicated event. Token comparison is constant-time.
- The content script captures `chrome.webview.postMessage` at document start, so a page replacing it cannot read the IPC token.
- Pages can no longer make the engine probe or download loopback/LAN/link-local/metadata hosts (probe results were reported back to the page, bypassing CORS), unless the page is on that same host.
- `OFFLINE_HTML` is accepted only right after the user pressed Save Page for that tab.
- UI `encodeAttr()` escaped only `'`; page-controlled URLs containing `\` or `"` could break out of `onclick` handlers in the privileged UI. It now JS-escapes and HTML-escapes.
- `DL_SHOW` only reveals paths that belong to a known download.

**Repository:** dotfiles renamed to `.gitignore` / `.editorconfig` / `.gitattributes` (they were inert), `Cargo.lock` committed for reproducible builds, stale duplicate sources removed, CI runs `cargo test` and builds pull requests, `build.rs` skips the icon resource on non-Windows hosts so `cargo check --target x86_64-pc-windows-msvc` works from Linux.

## v2.9.6 (2026-11-20)
- **Clean Windows 11 Snap Layout Flyout (Zero `1`–`9` Numbers):** Replaced synthetic `Win + Z` with a native-styled 6-grid hover flyout under the Maximize button (`□`) backed by `MonitorFromWindow` + `GetMonitorInfoW` (`rcWork`) + `SetWindowPos`.
- **Classic Incognito Icon:** Updated the New Private Tab button and all Private Tab pills to the clean flat-top hat + round glasses Incognito SVG icon.
- **Fixed `F11` Fullscreen Exit (`src/main.rs`):** Implemented native Win32 `GetWindowPlacement` / `SetWindowPlacement` fullscreen toggling with programmatic WebView2 focus transfer (`MoveFocus`) so pressing `F11` reliably toggles fullscreen both ON and OFF from any webpage, toolbar, or Start Page.

## v2.9.5 (2026-11-20)
- Restored the **`⚡` Downloads** button back onto the right side of the Address Bar next to **`•••` Controls**.
- Kept **Playback Speed (`⏩ 1.0×`)** cleanly inside **Controls (`•••`)**.

## v2.9.4 (2026-11-20)
- Added **Windows 11 Snap Layouts** flyout on hovering the Maximize button (`□`) via native Win32 `SendInput` (`Win + Z`).
- Added native **Save Page as PDF (`📄 PDF`)** using WebView2 `ICoreWebView2_7::PrintToPdf` inside **Controls (`•••`)** and **`Ctrl + K`** Command Palette.
- Fixed **Light ↔ Dark** transition flicker using an opaque (`0.98`) ambient cross-dissolve curtain with double-`requestAnimationFrame` compositor synchronization.
- Fixed **`F11` Fullscreen Off** by removing duplicate `KEY:f11` dispatch, adding a `300ms` toggle debounce, and passing explicit `is_fullscreen` state into `ChromeSnapshot`.
- Replaced the private tab icon with a clean **Anonymous Mask SVG** and moved the `⚡` Downloads/Speed button into **Controls (`•••`)**.

## v2.9.3 (2026-11-20)
- **Responsive Unified Address Bar (`src/ui_chrome.rs`):** Rebuilt `.nav-bar` with a 3-column CSS Grid and proportional `clamp(320px, 48vw, 640px)` scaling so the centered Address Capsule adjusts smoothly on window resize without collapsing `#url-input` (`min-width: 140px`).
- **Resolved Intermittent Web Page Freezes (`src/main.rs`):** Eliminated synchronous `ffmpeg -version` subprocess spawns and `list_user_scripts` disk scans from `push_chrome_state` (moved to async startup/on-demand cache), offloaded `save_history` writes to Tokio, skipped `WM_NCHITTEST` border interception when maximized (`IsZoomed`), and explicitly raised the active tab HWND above `chrome_wv` whenever overlays close (`bring_active_tab_above_chrome`).
- **Cleaner Address Bar (`src/ui_chrome.rs`):** Removed the `🎯` Detected Media button from the address bar.
- **Full-Bounds Polished Taskbar Icon (`assets/app.ico`):** Regenerated across standard Windows resolutions (`16×16`, `24×24`, `32×32`, `48×48`, and `256×256`) with zero outer padding (`radius = 0.50`), 8×8 SDF anti-aliasing, and stronger optical weight at small sizes.

## v2.9.2 (2026-11-20)
- Added native right-click **"Download link with Shunno"** context menu item on all HTTP/HTTPS webpage links (`ICoreWebView2_11::add_ContextMenuRequested`), routing directly into `NativeDownloadEngine` with full `HttpOnly` cookie sync and live `⚡ Downloads` panel tracking.
- Added **"Download media with Shunno"** context menu item when right-clicking images, videos, or audio sources (`HasSourceUri` / `SourceUri`).

## v2.9.1 (2026-11-20)
- Fixed the 3 `dl_proxy` scope errors in `attach_native_webview2_hooks` (`src/main.rs:880, 889, 917`) and removed the 1 unused `dl_proxy` variable warning in `create_tab_webview` (`src/main.rs:1039`).
- Wired `current_user_agent()` in `NativeDownloadEngine::spawn_worker` (`src/downloader.rs`) for zero compiler warnings.

## v2.9.0 (2026-11-20)
- **Guaranteed Working Hybrid Download Engine (`src/main.rs`, `src/downloader.rs`):** Bridged WebView2's native `ICoreWebView2_4::add_DownloadStarting` (`ICoreWebView2DownloadOperation`) directly into Shunno's `⚡ Downloads` panel (with live bytes, speed, category routing, and SHA-256 verification) so clicks on Google Drive, HubDrive, HubCloud, Cloudflare, POST forms, and `blob:` links download with 100% reliability; also synced live `navigator.userAgent` into the 32-thread parallel accelerator.
- **Floating 10%-Transparent Menu & Downloads (`src/ui_chrome.rs`, `src/main.rs`):** Removed page splitting so Menu (`•••`) and Downloads (`⚡`) float cleanly over the full-width webpage at 10% transparency (`90%` opaque frosted surface) using explicit Win32 sibling HWND z-ordering (`bring_chrome_above_tabs`).
- **Polished HiDPI Taskbar & App Icon (`assets/app.ico`, `src/ui_chrome.rs`):** Redesigned the icon with 6×6 SDF anti-aliasing, diagonal sapphire-to-cyan lighting, bold white geometric `0` ring, luminous coral-amber kinetic arc, and a true `256×256` PNG frame inside `assets/app.ico`.

## v2.8.0 (2026-11-20)
- Made Menu (`•••`) and Downloads (`⚡`) 100% solid opaque right-docked side panels (`440px`) in a non-overlapping layout so every button is 100% clickable with zero transparency.
- Shrunk Address Capsule (`max-width: 420px`, `height: 30px`, `border-radius: 15px`).
- Replaced `filter: invert()` interpolation with a smooth ambient cross-dissolve veil for flicker-free Light ↔ Dark transitions.
- Added native `ICoreWebView2::add_SourceChanged` + `history.pushState`/`replaceState` hooks so the Address Bar always displays the complete URL (including paths & query strings on YouTube and SPAs).
- Upgraded `assets/app.ico` to full-bleed `16–128px` with zero pale rim so the taskbar icon matches Chrome, Edge, and Firefox in visual size.
- Hardened `NativeDownloadEngine` with automatic 1-thread fallback on CDN `429`/`403`/`503` throttling, native `blob:`/`data:` passthrough, `openDrawer('downloads')` (never toggles closed), and URL scheme normalization.

## v2.7.1 (2026-11-20)
- Fixed `E0433` (`cannot find type PCWSTR`) in `dispatch_download_with_httponly_cookies` and `clear_httponly_cookies_for_url` (`src/main.rs`).
- Restored `SetCurrentProcessExplicitAppUserModelID` call inside `set_explicit_app_user_model_id()`, eliminating the `unused_unsafe` warning and ensuring proper Windows taskbar icon binding.
- Upgraded `.github/workflows/main.yml` to Node.js 24-native `actions/checkout@v6` and `actions/upload-artifact@v7`.

## v2.7.0 (2026-11-20)
- Fixed `src/downloader.rs:297` CSV export string escaping compile error.
- Fixed Windows taskbar & `.exe` icon: moved `SetCurrentProcessExplicitAppUserModelID` before window creation, restored `WindowBuilder::with_window_icon(load_embedded_window_icon())` with full-brightness `assets/app.ico`, applied `CreateIconFromResourceEx` directly to `GCLP_HICON`/`WM_SETICON`, and enforced `winres` compilation in `build.rs`.
- Built true native IDM-class HTTP Response Media Sniffer (`ICoreWebView2_2::add_WebResourceResponseReceived`): detects `video/*`, `audio/*`, `.m3u8`, `.mpd`, and `googlevideo.com/videoplayback` streams by `Content-Type` header regardless of URL extension, injects them straight into the floating `0↓ Download` pill, and reuses `200 OK` responses directly in `NativeDownloadEngine` so single-use tokenized download links never break.

## v2.6.0 (2026-11-20)
- Added **One-Click Page Screenshot (`📸 Capture`)** via WebView2 `CapturePreview`, saving crisp PNG captures directly to `<Downloads>\Screenshots\` and revealing them in File Explorer.
- Added **Custom Downloads Folder** setting (`custom_downloads_dir` in `GlobalSettings`) so users can route downloads, screenshots, and CSV exports to any drive or directory.

## v2.5.0 (2026-11-20)
- Added **Per-Site Zoom Memory**: saves each domain's zoom level in `SitePolicy` and restores it automatically across navigations and restarts.
- Added **Automatic 3× Segment Retry** with exponential backoff (`1s` / `2s` / `4s`) inside `NativeDownloadEngine` so transient network drops resume seamlessly from the saved byte offset.
- Added **CSV Download History Export (`📄 CSV`)** with SHA-256 checksums (`Downloads\ShunnoBrowser\download_history.csv`) and **Duplicate Current Tab** in the Command Palette.

## v2.4.0 (2026-11-20)
- Moved WebView2 user profile cleanly into `%LOCALAPPDATA%\ShunnoBrowser\WebView2` via `WebContext::new` + `WEBVIEW2_USER_DATA_FOLDER`, eliminating the `ShunnoBrowser.exe.WebView2` folder beside the executable.
- Added **Tab Sleeping** (`ICoreWebView2_3::TrySuspend` / `Resume`) with automatic 15-minute idle hibernation and one-click `💤 Sleep Tabs` RAM saver.
- Added **50/50 Split-View** (`◫ Split`) to display two open tabs side-by-side.
- Added **`Ctrl + K` Command Palette** for instant keyboard search across tabs, bookmarks, history, and quick actions.

## v2.3.0 (2026-11-20)
- Added automatic WebView2 `HttpOnly` cookie synchronization via `ICoreWebView2CookieManager::GetCookies` (`GetCookiesCompletedHandler`) so authenticated Google Drive and login-gated downloads pass full session cookies into `NativeDownloadEngine`.
- Enhanced `🧹 Clear Site Data` to delete `HttpOnly` session cookies via `ICoreWebView2CookieManager::DeleteCookie` alongside `localStorage`, `sessionStorage`, Cache Storage, and IndexedDB.

## v2.2.1 (2026-11-20)
- Eliminated the patchy grey shade bleeding through the top toolbar by making `.chrome-shell` (`--surface`) 100% opaque while keeping overlay space transparent.
- Fixed `F11` fullscreen toggle on/off via native WebView2 `ICoreWebView2Controller::add_AcceleratorKeyPressed` (`VK_F11`) on both the chrome toolbar and all tab WebViews plus explicit `is_fullscreen` state tracking.
- Reduced compiled `.exe` binary size by ~40–55%: removed the `regex` crate, switched `reqwest` to Windows-native `native-tls` (Schannel), trimmed unused `tokio` features, and enabled `opt-level = "z"`, `lto = true`, `panic = "abort"`, `strip = "symbols"`.

## v2.2.0 (2026-11-20)
- Eliminated Dark Mode toggle flicker: replaced full WebView recreation with smooth `0.36s` live CSS transitions across the UI shell and all open tabs.
- Enlarged taskbar `.ico` (full-bleed `0.495` radius), top-left tab bar logo (`28×28px`), and tab pill icons (`18×18px`).
- Refined the centered Address Capsule (`max-width: 500px`, `height: 32px`, `border-radius: 16px`).
- Added native Windows 11 rounded window corners (`DwmSetWindowAttribute` + `DWMWCP_ROUND`).
- Fixed download engine & site button reliability: removed duplicate `DownloadStarting` COM hook, upgraded `reqwest` to standard Edge/Chrome User-Agent + `Accept: */*` + 20-hop redirects + safe non-range fallback, and allowed `about:blank` / OAuth popups so download/login buttons on sites like `hubdrive.blog` work properly.

## v2.1.3 (2026-11-20)
- Fixed `E0061` argument mismatch on `push_chrome_state(...)` inside `TabTitleChanged` (`src/main.rs`).
- Added `move` to `push_chrome_state` closure so `last_chrome_json` moves cleanly into `event_loop.run` (`E0373`).

## v2.1.2 (2026-11-20)
- Fixed `assets/app.ico` 4x4 supersampling RGB double-division bug so the Windows taskbar, Alt+Tab, and `.exe` icon render at full sapphire/white/coral brightness instead of a dark circle.
- Fixed `windows = "0.56.0"` Win32 type signatures (`HINSTANCE(hinst.0)` in `LoadImageW`, `HWND(isize)`, `HWND(0)`, `parent.0 != 0`) in `src/main.rs`.
- Added JSON snapshot deduplication in `push_chrome_state` to skip redundant UI IPC evaluations.

## v2.1.1 (2026-11-20)
- Fixed `HWND` / `HICON` raw pointer conversions (`*mut c_void` vs `isize`) in `windows = "0.56.0"` inside `src/main.rs`.

## v2.1.0 (2026-11-19)
- Fixed `SetWindowSubclass` / `DefSubclassProc` error by using standard `SetWindowLongPtrW(GWLP_WNDPROC)` + `CallWindowProcW`, and removed unused `Icon` import (0 errors, 0 warnings).
- Added **Live Download Speed Sparkline Graph** (`⚡` current & peak throughput SVG area chart) inside **Downloads**.
- Added one-click **Per-Site Cookie & Storage Cleaner (`🧹 Clear Site Data`)** inside **Controls (`•••`)**.

## v2.1.0 (2026-11-19)
- Completed all 20 roadmap items natively in pure Rust: zero localhost open ports, 3px borderless window edge resize grip, F11 fullscreen hiding of both tab & nav bars, single-click URL select-all, full URL display, elevated search engine selector popup, larger 34x34px vector navigation icons, duplicate Skip/Rename/Overwrite dialog, sequential download queue scheduler (`Max 1-4` + delayed start + post-queue actions), `Ctrl+Shift+T` closed-tab restore, pinned icon-only tabs, live `1 / N` Find-in-Page match counter, draggable persistent floating drop basket, and one-click `⬇ Install FFmpeg` auto-extractor.

## v2.1.0 (2026-11-19)
- Fixed `E0063` missing fields (`active_reader` in `ChromeSnapshot`, `reader_active` in `BrowserTab`).
- Removed all external IDM / standalone downloader branding and merged 100% of multi-threaded download manager features natively into Shunno Browser's built-in **Downloads (`⚡`)** manager.
- Added **Drag-to-Reorder Tabs** in the tab strip (`REORDER_TAB`) and **Bookmark Folder Grouping** across the Bookmarks Bar and Library.

## v2.1.0 (2026-11-19)
- Fixed `proxy` clone (`ad_proxy`) in `WebResourceRequestedEventHandler` (`E0382`).
- Fixed Taskbar Icon via `LoadImageW` from embedded EXE icon resource #1 + `SetClassLongPtrW` (`GCLP_HICON`/`GCLP_HICONSM`) + `WM_SETICON`.
- Added native Win32 8-directional mouse window resizing (`WM_NCHITTEST` + `WS_THICKFRAME`) on borderless window.
- Added `ZoomFactorChangedEventHandler` so `Ctrl + Mouse Scroll` zooms smoothly and updates the zoom indicator.
- Eliminated Menu/Download open flicker by keeping the live webpage visible beneath a transparent `chrome_wv` (`SetDefaultBackgroundColor` alpha=0) with a 10% subtle blur.
- Added On/Off toggle for Reader Mode (`📖 Reader`), Rename (`✎`) & Remove (`✕`) on Bookmarks, and coordinate-based IDM media detection + optional `native engine` forwarding.

## v1.7.2 (2026-11-19)
- Fixed `#[cfg(windows)]` / `#[cfg(not(windows))]` attribute pairing on `apply_tab_zoom` and `set_webview_muted` in `src/main.rs` (`E0428`).

## v1.7.1 (2026-11-19)
- Fixed `proxy` clone (`ad_proxy`) in `WebResourceRequestedEventHandler` (`src/main.rs:242`).
- Added native `ICoreWebView2Controller::SetZoomFactor` + capture-phase `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+Wheel` zoom handling.
- Added the Shunno compass-ring emblem inside `New Tab` pills.

## v1.7.1 (2026-11-19)
- Cast `ICoreWebView2` to `ICoreWebView2_11` (`add_ContextMenuRequested`) and `ICoreWebView2Environment` to `ICoreWebView2Environment9` (`CreateContextMenuItem`) in `src/main.rs`.

## v1.6.1 (2026-11-19)
- Fixed Win32 COM stream & memory feature flags (`Win32_System_Com_StructuredStorage`, `Win32_System_Memory`) and `HGLOBAL::default()` in `capture_tab_preview_to_chrome`.
- Replaced Edge WebView2's right-click **"Open link in new window"** context menu item with **"Open link in new tab"**.

## v1.6.0 (2026-11-18)
- Fixed `ICoreWebView2` -> `ICoreWebView2_8` COM interface cast inside `IsDocumentPlayingAudioChangedEventHandler` (`src/main.rs:184`).
- Added throttled `mousemove` fallback for the Trusted-Types safe floating media download pill so players with transparent overlay shields always trigger the pill.

# Changelog

## v1.6.0 (2026-11-18)
- **Clickable Docked Floating Controls & Downloads:** Fixed Win32 child WebView2 Z-order occlusion by docking the active webpage beside the open controls/downloads popover so every button works reliably while keeping the live webpage visible.
- **Tab Audio Mute Indicators (`🔊` / `🔇`):** Added live audio activity detection and one-click per-tab mute toggling in the tab strip.
- **Built-In Picture-in-Picture (`📺 PiP`):** Added native Web PiP button to the floating video hover pill, controls popover, and optional auto-PiP on window focus loss.
- **Download Auto-Cleanup & Duplicate Detection:** Detects existing completed or active downloads before duplicating tasks, adds a `Clear Completed` button, and supports auto-cleaning finished tasks.
- **Trusted-Types Safe YouTube Floating Pill & Ad Stripper:** Rebuilt the Shadow-DOM floating media pill without `.innerHTML` so YouTube's Trusted Types CSP never blocks it, and replaced polling intervals with debounced `MutationObserver` + `requestIdleCallback`.
- **Security & Architecture Hardening:** Extracted `src/sanitizer.rs`, `src/userscripts.rs`, and `assets/js/content_guard.js`; added per-launch cryptographic IPC tokens, SHA-256 user-script approval in `%LOCALAPPDATA%\ShunnoBrowser\scripts\`, Windows filename sanitization, `rustls-tls`, and automated tests.

## v1.0.0
- Initial native Rust + Edge WebView2 release with 32-thread range downloader, per-site policies, dark mode, and custom search engines.
