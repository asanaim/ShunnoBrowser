/// The toolbar page with its font. The page is one string for WebView2, so the font is inside it.
pub fn chrome_html() -> &'static str {
    static PAGE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PAGE.get_or_init(|| {
        let font = crate::extensions::base64(include_bytes!("../assets/fonts/inter-latin.woff2"));
        unpack().replacen("__INTER_WOFF2__", &font, 1)
    })
}

/// CHROME_HTML as build.rs packed it, to about a quarter of its size in the EXE.
fn unpack() -> String {
    use std::io::Read;
    const PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/chrome.html.z"));
    let mut page = String::new();
    // The bytes are part of this EXE, so they unpack.
    flate2::read::ZlibDecoder::new(PACKED).read_to_string(&mut page).expect("packed toolbar page");
    page
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_packed_page_is_the_page() {
        assert!(super::unpack() == super::CHROME_HTML);
    }
}

/// The toolbar page. The app does not refer to it (build.rs reads it from this file and packs it), so
/// the EXE holds the packed copy only.
#[allow(dead_code)]
pub const CHROME_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>Shunno</title>
<!-- Nothing is loaded into the toolbar or sent from it: its page is complete, and it talks to Shunno only. -->
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'">
<style>
  /* Inter: open source (SIL Open Font License). */
  @font-face { font-family: "Inter"; font-weight: 100 900; src: url(data:font/woff2;base64,__INTER_WOFF2__) format("woff2"); }
  :root {
    /* Shunno's own look: see docs/DESIGN.md. Colours are used through these names only.
       The accent is the blue of Shunno's logo; the greys and reds are Radix Colors (MIT). */
    --primary: #0062eb;         /* the one accent, fills */
    --focus: #0062eb;           /* keyboard focus and selected outlines */
    --link: #0062eb;            /* accent as text or glyph */
    --ink: #1c2024;             /* slate 12 */
    --ink-2: #60646c;           /* slate 11: helper text */
    --ink-3: #60646c;           /* placeholders */
    --canvas: #ffffff;
    --ground: #f0f0f3;          /* slate 3: behind cards, strips and sheets */
    --pearl: #f9f9fb;           /* slate 2 */
    --hairline: #d9d9e0;        /* slate 6 */
    --glass: rgba(240, 240, 243, 0.97);
    --blue-soft: rgba(0, 98, 235, 0.10);
    --red-fill: #ce2c31;        /* red 11: errors and deleting only */
    --red: #ce2c31;
    --private: #8e4ec6;         /* purple 9: private tabs */
    --input-bg: rgba(139, 141, 152, 0.18);
    --win-r: 16px; /* every surface: window, panels, menus, dialogs, cards and groups (window_shape.rs) */
    --r-sm: 8px;   /* compact controls and rows */
    --r-xs: 5px;
    --pill: 9999px;
    /* Motion: one curve family, no bounce (a quick start, a long settle). */
    --ease-fluid: cubic-bezier(0.32, 0.72, 0, 1);
    /* A damped spring (about 2 % overshoot): used for small
       moving parts (switch knob, segment thumb, presses). Large surfaces keep --ease-fluid. */
    --ease-spring: linear(0, 0.08, 0.251, 0.443, 0.618, 0.759, 0.864, 0.935, 0.98, 1.005, 1.016, 1.02, 1.019, 1.016, 1.012, 1.008, 1.005, 1.003, 1.001, 1.001, 1);
    interpolate-size: allow-keywords;
    /* One width for the address field and the New Tab search field. */
    --bar-w: clamp(320px, 60vw, 860px);
    --ease-in: cubic-bezier(0.4, 0, 1, 1);
    --dur-fast: 0.16s;
    --dur: 0.28s;
  }
  /* What each colour is for. Set on body, so that they follow the dark values below. */
  body {
    --bg: var(--ground);
    --tab-bg: var(--ground);
    --surface: var(--canvas);
    --surface-solid: var(--canvas);
    --sheet: var(--ground);
    --border: var(--hairline);
    --blue: var(--primary);
    --text: var(--ink);
    --muted: var(--ink-2);
  }
  body.dark {
    --focus: #70b8ff;           /* blue 11 */
    --link: #70b8ff;
    --ink: #edeef0;             /* slate dark 12 */
    --ink-2: #b0b4ba;           /* slate dark 11 */
    --ink-3: #b0b4ba;
    --canvas: #212225;          /* slate dark 3 */
    --ground: #18191b;          /* slate dark 2 */
    --pearl: #272a2d;           /* slate dark 4 */
    --hairline: #363a3f;        /* slate dark 6 */
    --tab-bg: #111113;          /* slate dark 1 */
    --glass: rgba(24, 25, 27, 0.98);
    --blue-soft: rgba(112, 184, 255, 0.16);
    --red: #ff9592;             /* red dark 11 */
    --private: #d19dff;         /* purple dark 11 */
    --input-bg: rgba(255, 255, 255, 0.09);
  }
  * {
    box-sizing: border-box; margin: 0; padding: 0;
    font-family: "Inter", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
    letter-spacing: -0.01em;
    -webkit-font-smoothing: antialiased;
    user-select: none;
  }
  html, body {
    background: transparent;
    color: var(--text);
    overflow: hidden;
    display: flex;
    flex-direction: column;
    height: 100vh;
  }
  .chrome-shell, .floating-sheet, .card, .home-canvas, .home-search-box, .shortcut-tile, .engine-menu, .nav-icon-btn, .tab, .bookmarks-strip {
    transition: background-color 0.18s var(--ease-fluid), color 0.18s var(--ease-fluid), border-color 0.18s var(--ease-fluid), box-shadow 0.18s var(--ease-fluid);
  }

  body.maximized, html.maximized { border-radius: 0; }
  body.maximized .chrome-shell, body.maximized .tab-bar { border-top-left-radius: 0; border-top-right-radius: 0; }
  body.maximized .tab-bar { padding-top: 6px; height: 38px; }

  /* Theme switch is one cross-fade (View Transitions); per-element transitions are paused meanwhile. */
  body.theme-switching, body.theme-switching * { transition: none !important; }
  ::view-transition-old(root), ::view-transition-new(root) {
    animation-duration: 0.38s;
    animation-timing-function: cubic-bezier(0.32, 0.72, 0, 1);
  }

  @media (prefers-reduced-motion: reduce) {
    *, *::before, *::after { animation-duration: 0.01ms !important; transition-duration: 0.01ms !important; }
  }

  /* Unified Top Chrome Shell (112px total: 36px Tab Strip + 46px Firefox-Style Address Bar + 30px Bookmarks Bar) */
  .chrome-shell {
    background: var(--surface);
    border-bottom: 1px solid var(--border);
    z-index: 20;
    transition: background 0.3s var(--ease-fluid);
  }

  /* 1. Borderless Tab Strip (No redundant "Shunno Browser" title bar!) */
  .tab-bar {
    display: flex; align-items: center; gap: 6px; padding: 5px 8px 4px 10px;
    background: var(--tab-bg); height: 36px; overflow: hidden;
    border-top-left-radius: var(--win-r); border-top-right-radius: var(--win-r);
  }

  /* Chrome/Safari-inspired Compass-Ring Logo */
  .brand-emblem {
    width: 28px; height: 28px; border-radius: var(--r-sm);
    display: inline-flex; align-items: center; justify-content: center;
    flex-shrink: 0; cursor: pointer;
    box-shadow: none;
    transition: transform 0.28s var(--ease-spring);
  }
  .brand-emblem:hover { transform: scale(1.06); }
  /* On the New Tab page, the Shunno icon of the tab itself is grey (the page is the brand). */
  .tab .shunno-mark svg { filter: grayscale(1); opacity: 0.6; }
  /* Tab search (the top left icon): open tabs and recently closed, as in Chrome. */
  #tabsearch-input { width: 100%; box-sizing: border-box; margin-bottom: 8px; }
  .ts-label { font-size: 12px; font-weight: 600; color: var(--muted); margin: 8px 6px 4px; letter-spacing: 0.02em; }
  .ts-list { max-height: 300px; overflow-y: auto; }
  .ts-row { display: flex; align-items: center; gap: 9px; width: 100%; border: none; background: none; color: var(--text); text-align: left;
    padding: 6px 8px; border-radius: var(--r-sm); cursor: pointer; font-size: 12px; }
  .ts-row:hover, .ts-row.sel { background: rgba(128, 128, 128, 0.14); }
  .ts-row .ts-t { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ts-row .ts-u { flex: 0 1 38%; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--muted); font-size: 12px; }
  /* A site without an icon: its first letter on a coloured tile. */
  [data-l]::before { content: attr(data-l); }
  .ts-row .tab-fav { width: 16px; height: 16px; border-radius: var(--r-xs); flex-shrink: 0; object-fit: contain; }
  .ts-row span.tab-fav { display: inline-flex; align-items: center; justify-content: center; font-size: 10px; font-weight: 600; color: #fff; }
  .ts-row.cur .ts-t { font-weight: 600; }
  .ts-empty { padding: 8px; color: var(--muted); font-size: 12px; }

  /* Safari-style tab strip: tabs share the width evenly; the current tab keeps room for its title
     while the others shrink to their icon; past that the strip scrolls sideways (wheel or
     trackpad), with soft edges showing there is more. Empty space in the strip drags the window. */
  #tabs-container {
    position: relative; display: flex; gap: 4px; align-items: center; flex: 0 1 auto; min-width: 0; height: 100%;
    overflow-x: auto; overflow-y: hidden; scrollbar-width: none; overscroll-behavior-x: contain;
    /* The strip's width follows its tabs as they open and close, so the New Tab button glides. */
    transition: flex-basis 0.26s var(--ease-fluid);
  }
  #tabs-container::-webkit-scrollbar { display: none; }
  #tabs-container.fade-l { -webkit-mask-image: linear-gradient(90deg, transparent, #000 28px); mask-image: linear-gradient(90deg, transparent, #000 28px); }
  #tabs-container.fade-r { -webkit-mask-image: linear-gradient(270deg, transparent, #000 28px); mask-image: linear-gradient(270deg, transparent, #000 28px); }
  #tabs-container.fade-l.fade-r { -webkit-mask-image: linear-gradient(90deg, transparent, #000 28px, #000 calc(100% - 28px), transparent); mask-image: linear-gradient(90deg, transparent, #000 28px, #000 calc(100% - 28px), transparent); }

  /* Tabs open by growing from nothing and close by folding away; neighbours slide into place. */
  @keyframes tabEnter {
    from { max-width: 0; min-width: 0; opacity: 0; padding-left: 0; padding-right: 0; }
  }
  .tab {
    position: relative; display: flex; align-items: center; justify-content: flex-start; gap: 7px;
    height: 28px; box-sizing: border-box; padding: 0 6px 0 8px; border-radius: var(--r-sm);
    background: transparent; color: var(--text); font-size: 12px; cursor: default; user-select: none;
    /* Same starting width for every tab, all shrinking alike: tabs stay equal and the New Tab and
       Private buttons follow the last tab. */
    flex: 0 1 240px; min-width: 28px; max-width: 240px; overflow: hidden;
    /* Switching tabs changes no sizes and animates nothing but colour: no reflow, no flicker. */
    transition: background 0.16s ease, box-shadow 0.16s ease, color 0.16s ease;
  }
  .tab.is-new { animation: tabEnter 0.26s var(--ease-fluid); }
  .tab.closing { flex: 0 0 0 !important; min-width: 0 !important; max-width: 0 !important; padding: 0 !important;
    margin-right: -4px; opacity: 0; pointer-events: none;
    transition: flex 0.22s var(--ease-fluid), min-width 0.22s var(--ease-fluid), max-width 0.22s var(--ease-fluid),
      padding 0.22s var(--ease-fluid), margin 0.22s var(--ease-fluid), opacity 0.16s ease; }
  /* After closing tabs with the mouse, the others ease back to their natural width. */
  #tabs-container.tabs-relax .tab { transition: flex 0.24s var(--ease-fluid), min-width 0.24s var(--ease-fluid), max-width 0.24s var(--ease-fluid),
      background 0.16s ease, box-shadow 0.16s ease, color 0.16s ease; }
  /* Hairline between two plain tabs, as in Safari. */
  .tab:not(.active):not(:hover) + .tab:not(.active):not(:hover)::before {
    content: ""; position: absolute; left: -2.5px; top: 7px; bottom: 7px; width: 1px; background: var(--border);
  }
  .tab .tab-fav { width: 16px; height: 16px; border-radius: var(--r-xs); flex-shrink: 0; object-fit: contain; }
  .tab span.tab-fav { display: inline-flex; align-items: center; justify-content: center; font-size: 10px; font-weight: 600; color: #fff; }
  /* Tab groups: a capsule label in the group colour, member tabs tinted with a thin colour rule. */
  .tg-chip {
    display: inline-flex; align-items: center; gap: 5px; height: 24px; padding: 0 9px; border-radius: var(--pill); flex-shrink: 0;
    background: color-mix(in srgb, var(--tg) 20%, transparent); color: color-mix(in srgb, var(--tg) 70%, var(--text));
    font-size: 12px; font-weight: 600; cursor: pointer; user-select: none; max-width: 140px;
    transition: background .18s var(--ease-fluid), transform .18s var(--ease-fluid);
  }
  .tg-chip:hover { background: color-mix(in srgb, var(--tg) 30%, transparent); }
  .tg-chip:active { transform: scale(0.95); }
  .tg-chip .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tg-chip .dot { width: 9px; height: 9px; border-radius: 50%; background: var(--tg); flex-shrink: 0; }
  .tg-chip .ct { font-size: 10px; font-weight: 600; opacity: .8; }
  .tab.in-group { background: color-mix(in srgb, var(--tg) 12%, rgba(128, 128, 128, 0.08)); box-shadow: inset 0 -2px 0 color-mix(in srgb, var(--tg) 75%, transparent); }
  .tab.in-group.active { background: var(--tab-active-bg, #fff); box-shadow: 0 0 0 1px var(--border), inset 0 -2px 0 var(--tg); }
  .tab.tg-hidden { display: none; }
  .ctx-row { display: flex; align-items: center; gap: 9px; width: 100%; padding: 7px 10px; border: none; background: transparent; border-radius: var(--r-sm);
    color: var(--text); font: inherit; font-size: 14px; text-align: left; cursor: pointer; }
  .ctx-row:hover { background: var(--blue); color: #fff; }
  .ctx-row .dot { width: 10px; height: 10px; border-radius: 50%; flex-shrink: 0; }
  .ctx-row.danger { color: var(--red); }
  .ctx-row.danger:hover { background: var(--red-fill); color: #fff; }
  .ctx-sep { height: 1px; background: var(--border); margin: 4px 6px; }
  .ctx-label { font-size: 12px; color: var(--text-dim, #8E8E93); padding: 6px 10px 2px; font-weight: 600; }
  .tab:hover { background: rgba(128, 128, 128, 0.14); }
  .tab.active {
    background: var(--surface-solid); color: var(--text); font-weight: 600;
    box-shadow: none;
  }
  /* Chrome: all tabs share the width equally and shrink together; only the current tab keeps a
     minimum wide enough for its icon and close button, so it is never reduced to a bare icon. */
  .tab.active { min-width: 56px; }
  .tab.incognito.active { background: var(--pearl); color: #FFFFFF; }
  .tab.active:not(.incognito) { box-shadow: 0 0 0 1px var(--border); }
  /* Toolbar buttons, Safari style: one size, one glyph size, no fill until hovered. Every button in
     the toolbar row (sidebar, back, forward, extensions, downloads, more) uses .tb. */
  .tb { width: 30px; height: 30px; padding: 0; border: none; border-radius: var(--r-sm); background: transparent; color: var(--text);
    display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; cursor: pointer; position: relative;
    opacity: 0.78; transition: background var(--dur-fast) var(--ease-fluid), opacity var(--dur-fast) var(--ease-fluid), transform var(--dur-fast) var(--ease-fluid); }
  .tb:hover { background: var(--input-bg); opacity: 1; }
  .tb:active { transform: scale(0.95); }
  .tb.open { background: var(--input-bg); opacity: 1; }
  .tb:disabled { opacity: 0.28; background: transparent; transform: none; cursor: default; }
  .tb.marked { color: var(--link); opacity: 1; }
  #btn-bookmark > svg { width: 16px; height: 16px; }
  #btn-downloads > svg { width: 19px; height: 19px; }
  .tb > svg { width: 18px; height: 18px; display: block; }
  .tb > img { width: 20px; height: 20px; border-radius: var(--r-xs); display: block; }
  .tb .ph { width: 20px; height: 20px; }
  .tb .badge { position: absolute; top: 1px; right: 0; min-width: 14px; height: 14px; padding: 0 3.5px; border-radius: var(--r-sm);
    background: var(--blue); color: #fff; font-size: 10px; font-weight: 600; line-height: 14px; text-align: center;
    font-variant-numeric: tabular-nums; box-shadow: 0 0 0 1.5px var(--surface-solid); }
  .tb .badge:empty { display: none; }
  #btn-downloads .dl-track { stroke: currentColor; opacity: 0.0; }
  #btn-downloads .dl-ring { stroke: var(--link); stroke-dasharray: 51.5; stroke-dashoffset: 51.5; opacity: 0;
    transition: stroke-dashoffset .4s var(--ease-fluid), opacity .2s; }
  #btn-downloads.active .dl-track { opacity: 0.18; }
  #btn-downloads.active .dl-ring { opacity: 1; }
  #btn-downloads.active { color: var(--link); opacity: 1; }
  /* Buttons inside the address field (Reader): smaller, quieter. */
  .field-btn { width: 24px; height: 24px; padding: 0; border: none; border-radius: var(--r-sm); background: transparent; color: var(--muted);
    display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; cursor: pointer;
    transition: background var(--dur-fast) var(--ease-fluid), color var(--dur-fast) var(--ease-fluid); }
  .field-btn:hover { background: rgba(118,118,128,.14); color: var(--text); }
  .field-btn > svg { width: 15px; height: 15px; display: block; }
  .field-btn.marked, .field-btn.on { color: var(--link); }
  /* Extensions: Safari-style toolbar icons for extensions with a popup, plus a puzzle button. */
  .ext-bar { display: none; align-items: center; gap: 2px; }
  .ext-bar.on { display: inline-flex; }
  .ext-ic { width: 30px; height: 30px; border: none; border-radius: var(--r-sm); background: transparent; cursor: pointer; display: inline-flex;
    align-items: center; justify-content: center; padding: 0; transition: background .15s var(--ease-fluid); }
  .ext-ic:hover { background: rgba(118,118,128,.14); }
  .ext-ic img { width: 20px; height: 20px; border-radius: var(--r-xs); object-fit: contain; }
  /* Extension icons keep their own colours (no dimming like the glyph buttons), as in Chrome and Safari. */
  .tb.ext-ic { opacity: 1; }
  .tb.ext-ic#ext-puzzle { opacity: 0.78; }
  .tb.ext-ic#ext-puzzle:hover { opacity: 1; }
  .ext-ic svg { width: 18px; height: 18px; }
  .ph { width: 20px; height: 20px; border-radius: var(--r-xs); background: rgba(118,118,128,.22); color: var(--text); font-size: 12px; font-weight: 600;
    display: flex; align-items: center; justify-content: center; }
  .ext-row { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: var(--r-sm); }
  .ext-row:hover { background: rgba(118,118,128,.08); }
  .ext-row .ic { width: 44px; height: 44px; border-radius: var(--win-r); flex-shrink: 0; display: flex; align-items: center; justify-content: center; background: rgba(118,118,128,.12); }
  .ext-row .ic img { width: 36px; height: 36px; }
  .ext-row .tx { flex: 1; min-width: 0; }
  .ext-row .nm { font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ext-row .ds { font-size: 12px; color: var(--text-dim, #8E8E93); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ext-row .acts { display: flex; gap: 4px; margin-top: 3px; }
  .ext-row .acts button { border: none; background: rgba(118,118,128,.14); color: var(--text); font-size: 12px; border-radius: var(--r-sm); padding: 2px 8px; cursor: pointer; }
  .ext-row .acts button.rm { color: var(--red); }
  .ext-row.off .ic, .ext-row.off .tx { opacity: .5; }
  .ext-notice { font-size: 12px; padding: 8px 10px; border-radius: var(--r-sm); background: rgba(10,132,255,.10); margin-bottom: 8px; display: none; }
  .ext-notice.on { display: block; }
  .swatches { display: flex; gap: 6px; flex-wrap: wrap; }
  .swatch { width: 20px; height: 20px; border-radius: 50%; border: 2px solid transparent; cursor: pointer; padding: 0; }
  .swatch.on { border-color: var(--text); }
  .tab.drag-over-left { box-shadow: -3px 0 0 0 var(--blue); }
  .tab.drag-over-right { box-shadow: 3px 0 0 0 var(--blue); }
  .folder-pills { display: flex; gap: 5px; flex-wrap: wrap; margin-bottom: 8px; }
  #dl-category-bar { flex-wrap: nowrap; overflow-x: auto; scrollbar-width: none; }
  #dl-category-bar::-webkit-scrollbar { display: none; }
  #dl-category-bar .folder-pill { flex-shrink: 0; }
  .folder-pill {
    border: none; border-radius: var(--r-sm); padding: 3px 9px; font-size: 12px; font-weight: 600;
    background: var(--input-bg); color: var(--text); cursor: pointer;
    transition: background 0.18s ease, color 0.18s ease;
  }
  .folder-pill.active { background: var(--blue); color: #fff; }

  .tab-audio {
    font-size: 12px; padding: 0 4px; border-radius: var(--r-xs); flex-shrink: 0;
    background: var(--blue-soft); color: var(--link);
    transition: background 0.18s ease, color 0.18s ease;
  }
  .tab-audio:hover { background: var(--blue); color: #fff; }
  /* Padding stays the same on every tab (so all tabs get the same share of the strip); the title
     leaves room at both ends for the close button. */
  /* Icon and title on the left, close button on the right (Chrome layout). */
  .tab-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 1 1 auto; min-width: 0;
    -webkit-mask-image: linear-gradient(90deg, #000 calc(100% - 14px), transparent); mask-image: linear-gradient(90deg, #000 calc(100% - 14px), transparent); text-overflow: clip; }
  .tab-close {
    order: 9; flex-shrink: 0;
    width: 18px; height: 18px; display: flex; align-items: center; justify-content: center; border-radius: var(--r-xs);
    color: var(--muted); opacity: 0; pointer-events: none;
    transition: opacity 0.14s ease, background 0.14s ease, color 0.14s ease;
  }
  .tab-close svg { display: block; }
  /* Chrome: every tab with room shows its close button; a narrow tab shows only its icon. */
  .tab .tab-close { opacity: 0.72; pointer-events: auto; }
  .tab:hover .tab-close, .tab.active .tab-close { opacity: 1; }
  /* Like Chrome, a tight background tab drops its close button (its title needs the room, and a
     click there should select the tab, not close it); middle-click still closes it. */
  .tab[data-tight]:not(.active) .tab-close { display: none; }
  .tab-close:hover { background: rgba(128, 128, 128, 0.22); color: var(--text); }
  .tab-close:active { background: rgba(128, 128, 128, 0.34); }
  /* Narrow tabs (many open) show only their icon. A click selects the tab (middle-click closes
     it); on the current narrow tab the close button takes the icon's place. */
  .tab[data-narrow] { gap: 0; justify-content: center; }
  .tab[data-narrow] .tab-title, .tab[data-narrow] .tab-audio { display: none; }
  .tab[data-narrow] .tab-close { position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%); opacity: 0; pointer-events: none; background: var(--surface-solid); }
  .tab[data-narrow].active .tab-close { opacity: 1; pointer-events: auto; }
  .tab[data-narrow].active:not(.pinned) > :is(.tab-fav, .tab-logo) { visibility: hidden; }

  .tab-add {
    border: none; background: rgba(128, 128, 128, 0.14); color: var(--link); font-weight: 600;
    font-size: 12px; padding: 4px 9px; border-radius: var(--r-sm); cursor: pointer; flex-shrink: 0;
    transition: background 0.2s var(--ease-fluid), transform 0.18s var(--ease-spring);
  }
  .tab-add:hover { background: var(--surface-solid); }
  .tab-add:active { transform: scale(0.95); }

  /* Drag spacer + Native Window Controls (replaces wasted top title bar!) */
  .win-drag-spacer {
    flex: 1 1 24px; height: 100%; min-width: 24px; cursor: default;
  }
  .win-controls {
    display: flex; align-items: center; gap: 4px; flex-shrink: 0;
  }
  .win-btn {
    width: 30px; height: 26px; border: none; border-radius: var(--r-sm);
    background: transparent; color: var(--text); font-size: 14px; line-height: 1; font-weight: 600;
    cursor: pointer; display: inline-flex; align-items: center; justify-content: center;
    transition: background 0.18s var(--ease-fluid), color 0.18s ease;
  }
  .win-btn:hover { background: rgba(128, 128, 128, 0.18); }
  .cap-glyph { font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets"; font-size: 10px; font-weight: 400; line-height: 1; }
  /* Windows 11: the maximize button is drawn and hit-tested by the window itself (real Snap Layouts);
     this one only holds its place. */
  .win-btn.native-max { visibility: hidden; }
  .win-btn.close:hover { background: #FF3B30; color: #FFFFFF; }

  /* 2. Unified Responsive Centered Address + Search Toolbar */
  .nav-bar {
    display: grid;
    grid-template-columns: minmax(max-content, 1fr) minmax(240px, var(--bar-w)) minmax(max-content, 1fr);
    align-items: center;
    gap: 12px;
    padding: 5px 14px;
    height: 46px;
  }
  .nav-group { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
  /* Narrow windows: the address field gives way, never the buttons at either end (window controls,
     Bookmark, Downloads, Menu stay on screen down to the window's minimum width). */
  @media (max-width: 760px) {
    .nav-bar { grid-template-columns: auto minmax(0, 1fr) auto; gap: 6px; padding: 5px 8px; }
    .nav-group.right .ext-bar { display: none; }
  }
  @media (max-width: 520px) {
    .nav-bar { gap: 4px; padding: 5px 6px; }
    .nav-group { gap: 0; }
    .tab-add#btn-reopen-tab { display: none !important; }
  }
  .nav-group.left { justify-self: start; }
  .nav-group.right { justify-self: end; }
  .nav-btn {
    border: none; background: var(--input-bg); color: var(--text); font-size: 14px; font-weight: 600;
    padding: 6px 10px; border-radius: var(--r-sm); cursor: pointer; display: inline-flex; align-items: center; gap: 5px;
    white-space: nowrap;
    transition: background 0.22s var(--ease-fluid), transform 0.18s var(--ease-spring), color 0.2s ease;
  }
  .nav-btn:hover { filter: brightness(0.95); }
  .nav-btn:active { transform: scale(0.95); }
  .nav-btn.on { background: var(--blue-soft); color: var(--link); }
  /* Toolbar icon buttons (Bookmark, Library) and the compact Downloads button, one height. */
  .tb-icon { border: none; background: transparent; color: var(--text); width: 30px; height: 30px; border-radius: var(--r-sm); padding: 0;
    display: inline-flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0;
    transition: background 0.18s var(--ease-fluid), transform 0.18s var(--ease-spring), color 0.2s ease; }
  .tb-icon:hover { background: var(--input-bg); }
  .tb-icon:active { transform: scale(0.95); }
  .tb-icon.marked { color: var(--link); }
  .nav-btn.dl { height: 30px; padding: 0 8px; gap: 3px; font-size: 12px; border-radius: var(--r-sm); }
  .nav-btn.dl .n { font-variant-numeric: tabular-nums; }
  .nav-btn.dl .n:empty { display: none; }
  .nav-btn.green { background: var(--blue-soft); color: var(--link); }

  /* Responsive Centered Search + URL Capsule (proportional scaling, balanced margins) */
  .firefox-capsule {
    width: 100%; min-width: 0; height: 32px;
    display: flex; align-items: center; gap: 6px;
    background: var(--input-bg); border-radius: var(--win-r); padding: 2px 4px 2px 4px; gap: 2px;
    border: 1.5px solid transparent;
    transition: background 0.32s var(--ease-fluid), border-color 0.25s var(--ease-fluid), box-shadow 0.28s var(--ease-fluid);
  }
  /* While the page loads a thin line fills under the address (Safari). It moves on the graphics card
     alone and stands still after 12 seconds, however long the page takes. */
  .firefox-capsule { position: relative; }
  .firefox-capsule::after { content: ""; position: absolute; left: 15px; right: 15px; bottom: -1px; height: 2px; border-radius: 1px;
    background: var(--blue); transform-origin: 0 0; opacity: 0; pointer-events: none; transition: opacity 0.35s ease 0.1s; }
  .firefox-capsule.loading::after { opacity: 1; transition: none; animation: loadLine 12s cubic-bezier(0.08, 0.75, 0.2, 1) forwards; }
  @keyframes loadLine { from { transform: scaleX(0); } to { transform: scaleX(0.9); } }
  #btn-reload > svg { grid-area: 1 / 1; transition: opacity var(--dur-fast) var(--ease-fluid), transform var(--dur-fast) var(--ease-fluid); }
  #btn-reload { display: inline-grid; place-items: center; }
  #btn-reload > .stop, #btn-reload.busy > .again { opacity: 0; transform: scale(0.6); }
  #btn-reload.busy > .stop { opacity: 1; transform: none; }
  .firefox-capsule:focus-within {
    background: var(--surface-solid);
    border-color: var(--focus);
    outline: 2px solid var(--focus); outline-offset: -1px;
  }
  .engine-logo-btn {
    border: none; background: var(--surface-solid); color: var(--text);
    width: 26px; height: 26px; border-radius: 50%;
    display: inline-flex; align-items: center; justify-content: center;
    cursor: pointer; flex-shrink: 0; box-shadow: none;
    transition: transform 0.18s var(--ease-spring), background 0.2s ease;
  }
  .engine-logo-btn:hover { transform: scale(1.06); }
  /* One line per search engine: the URL is cut with an ellipsis (full URL in the tooltip). */
  .se-row { flex-wrap: nowrap; }
  .se-txt { flex: 1 1 auto; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .engine-menu {
    position: fixed; top: 82px; left: 50%; transform: translateX(-280px);
    background: var(--surface-solid); border: 1px solid var(--border);
    border-radius: var(--win-r); padding: 6px; min-width: 170px;
     z-index: 90;
    display: none; flex-direction: column; gap: 3px;
  }
  .engine-menu.open { display: flex; }
  .engine-opt {
    display: flex; align-items: center; gap: 8px; padding: 6px 10px;
    border-radius: var(--r-sm); border: none; background: transparent; color: var(--text);
    font-size: 12px; font-weight: 600; cursor: pointer; text-align: left;
  }
  .engine-opt:hover { background: var(--input-bg); }
  .engine-opt.active { background: var(--blue-soft); color: var(--link); }
  .url-box { position: relative; flex: 1 1 auto; min-width: 140px; height: 100%; display: flex; align-items: center; }
  #url-input {
    border: none; background: transparent; outline: none; width: 100%; padding: 0;
    font-size: 14px; color: var(--text); user-select: text;
  }
  /* While nobody is typing, the address is drawn here instead: the name of the site stands out and
     is never cut off, so "bank.com.some-site.example" cannot pass for the bank. */
  #url-view {
    position: absolute; inset: 0; display: none; align-items: center; pointer-events: none; overflow: hidden;
    font-size: 14px; color: var(--muted); white-space: pre; direction: ltr;
  }
  #url-view b { flex: none; max-width: 100%; overflow: hidden; font-weight: 400; color: var(--text); }
  #url-view span { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  #url-view b + span { flex: 1 1 0; }
  .url-box.view:not(:focus-within) #url-view { display: flex; }
  .url-box.view:not(:focus-within) #url-input { color: transparent; }
  #not-secure { flex: none; padding: 0 6px 0 4px; font-size: 12px; font-weight: 600; color: color-mix(in srgb, var(--red) 88%, var(--ink)); white-space: nowrap; }
  .zoom-pill {
    font-size: 12px; font-weight: 600; color: var(--link); background: var(--blue-soft);
    padding: 2px 7px; border-radius: var(--r-sm); cursor: pointer; flex-shrink: 0;
    transition: transform 0.16s var(--ease-spring);
  }
  .zoom-pill:hover { transform: scale(1.06); }

  /* 3. Chrome-Inspired Bookmarks & Library Strip Beneath Address Bar */
  .bookmarks-strip {
    display: flex; align-items: center; gap: 2px; padding: 0 12px 2px;
    height: 28px; overflow-x: auto;
  }
  .bm-chip span { overflow: hidden; text-overflow: ellipsis; }
  .bookmarks-strip::-webkit-scrollbar { display: none; }
  .bm-chip {
    display: inline-flex; align-items: center; gap: 6px;
    padding: 3px 9px; border-radius: var(--r-sm); font-size: 12px; font-weight: 400;
    color: var(--text); background: transparent; border: none; cursor: pointer;
    max-width: 170px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex-shrink: 0;
    transition: background 0.2s var(--ease-fluid), transform 0.16s var(--ease-spring);
  }
  .bm-chip:hover { background: var(--input-bg); }
  .bm-chip:active { transform: scale(0.95); }
  .bm-chip.action { color: var(--link); font-weight: 600; background: var(--blue-soft); }

  /* Clean Home Page Canvas (shown when active tab URL is shunno://newtab) */
  .home-canvas {
    flex: 1; display: none; flex-direction: column; align-items: center; justify-content: center;
    padding: 24px; background: var(--bg); overflow-y: auto;
  }
  .home-canvas.active { display: flex; }
  .home-hero {
    display: flex; flex-direction: column; align-items: center; gap: 18px;
    width: 100%; max-width: var(--bar-w);
  }
  .home-search-box {
    width: 100%; display: flex; align-items: center; gap: 10px;
    background: var(--surface-solid); border: 1px solid var(--border);
    border-radius: var(--win-r); padding: 10px 16px;
    box-shadow: none;
    transition: box-shadow 0.28s var(--ease-fluid), border-color 0.25s ease;
  }
  .home-search-box:focus-within {
    border-color: var(--focus);
    box-shadow: none;
  }
  .home-search-input {
    border: none; background: transparent; outline: none; flex: 1;
    font-size: 17px; color: var(--text); user-select: text;
  }
  .home-favs { width: 100%; margin-top: 10px; }
  .shortcuts-grid {
    display: grid; grid-template-columns: repeat(auto-fill, minmax(112px, 1fr));
    gap: 12px; width: 100%; margin-top: 8px;
  }
  .shortcut-tile {
    position: relative; display: flex; flex-direction: column; align-items: center; gap: 8px;
    padding: 14px 10px; border-radius: var(--win-r); background: var(--surface-solid);
    border: 1px solid var(--border); cursor: pointer;
    box-shadow: none;
    transition: transform 0.24s var(--ease-spring), box-shadow 0.24s var(--ease-fluid);
  }
  .shortcut-tile:hover {
    transform: translateY(-3px);
    box-shadow: none;
  }
  .shortcut-icon {
    width: 40px; height: 40px; border-radius: var(--pill);
    background: var(--blue-soft); color: var(--link);
    display: flex; align-items: center; justify-content: center;
    font-size: 17px; font-weight: 600;
  }
  .shortcut-label {
    font-size: 12px; font-weight: 600; color: var(--text);
    max-width: 96px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }
  .shortcut-del {
    position: absolute; top: 6px; right: 6px; width: 18px; height: 18px;
    border-radius: 50%; border: none; background: rgba(128,128,128,0.18);
    color: var(--muted); font-size: 10px; cursor: pointer; opacity: 0;
    transition: opacity 0.18s ease, background 0.18s ease;
  }
  .shortcut-tile:hover .shortcut-del { opacity: 1; }
  .shortcut-del:hover { background: var(--red-fill); color: #fff; }

  /* Floating Overlay Panel over Webpage (10% Transparency = 90% Opaque, Zero Page Splitting!) */
  /* Popover: anchored under the button that opened it, with a pointer, like macOS Safari. */
  .overlay-backdrop {
    position: fixed; inset: 0;
    display: none;
    background: transparent;
    z-index: 50;
  }
  .overlay-backdrop.open { display: block; }

  @keyframes popoverIn {
    from { opacity: 0; transform: translateY(-6px) scale(0.95); }
    to   { opacity: 1; transform: translateY(0) scale(1); }
  }
  @keyframes popoverOut {
    from { opacity: 1; transform: translateY(0) scale(1); }
    to   { opacity: 0; transform: translateY(-4px) scale(0.97); }
  }

  .floating-sheet {
    position: fixed; top: 84px; left: 12px;
    width: 340px; max-width: calc(100vw - 24px); max-height: calc(100vh - 100px);
    display: flex; flex-direction: column;
    background: var(--sheet);
    border: 1px solid var(--border);
    border-radius: var(--win-r);
    box-shadow: none;
    transform-origin: 90% 0;
    animation: popoverIn var(--dur) var(--ease-fluid) both;
  }
  /* Context menus (tab, group) are narrow and open from the item's left edge, like macOS menus. */
  .floating-sheet[data-panel="tabmenu"], .floating-sheet[data-panel="groupmenu"] { width: 250px; padding: 6px; }
  /* Every panel (Menu and its sub panels, Library, Downloads) and the bookmark popover (#ask-card)
     share one width: 340 px, set above. Only the context menus are narrower. */
  #group-swatches { gap: 6px; flex-wrap: nowrap; }
  #group-swatches .swatch { width: 18px; height: 18px; flex-shrink: 0; }
  .floating-sheet.closing { animation: popoverOut var(--dur-fast) var(--ease-in) both; pointer-events: none; }
  /* All popovers share one width (Menu, Downloads, Library). */
  .switch {
    position: relative; width: 30px; height: 18px; flex-shrink: 0; border: none; border-radius: var(--r-sm); padding: 0; cursor: pointer;
    background: rgba(120, 120, 128, 0.32); transition: background 0.22s var(--ease-fluid);
  }
  .switch > i {
    position: absolute; top: 2px; left: 2px; width: 14px; height: 14px; border-radius: 50%; background: #fff;
    box-shadow: none; transition: transform 0.22s var(--ease-fluid);
  }
  .switch.on { background: var(--blue); }

  /* Reader button in the address bar: shown only when the page is an article (Safari-style). */
  .ext-stores { display: flex; gap: 8px; margin: 2px 0 10px; }
  .ext-stores button { flex: 1; display: flex; align-items: center; justify-content: center; gap: 7px; height: 32px; border-radius: var(--r-sm);
    border: 1px solid var(--border); background: var(--input-bg); color: var(--text); font-size: 12px; font-weight: 600; cursor: pointer; }
  .ext-stores button:hover { background: rgba(118,118,128,.18); }
  .ext-stores .st-ic { width: 14px; height: 14px; border-radius: var(--r-xs); flex-shrink: 0; }
  .store-add { border: none; background: var(--blue); color: #fff; height: 22px; padding: 0 10px; border-radius: var(--pill); font-size: 12px;
    font-weight: 600; cursor: pointer; white-space: nowrap; flex-shrink: 0; margin-right: 4px; transition: transform var(--dur-fast) var(--ease-fluid); }
  .store-add:active { transform: scale(0.95); }
  .reader-btn { border: none; background: transparent; color: var(--muted); width: 28px; height: 24px; border-radius: var(--r-sm);
    display: inline-flex; align-items: center; justify-content: center; cursor: pointer; flex-shrink: 0;
    animation: popoverIn var(--dur) var(--ease-fluid) both; transition: background .16s var(--ease-fluid), color .16s var(--ease-fluid); }
  .reader-btn:hover { background: rgba(118,118,128,.14); color: var(--text); }
  .reader-btn.on { background: var(--blue); color: #fff; }

  /* Password save prompt: inline in the toolbar, never blocks the page. */
  .pw-offer {
    display: flex; align-items: center; gap: 6px; height: 30px; padding: 0 4px 0 10px; margin-right: 4px;
    border-radius: var(--pill); background: var(--blue-soft); font-size: 12px; white-space: nowrap; max-width: 420px;
    animation: popoverIn var(--dur) var(--ease-fluid) both;
  }
  .pw-offer .t { overflow: hidden; text-overflow: ellipsis; }
  .pw-offer .t b { font-weight: 600; }
  .pw-offer .save { border: none; background: var(--blue); color: #fff; border-radius: var(--pill); padding: 3px 10px; font-size: 12px; font-weight: 600; cursor: pointer; }
  .perm-offer .deny { border: none; background: rgba(118,118,128,.16); color: var(--text); border-radius: var(--pill); padding: 3px 10px; font-size: 12px; font-weight: 600; cursor: pointer; }
  /* Press feedback everywhere: a small give under the pointer, released on the same curve. */
  .text-btn, .fav-tile, .lib-row, .ctx-row, .dl-row, .ext-stores button { transition-property: transform, background, color, opacity; transition-duration: var(--dur-fast); transition-timing-function: var(--ease-fluid); }
  .text-btn:active, .fav-tile:active, .lib-row:active, .ctx-row:active, .ext-stores button:active { transform: scale(0.95); }
  @keyframes noticeIn { from { opacity: 0; transform: translateY(-4px) scale(0.98); } }
  .cb-notice, #menu-note, #ext-notice, .perm-offer, #dup-banner { animation: noticeIn 0.3s var(--ease-fluid); }
  .cb-notice { margin-top: 8px; padding: 7px 10px; border-radius: var(--r-sm); font-size: 12px; line-height: 1.4; background: rgba(118,118,128,.1); word-break: break-word; }
  .cb-user { width: 100%; box-sizing: border-box; min-height: 110px; max-height: 220px; resize: vertical; border: none; border-radius: var(--r-sm); padding: 8px 10px;
    font: 11.5px/1.5 ui-monospace, Consolas, monospace; background: var(--input-bg); color: var(--text); outline: none; }
  .cb-user:focus { outline: 2px solid var(--focus); outline-offset: -1px; }
  .perm-site { font-size: 12px; font-weight: 600; padding: 8px 10px 2px; display: flex; align-items: center; justify-content: space-between; }
  .perm-row { display: flex; align-items: center; gap: 8px; padding: 5px 10px; font-size: 12px; }
  .perm-row .lbl { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .perm-seg { display: inline-flex; background: rgba(118,118,128,.14); border-radius: var(--r-sm); padding: 2px; }
  .perm-seg button { border: none; background: transparent; color: var(--text-dim, inherit); font-size: 12px; padding: 2px 9px; border-radius: var(--r-sm); cursor: pointer; }
  .perm-seg button.on { background: var(--surface, #fff); color: var(--text); box-shadow: none; font-weight: 600; }
  .pw-row { display: flex; align-items: center; gap: 9px; padding: 8px 10px; position: relative; }
  .pw-row + .pw-row::before { content: ""; position: absolute; top: 0; left: 44px; right: 0; border-top: 1px solid var(--border); }
  .pw-av { width: 26px; height: 26px; border-radius: var(--r-sm); flex-shrink: 0; display: flex; align-items: center; justify-content: center;
    font-size: 12px; font-weight: 600; color: #fff; background: var(--blue); }
  .pw-main { flex: 1; min-width: 0; }
  .pw-host { font-size: 12px; font-weight: 400; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pw-user { font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pw-secret { font-family: ui-monospace, "Cascadia Mono", Consolas, monospace; font-size: 12px; color: var(--text); user-select: text; }
  .pw-edit { display: flex; flex-direction: column; gap: 5px; padding: 6px 10px 10px 45px; }

  /* Peek: dimmed backdrop + a floating sheet whose body is the native preview web view. */
  #peek-layer { position: fixed; inset: 0; z-index: 80; display: none; }
  #peek-layer.open { display: block; }
  #peek-backdrop { position: absolute; inset: 0; background: rgba(0, 0, 0, 0.28); animation: fadeIn var(--dur) var(--ease-fluid) both; }
  body.dark #peek-backdrop { background: rgba(0, 0, 0, 0.45); }
  #peek-frame {
    position: absolute; border-radius: var(--win-r); background: var(--surface-solid);
    box-shadow: 0 0 0 1px var(--border);
    animation: popoverIn var(--dur) var(--ease-fluid) both; transform-origin: 50% 0;
  }
  #peek-head { height: 46px; display: flex; align-items: center; gap: 8px; padding: 0 10px 0 14px; }
  #peek-url { flex: 1; min-width: 0; font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  #peek-url b { color: var(--text); font-weight: 600; }
  @keyframes fadeIn { from { opacity: 0; } to { opacity: 1; } }
  .switch.on > i { transform: translateX(12px); }
  /* Pressing a switch stretches its knob toward the free side, as on iOS. */
  .switch > i { transition: transform 0.32s var(--ease-spring), width 0.2s var(--ease-fluid); }
  .switch:active > i { width: 18px; }
  .switch.on:active > i { transform: translateX(8px); }
  /* Segmented controls: one thumb slides to the chosen segment (UISegmentedControl). */
  .segmented, .seg { position: relative; }
  .seg > .seg-thumb { border-radius: var(--r-sm); }
  .segmented > .seg-thumb, .seg > .seg-thumb { position: absolute; top: 2px; bottom: 2px; left: 0; width: 0; border-radius: var(--r-sm); pointer-events: none;
    background: var(--surface-solid); box-shadow: 0 0 0 1px var(--border);
    transition: transform 0.34s var(--ease-spring), width 0.34s var(--ease-spring); }
  body.dark .segmented > .seg-thumb, body.dark .seg > .seg-thumb { background: #43484e; }
  .has-thumb > button { position: relative; z-index: 1; }
  .has-thumb > button.on, body.dark .has-thumb.has-thumb > button.on { background: transparent; box-shadow: none; }
  .seg-instant > .seg-thumb { transition: none; }
  .segmented button:active, .seg button:active { transform: scale(0.95); }
  .sheet-scroll .card {
    background: rgba(118, 118, 128, 0.07); border: none; border-radius: var(--win-r); padding: 11px 12px; margin-bottom: 8px;
  }
  body.dark .sheet-scroll .card { background: rgba(255, 255, 255, 0.05); }
  .sheet-scroll .card-title { font-size: 14px; font-weight: 600; letter-spacing: -0.022em; }
  /* Popovers dismiss by clicking outside or Esc, like macOS; no close buttons inside. */
  .sheet-scroll button[onclick="closeDrawer()"] { display: none; }

  /* Segmented control */
  .segmented {
    display: flex; padding: 2px; gap: 2px; border-radius: var(--r-sm); background: var(--input-bg); margin: 0 0 8px;
  }
  .segmented button {
    flex: 1 1 auto; min-width: 0; border: none; background: transparent; color: var(--text);
    font-size: 12px; font-weight: 400; padding: 4px 6px; border-radius: var(--r-sm); cursor: pointer;
    white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    transition: background 0.2s var(--ease-fluid), box-shadow 0.2s var(--ease-fluid);
  }
  #dl-status-bar button { padding: 4px; }
  .segmented button .n { color: var(--muted); font-weight: 400; margin-left: 3px; font-variant-numeric: tabular-nums; }
  .segmented button.on { background: var(--surface-solid); box-shadow: 0 0 0 1px var(--border); font-weight: 600; }
  body.dark .segmented button.on { background: #43484e; }

  /* Download rows (Safari downloads list) */
  .dl-group { border-radius: var(--win-r); background: rgba(118,118,128,0.07); overflow: hidden; }
  body.dark .dl-group { background: rgba(255,255,255,0.05); }
  .dl-row { display: flex; align-items: center; gap: 10px; padding: 9px 10px; position: relative; }
  .dl-row.done .dl-icon, .dl-row.done .dl-name { cursor: pointer; }
  .dl-row.done .dl-name:hover { text-decoration: underline; }
  .dl-row + .dl-row::before { content: ""; position: absolute; top: 0; left: 52px; right: 0; border-top: 1px solid var(--border); }
  .dl-icon {
    width: 32px; height: 38px; flex-shrink: 0; border-radius: var(--r-xs); position: relative;
    background: var(--surface-solid); border: 1px solid var(--border);
    display: flex; align-items: flex-end; justify-content: center; padding-bottom: 5px;
  }
  .dl-icon b { font-size: 10px; font-weight: 600; letter-spacing: 0.02em; color: #fff; padding: 1px 3px; border-radius: 3px; background: var(--muted); max-width: 30px; overflow: hidden; }
  .dl-main { flex: 1; min-width: 0; }
  .dl-name { font-size: 12px; font-weight: 400; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dl-sub { font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .dl-sub.err { color: var(--red); }
  .dl-bar { height: 4px; border-radius: 2px; background: var(--input-bg); overflow: hidden; margin: 4px 0 3px; }
  .dl-bar > i { display: block; height: 100%; background: var(--blue); border-radius: 2px; transition: width 0.4s var(--ease-fluid); }
  .dl-bar.paused > i { background: var(--muted); }
  .dl-actions { display: flex; gap: 4px; flex-shrink: 0; }
  .icon-btn {
    width: 24px; height: 24px; border-radius: 50%; border: none; cursor: pointer; padding: 0;
    display: inline-flex; align-items: center; justify-content: center;
    background: var(--input-bg); color: var(--muted);
    transition: background 0.16s var(--ease-fluid), color 0.16s var(--ease-fluid), transform 0.12s var(--ease-fluid);
  }
  .icon-btn:hover { color: var(--text); background: rgba(118,118,128,0.2); }
  .icon-btn:active { transform: scale(0.95); }
  .icon-btn.primary { color: var(--link); }
  .sheet-head { display: flex; align-items: center; justify-content: space-between; margin: 0 2px 8px; gap: 6px; }
  .sheet-head h3 { font-size: 17px; font-weight: 600; letter-spacing: -0.022em; }
  .text-btn { border: none; background: none; color: var(--link); font-size: 12px; font-weight: 400; cursor: pointer; padding: 3px 4px; border-radius: var(--r-sm); }
  .text-btn:hover { background: var(--blue-soft); }
  .sheet-scroll { overflow-y: auto; padding: 14px; border-radius: var(--win-r); min-height: 0; flex: 1 1 auto; }
  .sheet-caret {
    position: absolute; top: -7px; left: var(--caret-left, 380px);
    width: 14px; height: 14px; transform: rotate(45deg);
    background: inherit; backdrop-filter: inherit;
    border-left: 1px solid var(--border); border-top: 1px solid var(--border);
    border-top-left-radius: 3px;
  }

  .card {
    background: var(--surface); border-radius: var(--win-r); padding: 12px 13px; margin-bottom: 10px;
    border: 1px solid var(--border);
    transition: background 0.24s var(--ease-fluid);
  }
  .card:last-child { margin-bottom: 0; }
  .card-header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; gap: 6px; flex-wrap: wrap; }
  .card-title { font-size: 14px; font-weight: 600; }
  .pill-btn {
    border: none; border-radius: var(--r-sm); padding: 5px 10px; font-size: 12px; font-weight: 600; cursor: pointer;
    transition: background 0.2s var(--ease-fluid), transform 0.16s var(--ease-spring);
  }
  .pill-btn:hover { filter: brightness(0.95); }
  .pill-btn:active { transform: scale(0.95); }
  .pill-blue { background: var(--blue); color: #fff; }
  .pill-soft { background: var(--blue-soft); color: var(--link); }
  .pill-green { background: var(--blue-soft); color: var(--link); }
  .pill-orange { background: var(--input-bg); color: var(--text); }
  .pill-red { background: rgba(255,59,48,0.16); color: var(--red); }

  .input-row { display: flex; gap: 6px; margin-bottom: 8px; flex-wrap: wrap; }
  .text-box {
    flex: 1; min-width: 110px; padding: 7px 10px; border-radius: var(--r-sm); border: 1px solid var(--border);
    background: var(--input-bg); color: var(--text); font-size: 12px; outline: none; user-select: text;
  }
  .text-box:focus { border-color: var(--focus); background: var(--surface-solid); }
  .select-box {
    padding: 7px 9px; border-radius: var(--r-sm); border: 1px solid var(--border);
    font-size: 12px; background: var(--input-bg); color: var(--text);
  }

  .speed-graph-box {
    background: var(--input-bg);
    border-radius: var(--pill);
    padding: 8px 10px 6px 10px;
    margin-bottom: 8px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .speed-graph-hdr {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 12px;
    font-weight: 600;
  }
  .prog-track { width: 100%; height: 6px; background: var(--input-bg); border-radius: var(--r-xs); overflow: hidden; margin: 6px 0; }
  .prog-fill { height: 100%; background: var(--blue); transition: width 0.3s var(--ease-fluid); }
  .prog-fill.done { background: var(--blue); }
  .meta { font-size: 12px; color: var(--muted); }
  .list-row {
    display: flex; justify-content: space-between; align-items: center; padding: 7px 0;
    border-bottom: 1px solid var(--border); gap: 8px;
  }
  .list-row:last-child { border-bottom: none; }

  /* F11 Fullscreen hides Tab Bar + Navigation/Bookmarks Shell */
  body.fullscreen .chrome-shell { display: none !important; }
  .fs-exit-pill {
    position: fixed; top: 8px; right: 14px; z-index: 95;
    display: none; align-items: center; gap: 6px;
    background: rgba(24, 24, 28, 0.86); color: #fff;
    backdrop-filter: blur(14px); border: 1px solid rgba(255,255,255,0.2);
    border-radius: var(--r-sm); padding: 5px 11px; font-size: 12px; font-weight: 600;
    cursor: pointer; opacity: 0.35; transition: opacity 0.2s ease;
  }
  .fs-exit-pill:hover { opacity: 1; }
  body.fullscreen .fs-exit-pill { display: inline-flex; }
  /* A page has filled the screen (a video's own button): which one, and how to leave. The native side
     shows exactly this rectangle over the page for four seconds (FS_NOTE_* in main.rs). */
  .fs-note { display: none; position: fixed; z-index: 96; top: 16px; left: 50%; width: 400px; height: 44px; margin-left: -200px;
    align-items: center; justify-content: center; padding: 0 18px; white-space: pre; background: rgb(24, 24, 28); color: #fff;
    border-radius: 22px; font-size: 14px; }
  .fs-note b { min-width: 0; overflow: hidden; text-overflow: ellipsis; font-weight: 600; }
  body.fullscreen .fs-note.on { display: flex; }

  /* Pinned Compact Icon-Only Tabs */
  .tab.pinned {
    flex: 0 0 36px !important;
    min-width: 36px !important;
    max-width: 36px !important;
    justify-content: center;
    padding: 0 !important;
  }
  .tab.pinned .tab-title, .tab.pinned .tab-close, .tab.pinned .tab-audio { display: none; }
  .tab.sleeping { opacity: 0.62; }
  .tab.split-peer { box-shadow: inset 0 0 0 1.5px var(--blue); }

  /* Ctrl+K Command Palette */
  .palette-backdrop {
    position: fixed; inset: 0; z-index: 98;
    display: none; justify-content: center; align-items: flex-start;
    padding-top: 86px;
    background: rgba(12, 12, 16, 0.16);
    backdrop-filter: blur(2px);
  }
  .palette-backdrop.open { display: flex; }
  .palette-box {
    width: 520px; max-width: calc(100vw - 28px);
    background: var(--surface-solid); border: 1px solid var(--border);
    border-radius: var(--win-r); padding: 10px;
    box-shadow: none;
    display: flex; flex-direction: column; gap: 8px;
  }
  .palette-input {
    width: 100%; border: 1.5px solid var(--blue); border-radius: var(--pill);
    background: var(--input-bg); color: var(--text);
    padding: 9px 12px; font-size: 14px; outline: none; user-select: text;
  }
  .palette-list {
    max-height: 320px; overflow-y: auto; display: flex; flex-direction: column; gap: 3px;
  }
  .palette-item {
    display: flex; align-items: center; justify-content: space-between; gap: 8px;
    padding: 7px 10px; border-radius: var(--r-sm); border: none; background: transparent;
    color: var(--text); cursor: pointer; text-align: left; font-size: 12px;
  }
  .palette-item:hover, .palette-item.sel { background: var(--blue-soft); color: var(--link); }
  .palette-kind {
    font-size: 10px; font-weight: 600; text-transform: uppercase;
    padding: 2px 6px; border-radius: var(--r-sm); background: var(--input-bg); color: var(--text); flex-shrink: 0;
  }

  /* Larger Top-Left Navigation Hit Areas (34x34px) */
  .nav-icon-btn {
    width: 34px; height: 34px; padding: 0;
    display: inline-flex; align-items: center; justify-content: center;
    border: none; border-radius: var(--r-sm); background: var(--input-bg); color: var(--text);
    cursor: pointer; transition: background 0.2s var(--ease-fluid), transform 0.16s var(--ease-spring);
  }
  .nav-icon-btn:hover { filter: brightness(0.95); }
  .nav-icon-btn:active { transform: scale(0.95); }

  .find-badge {
    font-size: 12px; font-weight: 600; color: var(--link); background: var(--blue-soft);
    padding: 5px 9px; border-radius: var(--r-sm); white-space: nowrap;
  }

  /* Clean Windows 11 Snap Layout Hover Flyout (Zero 1-9 numbers) */
  .snap-flyout {
    position: fixed; top: 36px; right: 10px; z-index: 96;
    display: none; grid-template-columns: repeat(3, 76px); gap: 10px;
    padding: 12px; border-radius: var(--win-r);
    background: var(--surface-solid); border: 1px solid var(--border);
    box-shadow: none;
  }
  .snap-flyout.open { display: grid; animation: popoverIn var(--dur) var(--ease-fluid) both; transform-origin: 90% 0; }
  .snap-grid {
    display: grid; gap: 3px; width: 76px; height: 48px;
  }
  .snap-zone {
    border-radius: var(--r-xs); background: var(--input-bg); border: 1px solid var(--border);
    cursor: pointer; transition: background 0.14s ease, border-color 0.14s ease, transform 0.12s ease;
  }
  .snap-zone:hover {
    background: var(--blue); border-color: var(--blue); transform: scale(1.03);
  }
  /* In-window sheet for questions (replaces prompt/confirm: those are drawn inside the toolbar's
     own strip and end up hidden under the page). Apple-style: dimmed backdrop, centred card that
     settles in with a short scale and fade. */
  #ask-scrim { position: fixed; inset: 0; z-index: 10000; display: none; align-items: flex-start; justify-content: center;
    padding-top: 96px; background: rgba(0,0,0,0); transition: background var(--dur) var(--ease-fluid); }
  #ask-scrim.show { display: flex; }
  #ask-scrim.in { background: rgba(0,0,0,0.22); }
  #ask-card { width: 340px; max-width: calc(100vw - 32px); background: var(--glass); color: var(--text);
    backdrop-filter: saturate(180%) blur(24px); -webkit-backdrop-filter: saturate(180%) blur(24px);
    border: 1px solid var(--border); border-radius: var(--win-r); box-shadow: none;
    padding: 18px 18px 14px; opacity: 0; transform: translateY(-6px) scale(0.97);
    transition: opacity var(--dur) var(--ease-fluid), transform var(--dur) var(--ease-fluid); user-select: text; }
  #ask-scrim.in #ask-card { opacity: 1; transform: none; }
  /* The bookmark popup hangs from its toolbar button (like Menu and Downloads): no dimming. */
  #ask-scrim.anchored { padding-top: 0; justify-content: flex-start; }
  #ask-scrim.anchored.in { background: rgba(0,0,0,0); }
  #ask-scrim.anchored #ask-card { position: absolute; transform-origin: var(--caret-x, 300px) 0; }
  #ask-scrim.anchored #ask-card::before { content: ""; position: absolute; top: -6px; left: var(--caret-left, 300px); width: 12px; height: 12px;
    background: var(--glass); border-left: 1px solid var(--border); border-top: 1px solid var(--border); transform: rotate(45deg); border-radius: 3px 0 0 0; }
  #ask-card.alert { width: 280px; text-align: center; padding: 20px 16px 16px; border-radius: var(--win-r); }
  /* Alerts zoom down into place, as iOS alerts do; popovers keep their drop from the button. */
  #ask-scrim:not(.anchored) #ask-card.alert { transform: scale(1.1); }
  #ask-scrim.in:not(.anchored) #ask-card.alert { transform: none; }
  #ask-card.alert h3 { font-size: 17px; font-weight: 600; margin-bottom: 4px; }
  #ask-card.alert p { font-size: 12px; margin-bottom: 0; }
  #ask-card.alert .ask-btns { margin-top: 16px; gap: 8px; }
  #ask-card.alert .ask-btns button { flex: 1 1 0; height: 30px; }
  #ask-card h3 { font-size: 14px; font-weight: 600; margin-bottom: 6px; }
  #ask-card p { font-size: 12px; color: var(--muted); line-height: 1.45; margin-bottom: 10px; white-space: pre-wrap; }
  #ask-card label { display: block; font-size: 12px; color: var(--muted); margin: 8px 0 4px; }
  #ask-card input { width: 100%; height: 30px; border-radius: var(--r-sm); border: 1px solid var(--border); background: var(--input-bg);
    color: var(--text); padding: 0 10px; font-size: 14px; outline: none; user-select: text; }
  #ask-card input:focus { border-color: var(--focus); outline: 2px solid var(--focus); outline-offset: -1px; }
  #ask-card .ask-btns { display: flex; justify-content: flex-end; gap: 8px; margin-top: 14px; }
  #ask-card button { height: 28px; padding: 0 14px; border-radius: var(--r-sm); border: 1px solid var(--border); background: var(--surface);
    color: var(--text); font-size: 12px; cursor: pointer; }
  #ask-card button.ok { background: var(--blue); border-color: transparent; color: #fff; font-weight: 600; }
  #ask-card button.ok.danger { background: var(--red-fill); }
  #ask-card select { width: 100%; height: 30px; border-radius: var(--r-sm); border: 1px solid var(--border); background: var(--input-bg);
    color: var(--text); padding: 0 8px; font-size: 14px; outline: none; }
  #ask-card select:focus { border-color: var(--focus); outline: 2px solid var(--focus); outline-offset: -1px; }
  #ask-card button.rm { border: none; background: transparent; color: var(--red); padding: 0 4px; }
  #ask-card .ask-btns { align-items: center; }
  /* Library popover: Safari's sidebar content (segmented Bookmarks / History, search, folders). */
  .lib { display: flex; flex-direction: column; gap: 8px; width: 340px; max-width: 100%; }
  .lib-top { display: flex; align-items: center; justify-content: center; }
  .seg { display: inline-flex; background: var(--input-bg); border-radius: var(--r-sm); padding: 2px; gap: 2px; width: 100%; }
  .seg button { flex: 1; height: 24px; border: none; border-radius: var(--r-sm); background: transparent; color: var(--text);
    font-size: 12px; font-weight: 400; cursor: pointer; transition: background var(--dur-fast) var(--ease-fluid); }
  .seg button.on { background: var(--surface-solid); box-shadow: none; font-weight: 600; }
  .lib-search { height: 28px; border-radius: var(--r-sm); border: 1px solid transparent; background: var(--input-bg); color: var(--text);
    padding: 0 10px; font-size: 12px; outline: none; user-select: text; }
  .lib-search:focus { border-color: var(--focus); outline: 2px solid var(--focus); outline-offset: -1px; background: var(--surface-solid); }
  .floating-sheet[data-panel="bookmarks"] .sheet-scroll { padding: 12px; }
  .lib-body { max-height: min(420px, calc(100vh - 230px)); overflow-y: auto; margin: 0 -4px; padding: 0 4px; }
  .lib-folder { display: flex; align-items: center; gap: 6px; height: 28px; padding: 0 6px; border-radius: var(--r-sm); cursor: pointer;
    font-size: 12px; font-weight: 600; color: var(--text); }
  .lib-folder:hover { background: rgba(118,118,128,.10); }
  .lib-folder .chev { color: var(--muted); transition: transform var(--dur-fast) var(--ease-fluid); }
  .lib-folder.open .chev { transform: rotate(90deg); }
  .lib-folder .fi { width: 16px; display: inline-flex; justify-content: center; color: var(--link); font-size: 12px; }
  .lib-folder .fn { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lib-folder .fc { color: var(--muted); font-weight: 400; font-size: 12px; }
  .lib-group { font-size: 12px; font-weight: 600; color: var(--muted); padding: 8px 6px 4px; }
  .lib-row { display: flex; align-items: center; gap: 9px; padding: 5px 6px 5px 22px; border-radius: var(--r-sm); cursor: pointer; min-height: 36px; }
  .lib-group + .lib-row, .lib-group ~ .lib-row { padding-left: 6px; }
  .lib-row:hover { background: rgba(118,118,128,.10); }
  .lib-tx { flex: 1; min-width: 0; }
  .lib-tx .t { font-size: 12px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lib-tx .s { font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .lib-acts { display: flex; gap: 2px; opacity: 0; transition: opacity var(--dur-fast); }
  .lib-row:hover .lib-acts, .lib-row:focus-within .lib-acts { opacity: 1; }
  .lib-acts button { width: 24px; height: 24px; border: none; border-radius: var(--r-sm); background: transparent; color: var(--muted); cursor: pointer;
    display: inline-flex; align-items: center; justify-content: center; }
  .lib-acts button:hover { background: rgba(118,118,128,.16); color: var(--text); }
  .lib-empty { font-size: 12px; color: var(--muted); padding: 6px 6px 8px 28px; }
  .lib-empty.big { text-align: center; padding: 26px 10px; line-height: 1.5; }
  .lib-foot { display: flex; align-items: center; gap: 6px; border-top: 1px solid var(--border); padding-top: 8px; }
  .lib-foot button:not(.switch) { border: none; background: transparent; color: var(--link); font-size: 12px; font-weight: 400; cursor: pointer;
    padding: 4px 6px; border-radius: var(--r-sm); }
  .lib-foot button:not(.switch):hover { background: var(--blue-soft); }
  .lib-foot button.danger { color: var(--red); }
  .lib-foot .lbl { font-size: 12px; color: var(--muted); }
  .site-ic, .chip-ic, .fav-ic { display: inline-flex; align-items: center; justify-content: center; color: #fff; font-weight: 600; flex-shrink: 0; }
  .site-ic { width: 22px; height: 22px; border-radius: var(--r-sm); font-size: 12px; }
  .chip-ic { width: 16px; height: 16px; border-radius: var(--r-xs); font-size: 10px; }
  /* New Tab Favorites (Safari start page). */
  .fav-title { width: 100%; font-size: 17px; font-weight: 600; color: var(--text); margin: 6px 0 10px; }
  .fav-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(84px, 1fr)); gap: 14px 10px; width: 100%; }
  .fav-tile { position: relative; display: flex; flex-direction: column; align-items: center; gap: 7px; padding: 6px 2px; border-radius: var(--win-r); cursor: pointer;
    transition: background var(--dur-fast) var(--ease-fluid); }
  .fav-tile:hover { background: rgba(118,118,128,.10); }
  .fav-ic { width: 56px; height: 56px; border-radius: var(--win-r); font-size: 21px; box-shadow: none;
    transition: transform var(--dur) var(--ease-fluid); }
  .fav-tile:hover .fav-ic { transform: scale(1.04); }
  .fav-ic.plus { background: var(--input-bg); color: var(--muted); box-shadow: none; border: 1px dashed rgba(118,118,128,.45); }
  .fav-label { font-size: 12px; color: var(--text); max-width: 84px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .fav-x { position: absolute; top: 0; right: 10px; width: 18px; height: 18px; border-radius: 50%; border: none; background: var(--surface-solid);
    color: var(--muted); font-size: 10px; cursor: pointer; opacity: 0; box-shadow: none; transition: opacity var(--dur-fast); z-index: 1; }
  .fav-tile:hover .fav-x { opacity: 1; }
  .fav-x:hover { color: var(--red); }
  /* Vertical tabs (Chrome's "Show tabs to the side"): a rail down the left edge under the toolbar.
     Icons only (48 px) or with titles (232 px). Its width (--vr-w) changes with one CSS transition;
     the window's page edge (VTABS_W) moves once, at the start, so pages lay out once. Icons keep their
     place at every width (centred in the 48 px rail); titles fade in and out and are clipped.
     Resting the pointer on the icon rail widens it over the page without moving the page. */
  #vtab-rail { display: none; }
  body.vtabs #vtab-rail {
    display: flex; flex-direction: column; position: fixed; left: 0; top: var(--shell-h, 82px); bottom: 0;
    width: var(--vr-w, 48px); box-sizing: border-box; padding: 6px 6px 0; background: var(--tab-bg);
    border-right: 1px solid var(--border); z-index: 19; overflow: hidden; contain: layout paint;
    transition: box-shadow var(--vt-dur) var(--ease-fluid);
  }
  /* Opening, closing and hover widening: one CSS transition on the browser's curve. */
  /* Most of the way in the first third, then it settles: quick to answer, soft to land. */
  body.vtabs { --vt-dur: 0.2s; --vt-ease: cubic-bezier(0.16, 1, 0.3, 1); }
  body.vtabs:is(.vt-peeking, .vt-anim) #vtab-rail { transition: width var(--vt-dur) var(--vt-ease), box-shadow var(--vt-dur) var(--vt-ease); }
  body.vtabs.vt-anim .home-canvas { transition: margin-left var(--vt-dur) var(--vt-ease); }
  /* The page takes its new place at once; while the rail grows into the strip the page has left,
     that strip is painted in the page colour. */
  body.vtabs.vt-opening::before { content: ""; position: fixed; left: 0; top: var(--shell-h, 82px); bottom: 0; width: 232px; background: var(--bg); z-index: 18; pointer-events: none; }
  body.vtabs.vt-peek #vtab-rail { width: 232px; box-shadow: none; }
  body.fullscreen #vtab-rail { display: none !important; }
  body.vtabs .tab-bar { display: none; }
  body.vtabs .home-canvas { margin-left: var(--vr-w, 48px); }
  /* The tab strip row is gone: the window controls end the toolbar row, whose empty space drags the window. */
  body.vtabs .nav-bar { grid-template-columns: minmax(max-content, 1fr) minmax(240px, var(--bar-w)) minmax(max-content, 1fr) auto; padding-right: 8px; }
  @media (max-width: 760px) { body.vtabs .nav-bar { grid-template-columns: auto minmax(0, 1fr) auto auto; } }
  body.vtabs .nav-bar .win-controls { justify-self: end; }
  .vt-head { display: flex; align-items: center; gap: 4px; flex-shrink: 0; width: 100%; min-width: 218px; padding: 0 0 5px 2px; margin-bottom: 4px;
    box-shadow: inset 0 -1px 0 var(--border); }
  .vt-head .brand-emblem { margin-left: auto; margin-right: 2px; width: 28px; height: 28px; }
  .vt-head .brand-emblem svg { width: 24px; height: 24px; }
  #vt-scroll { flex: 1 1 auto; min-height: 0; position: relative; overflow-x: hidden; overflow-y: auto; overscroll-behavior-y: contain;
    scrollbar-width: thin; padding-bottom: 8px; }
  /* New Tab and New Private Tab: filled bars as wide as the rail with the sign in the middle
     (Chrome's vertical tabs); in the icon rail the same bars are square. */
  .vt-row { display: flex; align-items: center; justify-content: center; width: 100%; height: 32px; flex-shrink: 0; padding: 0; box-sizing: border-box;
    border: none; border-radius: var(--r-sm); background: var(--blue-soft); color: var(--text); cursor: pointer; overflow: hidden;
    transition: background 0.16s var(--ease-fluid), transform 0.2s var(--ease-spring); }
  .vt-row:hover { background: color-mix(in srgb, var(--blue) 26%, transparent); }
  .vt-row:active { transform: scale(0.95); }
  .vt-row svg { flex: 0 0 auto; }
  .vt-foot { display: flex; flex-direction: column; gap: 6px; margin-top: 6px; }
  #vtab-rail #tabs-container { flex: none !important; flex-direction: column; align-items: stretch; gap: 2px; height: auto; min-height: 0;
    overflow: visible; -webkit-mask-image: none; mask-image: none; transition: none; }
  #vtab-rail .tab { flex: 0 0 auto !important; width: 100%; max-width: none !important; min-width: 0 !important; height: 34px;
    padding: 0 6px 0 10px !important; gap: 10px; justify-content: flex-start; }
  #vtab-rail .tab::before { display: none; }
  #vtab-rail .tab.pinned .tab-title { display: block; }
  #vtab-rail :is(.tab-title, .tab-close, .tab-audio) { transition: opacity var(--vt-dur) var(--ease-fluid); }
  #vtab-rail .tab.is-new { animation: vtabEnter 0.24s var(--ease-fluid); }
  @keyframes vtabEnter { from { height: 0; opacity: 0; } }
  #vtab-rail .tab.closing { height: 0 !important; max-width: none !important; opacity: 0; margin: 0 !important;
    transition: height 0.22s var(--ease-fluid), opacity 0.14s ease; }
  #vtab-rail .tab.drag-over-left { box-shadow: inset 0 2px 0 var(--blue); }
  #vtab-rail .tab.drag-over-right { box-shadow: inset 0 -2px 0 var(--blue); }
  #vtab-rail .tg-chip { max-width: none; width: 100%; box-sizing: border-box; height: 26px; flex-shrink: 0; }
  /* Icons only: titles faded out (still laid out, so nothing jumps), close buttons not clickable. */
  body.vtabs:not(.vt-wide):not(.vt-peek) #vtab-rail :is(.tab-title, .tab-close, .tab-audio) { opacity: 0; pointer-events: none; }
  .floating-sheet.from-side .sheet-caret { display: none; }
  /* Scroll edges (every scrolling menu and list): content never runs into the edge. A panel's
     title row stays at the top over a blurred backdrop, with a hairline once content passes under
     it (as Apple's navigation bars do); elsewhere the content fades out over 22 px at an edge
     that has more to scroll. Classes set by refreshScrollEdges(). */
  .sheet-scroll, .st-body, .lib-body, .ts-list, .palette-list, #vt-scroll { overscroll-behavior-y: contain; }
  .sheet-scroll > div > .sheet-head:first-child {
    position: sticky; top: -14px; z-index: 3; margin: -14px -14px 8px; padding: 12px 16px 8px;
    background: rgba(255, 255, 255, 0.9); backdrop-filter: blur(20px) saturate(170%);
    border-radius: var(--win-r) var(--win-r) 0 0; transition: box-shadow var(--dur-fast) var(--ease-fluid);
  }
  body.dark .sheet-scroll > div > .sheet-head:first-child { background: rgba(30, 30, 34, 0.9); }
  .sheet-scroll.edge-t > div > .sheet-head:first-child { box-shadow: 0 1px 0 var(--border); }
  :is(.sheet-scroll, .st-body, .lib-body, .ts-list, .palette-list, #vt-scroll).edge-b:not(.edge-t),
  :is(.sheet-scroll.has-head, .lib-body, .ts-list, .palette-list, #vt-scroll).edge-b.edge-t.has-head {
    -webkit-mask-image: linear-gradient(to top, transparent 0, #000 22px); mask-image: linear-gradient(to top, transparent 0, #000 22px);
  }
  :is(.sheet-scroll, .st-body, .lib-body, .ts-list, .palette-list, #vt-scroll).edge-t:not(.edge-b):not(.has-head) {
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 22px); mask-image: linear-gradient(to bottom, transparent 0, #000 22px);
  }
  :is(.sheet-scroll, .st-body, .lib-body, .ts-list, .palette-list, #vt-scroll).edge-t.edge-b:not(.has-head) {
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 22px, #000 calc(100% - 22px), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0, #000 22px, #000 calc(100% - 22px), transparent 100%);
  }
  /* Everything that opens also closes softly: entry from @starting-style, exit while display is
     held (transition-behavior: allow-discrete). */
  .palette-backdrop, .engine-menu { opacity: 0; transition: opacity 0.14s var(--ease-fluid), transform 0.2s var(--ease-fluid), display 0.14s allow-discrete; }
  .palette-backdrop.open, .engine-menu.open { opacity: 1; }
  @starting-style { .palette-backdrop.open, .engine-menu.open { opacity: 0; } }
  .palette-box { transform: scale(0.97) translateY(-8px); transition: transform 0.26s var(--ease-fluid); }
  .palette-backdrop.open .palette-box { transform: none; }
  @starting-style { .palette-backdrop.open .palette-box { transform: scale(0.95) translateY(-12px); } }
  .engine-menu { transform-origin: 20px 0; scale: 0.96; transition-property: opacity, scale, display; transition-duration: 0.14s, 0.2s, 0.14s; }
  .engine-menu.open { scale: 1; }
  @starting-style { .engine-menu.open { scale: 0.94; } }
  .overlay-backdrop { transition: background 0.24s var(--ease-fluid); }
  @starting-style { .overlay-backdrop.dim { background: rgba(0,0,0,0); } }
  .overlay-backdrop:has(> .closing) { background: rgba(0,0,0,0); }
  .palette-item { transition: background 0.14s var(--ease-fluid), color 0.14s var(--ease-fluid); }
  .sn, .mi { transition: background 0.16s var(--ease-fluid), color 0.16s var(--ease-fluid); }
  .sn .ic, .mi .ic { transition: transform 0.24s var(--ease-spring); } .sn:active .ic, .mi:active .ic { transform: scale(0.95); }
  #dns-custom-row, #dns-error, #dns-pending, #force-dark-note { animation: noticeIn 0.3s var(--ease-fluid); }
  .sh { font-size: 12px; font-weight: 600; color: var(--muted); margin: 2px 12px 6px; }
  .sg:has(+ .cb-notice) { margin-bottom: 14px; }
  .sg .cb-user { min-height: 130px; }
  .sb:disabled { opacity: 0.4; cursor: default; }
  /* Menu and Settings: grouped inset lists. Glyphs take the text colour: blue is only for what is on or can be pressed. */
  .gl { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; display: block; }
  .ic { width: 22px; height: 22px; display: grid; place-items: center; color: inherit; flex: 0 0 auto; }
  .floating-sheet[data-panel="controls"] { width: 288px; }
  .floating-sheet[data-panel="controls"] .sheet-scroll { padding: 10px; }
  .tiles { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; margin-bottom: 8px; }
  .tile { border: none; border-radius: var(--win-r); background: rgba(118,118,128,0.10); color: var(--text); height: 50px; display: flex; flex-direction: column;
    align-items: center; justify-content: center; gap: 4px; font-size: 12px; font-weight: 400; cursor: pointer; transition: background 0.2s var(--ease-fluid), transform 0.16s var(--ease-spring); }
  .tile .gl { width: 18px; height: 18px; }
  .tile:hover { background: rgba(118,118,128,0.18); } .tile:active { transform: scale(0.95); }
  .tile.on { background: var(--blue); color: #fff; } .tile.on .gl { color: #fff; }
  .mgroup { background: rgba(118,118,128,0.08); border-radius: var(--win-r); overflow: hidden; margin-bottom: 8px; }
  .mgroup:last-child { margin-bottom: 0; }
  body.dark .mgroup, body.dark .tile:not(.on) { background: rgba(255,255,255,0.07); }
  .mi { display: flex; align-items: center; gap: 10px; width: 100%; height: 34px; padding: 0 10px; border: none; background: transparent; color: var(--text);
    font-size: 14px; text-align: left; cursor: pointer; position: relative; }
  .mi + .mi::before, .sr + .sr::before { content: ""; position: absolute; top: 0; right: 0; left: 42px; height: 1px; background: var(--border); }
  .mi:hover { background: rgba(118,118,128,0.12); } .mi:active { background: rgba(118,118,128,0.22); }
  .mi-t { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mi-k { color: var(--muted); font-size: 12px; flex: 0 0 auto; }
  .floating-sheet[data-panel="settings"] { width: min(760px, calc(100vw - 24px)); height: min(580px, calc(100vh - 70px)); max-height: none; background: var(--bg); backdrop-filter: none; overflow: hidden; border-radius: var(--win-r); }
  .floating-sheet[data-panel="settings"] .sheet-scroll { padding: 0; overflow: hidden; border-radius: 0; }
  .floating-sheet[data-panel="settings"] .sheet-caret { display: none; }
  .overlay-backdrop.dim { background: rgba(0,0,0,0.18); }
  #panel-settings { height: 100%; }
  .st { display: flex; height: 100%; }
  .st-nav { flex: 0 0 186px; padding: 14px 10px; overflow-y: auto; background: rgba(118,118,128,0.09); border-right: 1px solid var(--border); }
  .sn { display: flex; align-items: center; gap: 9px; width: 100%; height: 32px; padding: 0 8px; margin-bottom: 1px; border: none; border-radius: var(--r-sm);
    background: transparent; color: var(--text); font-size: 14px; text-align: left; cursor: pointer; }
  .sn:hover { background: rgba(118,118,128,0.12); } .sn.on { background: var(--blue); color: #fff; }
  .st-main { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; }
  .st-bar { flex: 0 0 46px; padding: 0 24px; line-height: 46px; font-size: 17px; font-weight: 600; letter-spacing: -0.022em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; touch-action: none; }
  .st-body { flex: 1 1 auto; min-height: 0; overflow-y: auto; padding: 4px 22px 22px; }
  .ss { display: none; max-width: 560px; margin: 0 auto; } .ss.on { display: block; }
  .ss h2 { display: none; } /* shown in .st-bar, which stays while the section scrolls */
  .ss .dl-group { background: var(--surface); border-radius: var(--win-r); box-shadow: 0 0 0 0.5px var(--border); margin-bottom: 14px; }
  body.dark .ss .dl-group { background: var(--pearl); }
  #pw-search { width: 100%; margin-bottom: 10px; } #pw-status:empty { display: none; }
  #dl-when { display: none; align-items: center; gap: 10px; margin-top: 8px; }
  .card:has(#dl-url-input:not(:placeholder-shown)) #dl-when { display: flex; animation: noticeIn 0.24s var(--ease-fluid); }
  #dl-when .select-box { flex: 0 0 auto; }
  .sg { background: var(--surface); border-radius: var(--win-r); margin-bottom: 14px; box-shadow: 0 0 0 0.5px var(--border); }
  .sg:empty { display: none; }
  body.dark .sg { background: var(--pearl); }
  .sr { position: relative; display: flex; align-items: center; gap: 12px; min-height: 42px; padding: 7px 12px; }
  .sr + .sr::before { left: 12px; }
  .sr-t { flex: 1 1 auto; min-width: 0; }
  .sr-t b { display: block; font-size: 14px; font-weight: 400; overflow: hidden; text-overflow: ellipsis; }
  .sr-t i { display: block; font-size: 12px; font-style: normal; color: var(--muted); margin-top: 1px; overflow: hidden; text-overflow: ellipsis; }
  .sr .switch { width: 36px; height: 22px; border-radius: var(--pill); } .sr .switch > i { width: 18px; height: 18px; } .sr .switch.on { background: var(--blue); }
  .sr .switch.on > i { transform: translateX(14px); } .sr .switch:active > i { width: 21px; } .sr .switch.on:active > i { transform: translateX(11px); }
  .sb { border: none; border-radius: var(--r-sm); padding: 5px 12px; font-size: 12px; font-weight: 400; background: rgba(118,118,128,0.14); color: var(--text); cursor: pointer; flex: 0 0 auto; white-space: nowrap;
    transition: background 0.2s var(--ease-fluid), transform 0.16s var(--ease-spring); }
  .sb:hover { background: rgba(118,118,128,0.24); } .sb:active { transform: scale(0.95); } .sb.red { color: var(--red); background: color-mix(in srgb, var(--red) 4%, transparent); } .sb.pri { background: var(--blue); color: #fff; }
  .sr kbd { font: inherit; font-size: 12px; color: var(--muted); white-space: nowrap; }
  .sfoot { font-size: 12px; line-height: 1.45; color: var(--muted); margin: -6px 12px 14px; }
  .dg { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; margin-bottom: 16px; }
  .dc { border: none; border-radius: var(--win-r); padding: 10px 12px; text-align: left; background: var(--surface); color: var(--text); cursor: pointer; box-shadow: 0 0 0 0.5px var(--border);
    transition: box-shadow 0.2s var(--ease-fluid), transform 0.16s var(--ease-spring); }
  body.dark .dc { background: var(--pearl); }
  .dc b { display: block; font-size: 14px; font-weight: 600; } .dc i { font-size: 12px; font-style: normal; color: var(--muted); }
  .dc.on { box-shadow: 0 0 0 2px var(--blue); } .dc:active { transform: scale(0.95); }
  .about { text-align: center; padding: 14px 0 20px; } .about-n { font-size: 21px; font-weight: 600; letter-spacing: -0.022em; }
  .tab:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  :is(.mi, .tile, .sn, .sb, .dc, .switch):focus-visible { outline: 2px solid var(--blue); outline-offset: 1px; }
  @media (max-width: 620px) { .st-nav { flex-basis: 50px; padding: 12px 8px; } .sn { padding: 0 6px; } .sn > span:last-child { display: none; } .st-body { padding: 4px 14px 16px; } .st-bar { padding: 0 16px; } }

  /* Pills are for searching and for the main action; other buttons are 8 px (docs/DESIGN.md). */
  .firefox-capsule, .home-search-box, .palette-input, .lib-search, #tabsearch-input, #pw-search { border-radius: var(--pill); }
  .palette-input, .lib-search, #tabsearch-input, #pw-search { padding-left: 14px; }
  .home-search-box { height: 44px; padding: 0 20px 0 14px; }
  .home-search-box:focus-within, .firefox-capsule:focus-within { outline: 2px solid var(--focus); outline-offset: -1px; border-color: transparent; box-shadow: none; }
  .home-search-input { font-size: 17px; letter-spacing: -0.022em; }
  .pill-blue, .sb.pri, #ask-card button.ok, .store-add, .pw-offer .save { border-radius: var(--pill); font-weight: 400; }
  .st-bar { font-size: 21px; font-weight: 600; letter-spacing: 0.011em; }
  .card-title, #ask-card h3, #ask-card.alert h3 { font-size: 17px; font-weight: 600; letter-spacing: -0.022em; }
  .sr-t i, .sfoot, #ask-card p { line-height: 1.45; }
  ::placeholder { color: var(--ink-3); opacity: 1; }
  button:focus-visible, select:focus-visible, .text-box:focus-visible { outline: 2px solid var(--focus); outline-offset: 1px; }
</style>
</head>
<body>
<svg width="0" height="0" style="position:absolute" aria-hidden="true"><symbol id="i-lang" viewBox="0 0 24 24"><path d="m5 8 6 6"/><path d="m4 14 6-6 2-3"/><path d="M2 5h12"/><path d="M7 2h1"/><path d="m22 22-5-10-5 10"/><path d="M14 18h6"/></symbol><symbol id="i-lock" viewBox="0 0 24 24"><rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></symbol><symbol id="i-clock" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/></symbol><symbol id="i-gear" viewBox="0 0 24 24"><path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/></symbol><symbol id="i-brush" viewBox="0 0 24 24"><path d="m14.622 17.897-10.68-2.913"/><path d="M18.376 2.622a1 1 0 1 1 3.002 3.002L17.36 9.643a.5.5 0 0 0 0 .707l.944.944a2.41 2.41 0 0 1 0 3.408l-.944.944a.5.5 0 0 1-.707 0L8.354 7.348a.5.5 0 0 1 0-.707l.944-.944a2.41 2.41 0 0 1 3.408 0l.944.944a.5.5 0 0 0 .707 0z"/><path d="M9 8c-1.804 2.71-3.97 3.46-6.583 3.948a.507.507 0 0 0-.302.819l7.32 8.883a1 1 0 0 0 1.185.204C12.735 20.405 16 16.792 16 15"/></symbol><symbol id="i-tabs" viewBox="0 0 24 24"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/></symbol><symbol id="i-shield" viewBox="0 0 24 24"><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/></symbol><symbol id="i-globe" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/></symbol><symbol id="i-down" viewBox="0 0 24 24"><path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/></symbol><symbol id="i-search" viewBox="0 0 24 24"><path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/></symbol><symbol id="i-page" viewBox="0 0 24 24"><path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/></symbol><symbol id="i-code" viewBox="0 0 24 24"><path d="m16 18 6-6-6-6"/><path d="m8 6-6 6 6 6"/></symbol><symbol id="i-keys" viewBox="0 0 24 24"><path d="M10 8h.01"/><path d="M12 12h.01"/><path d="M14 8h.01"/><path d="M16 12h.01"/><path d="M18 8h.01"/><path d="M6 8h.01"/><path d="M7 16h10"/><path d="M8 12h.01"/><rect width="20" height="16" x="2" y="4" rx="2"/></symbol><symbol id="i-info" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/></symbol><symbol id="i-win" viewBox="0 0 24 24"><rect x="2" y="4" width="20" height="16" rx="2"/><path d="M14 4v4"/><path d="M18 4v4"/><path d="M2 8h20"/></symbol><symbol id="i-little" viewBox="0 0 24 24"><path d="M2 10h6V4"/><path d="m2 4 6 6"/><path d="M21 10V7a2 2 0 0 0-2-2h-7"/><path d="M3 14v2a2 2 0 0 0 2 2h3"/><rect x="12" y="14" width="10" height="7" rx="1"/></symbol><symbol id="i-cmd" viewBox="0 0 24 24"><path d="M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3"/></symbol><symbol id="i-book" viewBox="0 0 24 24"><path d="M10 2v7.751a.25.25 0 0 0 .407.195l2.28-1.834a.5.5 0 0 1 .627 0l2.28 1.834A.25.25 0 0 0 16 9.751V2"/><path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20"/></symbol><symbol id="i-key" viewBox="0 0 24 24"><path d="m2 21 9.6-9.6"/><path d="m7.5 15.5 2.3 2.3a1 1 0 0 1 0 1.4l-2.1 2.1a1 1 0 0 1-1.4 0L4 19"/><circle cx="15.5" cy="7.5" r="5.5"/></symbol><symbol id="i-puzzle" viewBox="0 0 24 24"><path d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"/></symbol><symbol id="i-cam" viewBox="0 0 24 24"><path d="m16 13 5.223 3.482a.5.5 0 0 0 .777-.416V7.87a.5.5 0 0 0-.752-.432L16 10.5"/><rect x="2" y="6" width="14" height="12" rx="2"/></symbol><symbol id="i-speed" viewBox="0 0 24 24"><path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/></symbol><symbol id="i-pip" viewBox="0 0 24 24"><path d="M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4"/><rect width="10" height="7" x="12" y="13" rx="2"/></symbol><symbol id="i-split" viewBox="0 0 24 24"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18"/></symbol></svg>

  <div class="chrome-shell">
    <!-- 1. Borderless Tab Strip (No redundant top title bar!) -->
    <div class="tab-bar" id="tab-bar">
      <div class="brand-emblem" id="btn-tabsearch" onclick="toggleDrawer('tabsearch', this)" title="Search tabs">
        <svg width="28" height="28" viewBox="0 0 28 28" fill="none"><defs><linearGradient id="shunnoTile" x1="0" y1="1.5" x2="0" y2="26.5" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#48B2FF"/><stop offset="100%" stop-color="#0062EB"/></linearGradient></defs><rect x="0.5" y="0.5" width="27" height="27" rx="7.5" fill="url(#shunnoTile)"/><path d="M21.50 12.27A7.70 7.70 0 1 1 15.73 6.50" stroke="white" stroke-width="3.30" stroke-linecap="round" fill="none"/><circle cx="19.44" cy="8.56" r="1.98" fill="#FFC43D"/></svg>
      </div>
      <div id="tabs-container" role="tablist" aria-label="Tabs"></div>
      <button class="tab-add" onclick="openNewTab()" title="New Tab (Ctrl+T)">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>
      </button>
      <button class="tab-add" style="color:var(--text)" onclick="send('NEW_INCOGNITO')" title="New Private Tab">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 18a2 2 0 0 0-4 0"/><path d="m19 11-2.11-6.657a2 2 0 0 0-2.752-1.148l-1.276.61A2 2 0 0 1 12 4H8.5a2 2 0 0 0-1.925 1.456L5 11"/><path d="M2 11h20"/><circle cx="17" cy="18" r="3"/><circle cx="7" cy="18" r="3"/></svg>
      </button>
      <button class="tab-add" id="btn-reopen-tab" style="display:none;color:var(--muted)" onclick="send('REOPEN_CLOSED_TAB')" title="Reopen Closed Tab (Ctrl+Shift+T)">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.3" stroke-linecap="round" stroke-linejoin="round"><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11"/></svg>
      </button>
      <div class="win-drag-spacer" onmousedown="send('WIN_DRAG')" ondblclick="send('WIN_MAXIMIZE')"></div>
      <div class="win-controls">
        <!-- Windows' own caption glyphs (Segoe Fluent Icons / MDL2): the same marks as every other app. -->
        <button class="win-btn" onclick="send('WIN_MINIMIZE')" title="Minimize"><span class="cap-glyph">&#xE921;</span></button>
        <button class="win-btn" id="btn-max" onclick="closeSnapFlyout(); send('WIN_MAXIMIZE')" onmouseenter="startSnapHover()" onmouseleave="cancelSnapHover()" title="Maximize"><span class="cap-glyph">&#xE922;</span></button>
        <button class="win-btn close" onclick="send('WIN_CLOSE')" title="Close"><span class="cap-glyph">&#xE8BB;</span></button>
      </div>
    </div>

    <!-- 2. Firefox-Inspired Compact Centered Address + Search Bar -->
    <div class="nav-bar">
      <div class="nav-group left">
        <!-- One panel with Bookmarks and History. -->
        <button class="tb" id="btn-library" onclick="openBookmarks('bookmarks', this)" title="Bookmarks and History"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M10 2v7.751a.25.25 0 0 0 .407.195l2.28-1.834a.5.5 0 0 1 .627 0l2.28 1.834A.25.25 0 0 0 16 9.751V2"/><path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H19a1 1 0 0 1 1 1v18a1 1 0 0 1-1 1H6.5a1 1 0 0 1 0-5H20"/></svg></button>
        <button class="tb" id="btn-back" onclick="send('BACK')" title="Back">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m12 19-7-7 7-7"/><path d="M19 12H5"/></svg>
        </button>
        <button class="tb" id="btn-forward" onclick="send('FORWARD')" title="Forward">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="m12 5 7 7-7 7"/></svg>
        </button>
        <button class="tb" id="btn-reload" onclick="send(this.classList.contains('busy') ? 'STOP' : 'RELOAD')" title="Reload (Ctrl+R)">
          <svg class="again" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/></svg>
          <svg class="stop" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>
        </button>
      </div>

      <div class="firefox-capsule">
        <button class="engine-logo-btn" id="engine-logo-btn" onclick="toggleEngineMenu(event)" title="Switch Search Engine"></button>
        <span id="not-secure" style="display:none" title="This page is not encrypted, or its certificate is wrong. Others on the way can read and change it: type no password here.">Not secure</span>
        <div class="url-box" id="url-box">
          <input id="url-input" placeholder="Search or enter address..." aria-label="Search or enter address"
                 onfocus="this.dataset.justFocused='1'; this.select();"
                 onmouseup="if(this.dataset.justFocused==='1'){ event.preventDefault(); this.dataset.justFocused='0'; }"
                 onkeydown="if(event.key==='Enter'){ event.preventDefault(); navigateFromBar(); }" />
          <div id="url-view" aria-hidden="true"></div>
        </div>
        <span class="zoom-pill" id="zoom-badge" style="display:none" onclick="send('ZOOM_RESET')" title="Click to reset zoom">100%</span>
        <button class="store-add" id="store-add" style="display:none" onclick="storeAdd()" title="Install this extension in Shunno">Add to Shunno</button>
        <button class="field-btn" id="reader-btn" style="display:none" onclick="send('READER_MODE')" title="Reader (F9)">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v16"/><path d="M16 13h2"/><path d="M16 9h2"/><path d="M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2z"/><path d="M6 13h2"/><path d="M6 9h2"/></svg>
        </button>
      </div>

      <div class="nav-group right">
        <div id="perm-offer" class="pw-offer perm-offer" style="display:none"></div>
        <div id="pw-offer" class="pw-offer" style="display:none"></div>
        <div class="ext-bar" id="ext-bar"></div>
        <!-- The bookmark button sits beside Downloads; it is filled when the page is bookmarked. -->
        <button class="tb" id="btn-bookmark" onclick="bookmarkCurrentPage()" title="Add Bookmark (Ctrl+D)">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M17 3a2 2 0 0 1 2 2v15a1 1 0 0 1-1.496.868l-4.512-2.578a2 2 0 0 0-1.984 0l-4.512 2.578A1 1 0 0 1 5 20V5a2 2 0 0 1 2-2z"/></svg>
        </button>
        <!-- Always shown; a ring shows the progress of running downloads (Safari). -->
        <button class="tb" id="btn-downloads" onclick="toggleDrawer('downloads', this)" title="Downloads (Ctrl+J)">
          <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle class="dl-track" cx="10" cy="10" r="8.2"/><circle class="dl-ring" cx="10" cy="10" r="8.2" transform="rotate(-90 10 10)"/><g transform="translate(1.6 1.6) scale(0.7)" stroke-width="2.5"><path d="M12 5v14"/><path d="m19 12-7 7-7-7"/></g></svg>
          <span class="badge" id="dl-count"></span>
        </button>
        <button class="tb" id="btn-controls" onclick="toggleDrawer('controls', this)" title="Settings and more">
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/></svg>
        </button>
      </div>
    </div>

    <!-- 3. Favorites bar (Safari: off by default; shows the Favorites folder on web pages). -->
    <div class="bookmarks-strip" id="bookmarks-strip" style="display:none"></div>
  </div>
  <!-- Vertical tabs rail (shown with body.vtabs); the tab list and the tab search button move in here. -->
  <aside id="vtab-rail" aria-label="Tabs">
    <div class="vt-head" id="vt-head">
      <button class="tb" id="vt-toggle" onclick="toggleVtabsOpen()" title="Expand tabs">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/></svg>
      </button>
    </div>
    <div id="vt-scroll">
    <div class="vt-foot" id="vt-foot">
      <button class="vt-row" onclick="openNewTab()" title="New Tab (Ctrl+T)" aria-label="New Tab">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg>
      </button>
      <button class="vt-row" onclick="send('NEW_INCOGNITO')" title="New Private Tab" aria-label="New Private Tab">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 18a2 2 0 0 0-4 0"/><path d="m19 11-2.11-6.657a2 2 0 0 0-2.752-1.148l-1.276.61A2 2 0 0 1 12 4H8.5a2 2 0 0 0-1.925 1.456L5 11"/><path d="M2 11h20"/><circle cx="17" cy="18" r="3"/><circle cx="7" cy="18" r="3"/></svg>
      </button>
    </div>
    </div>
  </aside>
  <div class="engine-menu" id="engine-menu"></div>
  <div class="snap-flyout" id="snap-flyout" onmouseenter="keepSnapOpen()" onmouseleave="scheduleSnapClose()">
    <!-- 1. 50 / 50 -->
    <div class="snap-grid" style="grid-template-columns:1fr 1fr;">
      <div class="snap-zone" onclick="applySnap(0,0,500,1000)" title="Left Half"></div>
      <div class="snap-zone" onclick="applySnap(500,0,500,1000)" title="Right Half"></div>
    </div>
    <!-- 2. 66 / 34 -->
    <div class="snap-grid" style="grid-template-columns:2fr 1fr;">
      <div class="snap-zone" onclick="applySnap(0,0,666,1000)" title="Left Two-Thirds"></div>
      <div class="snap-zone" onclick="applySnap(666,0,334,1000)" title="Right Third"></div>
    </div>
    <!-- 3. 33 / 33 / 34 -->
    <div class="snap-grid" style="grid-template-columns:1fr 1fr 1fr;">
      <div class="snap-zone" onclick="applySnap(0,0,333,1000)" title="Left Third"></div>
      <div class="snap-zone" onclick="applySnap(333,0,334,1000)" title="Center Third"></div>
      <div class="snap-zone" onclick="applySnap(667,0,333,1000)" title="Right Third"></div>
    </div>
    <!-- 4. 50 + Top/Bottom Right -->
    <div class="snap-grid" style="grid-template-columns:1fr 1fr;grid-template-rows:1fr 1fr;">
      <div class="snap-zone" style="grid-row:1/3;" onclick="applySnap(0,0,500,1000)" title="Left Half"></div>
      <div class="snap-zone" onclick="applySnap(500,0,500,500)" title="Top Right"></div>
      <div class="snap-zone" onclick="applySnap(500,500,500,500)" title="Bottom Right"></div>
    </div>
    <!-- 5. 4-Quadrant Grid -->
    <div class="snap-grid" style="grid-template-columns:1fr 1fr;grid-template-rows:1fr 1fr;">
      <div class="snap-zone" onclick="applySnap(0,0,500,500)" title="Top Left"></div>
      <div class="snap-zone" onclick="applySnap(500,0,500,500)" title="Top Right"></div>
      <div class="snap-zone" onclick="applySnap(0,500,500,500)" title="Bottom Left"></div>
      <div class="snap-zone" onclick="applySnap(500,500,500,500)" title="Bottom Right"></div>
    </div>
    <!-- 6. 25 / 50 / 25 -->
    <div class="snap-grid" style="grid-template-columns:1fr 2fr 1fr;">
      <div class="snap-zone" onclick="applySnap(0,0,250,1000)" title="Left Quarter"></div>
      <div class="snap-zone" onclick="applySnap(250,0,500,1000)" title="Center Half"></div>
      <div class="snap-zone" onclick="applySnap(750,0,250,1000)" title="Right Quarter"></div>
    </div>
  </div>
  <button class="fs-exit-pill" onclick="send('TOGGLE_FULLSCREEN')">Exit Full Screen (F11)</button>
  <div class="fs-note" id="fs-note" role="status"><b></b><span> is now full screen. Press Esc to leave.</span></div>
  <div class="palette-backdrop" id="cmd-palette" onclick="if(event.target===this) closePalette()">
    <div class="palette-box">
      <input class="palette-input" id="palette-input" placeholder="Search tabs, bookmarks, history, or actions... (Esc to close)"
             oninput="renderPaletteItems()" onkeydown="handlePaletteKey(event)" />
      <div class="palette-list" id="palette-list"></div>
    </div>
  </div>

  <!-- 4. Clean Home Page Canvas (Displayed when active tab is shunno://newtab) -->
  <div class="home-canvas" id="home-canvas">
    <div class="home-hero">
      <svg width="58" height="58" viewBox="0 0 28 28" fill="none"><rect x="0.5" y="0.5" width="27" height="27" rx="7.5" fill="url(#shunnoTile)"/><path d="M21.50 12.27A7.70 7.70 0 1 1 15.73 6.50" stroke="white" stroke-width="3.30" stroke-linecap="round" fill="none"/><circle cx="19.44" cy="8.56" r="1.98" fill="#FFC43D"/></svg>
      <div class="home-search-box">
        <svg class="gl" style="width:18px;height:18px;flex:0 0 auto;color:var(--muted)"><use href="#i-search"/></svg>
        <input class="home-search-input" id="home-search-input" placeholder="Search the web or enter website address..."
               onkeydown="if(event.key==='Enter'){ event.preventDefault(); if(this.value.trim()) send('NAV:' + this.value.trim()); }" />
      </div>
      <div class="home-favs" id="home-shortcuts-grid"></div>
    </div>
  </div>

  <!-- 5. Translucent Frosted-Glass Floating Overlay (Floats over live webpage!) -->
  <div class="overlay-backdrop" id="drawer" onpointerdown="this.__down = event.target" onclick="if(event.target===this && this.__down===this) closeDrawer()">
    <div class="floating-sheet" id="floating-sheet">
      <div class="sheet-caret"></div>
      <div class="sheet-scroll">

      <!-- Panel A: the menu -->
      <div id="panel-controls" style="display:none">
        <div class="tiles">
          <button class="tile" id="menu-speed-btn" onclick="cycleSpeed()" title="Video &amp; Audio Playback Speed"><svg class="gl"><use href="#i-speed"/></svg><span id="menu-speed-t">1.0×</span></button>
          <button class="tile" onclick="send('TRIGGER_PIP'); closeDrawer();" title="Picture in Picture"><svg class="gl"><use href="#i-pip"/></svg><span>PiP</span></button>
          <button class="tile" id="btn-split-toggle" onclick="send('TOGGLE_SPLIT_VIEW');" title="View 2 tabs side by side"><svg class="gl"><use href="#i-split"/></svg><span id="menu-split-t">Split</span></button>
          <button class="tile" onclick="closeDrawer(); send('PRINT_TO_PDF');" title="Save current page as PDF"><svg class="gl"><use href="#i-page"/></svg><span>PDF</span></button>
        </div>
        <div class="mgroup">
            <button class="mi" onclick="send('NEW_WINDOW'); closeDrawer()"><span class="ic"><svg class="gl"><use href="#i-win"/></svg></span><span class="mi-t">New Window</span><span class="mi-k">Ctrl+N</span></button>
            <button class="mi" onclick="closeDrawer(); send('LITTLE_OPEN');" title="A small quick window, from any app"><span class="ic"><svg class="gl"><use href="#i-little"/></svg></span><span class="mi-t">Little Window</span><span class="mi-k">Ctrl+Alt+N</span></button>
            <button class="mi" onclick="closeDrawer(); openPalette();"><span class="ic"><svg class="gl"><use href="#i-cmd"/></svg></span><span class="mi-t">Command Palette</span><span class="mi-k">Ctrl+K</span></button>
        </div>
        <div class="mgroup">
            <button class="mi" onclick="openBookmarks('bookmarks')"><span class="ic"><svg class="gl"><use href="#i-book"/></svg></span><span class="mi-t">Bookmarks</span><span class="mi-k">Ctrl+Shift+O</span></button>
            <button class="mi" onclick="openBookmarks('history')"><span class="ic"><svg class="gl"><use href="#i-clock"/></svg></span><span class="mi-t">History</span><span class="mi-k">Ctrl+H</span></button>
            <button class="mi" onclick="toggleDrawer('extensions', document.getElementById('btn-controls'))"><span class="ic"><svg class="gl"><use href="#i-puzzle"/></svg></span><span class="mi-t">Extensions</span></button>
        </div>
        <div class="mgroup">
            <button class="mi" id="btn-update-filters" onclick="openSettings('blocker')"><span class="ic"><svg class="gl"><use href="#i-shield"/></svg></span><span class="mi-t">Content Blocker</span><span class="mi-k"><span id="menu-blocked"></span></span></button>
            <button class="mi" id="menu-translate" onclick="translatePage()"><span class="ic"><svg class="gl"><use href="#i-lang"/></svg></span><span class="mi-t"><span id="menu-translate-t">Translate Page</span></span></button>
            <button class="mi" onclick="openSettings('site')"><span class="ic"><svg class="gl"><use href="#i-globe"/></svg></span><span class="mi-t"><span id="menu-site-t">This Site</span></span></button>
        </div>
        <div class="mgroup">
            <button class="mi" onclick="openSettings('general')"><span class="ic"><svg class="gl"><use href="#i-gear"/></svg></span><span class="mi-t">Settings</span><span class="mi-k">Ctrl+,</span></button>
            <button class="mi" id="menu-update" onclick="runUpdate()"><span class="ic"><svg class="gl"><use href="#i-down"/></svg></span><span class="mi-t"><span id="menu-update-t"></span></span></button>
        </div>
      </div>

      <!-- Panel A2: Settings (sidebar and grouped lists, as in macOS System Settings) -->
      <div id="panel-settings" style="display:none">
        <div class="st">
          <nav class="st-nav" aria-label="Settings sections">
            <button class="sn" data-s="general" onclick="openSettings('general')" title="General"><span class="ic"><svg class="gl"><use href="#i-gear"/></svg></span><span>General</span></button>
            <button class="sn" data-s="appearance" onclick="openSettings('appearance')" title="Appearance"><span class="ic"><svg class="gl"><use href="#i-brush"/></svg></span><span>Appearance</span></button>
            <button class="sn" data-s="tabs" onclick="openSettings('tabs')" title="Tabs"><span class="ic"><svg class="gl"><use href="#i-tabs"/></svg></span><span>Tabs</span></button>
            <button class="sn" data-s="privacy" onclick="openSettings('privacy')" title="Privacy"><span class="ic"><svg class="gl"><use href="#i-lock"/></svg></span><span>Privacy</span></button>
            <button class="sn" data-s="passwords" onclick="openSettings('passwords')" title="Passwords"><span class="ic"><svg class="gl"><use href="#i-key"/></svg></span><span>Passwords</span></button>
            <button class="sn" data-s="permissions" onclick="openSettings('permissions')" title="Site Permissions"><span class="ic"><svg class="gl"><use href="#i-cam"/></svg></span><span>Site Permissions</span></button>
            <button class="sn" data-s="blocker" onclick="openSettings('blocker')" title="Content Blocker"><span class="ic"><svg class="gl"><use href="#i-shield"/></svg></span><span>Content Blocker</span></button>
            <button class="sn" data-s="dns" onclick="openSettings('dns')" title="DNS"><span class="ic"><svg class="gl"><use href="#i-globe"/></svg></span><span>DNS</span></button>
            <button class="sn" data-s="downloads" onclick="openSettings('downloads')" title="Downloads"><span class="ic"><svg class="gl"><use href="#i-down"/></svg></span><span>Downloads</span></button>
            <button class="sn" data-s="search" onclick="openSettings('search')" title="Search"><span class="ic"><svg class="gl"><use href="#i-search"/></svg></span><span>Search</span></button>
            <button class="sn" data-s="site" onclick="openSettings('site')" title="This Site"><span class="ic"><svg class="gl"><use href="#i-page"/></svg></span><span>This Site</span></button>
            <button class="sn" data-s="scripts" onclick="openSettings('scripts')" title="User Scripts"><span class="ic"><svg class="gl"><use href="#i-code"/></svg></span><span>User Scripts</span></button>
            <button class="sn" data-s="keys" onclick="openSettings('keys')" title="Shortcuts"><span class="ic"><svg class="gl"><use href="#i-keys"/></svg></span><span>Shortcuts</span></button>
            <button class="sn" data-s="about" onclick="openSettings('about')" title="About"><span class="ic"><svg class="gl"><use href="#i-info"/></svg></span><span>About</span></button>
          </nav>
          <div class="st-main">
          <div class="st-bar" id="st-bar"></div>
          <div class="st-body">
            <section class="ss" id="ss-general"><h2>General</h2>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Default browser</b><i>Links from other apps open in Shunno</i></div><button class="sb" onclick="send('SET_DEFAULT_BROWSER')">Set as Default</button></div>
              </div>
              <div class="sg" id="sg-general"></div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Translate pages into</b><i>Google translates a page when you ask for it in the menu, and so learns its address</i></div><select class="select-box" id="translate-select" aria-label="Translate pages into" onchange="send('SET_TRANSLATE_TO:' + this.value)"></select></div>
              </div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Backup</b><i>Passwords, bookmarks, settings, filters and user scripts in one locked file</i></div><button class="sb" id="btn-backup" onclick="makeBackup()">Save…</button></div>
              <div class="sr"><div class="sr-t"><b>Restore a backup</b><i>Adds to what is here. Settings become those of the backup.</i></div><button class="sb" onclick="send('BACKUP_OPEN')">Restore…</button></div>
              </div>
              <div class="sfoot" id="menu-note" style="display:none"></div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Reset settings</b><i>Bookmarks, history and passwords are kept</i></div><button class="sb red" id="btn-reset-settings" onclick="askConfirm('Reset all settings?', 'Every setting returns to its default: switches, appearance, DNS, search engines, download options, site settings and zoom, and filter list choices. Bookmarks, history, passwords, cookies, downloads, extensions and home shortcuts are kept.', 'Reset').then(ok => { if (ok) send('RESET_SETTINGS'); })">Reset…</button></div>
              </div>
            </section>
            <section class="ss" id="ss-appearance"><h2>Appearance</h2>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Theme</b></div><div class="segmented" id="theme-seg" style="margin:0;width:230px"><button data-mode="system" onclick="setThemeMode('system')">System</button><button data-mode="light" onclick="setThemeMode('light')">Light</button><button data-mode="dark" onclick="setThemeMode('dark')">Dark</button></div></div>
              </div>
              <div class="sg" id="sg-appearance"></div>
              <div class="sfoot" id="force-dark-note" style="display:none">Darken all sites applies after you restart Shunno.</div>
            </section>
            <section class="ss" id="ss-tabs"><h2>Tabs</h2>
              <div class="sg" id="sg-tabs"></div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Free the memory of unused tabs after</b><i>The page loads again when you open the tab. Tabs that are pinned, playing, private or hold text you typed stay loaded.</i></div><select class="select-box" id="unload-select" aria-label="Free the memory of unused tabs after" onchange="send('SET_UNLOAD_AFTER:' + this.value)"><option value="0">Never</option><option value="30">30 minutes</option><option value="60">1 hour</option><option value="240">4 hours</option></select></div>
              <div class="sr"><div class="sr-t"><b>Close unused tabs after</b><i>Pinned, playing and private tabs stay. Reopen with Ctrl+Shift+T.</i></div><select class="select-box" id="auto-archive-select" aria-label="Close unused tabs after" onchange="send('SET_AUTO_ARCHIVE:' + this.value)"><option value="0">Never</option><option value="12">12 hours</option><option value="24">1 day</option><option value="168">7 days</option></select></div>
              </div>
            </section>
            <section class="ss" id="ss-privacy"><h2>Privacy</h2>
              <div class="sg" id="sg-privacy"></div>
              <div class="sg"><div class="sr"><div class="sr-t"><b>Cookies and cache</b><i>Everything websites have stored on this PC</i></div><button class="sb red" onclick="askConfirm('Clear cookies and cache?', 'You will be signed out of every website. Bookmarks, history and passwords stay.', 'Clear').then(ok => { if (ok) { send('CLEAR_ALL_SITE_DATA'); this.textContent = 'Cleared'; } })">Clear…</button></div></div>
            </section>
            <section class="ss" id="ss-passwords"><h2>Passwords</h2>
              <div class="sg" id="sg-passwords"></div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Import from another browser</b><i>A CSV from Chrome, Edge, Brave, Firefox, Opera, Vivaldi or Bitwarden</i></div><button class="sb" onclick="send('PW_IMPORT')">Import…</button></div>
              </div>
              <div class="sfoot" id="pw-status"></div>
              <button class="sb red" id="pw-del-csv" style="display:none;margin:-4px 12px 14px;" onclick="send('PW_DELETE_CSV')">Delete the imported CSV file</button>
              <input class="text-box" id="pw-search" placeholder="Search sites and usernames" oninput="renderPasswords(lastState)" />
              <div id="pw-list"></div>
              <div class="sfoot">Stored only on this PC, encrypted with your Windows account. Showing or copying a password asks for Windows Hello.</div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Old built-in passwords</b><i>Kept by the saver used before v2.17. Your Shunno passwords stay.</i></div><button class="sb red" onclick="askConfirm('Clear old passwords?', 'Delete passwords kept by the old built-in saver (before v2.17)? Your Shunno passwords are not affected.', 'Delete').then(ok => { if (ok) send('CLEAR_PASSWORDS'); })">Clear…</button></div>
              </div>
            </section>
            <section class="ss" id="ss-permissions"><h2>Site Permissions</h2>
              <div id="perm-list"></div>
              <div class="sfoot">Sites ask in the toolbar the first time. Your answer is kept per site. Private tabs ask every time and remember nothing. Peek asks here too; the Little Window asks in its own bar.</div>
            </section>
            <section class="ss" id="ss-blocker"><h2>Content Blocker</h2>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Filter lists</b><i id="cb-status"></i></div><button class="sb" id="cb-update" onclick="send('UPDATE_FILTERS')">Update Now</button></div>
              <div class="sr"><div class="sr-t"><b>Hide something on this page</b><i>Point at it, then click</i></div><button class="sb" onclick="startPicker()">Choose…</button></div>
              </div>
              <div class="sfoot cb-notice" id="cb-notice" style="display:none"></div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Update lists automatically</b></div><button class="switch" id="cb-auto" role="switch" aria-label="Update lists automatically" onclick="this.classList.toggle('on'); send('FILTER_AUTO:' + (this.classList.contains('on') ? 1 : 0))"><i></i></button></div>
              <div class="sr" id="cb-interval-row"><div class="sr-t"><b>Check every</b></div><select class="select-box" id="cb-interval" aria-label="Check every" onchange="send('FILTER_INTERVAL:' + this.value)"><option value="1">Day</option><option value="4">4 days</option><option value="7">Week</option><option value="14">2 weeks</option></select></div>
              </div>
              <div id="cb-lists"></div>
              <div class="sh">My rules <span id="cb-user-count"></span></div>
              <div class="sg">
              <div class="sr"><textarea class="cb-user" id="cb-user" spellcheck="false" wrap="off" aria-label="My rules"
                placeholder="One rule per line, in Adblock Plus / uBlock syntax:&#10;||ads.example.com^&#10;example.com##.promo-banner&#10;@@||cdn.example.com^$script" oninput="cbUserDirty(true)"></textarea></div>
              <div class="sr"><button class="sb" onclick="send('FILTERS_IMPORT')" title="Add rules from a .txt file">Import…</button><button class="sb" onclick="send('FILTERS_EXPORT')" title="Save my rules to a .txt file">Export…</button><span style="flex:1"></span>
                <button class="sb" id="cb-revert" onclick="send('FILTERS_USER_GET')" disabled>Revert</button><button class="sb pri" id="cb-save" onclick="cbSaveUser()" disabled>Save</button></div>
              </div>
              <div class="sfoot">Rules apply to pages loaded after saving. To switch the blocker off for one site, open the menu there and choose the site's name.</div>
            </section>
            <section class="ss" id="ss-dns"><h2>DNS</h2>
              <div class="dg" id="dns-grid"></div>
              <div class="sg" id="dns-custom-row" style="display:none"><div class="sr"><input class="text-box" id="dns-custom-input" placeholder="https://example.com/dns-query" spellcheck="false" onkeydown="if(event.key==='Enter') setCustomDns()" /><button class="sb" onclick="setCustomDns()">Use</button></div></div>
              <div class="sfoot" id="dns-error" style="display:none;color:var(--red)">Enter one https:// address.</div>
              <div class="sfoot" id="dns-pending" style="display:none;color:var(--link)">Applies after you restart Shunno.</div>
              <div class="sfoot">Pages look up addresses over an encrypted connection to the server you choose. If that server cannot be reached, pages do not load: choose System to go back. Shunno's own downloads and list updates still use Windows DNS. The engine ignores this choice on PCs managed by an organisation.</div>
            </section>
            <section class="ss" id="ss-downloads"><h2>Downloads</h2>
              <div class="sg" id="sg-downloads"></div>
              <div class="sh">Save to</div>
              <div class="sg"><div class="sr"><div class="sr-t"><b id="dl-dir-name">Downloads</b><i id="dl-dir-path"></i></div><button class="sb" id="btn-dl-dir-reset" style="display:none" onclick="send('RESET_DOWNLOAD_DIR')" title="Back to the Downloads folder of Windows">Use Default</button><button class="sb" id="btn-dl-dir" onclick="send('CHOOSE_DOWNLOAD_DIR')">Change…</button></div></div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>Connections per file</b></div><select class="select-box" id="dl-threads-select" aria-label="Connections per file" onchange="send('SET_DEFAULT_THREADS:' + this.value)"><option value="1">1</option><option value="4">4</option><option value="8">8</option><option value="16">16</option><option value="32">32</option></select></div>
              <div class="sr"><div class="sr-t"><b>Files at once</b><i>The others wait in the list</i></div><select class="select-box" id="max-conc-select" aria-label="Files at once" onchange="send('SET_MAX_CONCURRENT:' + this.value)"><option value="1">1</option><option value="2">2</option><option value="3">3</option><option value="4">4</option></select></div>
              <div class="sr"><div class="sr-t"><b>Speed limit</b></div><select class="select-box" id="speed-limit-select" aria-label="Speed limit" onchange="send('SET_SPEED_LIMIT:' + this.value)"><option value="0">None</option><option value="10485760">10 MB/s</option><option value="5242880">5 MB/s</option><option value="2097152">2 MB/s</option><option value="524288">512 KB/s</option></select></div>
              <div class="sr"><div class="sr-t"><b>When all downloads finish</b></div><select class="select-box" id="on-complete-select" aria-label="When all downloads finish" onchange="send('SET_ON_COMPLETE:' + this.value)"><option value="NONE">Do nothing</option><option value="OPEN_FOLDER">Open the folder</option><option value="EXIT_APP">Close Shunno</option></select></div>
              </div>
              <div class="sh">Tools</div>
              <div class="sg">
              <div class="sr"><div class="sr-t"><b>FFmpeg</b><i>Joins video and sound. Installs itself when a video needs it.</i></div><button class="sb" id="btn-ffmpeg-setup" onclick="send('INSTALL_FFMPEG')" title="ffmpeg.exe, SHA-256 verified">Install</button></div>
              <div class="sr"><div class="sr-t"><b>yt-dlp</b><i>YouTube and streaming sites. Installs itself when needed.</i></div><button class="sb" id="btn-ytdlp-setup" onclick="send('INSTALL_YTDLP')" title="yt-dlp.exe, SHA-256 verified">Install</button></div>
              <div class="sr"><div class="sr-t"><b>Export the list</b><i>CSV with SHA-256 checksums</i></div><button class="sb" onclick="send('EXPORT_DL_CSV')">Export</button></div>
              </div>
              <div class="sh">Join a separate video and sound link (DASH)</div>
              <div class="sg"><div class="sr"><input class="text-box" id="mux-video-input" placeholder="Video link" /><input class="text-box" id="mux-audio-input" placeholder="Sound link" /><button class="sb" onclick="startDashMux()">Merge</button></div></div>
            </section>
            <section class="ss" id="ss-search"><h2>Search</h2>
              <div class="sg" id="search-engines-list"></div>
              <div class="sg"><div class="sr"><input class="text-box" id="new-se-name" placeholder="Name" style="flex:0 1 110px;min-width:70px" /><input class="text-box" id="new-se-url" placeholder="https://example.com/?q=%s" /><button class="sb" onclick="addSearchEngine()">Add</button></div></div>
            </section>
            <section class="ss" id="ss-site"><h2><span id="site-domain-title">This Site</span></h2>
              <div class="sg" id="site-toggles-grid"></div>
              <div class="sg"><div class="sr"><div class="sr-t"><b>Filter lists</b><i id="pause-note">On for every site that has blocking on</i></div><button class="sb" id="btn-pause" onclick="send('BLOCK_PAUSE')">Pause 15 minutes</button></div></div>
              <div class="sh" id="blocked-head" style="display:none">Blocked on this page</div>
              <div class="sg" id="blocked-list" style="display:none"></div>
              <div class="sg"><div class="sr"><div class="sr-t"><b>Cookies and site data</b><i>You will be signed out of this site</i></div><button class="sb red" id="btn-clear-site-data" onclick="send('CLEAR_SITE_DATA')">Clear</button></div></div>
            </section>
            <section class="ss" id="ss-scripts"><h2>User Scripts</h2>
              <div class="sg" id="userscripts-list"></div>
              <div class="sg"><div class="sr"><div class="sr-t"><b>Scripts folder</b><i>A script runs only after you approve it</i></div><button class="sb" onclick="send('OPEN_SCRIPTS_FOLDER')">Open</button></div></div>
            </section>
            <section class="ss" id="ss-keys"><h2>Shortcuts</h2>
              <div class="sg" id="menu-keys">
              <div class="sr"><div class="sr-t"><b>New tab</b></div><kbd>Ctrl+T</kbd></div>
              <div class="sr"><div class="sr-t"><b>Close tab</b></div><kbd>Ctrl+W</kbd></div>
              <div class="sr"><div class="sr-t"><b>Reopen closed tab</b></div><kbd>Ctrl+Shift+T</kbd></div>
              <div class="sr"><div class="sr-t"><b>Next / previous tab</b></div><kbd>Ctrl+Tab / Ctrl+Shift+Tab</kbd></div>
              <div class="sr"><div class="sr-t"><b>Search tabs</b></div><kbd>Ctrl+Shift+A</kbd></div>
              <div class="sr"><div class="sr-t"><b>Address bar</b></div><kbd>Ctrl+L</kbd></div>
              <div class="sr"><div class="sr-t"><b>Find in page</b></div><kbd>Ctrl+F</kbd></div>
              <div class="sr"><div class="sr-t"><b>Reader</b></div><kbd>F9</kbd></div>
              <div class="sr"><div class="sr-t"><b>Full screen</b></div><kbd>F11</kbd></div>
              <div class="sr"><div class="sr-t"><b>Zoom</b></div><kbd>Ctrl + / − / 0</kbd></div>
              <div class="sr"><div class="sr-t"><b>Save page</b></div><kbd>Ctrl+S</kbd></div>
              <div class="sr"><div class="sr-t"><b>New window</b></div><kbd>Ctrl+N</kbd></div>
              <div class="sr"><div class="sr-t"><b>Little window</b></div><kbd>Ctrl+Alt+N</kbd></div>
              <div class="sr"><div class="sr-t"><b>Command palette</b></div><kbd>Ctrl+K</kbd></div>
              <div class="sr"><div class="sr-t"><b>History</b></div><kbd>Ctrl+H</kbd></div>
              <div class="sr"><div class="sr-t"><b>Bookmarks</b></div><kbd>Ctrl+Shift+O</kbd></div>
              <div class="sr"><div class="sr-t"><b>Bookmark this page</b></div><kbd>Ctrl+D</kbd></div>
              <div class="sr"><div class="sr-t"><b>Bookmarks bar</b></div><kbd>Ctrl+Shift+B</kbd></div>
              <div class="sr"><div class="sr-t"><b>Downloads</b></div><kbd>Ctrl+J</kbd></div>
              <div class="sr"><div class="sr-t"><b>Sleep background tabs</b></div><kbd>Ctrl+Shift+S</kbd></div>
              <div class="sr"><div class="sr-t"><b>Settings</b></div><kbd>Ctrl+,</kbd></div>
              </div>
            </section>
            <section class="ss" id="ss-about"><h2>About</h2>
              <div class="about"><div class="about-n">Shunno Browser</div><div class="meta" id="version-badge"></div></div>
              <div class="sg"><div class="sr"><div class="sr-t"><b>Updates</b><i id="update-label"></i></div><button class="sb" id="btn-update"></button></div></div>
              <div class="sg" id="sg-about"></div>
              <div class="sg"><div class="sr"><div class="sr-t"><b>Licenses</b><i>Of Shunno and of the open source parts in it</i></div><button class="sb" onclick="send('NAV_NEW_TAB:https://github.com/asanaim/ShunnoBrowser/blob/main/THIRD_PARTY_NOTICES.md'); closeDrawer();">Show</button></div></div>
            </section>
          </div>
          </div>
        </div>
      </div>

      <!-- Panel B: Find in Page -->
      <div id="panel-find" style="display:none">
        <div class="card">
          <div class="card-header">
            <span class="card-title">🔍 Find in Page</span>
            <button class="pill-btn pill-red" onclick="closeDrawer()">✕</button>
          </div>
          <div class="input-row" style="margin-bottom:0;align-items:center;">
            <input class="text-box" id="find-input" placeholder="Search text..."
                   oninput="send('FIND:' + this.value)" onkeydown="if(event.key==='Enter') send(event.shiftKey ? 'FIND_PREV' : 'FIND_NEXT')" />
            <span class="find-badge" id="find-count-badge">0 / 0</span>
            <button class="pill-btn pill-soft" onclick="send('FIND_PREV')">↑</button>
            <button class="pill-btn pill-blue" onclick="send('FIND_NEXT')">↓</button>
          </div>
        </div>
      </div>

      <!-- Panel C: Detected Media & Grabbed Page Links -->
      <div id="panel-streams" style="display:none">
        <div class="card">
          <div class="card-header">
            <span class="card-title">🎯 Detected Media &amp; Page Links</span>
            <div style="display:flex;gap:5px;">
              <button class="pill-btn pill-soft" onclick="send('GRAB_PAGE_LINKS')">↻ Rescan</button>
              <button class="pill-btn pill-red" onclick="closeDrawer()">✕</button>
            </div>
          </div>
          <div id="streams-list"></div>
        </div>
      </div>

      <!-- Panel D: Bookmarks & History -->
      <div id="panel-bookmarks" style="display:none">
        <div class="card" id="import-card" style="display:none">
          <div class="card-header">
            <span class="card-title">Import from another browser</span>
            <button class="pill-btn pill-red" onclick="document.getElementById('import-card').style.display='none'">✕</button>
          </div>
          <div style="display:flex;gap:14px;margin:2px 0 8px;font-size: 12px;">
            <label><input type="checkbox" id="imp-b" checked> Bookmarks</label>
            <label><input type="checkbox" id="imp-h" checked> History</label>
          </div>
          <div id="import-sources"></div>
          <div class="list-row">
            <div class="meta">A Shunno backup file or any list of title | address</div>
            <button class="pill-btn pill-soft" onclick="send('IMPORT_TXT_BOOKMARKS')">Import</button>
          </div>
          <div class="meta" id="import-status" style="margin-top:6px;"></div>
          <div class="meta" style="margin-top:6px;">Passwords: export them as CSV from the other browser's password settings; then use Settings, Passwords, Import….</div>
        </div>
        <!-- Safari sidebar: Bookmarks / History, search, folders that open and close. -->
        <div class="lib">
          <div class="lib-top">
            <div class="seg" id="lib-seg">
              <button data-v="bookmarks" class="on" onclick="setLibView('bookmarks')">Bookmarks</button>
              <button data-v="history" onclick="setLibView('history')">History</button>
            </div>
          </div>
          <input class="lib-search" id="lib-search" placeholder="Search" spellcheck="false" oninput="renderLibrary()">
          <div class="lib-body" id="lib-body"></div>
          <div class="lib-foot" id="lib-foot"></div>
        </div>
      </div>

      <div id="panel-extensions" style="display:none">
        <div class="sheet-head">
          <h3>Extensions</h3>
          <div style="display:flex;gap:6px;">
            <button class="text-btn" onclick="send('EXT_ADD_FILE')" title="A .crx or .zip extension file">Add File…</button>
            <button class="text-btn" onclick="send('EXT_ADD_FOLDER')" title="An unpacked extension folder with manifest.json">Add Folder…</button>
          </div>
        </div>
        <div class="ext-stores">
          <button onclick="send('NAV_NEW_TAB:https://chromewebstore.google.com/category/extensions')" title="Chrome Web Store (the store Brave uses too)">
            <span class="st-ic" style="background:linear-gradient(135deg,#34A853,#4285F4)"></span>Chrome Web Store</button>
          <button onclick="send('NAV_NEW_TAB:https://microsoftedge.microsoft.com/addons/Microsoft-Edge-Extensions-Home')" title="Microsoft Edge Add-ons">
            <span class="st-ic" style="background:linear-gradient(135deg,#0C59A4,#33C481)"></span>Edge Add-ons</button>
        </div>
        <div class="ext-notice" id="ext-notice"></div>
        <div id="ext-list"></div>
        <div class="meta" style="margin-top:8px;line-height:1.45;">
          Add a Chrome or Edge extension as a <b>.crx</b> or <b>.zip</b> file or an unpacked folder; Shunno keeps its own copy.
          From the Chrome Web Store or Edge Add-ons: open an extension's page and press <b>Add to Shunno</b> in the address bar.
          Extensions run in normal tabs, not private ones, and some that depend on Chrome only features may not work.
        </div>
      </div>

      <div id="panel-tabsearch" style="display:none">
        <input class="text-box" id="tabsearch-input" placeholder="Search tabs" autocomplete="off" oninput="renderTabSearch()" onkeydown="tabSearchKey(event)" />
        <div id="tabsearch-body" class="ts-list"></div>
      </div>

      <div id="panel-tabmenu" style="display:none"><div id="tabmenu-body"></div></div>

      <div id="panel-groupmenu" style="display:none">
        <input class="text-box" id="group-name" maxlength="30" style="width:100%;margin-bottom:8px;" placeholder="Name this group"
          oninput="groupSaveSoon()" onkeydown="if (event.key === 'Enter') { groupSaveNow(); closeDrawer(); }" />
        <div class="swatches" id="group-swatches" style="margin-bottom:6px;"></div>
        <div id="groupmenu-body"></div>
      </div>

      <div id="panel-downloads" style="display:none">
        <div class="sheet-head">
          <h3>Downloads <span class="meta" id="dl-live-speed" style="font-weight: 400;letter-spacing:0;"></span></h3>
          <div style="display:flex;gap:4px;align-items:center;">
            <button class="text-btn" onclick="send('CLEAR_FINISHED_DL')" title="Remove finished and failed items from this list. Files stay on disk.">Clear</button>
            <button class="icon-btn" onclick="triggerGrabPage()" title="Find downloadable files and videos on this page"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/></svg></button>
            <button class="icon-btn" onclick="send('OPEN_DOWNLOADS_FOLDER')" title="Open downloads folder"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg></button>
            <button class="icon-btn" id="btn-dl-settings" onclick="openSettings('downloads')" title="Download settings"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 5H3"/><path d="M12 19H3"/><path d="M14 3v4"/><path d="M16 17v4"/><path d="M21 12h-9"/><path d="M21 19h-5"/><path d="M21 5h-7"/><path d="M8 10v4"/><path d="M8 12H3"/></svg></button>
          </div>
        </div>
        <div class="card">
          <div class="input-row" style="margin-bottom:0;">
            <input class="text-box" id="dl-url-input" placeholder="Paste a link to download" onkeydown="if (event.key === 'Enter') startManualDownload();" />
            <button class="pill-btn pill-blue" onclick="startManualDownload()">Download</button>
          </div>
          <!-- Shown once a link is typed: choices for this download only. The rest is in Settings, Downloads. -->
          <div id="dl-when">
            <select class="select-box" id="dl-delay-select" aria-label="Start time">
              <option value="0">Start now</option>
              <option value="60">Start in 1 min</option>
              <option value="300">Start in 5 min</option>
              <option value="900">Start in 15 min</option>
            </select>
            <span class="meta">Batch: <code>track_[01-12].flac</code></span>
          </div>
        </div>

        <div class="segmented" id="dl-status-bar"></div>
        <div class="folder-pills" id="dl-category-bar"></div>
        <div id="duplicate-banner" class="card" style="display:none;"></div>
        <div id="downloads-list"></div>
      </div>

      </div>
    </div>
  </div>

  <div id="peek-layer">
    <div id="peek-backdrop" onclick="send('PEEK_CLOSE')" title="Close preview (Esc)"></div>
    <div id="peek-frame">
      <div id="peek-head">
        <div id="peek-url"></div>
        <button class="text-btn" onclick="send('PEEK_OPEN')" title="Keep this page as a tab">Open in New Tab</button>
        <button class="icon-btn" onclick="send('PEEK_CLOSE')" title="Close (Esc)"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg></button>
      </div>
    </div>
  </div>

<script>
  let activeDrawer = null;
  let currentSpeed = 1.0;
  const speeds = [1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 0.75];
  let knownTabIds = new Set();
  let draggedTabIdx = null;
  let activeBookmarkFolder = 'All';
  let activeDlCategory = 'All';
  let activeDlStatus = 'all';
  const DL_STATUS_GROUPS = [
    ['all', 'All', () => true],
    ['active', 'Active', d => d.status === 'DOWNLOADING' || d.status === 'QUEUED' || d.status === 'MUXING'],
    ['done', 'Done', d => d.status === 'COMPLETED'],
    ['paused', 'Paused', d => d.status === 'PAUSED'],
    ['failed', 'Failed', d => d.status === 'FAILED'],
  ];
  function setDlStatus(k) { activeDlStatus = k; renderDownloadsList(lastState); }
  function fmtEta(sec) {
    if (!isFinite(sec) || sec <= 0) return '';
    if (sec < 60) return Math.ceil(sec) + ' s left';
    if (sec < 3600) return Math.ceil(sec / 60) + ' min left';
    const h = Math.floor(sec / 3600), m = Math.round((sec % 3600) / 60);
    return h + ' h ' + m + ' min left';
  }
  function dlIconClass(cat) {
    const c = String(cat || '').toLowerCase();
    if (c.includes('video')) return 'c-video';
    if (c.includes('lossless')) return 'c-lossless';
    if (c.includes('audio')) return 'c-audio';
    if (c.includes('archive')) return 'c-archive';
    if (c.includes('program')) return 'c-program';
    if (c.includes('doc')) return 'c-doc';
    return '';
  }
  const SVG_PAUSE = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><rect x="14" y="3" width="5" height="18" rx="1"/><rect x="5" y="3" width="5" height="18" rx="1"/></svg>';
  const SVG_RESUME = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/></svg>';
  const SVG_OPEN = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></svg>';
  const SVG_REVEAL = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/></svg>';
  const SVG_LINK = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m11 6 1.5-1.5a5 5 0 0 1 8.415 3.51A5 5 0 0 1 19.5 11.5L18 13"/><path d="m13 18-1.5 1.5a5 5 0 0 1-8.415-3.51A5 5 0 0 1 4.5 12.5L6 11"/><path d="m9 15 6-6"/></svg>';
  const SVG_X = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>';

  // ---------------------------------------------------------------- Ask sheet
  // askSheet({title, message, fields:[{label, value, list}], ok, danger}) resolves to the field
  // values (array), true for a plain question, or null when cancelled. While it is open the
  // toolbar is laid out over the page (SHEET:1), so the sheet is never hidden behind the page.
  let askResolve = null;
  // Shows a sheet with the given inner HTML; askClose(value) closes it.
  function sheetOpen(inner) {
    let scrim = document.getElementById('ask-scrim');
    if (!scrim) {
      scrim = document.createElement('div');
      scrim.id = 'ask-scrim';
      scrim.addEventListener('mousedown', (e) => { if (e.target === scrim) askClose(null); });
      document.body.appendChild(scrim);
    }
    scrim.classList.remove('anchored');
    scrim.innerHTML = `<div id="ask-card" role="dialog" aria-modal="true" aria-labelledby="ask-title">${inner}</div>`;
    const card = scrim.querySelector('#ask-card');
    (card.querySelector('h3') || {}).id = 'ask-title';
    card.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); askClose(null); } });
    askResolve = () => {};
    send('SHEET:1');
    scrim.classList.add('show');
    requestAnimationFrame(() => requestAnimationFrame(() => scrim.classList.add('in')));
    return card;
  }
  function askSheet(o) {
    if (askResolve) askClose(null);
    let scrim = document.getElementById('ask-scrim');
    if (!scrim) {
      scrim = document.createElement('div');
      scrim.id = 'ask-scrim';
      scrim.addEventListener('mousedown', (e) => { if (e.target === scrim) askClose(null); });
      document.body.appendChild(scrim);
    }
    scrim.classList.remove('anchored');
    const fields = o.fields || [];
    scrim.innerHTML = `<div id="ask-card" role="dialog" aria-modal="true" aria-labelledby="ask-title"${fields.length ? '' : ' class="alert"'}>
      <h3 id="ask-title">${escapeHtml(o.title || '')}</h3>${o.message ? `<p>${escapeHtml(o.message)}</p>` : ''}
      ${fields.map((f, i) => `${f.label ? `<label for="ask-f${i}">${escapeHtml(f.label)}</label>` : ''}
        <input id="ask-f${i}"${f.secret ? ' type="password" autocomplete="off"' : ''} value="${escapeHtml(f.value || '')}" placeholder="${escapeHtml(f.placeholder || '')}"${f.list ? ` list="ask-l${i}"` : ''} spellcheck="false">
        ${f.list ? `<datalist id="ask-l${i}">${f.list.map(v => `<option value="${escapeHtml(v)}">`).join('')}</datalist>` : ''}`).join('')}
      <div class="ask-btns">${o.notice ? '' : '<button class="cancel">Cancel</button>'}<button class="ok${o.danger ? ' danger' : ''}">${escapeHtml(o.ok || 'OK')}</button></div></div>`;
    const card = scrim.querySelector('#ask-card');
    const done = () => askClose(fields.length ? fields.map((_, i) => card.querySelector('#ask-f' + i).value) : true);
    if (!o.notice) card.querySelector('.cancel').onclick = () => askClose(null);
    card.querySelector('.ok').onclick = done;
    card.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); askClose(null); }
      else if (e.key === 'Enter') { e.preventDefault(); done(); }
    });
    send('SHEET:1');
    scrim.classList.add('show');
    requestAnimationFrame(() => requestAnimationFrame(() => scrim.classList.add('in')));
    setTimeout(() => { const f = card.querySelector('input') || card.querySelector('.ok'); f.focus(); if (f.select) f.select(); }, 30);
    return new Promise(r => { askResolve = r; });
  }
  function askClose(value) {
    const scrim = document.getElementById('ask-scrim');
    const r = askResolve; askResolve = null;
    if (scrim) {
      scrim.classList.remove('in');
      setTimeout(() => { if (!askResolve) { scrim.classList.remove('show'); send('SHEET:0'); } }, 200);
    }
    if (r) r(value);
  }
  window.askText = (title, value, ok) => askSheet({ title, fields: [{ value: value || '' }], ok: ok || 'OK' }).then(v => v ? v[0] : null);
  window.askNotice = (title, message) => askSheet({ title, message, ok: 'OK', notice: true });
  window.askConfirm = (title, message, ok, danger) => askSheet({ title, message, ok: ok || 'OK', danger: danger !== false }).then(v => v === true);

  // ---------------------------------------------------------------- Backup and translation
  function makeBackup(note) {
    askSheet({ title: 'Save a backup', ok: 'Continue', message: (note ? note + ' ' : '') + 'Choose a password of at least 10 characters for the file. Write it down: nobody can open the file without it.',
      fields: [{ label: 'Password', secret: true }, { label: 'Again', secret: true }] }).then(v => {
      if (!v) return;
      if (Array.from(v[0]).length < 10) makeBackup('That password was too short.');
      else if (v[0] !== v[1]) makeBackup('The two did not match.');
      else send('BACKUP_SAVE:' + v[0]);
    });
  }
  window.__askBackupPassword = (note) => askSheet({ title: 'Restore a backup', ok: 'Restore', message: note || 'Enter the password of this backup.', fields: [{ label: 'Password', secret: true }] })
    .then(v => send(v ? 'BACKUP_RESTORE:' + v[0] : 'BACKUP_FORGET'));
  const LANGS = [['ar', 'Arabic'], ['bn', 'Bengali'], ['bg', 'Bulgarian'], ['zh-CN', 'Chinese (Simplified)'], ['zh-TW', 'Chinese (Traditional)'], ['cs', 'Czech'], ['da', 'Danish'], ['nl', 'Dutch'], ['en', 'English'], ['fi', 'Finnish'], ['fr', 'French'], ['de', 'German'], ['el', 'Greek'], ['gu', 'Gujarati'], ['he', 'Hebrew'], ['hi', 'Hindi'], ['hu', 'Hungarian'], ['id', 'Indonesian'], ['it', 'Italian'], ['ja', 'Japanese'], ['ko', 'Korean'], ['ms', 'Malay'], ['mr', 'Marathi'], ['ne', 'Nepali'], ['no', 'Norwegian'], ['fa', 'Persian'], ['pl', 'Polish'], ['pt', 'Portuguese'], ['pa', 'Punjabi'], ['ro', 'Romanian'], ['ru', 'Russian'], ['es', 'Spanish'], ['sv', 'Swedish'], ['ta', 'Tamil'], ['te', 'Telugu'], ['th', 'Thai'], ['tr', 'Turkish'], ['uk', 'Ukrainian'], ['ur', 'Urdu'], ['vi', 'Vietnamese']];
  // "Show Original" on a page that Google shows translated.
  const isTranslated = (url) => { try { const u = new URL(url); return u.hostname.endsWith('.translate.goog') || (u.hostname === 'translate.google.com' && u.pathname === '/translate'); } catch (e) { return false; } };
  function translatePage() {
    const s = lastState, tab = (s.tabs || [])[s.active_tab] || {};
    closeDrawer();
    if (isTranslated(s.active_url) || (s.global.translate_ok && !tab.incognito)) { send('TRANSLATE'); return; }
    askConfirm('Translate this page with Google?', 'Google opens the page itself, so it learns the address. A page you are signed in to appears signed out, or not at all.', 'Translate', false)
      .then(ok => { if (ok) send(tab.incognito ? 'TRANSLATE' : 'TRANSLATE:ok'); });
  }

  // ---------------------------------------------------------------- Library (sidebar popover)
  let libView = 'bookmarks';
  const libOpenFolders = new Set(['Favorites']);
  function setLibView(v) {
    libView = v;
    document.querySelectorAll('#lib-seg button').forEach(b => b.classList.toggle('on', b.dataset.v === v));
    const q = document.getElementById('lib-search'); q.value = '';
    q.placeholder = v === 'history' ? 'Search History' : 'Search Bookmarks';
    if (v === 'history') send('HISTORY_GET');
    renderLibrary();
  }
  // Toolbar updates carry only the newest pages; the open History panel asks for all of them.
  let allHistory = null;
  window.__setHistory = (list) => { allHistory = list; if (activeDrawer === 'bookmarks') renderLibrary(); };
  function openBookmarks(view, btn) {
    const open = activeDrawer === 'bookmarks';
    if (open && (btn || libView === view)) { closeDrawer(); return; }
    if (!open) toggleDrawer('bookmarks', document.getElementById('btn-library'));
    setLibView(view);
  }
  function toggleLibFolder(f) { libOpenFolders.has(f) ? libOpenFolders.delete(f) : libOpenFolders.add(f); renderLibrary(); }
  function libRow(url, title, sub, actions) {
    return `<div class="lib-row" data-k="${escapeHtml(url)}" role="button" tabindex="0" onclick="send('NAV:${encodeAttr(url)}'); closeDrawer();"
         onauxclick="if(event.button===1){ send('NAV_NEW_TAB:${encodeAttr(url)}'); }" title="${escapeHtml(url)}">
      ${siteIcon(url, title)}<div class="lib-tx"><div class="t">${escapeHtml(title || url)}</div><div class="s">${escapeHtml(sub)}</div></div>${actions || ''}</div>`;
  }
  const SVG_EDIT = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/></svg>';
  const SVG_TRASH = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg>';
  function renderLibrary() {
    const st = lastState;
    const body = document.getElementById('lib-body');
    if (!st || !body) return;
    const q = (document.getElementById('lib-search').value || '').trim().toLowerCase();
    const match = (t, u) => !q || (t || '').toLowerCase().includes(q) || (u || '').toLowerCase().includes(q);
    let html = '';
    if (libView === 'bookmarks') {
      const all = st.bookmarks || [];
      const actions = (b) => `<span class="lib-acts"><button onclick="event.stopPropagation(); editBookmarkByUrl('${encodeAttr(b.url)}')" title="Edit">${SVG_EDIT}</button>
             <button onclick="event.stopPropagation(); send('BOOKMARK_REMOVE_URL:${encodeAttr(b.url)}')" title="Remove">${SVG_TRASH}</button></span>`;
      // As Chrome's bookmarks panel: every folder is a folder row, "Bookmarks bar" first (it is
      // always there, as in Chrome), then the user's own folders.
      const folders = bmFolders().filter(f => f === FAV || all.some(b => (b.folder || FAV) === f));
      for (const f of folders) {
        const items = all.filter(b => (b.folder || FAV) === f && match(b.title, b.url));
        if (q && !items.length) continue;
        const open = q || libOpenFolders.has(f);
        html += `<div class="lib-folder ${open ? 'open' : ''}" onclick="toggleLibFolder('${encodeAttr(f)}')">
          <svg class="chev" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="m9 18 6-6-6-6"/></svg>
          <span class="fi">${f === FAV ? SVG_BAR : '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>'}</span>
          <span class="fn">${escapeHtml(folderName(f))}</span><span class="fc">${items.length}</span></div>`;
        if (open) {
          html += items.slice(0, 400).map(b => libRow(b.url, b.title, hostOf(b.url), actions(b))).join('')
            || '<div class="lib-empty">No bookmarks in this folder.</div>';
        }
      }
      if (!all.length) html = `<div class="lib-empty big">No bookmarks yet.<br>Press ★ in the address field or Ctrl+D to add the page you are on.</div>`;
      else if (!html) html = '<div class="lib-empty">No matches.</div>';
    } else {
      const items = (allHistory || st.history || []).filter(h => match(h.title, h.url));
      const day = 86400;
      const now = Date.now() / 1000;
      const start = new Date(); start.setHours(0, 0, 0, 0);
      const today = start.getTime() / 1000;
      const groups = [['Today', h => h.visited_at >= today], ['Yesterday', h => h.visited_at >= today - day && h.visited_at < today],
                      ['Earlier', h => h.visited_at < today - day]];
      for (const [label, f] of groups) {
        const g = items.filter(f).slice(0, 200);
        if (!g.length) continue;
        html += `<div class="lib-group">${label}</div>` + g.map(h => {
          const t = new Date(h.visited_at * 1000);
          const when = label === 'Earlier' ? t.toLocaleDateString() : t.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
          return libRow(h.url, h.title, hostOf(h.url) + ' \u00b7 ' + when, '');
        }).join('');
      }
      if (!html) html = `<div class="lib-empty big">${q ? 'No matches.' : 'No history yet.'}</div>`;
      void now;
    }
    if (body.dataset.h !== html) { body.dataset.h = html; body.innerHTML = html; }
    const foot = libView === 'bookmarks'
      ? `<button onclick="openImport()">Import…</button><button onclick="send('EXPORT_TXT_BOOKMARKS')" title="Saves a bookmarks text file to your downloads folder">Export</button>
         <span style="flex:1"></span><span class="lbl">Show bar</span>
         <button class="switch ${st.global.show_favorites_bar ? 'on' : ''}" role="switch" aria-checked="${!!st.global.show_favorites_bar}" aria-label="Show bookmarks bar (Ctrl+Shift+B)" title="Ctrl+Shift+B"
           onclick="this.classList.toggle('on'); send('TOGGLE_GLOBAL:favorites_bar')"><i></i></button>`
      : `<span style="flex:1"></span><button class="danger" onclick="askConfirm('Clear History?', 'This removes every page from your history.', 'Clear History').then(ok => { if (ok) send('CLEAR_HISTORY'); })">Clear History…</button>`;
    const fe = document.getElementById('lib-foot');
    if (fe.dataset.h !== foot) { fe.dataset.h = foot; fe.innerHTML = foot; }
  }

  // ---------------------------------------------------------------- Bookmarks (Safari model)
  // Favorites is the folder the Favorites bar and the New Tab page show; other folders are kept in
  // the sidebar. One sheet adds and edits a bookmark: folder, title, and (when editing) address.
  // Stored as "Favorites" (older data keeps working); shown with Chrome's name.
  const FAV = 'Favorites';
  const folderName = (f) => f === FAV ? 'Bookmarks bar' : f;
  const SVG_BAR = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/></svg>';
  function bmFolders() {
    const set = new Set([FAV]);
    ((lastState && lastState.bookmarks) || []).forEach(b => set.add(b.folder || FAV));
    return Array.from(set);
  }
  function siteIcon(url, title, cls) {
    let host = '';
    try { host = new URL(url).hostname.replace(/^www\./, ''); } catch (e) {}
    const letter = (Array.from((title || host || '?').trim())[0] || '?').toUpperCase();
    let h = 0;
    for (const c of host || title || '?') h = (h * 31 + c.charCodeAt(0)) >>> 0;
    return `<span class="${cls || 'site-ic'}" data-l="${escapeHtml(letter)}" aria-hidden="true" style="background:hsl(${h % 360},52%,50%)"></span>`;
  }
  function hostOf(url) { try { return new URL(url).hostname.replace(/^www\./, ''); } catch (e) { return url; } }
  function bookmarkCurrentPage() {
    const st = lastState || {};
    const url = st.active_url || '';
    if (!/^(https?:|file:)/.test(url)) return;
    const existing = (st.bookmarks || []).find(b => b.url === url);
    const tab = (st.tabs || [])[st.active_tab] || {};
    bookmarkSheet(existing ? { orig: url, url, title: existing.title, folder: existing.folder || FAV, edit: true }
                           : { orig: '', url, title: tab.title || hostOf(url), folder: FAV, edit: false });
  }
  // o: {orig, url, title, folder, edit, askUrl}
  function bookmarkSheet(o) {
    if (askResolve) askClose(null);
    const showUrl = o.edit || o.askUrl;
    const folders = bmFolders();
    if (o.folder && !folders.includes(o.folder)) folders.push(o.folder);
    const card = sheetOpen(`
      <h3>${o.edit ? 'Edit Bookmark' : (o.askUrl ? 'Add Shortcut' : 'Add Bookmark')}</h3>
      ${o.askUrl ? '' : `<label for="bm-folder">${o.edit ? 'Folder' : 'Add this page to'}</label>
      <select id="bm-folder">${folders.map(f => `<option value="${escapeHtml(f)}"${f === o.folder ? ' selected' : ''}>${escapeHtml(folderName(f))}</option>`).join('')}
        <option value="__new">New Folder…</option></select>
      <input id="bm-newfolder" placeholder="Folder name" style="display:none;margin-top:6px" spellcheck="false">`}
      <label for="bm-title">Title</label>
      <input id="bm-title" value="${escapeHtml(o.title || '')}" spellcheck="false">
      ${showUrl ? `<label for="bm-url">Address</label><input id="bm-url" value="${escapeHtml(o.url || '')}" placeholder="example.com" spellcheck="false">` : ''}
      <div class="ask-btns">${o.edit ? '<button class="rm">Remove</button><span style="flex:1"></span>' : ''}<button class="cancel">Cancel</button><button class="ok">${o.edit ? 'Done' : 'Add'}</button></div>`);
    // Always a popover hanging from the toolbar, as in Safari: under the bookmark button when it is
    // shown, otherwise under the right end of the address field (New Tab page, narrow window).
    // Same anchor for Add, Edit (also from the sidebar) and Add to Favorites.
    const bmBtn = document.getElementById('btn-bookmark');
    const urlEl = document.getElementById('url-input');
    const anchorEl = (bmBtn && bmBtn.offsetParent !== null) ? bmBtn : (urlEl && urlEl.parentElement);
    if (anchorEl) {
      const scrimEl = document.getElementById('ask-scrim');
      scrimEl.classList.add('anchored');
      const r = anchorEl.getBoundingClientRect(), w = Math.min(340, window.innerWidth - 32);
      const left = Math.max(12, Math.min(Math.round(r.right - w + 4), window.innerWidth - w - 12));
      card.style.left = left + 'px';
      card.style.top = Math.round(r.bottom + 10) + 'px';
      const caretTarget = anchorEl === bmBtn ? r.left + r.width / 2 : r.right - 24;
      const caret = Math.max(14, Math.min(w - 28, Math.round(caretTarget - left - 6)));
      card.style.setProperty('--caret-left', caret + 'px');
      card.style.setProperty('--caret-x', (caret + 6) + 'px');
    }
    const sel = card.querySelector('#bm-folder');
    const nf = card.querySelector('#bm-newfolder');
    if (sel) sel.onchange = () => { nf.style.display = sel.value === '__new' ? '' : 'none'; if (sel.value === '__new') nf.focus(); };
    const done = () => {
      let folder = o.askUrl ? FAV : sel.value;
      if (folder === '__new') folder = nf.value.trim();
      if (!folder) { nf.focus(); return; }
      let url = showUrl ? card.querySelector('#bm-url').value.trim() : o.url;
      if (url && !/^(https?:|file:)/i.test(url)) url = 'https://' + url;
      const title = card.querySelector('#bm-title').value.trim();
      if (!url) { card.querySelector('#bm-url').focus(); return; }
      send('BOOKMARK_SAVE:' + JSON.stringify({ orig_url: o.orig || '', url, title, folder }));
      askClose(true);
    };
    card.querySelector('.ok').onclick = done;
    card.querySelector('.cancel').onclick = () => askClose(null);
    const rm = card.querySelector('.rm');
    if (rm) rm.onclick = () => { send('BOOKMARK_REMOVE_URL:' + o.orig); askClose(true); };
    card.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.tagName === 'INPUT') { e.preventDefault(); done(); } });
    setTimeout(() => { const f = card.querySelector(o.askUrl ? '#bm-title' : '#bm-title'); f.focus(); f.select(); }, 30);
  }
  // Kept for older callers (menu, palette).
  function promptSaveBookmarkWithFolder() { bookmarkCurrentPage(); }
  function promptAddFavorite() { shortcutSheet(-1); }
  // New Tab shortcut: add (idx -1) or edit. Saved to the shortcut list, never to bookmarks.
  function shortcutSheet(idx) {
    if (askResolve) askClose(null);
    const list = (lastState && lastState.global && lastState.global.quick_shortcuts) || [];
    const sc = idx >= 0 ? list[idx] : null;
    if (idx >= 0 && !sc) return;
    const card = sheetOpen(`
      <h3>${sc ? 'Edit Shortcut' : 'Add Shortcut'}</h3>
      <label for="sc-title">Name</label><input id="sc-title" value="${escapeHtml(sc ? sc.title : '')}" spellcheck="false">
      <label for="sc-url">Address</label><input id="sc-url" value="${escapeHtml(sc ? sc.url : '')}" placeholder="example.com" spellcheck="false">
      <div class="ask-btns">${sc ? '<button class="rm">Remove</button><span style="flex:1"></span>' : ''}<button class="cancel">Cancel</button><button class="ok">${sc ? 'Done' : 'Add'}</button></div>`);
    const done = () => {
      const url = card.querySelector('#sc-url').value.trim();
      if (!url) { card.querySelector('#sc-url').focus(); return; }
      send('SHORTCUT_SAVE:' + JSON.stringify({ idx, title: card.querySelector('#sc-title').value.trim(), url }));
      askClose(true);
    };
    card.querySelector('.ok').onclick = done;
    card.querySelector('.cancel').onclick = () => askClose(null);
    const rm = card.querySelector('.rm');
    if (rm) rm.onclick = () => { send('DEL_SHORTCUT:' + idx); askClose(true); };
    card.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.tagName === 'INPUT') { e.preventDefault(); done(); } });
    setTimeout(() => { const f = card.querySelector(sc ? '#sc-title' : '#sc-url'); f.focus(); f.select(); }, 30);
  }
  function editBookmarkByUrl(url) {
    const b = ((lastState && lastState.bookmarks) || []).find(x => x.url === url);
    if (b) bookmarkSheet({ orig: b.url, url: b.url, title: b.title, folder: b.folder || FAV, edit: true });
  }

  let snapHoverTimer = null;
  let snapCloseTimer = null;
  // Windows 11: hovering Maximize opens the system's own Snap Layouts flyout (same as every other app).
  // Windows 10 (no Snap Layouts) and background windows use Shunno's flyout.
  let snapNative = false;
  function startSnapHover() {
    if (snapNative) return; // Windows shows Snap Layouts itself over the native button.
    keepSnapOpen();
    if (snapHoverTimer) clearTimeout(snapHoverTimer);
    snapHoverTimer = setTimeout(() => {
      const el = document.getElementById('snap-flyout');
      if (el && !el.classList.contains('open')) {
        el.classList.add('open');
        send('ENGINE_MENU:1');
      }
    }, 600);
  }
  function keepSnapOpen() {
    if (snapCloseTimer) { clearTimeout(snapCloseTimer); snapCloseTimer = null; }
  }
  function scheduleSnapClose() {
    if (snapHoverTimer) { clearTimeout(snapHoverTimer); snapHoverTimer = null; }
    snapCloseTimer = setTimeout(closeSnapFlyout, 180);
  }
  function closeSnapFlyout() {
    if (snapHoverTimer) { clearTimeout(snapHoverTimer); snapHoverTimer = null; }
    if (snapCloseTimer) { clearTimeout(snapCloseTimer); snapCloseTimer = null; }
    const el = document.getElementById('snap-flyout');
    if (el && el.classList.contains('open')) {
      el.classList.remove('open');
      send('ENGINE_MENU:0');
    }
  }
  // Tell the window where the maximize button is and how to paint it (physical px, opaque colours).
  function parseRgba(c) {
    c = c || '';
    // color-mix() resolves to "color(srgb r g b / a)" with 0..1 channels.
    let m = c.match(/color\(srgb\s+([^)]+)\)/);
    if (m) {
      const [rgb, a] = m[1].split('/');
      const p = rgb.trim().split(/\s+/).map(v => parseFloat(v) * 255);
      return [p[0], p[1], p[2], a !== undefined ? parseFloat(a) : 1];
    }
    m = c.match(/rgba?\(([^)]+)\)/);
    if (!m) return null;
    const p = m[1].split(',').map(v => parseFloat(v));
    return [p[0], p[1], p[2], p.length > 3 ? p[3] : 1];
  }
  function over(top, base) { const a = top[3]; return [0, 1, 2].map(i => top[i] * a + base[i] * (1 - a)); }
  function hex(c) { return '#' + c.map(v => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join(''); }
  let lastMaxBtn = '';
  let lastMaxCols = null;
  // Colours of the native maximize button, as painted: [bg, fg, hover] (RGB arrays).
  function maxButtonColors() {
    const b = document.getElementById('btn-max');
    if (!b) return null;
    const chain = [];
    for (let el = b.parentElement; el; el = el.parentElement) chain.push(el);
    let col = document.body.classList.contains('dark') ? [0x1C, 0x1C, 0x1E] : [255, 255, 255];
    for (const el of chain.reverse()) {
      const c = parseRgba(getComputedStyle(el).backgroundColor);
      if (c && c[3] > 0) col = over(c, col);
    }
    const fg = parseRgba(getComputedStyle(b).color) || [0, 0, 0, 1];
    return [col, over(fg, col), over([128, 128, 128, 0.18], col)];
  }
  // During a theme cross-fade the native button is not part of the page snapshot, so it is
  // faded by hand on the same curve; ordinary reports wait until the fade ends.
  let maxBtnFade = null;
  function reportMaxButton() {
    if (!snapNative || maxBtnFade) return;
    sendMaxButton(maxButtonColors());
  }
  function sendMaxButton(cols0, fadeMs) {
    const b = document.getElementById('btn-max');
    if (!b || !cols0) return;
    const cols = cols0.map(c => c.map(v => v * (1 - windowDim)));
    const r = b.getBoundingClientRect();
    const d = window.devicePixelRatio || 1;
    const msg = `MAXBTN:${r.left * d}|${r.top * d}|${r.width * d}|${r.height * d}|${hex(cols[0])}|${hex(cols[1])}|${hex(cols[2])}|${7 * d}|${10 * d}`;
    lastMaxCols = cols0;
    if (msg !== lastMaxBtn) { lastMaxBtn = msg; send(fadeMs ? msg + '|' + fadeMs : msg); }
  }
  // The native button is not part of the page snapshot, so it is faded by hand. A timer run by the
  // window drifted from the page's own animation whenever the page started late (many tabs open):
  // the button reached its new colour while the toolbar was still the old one. So the fade is
  // stepped here, once per frame, from the page's own frame clock, on the same curve.
  function easeFluid(x) {
    const bz = (t, a, b) => 3 * a * t * (1 - t) * (1 - t) + 3 * b * t * t * (1 - t) + t * t * t;
    let lo = 0, hi = 1, t = x;
    for (let i = 0; i < 24; i++) { t = (lo + hi) / 2; if (bz(t, 0.32, 0) < x) lo = t; else hi = t; }
    return bz(t, 0.72, 1);
  }
  function fadeMaxButton(from, to, ms) {
    if (!snapNative || !to) { maxBtnFade = null; reportMaxButton(); return; }
    const id = {};
    maxBtnFade = id;
    if (!from) from = to;
    let t0 = 0;
    const step = (now) => {
      if (maxBtnFade !== id) return;
      if (!t0) t0 = now;
      const p = Math.min(1, (now - t0) / ms), k = easeFluid(p);
      sendMaxButton(to.map((c, i) => c.map((v, j) => from[i][j] + (v - from[i][j]) * k)));
      if (p < 1) requestAnimationFrame(step);
      else { maxBtnFade = null; reportMaxButton(); }
    };
    requestAnimationFrame(step);
    setTimeout(() => { if (maxBtnFade === id) { maxBtnFade = null; reportMaxButton(); } }, ms + 400);
  }
  window.addEventListener('resize', () => requestAnimationFrame(reportMaxButton));
  // Windows draws the maximize button and the window's edge, so the layer that dims the page behind
  // Settings and dialogs does not reach them. They are told how dark it is while it fades.
  let windowDim = 0, dimUntil = 0, dimSent = 0;
  function readDim() {
    let k = 1;
    ['drawer', 'peek-backdrop', 'ask-scrim', 'cmd-palette'].forEach(id => {
      const el = document.getElementById(id);
      if (!el || !el.offsetWidth) return;
      const cs = getComputedStyle(el), m = /^rgba\((?:[^,]+,){3} *([\d.]+)\)$/.exec(cs.backgroundColor);
      if (m) k *= 1 - m[1] * cs.opacity;
    });
    return 1 - k;
  }
  function followDim() {
    const step = () => {
      const more = performance.now() < dimUntil, d = readDim();
      if (d !== windowDim) { windowDim = d; if (!maxBtnFade) reportMaxButton(); }
      // The edge is redrawn as a whole: in steps of 3 percent while it fades, exact at the end.
      const v = Math.round((more ? Math.round(d / 0.03) * 0.03 : d) * 255);
      if (v !== dimSent) { dimSent = v; send('DIM:' + v); }
      if (more) requestAnimationFrame(step); else dimUntil = 0;
    };
    const idle = !dimUntil;
    dimUntil = performance.now() + 420;
    if (idle) requestAnimationFrame(step);
  }
  document.addEventListener('DOMContentLoaded', () => {
    const seen = new WeakSet(), mo = new MutationObserver(() => { watch(); followDim(); });
    const watch = () => ['drawer', 'floating-sheet', 'peek-layer', 'ask-scrim', 'cmd-palette'].forEach(id => {
      const el = document.getElementById(id);
      if (el && !seen.has(el)) { seen.add(el); mo.observe(el, { attributes: true, attributeFilter: ['class'] }); }
    });
    watch();
    mo.observe(document.body, { childList: true });
  });
  function cancelSnapHover() {
    scheduleSnapClose();
  }
  function applySnap(x, y, w, h) {
    closeSnapFlyout();
    send(`SNAP_WIN:${x}|${y}|${w}|${h}`);
  }

  function send(msg) {
    if (window.ipc) window.ipc.postMessage(msg);
  }

  // ---------------------------------------------------------------- Motion (Apple style)
  // Lists are re-rendered as HTML, so rows would jump. Rows carry a stable key (data-k): after each
  // render, a row that moved glides from its old place, a new row grows in, and a progress bar
  // continues from where it was. Same curve as the tabs; nothing moves with reduced motion.
  const MOTION_EASE = 'cubic-bezier(0.32, 0.72, 0, 1)';
  const reduceMotion = () => !!(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
  const MOTION_LISTS = ['#lib-body', '#downloads-list', '#perm-list', '#pw-list', '#cb-lists', '#ext-list',
    '#bookmarks-strip', '#home-shortcuts-grid', '#streams-list'];
  const motionState = new WeakMap(); // container -> Map(key -> {x, y, bar})
  function motionSnapshot(box) {
    const m = new Map();
    if (!box.offsetParent) return m; // hidden: nothing to animate from
    const b = box.getBoundingClientRect();
    box.querySelectorAll('[data-k]').forEach(el => {
      const r = el.getBoundingClientRect();
      const bar = el.querySelector('.dl-bar > i');
      m.set(el.dataset.k, { x: r.left - b.left + box.scrollLeft, y: r.top - b.top + box.scrollTop, bar: bar ? bar.style.width : null });
    });
    return m;
  }
  function motionPlay(box) {
    const before = motionState.get(box);
    const after = motionSnapshot(box);
    motionState.set(box, after);
    if (!before || !before.size || !after.size || reduceMotion()) return;
    let entering = 0;
    box.querySelectorAll('[data-k]').forEach(el => {
      const was = before.get(el.dataset.k), now = after.get(el.dataset.k);
      if (!now) return;
      if (!was) {
        el.animate([{ opacity: 0, transform: 'translateY(-6px) scale(0.97)' }, { opacity: 1, transform: 'none' }],
          { duration: 300, easing: MOTION_EASE, delay: Math.min(entering++, 8) * 22, fill: 'backwards' });
        return;
      }
      const dx = was.x - now.x, dy = was.y - now.y;
      if (Math.abs(dx) > 0.5 || Math.abs(dy) > 0.5) {
        el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration: 320, easing: MOTION_EASE });
      }
      const bar = el.querySelector('.dl-bar > i');
      if (bar && was.bar && was.bar !== bar.style.width) {
        bar.animate([{ width: was.bar }, { width: bar.style.width }], { duration: 420, easing: MOTION_EASE });
      }
    });
  }
  (function motionWatch() {
    const start = () => {
      MOTION_LISTS.forEach(sel => {
        const box = document.querySelector(sel);
        if (!box || !window.MutationObserver) return;
        motionState.set(box, motionSnapshot(box));
        // Runs after the new HTML is in place and before it is painted.
        new MutationObserver(() => motionPlay(box)).observe(box, { childList: true, subtree: false });
      });
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
  })();
  // A panel opening inside the popover, or a group of items appearing: a short cascade.
  function motionCascade(items, opts) {
    if (reduceMotion()) return;
    Array.from(items).slice(0, 24).forEach((el, i) => {
      el.animate([{ opacity: 0, transform: (opts && opts.from) || 'translateY(6px) scale(0.98)' }, { opacity: 1, transform: 'none' }],
        { duration: (opts && opts.duration) || 320, easing: MOTION_EASE, delay: i * ((opts && opts.step) || 18), fill: 'backwards' });
    });
  }

  let addressShown = null;
  window.__fsNote = (site) => {
    const note = document.getElementById('fs-note');
    note.querySelector('b').textContent = site || 'This page';
    note.classList.add('on');
    document.body.classList.add('fullscreen');
  };

  function drawAddress(url, site) {
    const input = document.getElementById('url-input');
    // The caret stays in the field when the user clicks into the page: what was typed waits there
    // until the page's address changes.
    const typing = document.activeElement === input;
    if (!typing || (!document.hasFocus() && url !== addressShown)) input.value = url;
    addressShown = url;
    const view = document.getElementById('url-view');
    if (view.dataset.url === url) return;
    view.dataset.url = url;
    let u = null;
    try { u = new URL(url); } catch (e) {}
    const web = !!u && /^https?:$/.test(u.protocol) && !!site && u.hostname.endsWith(site);
    document.getElementById('url-box').classList.toggle('view', web);
    if (!web) { view.textContent = ''; return; }
    // Behind "//" and a user name, if there is one ("https://bank.com@some-site.example/").
    const from = url.indexOf('//') + 2, rest = url.slice(from).search(/[/?#]/);
    const authority = rest < 0 ? url.slice(from) : url.slice(from, from + rest);
    const end = from + authority.lastIndexOf('@') + 1 + u.hostname.length;
    view.replaceChildren(...[['span', url.slice(0, end - site.length)], ['b', url.slice(end - site.length, end)], ['span', url.slice(end)]]
      .map(([tag, text]) => { const e = document.createElement(tag); e.textContent = text; return e; }));
  }

  function navigateFromBar() {
    const input = document.getElementById('url-input');
    const val = input.value.trim();
    if (!val) return;
    input.blur();
    if (activeDrawer) closeDrawer();
    send('NAV:' + val);
  }

  function triggerGrabPage() {
    toggleDrawer('streams');
    send('GRAB_PAGE_LINKS');
  }

  function openDrawer(name) {
    if (activeDrawer === name) return;
    toggleDrawer(name);
  }

  let drawerCloseTimer = null;
  let drawerAnchor = null;

  function defaultAnchorFor(name) {
    if (name === 'tabsearch') return document.getElementById('btn-tabsearch');
    return document.getElementById(name === 'downloads' ? 'btn-downloads' : name === 'bookmarks' ? 'btn-library' : 'btn-controls');
  }

  // Where Settings was moved to (kept until Shunno closes); null: centred.
  const SETTINGS_EDGE = 8, SETTINGS_TOP = 42;
  let settingsAt = null;
  // It moves by its title bar and the empty part of its sidebar; a double-click centres it again.
  (function settingsMove() {
    const panel = document.getElementById('panel-settings');
    const handle = e => e.target.id === 'st-bar' || (e.target.classList.contains('st-nav') && e.offsetX < e.target.clientWidth);
    panel.addEventListener('pointerdown', e => {
      if (e.button !== 0 || !handle(e)) return;
      const sheet = document.getElementById('floating-sheet');
      const r = { x: sheet.offsetLeft, y: sheet.offsetTop }, x0 = e.clientX, y0 = e.clientY, grip = e.target;
      let frame = 0;
      const move = m => {
        settingsAt = { x: r.x + m.clientX - x0, y: r.y + m.clientY - y0 };
        if (!frame) frame = requestAnimationFrame(() => { frame = 0; if (activeDrawer === 'settings') positionSheet(); });
      };
      const end = () => {
        grip.removeEventListener('pointermove', move);
        // Continue from where it stopped, not from beyond the edge it was pulled past.
        if (settingsAt && activeDrawer === 'settings') { positionSheet(); settingsAt = { x: sheet.offsetLeft, y: sheet.offsetTop }; }
      };
      grip.setPointerCapture(e.pointerId);
      grip.addEventListener('pointermove', move);
      grip.addEventListener('lostpointercapture', end, { once: true });
    });
    panel.addEventListener('dblclick', e => { if (handle(e)) { settingsAt = null; positionSheet(); } });
  })();

  // Place the popover under its anchor; the caret points at the anchor's centre.
  function positionSheet() {
    const sheet = document.getElementById('floating-sheet');
    const anchor = (drawerAnchor && drawerAnchor.isConnected) ? drawerAnchor : defaultAnchorFor(activeDrawer);
    if (!sheet || !anchor) return;
    const r = anchor.getBoundingClientRect();
    const vw = window.innerWidth, vh = window.innerHeight;
    const w = Math.min(sheet.offsetWidth || 430, vw - 24);
    // Settings is a window of its own: centred, then wherever it was moved to.
    if (activeDrawer === 'settings') {
      sheet.classList.remove('from-side');
      const h = sheet.offsetHeight;
      const at = settingsAt || { x: (vw - w) / 2, y: (vh - h) / 2.6 };
      // Whole inside the browser window, and below the tab strip: Windows draws its maximize button there.
      sheet.style.left = Math.round(Math.max(SETTINGS_EDGE, Math.min(at.x, vw - w - SETTINGS_EDGE))) + 'px';
      sheet.style.top = Math.round(Math.max(SETTINGS_TOP, Math.min(at.y, vh - h - SETTINGS_EDGE))) + 'px';
      sheet.style.maxHeight = '';
      sheet.style.transformOrigin = '50% 30%';
      return;
    }
    const isMenu = activeDrawer === 'tabmenu' || activeDrawer === 'groupmenu';
    // Opened from the vertical tab rail: beside the rail, level with what was clicked.
    const rail = document.getElementById('vtab-rail');
    const fromSide = vtOn && !!rail && rail.contains(anchor);
    sheet.classList.toggle('from-side', fromSide);
    if (fromSide) {
      const sl = Math.round(rail.getBoundingClientRect().right + 8);
      const sh = sheet.offsetHeight || 300;
      const st = Math.max(12, Math.min(Math.round(r.top - 6), vh - Math.min(sh, vh - 24) - 12));
      sheet.style.left = Math.max(12, Math.min(sl, vw - w - 12)) + 'px';
      sheet.style.top = st + 'px';
      sheet.style.maxHeight = Math.max(160, vh - st - 14) + 'px';
      sheet.style.transformOrigin = '0 ' + Math.max(0, Math.round(r.top + r.height / 2 - st)) + 'px';
      return;
    }
    let left = isMenu ? Math.round(r.left - 4) : Math.round(r.right - w + 4);
    left = Math.max(12, Math.min(left, vw - w - 12));
    const top = Math.round(r.bottom + 10);
    sheet.style.left = left + 'px';
    sheet.style.top = top + 'px';
    sheet.style.maxHeight = Math.max(160, vh - top - 14) + 'px';
    const caretLeft = Math.max(14, Math.min(w - 28, Math.round(r.left + r.width / 2 - left - 7)));
    sheet.style.setProperty('--caret-left', caretLeft + 'px');
    sheet.style.transformOrigin = (caretLeft + 7) + 'px 0';
  }
  window.addEventListener('resize', () => { if (activeDrawer) positionSheet(); });

  function toggleDrawer(name, anchorEl) {
    if (activeDrawer === name) {
      closeDrawer();
      return;
    }
    const drawer = document.getElementById('drawer');
    const sheet = document.getElementById('floating-sheet');
    if (drawerCloseTimer) { clearTimeout(drawerCloseTimer); drawerCloseTimer = null; }
    sheet.classList.remove('closing');
    const ev = window.event;
    const clicked = anchorEl || (ev && ev.currentTarget && ev.currentTarget.getBoundingClientRect ? ev.currentTarget : null);
    // Only anchor to toolbar elements; buttons inside the sheet keep the current anchor.
    if (clicked && !sheet.contains(clicked)) drawerAnchor = clicked;
    else if (!activeDrawer) drawerAnchor = defaultAnchorFor(name);
    document.querySelectorAll('.tb.open').forEach(b => b.classList.remove('open'));
    if (drawerAnchor && drawerAnchor.classList.contains('tb')) drawerAnchor.classList.add('open');
    const switching = !!activeDrawer && drawer.classList.contains('open');
    const oldH = switching ? sheet.getBoundingClientRect().height : 0;
    const newPanel = activeDrawer !== name;
    activeDrawer = name;
    if (name === 'bookmarks') renderLibrary();
    if (name === 'downloads' && newPanel) {
      // Nothing to glide from: the rows on screen last time are stale.
      motionState.set(document.getElementById('downloads-list'), new Map());
      renderDownloadsList(lastState);
    }
    if (name === 'tabsearch') openTabSearch();

    sheet.dataset.panel = name;

    ['controls', 'settings', 'find', 'tabsearch', 'streams', 'bookmarks', 'downloads', 'tabmenu', 'groupmenu', 'extensions'].forEach(p => {
      document.getElementById('panel-' + p).style.display = (p === name) ? 'block' : 'none';
    });

    drawer.classList.toggle('dim', name === 'settings');
    drawer.classList.add('open');
    // A panel opens at its top, not where the previous panel was scrolled to (set once shown:
    // a hidden element keeps no scroll position).
    if (newPanel) { const sc = sheet.querySelector('.sheet-scroll'); if (sc) { void sc.scrollHeight; sc.scrollTop = 0; } }
    positionSheet();
    refreshScrollEdges();
    // Settings is not a popover that resizes: it opens as a window from wherever it was asked for.
    if (switching && name !== 'settings' && !reduceMotion()) {
      // Moving between panels in an open popover: it resizes smoothly and the new panel slides in.
      const newH = sheet.getBoundingClientRect().height;
      if (Math.abs(newH - oldH) > 1) {
        sheet.style.overflow = 'hidden';
        const a = sheet.animate([{ height: oldH + 'px' }, { height: newH + 'px' }], { duration: 300, easing: MOTION_EASE });
        a.onfinish = a.oncancel = () => { sheet.style.overflow = ''; };
      }
      const panel = document.getElementById('panel-' + name);
      if (panel) motionCascade(panel.children, { from: 'translateX(12px)', step: 14, duration: 300 });
    } else {
      sheet.style.animation = 'none';
      void sheet.offsetWidth;
      sheet.style.animation = '';
    }
    send('DRAWER_OPEN:' + name);
  }

  // Settings: one section at a time, chosen in the sidebar.
  function openSettings(section) {
    const was = activeDrawer === 'settings' ? document.querySelector('.ss.on') : null;
    if (!was) toggleDrawer('settings', document.getElementById('btn-controls'));
    if (section === 'blocker' && !(was && was.id === 'ss-blocker')) { cbUserDirty(false); send('FILTERS_USER_GET'); if (lastState) renderBlocker(lastState); }
    const now = document.getElementById('ss-' + section);
    if (was && was !== now) {
      const down = !!(was.compareDocumentPosition(now) & Node.DOCUMENT_POSITION_FOLLOWING);
      motionCascade(now.children, { from: 'translateY(' + (down ? 14 : -14) + 'px)', step: 16, duration: 280 });
    }
    document.querySelectorAll('.ss').forEach(x => x.classList.toggle('on', x.id === 'ss-' + section));
    document.querySelectorAll('.sn').forEach(x => { const on = x.dataset.s === section; x.classList.toggle('on', on); x.setAttribute('aria-current', on ? 'page' : 'false'); });
    document.getElementById('st-bar').textContent = now.querySelector('h2').textContent;
    const body = document.querySelector('.st-body');
    if (body) body.scrollTop = 0;
    refreshScrollEdges();
  }
  // Rows of switches. Built once; later states only flip the switches, so their animation is not cut off.
  function switchRows(id, cmd, items) {
    const box = document.getElementById(id);
    const key = items.map(x => x[0]).join();
    if (box.dataset.k !== key) {
      box.dataset.k = key;
      box.innerHTML = items.map(([k, t, d]) => `<div class="sr"><div class="sr-t"><b>${t}</b>${d ? `<i>${d}</i>` : ''}</div><button class="switch" role="switch" data-key="${k}" aria-label="${t}" onclick="this.classList.toggle('on'); send('${cmd}:${k}')"><i></i></button></div>`).join('');
    }
    items.forEach(([k, , , v]) => {
      const b = box.querySelector(`[data-key="${k}"]`);
      b.classList.toggle('on', !!v);
      b.setAttribute('aria-checked', v ? 'true' : 'false');
    });
  }
  const DNS_CHOICES = [['system', 'System', 'Follows Windows'], ['cloudflare', 'Cloudflare', '1.1.1.1'], ['google', 'Google', '8.8.8.8'], ['quad9', 'Quad9', 'Blocks harmful sites'],
    ['adguard', 'AdGuard', 'Blocks ads'], ['opendns', 'OpenDNS', 'Cisco'], ['cleanbrowsing', 'CleanBrowsing', 'Family filter'], ['custom', 'Custom', 'Your own server']];
  let dnsCustomOpen = false;
  function pickDns(id) {
    dnsCustomOpen = id === 'custom';
    document.getElementById('dns-error').style.display = 'none';
    if (id === 'custom') {
      renderDns(lastState);
      document.getElementById('dns-custom-input').focus();
    } else send('SET_DNS:' + id);
  }
  function setCustomDns() {
    const v = document.getElementById('dns-custom-input').value.trim();
    const ok = /^https:\/\/[^\s{}"\\@#]+(\{\?dns\})?$/.test(v);
    document.getElementById('dns-error').style.display = ok ? 'none' : '';
    if (ok) send('SET_DNS_CUSTOM:' + v);
  }
  function renderDns(state) {
    const cur = state.global.dns_provider || 'system';
    const shown = dnsCustomOpen ? 'custom' : cur;
    const dg = document.getElementById('dns-grid');
    if (!dg.children.length) dg.innerHTML = DNS_CHOICES.map(([id, t, d]) => `<button class="dc" data-id="${id}" onclick="pickDns('${id}')"><b>${t}</b><i>${d}</i></button>`).join('');
    Array.from(dg.children).forEach(c => { const on = c.dataset.id === shown; c.classList.toggle('on', on); c.setAttribute('aria-pressed', String(on)); });
    document.getElementById('dns-custom-row').style.display = shown === 'custom' ? '' : 'none';
    const inp = document.getElementById('dns-custom-input');
    if (document.activeElement !== inp && !inp.value) inp.value = state.global.dns_custom || '';
    document.getElementById('dns-pending').style.display = state.dns_pending ? '' : 'none';
  }
  function runUpdate() {
    const k = (lastState && lastState.update_kind) || '';
    send(k === 'ready' ? 'RESTART_FOR_UPDATE' : k === 'available' || k === 'silent' ? 'OPEN_RELEASES' : 'CHECK_UPDATES');
  }

  function closeDrawer() {
    if (!activeDrawer) return;
    activeDrawer = null;
    const vr = document.getElementById('vtab-rail');
    if (vr && document.body.classList.contains('vt-peek') && !vr.matches(':hover')) vtPeekEnd();
    document.querySelectorAll('.tb.open').forEach(b => b.classList.remove('open'));
    const drawer = document.getElementById('drawer');
    const sheet = document.getElementById('floating-sheet');
    sheet.classList.add('closing');
    if (drawerCloseTimer) clearTimeout(drawerCloseTimer);
    // Let the fade-out finish before the native layer shrinks back over the page.
    drawerCloseTimer = setTimeout(() => {
      drawerCloseTimer = null;
      drawer.classList.remove('open');
      sheet.classList.remove('closing');
      send('DRAWER_CLOSE');
    }, 150);
  }

  // The native side has closed the panel (the page needs its place): at once, without the fade.
  window.__panelGone = () => {
    if (!activeDrawer) return;
    closeDrawer();
    clearTimeout(drawerCloseTimer);
    drawerCloseTimer = null;
    document.getElementById('drawer').classList.remove('open');
    document.getElementById('floating-sheet').classList.remove('closing');
    send('DRAWER_CLOSE'); // should another one have been asked for meanwhile, it is closed on both sides
  };

  // Instant feedback: highlight the choice now; the native side applies it and pushes state.
  // Sliding thumb for every segmented control: follows whichever button has class "on".
  function syncSegThumb(seg, instant) {
    // The thumb outlives re-renders of the buttons (innerHTML), so it slides from where it was.
    let th = seg.__thumb;
    if (!th) {
      th = document.createElement('span');
      th.className = 'seg-thumb';
      seg.__thumb = th;
      instant = true;
    }
    if (th.parentNode !== seg) seg.prepend(th);
    // classList.add rewrites the attribute even when the class is there (a mutation, which this
    // observer would answer forever): only when missing.
    if (!seg.classList.contains('has-thumb')) seg.classList.add('has-thumb');
    const on = seg.querySelector(':scope > button.on');
    if (!on || !on.offsetWidth) { th.style.opacity = '0'; return; }
    if (instant) seg.classList.add('seg-instant');
    th.style.opacity = '1';
    th.style.width = on.offsetWidth + 'px';
    th.style.transform = 'translateX(' + on.offsetLeft + 'px)';
    if (instant) requestAnimationFrame(() => seg.classList.remove('seg-instant'));
  }
  function watchSegments() {
    document.querySelectorAll('.segmented, .seg').forEach(seg => {
      if (seg.__shunnoSeg) return;
      seg.__shunnoSeg = true;
      syncSegThumb(seg, true);
      new MutationObserver(() => syncSegThumb(seg, false)).observe(seg, { subtree: true, attributes: true, attributeFilter: ['class'], childList: true });
      if (window.ResizeObserver) new ResizeObserver(() => syncSegThumb(seg, true)).observe(seg);
    });
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watchSegments); else watchSegments();

  function setThemeMode(m) {
    document.querySelectorAll('#theme-seg button').forEach(b => b.classList.toggle('on', b.dataset.mode === m));
    send('SET_THEME:' + m);
  }

  function applyTheme(dark) {
    if (document.body.classList.contains('dark') === dark) return;
    let to = null;
    const from = lastMaxCols || maxButtonColors();
    const flip = () => {
      document.body.classList.add('theme-switching');
      document.body.classList.toggle('dark', dark);
      to = maxButtonColors();
      requestAnimationFrame(() => requestAnimationFrame(() => document.body.classList.remove('theme-switching')));
    };
    const reduce = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (document.startViewTransition && !reduce) {
      maxBtnFade = {};  // hold the old colours until the cross-fade starts
      const vt = document.startViewTransition(flip);
      const go = () => fadeMaxButton(from, to || maxButtonColors(), 380);
      vt.ready.then(go, go);
    } else {
      flip();
      maxBtnFade = null;
      reportMaxButton();
    }
  }

  const ICON_MAX = '<span class="cap-glyph">&#xE922;</span>';
  const ICON_RESTORE = '<span class="cap-glyph">&#xE923;</span>';
  let lastMaximized = null;
  function applyWindowState(maximized) {
    if (lastMaximized === maximized) return;
    lastMaximized = maximized;
    document.body.classList.toggle('maximized', maximized);
    document.documentElement.classList.toggle('maximized', maximized);
    const b = document.getElementById('btn-max');
    if (b) {
      b.innerHTML = maximized ? ICON_RESTORE : ICON_MAX;
      b.title = maximized ? 'Restore Down' : 'Maximize';
    }
    if (activeDrawer) requestAnimationFrame(positionSheet);
  }

  function cycleSpeed() {
    const idx = (speeds.indexOf(currentSpeed) + 1) % speeds.length;
    currentSpeed = speeds[idx];
    document.getElementById('menu-speed-t').textContent = currentSpeed + '×';
    send('SET_PLAYBACK_SPEED:' + currentSpeed);
  }

  const dlThreads = () => (lastState && lastState.global.default_threads) || 16;
  function startManualDownload() {
    const input = document.getElementById('dl-url-input');
    const threads = dlThreads();
    const delay = document.getElementById('dl-delay-select').value;
    if (!input.value.trim()) return;
    send('ENQUEUE_SCHED:' + threads + '|' + delay + '|' + input.value.trim());
    input.value = '';
  }

  function startDashMux() {
    const v = document.getElementById('mux-video-input');
    const a = document.getElementById('mux-audio-input');
    if (!v.value.trim() || !a.value.trim()) return;
    send('MUX_DASH:' + v.value.trim() + '|' + a.value.trim());
    v.value = '';
    a.value = '';
  }

  function addSearchEngine() {
    const nameEl = document.getElementById('new-se-name');
    const urlEl = document.getElementById('new-se-url');
    const name = nameEl.value.trim();
    const url = urlEl.value.trim();
    if (!name || !url) return;
    send('ADD_SEARCH_ENGINE:' + name + '|' + url);
    nameEl.value = '';
    urlEl.value = '';
  }

  function promptAddShortcut() { shortcutSheet(-1); }

  function fmtBytes(b) {
    if (!b || b <= 0) return '0 B';
    const k = b / 1024, m = k / 1024, g = m / 1024;
    if (g >= 1) return g.toFixed(2) + ' GB';
    if (m >= 1) return m.toFixed(1) + ' MB';
    if (k >= 1) return k.toFixed(0) + ' KB';
    return b + ' B';
  }

  // Flicker-free incremental tab reconciliation (never blinks or re-animates existing tabs!)
  function syncTabsStatic(tabs, activeIdx) {
    const tc = document.getElementById('tabs-container');
    const currentIds = new Set(tabs.map(t => String(t.id)));

    // Closed tabs fold away (unless already folding from a click on their close button).
    Array.from(tc.children).forEach(el => {
      if (el.dataset.groupId || el.classList.contains('closing')) return; // group labels are handled after the tabs
      if (!currentIds.has(el.dataset.tabId)) {
        knownTabIds.delete(el.dataset.tabId);
        foldAwayTab(el);
      }
    });
    if (tabWidthsLocked && tabs.length > lockedTabCount) unlockTabWidths();
    const prevActiveId = tc.dataset.activeId;

    tabs.forEach((t, idx) => {
      const idStr = String(t.id);
      let el = tc.querySelector(`.tab[data-tab-id="${idStr}"]`);
      if (!el) {
        el = document.createElement('div');
        el.dataset.tabId = idStr;
        el.className = 'tab is-new';
        setTimeout(() => { el.classList.remove('is-new'); markNarrowTabs(); updateTabFades(); }, 280);
        tc.appendChild(el);
        knownTabIds.add(idStr);
        sizeTabStrip();
      }

      const wantClass = `tab ${idx === activeIdx ? 'active' : ''} ${t.incognito ? 'incognito' : ''} ${t.pinned ? 'pinned' : ''} ${t.sleeping ? 'sleeping' : ''} ${idx === window.__shunnoSplitTabIdx ? 'split-peer' : ''}`;
      if (el.className !== wantClass && !el.classList.contains('is-new')) {
        el.className = wantClass;
      } else if (el.classList.contains('is-new')) {
        el.classList.toggle('active', idx === activeIdx);
        el.classList.toggle('incognito', !!t.incognito);
        el.classList.toggle('pinned', !!t.pinned);
      }

      el.draggable = true;
      el.ondragstart = (ev) => {
        draggedTabIdx = idx;
        if (ev.dataTransfer) {
          ev.dataTransfer.effectAllowed = 'move';
          ev.dataTransfer.setData('text/plain', String(idx));
        }
      };
      el.ondragover = (ev) => {
        ev.preventDefault();
        if (draggedTabIdx === null || draggedTabIdx === idx) return;
        const rect = el.getBoundingClientRect();
        // In the vertical rail, "right" means the lower half (drop after this tab).
        const isRight = vtOn ? (ev.clientY - rect.top) > (rect.height / 2) : (ev.clientX - rect.left) > (rect.width / 2);
        el.classList.toggle('drag-over-right', isRight);
        el.classList.toggle('drag-over-left', !isRight);
      };
      el.ondragleave = () => {
        el.classList.remove('drag-over-left', 'drag-over-right');
      };
      el.ondrop = (ev) => {
        ev.preventDefault();
        el.classList.remove('drag-over-left', 'drag-over-right');
        if (draggedTabIdx !== null && draggedTabIdx !== idx) {
          send('REORDER_TAB:' + draggedTabIdx + '|' + idx);
        }
        draggedTabIdx = null;
      };
      el.ondragend = (ev) => {
        const from = draggedTabIdx;
        draggedTabIdx = null;
        el.classList.remove('drag-over-left', 'drag-over-right');
        // Dropped well away from the tab bar, where nothing took it: tear the tab off into a new window.
        const bar = document.getElementById(vtOn ? 'vtab-rail' : 'tab-bar').getBoundingClientRect();
        const away = vtOn
          ? ev.clientX > bar.right + 40 || ev.clientX < -20 || ev.clientY < -20 || ev.clientY > window.innerHeight + 20
          : ev.clientY > bar.bottom + 40 || ev.clientY < -20 || ev.clientX < -20 || ev.clientX > window.innerWidth + 20;
        const st = window.__shunnoLastState;
        if (from !== null && ev.dataTransfer && ev.dataTransfer.dropEffect === 'none' && away && st && st.tabs.length > 1) {
          const dpr = window.devicePixelRatio || 1;
          send('MOVE_TAB_NEW_WINDOW:' + from + '|' + Math.round(ev.screenX * dpr) + '|' + Math.round(ev.screenY * dpr));
        }
      };
      el.onclick = () => send('SWITCH_TAB:' + idx);
      el.onauxclick = (ev) => { if (ev.button === 1) { ev.preventDefault(); ev.stopPropagation(); closeTabFromStrip(el, idx); } };
      el.oncontextmenu = (ev) => { ev.preventDefault(); openTabMenu(idx, el); };
      el.title = t.title || 'New Tab';
      const said = (t.incognito ? 'Private, ' : '') + el.title;
      if (el.getAttribute('aria-label') !== said) { el.setAttribute('role', 'tab'); el.setAttribute('aria-label', said); }
      if (el.ariaSelected !== String(idx === activeIdx)) { el.ariaSelected = String(idx === activeIdx); el.tabIndex = idx === activeIdx ? 0 : -1; }

      const displayTitle = (t.sleeping ? '💤 ' : '') + (t.title || 'New Tab');
      const hasAudio = !!(t.playing_audio || t.muted);
      const audioKey = hasAudio ? (t.muted ? 'M' : 'P') : 'N';
      const fav = typeof t.favicon === 'string' && t.favicon.startsWith('data:image/') ? t.favicon : '';
      const iconKey = (t.incognito ? 'I' : '') + (t.url === 'shunno://newtab' ? 'N' : '') + (fav ? fav.length + fav.slice(-16) : hostOf(t.url || ''));

      if (el.dataset.renderedTitle !== displayTitle || el.dataset.audioKey !== audioKey || el.dataset.tabIdx !== String(idx) || el.dataset.iconKey !== iconKey) {
        el.dataset.renderedTitle = displayTitle;
        el.dataset.audioKey = audioKey;
        el.dataset.tabIdx = String(idx);
        el.dataset.iconKey = iconKey;
        const isNewTab = t.url === 'shunno://newtab';
        const anonSvg = `<span class="tab-logo tab-fav" style="display:inline-flex;align-items:center;justify-content:center;color:var(--private);" title="Private Tab"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 18a2 2 0 0 0-4 0"/><path d="m19 11-2.11-6.657a2 2 0 0 0-2.752-1.148l-1.276.61A2 2 0 0 1 12 4H8.5a2 2 0 0 0-1.925 1.456L5 11"/><path d="M2 11h20"/><circle cx="17" cy="18" r="3"/><circle cx="7" cy="18" r="3"/></svg></span>`;
        const shunnoLogo = `<span class="tab-logo tab-fav shunno-mark" style="display:inline-flex;align-items:center;" title="${t.pinned ? 'Pinned (Right-click to unpin)' : ''}"><svg width="16" height="16" viewBox="0 0 28 28" fill="none"><rect x="0.5" y="0.5" width="27" height="27" rx="7.5" fill="url(#shunnoTile)"/><path d="M21.50 12.27A7.70 7.70 0 1 1 15.73 6.50" stroke="white" stroke-width="3.30" stroke-linecap="round" fill="none"/><circle cx="19.44" cy="8.56" r="1.98" fill="#FFC43D"/></svg></span>`;
        // The site's own icon when the page has one; otherwise a lettered tile in a colour of the site.
        const tabLogoHtml = t.incognito ? anonSvg
          : isNewTab ? shunnoLogo
          : fav ? `<img class="tab-fav" alt="" src="${escapeHtml(fav)}">`
          : siteIcon(t.url, t.title, 'tab-fav');
        const audioHtml = hasAudio
          ? `<span class="tab-audio" onclick="event.stopPropagation(); send('TOGGLE_MUTE_TAB:${idx}')" title="${t.muted ? 'Unmute' : 'Mute'}">${t.muted ? '🔇' : '🔊'}</span>`
          : '';
        el.innerHTML = `<span class="tab-close" title="Close Tab" aria-hidden="true"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg></span>${tabLogoHtml}<span class="tab-title">${escapeHtml(displayTitle)}</span>${audioHtml}`;
      }
      const closeBtn = el.querySelector('.tab-close');
      if (closeBtn) closeBtn.onclick = (ev) => { ev.stopPropagation(); closeTabFromStrip(el, idx); };
    });
    syncTabGroups(tabs);
    markNarrowTabs();
    const act = tabs[activeIdx];
    if (act && tc.dataset.activeId !== String(act.id)) {
      tc.dataset.activeId = String(act.id);
      revealActiveTab(prevActiveId !== undefined);
      // Again once tabs that are opening have reached their width.
      setTimeout(() => revealActiveTab(true), 300);
    }
    updateTabFades();
  }

  // With the keyboard, as in every list of tabs: arrows go along it, Enter opens, Delete closes.
  document.addEventListener('keydown', e => {
    const el = e.target.closest && e.target.closest('#tabs-container .tab');
    if (!el || e.ctrlKey || e.altKey) return;
    const all = [...document.querySelectorAll('#tabs-container .tab:not(.closing)')], i = all.indexOf(el);
    const to = { ArrowRight: i + 1, ArrowDown: i + 1, ArrowLeft: i - 1, ArrowUp: i - 1, Home: 0, End: all.length - 1 }[e.key];
    if (to !== undefined) all[(to + all.length) % all.length].focus();
    else if (e.key === 'Enter' || e.key === ' ') el.click();
    else if (e.key === 'Delete') el.querySelector('.tab-close').click();
    else return;
    e.preventDefault();
  });

  // Safari: closing tabs with the mouse keeps the other tabs' widths while the pointer stays in the
  // strip, so the next tab's close button slides under the pointer. Widths relax when it leaves.
  let tabWidthsLocked = false, lockedTabCount = 0;
  function lockTabWidths() {
    const tc = document.getElementById('tabs-container');
    const els = Array.from(tc.querySelectorAll('.tab:not(.closing)'));
    lockedTabCount = els.length - 1;
    if (tabWidthsLocked) return;
    tabWidthsLocked = true;
    els.forEach(el => {
      const w = el.getBoundingClientRect().width;
      el.style.flex = `0 0 ${w}px`;
      el.style.minWidth = el.style.maxWidth = `${w}px`;
    });
  }
  function unlockTabWidths() {
    if (!tabWidthsLocked) return;
    tabWidthsLocked = false;
    const tcr = document.getElementById('tabs-container');
    tcr.classList.add('tabs-relax');
    setTimeout(() => tcr.classList.remove('tabs-relax'), 300);
    document.querySelectorAll('#tabs-container .tab').forEach(el => {
      if (el.classList.contains('closing')) return;
      el.style.flex = el.style.minWidth = el.style.maxWidth = '';
    });
    requestAnimationFrame(() => { markNarrowTabs(); updateTabFades(); });
  }
  function foldAwayTab(el) {
    if (el.classList.contains('closing')) return;
    if (!vtOn) {
      const w = el.getBoundingClientRect().width;
      el.style.flex = `0 0 ${w}px`;
      el.style.minWidth = el.style.maxWidth = `${w}px`;
      void el.offsetWidth;
      el.style.flex = el.style.minWidth = el.style.maxWidth = '';
    }
    el.classList.add('closing');
    el.dataset.tabId = '';
    el.removeAttribute('data-tab-id');
    sizeTabStrip();
    setTimeout(() => { el.remove(); markNarrowTabs(); updateTabFades(); }, 260);
  }
  function closeTabFromStrip(el, idx) {
    if (el.classList.contains('closing')) return;
    const live = [...document.querySelectorAll('#tabs-container .tab:not(.closing)')];
    const pos = live.indexOf(el);
    // As in Chrome: closing the last tab does not hold the others' widths (the next close button is
    // not under the pointer), so they stretch at once.
    if (pos !== live.length - 1 && !vtOn) lockTabWidths();
    // The neighbour that becomes current is shown as current now; the window confirms it a moment later.
    if (el.classList.contains('active')) {
      const next = live[pos + 1] || live[pos - 1];
      if (next) {
        el.classList.remove('active');
        next.classList.add('active');
      }
    }
    knownTabIds.delete(el.dataset.tabId);
    foldAwayTab(el);
    send('CLOSE_TAB:' + idx);
  }
  function revealActiveTab(smooth) {
    const tc = document.getElementById('tabs-container');
    const a = tc.querySelector('.tab.active');
    if (a && vtOn) {
      // The rail scrolls as a whole (tabs, then New Tab and New Private Tab right after them).
      const sc = document.getElementById('vt-scroll');
      if (!sc || sc.scrollHeight <= sc.clientHeight) return;
      const pad = 8, t = tc.offsetTop + a.offsetTop, b = t + a.offsetHeight;
      let to = null;
      if (t - pad < sc.scrollTop) to = t - pad;
      else if (b + pad > sc.scrollTop + sc.clientHeight) to = b + pad - sc.clientHeight;
      if (to !== null) sc.scrollTo({ top: Math.max(0, to), behavior: smooth ? 'smooth' : 'auto' });
      return;
    }
    if (!a || tc.scrollWidth <= tc.clientWidth) return;
    const pad = 28;
    const l = a.offsetLeft, r = l + a.offsetWidth;
    let to = null;
    if (l - pad < tc.scrollLeft) to = l - pad;
    else if (r + pad > tc.scrollLeft + tc.clientWidth) to = r + pad - tc.clientWidth;
    if (to !== null) tc.scrollTo({ left: Math.max(0, to), behavior: smooth ? 'smooth' : 'auto' });
  }
  function updateTabFades() {
    const tc = document.getElementById('tabs-container');
    if (!tc) return;
    if (vtOn) { tc.classList.remove('fade-l', 'fade-r'); return; }
    const over = tc.scrollWidth > tc.clientWidth + 1;
    tc.classList.toggle('fade-l', over && tc.scrollLeft > 1);
    tc.classList.toggle('fade-r', over && tc.scrollLeft < tc.scrollWidth - tc.clientWidth - 1);
  }
  (function tabStripInput() {
    const start = () => {
      const tc = document.getElementById('tabs-container');
      const bar = document.getElementById('tab-bar');
      if (!tc || !bar) return;
      // Vertical wheel scrolls the strip sideways when it overflows.
      tc.addEventListener('wheel', (e) => {
        if (tc.scrollWidth <= tc.clientWidth) return;
        const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
        tc.scrollLeft += d;
        e.preventDefault();
      }, { passive: false });
      tc.addEventListener('scroll', updateTabFades, { passive: true });
      // Widths settle after the open/close animations: decide narrow tabs then.
      let settle = null;
      const settled = () => { if (settle) return; settle = requestAnimationFrame(() => { settle = null; markNarrowTabs(); updateTabFades(); }); };
      tc.addEventListener('animationend', settled);
      tc.addEventListener('transitionend', (e) => { if (e.propertyName === 'flex-basis' || e.propertyName === 'max-width' || e.propertyName === 'min-width' || e.propertyName === 'flex-grow') settled(); });
      bar.addEventListener('mouseleave', unlockTabWidths);
      // Empty space in the strip behaves like the title bar.
      tc.addEventListener('mousedown', (e) => { if (e.target === tc && e.button === 0) send('WIN_DRAG'); });
      tc.addEventListener('dblclick', (e) => { if (e.target === tc) send('WIN_MAXIMIZE'); });
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
  })();

  // Safari, many tabs: a narrow tab keeps its close button, shown in place of the icon on the
  // current tab and on hover, instead of being pushed out of view.
  // The strip asks for the room its tabs want at full width (240px each, pinned 36px); the window
  // then shrinks all tabs alike. Measured content would feed back (a narrow tab hides its title,
  // asks for less room, and the strip shrinks further).
  function sizeTabStrip() {
    const tc = document.getElementById('tabs-container');
    if (!tc || tabWidthsLocked) return;
    if (vtOn) { tc.style.flexBasis = ''; return; }
    let want = 0, n = 0;
    tc.querySelectorAll('.tab:not(.closing):not(.tg-hidden)').forEach(el => { want += el.classList.contains('pinned') ? 36 : 240; n++; });
    tc.querySelectorAll('.tg-chip').forEach(c => { want += c.getBoundingClientRect().width; n++; });
    tc.style.flexBasis = (want + Math.max(0, n - 1) * 4) + 'px';
  }
  function markNarrowTabs() {
    const tc = document.getElementById('tabs-container');
    sizeTabStrip();
    if (vtOn) {
      // The rail decides icons only or titles for all tabs alike.
      if (tc) tc.classList.remove('crowded', 'fade-l', 'fade-r');
      document.querySelectorAll('#tabs-container .tab').forEach(el => { delete el.dataset.narrow; delete el.dataset.tight; });
      return;
    }
    if (tc && !tabWidthsLocked) {
      const live = tc.querySelectorAll('.tab:not(.closing):not(.pinned):not(.tg-hidden)').length;
      tc.classList.toggle('crowded', live > 0 && tc.clientWidth / live < 150);
    }
    document.querySelectorAll('#tabs-container .tab:not(.closing)').forEach(el => {
      if (tabWidthsLocked || el.classList.contains('is-new')) return;
      const wpx = el.getBoundingClientRect().width;
      const narrow = wpx < 50;
      const tight = wpx < 84;
      if (tight !== (el.dataset.tight === '1')) { if (tight) el.dataset.tight = '1'; else delete el.dataset.tight; }
      if (narrow !== (el.dataset.narrow === '1')) {
        if (narrow) el.dataset.narrow = '1'; else delete el.dataset.narrow;
      }
    });
  }
  (function watchTabWidths() {
    const start = () => {
      const tc = document.getElementById('tabs-container');
      if (tc && window.ResizeObserver) new ResizeObserver(() => { markNarrowTabs(); updateTabFades(); revealActiveTab(false); }).observe(tc);
      window.addEventListener('resize', markNarrowTabs);
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
  })();

  // Tab groups: a label before each group's first tab; member tabs tinted; collapsed groups hide their tabs.
  function syncTabGroups(tabs) {
    const tc = document.getElementById('tabs-container');
    const st = window.__shunnoLastState || {};
    const groups = new Map((st.tab_groups || []).map(g => [g.id, g]));
    const want = [];
    const counts = {};
    tabs.forEach(t => { if (t.group != null) counts[t.group] = (counts[t.group] || 0) + 1; });
    let prev = null;
    tabs.forEach((t, idx) => {
      const el = tc.querySelector(`.tab[data-tab-id="${t.id}"]`);
      if (!el) return;
      const g = t.group != null ? groups.get(t.group) : null;
      if (g && prev !== g.id && !want.some(n => n.dataset && n.dataset.groupId === String(g.id))) {
        let chip = tc.querySelector(`.tg-chip[data-group-id="${g.id}"]`);
        if (!chip) {
          chip = document.createElement('div');
          chip.className = 'tg-chip';
          chip.dataset.groupId = String(g.id);
        }
        const html = (g.name ? `<span class="nm">${escapeHtml(g.name)}</span>` : '<span class="dot"></span>') + (g.collapsed ? `<span class="ct">${counts[g.id] || 0}</span>` : '');
        if (chip.dataset.h !== html) { chip.dataset.h = html; chip.innerHTML = html; }
        chip.style.setProperty('--tg', g.color);
        chip.title = (g.name || 'Unnamed group') + (g.collapsed ? ' (collapsed, click to expand)' : ' (click to collapse, right-click for options)');
        chip.onclick = () => send('GROUP_TOGGLE:' + g.id);
        chip.oncontextmenu = (ev) => { ev.preventDefault(); openGroupMenu(g.id, chip); };
        want.push(chip);
      }
      prev = g ? g.id : null;
      el.classList.toggle('in-group', !!g);
      el.classList.toggle('tg-hidden', !!(g && g.collapsed));
      if (g) el.style.setProperty('--tg', g.color); else el.style.removeProperty('--tg');
      want.push(el);
    });
    // Drop labels of groups that are gone, then put nodes in order without touching ones already in place.
    Array.from(tc.querySelectorAll('.tg-chip')).forEach(c => { if (!want.includes(c)) c.remove(); });
    // Folding tabs stay where they are until they are gone; place the others around them.
    const live = () => Array.from(tc.children).filter(n => !n.classList.contains('closing'));
    want.forEach((node, k) => { const cur = live(); if (cur[k] !== node) tc.insertBefore(node, cur[k] || null); });
    // A group just made from the tab menu: ask for its name.
    if (st.name_group != null && groups.has(st.name_group)) {
      const gid = st.name_group;
      st.name_group = null;
      setTimeout(() => { const c = tc.querySelector(`.tg-chip[data-group-id="${gid}"]`); if (c) openGroupMenu(gid, c); }, 60);
    }
  }

  // ---------------------------------------------------------------- Tab and group menus (right-click)
  let ctxTab = null, ctxGroup = null, groupColor = null, groupSaveTimer = null;

  // ---------------------------------------------------------------- Tab search
  let closedTabs = [];
  let tsSel = 0;
  function openTabSearch() {
    const inp = document.getElementById('tabsearch-input');
    inp.value = '';
    tsSel = 0;
    renderTabSearch();
    send('CLOSED_TABS_GET');
    setTimeout(() => inp.focus(), 60);
  }
  window.__setClosedTabs = function (list) {
    closedTabs = Array.isArray(list) ? list : [];
    if (activeDrawer === 'tabsearch') renderTabSearch();
  };
  function tsFav(t) {
    return t.favicon ? `<img class="tab-fav" alt="" src="${escapeHtml(t.favicon)}">` : siteIcon(t.url, t.title, 'tab-fav');
  }
  function tabSearchRows() {
    const q = (document.getElementById('tabsearch-input').value || '').trim().toLowerCase();
    const hit = (t) => !q || (t.title || '').toLowerCase().includes(q) || (t.url || '').toLowerCase().includes(q);
    const st = lastState || { tabs: [] };
    const open = st.tabs.map((t, i) => ({ t, i })).filter(x => hit(x.t));
    const closed = closedTabs.map((t, n) => ({ t, n })).filter(x => hit(x.t));
    return { open, closed, active: st.active_tab };
  }
  function renderTabSearch() {
    const body = document.getElementById('tabsearch-body');
    if (!body) return;
    const { open, closed, active } = tabSearchRows();
    const total = open.length + closed.length;
    if (tsSel >= total) tsSel = Math.max(0, total - 1);
    let k = 0, h = '';
    const row = (cls, cmd, t) => `<button class="ts-row ${cls} ${k++ === tsSel ? 'sel' : ''}" data-cmd="${escapeHtml(cmd)}" onclick="tabSearchGo(this.dataset.cmd)">${tsFav(t)}<span class="ts-t">${escapeHtml(t.title || t.url || 'New Tab')}</span><span class="ts-u">${escapeHtml(tsHostOf(t.url))}</span></button>`;
    if (open.length) h += '<div class="ts-label">Open tabs</div>' + open.map(x => row(x.i === active ? 'cur' : '', 'SWITCH_TAB:' + x.i, x.t)).join('');
    if (closed.length) h += '<div class="ts-label">Recently closed</div>' + closed.map(x => row('', 'REOPEN_CLOSED_TAB:' + x.n, x.t)).join('');
    if (!total) h = '<div class="ts-empty">No matching tabs</div>';
    body.innerHTML = h;
    const sel = body.querySelector('.ts-row.sel');
    if (sel) sel.scrollIntoView({ block: 'nearest' });
  }
  function tsHostOf(u) {
    try { return new URL(u).hostname.replace(/^www\./, ''); } catch (e) { return u && u.startsWith('shunno://') ? 'New Tab' : ''; }
  }
  function tabSearchGo(cmd) {
    send(cmd);
    closeDrawer();
  }
  function tabSearchKey(e) {
    const rows = document.querySelectorAll('#tabsearch-body .ts-row');
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!rows.length) return;
      tsSel = (tsSel + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length;
      renderTabSearch();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const r = rows[tsSel];
      if (r) tabSearchGo(r.dataset.cmd);
    } else if (e.key === 'Escape') {
      closeDrawer();
    }
  }
  function ctxRow(label, cmd, extra) {
    return `<button class="ctx-row ${extra && extra.danger ? 'danger' : ''}" onclick="${cmd}; closeDrawer()">${extra && extra.dot ? `<span class="dot" style="background:${escapeHtml(extra.dot)}"></span>` : ''}${escapeHtml(label)}</button>`;
  }
  function openTabMenu(idx, anchor) {
    const st = lastState; const t = st && st.tabs[idx];
    if (!t) return;
    ctxTab = idx;
    const groups = (st.tab_groups || []).filter(g => st.tabs.some(x => x.group === g.id) && g.id !== t.group);
    let h = '';
    h += ctxRow(t.pinned ? 'Unpin Tab' : 'Pin Tab', `send('TOGGLE_PIN_TAB:${idx}')`);
    if (!t.pinned && !t.incognito) {
      h += '<div class="ctx-sep"></div>';
      h += ctxRow('Add Tab to New Group', `send('TAB_GROUP_NEW:${idx}')`);
      if (groups.length) {
        h += '<div class="ctx-label">Move to Group</div>';
        h += groups.map(g => ctxRow(g.name || 'Unnamed group', `send('TAB_GROUP_ADD:${idx}|${g.id}')`, { dot: g.color })).join('');
      }
      if (t.group != null) h += ctxRow('Remove from Group', `send('TAB_UNGROUP:${idx}')`);
    }
    h += '<div class="ctx-sep"></div>';
    if (st.tabs.length > 1) h += ctxRow('Move Tab to New Window', `send('MOVE_TAB_NEW_WINDOW:${idx}')`);
    (st.other_windows || []).forEach((w, n) => {
      h += ctxRow('Move to Window: ' + (w.title || 'Window ' + (n + 2)), `send('MOVE_TAB_TO_WINDOW:${idx}|${w.key}')`);
    });
    h += '<div class="ctx-sep"></div>';
    h += ctxRow(t.muted ? 'Unmute Tab' : 'Mute Tab', `send('TOGGLE_MUTE_TAB:${idx}')`);
    h += ctxRow(vtOn ? 'Show Tabs at the Top' : 'Show Tabs to the Side', `closeDrawer(); send('TOGGLE_GLOBAL:vertical_tabs')`);
    h += ctxRow('Close Tab', `send('CLOSE_TAB:${idx}')`, { danger: true });
    document.getElementById('tabmenu-body').innerHTML = h;
    if (activeDrawer === 'tabmenu') closeDrawer();
    toggleDrawer('tabmenu', anchor);
  }
  function openGroupMenu(gid, anchor) {
    const g = (lastState.tab_groups || []).find(x => x.id === gid);
    if (!g) return;
    ctxGroup = gid; groupColor = g.color;
    document.getElementById('group-name').value = g.name;
    renderGroupSwatches();
    let h = '<div class="ctx-sep"></div>';
    h += ctxRow(g.collapsed ? 'Expand Group' : 'Collapse Group', `send('GROUP_TOGGLE:${gid}')`);
    h += ctxRow('Ungroup', `send('GROUP_UNGROUP:${gid}')`);
    h += ctxRow('Close Group', `send('GROUP_CLOSE:${gid}')`, { danger: true });
    document.getElementById('groupmenu-body').innerHTML = h;
    if (activeDrawer === 'groupmenu') closeDrawer();
    toggleDrawer('groupmenu', anchor);
    setTimeout(() => { const i = document.getElementById('group-name'); i.focus(); i.select(); }, 40);
  }
  function renderGroupSwatches() {
    document.getElementById('group-swatches').innerHTML = GROUP_COLORS.map(c =>
      `<button class="swatch ${c === groupColor ? 'on' : ''}" style="background:${c}" onclick="groupColor='${c}'; renderGroupSwatches(); groupSaveNow()" title="${c}"></button>`).join('');
  }
  const GROUP_COLORS = ['#0090ff', '#30a46c', '#ffc53d', '#e93d82', '#8e4ec6', '#00a2c7', '#ffe629', '#8b8d98'];
  function groupSaveNow() {
    clearTimeout(groupSaveTimer);
    if (ctxGroup === null) return;
    send('GROUP_EDIT:' + ctxGroup + '|' + JSON.stringify({ name: document.getElementById('group-name').value, color: groupColor }));
  }
  function groupSaveSoon() { clearTimeout(groupSaveTimer); groupSaveTimer = setTimeout(groupSaveNow, 250); }

  window.setOverlayBackdropImage = function(dataUrl) {
    const el = document.getElementById('drawer');
    if (dataUrl) {
      el.style.backgroundImage = 'url(' + dataUrl + ')';
    } else {
      el.style.backgroundImage = 'none';
    }
  };

  window.__shunnoLastState = null;
  window.__shunnoSplitTabIdx = -1;
  let paletteItems = [];
  let paletteSel = 0;

  window.openPalette = function() {
    const el = document.getElementById('cmd-palette');
    const inp = document.getElementById('palette-input');
    if (!el || !inp) return;
    el.classList.add('open');
    inp.value = '';
    paletteSel = 0;
    renderPaletteItems();
    send('PALETTE:1');
    setTimeout(() => inp.focus(), 20);
  };

  window.closePalette = function() {
    const el = document.getElementById('cmd-palette');
    if (el && el.classList.contains('open')) {
      el.classList.remove('open');
      setTimeout(() => { if (!el.classList.contains('open')) send('PALETTE:0'); }, reduceMotion() ? 0 : 150);
    }
  };

  function renderPaletteItems() {
    const inp = document.getElementById('palette-input');
    const listEl = document.getElementById('palette-list');
    if (!inp || !listEl) return;
    const q = inp.value.trim().toLowerCase();
    const st = window.__shunnoLastState;
    const items = [];

    const actions = [
      { kind: 'Action', title: 'Toggle Split-View (50/50 Dual Pane)', run: () => send('TOGGLE_SPLIT_VIEW') },
      { kind: 'Action', title: 'Save Page as PDF (PrintToPdf)', run: () => send('PRINT_TO_PDF') },
      { kind: 'Action', title: 'Capture Page Screenshot (PNG)', run: () => send('CAPTURE_SCREENSHOT') },
      { kind: 'Action', title: 'Translate Page, or Show Original', run: () => translatePage() },
      { kind: 'Action', title: 'Save a Backup', run: () => makeBackup() },
      { kind: 'Action', title: 'Restore a Backup', run: () => send('BACKUP_OPEN') },
      { kind: 'Action', title: 'Duplicate Current Tab', run: () => send('DUPLICATE_TAB') },
      { kind: 'Action', title: 'New Window (Ctrl+N)', run: () => send('NEW_WINDOW') },
      { kind: 'Action', title: 'Settings (Ctrl+,)', run: () => openSettings('general') },
      { kind: 'Action', title: 'Encrypted DNS', run: () => openSettings('dns') },
      { kind: 'Action', title: 'Extensions', run: () => toggleDrawer('extensions') },
      { kind: 'Action', title: 'Move Current Tab to New Window', run: () => send('MOVE_TAB_NEW_WINDOW:' + (st ? st.active_tab : 0)) },
      { kind: 'Action', title: 'Add Current Tab to New Group', run: () => send('TAB_GROUP_NEW:' + (st ? st.active_tab : 0)) },
      { kind: 'Action', title: 'Site Permissions (camera, microphone, location)', run: () => openSettings('permissions') },
      { kind: 'Action', title: 'Passwords', run: () => openSettings('passwords') },
      { kind: 'Action', title: 'Download Settings', run: () => openSettings('downloads') },
      { kind: 'Action', title: 'Content Blocker (filter lists, My Filters)', run: () => openSettings('blocker') },
      { kind: 'Action', title: 'Hide an Element on This Page', run: () => startPicker() },
      { kind: 'Action', title: 'Export Download History to CSV (with SHA-256)', run: () => send('EXPORT_DL_CSV') },
      { kind: 'Action', title: 'Sleep Inactive Background Tabs (Save RAM)', run: () => send('SLEEP_INACTIVE_TABS') },
      { kind: 'Action', title: 'Toggle Dark Mode', run: () => send('TOGGLE_GLOBAL:full_dark') },
      { kind: 'Action', title: 'Toggle Reader Mode', run: () => send('READER_MODE') },
      { kind: 'Action', title: 'Clear Current Site Cookies & Storage', run: () => send('CLEAR_SITE_DATA') },
      { kind: 'Action', title: 'Open Downloads Manager (Ctrl+J)', run: () => toggleDrawer('downloads') },
      { kind: 'Action', title: 'New Private Tab', run: () => send('NEW_INCOGNITO') },
      { kind: 'Action', title: 'Little Shunno Window (Ctrl+Alt+N)', run: () => send('LITTLE_OPEN') },
      { kind: 'Action', title: 'Toggle Fullscreen (F11)', run: () => send('TOGGLE_FULLSCREEN') },
    ];
    actions.forEach(a => items.push(a));

    if (st) {
      (st.tabs || []).forEach((t, idx) => {
        items.push({
          kind: 'Tab',
          title: (t.title || 'New Tab') + (t.url && t.url !== 'shunno://newtab' ? (' — ' + t.url) : ''),
          run: () => send('SWITCH_TAB:' + idx),
        });
      });
      (st.bookmarks || []).slice(0, 25).forEach(b => {
        items.push({
          kind: 'Bookmark',
          title: b.title + ' — ' + b.url,
          run: () => send('NAV_NEW_TAB:' + b.url),
        });
      });
      (st.history || []).slice(0, 20).forEach(h => {
        items.push({
          kind: 'History',
          title: h.title + ' — ' + h.url,
          run: () => send('NAV:' + h.url),
        });
      });
    }

    paletteItems = q ? items.filter(it => it.title.toLowerCase().includes(q) || it.kind.toLowerCase().includes(q)) : items.slice(0, 18);
    if (paletteSel >= paletteItems.length) paletteSel = 0;

    listEl.innerHTML = paletteItems.length === 0
      ? '<div class="meta" style="padding:8px;">No matching commands, tabs, or bookmarks.</div>'
      : paletteItems.map((it, i) => `
          <button class="palette-item ${i === paletteSel ? 'sel' : ''}" onclick="execPaletteItem(${i})">
            <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1;">${escapeHtml(it.title)}</span>
            <span class="palette-kind">${escapeHtml(it.kind)}</span>
          </button>
        `).join('');
  }

  function execPaletteItem(i) {
    const it = paletteItems[i];
    closePalette();
    if (it && it.run) it.run();
  }

  function handlePaletteKey(e) {
    if (e.key === 'Escape') {
      e.preventDefault();
      closePalette();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (paletteItems.length > 0) {
        paletteSel = (paletteSel + 1) % paletteItems.length;
        renderPaletteItems();
      }
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (paletteItems.length > 0) {
        paletteSel = paletteSel <= 0 ? paletteItems.length - 1 : paletteSel - 1;
        renderPaletteItems();
      }
    } else if (e.key === 'Enter') {
      e.preventDefault();
      execPaletteItem(paletteSel);
    }
  }

  function openImport() {
    document.getElementById('import-card').style.display = '';
    send('IMPORT_SCAN');
  }

  function renderImport(state) {
    const list = document.getElementById('import-sources');
    if (!list) return;
    const src = state.import_sources || [];
    list.innerHTML = src.map((s, i) => `
      <div class="list-row">
        <div style="overflow:hidden;">
          <div style="font-size: 12px;font-weight: 600;">${escapeHtml(s.browser)}</div>
          <div class="meta">${escapeHtml(s.profile)}${s.has_bookmarks ? '' : ' · no bookmarks'}${s.has_history ? '' : ' · no history'}</div>
        </div>
        <button class="pill-btn pill-blue" onclick="runImport(${i})">Import</button>
      </div>`).join('');
    document.getElementById('import-status').textContent = state.import_status || '';
  }

  function runImport(i) {
    const what = (document.getElementById('imp-b').checked ? 'b' : '') + (document.getElementById('imp-h').checked ? 'h' : '');
    if (!what) return;
    send('IMPORT_BROWSER:' + i + ':' + what);
  }


  // Vertical tabs. The tab list, the tab search button and the window controls move into place
  // (and back); everything that renders tabs keeps working on the same elements.
  let vtOn = false, vtSentW = -1;
  const vtHome = [];
  function vtMove(el, dest, before) {
    if (!el || !dest) return;
    vtHome.push([el, el.parentNode, el.nextSibling]);
    dest.insertBefore(el, before || null);
  }
  // Target width: 232 with titles (only when the window is at least 640 px wide), else 48; 0 = off.
  function vtWidth() { return vtOn ? (document.body.classList.contains('vt-open') && window.innerWidth >= 640 ? 232 : 48) : 0; }
  // The rail glides in CSS; the window's page edge is set once, when the change starts. Moving the
  // edge every frame made the page lay out again each time, and the rail waited for it.
  let vtCurW = 0, vtRun = 0, vtAnimating = false;
  function vtSet(w) {
    vtCurW = w;
    document.body.style.setProperty('--vr-w', w + 'px');
    document.body.classList.toggle('vt-wide', w > 140);
    if (w !== vtSentW) { vtSentW = w; send('VTABS_W:' + w); }
  }
  function vtReport(animate) {
    const target = vtWidth();
    vtRun++;
    const from = vtCurW;
    const body = document.body;
    const still = !animate || from === target || !vtOn || window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (still) {
      vtAnimating = false;
      body.classList.remove('vt-anim', 'vt-opening');
      vtSet(target);
      return;
    }
    vtAnimating = true;
    // The toolbar view keeps the wide strip while the rail moves over it.
    send('VTABS_OVER:' + Math.max(from, target));
    body.classList.add('vt-anim');
    body.classList.toggle('vt-opening', target > from);
    void document.getElementById('vtab-rail').offsetWidth;
    vtSet(target);
    const run = ++vtRun;
    setTimeout(() => {
      if (run !== vtRun) return;
      vtAnimating = false;
      body.classList.remove('vt-anim', 'vt-opening');
      send('VTABS_OVER:0');
      revealActiveTab(true);
    }, 210);
  }
  window.addEventListener('resize', () => { if (vtOn && vtWidth() !== vtCurW) vtReport(false); });
  function applyVerticalTabs(st) {
    const g = (st && st.global) || {};
    const on = !!g.vertical_tabs;
    if (on !== vtOn) {
      vtOn = on;
      vtPeekEnd(true);
      if (on) {
        const rail = document.getElementById('vtab-rail');
        vtMove(document.getElementById('btn-tabsearch'), document.getElementById('vt-head'));
        vtMove(document.getElementById('tabs-container'), document.getElementById('vt-scroll'), document.getElementById('vt-foot'));
        vtMove(document.querySelector('.tab-bar .win-controls'), document.querySelector('.nav-bar'));
      } else {
        while (vtHome.length) {
          const [el, parent, next] = vtHome.pop();
          parent.insertBefore(el, next && next.parentNode === parent ? next : null);
        }
      }
      if (!on) { vtRun++; vtAnimating = false; document.body.classList.remove("vt-anim", "vt-opening"); vtSet(0); }
      document.body.classList.toggle('vtabs', on);
      document.getElementById('tabs-container').style.flexBasis = '';
      requestAnimationFrame(() => { markNarrowTabs(); updateTabFades(); revealActiveTab(false); reportMaxButton(); if (activeDrawer) positionSheet(); });
    }
    if (!vtTogglePending) document.body.classList.toggle('vt-open', on && !!g.vertical_tabs_open);
    vtTogglePending = false;
    const tg = document.getElementById('vt-toggle');
    if (tg) tg.title = document.body.classList.contains('vt-open') ? 'Collapse tabs' : 'Expand tabs';
    if (!on) { vtRun++; vtAnimating = false; document.body.classList.remove("vt-anim", "vt-opening"); vtSet(0); }
    else if (!vtAnimating && vtWidth() !== vtCurW) vtReport(true);
  }
  let vtTogglePending = false;
  function toggleVtabsOpen() {
    vtPeekEnd(true);
    document.body.classList.toggle('vt-open');
    vtTogglePending = true;
    vtReport(true);
    send('TOGGLE_GLOBAL:vertical_tabs_open');
  }
  // The icon rail widens over the page while the pointer rests on it (the page does not move).
  let vtPeekTimer = null, vtPeekOff = null;
  function vtPeekEnd(now) {
    const waiting = vtPeekTimer !== null;
    clearTimeout(vtPeekTimer); vtPeekTimer = null;
    if (!document.body.classList.contains('vt-peek')) {
      if (waiting) { document.body.classList.remove('vt-peeking'); send('VTABS_OVER:0'); }
      return;
    }
    clearTimeout(vtPeekOff);
    if (now) { document.body.classList.remove('vt-peek', 'vt-peeking'); send('VTABS_OVER:0'); return; }
    document.body.classList.add('vt-peeking');
    document.body.classList.remove('vt-peek');
    // The window keeps the wide strip until the rail has narrowed (0.2 s).
    vtPeekOff = setTimeout(() => { document.body.classList.remove('vt-peeking'); send('VTABS_OVER:0'); }, 210);
  }
  (function vtabRailInput() {
    const start = () => {
      const rail = document.getElementById('vtab-rail');
      const nav = document.querySelector('.nav-bar');
      if (!rail || !nav) return;
      rail.addEventListener('mouseenter', () => {
        if (!vtOn || vtWidth() === 232 || document.body.classList.contains('vt-peek')) return;
        clearTimeout(vtPeekOff); clearTimeout(vtPeekTimer);
        // The window makes room at once; the rail follows as soon as the pointer clearly stays.
        send('VTABS_OVER:232');
        document.body.classList.add('vt-peeking');
        vtPeekTimer = setTimeout(() => {
          vtPeekTimer = null;
          if (!vtOn || vtWidth() === 232) return;
          document.body.classList.add('vt-peek');
        }, 45);
      });
      rail.addEventListener('mouseleave', () => {
        if (activeDrawer === 'tabmenu' || activeDrawer === 'groupmenu' || activeDrawer === 'tabsearch') { clearTimeout(vtPeekTimer); return; }
        vtPeekEnd(false);
      });
      // Empty space in the rail and in the toolbar row moves the window, as the tab strip did.
      const drag = (e) => { if (e.button === 0 && (e.target === nav || e.target.classList.contains('nav-group'))) send('WIN_DRAG'); };
      nav.addEventListener('mousedown', (e) => { if (vtOn) drag(e); });
      nav.addEventListener('dblclick', (e) => { if (vtOn && (e.target === nav || e.target.classList.contains('nav-group'))) send('WIN_MAXIMIZE'); });
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
  })();


  // Scroll edges: marks each scrolling menu or list with edge-t / edge-b (more content above /
  // below) and has-head (its visible panel has a pinned title row). CSS draws the hairline or fade.
  const SCROLL_EDGE_SEL = '.sheet-scroll, .st-body, .lib-body, .ts-list, .palette-list, #vt-scroll';
  function scrollEdges(el) {
    const max = el.scrollHeight - el.clientHeight;
    el.classList.toggle('edge-t', max > 1 && el.scrollTop > 1);
    el.classList.toggle('edge-b', max > 1 && el.scrollTop < max - 1);
    if (el.classList.contains('sheet-scroll')) {
      el.classList.toggle('has-head', !!el.querySelector(':scope > div:not([style*="none"]) > .sheet-head:first-child'));
    }
  }
  let scrollEdgeQueued = false;
  function refreshScrollEdges() {
    if (scrollEdgeQueued) return;
    scrollEdgeQueued = true;
    requestAnimationFrame(() => { scrollEdgeQueued = false; document.querySelectorAll(SCROLL_EDGE_SEL).forEach(scrollEdges); });
  }
  document.addEventListener('scroll', (e) => {
    const el = e.target;
    if (el && el.nodeType === 1 && el.matches(SCROLL_EDGE_SEL)) scrollEdges(el);
  }, { capture: true, passive: true });
  window.addEventListener('resize', refreshScrollEdges);
  // Lists that change while open (search fields, folders, <details> sections).
  document.addEventListener('input', refreshScrollEdges, true);
  document.addEventListener('toggle', refreshScrollEdges, true);
  document.addEventListener('click', refreshScrollEdges, true);
  document.addEventListener('transitionend', refreshScrollEdges, true);

  // Report the toolbar's real height so the native layer places web pages flush beneath it.
  (function reportChromeHeight() {
    let last = 0;
    const measure = () => {
      const shell = document.querySelector('.chrome-shell');
      if (!shell) return;
      const h = Math.ceil(shell.getBoundingClientRect().bottom);
      if (h > 0 && h !== last) { last = h; document.documentElement.style.setProperty('--shell-h', h + 'px'); send('CHROME_H:' + h); }
    };
    const start = () => {
      const shell = document.querySelector('.chrome-shell');
      if (!shell) return;
      if (window.ResizeObserver) new ResizeObserver(measure).observe(shell);
      measure();
    };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
  })();

  let peekShownUrl = null;
  function renderPeek(state) {
    const layer = document.getElementById('peek-layer');
    const pk = state.peek;
    if (!pk) { layer.classList.remove('open'); peekShownUrl = null; return; }
    const [x, y, w, h] = pk.rect;
    const frame = document.getElementById('peek-frame');
    frame.style.left = x + 'px';
    frame.style.top = (y - 46) + 'px';
    frame.style.width = w + 'px';
    frame.style.height = (h + 46 + 6) + 'px';
    let host = '', rest = pk.url || '';
    try { const u = new URL(pk.url); host = u.host; rest = u.pathname + u.search; } catch (e) {}
    document.getElementById('peek-url').innerHTML = `<b>${escapeHtml(host)}</b>${escapeHtml(rest === '/' ? '' : rest)}`;
    if (!layer.classList.contains('open')) layer.classList.add('open');
    peekShownUrl = pk.url;
  }
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && document.getElementById('peek-layer').classList.contains('open')) send('PEEK_CLOSE');
  });

  let lastState = null;
  let pwEditing = null;
  const pwRevealed = new Map();
  window.__pwReveal = function (id, pw) {
    pwRevealed.set(id, pw);
    setTimeout(() => { pwRevealed.delete(id); if (lastState) renderPasswords(lastState); }, 30000);
    if (lastState) renderPasswords(lastState);
  };
  function pwHost(o) { try { return new URL(o).host.replace(/^www\./, ''); } catch (e) { return o; } }
  function renderPwOffer(state) {
    const el = document.getElementById('pw-offer');
    const o = state.pw_offer;
    if (!o) { el.style.display = 'none'; el.dataset.k = ''; return; }
    const k = o.origin + '|' + o.username + '|' + o.kind;
    if (el.dataset.k === k) return;
    el.dataset.k = k;
    const verb = o.kind === 'Update' ? 'Update password' : 'Save password';
    el.title = o.username ? o.username + ' on ' + pwHost(o.origin) : pwHost(o.origin);
    el.innerHTML = `<span class="t">🔑 ${verb} for <b>${escapeHtml(pwHost(o.origin))}</b>?</span>
      <button class="save" onclick="send('PW_SAVE')">${o.kind === 'Update' ? 'Update' : 'Save'}</button>
      ${o.kind === 'Update' ? '' : `<button class="text-btn" onclick="send('PW_NEVER')" title="Never offer for this site">Never</button>`}
      <button class="icon-btn" onclick="send('PW_DISMISS')" title="Not now">${SVG_X}</button>`;
    el.style.display = 'flex';
  }
  function renderPermOffer(state) {
    const el = document.getElementById('perm-offer');
    const o = state.perm_prompt;
    if (!o) { el.style.display = 'none'; el.dataset.k = ''; return; }
    const k = String(o.id);
    if (el.dataset.k === k) return;
    el.dataset.k = k;
    el.title = o.origin + (o.private ? ' (private tab: not remembered)' : '');
    el.innerHTML = `<span class="t">${escapeHtml(o.icon)} <b>${escapeHtml(o.host)}</b> wants to ${escapeHtml(o.label)}</span>
      <button class="deny" onclick="send('PERM_DECIDE:${o.id}|block')">Block</button>
      <button class="save" onclick="send('PERM_DECIDE:${o.id}|allow')">Allow</button>`;
    el.style.display = 'flex';
  }
  function renderPermissions(state) {
    const list = document.getElementById('perm-list');
    if (!list) return;
    const items = state.permissions || [];
    const sig = JSON.stringify(items);
    if (list.dataset.sig === sig) return;
    list.dataset.sig = sig;
    if (!items.length) {
      list.innerHTML = '<div class="meta" style="text-align:center;padding:20px 8px;">No site has asked yet.</div>';
      return;
    }
    const bySite = new Map();
    items.forEach(e => { if (!bySite.has(e.origin)) bySite.set(e.origin, []); bySite.get(e.origin).push(e); });
    list.innerHTML = '<div class="dl-group">' + Array.from(bySite.entries()).map(([origin, rows]) => {
      const o = escapeHtml(origin); // read back through dataset, so plain HTML escaping
      return `<div class="perm-site" title="${o}"><span>${escapeHtml(pwHost(origin))}</span>
          <button class="text-btn" onclick="send('PERM_RESET_SITE:' + this.dataset.o)" data-o="${o}" title="Forget every decision for this site">Reset</button></div>` +
        rows.map(e => `<div class="perm-row" data-k="${o}|${escapeHtml(e.kind)}">
          <span>${escapeHtml(e.icon)}</span><span class="lbl">${escapeHtml(e.label.charAt(0).toUpperCase() + e.label.slice(1))}</span>
          <span class="perm-seg" data-o="${o}" data-k="${escapeHtml(e.kind)}">
            <button class="${e.decision === 'allow' ? 'on' : ''}" onclick="permSet(this.parentNode,'allow')">Allow</button>
            <button class="${e.decision === 'block' ? 'on' : ''}" onclick="permSet(this.parentNode,'block')">Block</button>
          </span>
          <button class="icon-btn" onclick="permSet(this.previousElementSibling,'reset')" title="Ask next time">${SVG_X}</button>
        </div>`).join('');
    }).join('') + '</div>';
  }
  // Content Blocker panel.
  const CB_GROUPS = ['Brave', 'Ads', 'Privacy', 'Security', 'Annoyances', 'Regional', 'Fixes'];
  function renderBlocker(state) {
    const f = state.filters;
    const list = document.getElementById('cb-lists');
    if (!f || !list) return;
    document.getElementById('cb-status').textContent = (f.busy ? 'Updating\u2026 ' : '') + (f.status || '');
    const nt = document.getElementById('cb-notice');
    nt.textContent = f.notice || '';
    nt.style.display = f.notice ? '' : 'none';
    document.getElementById('cb-update').disabled = !!f.busy;
    const auto = document.getElementById('cb-auto');
    auto.classList.toggle('on', !!f.auto_update);
    auto.setAttribute('aria-checked', String(!!f.auto_update));
    const iv = document.getElementById('cb-interval');
    if (document.activeElement !== iv) iv.value = String(f.interval_days);
    document.getElementById('cb-interval-row').style.opacity = f.auto_update ? '' : '0.45';
    iv.disabled = !f.auto_update;
    document.getElementById('cb-user-count').textContent = f.user_rules ? `(${f.user_rules})` : '';
    const sig = JSON.stringify(f.lists) + f.busy;
    if (list.dataset.sig === sig) return;
    list.dataset.sig = sig;
    list.innerHTML = CB_GROUPS.map(g => {
      const rows = f.lists.filter(l => l.group === g);
      if (!rows.length) return '';
      return `<div class="sh">${escapeHtml(g)}</div><div class="sg">` + rows.map(l => {
        const note = l.on && l.included_in ? 'Contained in ' + l.included_in : (l.on && !l.have ? 'Downloading\u2026' : '');
        return `<div class="sr" data-k="${escapeHtml(l.id)}"><div class="sr-t"><b>${escapeHtml(l.name)}</b>${note ? `<i>${escapeHtml(note)}</i>` : ''}</div>
          <button class="switch ${l.on ? 'on' : ''}" role="switch" aria-checked="${l.on}" aria-label="${escapeHtml(l.name)}"
            data-id="${escapeHtml(l.id)}" onclick="this.classList.toggle('on'); send('FILTER_LIST:' + this.dataset.id + '|' + (this.classList.contains('on') ? 1 : 0))"><i></i></button></div>`;
      }).join('') + '</div>';
    }).join('');
  }
  let cbDirty = false;
  function cbUserDirty(d) {
    cbDirty = d;
    document.getElementById('cb-save').disabled = !d;
    document.getElementById('cb-revert').disabled = !d;
  }
  window.__setUserFilters = function (text) {
    const ta = document.getElementById('cb-user');
    if (!ta) return;
    ta.value = typeof text === 'string' ? text : '';
    cbUserDirty(false);
  };
  function cbSaveUser() {
    send('FILTERS_USER_SAVE:' + document.getElementById('cb-user').value);
    cbUserDirty(false);
  }
  function startPicker() {
    closeDrawer();
    send('PICK_ELEMENT');
  }
  function permSet(seg, d) { send('PERM_SET:' + seg.dataset.o + '|' + seg.dataset.k + '|' + d); }
  function renderPasswords(state) {
    const list = document.getElementById('pw-list');
    if (!list) return;
    document.getElementById('pw-status').textContent = state.pw_status || '';
    document.getElementById('pw-del-csv').style.display = state.pw_csv_pending ? '' : 'none';
    const q = (document.getElementById('pw-search').value || '').trim().toLowerCase();
    const items = (state.passwords || []).filter(c => !q || c.origin.toLowerCase().includes(q) || c.username.toLowerCase().includes(q));
    // Redraw only when something visible changed (state pushes are frequent; an edit box must keep its text).
    const sig = JSON.stringify([items, q, pwEditing, Array.from(pwRevealed.entries())]);
    if (list.dataset.sig === sig) return;
    list.dataset.sig = sig;
    if (!items.length) {
      list.innerHTML = `<div class="meta" style="text-align:center;padding:20px 8px;">${(state.passwords || []).length ? 'No matches.' : 'No saved passwords yet.<br>Sign in to a site and choose Save, or import a CSV.'}</div>`;
      return;
    }
    const EYE = '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/></svg>';
    const COPY = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>';
    const EDIT = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/></svg>';
    list.innerHTML = '<div class="dl-group">' + items.slice(0, 400).map(c => {
      const host = pwHost(c.origin);
      const shown = pwRevealed.get(c.id);
      const editing = pwEditing === c.id;
      return `<div class="pw-row-wrap" data-k="pw${c.id}">
        <div class="pw-row" title="${escapeHtml(c.origin)}">
          <div class="pw-av">${escapeHtml(host.charAt(0).toUpperCase())}</div>
          <div class="pw-main">
            <div class="pw-host">${escapeHtml(host)}</div>
            <div class="pw-user">${escapeHtml(c.username || '(no username)')}${shown !== undefined ? ` \u00b7 <span class="pw-secret">${escapeHtml(shown)}</span>` : ''}</div>
          </div>
          <div class="dl-actions">
            <button class="icon-btn" onclick="send('PW_COPY_USER:${c.id}')" title="Copy username">@</button>
            <button class="icon-btn" onclick="send('PW_COPY:${c.id}')" title="Copy password">${COPY}</button>
            <button class="icon-btn ${shown !== undefined ? 'primary' : ''}" onclick="${shown !== undefined ? `pwRevealed.delete(${c.id}); renderPasswords(lastState)` : `send('PW_REVEAL:${c.id}')`}" title="${shown !== undefined ? 'Hide' : 'Show password'}">${EYE}</button>
            <button class="icon-btn" onclick="pwEditing = ${editing ? 'null' : c.id}; renderPasswords(lastState)" title="Edit">${EDIT}</button>
            <button class="icon-btn" onclick="askConfirm('Delete password?', 'Delete the saved password for ${encodeAttr(c.username || host)} on ${encodeAttr(host)}?', 'Delete').then(ok => { if (ok) send('PW_DELETE:${c.id}'); })" title="Delete">${SVG_X}</button>
          </div>
        </div>
        ${editing ? `<div class="pw-edit">
          <input class="text-box" id="pw-e-u-${c.id}" value="${escapeHtml(c.username)}" placeholder="Username" />
          <input class="text-box" id="pw-e-p-${c.id}" type="password" placeholder="New password" />
          <div style="display:flex;gap:6px;justify-content:flex-end;">
            <button class="text-btn" onclick="pwEditing = null; renderPasswords(lastState)">Cancel</button>
            <button class="pill-btn pill-blue" onclick="pwSaveEdit(${c.id})">Save</button>
          </div>
        </div>` : ''}
      </div>`;
    }).join('') + '</div>';
  }
  function pwSaveEdit(id) {
    const u = document.getElementById('pw-e-u-' + id).value;
    const p = document.getElementById('pw-e-p-' + id).value;
    if (!p) { document.getElementById('pw-status').textContent = 'Enter the new password.'; return; }
    pwEditing = null;
    pwRevealed.delete(id);
    send('PW_EDIT:' + id + '|' + JSON.stringify({ u, p }));
  }

  // New Tab: draw the start page first, then ask for the tab, so the window never shows an empty frame
  // while the toolbar grows to full height.
  let pendingHomeUntil = 0;
  function openNewTab() {
    pendingHomeUntil = Date.now() + 700;
    const hc = document.getElementById('home-canvas');
    if (hc) { hc.classList.add('active'); homeEnter(hc); }
    // Keep the Favorites bar as the setting has it, so it neither flashes nor vanishes.
    document.getElementById('bookmarks-strip').style.display = favoritesBarOn(lastState) ? '' : 'none';
    window.__focusHomeSearch();
    send('NEW_TAB');
  }
  // ---------------------------------------------------------------- Extensions
  const PUZZLE_SVG = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"/></svg>';
  function extIcon(e, size) {
    const initial = (Array.from(String(e.name || '?').trim())[0] || '?').toUpperCase();
    return e.icon ? `<img src="${escapeHtml(e.icon)}" alt="">` : `<span class="ph" style="${size ? 'width:' + size + 'px;height:' + size + 'px' : ''}">${escapeHtml(initial)}</span>`;
  }
  function renderExtensions(state) {
    const list = state.extensions || [];
    // Toolbar: enabled extensions with a popup (up to 4), then the puzzle button for the panel.
    const bar = document.getElementById('ext-bar');
    const shown = list.filter(e => e.enabled && e.popup).slice(0, 4);
    const barHtml = list.length ? shown.map(e =>
      `<button class="tb ext-ic" title="${escapeHtml(e.name)}" onclick="send('EXT_OPEN:${encodeAttr(e.id)}|popup')">${extIcon(e)}</button>`).join('') +
      `<button class="tb ext-ic" id="ext-puzzle" title="Extensions" onclick="toggleDrawer('extensions', this)">${PUZZLE_SVG}</button>` : '';
    if (bar.dataset.h !== barHtml) { bar.dataset.h = barHtml; bar.innerHTML = barHtml; }
    bar.classList.toggle('on', list.length > 0);
    // Panel.
    if (state.ext_notice) {
      const n = document.getElementById('ext-notice');
      n.textContent = state.ext_notice;
      n.classList.add('on');
      clearTimeout(renderExtensions.t);
      renderExtensions.t = setTimeout(() => n.classList.remove('on'), 8000);
    }
    const el = document.getElementById('ext-list');
    const html = list.length ? list.map(e => `<div class="ext-row ${e.enabled ? '' : 'off'}" data-k="${escapeHtml(e.id)}">
        <div class="ic">${extIcon(e, 36)}</div>
        <div class="tx">
          <div class="nm" title="${escapeHtml(e.name)}">${escapeHtml(e.name)}${e.version ? ` <span class="ds" style="display:inline">${escapeHtml(e.version)}</span>` : ''}</div>
          ${e.description ? `<div class="ds" title="${escapeHtml(e.description)}">${escapeHtml(e.description)}</div>` : ''}
          ${e.next ? `<div class="ds" style="white-space:normal">${e.asks.length
              ? `Version ${escapeHtml(e.next)} also asks for: ${escapeHtml(e.asks.slice(0, 8).join(', '))}${e.asks.length > 8 ? ' and more' : ''}.`
              : `Version ${escapeHtml(e.next)} is ready and is used from the next start.`}</div>` : ''}
          <div class="acts">
            ${e.next && e.asks.length ? `<button onclick="send('EXT_SET:${encodeAttr(e.id)}|update')">Allow and Update</button>` : ''}
            ${e.popup && e.enabled ? `<button onclick="send('EXT_OPEN:${encodeAttr(e.id)}|popup')">Open</button>` : ''}
            ${e.options && e.enabled ? `<button onclick="send('EXT_OPEN:${encodeAttr(e.id)}|options')">Settings</button>` : ''}
            <button class="rm" onclick="extRemove('${encodeAttr(e.id)}')">Remove</button>
          </div>
        </div>
        <button class="switch ${e.enabled ? 'on' : ''}" role="switch" aria-checked="${e.enabled}" aria-label="Enable ${escapeHtml(e.name)}"
          onclick="this.classList.toggle('on'); send('EXT_SET:${encodeAttr(e.id)}|' + (this.classList.contains('on') ? 'enable' : 'disable'))"><i></i></button>
      </div>`).join('') : '<div class="meta" style="text-align:center;padding:18px 8px;">No extensions yet.</div>';
    if (el.dataset.h !== html) { el.dataset.h = html; el.innerHTML = html; }
  }
  // Mirrors extensions::store_extension: a Chrome Web Store / Edge Add-ons detail page.
  function storeExtension(url) {
    let u; try { u = new URL(url); } catch (e) { return null; }
    if (u.protocol !== 'https:') return null;
    const seg = u.pathname.split('/').filter(Boolean);
    const h = u.hostname.toLowerCase();
    let rest = null;
    if (h === 'chromewebstore.google.com' && seg[0] === 'detail') rest = seg.slice(1);
    else if (h === 'chrome.google.com' && seg[0] === 'webstore' && seg[1] === 'detail') rest = seg.slice(2);
    else if (h === 'microsoftedge.microsoft.com' && seg[0] === 'addons' && seg[1] === 'detail') rest = seg.slice(2);
    if (!rest) return null;
    return rest.slice().reverse().find(x => /^[a-p]{32}$/.test(x)) || null;
  }
  function storeAdd() {
    const url = document.getElementById('store-add').dataset.url;
    if (!url) return;
    const installed = (lastState.extensions || []).some(e => e.id === storeExtension(url) || e.store_id === storeExtension(url));
    if (installed) { askNotice('Already added', 'This extension is already in Shunno. Manage it from the Extensions panel.'); return; }
    askConfirm('Add this extension to Shunno?', 'Shunno downloads it from the store and installs it. It can read and change the sites it lists in its permissions.', 'Add Extension', false)
      .then(ok => { if (ok) send('EXT_STORE:' + url); });
  }
  function extRemove(id) {
    const e = (lastState.extensions || []).find(x => x.id === id);
    if (e) askConfirm('Remove extension?', `Remove "${e.name}"? Its settings and data are deleted.`, 'Remove').then(ok => { if (ok) send('EXT_SET:' + id + '|remove'); });
  }

  // One place for browser shortcuts: the toolbar's keydown and pages (via the native hook) both land here.
  function runShortcut(id) {
    switch (id) {
      case 'new-tab': openNewTab(); break;
      case 'new-window': send('NEW_WINDOW'); break;
      case 'reopen-tab': send('REOPEN_CLOSED_TAB'); break;
      case 'close-tab': send('CLOSE_ACTIVE_TAB'); break;
      case 'next-tab': send('NEXT_TAB'); break;
      case 'prev-tab': send('PREV_TAB'); break;
      case 'focus-url': { const u = document.getElementById('url-input'); u.focus(); u.select(); break; }
      case 'palette': openPalette(); break;
      case 'settings': openSettings('general'); break;
      case 'find': toggleDrawer('find', document.getElementById('btn-controls')); setTimeout(() => document.getElementById('find-input').focus(), 50); break;
      case 'downloads': toggleDrawer('downloads', document.getElementById('btn-downloads')); break;
      case 'reader': send('READER_MODE'); break;
      case 'bookmark': bookmarkCurrentPage(); break;
      case 'save-page': send('SAVE_OFFLINE_HTML'); break;
      case 'sleep-tabs': send('SLEEP_INACTIVE_TABS'); break;
      case 'bookmarks-bar': send('TOGGLE_GLOBAL:favorites_bar'); break;
      case 'history': case 'bookmarks': {
        const v = id === 'history' ? 'history' : 'bookmarks';
        if (activeDrawer !== 'bookmarks') toggleDrawer('bookmarks', document.getElementById('btn-library'));
        setLibView(v);
        setTimeout(() => { const q = document.getElementById('lib-search'); if (q) q.focus(); }, 50);
        break;
      }
      case 'tab-search': if (activeDrawer !== 'tabsearch') toggleDrawer('tabsearch', document.getElementById('btn-tabsearch')); break;
    }
  }
  window.__shunnoShortcut = runShortcut;
  window.__focusHomeSearch = function () {
    const i = document.getElementById('home-search-input');
    if (i) { i.focus(); i.select(); }
  };

  // Called by the native side just before it opens a New Tab it initiated (e.g. Ctrl+T inside a page).
  // New Tab page: search field and Favorites settle in, one after another.
  function homeEnter(hc) {
    const hero = hc.querySelectorAll('.home-hero > *');
    motionCascade(hero, { from: 'translateY(10px) scale(0.985)', step: 40, duration: 380 });
    setTimeout(() => motionCascade(hc.querySelectorAll('.fav-tile'), { from: 'translateY(8px) scale(0.94)', step: 16, duration: 340 }), 60);
  }
  // Leaving the New Tab page: keep drawing it until the page underneath has drawn (native asks).
  window.__holdHome = function (ms) {
    pendingHomeUntil = Math.max(pendingHomeUntil, Date.now() + ms);
    setTimeout(() => { if (lastState) window.renderChromeState(lastState); }, ms + 10);
  };
  window.__showHomeNow = function () {
    pendingHomeUntil = Date.now() + 700;
    const hc = document.getElementById('home-canvas');
    if (hc) { hc.classList.add('active'); homeEnter(hc); }
    document.getElementById('bookmarks-strip').style.display = favoritesBarOn(lastState) ? '' : 'none';
  };
  function favoritesBarOn(state) {
    if (!state || !state.global || !state.global.show_favorites_bar) return false;
    return (state.bookmarks || []).some(b => (b.folder || FAV) === FAV);
  }

  // Writes a list only when it changed: most updates carry the same one, and a rewrite costs a new
  // layout and replaces buttons that may be under the pointer.
  const drawnHtml = new WeakMap();
  function setHtml(el, html) { if (drawnHtml.get(el) !== html) { drawnHtml.set(el, html); el.innerHTML = html; } }

  // Downloads list: also called directly by the filters, so they respond without a native round trip.
  // Drawn only while its panel is open: updates arrive every 750 ms during a download, and this is the
  // largest part of one. Opening the panel draws it (toggleDrawer).
  function renderDownloadsList(state) {
    if (!state || activeDrawer !== 'downloads') return;
    // Total speed, in the panel's header.
    const totalSpeed = state.downloads.filter(d => d.status === 'DOWNLOADING').reduce((acc, d) => acc + (d.speed_bps || 0), 0);
    document.getElementById('dl-live-speed').textContent = totalSpeed > 0 ? '· ' + fmtBytes(totalSpeed) + '/s' : '';

    const statusBar = document.getElementById('dl-status-bar');
    statusBar.innerHTML = DL_STATUS_GROUPS.map(([k, label, f]) => {
      const n = state.downloads.filter(f).length;
      return `<button class="${activeDlStatus === k ? 'on' : ''}" onclick="setDlStatus('${k}')">${label}${k !== 'all' && n ? `<span class="n">${n}</span>` : ''}</button>`;
    }).join('');

    const dlCats = ['All', 'Videos', 'Audio', 'Lossless Audio', 'Archives', 'Programs', 'Documents'];
    const catBar = document.getElementById('dl-category-bar');
    catBar.style.display = state.downloads.length >= 6 ? '' : 'none';
    if (catBar.style.display === 'none') activeDlCategory = 'All';
    catBar.innerHTML = dlCats.map(c => `
      <button class="folder-pill ${activeDlCategory === c ? 'active' : ''}"
              onclick="activeDlCategory = '${c}'; renderDownloadsList(lastState);">${c}</button>
    `).join('');

    const statusFilter = (DL_STATUS_GROUPS.find(g => g[0] === activeDlStatus) || DL_STATUS_GROUPS[0])[2];
    const visibleDownloads = state.downloads.filter(d => statusFilter(d) && (activeDlCategory === 'All' || d.category === activeDlCategory));
    const listEl = document.getElementById('downloads-list');
    if (visibleDownloads.length === 0) {
      listEl.innerHTML = state.downloads.length === 0
        ? '<div class="meta" style="text-align:center;padding:22px 8px;">No downloads.<br>Hover a video or file to download it, or search this page for downloadable files.</div>'
        : '<div class="meta" style="text-align:center;padding:18px 8px;">Nothing here.</div>';
    } else {
      listEl.innerHTML = '<div class="dl-group">' + visibleDownloads.map(d => {
        const known = d.total_bytes > 0;
        const pct = d.status === 'COMPLETED' ? 100 : (known ? Math.min(100, d.downloaded_bytes * 100 / d.total_bytes) : 0);
        const ofTotal = known ? `${fmtBytes(d.downloaded_bytes)} of ${fmtBytes(d.total_bytes)}` : fmtBytes(d.downloaded_bytes);
        const ext = ((String(d.file_name).match(/\.([A-Za-z0-9]{1,5})$/) || [])[1] || 'FILE').toUpperCase();
        let sub = '', subCls = '', bar = '';
        switch (d.status) {
          case 'DOWNLOADING': {
            const eta = known && d.speed_bps > 0 ? fmtEta((d.total_bytes - d.downloaded_bytes) / d.speed_bps) : '';
            sub = `${ofTotal} \u2014 ${fmtBytes(d.speed_bps)}/s${eta ? ' \u00b7 ' + eta : ''}`;
            bar = `<div class="dl-bar"><i style="width:${known ? pct : 8}%"></i></div>`;
            break;
          }
          case 'QUEUED': sub = 'Waiting\u2026'; bar = '<div class="dl-bar paused"><i style="width:0%"></i></div>'; break;
          case 'MUXING': sub = /audio\]/i.test(d.segment_map || '') ? 'Converting audio\u2026' : 'Merging audio and video\u2026'; bar = '<div class="dl-bar"><i style="width:100%"></i></div>'; break;
          case 'PAUSED': sub = `Paused \u2014 ${ofTotal}`; bar = `<div class="dl-bar paused"><i style="width:${pct}%"></i></div>`; break;
          case 'FAILED': sub = d.error_message || 'Failed'; subCls = 'err'; break;
          case 'COMPLETED': sub = `${fmtBytes(d.total_bytes > 0 ? d.total_bytes : d.downloaded_bytes)} \u00b7 ${(d.url.match(/^https?:\/\/([^/]+)/) || [])[1] || ''}`; break;
          default: sub = d.status;
        }
        const tip = `${d.category}${d.supports_ranges ? ' \u00b7 ' + d.threads + ' connections' : ''}${d.segment_map ? ' ' + d.segment_map : ''}${d.sha256 ? '\nSHA-256 ' + d.sha256 : ''}`;
        const actions =
          d.status === 'DOWNLOADING' || d.status === 'QUEUED'
            ? `<button class="icon-btn" onclick="send('DL_PAUSE:${d.id}')" title="Pause">${SVG_PAUSE}</button>`
          : d.status === 'PAUSED' || d.status === 'FAILED'
            ? `<button class="icon-btn primary" onclick="send('DL_RESUME:${d.id}')" title="${d.status === 'FAILED' ? 'Retry' : 'Resume'}">${SVG_RESUME}</button>
               <button class="icon-btn" onclick="askText('Paste a fresh link for this file', '${encodeAttr(d.url)}', 'Use Link').then(u => { if (u && u.trim()) send('DL_FIX:${d.id}|' + u.trim()); })" title="Use a new link">${SVG_LINK}</button>`
          : d.status === 'COMPLETED'
            ? `<button class="icon-btn primary" onclick="send('DL_OPEN:${encodeAttr(d.saved_path || '')}')" title="Open">${SVG_OPEN}</button>
               <button class="icon-btn" onclick="send('DL_SHOW:${encodeAttr(d.saved_path || '')}')" title="Show in folder">${SVG_REVEAL}</button>`
            : '';
        // A finished file opens from its icon or name, as in Safari's and Chrome's download lists.
        const openAttr = d.status === 'COMPLETED' && d.saved_path
          ? ` role="button" tabindex="0" onclick="send('DL_OPEN:${encodeAttr(d.saved_path)}')" onkeydown="if(event.key==='Enter')this.click()"` : '';
        return `
          <div class="dl-row${openAttr ? ' done' : ''}" data-k="dl${d.id}" title="${escapeHtml(tip)}">
            <div class="dl-icon ${dlIconClass(d.category)}"${openAttr}><b>${escapeHtml(ext)}</b></div>
            <div class="dl-main">
              <div class="dl-name"${openAttr}>${escapeHtml(d.file_name)}</div>
              ${bar}
              <div class="dl-sub ${subCls}">${escapeHtml(sub)}</div>
            </div>
            <div class="dl-actions">${actions}<button class="icon-btn" onclick="send('DL_DEL:${d.id}')" title="Remove from list">${SVG_X}</button></div>
          </div>`;
      }).join('') + '</div>';
    }
  }

  window.renderChromeState = function(state) {
    // Bookmarks and history come only when they changed; otherwise the ones here still hold.
    if (!state.bookmarks || !state.history) {
      const known = !!lastState && !lastState.__partial;
      if (!known) send('STATE_FULL');
      state.bookmarks = known ? lastState.bookmarks : [];
      state.history = known ? lastState.history : [];
      state.__partial = !known;
    } else if (activeDrawer === 'bookmarks' && libView === 'history') {
      send('HISTORY_GET');
    } else {
      allHistory = null;
    }
    lastState = state;
    window.__shunnoLastState = state;
    window.__shunnoSplitTabIdx = (typeof state.split_tab === 'number') ? state.split_tab : -1;
    const spBtn = document.getElementById('btn-split-toggle');
    if (spBtn) {
      const splitOn = window.__shunnoSplitTabIdx >= 0;
      spBtn.classList.toggle('on', splitOn);
      spBtn.setAttribute('aria-pressed', String(splitOn));
    }
    const wantDark = !!state.global.full_dark_mode;
    if (document.body.classList.contains('dark') !== wantDark) applyTheme(wantDark);
    applyWindowState(!!state.is_maximized);
    if (snapNative !== !!state.snap_native) {
      snapNative = !!state.snap_native;
      const mb = document.getElementById('btn-max');
      if (mb) mb.classList.toggle('native-max', snapNative);
    }
    // Position and colours can change with layout, maximize and theme (after its cross-fade).
    requestAnimationFrame(reportMaxButton);
    setTimeout(reportMaxButton, 450);

    document.getElementById('version-badge').textContent = state.version || '';
    {
      const k = state.update_kind || '';
      const due = k === 'ready' || k === 'available' || k === 'silent';
      const upBtn = document.getElementById('btn-update');
      upBtn.textContent = k === 'ready' ? 'Restart to Update' : k === 'available' ? 'Get Update' : k === 'silent' ? 'Release Page' : 'Check Now';
      upBtn.className = due ? 'sb pri' : 'sb';
      upBtn.onclick = runUpdate;
      document.getElementById('update-label').textContent = state.update_label || (k === 'uptodate' ? 'Up to date' : k === 'failed' ? 'The last check failed' : '');
      document.getElementById('menu-update').style.display = due ? '' : 'none';
      document.getElementById('menu-update-t').textContent = k === 'ready' ? 'Restart to Update' : k === 'silent' ? 'No News About Updates' : 'Update Available';
    }
    document.body.classList.toggle('fullscreen', !!state.is_fullscreen);
    if (!state.is_fullscreen) document.getElementById('fs-note').classList.remove('on');

    const reopenBtn = document.getElementById('btn-reopen-tab');
    if (reopenBtn) {
      reopenBtn.style.display = state.has_closed_tabs ? 'inline-flex' : 'none';
    }

    // "Installed!" is the last status an install reports.
    const tool = (id, status, ready) => {
      const b = document.getElementById(id);
      b.textContent = ready ? 'Installed' : status || 'Install';
      b.disabled = ready;
    };
    tool('btn-ffmpeg-setup', state.ffmpeg_status, !!state.ffmpeg_available);
    tool('btn-ytdlp-setup', state.ytdlp_status, ['Ready', 'Installed!'].includes(state.ytdlp_status));
    const trEl = document.getElementById('translate-select');
    if (!trEl.options.length) trEl.innerHTML = '<option value="system">Language of Windows</option>' + LANGS.map(l => `<option value="${l[0]}">${l[1]}</option>`).join('');
    if (document.activeElement !== trEl) trEl.value = state.global.translate_to || 'system';
    const translated = isTranslated(state.active_url);
    document.getElementById('menu-translate-t').textContent = translated ? 'Show Original' : 'Translate Page';
    document.getElementById('menu-translate').style.display = /^https?:/.test(state.active_url || '') ? '' : 'none';
    const unloadEl = document.getElementById('unload-select');
    if (document.activeElement !== unloadEl) unloadEl.value = String(state.global.unload_after_mins ?? 60);
    const archEl = document.getElementById('auto-archive-select');
    if (archEl && document.activeElement !== archEl) archEl.value = String(state.global.auto_archive_hours || 0);
    const thrEl = document.getElementById('dl-threads-select');
    if (document.activeElement !== thrEl) thrEl.value = String(state.global.default_threads || 16);
    const maxConcEl = document.getElementById('max-conc-select');
    if (maxConcEl) maxConcEl.value = String(state.global.max_concurrent_downloads || 3);
    const onCompEl = document.getElementById('on-complete-select');
    if (onCompEl) onCompEl.value = state.global.on_queue_complete || 'NONE';
    const dlDir = state.downloads_dir || '';
    document.getElementById('dl-dir-name').textContent = dlDir.split(/[\\/]/).filter(Boolean).pop() || 'Downloads';
    const dlPath = document.getElementById('dl-dir-path');
    dlPath.textContent = dlDir;
    dlPath.title = dlDir;
    document.getElementById('btn-dl-dir-reset').style.display = state.global.custom_downloads_dir ? '' : 'none';

    const findBadge = document.getElementById('find-count-badge');
    if (findBadge) {
      findBadge.textContent = (state.find_current || 0) + ' / ' + (state.find_total || 0);
    }

    applyVerticalTabs(state);
    refreshScrollEdges();
    // Static, flicker-free tab updates
    syncTabsStatic(state.tabs, state.active_tab);

    // Zoom pill indicator
    const zoomBadge = document.getElementById('zoom-badge');
    const zPct = Math.round((state.active_zoom || 1.0) * 100);
    if (zPct !== 100) {
      zoomBadge.style.display = 'inline-block';
      zoomBadge.textContent = zPct + '%';
    } else {
      zoomBadge.style.display = 'none';
    }

    // Home page canvas visibility when on shunno://newtab
    // Until the native side confirms, keep showing the New Tab page we opened optimistically.
    const isHome = state.active_url === 'shunno://newtab' || Date.now() < pendingHomeUntil;
    // The Favorites bar (off unless turned on in the menu settings) shows on every page, New Tab included,
    // as Safari does; it never shows as an empty strip.
    const favs = (state.bookmarks || []).filter(b => (b.folder || FAV) === FAV);
    const bmStrip = document.getElementById('bookmarks-strip');
    const barOn = favoritesBarOn(state);
    bmStrip.style.display = barOn ? '' : 'none';
    const barHtml = barOn ? favs.slice(0, 30).map(b => `
      <button class="bm-chip" data-k="${escapeHtml(b.url)}" onclick="send('NAV:${encodeAttr(b.url)}')" onauxclick="if(event.button===1) send('NAV_NEW_TAB:${encodeAttr(b.url)}')"
              oncontextmenu="event.preventDefault(); editBookmarkByUrl('${encodeAttr(b.url)}')" title="${escapeHtml(b.title)}\n${escapeHtml(b.url)}">${siteIcon(b.url, b.title, 'chip-ic')}<span>${escapeHtml(b.title)}</span></button>`).join('') : '';
    if (bmStrip.dataset.h !== barHtml) { bmStrip.dataset.h = barHtml; bmStrip.innerHTML = barHtml; }
    const homeCanvas = document.getElementById('home-canvas');
    if (isHome) {
      homeCanvas.classList.add('active');
      const grid = document.getElementById('home-shortcuts-grid');
      // Shortcuts are their own list, not bookmarks (as in Firefox and Brave).
      const shortcuts = (state.global && state.global.quick_shortcuts) || [];
      const gridHtml = `<div class="fav-title">Shortcuts</div><div class="fav-grid">` + shortcuts.slice(0, 24).map((b, i) => `
        <div class="fav-tile" data-k="${escapeHtml(b.url)}" role="button" tabindex="0" onclick="send('NAV:${encodeAttr(b.url)}')" onauxclick="if(event.button===1) send('NAV_NEW_TAB:${encodeAttr(b.url)}')"
             oncontextmenu="event.preventDefault(); shortcutSheet(${i})" title="${escapeHtml(b.url)}">
          <button class="fav-x" onclick="event.stopPropagation(); send('DEL_SHORTCUT:${i}')" title="Remove shortcut">✕</button>
          ${siteIcon(b.url, b.title, 'fav-ic')}
          <div class="fav-label">${escapeHtml(b.title)}</div>
        </div>`).join('') + (shortcuts.length >= 24 ? '' : `
        <div class="fav-tile add" role="button" tabindex="0" onclick="shortcutSheet(-1)" title="Add a shortcut">
          <span class="fav-ic plus"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5v14"/></svg></span>
          <div class="fav-label">Add</div>
        </div>`) + `</div>`;
      if (grid.dataset.h !== gridHtml) { grid.dataset.h = gridHtml; grid.innerHTML = gridHtml; }
    } else {
      homeCanvas.classList.remove('active');
    }

    const seBtn = document.getElementById('engine-logo-btn');
    const seMenu = document.getElementById('engine-menu');
    if (state.global.search_engines && state.global.search_engines.length > 0) {
      const activeSe = state.global.search_engines[state.global.active_search_engine] || state.global.search_engines[0];
      setHtml(seBtn, getEngineLogoSvg(activeSe.name));
      seBtn.title = 'Search Engine: ' + activeSe.name;
      setHtml(seMenu, state.global.search_engines.map((se, i) => `
        <button class="engine-opt ${i === state.global.active_search_engine ? 'active' : ''}"
                onclick="send('SET_SEARCH_ENGINE:${i}'); closeEngineMenu();">
          ${getEngineLogoSvg(se.name)}
          <span>${escapeHtml(se.name)}</span>
        </button>
      `).join(''));
    }

    drawAddress(isHome ? '' : (state.active_url || ''), state.active_site || '');
    document.getElementById('not-secure').style.display = state.insecure ? '' : 'none';
    const busy = !!state.loading && !isHome, again = document.getElementById('btn-reload');
    document.querySelector('.firefox-capsule').classList.toggle('loading', busy);
    again.classList.toggle('busy', busy);
    again.title = busy ? 'Stop' : 'Reload (Ctrl+R)';
    document.getElementById('btn-back').disabled = state.can_back === false;
    document.getElementById('btn-forward').disabled = state.can_forward === false;

    // Downloads: always in the toolbar; while some run, a ring shows
    // their combined progress and the badge counts them.
    const dlBtn = document.getElementById('btn-downloads');
    const running = state.downloads.filter(d => d.status === 'DOWNLOADING' || d.status === 'QUEUED' || d.status === 'MUXING');
    const dlCount = document.getElementById('dl-count');
    const dlN = running.length ? String(running.length) : '';
    if (dlCount.textContent !== dlN) dlCount.textContent = dlN;
    // Always shown: the download manager is one of Shunno's main tools.
    dlBtn.classList.toggle('active', running.length > 0);
    const tot = running.reduce((a, d) => a + (d.total_bytes > 0 ? d.total_bytes : 0), 0);
    const got = running.reduce((a, d) => a + (d.total_bytes > 0 ? Math.min(d.downloaded_bytes, d.total_bytes) : 0), 0);
    dlBtn.querySelector('.dl-ring').style.strokeDashoffset = String(51.5 * (1 - (tot > 0 ? got / tot : 0.08)));
    dlBtn.title = 'Downloads (Ctrl+J)' + (running.length ? ': ' + running.length + ' running' : '');
    // Bookmark (beside Downloads) is filled when this page is bookmarked; it then edits it.
    const bmBtn = document.getElementById('btn-bookmark');
    const marked = !!state.active_url && (state.bookmarks || []).some(b => b.url === state.active_url);
    bmBtn.classList.toggle('marked', marked);
    bmBtn.querySelector('path').setAttribute('fill', marked ? 'currentColor' : 'none');
    bmBtn.title = marked ? 'Edit Bookmark (Ctrl+D)' : 'Add Bookmark (Ctrl+D)';
    const webPage = !isHome && /^(https?:|file:)/.test(state.active_url || '');
    bmBtn.style.display = webPage ? '' : 'none';
    document.getElementById('btn-reload').style.display = isHome ? 'none' : '';
    document.getElementById('speed-limit-select').value = String(state.global.speed_limit_bps);

    const dupBanner = document.getElementById('duplicate-banner');
    if (state.duplicate_alert) {
      dupBanner.style.display = 'block';
      dupBanner.innerHTML = `
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <div>
            <div style="font-size: 12px;font-weight: 600;">You already downloaded this link</div>
            <div class="meta">${escapeHtml(state.duplicate_alert.file_name)}</div>
          </div>
          <div style="display:flex;gap:5px;">
            <button class="pill-btn pill-soft" onclick="send('DISMISS_DUP');">Skip</button>
            <button class="pill-btn pill-blue" onclick="send('DUP_RENAME:${encodeAttr(state.duplicate_alert.url)}');" title="Download again as a second copy, name (1)">Keep Both</button>
            <button class="pill-btn pill-orange" onclick="send('DUP_OVERWRITE:${encodeAttr(state.duplicate_alert.url)}');">Replace</button>
          </div>
        </div>
      `;
    } else {
      dupBanner.style.display = 'none';
    }

    setHtml(document.getElementById('streams-list'), state.streams.length === 0
      ? '<div class="meta">No direct media or file links detected on this page yet.</div>'
      : state.streams.map(s => `
          <div class="list-row" data-k="${escapeHtml(s.url)}">
            <div style="overflow:hidden;">
              <div style="font-size: 12px;font-weight: 600;">${escapeHtml(s.name)} <span class="pill-btn pill-green" style="padding:1px 5px;font-size: 10px;">${escapeHtml(s.size_label)}</span></div>
              <div class="meta" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(s.url)}</div>
            </div>
            <button class="pill-btn pill-blue" onclick="send('ENQUEUE_DL:' + dlThreads() + '|${encodeAttr(s.url)}'); toggleDrawer('downloads');">⚡</button>
          </div>
        `).join(''));


    const g = state.global;
    switchRows('sg-general', 'TOGGLE_GLOBAL', [
      ['bg_audio', 'Keep playing in the background', 'Sound continues when you switch tabs', g.background_media_play],
      ['auto_pip', 'Automatic Picture in Picture', 'When you leave a tab with a playing video', g.auto_pip_on_blur],
      ['little_for_links', 'Open links in the Little Window', 'Links from other apps', g.little_for_links]]);
    switchRows('sg-appearance', 'TOGGLE_GLOBAL', [
      ['favorites_bar', 'Bookmarks bar', '', g.show_favorites_bar],
      ['vertical_tabs', 'Vertical tabs', 'Tabs in a bar on the left', g.vertical_tabs],
      ['force_dark_pages', 'Darken all sites', 'Also sites without a dark theme', g.force_dark_pages]]);
    switchRows('sg-tabs', 'TOGGLE_GLOBAL', [
      ['peek_links', 'Peek at links', 'Shift+click opens a preview', g.peek_links]]);
    switchRows('sg-privacy', 'TOGGLE_GLOBAL', [
      ['https_only', 'HTTPS only', 'Warns before opening an unencrypted site', g.https_only],
      ['strict_tracking', 'Strict tracking protection', 'May break some sites', g.strict_tracking],
      ['strip_tracking', 'Remove tracking from links', '', g.strip_tracking_params],
      ['gpc', 'Global Privacy Control', 'Asks sites not to sell or share your data', g.gpc],
      ['block_popups', 'Block pop-ups', '', g.block_popups]]);
    switchRows('sg-passwords', 'TOGGLE_GLOBAL', [
      ['save_passwords', 'Offer to save passwords', 'Asks after you sign in to a site', g.save_passwords]]);
    switchRows('sg-downloads', 'TOGGLE_GLOBAL', [
      ['download_takeover', 'Faster downloads', 'Several connections per file', g.download_takeover],
      ['auto_clean', 'Clear finished at start', 'Files stay on disk', g.auto_clean_completed]]);
    switchRows('sg-about', 'TOGGLE_GLOBAL', [
      ['auto_update', 'Update automatically', 'Signed updates, checked daily', g.auto_update]]);
    renderDns(state);
    const mode = state.global.theme_mode || 'system';
    document.querySelectorAll('#theme-seg button').forEach(b => b.classList.toggle('on', b.dataset.mode === mode));
    const mn = document.getElementById('menu-note');
    mn.textContent = state.menu_note || '';
    mn.style.display = state.menu_note ? '' : 'none';
    document.getElementById('force-dark-note').style.display = (!!state.global.force_dark_pages !== !!state.force_dark_active) ? '' : 'none';
    const host = /^https?:/.test(state.active_url || '') ? state.active_host || '' : '';
    document.getElementById('menu-site-t').closest('.mi').style.display = host ? '' : 'none';
    document.querySelector('.sn[data-s="site"]').style.display = host ? '' : 'none';
    const siteTitle = document.getElementById('site-domain-title');
    siteTitle.textContent = host || 'This Site';
    const shownSection = document.querySelector('.ss.on > h2');
    if (shownSection) document.getElementById('st-bar').textContent = shownSection.textContent;
    siteTitle.title = 'Blocking: ' + (state.adblock_status || 'built-in list');
    document.getElementById('menu-site-t').textContent = host || 'This Site';
    document.getElementById('menu-blocked').textContent = state.blocked_count ? state.blocked_count + ' blocked' : '';
    document.getElementById('btn-update-filters').title = 'Filter lists: ' + (state.adblock_status || 'built-in list');
    switchRows('site-toggles-grid', 'TOGGLE_SITE', [
      ['adblock', 'Block ads and trackers', '', state.site.adblock],
      ['auto_reject_cookies', 'Reject cookie banners', '', state.site.auto_reject_cookies],
      ['fp_protect', 'Fingerprint shield', '', state.site.fp_protect],
      ['js_enabled', 'JavaScript', '', state.site.js_enabled],
      ['images_enabled', 'Images', '', state.site.images_enabled],
      ['mobile_ua', 'Request mobile site', '', state.site.mobile_ua]]);

    setHtml(document.getElementById('userscripts-list'), (!state.userscripts || state.userscripts.length === 0)
      ? '<div class="sr"><div class="sr-t"><b>No scripts</b><i>Put .js files in the scripts folder</i></div></div>'
      : state.userscripts.map(us => `
          <div class="sr">
            <div class="sr-t"><b>${escapeHtml(us.file_name)}</b><i>${escapeHtml(us.match_pattern)}, SHA ${escapeHtml(us.sha256.slice(0, 10))}</i></div>
            <button class="sb ${us.approved ? '' : 'pri'}" onclick="send('TOGGLE_SCRIPT:${encodeAttr(us.sha256)}')">${us.approved ? 'Approved' : 'Approve'}</button>
          </div>`).join(''));

    setHtml(document.getElementById('search-engines-list'), (state.global.search_engines || []).map((se, i) => `
      <div class="sr se-row">
        <div class="sr-t" title="${escapeHtml(se.query_url)}"><b>${escapeHtml(se.name)}</b><i style="white-space:nowrap">${escapeHtml(se.query_url)}</i></div>
        <button class="sb ${i === state.global.active_search_engine ? 'pri' : ''}" onclick="send('SET_SEARCH_ENGINE:${i}')">${i === state.global.active_search_engine ? 'Default' : 'Use'}</button>
        ${state.global.search_engines.length > 1 ? `<button class="sb red" aria-label="Remove ${escapeHtml(se.name)}" onclick="send('DEL_SEARCH_ENGINE:${i}')">Remove</button>` : ''}
      </div>
    `).join(''));

    renderImport(state);
    renderPeek(state);
    const sb = document.getElementById('store-add');
    const storeId = storeExtension(state.active_url || '');
    sb.style.display = storeId ? '' : 'none';
    sb.dataset.url = storeId ? state.active_url : '';
    const rb = document.getElementById('reader-btn');
    const showReader = !!(state.active_reader_available || state.active_reader);
    rb.style.display = showReader ? '' : 'none';
    rb.classList.toggle('on', !!state.active_reader);
    rb.title = state.active_reader ? 'Close Reader (F9 or Esc)' : 'Reader (F9)';
    renderPwOffer(state);
    renderPermOffer(state);
    renderExtensions(state);
    renderPermissions(state);
    renderBlocker(state);
    renderPasswords(state);

    renderLibrary();

    document.getElementById('btn-pause').textContent = state.paused_min ? 'Resume' : 'Pause 15 minutes';
    document.getElementById('pause-note').textContent = state.paused_min ? 'Paused, ' + state.paused_min + ' min left' : 'On for every site that has blocking on';
    const blocked = host ? state.blocked || [] : [];
    document.getElementById('blocked-head').style.display = document.getElementById('blocked-list').style.display = blocked.length ? '' : 'none';
    const blockedHtml = blocked.map(([h, n]) => `<div class="sr"><div class="sr-t" title="${escapeHtml(h)}"><b>${escapeHtml(h)}</b><i>${n} ${n === 1 ? 'request' : 'requests'}</i></div><button class="sb" onclick="send('BLOCKED_ALLOW:${encodeAttr(h)}')">Allow here</button></div>`).join('');
    const blockedBox = document.getElementById('blocked-list');
    // Rewritten only when it changed, so that a button is not replaced under the pointer.
    if (blockedBox.dataset.h !== blockedHtml) blockedBox.innerHTML = blockedBox.dataset.h = blockedHtml;

    const clearSiteBtn = document.getElementById('btn-clear-site-data');
    if (clearSiteBtn) {
      clearSiteBtn.textContent = state.site_data_cleared ? 'Cleared' : 'Clear';
    }

    renderDownloadsList(state);
  };

  function getEngineLogoSvg(name) {
    const n = String(name || '').toLowerCase();
    if (n.includes('google')) {
      return '<svg width="15" height="15" viewBox="0 0 24 24"><path fill="#4285F4" d="M23.5 12.3c0-.8-.1-1.6-.2-2.3H12v4.5h6.5c-.3 1.5-1.1 2.8-2.4 3.6v3h3.9c2.3-2.1 3.5-5.2 3.5-8.8z"/><path fill="#34A853" d="M12 24c3.2 0 6-1.1 8-3l-3.9-3c-1.1.7-2.5 1.2-4.1 1.2-3.2 0-5.9-2.1-6.8-5H1.2v3.1C3.2 21.3 7.3 24 12 24z"/><path fill="#FBBC05" d="M5.2 14.2c-.2-.7-.4-1.4-.4-2.2s.2-1.5.4-2.2V6.7H1.2C.4 8.3 0 10.1 0 12s.4 3.7 1.2 5.3l4-3.1z"/><path fill="#EA4335" d="M12 4.8c1.8 0 3.3.6 4.6 1.8l3.4-3.4C18 1.2 15.2 0 12 0 7.3 0 3.2 2.7 1.2 6.7l4 3.1c.9-2.9 3.6-5 6.8-5z"/></svg>';
    }
    if (n.includes('duck')) {
      return '<svg width="15" height="15" viewBox="0 0 24 24"><circle cx="12" cy="12" r="11" fill="#DE5833"/><circle cx="12" cy="12" r="6" fill="#FFF"/><circle cx="13.5" cy="10.5" r="1.5" fill="#1c2024"/><path d="M15 13c2 0 3.5.8 3.5 1.8S17 16.5 15 16.5s-3-.7-3-1.7S13 13 15 13z" fill="#FBB03B"/></svg>';
    }
    if (n.includes('bing')) {
      return '<svg width="15" height="15" viewBox="0 0 24 24"><path fill="#008373" d="M5 3v16.5l4.2 2.5 9.8-5.6v-4.6l-6.8-2.4 2.1 5.1-4.3 2.5V5.4L5 3z"/></svg>';
    }
    if (n.includes('youtube')) {
      return '<svg width="15" height="15" viewBox="0 0 24 24"><rect x="1" y="4" width="22" height="16" rx="4" fill="#FF0000"/><polygon points="10,8.5 16,12 10,15.5" fill="#FFF"/></svg>';
    }
    if (n.includes('startpage')) {
      return '<svg width="15" height="15" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#6573FF"/><circle cx="11" cy="11" r="4" fill="none" stroke="#FFF" stroke-width="2.2"/><line x1="14" y1="14" x2="17.5" y2="17.5" stroke="#FFF" stroke-width="2.2" stroke-linecap="round"/></svg>';
    }
    const letter = escapeHtml((name || 'S').charAt(0).toUpperCase());
    return `<span style="display:inline-flex;align-items:center;justify-content:center;width:15px;height:15px;border-radius:50%;background:var(--blue);color:#fff;font-size: 10px;font-weight: 600;">${letter}</span>`;
  }

  function closeEngineMenu() {
    const menu = document.getElementById('engine-menu');
    menu.classList.remove('open');
    setTimeout(() => { if (!menu.classList.contains('open')) send('ENGINE_MENU:0'); }, reduceMotion() ? 0 : 150);
  }
  function toggleEngineMenu(e) {
    e.stopPropagation();
    const menu = document.getElementById('engine-menu');
    const btn = document.getElementById('engine-logo-btn');
    const willOpen = !menu.classList.contains('open');
    if (willOpen && btn) {
      const r = btn.getBoundingClientRect();
      menu.style.left = Math.max(8, r.left) + 'px';
      menu.style.transform = 'none';
      menu.classList.add('open');
      send('ENGINE_MENU:1');
    } else {
      closeEngineMenu();
    }
  }
  document.addEventListener('click', () => {
    const menu = document.getElementById('engine-menu');
    if (menu && menu.classList.contains('open')) {
      closeEngineMenu();
    }
  });

  function escapeHtml(str) {
    return String(str).replace(/[&<>"']/g, m => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[m]));
  }
  // For values placed inside a single-quoted JS string inside an HTML attribute:
  // JS-escape first (backslash, quotes, control chars), then HTML-escape for the attribute.
  function encodeAttr(str) {
    const js = JSON.stringify(String(str)).slice(1, -1).replace(/'/g, "\\'");
    return escapeHtml(js);
  }

  document.addEventListener('keydown', (e) => {
    if (e.key === 'F11') {
      e.preventDefault();
      send('TOGGLE_FULLSCREEN');
      return;
    }
    if (e.key === 'F9') {
      e.preventDefault();
      runShortcut('reader');
    } else if (e.ctrlKey && e.key === 'Tab') {
      e.preventDefault();
      if (!e.repeat) runShortcut(e.shiftKey ? 'prev-tab' : 'next-tab');
    } else if (e.ctrlKey && e.shiftKey && !e.altKey && e.key.toLowerCase() === 't') {
      e.preventDefault();
      if (!e.repeat) runShortcut('reopen-tab');
    } else if (e.ctrlKey && e.shiftKey && !e.altKey && e.key.toLowerCase() === 's') {
      e.preventDefault();
      if (!e.repeat) runShortcut('sleep-tabs');
    } else if (e.ctrlKey && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'b') {
      e.preventDefault();
      if (!e.repeat) runShortcut('bookmarks-bar');
    } else if (e.ctrlKey && e.shiftKey && !e.altKey && (e.key.toLowerCase() === 'o' || e.key.toLowerCase() === 'a')) {
      e.preventDefault();
      if (!e.repeat) runShortcut(e.key.toLowerCase() === 'o' ? 'bookmarks' : 'tab-search');
    } else if (e.ctrlKey && !e.shiftKey && !e.altKey && ({ t: 'new-tab', n: 'new-window', k: 'palette', ',': 'settings', w: 'close-tab', l: 'focus-url', f: 'find', j: 'downloads', d: 'bookmark', s: 'save-page', h: 'history' })[e.key.toLowerCase()]) {
      e.preventDefault();
      if (!e.repeat) runShortcut(({ t: 'new-tab', n: 'new-window', k: 'palette', ',': 'settings', w: 'close-tab', l: 'focus-url', f: 'find', j: 'downloads', d: 'bookmark', s: 'save-page', h: 'history' })[e.key.toLowerCase()]);
    } else if (e.ctrlKey && !e.shiftKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 'r') { e.preventDefault(); send('RELOAD'); }
      else if (k === '=' || k === '+') { e.preventDefault(); send('ZOOM_IN'); }
      else if (k === '-') { e.preventDefault(); send('ZOOM_OUT'); }
      else if (k === '0') { e.preventDefault(); send('ZOOM_RESET'); }
    } else if (e.key === 'Escape' && activeDrawer) {
      closeDrawer();
    }
  });

  // Loaded (at the start, or again after its process ended): Shunno answers with everything to show.
  send('REFRESH_UI');
</script>
</body>
</html>
"##;
