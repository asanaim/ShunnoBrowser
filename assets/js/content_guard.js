(function() {
  const IPC_TOKEN = "__SHUNNO_IPC_TOKEN__";
  // Site settings follow the top-level page (an iframe uses its top page's settings), looked up
  // when each document starts, so a tab that moves to another site gets that site's settings.
  const TOP_HOST = (function () {
    try {
      if (window.top === window) return String(location.hostname || "").toLowerCase();
      const a = location.ancestorOrigins;
      if (a && a.length) return new URL(a[a.length - 1]).hostname.toLowerCase();
    } catch (e) {}
    return String(location.hostname || "").toLowerCase();
  })();
  const SITE_FLAGS = (function () {
    const table = __SHUNNO_POLICY_TABLE__;
    const own = Object.prototype.hasOwnProperty.call(table, TOP_HOST) ? table[TOP_HOST] : null;
    return Array.isArray(own) && own.length === 5 ? own : __SHUNNO_POLICY_DEFAULT__;
  })();
  const ADBLOCK_ON = SITE_FLAGS[0] === true;
  const SPONSORBLOCK_ON = SITE_FLAGS[1] === true;
  const REJECT_COOKIES_ON = SITE_FLAGS[2] === true;
  const BG_MEDIA_ON = __SHUNNO_BG_MEDIA__;
  const FULL_DARK_ON = __SHUNNO_FULL_DARK__;
  const IMAGES_DISABLED = SITE_FLAGS[3] === true;
  // Not on YouTube: its player attestation (BotGuard) measures the same values, and changes made
  // from JavaScript can be noticed there (Brave's are made inside the engine, out of the page's
  // reach). A refused attestation is one cause of "Something went wrong".
  const FP_ON = SITE_FLAGS[4] === true && !/(^|\.)(youtube\.com|youtube-nocookie\.com)$/i.test(location.hostname);
  const FP_SESSION = "__SHUNNO_FP_SESSION__";
  window.__shunnoPeekOn = __SHUNNO_PEEK__;

  // 0. Fingerprinting protection ("farbling", the approach Brave uses).
  // Each site sees small, stable-per-site, different-per-launch changes to the values trackers hash
  // (canvas pixels, WebGL GPU strings, audio samples, CPU core count). Pages work normally, but a
  // fingerprint taken on one site cannot be matched on another or after a restart.
  // Wrappers are Proxies around the native functions, so Function.prototype.toString still reports
  // native code. Limits: Web Workers and some sandboxed about:blank frames are not covered.
  if (FP_ON) {
    try {
      const siteKey = (() => {
        try {
          const anc = location.ancestorOrigins;
          const topOrigin = anc && anc.length ? anc[anc.length - 1] : location.origin;
          const host = new URL(topOrigin).hostname;
          const parts = host.split('.');
          return parts.length > 2 ? parts.slice(-2).join('.') : host;
        } catch (e) { return location.hostname || 'local'; }
      })();
      let h = 2166136261 >>> 0;
      const keyStr = FP_SESSION + '|' + siteKey;
      for (let i = 0; i < keyStr.length; i++) { h ^= keyStr.charCodeAt(i); h = Math.imul(h, 16777619) >>> 0; }
      const seed = h;
      const rnd = (n) => {
        let t = (seed + Math.imul(n >>> 0, 0x6D2B79F5)) >>> 0;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
      };
      const replaceMethod = (proto, name, makeImpl) => {
        if (!proto) return;
        const desc = Object.getOwnPropertyDescriptor(proto, name);
        if (!desc || typeof desc.value !== 'function') return;
        const orig = desc.value;
        const impl = makeImpl(orig);
        Object.defineProperty(proto, name, {
          value: new Proxy(orig, { apply: (target, thisArg, args) => impl(thisArg, args) }),
          configurable: desc.configurable, enumerable: desc.enumerable, writable: desc.writable
        });
      };
      const replaceGetter = (proto, name, makeGet) => {
        if (!proto) return;
        const desc = Object.getOwnPropertyDescriptor(proto, name);
        if (!desc || typeof desc.get !== 'function') return;
        const origGet = desc.get;
        const impl = makeGet(origGet);
        Object.defineProperty(proto, name, {
          get: new Proxy(origGet, { apply: (target, thisArg) => impl(thisArg) }),
          set: desc.set, configurable: desc.configurable, enumerable: desc.enumerable
        });
      };

      // Canvas: flip the lowest bit of one channel in a few seeded pixel positions.
      const farblePixels = (data, w, hgt) => {
        const total = w * hgt;
        if (!total || data.length < total * 4) return;
        const n = Math.max(1, Math.min(48, total >>> 6));
        for (let i = 0; i < n; i++) {
          const px = Math.floor(rnd(i * 2 + 1) * total);
          const ch = Math.floor(rnd(i * 2 + 2) * 3);
          data[px * 4 + ch] ^= 1;
        }
      };
      const origGetImageData = CanvasRenderingContext2D.prototype.getImageData;
      replaceMethod(CanvasRenderingContext2D.prototype, 'getImageData', (orig) => (ctx, args) => {
        const img = Reflect.apply(orig, ctx, args);
        try { farblePixels(img.data, img.width, img.height); } catch (e) {}
        return img;
      });
      // Exports go through a farbled copy; the visible canvas is never modified.
      const farbledCopy = (canvas) => {
        const w = canvas.width, hgt = canvas.height;
        if (!w || !hgt || w * hgt > 4000000) return null;
        const copy = document.createElement('canvas');
        copy.width = w; copy.height = hgt;
        const cctx = copy.getContext('2d');
        if (!cctx) return null;
        cctx.drawImage(canvas, 0, 0);
        const img = Reflect.apply(origGetImageData, cctx, [0, 0, w, hgt]);
        farblePixels(img.data, w, hgt);
        cctx.putImageData(img, 0, 0);
        return copy;
      };
      replaceMethod(HTMLCanvasElement.prototype, 'toDataURL', (orig) => (canvas, args) => {
        let copy = null;
        try { copy = farbledCopy(canvas); } catch (e) {}
        return Reflect.apply(orig, copy || canvas, args);
      });
      replaceMethod(HTMLCanvasElement.prototype, 'toBlob', (orig) => (canvas, args) => {
        let copy = null;
        try { copy = farbledCopy(canvas); } catch (e) {}
        return Reflect.apply(orig, copy || canvas, args);
      });

      // WebGL: hide the exact GPU model, add pixel noise to readPixels.
      const glVendor = 'Google Inc.';
      const glRenderer = 'ANGLE (Generic GPU, Direct3D11)';
      [window.WebGLRenderingContext, window.WebGL2RenderingContext].forEach((Ctx) => {
        if (!Ctx) return;
        replaceMethod(Ctx.prototype, 'getParameter', (orig) => (gl, args) => {
          const real = Reflect.apply(orig, gl, args);
          // Mask only real answers: inventing a value where the browser returns null is itself a tell.
          if (real == null) return real;
          if (args[0] === 0x9245) return glVendor;   // UNMASKED_VENDOR_WEBGL
          if (args[0] === 0x9246) return glRenderer; // UNMASKED_RENDERER_WEBGL
          return real;
        });
        replaceMethod(Ctx.prototype, 'readPixels', (orig) => (gl, args) => {
          const r = Reflect.apply(orig, gl, args);
          try {
            const out = args[6];
            if (out && out.length && args[2] * args[3] * 4 <= out.length) farblePixels(out, args[2], args[3]);
          } catch (e) {}
          return r;
        });
      });

      // Audio: multiply samples by a factor within 1e-7 of 1 (inaudible), once per buffer channel.
      const farbledAudio = new WeakMap();
      replaceMethod(window.AudioBuffer && AudioBuffer.prototype, 'getChannelData', (orig) => (buf, args) => {
        const data = Reflect.apply(orig, buf, args);
        try {
          if (data.length <= 500000) {
            let done = farbledAudio.get(buf);
            if (!done) { done = new Set(); farbledAudio.set(buf, done); }
            const ch = args[0] | 0;
            if (!done.has(ch)) {
              done.add(ch);
              const f = 1 + (rnd(9001 + ch) - 0.5) * 2e-7;
              for (let i = 0; i < data.length; i++) data[i] *= f;
            }
          }
        } catch (e) {}
        return data;
      });
      replaceMethod(window.AnalyserNode && AnalyserNode.prototype, 'getFloatFrequencyData', (orig) => (node, args) => {
        const r = Reflect.apply(orig, node, args);
        try {
          const arr = args[0];
          const f = 1 + (rnd(9100) - 0.5) * 2e-7;
          for (let i = 0; i < arr.length; i++) arr[i] *= f;
        } catch (e) {}
        return r;
      });

      // CPU cores: a stable per-site value between 2 and the real count.
      replaceGetter(window.Navigator && Navigator.prototype, 'hardwareConcurrency', (origGet) => (nav) => {
        const real = Reflect.apply(origGet, nav, []) || 4;
        if (real <= 2) return real;
        return 2 + Math.floor(rnd(4242) * (real - 1));
      });
    } catch (e) {}
  }

  // Capture the native channel at document start, before any page script runs.
  // window.ipc forwards to window.chrome.webview.postMessage, which a page could replace later
  // to read the token; holding our own bound reference keeps the token out of page code.
  const NATIVE_POST = (function () {
    try {
      const wv = window.chrome && window.chrome.webview;
      if (wv && typeof wv.postMessage === 'function') return wv.postMessage.bind(wv);
    } catch (e) {}
    return null;
  })();

  // Natives captured at document start, before any page script can replace them.
  const NATIVE_STRINGIFY = JSON.stringify;
  const NATIVE_PARSE = JSON.parse;
  const NATIVE_ISARRAY = Array.isArray;
  const NATIVE_KEYS = Object.keys;
  const NATIVE_STRING = String;
  const NATIVE_ISFINITE = Number.isFinite;
  // JSON for messages to the browser. Built by hand from captured natives: a page that replaces
  // JSON.stringify, or defines Object.prototype.toJSON / Array.prototype.toJSON, cannot change what
  // Shunno sends (JSON.stringify of a primitive string never consults toJSON).
  function safeJson(v) {
    if (v === null || v === undefined) return 'null';
    const t = typeof v;
    if (t === 'string') return NATIVE_STRINGIFY(v);
    if (t === 'number') return NATIVE_ISFINITE(v) ? NATIVE_STRINGIFY(v) : 'null';
    if (t === 'boolean') return v ? 'true' : 'false';
    if (t !== 'object') return 'null';
    let out;
    if (NATIVE_ISARRAY(v)) {
      out = '[';
      for (let i = 0; i < v.length; i++) out += (i ? ',' : '') + safeJson(v[i]);
      return out + ']';
    }
    out = '{';
    let first = true;
    const ks = NATIVE_KEYS(v);
    for (let i = 0; i < ks.length; i++) {
      const x = v[ks[i]];
      if (x === undefined || typeof x === 'function') continue;
      out += (first ? '' : ',') + NATIVE_STRINGIFY(ks[i]) + ':' + safeJson(x);
      first = false;
    }
    return out + '}';
  }
  // Entry points the browser calls with data from outside the page (cross-origin request URLs,
  // probe results): fixed, so a page cannot replace them to read that data.
  function fixedFn(name, fn) {
    try { Object.defineProperty(window, name, { value: fn, writable: false, configurable: false }); } catch (e) {}
  }
  const NATIVE_VALUE_SET = (function () {
    try { return Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; } catch (e) { return null; }
  })();

  // "Save page": the toolbar asks through this fixed entry point, so the IPC token never
  // appears in script that the browser evaluates in the page (a page could patch window.ipc).
  try {
    Object.defineProperty(window, '__shunnoSaveOffline', {
      value: function () {
        if (window.top !== window) return;
        const root = document.documentElement;
        postSecure('OFFLINE_HTML:' + safeJson({ title: String(document.title || ''), html: '<!DOCTYPE html>' + (root ? root.outerHTML : '') }));
      },
      writable: false,
      configurable: false,
    });
  } catch (e) {}

  // Only through the channel captured at document start. Frames have no native channel; there the
  // message is dropped, never handed to window.ipc, which a framed page could replace to read the token.
  function postSecure(msg) {
    if (!NATIVE_POST) return;
    try { NATIVE_POST(IPC_TOKEN + "|" + msg); } catch (e) {}
  }

  // WebView2 runs this script when the global object is created, before <html> exists.
  // Appending to document.head/documentElement at that moment throws and used to abort the
  // whole script (floating bar, page metadata, find, shortcuts). Defer until a root exists.
  function appendWhenReady(el) {
    const target = document.head || document.documentElement;
    if (target) {
      target.appendChild(el);
      return;
    }
    const obs = new MutationObserver(() => {
      const t = document.head || document.documentElement;
      if (t) {
        obs.disconnect();
        t.appendChild(el);
      }
    });
    obs.observe(document, { childList: true, subtree: true });
  }

  function formatBytesJS(bytes) {
    const b = Number(bytes);
    if (!b || isNaN(b) || b <= 0) return null;
    const kb = 1024, mb = kb * 1024, gb = mb * 1024;
    if (b >= gb) return (b / gb).toFixed(2) + ' GB';
    if (b >= mb) return (b / mb).toFixed(1) + ' MB';
    if (b >= kb) return (b / kb).toFixed(0) + ' KB';
    return b + ' B';
  }

  // 1. Background Media Playback (Page Visibility API lock)
  if (BG_MEDIA_ON) {
    try {
      Object.defineProperty(document, 'hidden', { get: () => false, configurable: true });
      Object.defineProperty(document, 'visibilityState', { get: () => 'visible', configurable: true });
      window.addEventListener('visibilitychange', e => e.stopImmediatePropagation(), true);
      document.addEventListener('visibilitychange', e => e.stopImmediatePropagation(), true);
    } catch (e) {}
  }

  // 2. (Mobile site is now a real HTTP User-Agent set natively; no JS spoofing here.)

  // 3. Dark mode: no CSS filters. The browser sets the page's preferred colour scheme natively
  //    (prefers-color-scheme), so sites with a real dark theme use it with their true colours;
  //    "Darken All Sites" uses Chromium's built-in auto dark mode, which keeps images intact.

  // 4. Image Blocker
  if (IMAGES_DISABLED) {
    const st = document.createElement('style');
    st.textContent = 'img, picture, svg, video[poster], [style*="background-image"] { display: none !important; background-image: none !important; }';
    appendWhenReady(st);
  }

  // 5. Reader availability (Safari-style Reader button). The Reader itself (Mozilla Readability +
  //    UI) is injected by the browser only when opened, so normal pages do not carry it.
  //    isProbablyReaderable: Mozilla Readability 0.6.0, Apache-2.0 (Copyright (c) 2010 Arc90 Inc).
  (function readerAvailability() {
    var module;
    var REGEXPS={unlikelyCandidates:/-ad-|ai2html|banner|breadcrumbs|combx|comment|community|cover-wrap|disqus|extra|footer|gdpr|header|legends|menu|related|remark|replies|rss|shoutbox|sidebar|skyscraper|social|sponsor|supplemental|ad-break|agegate|pagination|pager|popup|yom-remote/i,okMaybeItsACandidate:/and|article|body|column|content|main|shadow/i};function isNodeVisible(e){return(!e.style||e.style.display!="none")&&!e.hasAttribute("hidden")&&(!e.hasAttribute("aria-hidden")||e.getAttribute("aria-hidden")!="true"||e.className&&e.className.includes&&e.className.includes("fallback-image"))}function isProbablyReaderable(e,t={}){typeof t=="function"&&(t={visibilityChecker:t});var u={minScore:20,minContentLength:140,visibilityChecker:isNodeVisible};t=Object.assign(u,t);var r=e.querySelectorAll("p, pre, article"),i=e.querySelectorAll("div > br");if(i.length){var n=new Set(r);[].forEach.call(i,function(a){n.add(a.parentNode)}),r=Array.from(n)}var l=0;return[].some.call(r,function(a){if(!t.visibilityChecker(a))return!1;var s=a.className+" "+a.id;if(REGEXPS.unlikelyCandidates.test(s)&&!REGEXPS.okMaybeItsACandidate.test(s)||a.matches("li p"))return!1;var c=a.textContent.trim().length;return c<t.minContentLength?!1:(l+=Math.sqrt(c-t.minContentLength),l>t.minScore)})}typeof module=="object"&&(module.exports=isProbablyReaderable);
    // A fresh document never starts in Reader.
    if (window.top === window) postSecure('READER_STATE:0');
    let last = null;
    const check = () => {
      if (!document.body || window.top !== window) return;
      let ok = false;
      try { ok = isProbablyReaderable(document, { minContentLength: 140, minScore: 20 }); } catch (e) {}
      if (ok !== last) { last = ok; postSecure('READER_AVAILABLE:' + (ok ? 1 : 0)); }
    };
    const schedule = () => { setTimeout(check, 600); setTimeout(check, 2500); };
    if (document.readyState === 'complete') schedule(); else window.addEventListener('load', schedule, { once: true });
    // Single-page sites change articles without a reload.
    const wrap = (k) => { history[k] = new Proxy(history[k], { apply: (t, self, args) => { const r = Reflect.apply(t, self, args); setTimeout(check, 1200); return r; } }); };
    try { wrap('pushState'); wrap('replaceState'); } catch (e) {}
    window.addEventListener('popstate', () => setTimeout(check, 1200));
    // The on-demand Reader reports through this fixed entry point (state and appearance only).
    Object.defineProperty(window, '__shunnoReaderNotify', {
      value: function (kind, data) {
        if (kind === 'state') postSecure('READER_STATE:' + (data ? 1 : 0));
        else if (kind === 'prefs' && data && typeof data === 'object') {
          const p = {
            size: Math.max(14, Math.min(30, Number(data.size) || 19)),
            font: data.font === 'sans' ? 'sans' : 'serif',
            theme: ['auto', 'light', 'sepia', 'gray', 'dark'].includes(data.theme) ? data.theme : 'auto',
            width: ['narrow', 'normal', 'wide'].includes(data.width) ? data.width : 'normal',
          };
          postSecure('READER_PREFS:' + safeJson(p));
        }
      },
      writable: false,
      configurable: false,
    });
  })();

  // 6. YouTube Pre-Roll & Song-Switch Ad Stripper + Stream Harvester
  const isYouTube = /(^|\.)youtube\.com$|(^|\.)youtu\.be$/i.test(location.hostname);
  window.__shunnoYtStreams = [];
  const probedSizes = new Map();

  function harvestYtStreams(obj) {
    try {
      const sd = obj && obj.streamingData;
      if (!sd) return;
      const all = [].concat(sd.formats || [], sd.adaptiveFormats || []);
      const rawTitle = (obj.videoDetails && obj.videoDetails.title) || document.title.replace(' - YouTube', '') || 'YouTube_Video';
      const title = rawTitle.trim();
      const found = [];
      for (const f of all) {
        if (f && f.url && String(f.url).startsWith('http')) {
          const mime = String(f.mimeType || '');
          const isAudio = mime.startsWith('audio/');
          const ext = isAudio ? '.M4A' : (mime.includes('webm') ? '.WEBM' : '.MP4');
          const qual = f.qualityLabel || (isAudio ? (Math.round((f.bitrate || 128000) / 1000) + 'kbps Audio') : 'Video');
          if (f.contentLength) {
            const szLabel = formatBytesJS(f.contentLength);
            if (szLabel) probedSizes.set(f.url, szLabel);
          }
          found.push({
            url: f.url,
            ext: ext,
            name: qual + ' - ' + title + ext.toLowerCase()
          });
        }
      }
      if (found.length > 0) {
        window.__shunnoYtStreams = found;
        if (window.__shunnoSyncYtStreams) window.__shunnoSyncYtStreams(found);
      }
    } catch (e) {}
  }

  // Harvest the stream list for the download pill from the page's current player response
  // (read only: the page's own data is never edited).
  function ytHarvestNow() {
    try {
      const mp = document.getElementById('movie_player');
      const r = (mp && typeof mp.getPlayerResponse === 'function' && mp.getPlayerResponse()) || window.ytInitialPlayerResponse;
      if (r) harvestYtStreams(r);
    } catch (e) {}
  }

  // Safe mode: if the player fails with a playback error while the ad fields are being pruned, the
  // pruning is switched off for this profile for six hours and the page reloads once. Clearing the
  // site data starts it again. (Reported: YouTube showed an error until site data was cleared and
  // the blockers were switched off and on; the cause could not be reproduced, so the page now
  // recovers by itself instead of relying on a guess about the cause.)
  // YouTube is left to the filter lists, as in Brave: uBlock Origin's scriptlets from Brave's
  // default lists (quick-fixes.txt and the rest) run there, with Brave's resources. Shunno's own
  // YouTube ad code below is kept but switched off; two mechanisms acting at once is what YouTube
  // detects. Stream detection for the download button and the ad skipper stay.
  const YT_OWN = false;
  const YT_SAFE_KEY = 'shunno_yt_safe';
  const YT_SAFE_MS = 6 * 3600 * 1000;
  const ytSafe = (() => {
    if (!isYouTube) return false;
    try {
      const t = Number(localStorage.getItem(YT_SAFE_KEY) || 0);
      return t > 0 && Date.now() - t < YT_SAFE_MS;
    } catch (e) { return false; }
  })();
  const YT_ERROR_RE = /something went wrong|an error occurred|playback (id|error)|try again|refresh the page|error loading/i;

  // YouTube, done the way uBlock Origin's current rules do it in Chromium browsers (quick-fixes.txt,
  // December 2026; the rule set Brave runs), in Shunno's own code:
  // - The page's own data is not edited: no JSON.parse pruning and no change to the inline player
  //   response (uBlock does those only in Firefox). Editing them is what YouTube now answers with
  //   "Something went wrong".
  // - In the player's network answers (player, get_watch, playlist, watch, resolve_url) the keys
  //   "adPlacements" and "adSlots" are renamed to "no_ads" before the player reads them.
  // - When YouTube still refuses (its generic error, help article 3037019, or a player stuck with
  //   nothing loaded), the video is requested again with a client variant marked in the InnerTube
  //   user agent, and the outgoing player request is adjusted to match.
  // - Smaller fixes from the same rules: the 17 s anti blocker timer, the abnormality callback, the
  //   inline script that saves a clean fetch, iframes as a fetch bypass, Shorts ad entries,
  //   stitched (server side) ads skipped to their end, the "ad blockers" toast.
  // These are YouTube internals: they change, and the rules will need updates like uBlock's.
  const YT_RENAME_URL = /\/youtubei\/v1\/(player|get_watch|navigation\/resolve_url)\b|\/playlist\?|\/watch\?/;
  function ytRename(txt) {
    if (typeof txt !== 'string' || (txt.indexOf('"adPlacements"') < 0 && txt.indexOf('"adSlots"') < 0)) return txt;
    return txt.split('"adPlacements"').join('"no_ads"').split('"adSlots"').join('"no_ads"');
  }
  let ytGeneric = false;   // the current video failed with YouTube's generic error
  let ytExhausted = false; // every client variant has been tried for it

  if (isYouTube && YT_OWN && !ytSafe && ADBLOCK_ON) {
    window.fetch = new Proxy(window.fetch, { apply: (t, self, args) => {
      let url = '';
      try { const req = args[0]; url = typeof req === 'string' ? req : (req && req.url) || String(req); } catch (e) {}
      const p = Reflect.apply(t, self, args);
      if (!YT_RENAME_URL.test(url)) return p;
      // Any failure here hands the page the original response: a hook must never break a request.
      return p.then(res => { try { return res.clone().text().then(txt => {
        if (url.indexOf('/player') !== -1 && txt.indexOf('"streamingData"') !== -1) {
          try { harvestYtStreams(NATIVE_PARSE(txt)); } catch (e) {}
        }
        const out = ytRename(txt);
        if (out === txt) return res;
        const h = new Headers(res.headers);
        h.delete('content-length');
        h.delete('content-encoding');
        const r2 = new Response(out, { status: res.status, statusText: res.statusText, headers: h });
        try { Object.defineProperties(r2, { url: { value: res.url }, type: { value: res.type }, redirected: { value: res.redirected } }); } catch (e) {}
        return r2;
      }).catch(() => res); } catch (e) { return res; } });
    } });

    // XMLHttpRequest: the same renaming for the same addresses, on responseText and response.
    const ytXhr = new WeakSet();
    XMLHttpRequest.prototype.open = new Proxy(XMLHttpRequest.prototype.open, { apply: (t, self, args) => {
      try { if (YT_RENAME_URL.test(String(args[1]))) ytXhr.add(self); else ytXhr.delete(self); } catch (e) {}
      return Reflect.apply(t, self, args);
    } });
    for (const prop of ['responseText', 'response']) {
      const d = Object.getOwnPropertyDescriptor(XMLHttpRequest.prototype, prop);
      if (!d || !d.get) continue;
      Object.defineProperty(XMLHttpRequest.prototype, prop, Object.assign({}, d, {
        get: new Proxy(d.get, { apply: (t, self, args) => {
          const v = Reflect.apply(t, self, args);
          if (!ytXhr.has(self)) return v;
          if (typeof v === 'string') return ytRename(v);
          if (v && typeof v === 'object' && !(v instanceof ArrayBuffer) && !(v instanceof Blob)) {
            for (const k of ['adPlacements', 'adSlots']) { try { if (k in v) delete v[k]; } catch (e) {} }
            try { if (v.playerResponse) { delete v.playerResponse.adPlacements; delete v.playerResponse.adSlots; } } catch (e) {}
          }
          return v;
        } }),
      }));
    }

    // Shorts: ad entries in the reel feed.
    JSON.parse = new Proxy(JSON.parse, { apply: (t, self, args) => {
      const r = Reflect.apply(t, self, args);
      try {
        if (r && Array.isArray(r.entries)) {
          r.entries = r.entries.filter(en => !(en && en.command && en.command.reelWatchEndpoint &&
            en.command.reelWatchEndpoint.adClientParams && en.command.reelWatchEndpoint.adClientParams.isAd));
        }
      } catch (e) {}
      return r;
    } });

    // YouTube delays playback by 17 s with a timer when it suspects a blocker: run it at once.
    window.setTimeout = new Proxy(window.setTimeout, { apply: (t, self, args) => {
      try {
        if (Number(args[1]) === 17000 && typeof args[0] === 'function' &&
            Function.prototype.toString.call(args[0]).indexOf('[native code]') !== -1) args[1] = 17;
      } catch (e) {}
      return Reflect.apply(t, self, args);
    } });

    // Outgoing InnerTube requests: the client variant chosen by the recovery below is carried in
    // context.client.userAgent ("; channel", "; oaeb", "; eafg"); the request is adjusted to match.
    const YT_TOKENS_RE = /channel|oaeb|eafg|yaf4/;
    const ytReload = (o) => {
      const cpc = o.playbackContext && o.playbackContext.contentPlaybackContext;
      if (cpc && typeof cpc.referer === 'string') cpc.referer = cpc.referer.replace(/(?:#reloadxhr)?$/, '#reloadxhr');
    };
    function ytEditOutbound(o) {
      if (!o || typeof o !== 'object' || !o.context || !o.context.client) return;
      const c = o.context.client;
      const ua = typeof c.userAgent === 'string' ? c.userAgent : '';
      if (o.createCommentParams) { if (ua) c.userAgent = ua.replace(/; (channel|oaeb|eafg|yaf4)\b/, ''); return; }
      if (!ua || !YT_TOKENS_RE.test(ua)) return;
      if (o.attestationRequest) {
        if (ua.indexOf('channel') !== -1 && c.clientName === 'WEB') c.clientScreen = 'CHANNEL';
        if (ua.indexOf('oaeb') !== -1) o.params = 'oAEBogYBLg';
        if (ua.indexOf('eafg') !== -1) o.params = 'eAFgAQ';
        ytReload(o);
      }
      if (o.serializedThirdPartyEmbedConfig) {
        if (ua.indexOf('channel') !== -1 && c.clientName === 'WEB_EMBEDDED_PLAYER') c.clientScreen = 'CHANNEL';
        if (ua.indexOf('eafg') !== -1) o.params = 'eAFgAQ';
      }
      if (o.context.thirdParty && o.context.thirdParty.embeddedPlayerContext && /channel|eafg|yaf4/.test(ua)) ytReload(o);
    }
    JSON.stringify = new Proxy(JSON.stringify, { apply: (t, self, args) => {
      try { ytEditOutbound(args[0]); } catch (e) {}
      return Reflect.apply(t, self, args);
    } });

    // The anti blocker callback passed to promise chains becomes a no op.
    Promise.prototype.then = new Proxy(Promise.prototype.then, { apply: (t, self, args) => {
      try {
        if (typeof args[0] === 'function' && Function.prototype.toString.call(args[0]).indexOf('onAbnormalityDetected') !== -1) args[0] = function () {};
      } catch (e) {}
      return Reflect.apply(t, self, args);
    } });

    // The inline script that saves a clean copy of fetch is emptied before it runs, and iframes
    // added to the page get this page's fetch and Request instead of pristine ones.
    try {
      const mo = new MutationObserver(list => {
        for (const m of list) for (const n of m.addedNodes) {
          const sc = n.nodeName === 'SCRIPT' ? n : (n.nodeType === 3 && n.parentNode && n.parentNode.nodeName === 'SCRIPT' ? n.parentNode : null);
          if (sc && !sc.src && (sc.textContent || '').indexOf('window,"fetch"') !== -1) sc.textContent = '';
        }
      });
      mo.observe(document, { childList: true, subtree: true });
      window.addEventListener('load', () => setTimeout(() => mo.disconnect(), 5000), { once: true });
    } catch (e) {}
    Node.prototype.appendChild = new Proxy(Node.prototype.appendChild, { apply: (t, self, args) => {
      const r = Reflect.apply(t, self, args);
      try {
        const n = args[0];
        if (n && n.nodeName === 'IFRAME' && n.contentWindow) {
          n.contentWindow.fetch = window.fetch;
          n.contentWindow.Request = window.Request;
        }
      } catch (e) {}
      return r;
    } });
    try {
      const st = document.createElement('style');
      st.textContent = '#toast:has(> #text-container > yt-formatted-string#text.yt-notification-action-renderer){display:none!important}' +
        'tp-yt-paper-dialog:has(ytd-enforcement-message-view-model),ytd-enforcement-message-view-model{display:none!important}' +
        'body:has(ytd-enforcement-message-view-model) tp-yt-iron-overlay-backdrop{display:none!important}';
      appendWhenReady(st);
    } catch (e) {}
    // "Ad blockers violate YouTube's Terms of Service": if the warning still comes, it is removed
    // and the video it paused plays on (it keeps playing underneath at this stage).
    try {
      let playing = false;
      document.addEventListener('playing', (e) => { if (e.target && e.target.tagName === 'VIDEO') playing = true; }, true);
      const dismiss = () => {
        const m = document.querySelector('ytd-enforcement-message-view-model');
        if (!m) return;
        const d = m.closest('tp-yt-paper-dialog');
        try { (d || m).remove(); } catch (e) {}
        document.querySelectorAll('tp-yt-iron-overlay-backdrop').forEach(b => { try { b.remove(); } catch (e) {} });
        if (document.body) document.body.style.removeProperty('overflow');
        const v = document.querySelector('#movie_player video');
        if (v && v.paused && playing && !v.ended) { try { const p = v.play(); if (p && p.catch) p.catch(() => {}); } catch (e) {} }
      };
      let queued = false;
      new MutationObserver(() => { if (queued) return; queued = true; setTimeout(() => { queued = false; dismiss(); }, 100); })
        .observe(document, { childList: true, subtree: true });
    } catch (e) {}

    // Recovery.
    const tokens = location.pathname.startsWith('/embed/') ? ['channel', 'eafg'] : ['channel', 'oaeb', 'eafg'];
    let left = tokens;
    let stuckSeen = false;
    let baseUA = null;
    let settleUntil = 0;
    let lastVid = '';
    const cfgClient = () => { try { return window.ytcfg.data_.INNERTUBE_CONTEXT.client; } catch (e) { return null; } };
    const setToken = (tok) => {
      const c = cfgClient();
      if (!c) return;
      if (baseUA === null) baseUA = c.userAgent;
      if (typeof baseUA !== 'string') return;
      const m = /Mozilla\/5\.0 \([^)]+/.exec(baseUA);
      c.userAgent = tok && m ? baseUA.replace(m[0], m[0] + '; ' + tok) : baseUA;
    };
    const look = () => {
      const p = document.getElementById('movie_player');
      const s = { player: p };
      if (!p) return s;
      try { s.resp = p.getPlayerResponse && p.getPlayerResponse(); } catch (e) {}
      try { s.stats = p.getStatsForNerds && p.getStatsForNerds(); } catch (e) {}
      try { s.prog = p.getProgressState && p.getProgressState(); } catch (e) {}
      try { const o = p.getPlayerStateObject && p.getPlayerStateObject(); s.buffering = !!(o && o.isBuffering); } catch (e) {}
      return s;
    };
    const isStuck = (s) => s.buffering && s.stats && s.stats.buffer_health_seconds === '0.00 s' && s.stats.resolution === '0x0' && left.length > 0;
    const noteStuck = () => {
      if (stuckSeen) return;
      const s = look();
      if (!s.player || !isStuck(s)) return;
      try {
        if (String(s.resp.playbackTracking.videostatsPlaybackUrl.baseUrl).indexOf('reloadxhr') !== -1) left = left.slice(1);
      } catch (e) {}
      stuckSeen = true;
    };
    // YouTube's own signals of a stuck player: a snackbar lookup and a 104/105 byte buffer.
    Map.prototype.has = new Proxy(Map.prototype.has, { apply: (t, self, args) => {
      try { if (args[0] === 'onSnackbarMessage' && !stuckSeen) noteStuck(); } catch (e) {}
      return Reflect.apply(t, self, args);
    } });
    // The type is checked first with ArrayBuffer.isView, which reads nothing from the object:
    // reading .length of an arbitrary object can run a host getter (YouTube pushes History.prototype,
    // whose getters throw "Illegal invocation"; v2.49.0 broke YouTube's start up that way).
    const isView = ArrayBuffer.isView;
    Array.prototype.push = new Proxy(Array.prototype.push, { apply: (t, self, args) => {
      try {
        const o = args[0];
        if (isView(o) && (o.byteLength === 104 || o.byteLength === 105) && o.buffer.byteLength === o.byteLength && o instanceof Uint8Array) noteStuck();
      } catch (e) {}
      return Reflect.apply(t, self, args);
    } });
    const reload = (p, vid, start) => { settleUntil = Date.now() + 3000; stuckSeen = false; try { p.loadVideoById(vid, start); } catch (e) {} };
    const check = () => {
      const s = look();
      const p = s.player;
      if (!p || !/\/watch\?|\/embed\//.test(location.href)) { left = tokens; return; }
      const resp = s.resp || {};
      const vid = resp.videoDetails && resp.videoDetails.videoId;
      if (vid && vid !== lastVid) { lastVid = vid; ytGeneric = false; ytExhausted = false; }
      const prog = s.prog;
      if (!((prog && prog.duration > 0 && (prog.loaded < prog.duration || prog.duration - prog.current > 1)) || (resp.videoDetails && resp.videoDetails.isLive))) return;
      if (!s.stats) return;
      if (String(s.stats.debug_info || '').indexOf('SSAP, AD') === 0) {
        if (prog && prog.duration > 0 && p.seekTo) p.seekTo(prog.duration);
        return;
      }
      if (Date.now() < settleUntil) return;
      const q = new URLSearchParams(location.search);
      const start = (resp.playerConfig && resp.playerConfig.playbackStartConfig && resp.playerConfig.playbackStartConfig.startSeconds) || parseInt(q.get('t'), 10) || 0;
      const ps = resp.playabilityStatus || {};
      const es = ps.errorScreen || {};
      let runs = '';
      try {
        runs = NATIVE_STRINGIFY((es.playerErrorMessageRenderer && es.playerErrorMessageRenderer.subreason && es.playerErrorMessageRenderer.subreason.runs) ||
          (es.playerInterstitialRenderer && es.playerInterstitialRenderer.content && es.playerInterstitialRenderer.content.interstitialViewModel &&
           es.playerInterstitialRenderer.content.interstitialViewModel.description && es.playerInterstitialRenderer.content.interstitialViewModel.description.commandRuns)) || '';
      } catch (e) {}
      const captcha = !!(es.playerErrorMessageRenderer && es.playerErrorMessageRenderer.playerCaptchaViewModel);
      if (ps.status === 'UNPLAYABLE' && !captcha && runs.indexOf('WEB_PAGE_TYPE_UNKNOWN') !== -1 && runs.indexOf('https://support.google.com/youtube/answer/3037019') !== -1) {
        ytGeneric = true;
        if (left.length === 0) { ytExhausted = true; setToken(''); return; }
        left = left.slice(1);
        setToken(left[0] || '');
        if (vid) reload(p, vid, start);
        return;
      }
      if (left.length === 0) { stuckSeen = false; setToken(''); return; }
      if (isStuck(s) && stuckSeen) {
        setToken(left[0]);
        if (vid) reload(p, vid, start);
        return;
      }
      // After a reload inside a playlist the playlist panel can lose its data: restore it.
      if (!stuckSeen && prog.current - start > 0.1 && prog.current - start < 5 && location.href.indexOf('&list=') !== -1 &&
          p.getPlaylistId && p.getPlaylistId() === null) {
        const m = document.querySelector('yt-playlist-manager');
        const d = m && m.getPlaylistData && m.getPlaylistData();
        if (d) {
          if (m.setPlaylistData) m.setPlaylistData(d);
          if (m.setPlayerPlaybackControlData) m.setPlayerPlaybackControlData({ playlistPanelRenderer: d });
        }
      }
    };
    const premium = () => {
      try {
        if (window.ytInitialData.topbar.desktopTopbarRenderer.logo.topbarLogoRenderer.iconImage.iconType === 'YOUTUBE_PREMIUM_LOGO') return true;
      } catch (e) {}
      const mh = document.getElementById('masthead');
      return !!(mh && mh.getAttribute('logo-type') === 'YOUTUBE_PREMIUM_LOGO') || location.href.startsWith('https://www.youtube.com/tv#/');
    };
    document.addEventListener('DOMContentLoaded', () => {
      if (premium()) return;
      // Coalesced: at most one check per 250 ms however busy the page's DOM is.
      let queued = false;
      const later = () => { if (queued) return; queued = true; setTimeout(() => { queued = false; check(); }, 250); };
      check();
      new MutationObserver(later).observe(document, { childList: true, subtree: true });
      // Also on a slow clock: a player stuck on an error changes nothing in the page.
      setInterval(() => { if (/\/watch\?|\/embed\//.test(location.href)) later(); }, 2000);
    }, { once: true });
  }

  if (isYouTube) {
    window.addEventListener('yt-navigate-finish', () => {
      window.__shunnoYtStreams = [];
      ytHarvestNow();
      skipYtAdImmediately();
    });
  }

  if (isYouTube && YT_OWN && !ytSafe && (ADBLOCK_ON || SPONSORBLOCK_ON)) {
    let errSince = 0;
    setInterval(() => {
      try {
        const box = document.querySelector('#movie_player .ytp-error, .ytp-error, #movie_player [class*="ytp-error"]');
        const reason = box ? (box.textContent || '') : '';
        // Only YouTube's playback error texts; an unavailable, private or region locked video also
        // reports UNPLAYABLE but must never switch ad removal off.
        if (box && YT_ERROR_RE.test(reason)) {
          if (ADBLOCK_ON && ytGeneric && !ytExhausted) { errSince = 0; return; } // a retry is still to come
          if (!errSince) errSince = Date.now();
          else if (Date.now() - errSince > 1500) {
            errSince = 0;
            try { localStorage.setItem(YT_SAFE_KEY, String(Date.now())); } catch (e) { return; }
            location.reload();
          }
        } else {
          errSince = 0;
        }
      } catch (e) {}
    }, 700);
  }

  // Fallback for an ad that still reaches the player: skip it the moment the player marks it, and
  // give the video back its sound and speed afterwards. YouTube plays ads and the video in the same
  // <video> element, so leaving it muted or at 16x made the video start silent or race ahead.
  let ytAdSaved = null;
  let ytPlayerWatched = null;
  function skipYtAdImmediately() {
    if (!isYouTube || !SPONSORBLOCK_ON) return;
    const player = document.getElementById('movie_player');
    if (player && ytPlayerWatched !== player && window.MutationObserver) {
      ytPlayerWatched = player;
      new MutationObserver(skipYtAdImmediately).observe(player, { attributes: true, attributeFilter: ['class'] });
    }
    const v = (player && player.querySelector('video')) || document.querySelector('video');
    const adShowing = player ? (player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting'))
      : !!document.querySelector('.ad-showing, .ad-interrupting');
    if (adShowing) {
      const sk = document.querySelector('.ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button, .ytp-ad-overlay-close-button');
      if (sk) sk.click();
      if (v) {
        if (!ytAdSaved) ytAdSaved = { muted: v.muted, rate: v.playbackRate === 16 ? 1 : v.playbackRate };
        v.muted = true;
        if (isFinite(v.duration) && v.duration > 0 && v.currentTime < v.duration - 0.1) {
          v.currentTime = v.duration;
        } else {
          v.playbackRate = 16.0;
        }
      }
    } else if (ytAdSaved && v) {
      const saved = ytAdSaved;
      ytAdSaved = null;
      v.muted = saved.muted;
      if (v.playbackRate === 16) v.playbackRate = saved.rate;
      // The video was meant to start after the ad; start it now rather than wait for the player.
      if (v.paused && !v.ended) { try { const p = v.play(); if (p && p.catch) p.catch(() => {}); } catch (e) {} }
    }
  }

  // 7. Network Sniffer + Built-in IDM Floating Pill (Coordinate Hit-Test on Videos + Selection + Drop Basket)
  const AD_HOSTS = [
    'doubleclick.net', 'googlesyndication.com', 'googleadservices.com',
    'adnxs.com', 'adsrvr.org', 'taboola.com', 'outbrain.com',
    'popads.net', 'popcash.net', 'propellerads.com', 'exoclick.com',
    'scorecardresearch.com', 'criteo.com', 'pubmatic.com', 'rubiconproject.com',
    'youtube.com/pagead/', 'youtube.com/api/stats/ads', 'youtube.com/ptracking',
    'youtube.com/get_midroll_'
  ];
  const MEDIA_EXTS = ['.mp4', '.mkv', '.webm', '.mov', '.m3u8', '.mpd', '.flac', '.alac', '.m4a', '.wav', '.mp3', '.ogg', '.opus'];
  const FILE_EXTS = ['.zip', '.7z', '.rar', '.tar', '.gz', '.iso', '.exe', '.msi', '.pdf', '.dmg', '.deb'];
  const ALL_EXTS = MEDIA_EXTS.concat(FILE_EXTS);
  const capturedStreams = [];
  let refreshFloatingPill = null; // set by the floating overlay once it exists

  function requestSizeProbe(targetUrl) {
    if (!targetUrl || probedSizes.has(targetUrl) || targetUrl === location.href) return;
    probedSizes.set(targetUrl, 'Probing...');
    postSecure('PROBE_STREAM:' + safeJson({
      url: targetUrl,
      referer: location.href,
      cookie: document.cookie || ''
    }));
  }

  function addCapturedStream(rawUrl, kindHint) {
    if (!rawUrl || !String(rawUrl).startsWith('http')) return;
    const urlStr = String(rawUrl);
    if (urlStr.startsWith('blob:')) return;
    if (capturedStreams.some(s => s.url === urlStr)) return;
    const cleanPath = urlStr.split('?')[0].toLowerCase();
    const ext = ALL_EXTS.find(e => cleanPath.endsWith(e)) || kindHint || '.mp4';
    let labelName = 'Stream ' + ext.toUpperCase();
    try {
      const seg = cleanPath.split('/').pop();
      if (seg && seg.length > 2) labelName = decodeURIComponent(seg);
    } catch (e) {}
    capturedStreams.unshift({ url: urlStr, ext: ext.toUpperCase(), name: labelName });
    if (capturedStreams.length > 20) capturedStreams.pop();
    requestSizeProbe(urlStr);
    postSecure('STREAM:' + urlStr);
  }

  fixedFn('__shunnoOnNativeStream', function(info) {
    if (!info || !info.url || !String(info.url).startsWith('http')) return;
    const urlStr = String(info.url);
    if (capturedStreams.some(s => s.url === urlStr)) return;
    const ext = String(info.ext || '.MP4').toUpperCase();
    const name = String(info.name || (document.title || 'Media Stream')).trim();
    if (info.size_label) probedSizes.set(urlStr, info.size_label);
    capturedStreams.unshift({ url: urlStr, ext: ext, name: name });
    if (capturedStreams.length > 24) capturedStreams.pop();
  });

  fixedFn('__shunnoOnStreamProbed', function(info) {
    if (!info || !info.url) return;
    probedSizes.set(info.url, info.size_label || 'Stream');
    const item = capturedStreams.find(s => s.url === info.url);
    if (item && info.resolved_name) {
      item.name = info.resolved_name;
    }
    // Internal reference only: a page could replace a window property to read probe results.
    if (refreshFloatingPill) refreshFloatingPill(info.url, info.size_label);
  });

  // Ad request by host (and path for the YouTube entries), never by text elsewhere in the URL:
  // a search for "criteo.com" or a link carrying it in a query string is not an ad.
  // Ad media from googlevideo carries an "expire" stamp far from now (uBlock's rule for this uses a
  // fixed date range that needs editing as time passes; here the range follows the clock).
  function ytAdSegment(str) {
    const m = /\.googlevideo\.com\/videoplayback\?expire=(\d+)&/.exec(str);
    if (!m) return false;
    const exp = Number(m[1]), now = Date.now() / 1000;
    return exp < now - 200 * 86400 || exp > now + 60 * 86400;
  }

  // On YouTube the player's own first party pings (pagead, stats/ads, ptracking) are left to the
  // filter lists, which block exactly what uBlock blocks: refusing all of them here (and with an
  // error the lists would not give) was one more difference YouTube could notice.
  const YT_FIRST_PARTY = /^youtube\.com\//;
  function isAdRequest(str) {
    // YouTube: requests are left to the browser's filter lists (network level), as in Brave.
    if (isYouTube && !YT_OWN) return false;
    if (isYouTube && !ytSafe && ytAdSegment(String(str))) return true;
    let u;
    try { u = new URL(str, location.href); } catch (e) { return false; }
    const host = u.hostname.toLowerCase();
    const hostPath = host + u.pathname.toLowerCase();
    return AD_HOSTS.some(h => {
      if (isYouTube && YT_FIRST_PARTY.test(h)) return false;
      const slash = h.indexOf('/');
      if (slash < 0) return host === h || host.endsWith('.' + h);
      const hh = h.slice(0, slash);
      return (host === hh || host.endsWith('.' + hh)) && hostPath.slice(host.length).startsWith(h.slice(slash));
    });
  }

  function inspectUrl(raw) {
    if (!raw) return false;
    const str = String(raw);
    const lower = str.toLowerCase();
    const cleanLower = lower.split('?')[0];
    if (ADBLOCK_ON && isAdRequest(str)) {
      postSecure('AD_BLOCKED');
      return true;
    }
    if (str.startsWith('http')) {
      if (ALL_EXTS.some(ext => cleanLower.endsWith(ext))) {
        addCapturedStream(str);
      } else if (
        lower.includes('googlevideo.com/videoplayback')
        || lower.includes('mime=video')
        || lower.includes('mime=audio')
        || lower.includes('/manifest.mpd')
        || lower.includes('/playlist.m3u8')
      ) {
        let cleanedStream = str;
        if (lower.includes('googlevideo.com/videoplayback')) {
          cleanedStream = str.replace(/&range=[^&]+/g, '').replace(/&rbuf=[^&]+/g, '');
        }
        const hint = lower.includes('mime=audio') ? '.m4a' : (lower.includes('.m3u8') ? '.m3u8' : '.mp4');
        addCapturedStream(cleanedStream, hint);
      }
    }
    return false;
  }

  // Proxy wrappers: the page still sees native functions (toString), as with the other hooks.
  // A blocked request fails like a network error (TypeError), with no wording that names Shunno.
  window.fetch = new Proxy(window.fetch, { apply: (t, self, args) => {
    let blocked = false;
    try { const input = args[0]; blocked = inspectUrl((typeof input === 'string') ? input : (input && input.url)); } catch (e) {}
    if (blocked) return Promise.reject(new TypeError('Failed to fetch'));
    return Reflect.apply(t, self, args);
  } });

  const xhrBlocked = new WeakSet();
  XMLHttpRequest.prototype.open = new Proxy(XMLHttpRequest.prototype.open, { apply: (t, self, args) => {
    let blocked = false;
    try { blocked = inspectUrl(args[1]); } catch (e) {}
    if (blocked) { xhrBlocked.add(self); return undefined; }
    xhrBlocked.delete(self);
    return Reflect.apply(t, self, args);
  } });
  XMLHttpRequest.prototype.send = new Proxy(XMLHttpRequest.prototype.send, { apply: (t, self, args) => {
    if (xhrBlocked.has(self)) return undefined;
    return Reflect.apply(t, self, args);
  } });

  function triggerNativeDownload(targetUrl, threads, via) {
    if (!targetUrl) return;
    postSecure('FLOAT_DL:' + safeJson({
      url: targetUrl,
      threads: threads || 16,
      via: via || '',
      referer: location.href,
      cookie: document.cookie || ''
    }));
  }

  // Fields the user typed in, for tab_probe.js: a tab with text in one of them is not unloaded.
  const typedIn = new Set();
  document.addEventListener('input', (e) => {
    if (!e.isTrusted) return;
    if (typedIn.size > 40) typedIn.forEach(x => { if (!x.isConnected) typedIn.delete(x); });
    typedIn.add(e.composedPath()[0]);
  }, true);
  fixedFn('__shunnoTyped', () => [...typedIn]);
  fixedFn('__shunnoTogglePiP', async function() {
    try {
      if (document.pictureInPictureElement) {
        await document.exitPictureInPicture();
        return;
      }
      const vids = Array.from(document.querySelectorAll('video')).filter(v => v.readyState >= 1 && v.videoWidth > 0);
      if (vids.length > 0) {
        await vids[0].requestPictureInPicture();
      }
    } catch (e) {}
  });

  function installFloatingOverlay() {
    if (!document.documentElement || document.getElementById('shunno-float-host')) return;

    const host = document.createElement('div');
    host.id = 'shunno-float-host';
    host.style.cssText = 'position:fixed;top:0;left:0;width:0;height:0;z-index:2147483647;pointer-events:none;';
    // Closed: the page cannot reach (or script clicks on) the download controls.
    const shadow = host.attachShadow({ mode: 'closed' });

    const styleEl = document.createElement('style');
    styleEl.textContent = `
      @keyframes shunnoPopIn {
        from { opacity: 0; transform: translateY(5px) scale(0.95); }
        to   { opacity: 1; transform: translateY(0) scale(1); }
      }
      .pill-wrap {
        position: fixed;
        pointer-events: auto;
        display: none;
        align-items: center;
        gap: 4px;
        background: rgba(20, 20, 24, 0.95);
        color: #FFFFFF;
        border: 1px solid rgba(255, 255, 255, 0.25);
        border-radius: 10px;
        padding: 4px 8px;
        font-family: system-ui, "Segoe UI", sans-serif;
        font-size: 12px;
        font-weight: 600;
        box-shadow: 0 8px 24px rgba(0, 0, 0, 0.42);
        animation: shunnoPopIn 0.2s cubic-bezier(0.22, 1, 0.36, 1);
      }
      .pill-main {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        cursor: pointer;
        padding: 2px 5px;
        border-radius: 6px;
      }
      .pill-main:hover { background: #0A84FF; }
      .pip-btn {
        background: rgba(255,255,255,0.14);
        color: #fff;
        border: none;
        border-radius: 6px;
        padding: 3px 7px;
        font-size: 11px;
        font-weight: 700;
        cursor: pointer;
      }
      .pip-btn:hover { background: #30D158; color: #000; }
      .badge {
        background: #30D158;
        color: #000;
        font-size: 10px;
        font-weight: 800;
        padding: 1px 6px;
        border-radius: 5px;
      }
      .menu {
        position: fixed;
        pointer-events: auto;
        display: none;
        flex-direction: column;
        gap: 6px;
        min-width: min(220px, calc(100vw - 16px));
        box-sizing: border-box;
        max-width: 280px;
        max-height: 260px;
        overflow-y: auto;
        background: rgba(20, 20, 24, 0.97);
        color: #fff;
        border: 1px solid rgba(255, 255, 255, 0.25);
        border-radius: 16px;
        padding: 10px;
        font-family: system-ui, "Segoe UI", sans-serif;
        font-size: 12px;
        box-shadow: 0 14px 36px rgba(0, 0, 0, 0.50);
      }
      .menu-hdr {
        display: flex;
        justify-content: space-between;
        align-items: center;
        font-weight: 700;
        font-size: 12px;
        color: #30D158;
        border-bottom: 1px solid rgba(255,255,255,0.14);
        padding-bottom: 6px;
      }
      .row {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 8px;
        padding: 6px 7px;
        border-radius: 8px;
        background: rgba(255,255,255,0.08);
      }
      .row:hover { background: rgba(10,132,255,0.35); }
      .name {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        flex: 1;
        min-width: 0;
        font-size: 11.5px;
      }
      .go {
        background: #0A84FF;
        color: #fff;
        border: none;
        border-radius: 6px;
        padding: 4px 9px;
        font-size: 11px;
        font-weight: 700;
        cursor: pointer;
        flex-shrink: 0;
      }
      .go:hover { background: #30D158; color: #000; }
    `;
    let styledViaSheet = false;
    try {
      if ('adoptedStyleSheets' in shadow && typeof CSSStyleSheet === 'function') {
        const sheet = new CSSStyleSheet();
        sheet.replaceSync(styleEl.textContent);
        shadow.adoptedStyleSheets = [sheet];
        styledViaSheet = true;
      }
    } catch (e) {}
    if (!styledViaSheet) shadow.appendChild(styleEl);

    const pillWrap = document.createElement('div');
    pillWrap.className = 'pill-wrap';
    pillWrap.style.display = 'none';

    const pillMain = document.createElement('div');
    pillMain.className = 'pill-main';

    const badge = document.createElement('span');
    badge.className = 'badge';
    badge.textContent = '0↓';

    const pillText = document.createElement('span');
    pillText.textContent = 'Download';

    const caret = document.createElement('span');
    caret.style.opacity = '0.75';
    caret.textContent = '▾';

    pillMain.appendChild(badge);
    pillMain.appendChild(pillText);
    pillMain.appendChild(caret);

    const pipBtn = document.createElement('button');
    pipBtn.className = 'pip-btn';
    pipBtn.textContent = '📺 PiP';
    pipBtn.title = 'Picture-in-Picture';
    pipBtn.onclick = (e) => {
      e.stopPropagation();
      window.__shunnoTogglePiP();
    };

    pillWrap.appendChild(pillMain);
    pillWrap.appendChild(pipBtn);

    const menu = document.createElement('div');
    menu.className = 'menu';
    menu.style.display = 'none';

    shadow.appendChild(pillWrap);
    shadow.appendChild(menu);
    document.documentElement.appendChild(host);

    let activeItems = [];
    let activeBaseLabel = 'Download';
    let hideTimer = null;

    refreshFloatingPill = function(url, sizeLabel) {
      if (activeItems.length === 1 && activeItems[0].url === url && pillWrap.style.display !== 'none') {
        pillText.textContent = activeBaseLabel + ' (' + sizeLabel + ')';
      }
    };

    function scheduleHide(delayMs) {
      clearTimeout(hideTimer);
      hideTimer = setTimeout(() => {
        if (!pillWrap.matches(':hover') && !menu.matches(':hover')) {
          pillWrap.style.display = 'none';
          menu.style.display = 'none';
        }
      }, delayMs || 1200);
    }

    pillWrap.addEventListener('mouseenter', () => clearTimeout(hideTimer));
    pillWrap.addEventListener('mouseleave', () => scheduleHide());
    menu.addEventListener('mouseenter', () => clearTimeout(hideTimer));
    menu.addEventListener('mouseleave', () => scheduleHide());

    function showPillAt(x, y, baseLabel, items, isVideo) {
      if (!items || items.length === 0) return;
      clearTimeout(hideTimer);
      activeItems = items;
      activeBaseLabel = baseLabel;
      pipBtn.style.display = isVideo ? 'inline-block' : 'none';
      items.slice(0, 6).forEach(it => { if (!it.via) requestSizeProbe(it.url); });

      if (items.length === 1) {
        const sz = probedSizes.get(items[0].url);
        pillText.textContent = sz ? (baseLabel + ' (' + sz + ')') : baseLabel;
      } else {
        pillText.textContent = baseLabel + ' (' + items.length + ')';
      }

      const left = Math.min(window.innerWidth - 270, Math.max(8, x));
      const top = Math.min(window.innerHeight - 48, Math.max(8, y));
      pillWrap.style.left = left + 'px';
      pillWrap.style.top = top + 'px';
      pillWrap.style.display = 'inline-flex';
    }

    pillMain.addEventListener('click', (e) => {
      e.stopPropagation();
      if (!e.isTrusted) return;
      if (activeItems.length === 1) {
        triggerNativeDownload(activeItems[0].url, 16, activeItems[0].via);
        pillWrap.style.display = 'none';
        return;
      }
      // A second click on the open button closes the list.
      if (menu.style.display === 'flex') { menu.style.display = 'none'; return; }
      while (menu.firstChild) menu.removeChild(menu.firstChild);

      const hdr = document.createElement('div');
      hdr.className = 'menu-hdr';
      const hdrTitle = document.createElement('span');
      hdrTitle.textContent = '⚡ Downloads (' + activeItems.length + ' items)';
      const closeBtn = document.createElement('span');
      closeBtn.style.cssText = 'cursor:pointer;color:#aaa;padding:0 4px;';
      closeBtn.textContent = '✕';
      closeBtn.onclick = () => { menu.style.display = 'none'; };
      hdr.appendChild(hdrTitle);
      hdr.appendChild(closeBtn);
      menu.appendChild(hdr);

      activeItems.forEach((it) => {
        const row = document.createElement('div');
        row.className = 'row';
        const b = document.createElement('span');
        b.className = 'badge';
        const sz = probedSizes.get(it.url);
        b.textContent = it.ext.replace('.', '') + (sz ? (' • ' + sz) : '');
        const nm = document.createElement('span');
        nm.className = 'name';
        nm.title = it.url;
        nm.textContent = it.name;
        const go = document.createElement('button');
        go.className = 'go';
        go.textContent = it.via ? 'Get' : '16T';
        go.onclick = (ev) => {
          if (!ev.isTrusted) return;
          triggerNativeDownload(it.url, 16, it.via);
          menu.style.display = 'none';
          pillWrap.style.display = 'none';
        };
        row.appendChild(b);
        row.appendChild(nm);
        row.appendChild(go);
        menu.appendChild(row);
      });

      // Inside the window whatever its size: shrink to fit, slide left of the pill's edge, flip above.
      const vw = window.innerWidth, vh = window.innerHeight;
      menu.style.maxWidth = Math.min(280, Math.max(120, vw - 16)) + 'px';
      menu.style.maxHeight = Math.min(260, Math.max(120, vh - 16)) + 'px';
      menu.style.visibility = 'hidden';
      menu.style.display = 'flex';
      const mr = menu.getBoundingClientRect();
      const pillTop = parseFloat(pillWrap.style.top) || 0;
      let ml = parseFloat(pillWrap.style.left) || 8;
      ml = Math.max(8, Math.min(ml, vw - mr.width - 8));
      let mt = pillTop + 36;
      if (mt + mr.height > vh - 8) mt = Math.max(8, pillTop - mr.height - 6);
      menu.style.left = ml + 'px';
      menu.style.top = mt + 'px';
      menu.style.visibility = 'visible';
    });

    // Items offered for one media element. Streaming players (blob:/MSE, HLS, DASH) have no direct
    // file URL, so the first item hands the page URL to yt-dlp, exactly like IDM's "Download this video".
    function buildMediaItems(m) {
      if (isYouTube && window.__shunnoYtStreams.length === 0) {
        ytHarvestNow();
      }
      const isAud = m.tagName === 'AUDIO';
      const items = [];
      const directSrc = m.currentSrc || m.src || '';
      const hasDirectFile = /^https?:/i.test(directSrc);
      if (hasDirectFile) addCapturedStream(directSrc, isAud ? '.m4a' : '.mp4');
      m.querySelectorAll('source').forEach(s => {
        if (s.src && /^https?:/i.test(s.src)) addCapturedStream(s.src);
      });
      const title = (document.title || (isAud ? 'Audio' : 'Video')).replace(' - YouTube', '').trim();
      if (!hasDirectFile || isYouTube) {
        if (!isAud) {
          items.push({
            url: location.href,
            ext: '.VIDEO',
            name: (isYouTube ? 'Best quality: ' : 'This video: ') + title,
            via: 'page'
          });
        }
        // Audio only, resolved by yt-dlp from the page. Original keeps the source codec (no re-encode);
        // FLAC is a lossless copy of that decoded audio, larger but not higher quality.
        items.push({ url: location.href, ext: '.AUDIO', name: 'Audio, original quality: ' + title, via: 'page-audio' });
        items.push({ url: location.href, ext: '.FLAC', name: 'Audio as FLAC: ' + title, via: 'page-flac' });
      }
      if (hasDirectFile && !items.some(x => x.url === directSrc)) {
        items.push({ url: directSrc, ext: isAud ? '.M4A' : '.MP4', name: title });
      }
      (window.__shunnoYtStreams || []).forEach(ys => {
        if (!items.some(x => x.url === ys.url)) items.push(ys);
      });
      capturedStreams.forEach(s => {
        if (!items.some(x => x.url === s.url)) items.push(s);
      });
      return items;
    }

    function mediaIsShowable(m) {
      const r = m.getBoundingClientRect();
      if (m.tagName === 'AUDIO') return r.width >= 140 && r.height >= 20;
      return r.width >= 160 && r.height >= 90 && r.bottom > 0 && r.top < window.innerHeight;
    }

    function showForMedia(m, holdMs) {
      const rect = m.getBoundingClientRect();
      const items = buildMediaItems(m);
      if (items.length === 0) return false;
      const isAud = m.tagName === 'AUDIO';
      // Single item: one click downloads. Several: click opens the quality / stream list.
      const label = items.length === 1 ? (isAud ? 'Download audio' : 'Download this video') : (isAud ? 'Download audio' : 'Download video');
      showPillAt(rect.right - 265, Math.max(8, rect.top + 10), label, items, !isAud);
      if (holdMs) scheduleHide(holdMs);
      return true;
    }

    // IDM behaviour: the bar also appears by itself when a video starts playing (once per element).
    const autoShown = new WeakSet();
    document.addEventListener('play', (e) => {
      const m = e.target;
      if (!m || m.tagName !== 'VIDEO' || autoShown.has(m) || !mediaIsShowable(m)) return;
      autoShown.add(m);
      showForMedia(m, 4500);
    }, true);

    // Coordinate-based hit-testing so transparent overlays on top of <video> never block the floating bar.
    function checkPointForMediaOrLink(clientX, clientY, eventTarget) {
      const mediaEls = Array.from(document.querySelectorAll('video, audio'));
      for (const m of mediaEls) {
        const rect = m.getBoundingClientRect();
        if (mediaIsShowable(m) &&
            clientX >= rect.left && clientX <= rect.right &&
            clientY >= rect.top && clientY <= rect.bottom) {
          if (showForMedia(m)) return;
        }
      }

      const elAtPt = document.elementFromPoint(clientX, clientY) || eventTarget;
      const linkEl = elAtPt && elAtPt.closest ? elAtPt.closest('a[href]') : null;
      if (linkEl && linkEl.href && linkEl.href.startsWith('http')) {
        const cleanHref = linkEl.href.split('?')[0].toLowerCase();
        const matchedExt = ALL_EXTS.find(ext => cleanHref.endsWith(ext));
        if (matchedExt) {
          const rect = linkEl.getBoundingClientRect();
          let fname = 'File ' + matchedExt;
          try {
            fname = decodeURIComponent(cleanHref.split('/').pop() || fname);
          } catch (e) {}
          showPillAt(
            rect.left,
            Math.max(8, rect.top - 36),
            'Download ' + matchedExt.toUpperCase(),
            [{ url: linkEl.href, ext: matchedExt.toUpperCase(), name: fname }],
            false
          );
          return;
        }
      }
      scheduleHide();
    }

    document.addEventListener('mouseup', (e) => {
      setTimeout(() => {
        const sel = window.getSelection();
        if (!sel || sel.isCollapsed) return;
        const foundUrls = new Set();
        const text = sel.toString() || '';
        const urlMatches = text.match(/https?:\/\/[^\s"'<>]+/g);
        if (urlMatches) urlMatches.forEach(u => foundUrls.add(u));
        if (sel.rangeCount > 0) {
          const frag = sel.getRangeAt(0).cloneContents();
          frag.querySelectorAll('a[href]').forEach(a => {
            if (a.href && a.href.startsWith('http')) foundUrls.add(a.href);
          });
        }
        if (foundUrls.size > 0) {
          const items = Array.from(foundUrls).slice(0, 25).map(u => {
            const clean = u.split('?')[0];
            let seg = clean.split('/').pop() || 'link';
            try { seg = decodeURIComponent(seg); } catch (err) {}
            const ext = ALL_EXTS.find(ex => clean.toLowerCase().endsWith(ex)) || '.LINK';
            return { url: u, ext: ext.toUpperCase(), name: seg };
          });
          showPillAt(e.clientX + 10, e.clientY + 12, 'Download Selected', items, false);
        }
      }, 30);
    }, true);

    let lastMoveCheck = 0;
    document.addEventListener('mousemove', (e) => {
      const now = Date.now();
      if (now - lastMoveCheck < 140) return;
      lastMoveCheck = now;
      checkPointForMediaOrLink(e.clientX, e.clientY, e.target);
    }, { passive: true, capture: true });
  }

  // 7b. Element hiding (cosmetic filtering) from the native adblock engine, top frame only.
  // Constructable stylesheets are not blocked by page CSP; each rule is inserted separately so an
  // invalid selector from a filter list cannot disable the others.
  if (ADBLOCK_ON && window.top === window) {
    let cosmeticSheet = null;
    let genericOff = false;
    let cosmeticTimer = null;
    const cosmeticObserver = new MutationObserver(() => {
      if (cosmeticTimer) return;
      cosmeticTimer = setTimeout(() => { cosmeticTimer = null; collectAndSend(document); }, 800);
    });
    // `generic` false: the lists switch generic hiding off here (YouTube), so the page's classes are
    // not collected any more; on YouTube that scan ran all through the start of a video.
    fixedFn('__shunnoApplyCosmetic', function(css, generic) {
      if (generic === false && !genericOff) { genericOff = true; cosmeticObserver.disconnect(); }
      if (typeof css !== 'string' || !css) return;
      try {
        if (!cosmeticSheet) {
          cosmeticSheet = new CSSStyleSheet();
          document.adoptedStyleSheets = [...document.adoptedStyleSheets, cosmeticSheet];
        }
        css.split('\n').forEach(rule => {
          if (!rule) return;
          try { cosmeticSheet.insertRule(rule, cosmeticSheet.cssRules.length); } catch (e) {}
        });
      } catch (e) {
        const st = document.createElement('style');
        st.textContent = css;
        appendWhenReady(st);
      }
    });
    const sentClasses = new Set();
    const sentIds = new Set();
    function collectAndSend(rootEl) {
      if (genericOff) return;
      const classes = [];
      const ids = [];
      const scope = rootEl && rootEl.querySelectorAll ? rootEl : document;
      const nodes = scope.querySelectorAll('[class],[id]');
      for (let i = 0; i < nodes.length && classes.length + ids.length < 3000; i++) {
        const el = nodes[i];
        if (el.id && !sentIds.has(el.id)) { sentIds.add(el.id); ids.push(el.id); }
        const cl = el.classList;
        if (cl) for (let j = 0; j < cl.length; j++) {
          if (!sentClasses.has(cl[j])) { sentClasses.add(cl[j]); classes.push(cl[j]); }
        }
      }
      if (classes.length || ids.length) {
        postSecure('COSMETIC:' + safeJson({ url: location.href, classes: classes, ids: ids }));
      }
    }
    // Page-specific rules as early as possible, generic class/id rules once the DOM exists.
    postSecure('COSMETIC:' + safeJson({ url: location.href, classes: [], ids: [], first: true }));
    const startCosmetic = () => {
      collectAndSend(document);
      if (document.body && !genericOff) cosmeticObserver.observe(document.body, { childList: true, subtree: true });
    };
    if (document.readyState === 'loading') window.addEventListener('DOMContentLoaded', startCosmetic, { once: true });
    else startCosmetic();
  }

  // 8. Debounced MutationObserver + Video Event Listener for YouTube Ad Skipper & Cookie Auto-Rejector
  if (ADBLOCK_ON || SPONSORBLOCK_ON || REJECT_COOKIES_ON) {
    const styleSheet = document.createElement('style');
    if (ADBLOCK_ON || SPONSORBLOCK_ON) {
      // On YouTube only what uBlock Origin hides there (EasyList sets generichide for youtube.com:
      // generic ad selectors are bait YouTube checks); elsewhere the generic set.
      styleSheet.textContent = isYouTube && !YT_OWN ? '' : isYouTube
        ? 'ytd-rich-item-renderer:has(ytd-ad-slot-renderer), ytd-ad-slot-renderer, ytd-banner-promo-renderer, #masthead-ad, .ad-showing .ytp-ad-player-overlay { display: none !important; }'
        : 'ytd-reel-shelf-renderer, ytd-rich-section-renderer, ytd-ad-slot-renderer, ytd-banner-promo-renderer, #masthead-ad, .ad-showing .ytp-ad-player-overlay, .ytp-ad-module, ins.adsbygoogle, [id^="google_ads_"], [class*="taboola"], [class*="outbrain"] { display: none !important; }';
    }
    appendWhenReady(styleSheet);

    // Cookie banners: known consent platforms' "reject" buttons, or a "Reject all"/"Decline all"
    // button inside an element that is clearly a cookie/consent banner. Never any button whose id
    // merely contains "reject" (that clicked moderation and admin buttons on unrelated pages).
    const clickedConsent = new WeakSet();
    function rejectCookieBanners() {
      const known = '#onetrust-reject-all-handler, .fc-cta-do-not-consent, #didomi-notice-disagree-button, #CybotCookiebotDialogBodyButtonDecline, .cmpboxbtnno, .qc-cmp2-summary-buttons button[mode="secondary"]';
      const banner = /(cookie|consent|gdpr|cmp|privacy-banner)/i;
      const label = /^(reject|decline|refuse|deny)( all)?( cookies)?$/i;
      const pick = [];
      document.querySelectorAll(known).forEach(b => pick.push(b));
      document.querySelectorAll('button, [role="button"]').forEach(b => {
        const raw = b.getAttribute('aria-label') || b.textContent || '';
        if (raw.length > 120) return;
        const text = raw.trim().replace(/\s+/g, ' ');
        if (!label.test(text)) return;
        for (let el = b.parentElement, depth = 0; el && depth < 8; el = el.parentElement, depth++) {
          if (banner.test((el.id || '') + ' ' + (typeof el.className === 'string' ? el.className : ''))) { pick.push(b); return; }
        }
      });
      pick.forEach(b => { if (!clickedConsent.has(b)) { clickedConsent.add(b); b.click(); } });
    }

    // Two jobs, each only as often as it needs. The consent check reads every button on the page, so
    // it runs at most every 600 ms, and only for the first 20 s, when banners appear (it used to run
    // on every frame in which anything changed, for as long as the page was open). The YouTube ad
    // check watches the player itself (skipYtAdImmediately); here it only has to find the player.
    const consentUntil = performance.now() + 20000;
    let consentTimer = null;
    let playerScheduled = false;
    const observer = new MutationObserver(() => {
      if (isYouTube && !playerScheduled) {
        playerScheduled = true;
        requestAnimationFrame(() => { playerScheduled = false; skipYtAdImmediately(); });
      }
      if (REJECT_COOKIES_ON && !consentTimer) {
        if (performance.now() < consentUntil) {
          consentTimer = setTimeout(() => { consentTimer = null; rejectCookieBanners(); }, 600);
        } else if (!isYouTube) {
          observer.disconnect();
        }
      }
    });

    const startObserver = () => {
      if (document.body) {
        if (isYouTube || REJECT_COOKIES_ON) observer.observe(document.body, { childList: true, subtree: true });
        skipYtAdImmediately();
        if (REJECT_COOKIES_ON) { rejectCookieBanners(); setTimeout(rejectCookieBanners, 3000); }
      }
    };
    if (document.body) startObserver();
    else window.addEventListener('DOMContentLoaded', startObserver, { once: true });

    document.addEventListener('loadedmetadata', skipYtAdImmediately, true);
    document.addEventListener('play', skipYtAdImmediately, true);
    document.addEventListener('durationchange', skipYtAdImmediately, true);
  }

  // 9. Audio Activity Reporter
  let lastAudioPlaying = false;
  function reportAudioState() {
    const media = Array.from(document.querySelectorAll('video, audio'));
    const playing = media.some(m => !m.paused && !m.ended && m.readyState > 2);
    if (playing !== lastAudioPlaying) {
      lastAudioPlaying = playing;
      postSecure('AUDIO_STATE:' + (playing ? '1' : '0'));
    }
  }
  document.addEventListener('play', reportAudioState, true);
  document.addEventListener('pause', reportAudioState, true);
  document.addEventListener('ended', reportAudioState, true);

  fixedFn('__shunnoSyncYtStreams', function(list) {
    if (!Array.isArray(list)) return;
    list.forEach(it => {
      if (it && it.url && !capturedStreams.some(s => s.url === it.url)) {
        capturedStreams.push(it);
        requestSizeProbe(it.url);
      }
    });
  });

  fixedFn('__shunnoGrabAllPageLinks', function() {
    const found = [];
    const seen = new Set();
    function pushItem(url, nameHint, extHint) {
      if (!url || !String(url).startsWith('http') || String(url).startsWith('blob:')) return;
      const u = String(url);
      if (seen.has(u)) return;
      seen.add(u);
      const clean = u.split('?')[0];
      let name = nameHint || 'Media / File';
      try {
        const seg = decodeURIComponent(clean.split('/').pop() || '');
        if (seg && seg.length > 2) name = seg;
      } catch (e) {}
      found.push({ url: u, name: name, ext: extHint || 'FILE' });
    }

    if (window.__shunnoYtStreams && window.__shunnoYtStreams.length > 0) {
      window.__shunnoYtStreams.forEach(s => pushItem(s.url, s.name, s.ext));
    }
    capturedStreams.forEach(s => pushItem(s.url, s.name, s.ext));

    document.querySelectorAll('a[href], video[src], audio[src], source[src]').forEach(el => {
      const raw = el.href || el.src;
      if (!raw || !String(raw).startsWith('http')) return;
      const clean = String(raw).split('?')[0].toLowerCase();
      const matchedExt = ALL_EXTS.find(ext => clean.endsWith(ext));
      if (matchedExt || el.hasAttribute('download') || el.tagName === 'VIDEO' || el.tagName === 'AUDIO') {
        const label = (el.textContent || '').trim() || el.getAttribute('download') || '';
        pushItem(raw, label, (matchedExt || '.media').toUpperCase());
      }
    });

    postSecure('GRAB_RESULTS:' + safeJson(found.slice(0, 60)));
  });

  // 10. Non-Destructive Find-in-Page Range Walker & Match Counter (1 / N)
  window.__shunnoFindMatches = [];
  window.__shunnoFindIdx = -1;
  window.__shunnoFindLastQuery = '';

  fixedFn('__shunnoFindOnPage', function(query, direction) {
    const q = String(query || '').trim();
    if (!q) {
      window.__shunnoFindMatches = [];
      window.__shunnoFindIdx = -1;
      window.__shunnoFindLastQuery = '';
      if (window.getSelection) window.getSelection().removeAllRanges();
      postSecure('FIND_COUNT:0|0');
      return;
    }

    if (q !== window.__shunnoFindLastQuery || window.__shunnoFindMatches.length === 0) {
      window.__shunnoFindLastQuery = q;
      window.__shunnoFindMatches = [];
      window.__shunnoFindIdx = -1;
      const lowerQ = q.toLowerCase();
      const walker = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT, {
        acceptNode(node) {
          if (!node.parentElement) return NodeFilter.FILTER_REJECT;
          const tag = node.parentElement.tagName;
          if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT') return NodeFilter.FILTER_REJECT;
          return node.nodeValue && node.nodeValue.toLowerCase().includes(lowerQ)
            ? NodeFilter.FILTER_ACCEPT
            : NodeFilter.FILTER_SKIP;
        }
      });
      let n;
      while ((n = walker.nextNode())) {
        const txt = n.nodeValue;
        const lowerTxt = txt.toLowerCase();
        let pos = 0;
        while ((pos = lowerTxt.indexOf(lowerQ, pos)) !== -1) {
          const range = document.createRange();
          range.setStart(n, pos);
          range.setEnd(n, pos + q.length);
          window.__shunnoFindMatches.push(range);
          pos += q.length;
          if (window.__shunnoFindMatches.length >= 500) break;
        }
        if (window.__shunnoFindMatches.length >= 500) break;
      }
    }

    const total = window.__shunnoFindMatches.length;
    if (total === 0) {
      postSecure('FIND_COUNT:0|0');
      return;
    }

    if (direction === 'prev') {
      window.__shunnoFindIdx = window.__shunnoFindIdx <= 0 ? total - 1 : window.__shunnoFindIdx - 1;
    } else {
      window.__shunnoFindIdx = (window.__shunnoFindIdx + 1) % total;
    }

    const activeRange = window.__shunnoFindMatches[window.__shunnoFindIdx];
    try {
      const sel = window.getSelection();
      sel.removeAllRanges();
      sel.addRange(activeRange);
      const rect = activeRange.getBoundingClientRect();
      if (rect.top < 0 || rect.bottom > window.innerHeight) {
        activeRange.startContainer.parentElement.scrollIntoView({ behavior: 'smooth', block: 'center' });
      }
    } catch (e) {}

    postSecure('FIND_COUNT:' + (window.__shunnoFindIdx + 1) + '|' + total);
  });

  // 11. Per-Site Cookie & Storage Cleaner
  fixedFn('__shunnoClearSiteStorage', async function() {
    try { localStorage.clear(); } catch (e) {}
    try { sessionStorage.clear(); } catch (e) {}
    try {
      const cookies = document.cookie ? document.cookie.split(';') : [];
      const hostParts = location.hostname.split('.');
      for (const c of cookies) {
        const eq = c.indexOf('=');
        const name = (eq > -1 ? c.slice(0, eq) : c).trim();
        if (!name) continue;
        document.cookie = name + '=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/';
        for (let i = 0; i < hostParts.length - 1; i++) {
          const dom = hostParts.slice(i).join('.');
          document.cookie = name + '=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/; domain=.' + dom;
        }
      }
    } catch (e) {}
    try {
      if (window.caches && caches.keys) {
        const keys = await caches.keys();
        await Promise.all(keys.map(k => caches.delete(k)));
      }
    } catch (e) {}
    try {
      if (window.indexedDB && indexedDB.databases) {
        const dbs = await indexedDB.databases();
        dbs.forEach(db => { if (db && db.name) indexedDB.deleteDatabase(db.name); });
      }
    } catch (e) {}
    postSecure('SITE_DATA_CLEARED:' + (location.hostname || 'site'));
  });

  function sendPageMeta() {
    // Top frame only: a frame's title and address are not the tab's. The browser takes the address
    // itself from WebView2; this message supplies title, cookies and user agent.
    if (window.top !== window) return;
    postSecure('META:' + safeJson({
      title: document.title || location.hostname || location.href,
      url: location.href,
      cookie: document.cookie || '',
      ua: navigator.userAgent || ''
    }));
  }

  if (document.documentElement) installFloatingOverlay();
  window.addEventListener('DOMContentLoaded', () => {
    if (isYouTube) ytHarvestNow();
    sendPageMeta();
    const titleEl = document.querySelector('title');
    if (titleEl) {
      new MutationObserver(sendPageMeta).observe(titleEl, { childList: true, characterData: true, subtree: true });
    }
    document.querySelectorAll('video source, audio source, video[src], audio[src]').forEach(el => {
      if (el.src) inspectUrl(el.src);
    });
    installFloatingOverlay();
  });
  window.addEventListener('load', sendPageMeta);
  window.addEventListener('popstate', sendPageMeta);
  window.addEventListener('hashchange', sendPageMeta);
  try {
    // Proxy wrappers (pages that check for native history functions see native ones).
    history.pushState = new Proxy(history.pushState, { apply: (t, self, args) => {
      const r = Reflect.apply(t, self, args);
      setTimeout(sendPageMeta, 30);
      return r;
    } });
    history.replaceState = new Proxy(history.replaceState, { apply: (t, self, args) => {
      const r = Reflect.apply(t, self, args);
      setTimeout(sendPageMeta, 30);
      return r;
    } });
  } catch (e) {}

  document.addEventListener('keydown', (e) => {
    if (!e.isTrusted) return; // a page's synthetic key events must not close or open tabs
    if (e.key === 'F11') {
      e.preventDefault();
      postSecure('KEY:f11');
    } else if (e.ctrlKey && e.key === 'Tab') {
      e.preventDefault();
      postSecure(e.shiftKey ? 'KEY:prev_tab' : 'KEY:next_tab');
    } else if (e.ctrlKey && !e.shiftKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 't' || k === 'w' || k === 'j' || k === 'k') {
        e.preventDefault();
        postSecure('KEY:' + k);
      } else if (e.code === 'Equal' || e.code === 'NumpadAdd' || k === '=' || k === '+') {
        e.preventDefault();
        e.stopPropagation();
        postSecure('KEY:zoom_in');
      } else if (e.code === 'Minus' || e.code === 'NumpadSubtract' || k === '-') {
        e.preventDefault();
        e.stopPropagation();
        postSecure('KEY:zoom_out');
      } else if (e.code === 'Digit0' || e.code === 'Numpad0' || k === '0') {
        e.preventDefault();
        e.stopPropagation();
        postSecure('KEY:zoom_reset');
      }
    }
  }, true);

  // Peek (Arc): Shift+click a link previews it in a floating panel instead of a new window.
  document.addEventListener('click', (e) => {
    if (!e.isTrusted || !window.__shunnoPeekOn || !e.shiftKey || e.ctrlKey || e.metaKey || e.altKey || e.button !== 0) return;
    const a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (!a || a.hasAttribute('download')) return;
    let href = '';
    try { href = new URL(a.href, location.href).href; } catch (err) { return; }
    if (!/^https?:/i.test(href)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    postSecure('PEEK:' + href);
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.isTrusted && e.key === 'Escape' && !document.fullscreenElement) postSecure('KEY_ESC');
  }, true);

  // ---------------------------------------------------------------- Password manager (Shunno vault)
  // Saves: a submitted login posts PW_OFFER; the browser asks the user before storing anything.
  // Fills: focusing a login field asks for usernames only; the password reaches the page only after
  // the user picks an account in the menu.
  (function passwordManager() {
    if (!/^https?:$/.test(location.protocol)) return;
    // Top-level page only: the browser files a login under the tab's address, so a login typed
    // into an embedded frame of another site must never be offered or filled here.
    if (window.top !== window) return;
    const shown = (el) => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
    const pwFieldsIn = (scope) => Array.from((scope || document).querySelectorAll('input[type=password]')).filter(shown);
    const isTextLike = (el) => el instanceof HTMLInputElement && /^(text|email|tel|)$/i.test(el.getAttribute('type') || '');
    function userFieldFor(pw) {
      const scope = pw.form || document;
      const cands = Array.from(scope.querySelectorAll('input')).filter((el) => isTextLike(el) && shown(el));
      let best = null;
      for (const c of cands) if (c.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING) best = c;
      return best || cands[0] || null;
    }
    let lastOffer = '';
    function capture(fromEl) {
      const scope = (fromEl && (fromEl.form || (fromEl.closest && fromEl.closest('form')))) || null;
      const filled = pwFieldsIn(scope).filter((p) => p.value);
      if (!filled.length) return;
      // Sign-up and change-password forms: the last filled password field is the new one.
      const pw = filled[filled.length - 1];
      const u = userFieldFor(pw);
      const payload = safeJson({ u: u ? u.value.trim() : '', p: pw.value });
      if (payload === lastOffer) return;
      lastOffer = payload;
      postSecure('PW_OFFER:' + payload);
    }
    document.addEventListener('submit', (e) => capture(e.target && e.target.querySelector ? e.target.querySelector('input[type=password]') || e.target : null), true);
    document.addEventListener('click', (e) => {
      const b = e.target && e.target.closest ? e.target.closest('button, input[type=submit], [role=button]') : null;
      if (!b) return;
      const form = b.form || b.closest('form');
      const pw = (form && form.querySelector('input[type=password]')) || document.querySelector('input[type=password]');
      if (pw && pw.value) capture(pw);
    }, true);
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' && e.target && e.target.type === 'password' && e.target.value) capture(e.target);
    }, true);

    // ---- fill menu
    let field = null, host = null, root = null, hideTimer = 0;
    function closeMenu() { if (host) host.style.display = 'none'; }
    function ensureMenu() {
      if (host) return;
      host = document.createElement('div');
      host.style.cssText = 'position:fixed;z-index:2147483647;display:none;';
      root = host.attachShadow({ mode: 'closed' });
      const css = new CSSStyleSheet();
      css.replaceSync(`
        .m{min-width:220px;max-width:340px;background:#fff;color:#1d1d1f;border-radius:10px;padding:4px;
           box-shadow:0 10px 30px rgba(0,0,0,.18),0 0 0 .5px rgba(0,0,0,.12);font:13px -apple-system,"Segoe UI",sans-serif}
        .h{font-size:11px;color:#6e6e73;padding:5px 9px 3px}
        .i{display:flex;gap:8px;align-items:center;padding:7px 9px;border-radius:7px;cursor:pointer}
        .i:hover{background:#0a84ff;color:#fff}
        .k{width:20px;height:20px;border-radius:5px;background:#0a84ff1f;display:flex;align-items:center;justify-content:center;font-size:11px}
        .u{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
        @media (prefers-color-scheme: dark){.m{background:#2c2c2e;color:#f5f5f7}}`);
      root.adoptedStyleSheets = [css];
      // Created on focus, so the page body exists; <head> children are never rendered.
      (document.body || document.documentElement).appendChild(host);
    }
    function place() {
      if (!field || !host) return;
      const r = field.getBoundingClientRect();
      host.style.left = Math.max(4, r.left) + 'px';
      host.style.top = (r.bottom + 4) + 'px';
    }
    window.addEventListener('scroll', () => { if (host && host.style.display !== 'none') place(); }, true);
    document.addEventListener('focusin', (e) => {
      const t = e.target;
      if (!(t instanceof HTMLInputElement)) return;
      const isPw = t.type === 'password';
      const hasPwNear = (t.form ? t.form.querySelector('input[type=password]') : document.querySelector('input[type=password]'));
      if (!isPw && !(isTextLike(t) && hasPwNear)) return;
      field = t;
      postSecure('PW_QUERY');
    }, true);
    document.addEventListener('focusout', () => { clearTimeout(hideTimer); hideTimer = setTimeout(closeMenu, 180); }, true);
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeMenu(); }, true);

    function setValue(el, v) {
      if (NATIVE_VALUE_SET) NATIVE_VALUE_SET.call(el, v); else el.value = v;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
    }
    const accounts = function (list) {
      if (!field || !Array.isArray(list) || !list.length || !document.contains(field)) return;
      ensureMenu();
      const m = document.createElement('div');
      m.className = 'm';
      const h = document.createElement('div');
      h.className = 'h';
      h.textContent = 'Shunno Passwords';
      m.appendChild(h);
      list.forEach((a) => {
        const i = document.createElement('div');
        i.className = 'i';
        const k = document.createElement('span'); k.className = 'k'; k.textContent = '🔑';
        const u = document.createElement('span'); u.className = 'u'; u.textContent = a.u || '(no username)';
        i.appendChild(k); i.appendChild(u);
        i.addEventListener('mousedown', (ev) => {
          ev.preventDefault();
          if (!ev.isTrusted) return; // only a real click fills
          postSecure('PW_FILL:' + a.id);
          closeMenu();
        });
        m.appendChild(i);
      });
      root.replaceChildren(m);
      host.style.display = 'block';
      place();
    };
    const fill = function (u, p) {
      const pw = (field && field.type === 'password' && field) || (field && field.form && field.form.querySelector('input[type=password]')) || pwFieldsIn(null)[0];
      if (!pw) return;
      const uf = (field && field.type !== 'password' && field) || userFieldFor(pw);
      if (uf && u) setValue(uf, u);
      setValue(pw, p);
    };
    // Fixed entry points the browser calls; pages cannot replace them.
    try {
      Object.defineProperty(window, '__shunnoPwAccounts', { value: accounts, writable: false, configurable: false });
      Object.defineProperty(window, '__shunnoPwFill', { value: fill, writable: false, configurable: false });
    } catch (e) {}
  })();
  // 12. Element picker (uBlock style): hover to highlight, click to choose, Broader / Narrower to
  // pick a container, then hide it once or always. "Always" sends the selector to the browser,
  // which saves host##selector in My Filters. Only trusted (real user) input drives it.
  if (window.top === window) (function () {
    let ctxTarget = null;
    document.addEventListener('contextmenu', (e) => { if (e.isTrusted) ctxTarget = e.target; }, true);
    let open = null;
    const esc = (v) => (window.CSS && CSS.escape) ? CSS.escape(v) : String(v).replace(/[^\w-]/g, c => '\\' + c);
    const NOISY = /^(active|hover|focus|focused|open|opened|show|shown|visible|selected|is-.*|has-.*|js-.*)$/;
    function part(el) {
      let s = el.localName;
      if (el.id && el.id.length < 64 && !/\d{3,}/.test(el.id) && !/^[0-9]/.test(el.id)) return s + '#' + esc(el.id);
      const cls = Array.from(el.classList).filter(c => c.length < 48 && !/\d{4,}/.test(c) && !NOISY.test(c)).slice(0, 3);
      if (cls.length) return s + cls.map(c => '.' + esc(c)).join('');
      const p = el.parentElement;
      if (p) {
        const same = Array.from(p.children).filter(c => c.localName === el.localName);
        if (same.length > 1) s += ':nth-of-type(' + (same.indexOf(el) + 1) + ')';
      }
      return s;
    }
    function selectorFor(el) {
      let sel = part(el);
      let cur = el;
      for (let d = 0; d < 4 && !sel.includes('#'); d++) {
        let n = 0;
        try { n = document.querySelectorAll(sel).length; } catch (e) { break; }
        if (n <= 1) break;
        const p = cur.parentElement;
        if (!p || p === document.body || p === document.documentElement) break;
        cur = p;
        sel = part(cur) + ' > ' + sel;
      }
      return sel;
    }
    function count(sel) {
      try { return document.querySelectorAll(sel).length; } catch (e) { return -1; }
    }
    function hideNow(sel) {
      try {
        const sheet = new CSSStyleSheet();
        sheet.insertRule(sel + '{display:none !important}', 0);
        document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
      } catch (e) {
        try { document.querySelectorAll(sel).forEach(n => n.style.setProperty('display', 'none', 'important')); } catch (e2) {}
      }
    }
    function start(fromMenu) {
      if (open) open.close(false);
      if (!document.documentElement) return;
      const host = document.createElement('shunno-picker');
      host.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483647;cursor:crosshair;display:block;';
      const root = host.attachShadow({ mode: 'closed' });
      // Constructable stylesheet: not blocked by a page's style-src CSP, unlike a <style> element.
      const PICKER_CSS = `
        .box{position:fixed;pointer-events:none;border:2px solid #0A84FF;background:rgba(10,132,255,.16);border-radius:3px;transition:all .08s ease-out;display:none}
        .panel{position:fixed;right:16px;bottom:16px;width:340px;box-sizing:border-box;padding:12px;border-radius:16px;cursor:default;
          font:12.5px/1.4 -apple-system,"Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;color:#1d1d1f;background:rgba(250,250,252,.92);
          backdrop-filter:blur(24px) saturate(180%);box-shadow:0 12px 40px rgba(0,0,0,.28),0 0 0 .5px rgba(0,0,0,.12)}
        @media (prefers-color-scheme: dark){.panel{color:#f5f5f7;background:rgba(40,40,44,.9);box-shadow:0 12px 40px rgba(0,0,0,.5),0 0 0 .5px rgba(255,255,255,.12)}
          input{background:rgba(255,255,255,.08)!important;color:#f5f5f7!important} .sec{background:rgba(255,255,255,.12)!important;color:#f5f5f7!important}}
        .t{font-weight:600;font-size:13px;margin-bottom:6px}
        .hint{opacity:.7;margin-bottom:8px}
        input{width:100%;box-sizing:border-box;border:none;border-radius:8px;padding:6px 8px;font:12px ui-monospace,Consolas,monospace;background:rgba(118,118,128,.12);color:#1d1d1f;outline:none}
        .row{display:flex;gap:6px;align-items:center;margin-top:8px}
        .n{flex:1;opacity:.7}
        button{border:none;border-radius:8px;padding:5px 10px;font-weight:600;font-size:12px;font-family:inherit;cursor:pointer}
        .pri{background:#0A84FF;color:#fff} .sec{background:rgba(118,118,128,.16);color:#1d1d1f}
        button:disabled{opacity:.4;cursor:default}`;
      try { const sh = new CSSStyleSheet(); sh.replaceSync(PICKER_CSS); root.adoptedStyleSheets = [sh]; }
      catch (e) { const st = document.createElement('style'); st.textContent = PICKER_CSS; root.appendChild(st); }
      // Built with DOM calls, not innerHTML: pages that enforce Trusted Types refuse HTML strings.
      const h = (tag, attrs, kids) => {
        const el = document.createElement(tag);
        for (const k in (attrs || {})) el.setAttribute(k, attrs[k]);
        (kids || []).forEach(c => el.append(c));
        return el;
      };
      root.append(
        h('div', { class: 'box' }),
        h('div', { class: 'panel' }, [
          h('div', { class: 't' }, ['Hide Element']),
          h('div', { class: 'hint' }, ['Point at an element and click it. Press Esc to stop.']),
          h('input', { spellcheck: 'false', placeholder: 'Click an element on the page', 'aria-label': 'CSS selector' }),
          h('div', { class: 'row' }, [
            h('button', { class: 'sec', 'data-a': 'up', title: 'Choose the element that contains this one' }, ['Broader']),
            h('button', { class: 'sec', 'data-a': 'down', title: 'Back to a smaller element' }, ['Narrower']),
            h('span', { class: 'n' }),
          ]),
          h('div', { class: 'row' }, [
            h('button', { class: 'sec', 'data-a': 'cancel' }, ['Cancel']),
            h('span', { class: 'n' }),
            h('button', { class: 'sec', 'data-a': 'once', title: 'Hide until this page reloads' }, ['Hide Once']),
            h('button', { class: 'pri', 'data-a': 'always', title: 'Hide on this site from now on (saved in My Filters)' }, ['Hide Always']),
          ]),
        ]),
      );
      const box = root.querySelector('.box');
      const panel = root.querySelector('.panel');
      const input = root.querySelector('input');
      const info = root.querySelector('.row .n');
      const btn = (a) => root.querySelector(`[data-a="${a}"]`);
      let chain = [];   // chosen element and its ancestors
      let depth = 0;
      let chosen = false;
      const pageEl = (x, y) => {
        const all = document.elementsFromPoint(x, y);
        return all.find(e => e !== host && e !== document.documentElement && e !== document.body) || null;
      };
      const show = (el) => {
        if (!el) { box.style.display = 'none'; return; }
        const r = el.getBoundingClientRect();
        box.style.display = 'block';
        box.style.left = r.left + 'px'; box.style.top = r.top + 'px';
        box.style.width = r.width + 'px'; box.style.height = r.height + 'px';
      };
      const refresh = () => {
        const n = count(input.value.trim());
        info.textContent = !input.value.trim() ? '' : n < 0 ? 'Not a valid selector' : n === 1 ? '1 element' : n + ' elements';
        const ok = n > 0;
        btn('once').disabled = !ok; btn('always').disabled = !ok;
        btn('up').disabled = !chosen || depth >= chain.length - 1;
        btn('down').disabled = !chosen || depth <= 0;
      };
      const choose = (el) => {
        if (!el) return;
        chain = [];
        for (let c = el; c && c !== document.body && c !== document.documentElement; c = c.parentElement) chain.push(c);
        depth = 0; chosen = chain.length > 0;
        if (!chosen) return;
        input.value = selectorFor(chain[0]);
        show(chain[0]);
        refresh();
      };
      const setDepth = (d) => {
        depth = Math.max(0, Math.min(chain.length - 1, d));
        input.value = selectorFor(chain[depth]);
        show(chain[depth]);
        refresh();
      };
      const inPanel = (e) => e.composedPath().includes(panel);
      const onMove = (e) => { if (!chosen && !inPanel(e)) show(pageEl(e.clientX, e.clientY)); };
      const onClick = (e) => {
        if (inPanel(e)) return;
        e.preventDefault(); e.stopPropagation();
        if (!e.isTrusted) return;
        choose(pageEl(e.clientX, e.clientY));
      };
      const onKey = (e) => {
        if (e.key === 'Escape' && e.isTrusted) { e.preventDefault(); e.stopPropagation(); close(false); }
      };
      const swallow = (e) => { if (!inPanel(e)) { e.preventDefault(); e.stopPropagation(); } };
      host.addEventListener('mousemove', onMove);
      host.addEventListener('click', onClick);
      host.addEventListener('mousedown', swallow);
      host.addEventListener('mouseup', swallow);
      host.addEventListener('contextmenu', swallow);
      window.addEventListener('keydown', onKey, true);
      const onScroll = () => { if (chosen) show(chain[depth]); };
      window.addEventListener('scroll', onScroll, true);
      input.addEventListener('input', () => { chosen = false; show(null); try { const el = document.querySelector(input.value.trim()); if (el) show(el); } catch (e) {} refresh(); });
      panel.addEventListener('click', (e) => {
        const b = e.target.closest && e.target.closest('button');
        if (!b || b.disabled || !e.isTrusted) return;
        const a = b.dataset.a;
        if (a === 'up') setDepth(depth + 1);
        else if (a === 'down') setDepth(depth - 1);
        else if (a === 'cancel') close(false);
        else if (a === 'once' || a === 'always') {
          const sel = input.value.trim();
          if (count(sel) <= 0) return;
          hideNow(sel);
          if (a === 'always') postSecure('PICK_FILTER:' + safeJson({ selector: sel }));
          close(a === 'always');
        }
      });
      function close(sent) {
        if (open !== api) return;
        open = null;
        host.removeEventListener('mousemove', onMove);
        window.removeEventListener('keydown', onKey, true);
        window.removeEventListener('scroll', onScroll, true);
        host.remove();
        if (!sent) postSecure('PICK_DONE');
      }
      const api = { close: close };
      open = api;
      document.documentElement.appendChild(host);
      if (fromMenu && ctxTarget && ctxTarget.isConnected) choose(ctxTarget);
      else refresh();
    }
    fixedFn('__shunnoPicker', function (fromMenu) { start(!!fromMenu); });
  })();
})();
