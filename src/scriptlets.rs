//! Scriptlets for filter rules of the form `example.com##+js(name, arg1, arg2)`.
//!
//! uBlock Origin's filter lists ("uBlock filters", "Privacy", "Badware risks", "Unbreak") fix many
//! sites with these rules. adblock-rust parses them but needs the script bodies ("resources") to
//! produce code; without resources it returns nothing and every such rule is ignored. Shunno's own
//! implementations below follow the documented behaviour of the most used scriptlets (names and
//! aliases as in uBlock Origin's documentation); none is copied from uBlock Origin.
//!
//! Not supported: "trusted-*" scriptlets (adblock-rust rejects them for lists without trust, which
//! all of Shunno's lists are), XHR response editing, cookie and storage writers. Rules naming them
//! are ignored, as before.

use adblock::resources::{MimeType, PermissionMask, Resource, ResourceType};

/// Shared helpers: emitted once per page in front of the scriptlets that list them.
const HELPERS_NAME: &str = "shunno-helpers.fn";
const HELPERS: &str = r#"function shunnoPat(s) {
  s = s === undefined || s === null ? '' : String(s);
  let not = false;
  if (s.charAt(0) === '!') { not = true; s = s.slice(1); }
  if (s === '' || s === '*') return { any: !not, test: () => !not };
  let re = null;
  const m = /^\/(.+)\/([imsu]*)$/.exec(s);
  if (m) { try { re = new RegExp(m[1], m[2]); } catch (e) { re = /(?!)/; } }
  const hit = re ? (x) => re.test(String(x)) : (x) => String(x).indexOf(s) !== -1;
  return { any: false, test: (x) => hit(x) !== not };
}
var shunnoAbortMagic = '';
function shunnoAbortError() {
  // One random marker per page (a fixed text would identify Shunno to the page), kept in this
  // script's own scope, not on window. Errors carrying it are kept out of the page's error
  // handlers and the console, as an aborted script should be.
  if (!shunnoAbortMagic) {
    shunnoAbortMagic = 'ReferenceError ' + Math.random().toString(36).slice(2, 10);
    const m = shunnoAbortMagic;
    try {
      window.addEventListener('error', (ev) => {
        if (String(ev && ev.message).indexOf(m) !== -1) { ev.preventDefault(); ev.stopImmediatePropagation(); }
      }, true);
    } catch (e) {}
  }
  return new ReferenceError(shunnoAbortMagic);
}
function shunnoWrap(owner, prop, apply) {
  try {
    const orig = owner[prop];
    if (typeof orig !== 'function') return;
    owner[prop] = new Proxy(orig, { apply: (t, self, args) => apply(t, self, args) });
  } catch (e) {}
}
function shunnoChain(owner, chain, leaf) {
  const isObj = (v) => v !== null && (typeof v === 'object' || typeof v === 'function');
  const dot = chain.indexOf('.');
  const prop = dot === -1 ? chain : chain.slice(0, dot);
  const rest = dot === -1 ? '' : chain.slice(dot + 1);
  if (prop === '') return;
  if (rest === '') {
    try { Object.defineProperty(owner, prop, Object.assign({ configurable: true }, leaf(owner, prop))); } catch (e) {}
    return;
  }
  let cur;
  try { cur = owner[prop]; } catch (e) { return; }
  if (isObj(cur)) { shunnoChain(cur, rest, leaf); return; }
  try {
    Object.defineProperty(owner, prop, {
      configurable: true,
      get() { return cur; },
      set(v) { cur = v; if (isObj(v)) shunnoChain(v, rest, leaf); },
    });
  } catch (e) {}
}
function shunnoDelay(spec) {
  spec = spec === undefined ? '' : String(spec);
  if (spec === '' || spec === '*') return () => true;
  let not = false;
  if (spec.charAt(0) === '!') { not = true; spec = spec.slice(1); }
  const n = parseInt(spec, 10);
  if (isNaN(n)) return () => true;
  return (d) => ((Number(d) || 0) === n) !== not;
}
function shunnoJsonPath(o, keys, i, del) {
  if (o === null || typeof o !== 'object' || i >= keys.length) return false;
  const k = keys[i];
  const last = i === keys.length - 1;
  if (k === '[]' || k === '*' || k === '[-]') {
    const ids = Array.isArray(o) ? o.map((_, j) => j) : Object.keys(o);
    const drop = [];
    let found = false;
    for (const j of ids) {
      if (last) { found = true; if (del) drop.push(j); continue; }
      if (k === '[-]') {
        if (shunnoJsonPath(o[j], keys, i + 1, false)) { found = true; if (del) drop.push(j); }
      } else if (shunnoJsonPath(o[j], keys, i + 1, del)) { found = true; }
    }
    if (Array.isArray(o)) { for (let x = drop.length - 1; x >= 0; x--) o.splice(drop[x], 1); }
    else { for (const j of drop) delete o[j]; }
    return found;
  }
  if (!Object.prototype.hasOwnProperty.call(o, k)) return false;
  if (last) { if (del) delete o[k]; return true; }
  return shunnoJsonPath(o[k], keys, i + 1, del);
}
function shunnoPrune(obj, prune, needles) {
  const paths = String(prune || '').split(/ +/).filter(Boolean);
  const need = String(needles || '').split(/ +/).filter(Boolean);
  if (paths.length === 0 || obj === null || typeof obj !== 'object') return obj;
  for (const n of need) { if (!shunnoJsonPath(obj, n.split('.'), 0, false)) return obj; }
  for (const p of paths) shunnoJsonPath(obj, p.split('.'), 0, true);
  return obj;
}
function shunnoUrlMatch(props, url, method) {
  props = String(props || '');
  if (props === '' || props === '*') return true;
  for (const part of props.split(/\s+/).filter(Boolean)) {
    const m = /^(url|method):(.*)$/.exec(part);
    const subject = m && m[1] === 'method' ? String(method || 'GET') : String(url);
    if (!shunnoPat(m ? m[2] : part).test(subject)) return false;
  }
  return true;
}
function shunnoDomRemover(selector, behavior, act) {
  const run = () => { try { document.querySelectorAll(selector).forEach(act); } catch (e) {} };
  let queued = false;
  const later = () => { if (queued) return; queued = true; setTimeout(() => { queued = false; run(); }, 50); };
  const start = () => {
    run();
    if (!window.MutationObserver) return;
    const mo = new MutationObserver(later);
    mo.observe(document.documentElement, { childList: true, subtree: true, attributes: true });
    if (!/stay/.test(String(behavior || ''))) {
      const stop = () => setTimeout(() => mo.disconnect(), 3000);
      if (document.readyState === 'complete') stop(); else window.addEventListener('load', stop, { once: true });
    }
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
  else start();
}"#;

/// (canonical name, aliases, source). Each source starts with `function <name>(`: adblock-rust then
/// calls it with the rule's arguments as string literals.
const SCRIPTLETS: &[(&str, &[&str], &str)] = &[
    (
        "set-constant.js",
        &["set.js"],
        r#"function shunnoSetConstant(chain = '', raw = '') {
  if (chain === '') return;
  const named = { 'undefined': undefined, 'false': false, 'true': true, 'null': null, '': '', 'emptyStr': '',
    'noopFunc': function () {}, 'trueFunc': function () { return true; }, 'falseFunc': function () { return false; } };
  let value;
  if (Object.prototype.hasOwnProperty.call(named, raw)) value = named[raw];
  else if (raw === 'emptyObj') value = {};
  else if (raw === 'emptyArr') value = [];
  else if (/^-?\d+$/.test(raw)) { value = parseInt(raw, 10); if (Math.abs(value) > 0x7FFF) return; }
  else return;
  shunnoChain(window, chain, () => ({ get() { return value; }, set() {} }));
}"#,
    ),
    (
        "abort-on-property-read.js",
        &["aopr.js"],
        r#"function shunnoAbortOnRead(chain = '') {
  if (chain === '') return;
  shunnoChain(window, chain, () => ({ get() { throw shunnoAbortError(); }, set() {} }));
}"#,
    ),
    (
        "abort-on-property-write.js",
        &["aopw.js"],
        r#"function shunnoAbortOnWrite(prop = '') {
  if (prop === '') return;
  shunnoChain(window, prop, (owner, p) => {
    let v = owner[p];
    return { get() { return v; }, set() { throw shunnoAbortError(); } };
  });
}"#,
    ),
    (
        "abort-current-script.js",
        &["acs.js", "abort-current-inline-script.js", "acis.js"],
        r#"function shunnoAbortCurrentScript(chain = '', needle = '') {
  if (chain === '') return;
  const pat = shunnoPat(needle);
  const check = () => {
    const s = document.currentScript;
    if (!s || s.tagName !== 'SCRIPT') return;
    const text = s.src ? s.src : s.textContent;
    if (pat.test(text)) throw shunnoAbortError();
  };
  shunnoChain(window, chain, (owner, p) => {
    let v = owner[p];
    return { get() { check(); return v; }, set(x) { check(); v = x; } };
  });
}"#,
    ),
    (
        "json-prune.js",
        &[],
        r#"function shunnoJsonPrune(prune = '', needles = '') {
  if (prune === '') return;
  shunnoWrap(JSON, 'parse', (t, self, args) => shunnoPrune(Reflect.apply(t, self, args), prune, needles));
}"#,
    ),
    (
        "json-prune-fetch-response.js",
        &["jpfr.js"],
        r#"function shunnoJsonPruneFetch(prune = '', needles = '', ...pairs) {
  if (prune === '') return;
  let props = '';
  for (let i = 0; i + 1 < pairs.length; i += 2) if (pairs[i] === 'propsToMatch') props = pairs[i + 1];
  shunnoWrap(window, 'fetch', (t, self, args) => {
    const req = args[0];
    const url = req && typeof req === 'object' && 'url' in req ? req.url : String(req);
    const method = (args[1] && args[1].method) || (req && typeof req === 'object' && req.method) || 'GET';
    const p = Reflect.apply(t, self, args);
    if (!shunnoUrlMatch(props, url, method)) return p;
    return p.then((res) => {
      // Only JSON or text bodies are read: media and binary responses pass through untouched.
      const ct = String(res.headers.get('content-type') || '').toLowerCase();
      if (ct.indexOf('json') === -1 && ct.indexOf('text') === -1) return res;
      return res.clone().json().then((obj) => {
      const headers = new Headers(res.headers);
      headers.delete('content-length');
      headers.delete('content-encoding');
      const out = new Response(JSON.stringify(shunnoPrune(obj, prune, needles)), { status: res.status, statusText: res.statusText, headers: headers });
      try { Object.defineProperties(out, { url: { value: res.url }, type: { value: res.type }, redirected: { value: res.redirected } }); } catch (e) {}
      return out;
      }).catch(() => res);
    });
  });
}"#,
    ),
    (
        "no-setTimeout-if.js",
        &["nostif.js", "prevent-setTimeout.js", "setTimeout-defuser.js"],
        r#"function shunnoNoTimeout(needle = '', delay = '') {
  const pat = shunnoPat(needle);
  const okDelay = shunnoDelay(delay);
  shunnoWrap(window, 'setTimeout', (t, self, args) => {
    const fn = args[0];
    if (pat.test(typeof fn === 'function' ? Function.prototype.toString.call(fn) : String(fn)) && okDelay(args[1])) args[0] = function () {};
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "no-setInterval-if.js",
        &["nosiif.js", "prevent-setInterval.js", "setInterval-defuser.js"],
        r#"function shunnoNoInterval(needle = '', delay = '') {
  const pat = shunnoPat(needle);
  const okDelay = shunnoDelay(delay);
  shunnoWrap(window, 'setInterval', (t, self, args) => {
    const fn = args[0];
    if (pat.test(typeof fn === 'function' ? Function.prototype.toString.call(fn) : String(fn)) && okDelay(args[1])) args[0] = function () {};
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "adjust-setTimeout.js",
        &["nano-setTimeout-booster.js", "nano-stb.js"],
        r#"function shunnoAdjustTimeout(needle = '', delay = '1000', boost = '0.05') {
  const pat = shunnoPat(needle);
  const okDelay = delay === '*' ? () => true : shunnoDelay(delay);
  let b = parseFloat(boost);
  if (isNaN(b) || !isFinite(b)) b = 0.05;
  b = Math.min(50, Math.max(0.001, b));
  shunnoWrap(window, 'setTimeout', (t, self, args) => {
    const fn = args[0];
    if (okDelay(args[1]) && pat.test(typeof fn === 'function' ? Function.prototype.toString.call(fn) : String(fn))) args[1] = (Number(args[1]) || 0) * b;
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "adjust-setInterval.js",
        &["nano-setInterval-booster.js", "nano-sib.js"],
        r#"function shunnoAdjustInterval(needle = '', delay = '1000', boost = '0.05') {
  const pat = shunnoPat(needle);
  const okDelay = delay === '*' ? () => true : shunnoDelay(delay);
  let b = parseFloat(boost);
  if (isNaN(b) || !isFinite(b)) b = 0.05;
  b = Math.min(50, Math.max(0.001, b));
  shunnoWrap(window, 'setInterval', (t, self, args) => {
    const fn = args[0];
    if (okDelay(args[1]) && pat.test(typeof fn === 'function' ? Function.prototype.toString.call(fn) : String(fn))) args[1] = (Number(args[1]) || 0) * b;
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "no-fetch-if.js",
        &["prevent-fetch.js"],
        r#"function shunnoNoFetch(props = '') {
  if (props === '') return;
  shunnoWrap(window, 'fetch', (t, self, args) => {
    const req = args[0];
    const url = req && typeof req === 'object' && 'url' in req ? req.url : String(req);
    const method = (args[1] && args[1].method) || (req && typeof req === 'object' && req.method) || 'GET';
    if (shunnoUrlMatch(props, url, method)) return Promise.resolve(new Response('', { status: 200, statusText: 'OK' }));
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "addEventListener-defuser.js",
        &["aeld.js", "prevent-addEventListener.js"],
        r#"function shunnoDefuseListener(type = '', needle = '') {
  const tp = shunnoPat(type);
  const np = shunnoPat(needle);
  shunnoWrap(EventTarget.prototype, 'addEventListener', (t, self, args) => {
    const h = args[1];
    let text = '';
    try { text = typeof h === 'function' ? Function.prototype.toString.call(h) : String(h); } catch (e) {}
    if (tp.test(String(args[0])) && np.test(text)) return undefined;
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "no-window-open-if.js",
        &["nowoif.js", "prevent-window-open.js", "window.open-defuser.js"],
        r#"function shunnoNoWindowOpen(needle = '') {
  const pat = shunnoPat(needle);
  shunnoWrap(window, 'open', (t, self, args) => {
    if (pat.test(args[0] === undefined ? '' : String(args[0]))) return null;
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "noeval-if.js",
        &["prevent-eval-if.js"],
        r#"function shunnoNoEvalIf(needle = '') {
  const pat = shunnoPat(needle);
  shunnoWrap(window, 'eval', (t, self, args) => {
    if (pat.test(String(args[0]))) return undefined;
    return Reflect.apply(t, self, args);
  });
}"#,
    ),
    (
        "remove-attr.js",
        &["ra.js"],
        r#"function shunnoRemoveAttr(attrs = '', selector = '', behavior = '') {
  const names = String(attrs).split(/\s*\|\s*/).filter(Boolean);
  if (names.length === 0) return;
  const sel = selector || names.map((n) => '[' + CSS.escape(n) + ']').join(',');
  shunnoDomRemover(sel, behavior, (el) => { for (const n of names) el.removeAttribute(n); });
}"#,
    ),
    (
        "remove-class.js",
        &["rc.js"],
        r#"function shunnoRemoveClass(classes = '', selector = '', behavior = '') {
  const names = String(classes).split(/\s*\|\s*/).filter(Boolean);
  if (names.length === 0) return;
  const sel = selector || names.map((n) => '.' + CSS.escape(n)).join(',');
  shunnoDomRemover(sel, behavior, (el) => { for (const n of names) el.classList.remove(n); });
}"#,
    ),
    (
        "remove-node-text.js",
        &["rmnt.js"],
        r#"function shunnoRemoveNodeText(nodeName = '', needle = '') {
  if (nodeName === '' || needle === '') return;
  const want = String(nodeName).toUpperCase();
  const pat = shunnoPat(needle);
  const cleanOne = (node) => {
    if (node.nodeName !== want && !(want === '#TEXT' && node.nodeType === 3)) return;
    if (pat.test(node.textContent)) node.textContent = '';
  };
  const clean = (node) => {
    // Text added inside a matching element (the parser can fill a <script> after inserting it).
    if (node.nodeType === 3 && node.parentNode && node.parentNode.nodeName === want) { cleanOne(node.parentNode); return; }
    cleanOne(node);
    if (node.nodeType === 1 && want !== '#TEXT' && node.querySelectorAll) {
      try { node.querySelectorAll(want).forEach(cleanOne); } catch (e) {}
    }
  };
  const mo = new MutationObserver((list) => {
    for (const m of list) for (const n of m.addedNodes) clean(n);
  });
  mo.observe(document, { childList: true, subtree: true });
  const stop = () => mo.disconnect();
  if (document.readyState === 'complete') stop(); else window.addEventListener('load', stop, { once: true });
}"#,
    ),
];

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The resources to give an engine (`Engine::use_resources`) so `##+js(...)` rules produce scripts.
pub fn resources() -> Vec<Resource> {
    let mut out = vec![Resource {
        name: HELPERS_NAME.to_string(),
        aliases: vec![],
        kind: ResourceType::Mime(MimeType::FnJavascript),
        content: base64(HELPERS.as_bytes()),
        dependencies: vec![],
        permission: PermissionMask::default(),
    }];
    for (name, aliases, src) in SCRIPTLETS {
        out.push(Resource {
            name: name.to_string(),
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
            kind: ResourceType::Mime(MimeType::ApplicationJavascript),
            content: base64(src.as_bytes()),
            dependencies: vec![HELPERS_NAME.to_string()],
            permission: PermissionMask::default(),
        });
    }
    out
}

/// Names (canonical and aliases) Shunno implements; for tests and the documentation.
#[allow(dead_code)]
pub fn names() -> Vec<&'static str> {
    SCRIPTLETS.iter().flat_map(|(n, a, _)| std::iter::once(*n).chain(a.iter().copied())).collect()
}

/// All JavaScript in one string (helpers first), for the syntax test.
#[allow(dead_code)]
pub fn all_source() -> String {
    let mut s = HELPERS.to_string();
    for (_, _, src) in SCRIPTLETS {
        s.push('\n');
        s.push_str(src);
    }
    s
}

/// Wraps the engine's scriptlet code for one page: it runs only in the top frame of `host`, so a
/// script registered for one navigation never acts on another site (registration is asynchronous).
///
/// uBlock Origin's scriptlets read an object named `scriptletGlobals` that the browser must declare
/// (as Brave does). Without it every request-blocking scriptlet (prevent-xhr, prevent-fetch) and the
/// first scriptlet of each page stop with a ReferenceError that adblock-rust's try/catch hides.
pub const SCRIPTLET_GLOBALS: &str = r#"const scriptletGlobals = (() => {
const own = ["has", "get", "set"];
return new Proxy(new Map(), {
get(t, p) { return own.includes(p) ? Map.prototype[p].bind(t) : t.get(p); },
set(t, p, v) { if (!own.includes(p)) t.set(p, v); return true; }
});
})();
let deAmpEnabled = false;"#;

/// See assets/js/stream_replace.js.
const STREAM_REPLACE_JS: &str = include_str!("../assets/js/stream_replace.js");

/// The scriptlet code of `host` as one script for every document of a tab. It runs in the documents
/// of that site alone: the page, its frames (a video embedded in another site needs the video
/// site's rules) and the empty frames they make, which have the origin of the page that made them.
const PAGE_WRAP: &str = include_str!("../assets/js/scriptlet_page.js");

/// Tells whether two scripts of a page hold the same scriptlets, in whatever order: the engine keeps
/// them in a set and gives them in another order every time.
pub fn signature(code: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut lines: Vec<&str> = code.lines().collect();
    lines.sort_unstable();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    lines.hash(&mut h);
    h.finish()
}

/// The site a page of `host` will be on: short addresses of YouTube only lead there.
pub fn leads_to(host: &str) -> &str {
    match host {
        "youtu.be" | "youtube.com" => "www.youtube.com",
        h => h,
    }
}

/// A page or an embedded video of YouTube.
pub fn is_youtube(host: &str) -> bool {
    ["youtube.com", "youtube-nocookie.com"].iter().any(|y| host.strip_suffix(y).is_some_and(|sub| sub.is_empty() || sub.ends_with('.')))
}

/// The script that puts `policies` (`$csp` rules) in force on the page `url`; empty without any.
pub fn list_policy(url: &str, policies: &[String]) -> String {
    let url = url.split('#').next().unwrap_or("");
    let (Ok(url), Ok(list)) = (serde_json::to_string(url), serde_json::to_string(policies)) else { return String::new() };
    if policies.is_empty() {
        return String::new();
    }
    include_str!("../assets/js/list_policy.js").replace("__URL__", &url).replace("__POLICIES__", &list)
}

/// `policy`: what `list_policy` gave.
pub fn page_script(host: &str, injected: &str, policy: &str) -> Option<String> {
    if host.is_empty() || (injected.trim().is_empty() && policy.is_empty()) {
        return None;
    }
    let host_js = serde_json::to_string(host).ok()?;
    if injected.trim().is_empty() {
        return Some(PAGE_WRAP.replacen("__HOST__", &host_js, 1).replacen("__CODE__", policy, 1));
    }
    // Only over uBlock Origin's own implementation, whose helpers it uses.
    let faster = if injected.contains("function replaceFetchResponseFn(") && injected.contains("function trustedReplaceFetchResponse(") { STREAM_REPLACE_JS } else { "" };
    let (head, tail) = PAGE_WRAP.split_once("__CODE__")?;
    Some(format!("{}{policy}{SCRIPTLET_GLOBALS}\n{injected}\n{faster}{tail}", head.replace("__HOST__", &host_js)))
}

