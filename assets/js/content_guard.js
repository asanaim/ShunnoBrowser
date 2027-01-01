(function() {
  'use strict'; // also keeps a page from reading the arguments of a function of ours that is running
  const IPC_TOKEN = "__SHUNNO_IPC_TOKEN__";
  const IS_TOP = window.top === window;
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
    return Array.isArray(own) && own.length === 4 ? own : __SHUNNO_POLICY_DEFAULT__;
  })();
  const ADBLOCK_ON = SITE_FLAGS[0] === true;
  const REJECT_COOKIES_ON = SITE_FLAGS[1] === true;
  const IMAGES_DISABLED = SITE_FLAGS[2] === true;
  // On YouTube nothing here changes what the page sees, as in Brave: the ads are left to the filter
  // lists alone. YouTube compares its own functions and values, and a difference is how it decides
  // that an ad blocker is running.
  const IS_YOUTUBE = /(^|\.)(youtube\.com|youtube-nocookie\.com|youtu\.be)$/i.test(location.hostname);
  const BG_MEDIA_ON = __SHUNNO_BG_MEDIA__ && !IS_YOUTUBE; // YouTube plays on in the background by itself
  const FP_ON = SITE_FLAGS[3] === true && !IS_YOUTUBE;
  const FP_SESSION = "__SHUNNO_FP_SESSION__";
  let peekOn = __SHUNNO_PEEK__;
  // Global Privacy Control, as sites read it in the page (the request header is set by the browser).
  if (__SHUNNO_GPC__) {
    try { Object.defineProperty(Navigator.prototype, "globalPrivacyControl", { get() { return true; }, configurable: true, enumerable: true }); } catch (e) {}
  }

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
  // The browser's own functions as they are before any page script runs, called as f(object, ...).
  // Everything the password menu does goes through these: a page may replace the public ones, and
  // one that is handed our click handler could call it without a click.
  const own = (proto, name) => Function.prototype.call.bind(proto[name]);
  const setter = (proto, name) => Function.prototype.call.bind(Object.getOwnPropertyDescriptor(proto, name).set);
  const getter = (proto, name) => Function.prototype.call.bind(Object.getOwnPropertyDescriptor(proto, name).get);
  const N = (function () { try { return {
    create: own(Document.prototype, 'createElement'),
    shadow: own(Element.prototype, 'attachShadow'),
    append: own(Node.prototype, 'appendChild'),
    remove: own(Element.prototype, 'remove'),
    listen: own(EventTarget.prototype, 'addEventListener'),
    prevent: own(Event.prototype, 'preventDefault'),
    attr: own(Element.prototype, 'setAttribute'),
    text: setter(Node.prototype, 'textContent'),
    value: setter(HTMLInputElement.prototype, 'value'),
    Sheet: CSSStyleSheet,
    css: own(CSSStyleSheet.prototype, 'replaceSync'),
    adopt: setter(ShadowRoot.prototype, 'adoptedStyleSheets'),
    Sight: IntersectionObserver,
    watch: own(IntersectionObserver.prototype, 'observe'),
    unwatch: own(IntersectionObserver.prototype, 'disconnect'),
    seen: getter(IntersectionObserverEntry.prototype, 'isVisible'),
    ratio: getter(IntersectionObserverEntry.prototype, 'intersectionRatio'),
    now: performance.now.bind(performance),
  }; } catch (e) { return null; } })();

  // What the browser calls in the page (find, element picker, saved passwords, ...). One property
  // holds all of it. Its name is the same everywhere, so it cannot tell one user or visit from
  // another; the word that opens it is made anew at every start, so a page cannot call any of this. Fixed, so it cannot be replaced either.
  // No rest parameters: spreading them would run the page's own Array iterator over the values.
  const ENTRIES = Object.create(null);
  const entry = (name, fn) => { ENTRIES[name] = fn; };
  // The word is looked up, not written into the function: its text can be read by the page.
  const OPENS = Object.freeze({ word: "__SHUNNO_PAGE_WORD__" });
  try {
    Object.defineProperty(window, "__SHUNNO_PAGE_KEY__", {
      // Named one by one: spreading them would hand them to an array iterator the page can replace.
      value: function (word, name, a, b, c) { return word === OPENS.word && ENTRIES[name] ? ENTRIES[name](a, b, c) : undefined; },
      writable: false, configurable: false, enumerable: false,
    });
  } catch (e) {}

  // "Save page": the token never appears in script the browser evaluates in the page.
  entry('SaveOffline', function () {
    const root = document.documentElement;
    postSecure('OFFLINE_HTML:' + safeJson({ title: String(document.title || ''), html: '<!DOCTYPE html>' + (root ? root.outerHTML : '') }));
  });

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

  // 5. Cookie banners, in frames too (many are one).
  if (REJECT_COOKIES_ON) {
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

    // The check reads every button on the page: at most every 600 ms, and only for the first 20 s,
    // when banners appear.
    const consentUntil = performance.now() + 20000;
    let consentTimer = null;
    const observer = new MutationObserver(() => {
      if (consentTimer) return;
      if (performance.now() < consentUntil) consentTimer = setTimeout(() => { consentTimer = null; rejectCookieBanners(); }, 600);
      else observer.disconnect();
    });
    const startConsent = () => {
      if (!document.body) return;
      observer.observe(document.body, { childList: true, subtree: true });
      rejectCookieBanners();
      setTimeout(rejectCookieBanners, 3000);
    };
    if (document.body) startConsent();
    else window.addEventListener('DOMContentLoaded', startConsent, { once: true });
  }

  // Fields the user typed in, for tab_probe.js: a tab with text in one of them is not unloaded.
  const typedIn = new Set();
  document.addEventListener('input', (e) => {
    if (!e.isTrusted) return;
    if (typedIn.size > 40) typedIn.forEach(x => { if (!x.isConnected) typedIn.delete(x); });
    typedIn.add(e.composedPath()[0]);
  }, true);
  entry('Typed', () => [...typedIn]);

  // Everything below talks to the browser, and only the page itself has a channel to it: a frame
  // (most are ads) stops here.
  if (!IS_TOP) return;

  // An address that changes without a reload (single page sites), from the Navigation API: the
  // page's own history functions are not touched.
  function onAddressChange(fn) {
    try { window.navigation.addEventListener('currententrychange', fn); }
    catch (e) { window.addEventListener('popstate', fn); window.addEventListener('hashchange', fn); }
  }

  let readerOpen = false; // the download button stays away while the Reader covers the page
  let hidePill = null;

  // 6. Reader availability (the Reader button). The Reader itself (Mozilla Readability +
  //    UI) is injected by the browser only when opened, so normal pages do not carry it.
  //    isProbablyReaderable: Mozilla Readability 0.6.0, Apache-2.0 (Copyright (c) 2010 Arc90 Inc).
  (function readerAvailability() {
    var module;
    var REGEXPS={unlikelyCandidates:/-ad-|ai2html|banner|breadcrumbs|combx|comment|community|cover-wrap|disqus|extra|footer|gdpr|header|legends|menu|related|remark|replies|rss|shoutbox|sidebar|skyscraper|social|sponsor|supplemental|ad-break|agegate|pagination|pager|popup|yom-remote/i,okMaybeItsACandidate:/and|article|body|column|content|main|shadow/i};function isNodeVisible(e){return(!e.style||e.style.display!="none")&&!e.hasAttribute("hidden")&&(!e.hasAttribute("aria-hidden")||e.getAttribute("aria-hidden")!="true"||e.className&&e.className.includes&&e.className.includes("fallback-image"))}function isProbablyReaderable(e,t={}){typeof t=="function"&&(t={visibilityChecker:t});var u={minScore:20,minContentLength:140,visibilityChecker:isNodeVisible};t=Object.assign(u,t);var r=e.querySelectorAll("p, pre, article"),i=e.querySelectorAll("div > br");if(i.length){var n=new Set(r);[].forEach.call(i,function(a){n.add(a.parentNode)}),r=Array.from(n)}var l=0;return[].some.call(r,function(a){if(!t.visibilityChecker(a))return!1;var s=a.className+" "+a.id;if(REGEXPS.unlikelyCandidates.test(s)&&!REGEXPS.okMaybeItsACandidate.test(s)||a.matches("li p"))return!1;var c=a.textContent.trim().length;return c<t.minContentLength?!1:(l+=Math.sqrt(c-t.minContentLength),l>t.minScore)})}typeof module=="object"&&(module.exports=isProbablyReaderable);
    // A fresh document never starts in Reader.
    postSecure('NEW_PAGE');
    let last = null;
    const check = () => {
      if (!document.body) return;
      let ok = false;
      try { ok = isProbablyReaderable(document, { minContentLength: 140, minScore: 20 }); } catch (e) {}
      if (ok !== last) { last = ok; postSecure('READER_AVAILABLE:' + (ok ? 1 : 0)); }
    };
    const schedule = () => { setTimeout(check, 600); setTimeout(check, 2500); };
    if (document.readyState === 'complete') schedule(); else window.addEventListener('load', schedule, { once: true });
    // Single-page sites change articles without a reload.
    let again = 0;
    onAddressChange(() => { clearTimeout(again); again = setTimeout(check, 1200); });
    // The on-demand Reader (assets/js/reader.js): its controls, its state and its appearance.
    let reader = null;
    entry('Reader', (api) => { if (api) reader = api; return reader; });
    entry('ReaderNotify', function (kind, data) {
      if (kind === 'state') { readerOpen = !!data; if (readerOpen && hidePill) hidePill(); postSecure('READER_STATE:' + (data ? 1 : 0)); }
      else if (kind === 'prefs' && data && typeof data === 'object') {
        const p = {
          size: Math.max(14, Math.min(30, Number(data.size) || 19)),
          font: data.font === 'sans' ? 'sans' : 'serif',
          theme: ['auto', 'light', 'sepia', 'gray', 'dark'].includes(data.theme) ? data.theme : 'auto',
          width: ['narrow', 'normal', 'wide'].includes(data.width) ? data.width : 'normal',
        };
        postSecure('READER_PREFS:' + safeJson(p));
      }
    });
  })();

  // 7. Download button: on a video or a sound, on a link to a file, on selected links. The media a
  // page loads by itself is reported by the browser (WebResourceResponseReceived), not looked for here.
  const MEDIA_EXTS = ['.mp4', '.mkv', '.webm', '.mov', '.m3u8', '.mpd', '.flac', '.alac', '.m4a', '.wav', '.mp3', '.ogg', '.opus'];
  const FILE_EXTS = ['.zip', '.7z', '.rar', '.tar', '.gz', '.iso', '.exe', '.msi', '.pdf', '.dmg', '.deb'];
  const ALL_EXTS = MEDIA_EXTS.concat(FILE_EXTS);
  const probedSizes = new Map();
  const capturedStreams = [];
  let refreshFloatingPill = null; // set by the overlay once it exists

  // How large is the file under the pointer? The browser asks its server without cookies and
  // without naming this page.
  function requestSizeProbe(targetUrl) {
    if (!targetUrl || probedSizes.has(targetUrl) || targetUrl === location.href) return;
    probedSizes.set(targetUrl, 'Probing...');
    postSecure('PROBE_STREAM:' + safeJson({ url: targetUrl }));
  }

  entry('OnNativeStream', function (info) {
    if (!info || !info.url || !String(info.url).startsWith('http')) return;
    const urlStr = String(info.url);
    if (capturedStreams.some(s => s.url === urlStr)) return;
    const ext = String(info.ext || '.MP4').toUpperCase();
    const name = String(info.name || (document.title || 'Media Stream')).trim();
    if (info.size_label) probedSizes.set(urlStr, info.size_label);
    capturedStreams.unshift({ url: urlStr, ext: ext, name: name });
    if (capturedStreams.length > 24) capturedStreams.pop();
  });

  entry('OnStreamProbed', function (info) {
    if (!info || !info.url) return;
    probedSizes.set(info.url, info.size_label || '');
    const item = capturedStreams.find(s => s.url === info.url);
    if (item && info.resolved_name) item.name = info.resolved_name;
    if (refreshFloatingPill) refreshFloatingPill(info.url, info.size_label);
  });

  // Only the address and what was chosen: the browser itself knows the page and the cookies that
  // belong to the address.
  function triggerNativeDownload(targetUrl, via) {
    if (targetUrl) postSecure('FLOAT_DL:' + safeJson({ url: targetUrl, via: via || '' }));
  }

  async function togglePiP() {
    try {
      if (document.pictureInPictureElement) { await document.exitPictureInPicture(); return; }
      const v = Array.from(document.querySelectorAll('video')).find(v => v.readyState >= 1 && v.videoWidth > 0);
      if (v) await v.requestPictureInPicture();
    } catch (e) {}
  }
  entry('TogglePiP', togglePiP);

  // Built the first time there is something to show: until then the page holds nothing of ours.
  let overlay = null;
  function pill() {
    if (overlay || !N || !document.documentElement) return overlay;
    const host = N.create(document, 'div');
    host.style.cssText = 'position:fixed;top:0;left:0;width:0;height:0;z-index:2147483647;pointer-events:none;';
    // Closed: the page cannot reach (or script clicks on) the download controls.
    const shadow = N.shadow(host, { mode: 'closed' });

    const sheet = new N.Sheet();
    N.css(sheet, `
      @keyframes popIn {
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
        animation: popIn 0.2s cubic-bezier(0.22, 1, 0.36, 1);
      }
      .pill-main {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        cursor: pointer;
        padding: 2px 5px;
        border-radius: 6px;
      }
      .pill-main:hover { background: #0062eb; }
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
        background: #0062eb;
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
    `);
    N.adopt(shadow, [sheet]);

    const pillWrap = N.create(document, 'div');
    pillWrap.className = 'pill-wrap';
    pillWrap.style.display = 'none';

    const pillMain = N.create(document, 'div');
    pillMain.className = 'pill-main';

    const badge = N.create(document, 'span');
    badge.className = 'badge';
    badge.textContent = '0↓';

    const pillText = N.create(document, 'span');
    pillText.textContent = 'Download';

    const caret = N.create(document, 'span');
    caret.style.opacity = '0.75';
    caret.textContent = '▾';

    N.append(pillMain, badge);
    N.append(pillMain, pillText);
    N.append(pillMain, caret);

    const pipBtn = N.create(document, 'button');
    pipBtn.className = 'pip-btn';
    pipBtn.textContent = '📺 PiP';
    pipBtn.title = 'Picture-in-Picture';
    N.listen(pipBtn, 'click', (e) => {
      e.stopPropagation();
      if (e.isTrusted) togglePiP();
    });

    N.append(pillWrap, pillMain);
    N.append(pillWrap, pipBtn);

    const menu = N.create(document, 'div');
    menu.className = 'menu';
    menu.style.display = 'none';

    N.append(shadow, pillWrap);
    N.append(shadow, menu);
    N.append(document.documentElement, host);

    let activeItems = [];
    let activeBaseLabel = 'Download';
    let hideTimer = null;

    refreshFloatingPill = function(url, sizeLabel) {
      if (sizeLabel && activeItems.length === 1 && activeItems[0].url === url && pillWrap.style.display !== 'none') {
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

    N.listen(pillWrap, 'mouseenter', () => clearTimeout(hideTimer));
    N.listen(pillWrap, 'mouseleave', () => scheduleHide());
    N.listen(menu, 'mouseenter', () => clearTimeout(hideTimer));
    N.listen(menu, 'mouseleave', () => scheduleHide());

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

    N.listen(pillMain, 'click', (e) => {
      e.stopPropagation();
      if (!e.isTrusted) return;
      if (activeItems.length === 1) {
        triggerNativeDownload(activeItems[0].url, activeItems[0].via);
        pillWrap.style.display = 'none';
        return;
      }
      // A second click on the open button closes the list.
      if (menu.style.display === 'flex') { menu.style.display = 'none'; return; }
      while (menu.firstChild) menu.removeChild(menu.firstChild);

      const hdr = N.create(document, 'div');
      hdr.className = 'menu-hdr';
      const hdrTitle = N.create(document, 'span');
      hdrTitle.textContent = '⚡ Downloads (' + activeItems.length + ' items)';
      const closeBtn = N.create(document, 'span');
      closeBtn.style.cssText = 'cursor:pointer;color:#aaa;padding:0 4px;';
      closeBtn.textContent = '✕';
      N.listen(closeBtn, 'click', () => { menu.style.display = 'none'; });
      N.append(hdr, hdrTitle);
      N.append(hdr, closeBtn);
      N.append(menu, hdr);

      activeItems.forEach((it) => {
        const row = N.create(document, 'div');
        row.className = 'row';
        const b = N.create(document, 'span');
        b.className = 'badge';
        const sz = probedSizes.get(it.url);
        b.textContent = it.ext.replace('.', '') + (sz ? (' • ' + sz) : '');
        const nm = N.create(document, 'span');
        nm.className = 'name';
        nm.title = it.url;
        nm.textContent = it.name;
        const go = N.create(document, 'button');
        go.className = 'go';
        go.textContent = it.via ? 'Get' : '16T';
        N.listen(go, 'click', (ev) => {
          if (!ev.isTrusted) return;
          triggerNativeDownload(it.url, it.via);
          menu.style.display = 'none';
          pillWrap.style.display = 'none';
        });
        N.append(row, b);
        N.append(row, nm);
        N.append(row, go);
        N.append(menu, row);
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

    hidePill = () => { pillWrap.style.display = 'none'; menu.style.display = 'none'; };
    overlay = { showPillAt, scheduleHide };
    return overlay;
  }

  // Items offered for one media element. Streaming players (blob:, HLS, DASH) have no address of a
  // file, so the page's own address goes to yt-dlp, as in IDM's "Download this video". YouTube only
  // offers those: the addresses its player uses answer nobody else.
  function buildMediaItems(m) {
    const isAud = m.tagName === 'AUDIO';
    const items = [];
    const add = (it) => { if (!items.some(x => x.url === it.url && !x.via)) items.push(it); };
    const directSrc = m.currentSrc || m.src || '';
    const hasDirectFile = /^https?:/i.test(directSrc);
    const title = (document.title || (isAud ? 'Audio' : 'Video')).replace(' - YouTube', '').trim();
    if (!hasDirectFile || IS_YOUTUBE) {
      if (!isAud) items.push({ url: location.href, ext: '.VIDEO', name: (IS_YOUTUBE ? 'Best quality: ' : 'This video: ') + title, via: 'page' });
      // Audio only, resolved by yt-dlp from the page. Original keeps the source codec (no re-encode);
      // FLAC is a lossless copy of that decoded audio, larger but not higher quality.
      items.push({ url: location.href, ext: '.AUDIO', name: 'Audio, original quality: ' + title, via: 'page-audio' });
      items.push({ url: location.href, ext: '.FLAC', name: 'Audio as FLAC: ' + title, via: 'page-flac' });
      if (IS_YOUTUBE) return items;
    }
    if (hasDirectFile) add({ url: directSrc, ext: isAud ? '.M4A' : '.MP4', name: title });
    m.querySelectorAll('source').forEach(el => {
      if (!el.src || !/^https?:/i.test(el.src)) return;
      const path = el.src.split('?')[0];
      let name = title;
      try { name = decodeURIComponent(path.split('/').pop()) || title; } catch (e) {}
      add({ url: el.src, ext: (ALL_EXTS.find(x => path.toLowerCase().endsWith(x)) || (isAud ? '.m4a' : '.mp4')).toUpperCase(), name: name });
    });
    capturedStreams.forEach(add);
    return items;
  }

  function mediaIsShowable(m, r) {
    if (m.tagName === 'AUDIO') return r.width >= 140 && r.height >= 20;
    return r.width >= 160 && r.height >= 90 && r.bottom > 0 && r.top < window.innerHeight;
  }

  function showForMedia(m, holdMs) {
    const rect = m.getBoundingClientRect();
    const items = buildMediaItems(m);
    const o = items.length && pill();
    if (!o) return false;
    const isAud = m.tagName === 'AUDIO';
    // Single item: one click downloads. Several: click opens the quality / stream list.
    const label = items.length === 1 ? (isAud ? 'Download audio' : 'Download this video') : (isAud ? 'Download audio' : 'Download video');
    o.showPillAt(rect.right - 265, Math.max(8, rect.top + 10), label, items, !isAud);
    if (holdMs) o.scheduleHide(holdMs);
    return true;
  }

  // IDM behaviour: the bar also appears by itself when a video starts playing (once per element).
  const autoShown = new WeakSet();
  document.addEventListener('play', (e) => {
    const m = e.target;
    if (readerOpen || !m || m.tagName !== 'VIDEO' || autoShown.has(m) || !mediaIsShowable(m, m.getBoundingClientRect())) return;
    autoShown.add(m);
    showForMedia(m, 4500);
  }, true);

  // By coordinates, so transparent layers on top of a <video> do not hide it. Live lists: reading
  // them on every move costs nothing on a page without media.
  const mediaLists = [document.getElementsByTagName('video'), document.getElementsByTagName('audio')];
  function checkPointForMediaOrLink(x, y, eventTarget) {
    for (const list of mediaLists) for (let i = 0; i < list.length; i++) {
      const r = list[i].getBoundingClientRect();
      if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom && mediaIsShowable(list[i], r) && showForMedia(list[i])) return;
    }
    const at = document.elementFromPoint(x, y) || eventTarget;
    const link = at && at.closest ? at.closest('a[href]') : null;
    if (link && String(link.href).startsWith('http')) {
      const path = link.href.split('?')[0];
      const ext = ALL_EXTS.find(e => path.toLowerCase().endsWith(e));
      const o = ext && pill();
      if (o) {
        const rect = link.getBoundingClientRect();
        let fname = 'File ' + ext;
        try { fname = decodeURIComponent(path.split('/').pop() || fname); } catch (e) {}
        o.showPillAt(rect.left, Math.max(8, rect.top - 36), 'Download ' + ext.toUpperCase(), [{ url: link.href, ext: ext.toUpperCase(), name: fname }], false);
        return;
      }
    }
    if (overlay) overlay.scheduleHide();
  }

  document.addEventListener('mouseup', (e) => {
    setTimeout(() => {
      const sel = window.getSelection();
      if (readerOpen || !sel || sel.isCollapsed) return;
      const foundUrls = new Set((String(sel).match(/https?:\/\/[^\s"'<>]+/g) || []));
      if (sel.rangeCount > 0) {
        sel.getRangeAt(0).cloneContents().querySelectorAll('a[href]').forEach(a => {
          if (a.href && a.href.startsWith('http')) foundUrls.add(a.href);
        });
      }
      if (!foundUrls.size) return;
      const items = Array.from(foundUrls).slice(0, 25).map(u => {
        const clean = u.split('?')[0];
        let seg = clean.split('/').pop() || 'link';
        try { seg = decodeURIComponent(seg); } catch (err) {}
        const ext = ALL_EXTS.find(ex => clean.toLowerCase().endsWith(ex)) || '.LINK';
        return { url: u, ext: ext.toUpperCase(), name: seg };
      });
      const o = pill();
      if (o) o.showPillAt(e.clientX + 10, e.clientY + 12, 'Download Selected', items, false);
    }, 30);
  }, true);

  let lastMoveCheck = 0;
  document.addEventListener('mousemove', (e) => {
    const now = Date.now();
    if (readerOpen || now - lastMoveCheck < 140) return;
    lastMoveCheck = now;
    checkPointForMediaOrLink(e.clientX, e.clientY, e.target);
  }, { passive: true, capture: true });

  // 8. Element hiding (cosmetic filtering) from the native adblock engine.
  // Constructable stylesheets are not blocked by page CSP; each rule is inserted separately so an
  // invalid selector from a filter list cannot disable the others.
  if (ADBLOCK_ON) {
    let cosmeticSheet = null;
    let genericOff = false;
    let cosmeticTimer = null;
    const cosmeticObserver = new MutationObserver(() => {
      if (cosmeticTimer) return;
      cosmeticTimer = setTimeout(() => { cosmeticTimer = null; collectAndSend(document); }, 800);
    });
    // `generic` false: the lists switch generic hiding off here (YouTube), so the page's classes are
    // not collected any more; on YouTube that scan ran all through the start of a video.
    entry('ApplyCosmetic', function (css, generic, actions) {
      if (generic === false && !genericOff) { genericOff = true; cosmeticObserver.disconnect(); }
      if (actions && actions.length) startActions(actions);
      if (typeof css !== 'string' || !css) return;
      cosmeticRules(css.split('\n').filter(Boolean));
    });
    function cosmeticRules(rules) {
      try {
        if (!cosmeticSheet) {
          cosmeticSheet = new CSSStyleSheet();
          document.adoptedStyleSheets = [...document.adoptedStyleSheets, cosmeticSheet];
        }
        rules.forEach(rule => { try { cosmeticSheet.insertRule(rule, cosmeticSheet.cssRules.length); } catch (e) {} });
      } catch (e) {
        const st = document.createElement('style');
        st.textContent = rules.join('\n');
        appendWhenReady(st);
      }
    }

    // Rules no style sheet can express: by text, by ancestor, or with something to remove (uBlock
    // Origin's procedural and action operators). Few sites have any; the others never get here.
    function textTest(t) { // "/regex/flags", or text to be found
      const m = /^\/(.+)\/([a-z]*)$/s.exec(t);
      if (!m) return x => x.includes(t);
      const re = new RegExp(m[1], m[2].replace(/[gy]/g, ''));
      return x => re.test(x);
    }
    const whole = t => { // the same, but plain text has to be all of it; quotes around it are dropped
      t = t.trim().replace(/^"([\s\S]*)"$/, '$1');
      return /^\/.+\/[a-z]*$/s.test(t) ? textTest(t) : x => x === t;
    };
    const styleTest = pseudo => arg => {
      const at = arg.indexOf(':'), test = whole(arg.slice(at + 1)), name = arg.slice(0, at).trim();
      return e => test(getComputedStyle(e, pseudo).getPropertyValue(name)) ? [e] : [];
    };
    // Each operator: its argument -> a function from one element to the elements it leads to.
    const OPERATORS = {
      'css-selector': sel => {
        const m = /^\s*([+~>])?/.exec(sel), rest = sel.slice(m[0].length);
        document.createDocumentFragment().querySelector(rest); // throws here if it is not a selector
        if (m[1] === '+') return e => e.nextElementSibling && e.nextElementSibling.matches(rest) ? [e.nextElementSibling] : [];
        if (m[1] === '~') return e => { const out = []; while ((e = e.nextElementSibling)) if (e.matches(rest)) out.push(e); return out; };
        if (m[0]) return e => e.querySelectorAll(':scope ' + (m[1] || '') + ' ' + rest);
        return e => e.matches(rest) ? [e] : [];
      },
      'has-text': arg => { const test = textTest(arg); return e => test(e.textContent) ? [e] : []; },
      'min-text-length': arg => e => e.textContent.length >= +arg ? [e] : [],
      'matches-path': arg => { const test = textTest(arg); return e => test(location.pathname + location.search) ? [e] : []; },
      'matches-attr': arg => { // name or "name"="value", each plain or a /regex/
        const m = /^("[^"]*"|\/.*?\/[a-z]*|[^="]+)(?:=([\s\S]*))?$/.exec(arg), name = whole(m[1]), value = m[2] === undefined ? () => true : whole(m[2]);
        return e => [...e.attributes].some(a => name(a.name) && value(a.value)) ? [e] : [];
      },
      'matches-css': styleTest(null),
      'matches-css-before': styleTest('::before'),
      'matches-css-after': styleTest('::after'),
      'upward': arg => /^\d+$/.test(arg)
        ? e => { for (let n = +arg; n > 0 && e; n--) e = e.parentElement; return e ? [e] : []; }
        : e => { const up = e.parentElement && e.parentElement.closest(arg); return up ? [up] : []; },
      'xpath': arg => e => {
        const found = document.evaluate(arg, e, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null), out = [];
        for (let i = 0; i < found.snapshotLength; i++) if (found.snapshotItem(i).nodeType === 1) out.push(found.snapshotItem(i));
        return out;
      },
    };
    const MARK = 'd' + Math.random().toString(36).slice(2, 9); // a random name: pages cannot look for it
    function startActions(list) {
      const rules = [];
      list.forEach((json, n) => {
        try {
          const { selector, action } = JSON.parse(json), { type, arg } = action || { type: 'style', arg: 'display:none !important' };
          const steps = selector.map(s => OPERATORS[s.type](s.arg));
          const first = selector[0].type === 'css-selector' ? selector[0].arg : null;
          const act = type === 'remove' ? e => e.remove()
            : type === 'remove-attr' ? (t => e => [...e.attributes].forEach(a => { if (t(a.name)) e.removeAttribute(a.name); }))(whole(arg))
            : type === 'remove-class' ? (t => e => [...e.classList].forEach(c => { if (t(c)) e.classList.remove(c); }))(whole(arg))
            : e => { if (!e.matches(`[${MARK}~="${n}"]`)) e.setAttribute(MARK, ((e.getAttribute(MARK) || '') + ' ' + n).trim()); };
          if (type === 'style') cosmeticRules([`[${MARK}~="${n}"]{${arg}}`]);
          rules.push(() => {
            // A rule that begins with the address or an XPath starts from the page itself.
            let found = first !== null ? [...document.querySelectorAll(first)] : /^(xpath|matches-path)$/.test(selector[0].type) ? [document.documentElement] : [...document.querySelectorAll('*')];
            for (const step of first !== null ? steps.slice(1) : steps) found = [...new Set(found.flatMap(e => [...step(e)]))];
            found.forEach(act);
          });
        } catch (e) {}
      });
      let timer = null, pause = 250;
      const run = () => {
        const t0 = performance.now();
        rules.forEach(r => { try { r(); } catch (e) {} });
        pause = Math.min(5000, Math.max(250, (performance.now() - t0) * 20)); // at most a twentieth of the time
      };
      run();
      new MutationObserver(() => { if (!timer) timer = setTimeout(() => { timer = null; run(); }, pause); }).observe(document, { childList: true, subtree: true });
    }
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

  // 9. "Grab": the files and media on the page.
  entry('GrabAllPageLinks', function () {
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
  let findMatches = [], findIdx = -1, findQuery = '';

  // query null: the last one again (Next, Previous).
  entry('FindOnPage', function (query, direction) {
    const q = query === null ? findQuery : String(query || '').trim();
    if (!q) {
      findMatches = [];
      findIdx = -1;
      findQuery = '';
      if (window.getSelection) window.getSelection().removeAllRanges();
      postSecure('FIND_COUNT:0|0');
      return;
    }

    if (q !== findQuery || findMatches.length === 0) {
      findQuery = q;
      findMatches = [];
      findIdx = -1;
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
          findMatches.push(range);
          pos += q.length;
          if (findMatches.length >= 500) break;
        }
        if (findMatches.length >= 500) break;
      }
    }

    const total = findMatches.length;
    if (total === 0) {
      postSecure('FIND_COUNT:0|0');
      return;
    }

    if (direction === 'prev') {
      findIdx = findIdx <= 0 ? total - 1 : findIdx - 1;
    } else {
      findIdx = (findIdx + 1) % total;
    }

    const activeRange = findMatches[findIdx];
    try {
      const sel = window.getSelection();
      sel.removeAllRanges();
      sel.addRange(activeRange);
      const rect = activeRange.getBoundingClientRect();
      if (rect.top < 0 || rect.bottom > window.innerHeight) {
        activeRange.startContainer.parentElement.scrollIntoView({ behavior: 'smooth', block: 'center' });
      }
    } catch (e) {}

    postSecure('FIND_COUNT:' + (findIdx + 1) + '|' + total);
  });

  // 11. Clear Site Data: what the page itself can reach (cookies are cleared by the browser)
  entry('ClearSiteStorage', async function () {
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

  // 12. The tab's title, for the tab and History. The address in it only tells one page from the
  // next: the browser takes the address from WebView2, never from a page.
  let lastMeta = '';
  function sendPageMeta() {
    const m = safeJson({ title: document.title || location.hostname || location.href, url: location.href });
    if (m === lastMeta) return;
    lastMeta = m;
    postSecure('META:' + m);
  }
  window.addEventListener('DOMContentLoaded', () => {
    sendPageMeta();
    const titleEl = document.querySelector('title');
    if (titleEl) new MutationObserver(sendPageMeta).observe(titleEl, { childList: true, characterData: true, subtree: true });
  });
  window.addEventListener('load', sendPageMeta);
  onAddressChange(() => setTimeout(sendPageMeta, 30));

  // The browser keeps the theme's colour under a page until it draws (no white flash in dark mode).
  try {
    new PerformanceObserver((list, o) => { o.disconnect(); postSecure('PAINTED'); }).observe({ type: 'paint', buffered: true });
  } catch (e) {}

  // Zoom keys in the toolbar's own steps. The other shortcuts never reach a page: the browser takes
  // them first (AcceleratorKeyPressed).
  document.addEventListener('keydown', (e) => {
    if (!e.isTrusted || !e.ctrlKey || e.shiftKey || e.altKey) return;
    const to = e.code === 'Equal' || e.code === 'NumpadAdd' || e.key === '=' || e.key === '+' ? 'zoom_in'
      : e.code === 'Minus' || e.code === 'NumpadSubtract' || e.key === '-' ? 'zoom_out'
      : e.code === 'Digit0' || e.code === 'Numpad0' || e.key === '0' ? 'zoom_reset' : '';
    if (!to) return;
    e.preventDefault();
    e.stopPropagation();
    postSecure('KEY:' + to);
  }, true);

  entry('PeekOn', (on) => { peekOn = !!on; });
  // The button goes down a tenth of a second before a link opens: time to put the scriptlets of a
  // site that is new to this tab in place, before its page comes.
  document.addEventListener('pointerdown', (e) => {
    const a = e.isTrusted && e.composedPath().find(n => n.localName === 'a' && n.href);
    if (a && /^https?:$/.test(a.protocol) && a.host !== location.host) postSecure('PREPARE:' + a.protocol + '//' + a.host + '/');
  }, true);
  // A link opened with the middle button or Ctrl opens behind this page.
  const behind = (e) => {
    if (e.isTrusted && !e.shiftKey && (e.button === 1 || (e.button === 0 && e.ctrlKey)) && e.composedPath().some(n => n.localName === 'a' && n.href)) postSecure('BEHIND');
  };
  document.addEventListener('click', behind, true);
  document.addEventListener('auxclick', behind, true);
  // Peek (Arc): Shift+click a link previews it in a floating panel instead of a new window.
  document.addEventListener('click', (e) => {
    if (!e.isTrusted || !peekOn || !e.shiftKey || e.ctrlKey || e.metaKey || e.altKey || e.button !== 0) return;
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
    // Top-level page only (frames stopped above): the browser files a login under the tab's address,
    // so a login typed into an embedded frame of another site must never be offered or filled here.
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
    // Whatever runs on this page may try to have a saved password filled in without the user, so:
    // - it is built with the functions captured at the start (N); no page code is ever handed a part
    //   of it or a handler, and it cannot read the names shown in it;
    // - `:host` rules marked important beat every style the page puts on it;
    // - a click counts only when the menu has been in full view, uncovered, for half a second
    //   (IntersectionObserver's visibility tracking, made against exactly this kind of trick).
    let field = null, menu = null, hideTimer = 0, seenSince = 0;
    const SEEN_MS = 500;
    const menuCss = (x, y) => `
      :host{all:initial!important;position:fixed!important;left:${x}px!important;top:${y}px!important;z-index:2147483647!important;display:block!important;width:0!important;height:0!important;user-select:none!important}
      .m{all:initial;display:block;box-sizing:border-box;width:280px;height:132px;overflow-y:auto;background:#fff;color:#1c2024;border-radius:10px;padding:4px;
         box-shadow:0 10px 30px rgba(0,0,0,.18),0 0 0 .5px rgba(0,0,0,.12);font:13px "Segoe UI",sans-serif}
      .h{font-size:11px;color:#60646c;padding:5px 9px 3px}
      .i{display:flex;gap:8px;align-items:center;padding:7px 9px;border-radius:7px;cursor:pointer}
      .i:hover{background:#0062eb;color:#fff}
      .k{width:20px;height:20px;border-radius:5px;background:#0062eb1f;display:flex;align-items:center;justify-content:center;font-size:11px}
      .u{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
      @media (prefers-color-scheme: dark){.m{background:#212225;color:#edeef0}}`;
    function closeMenu() {
      if (!menu) return;
      N.unwatch(menu.sight);
      N.remove(menu.host);
      menu = null;
      seenSince = 0;
    }
    function place() {
      if (!field || !menu) return;
      const r = field.getBoundingClientRect();
      N.css(menu.sheet, menuCss(Math.max(4, Math.round(r.left)), Math.round(r.bottom + 4)));
    }
    const div = (cls, text) => { const d = N.create(document, 'div'); N.attr(d, 'class', cls); if (text) N.text(d, text); return d; };
    function openMenu(list) {
      closeMenu();
      if (!N || !field || !NATIVE_ISARRAY(list) || !list.length || !field.isConnected) return;
      const host = N.create(document, 'div');
      const root = N.shadow(host, { mode: 'closed' });
      const sheet = new N.Sheet();
      N.adopt(root, [sheet]);
      const box = div('m');
      N.append(box, div('h', 'Shunno Passwords'));
      for (let n = 0; n < list.length; n++) {
        const id = NATIVE_STRING(list[n].id);
        const row = div('i');
        N.append(row, div('k', '\u{1F511}'));
        N.append(row, div('u', NATIVE_STRING(list[n].u || '(no username)')));
        N.listen(row, 'mousedown', (ev) => {
          N.prevent(ev);
          if (!ev.isTrusted || !seenSince || N.now() - seenSince < SEEN_MS) return;
          postSecure('PW_FILL:' + id);
          closeMenu();
        });
        N.append(box, row);
      }
      N.append(root, box);
      const sight = new N.Sight((list) => {
        const e = list[list.length - 1];
        seenSince = N.seen(e) && N.ratio(e) > 0.99 ? (seenSince || N.now()) : 0;
      }, { threshold: [0, 0.5, 0.995, 1], trackVisibility: true, delay: 100 });
      menu = { host, sheet, sight };
      place();
      // A sign in form in a modal dialog: what is outside the dialog cannot be clicked.
      N.append(field.closest('dialog[open]') || document.body || document.documentElement, host);
      N.watch(sight, box);
    }
    window.addEventListener('scroll', place, true);
    window.addEventListener('resize', place);
    // Asked only when the user goes to the field, by pointer or Tab: a page's own focus() must not
    // tell it whether anything is saved for it.
    let wanted = -1e9;
    const meant = () => { wanted = N.now(); };
    function ask(e) {
      const t = e.target;
      if (!e.isTrusted || !(t instanceof HTMLInputElement)) return;
      const isPw = t.type === 'password';
      const hasPwNear = (t.form ? t.form.querySelector('input[type=password]') : document.querySelector('input[type=password]'));
      if (!isPw && !(isTextLike(t) && hasPwNear)) return;
      field = t;
      postSecure('PW_QUERY');
    }
    document.addEventListener('focusin', (e) => { if (N && N.now() - wanted < 1000) ask(e); }, true);
    document.addEventListener('pointerdown', (e) => {
      if (!e.isTrusted) return;
      meant();
      // A field that already has the focus gets no second focusin.
      if (e.target === document.activeElement && !menu) ask(e);
    }, true);
    document.addEventListener('keydown', (e) => { if (e.isTrusted && e.key === 'Tab') meant(); }, true);
    document.addEventListener('focusout', () => { clearTimeout(hideTimer); hideTimer = setTimeout(closeMenu, 180); }, true);
    document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeMenu(); }, true);

    function setValue(el, v) {
      N.value(el, v);
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
    }
    entry('PwAccounts', openMenu);
    entry('PwFill', function (u, p) {
      const pw = (field && field.type === 'password' && field) || (field && field.form && field.form.querySelector('input[type=password]')) || pwFieldsIn(null)[0];
      if (!pw) return;
      const uf = (field && field.type !== 'password' && field) || userFieldFor(pw);
      if (uf && u) setValue(uf, u);
      setValue(pw, p);
    });
  })();

  // 13. Element picker (uBlock style): hover to highlight, click to choose, Broader / Narrower to
  // pick a container, then hide it once or always. "Always" sends the selector to the browser,
  // which saves host##selector in My Filters. Only trusted (real user) input drives it.
  (function () {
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
      const host = document.createElement('div');
      host.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483647;cursor:crosshair;display:block;';
      const root = host.attachShadow({ mode: 'closed' });
      // Constructable stylesheet: not blocked by a page's style-src CSP, unlike a <style> element.
      const PICKER_CSS = `
        .box{position:fixed;pointer-events:none;border:2px solid #0062eb;background:rgba(0,98,235,.16);border-radius:3px;transition:all .08s ease-out;display:none}
        .panel{position:fixed;right:16px;bottom:16px;width:340px;box-sizing:border-box;padding:12px;border-radius:16px;cursor:default;
          font:12.5px/1.4 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;color:#1c2024;background:rgba(250,250,252,.92);
          backdrop-filter:blur(24px) saturate(180%);box-shadow:0 0 0 1px #d9d9e0}
        @media (prefers-color-scheme: dark){.panel{color:#edeef0;background:rgba(40,40,44,.9);box-shadow:0 0 0 1px #363a3f}
          input{background:rgba(255,255,255,.08)!important;color:#f0f0f3!important} .sec{background:rgba(255,255,255,.12)!important;color:#f0f0f3!important}}
        .t{font-weight:600;font-size:13px;margin-bottom:6px}
        .hint{opacity:.7;margin-bottom:8px}
        input{width:100%;box-sizing:border-box;border:none;border-radius:8px;padding:6px 8px;font:12px ui-monospace,Consolas,monospace;background:rgba(118,118,128,.12);color:#1c2024;outline:none}
        .row{display:flex;gap:6px;align-items:center;margin-top:8px}
        .n{flex:1;opacity:.7}
        button{border:none;border-radius:8px;padding:5px 10px;font-weight:600;font-size:12px;font-family:inherit;cursor:pointer}
        .pri{background:#0062eb;color:#fff} .sec{background:rgba(118,118,128,.16);color:#1c2024}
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
    entry('Picker', function (fromMenu) { start(!!fromMenu); });
  })();
})();
