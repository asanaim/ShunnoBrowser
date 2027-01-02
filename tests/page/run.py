"""Behaviour tests of the page script (assets/js/content_guard.min.js) in a real Chromium.

    pip install playwright
    python tests/page/run.py            all tests
    python tests/page/run.py password   only tests with "password" in their name

Uses the installed Chrome. Pages are served from memory; nothing goes to the network. The browser's
side of the script (WebView2's postMessage channel) is played by `Page`.
"""
import base64
import json
import os
import re
import sys
import traceback

from playwright.sync_api import sync_playwright

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
SCRIPT = os.environ.get("PAGE_SCRIPT") or os.path.join(ROOT, "assets", "js", "content_guard.min.js")
TOKEN, KEY, WORD = "tok-7f3a", "k9x2", "w-51c0"
VALUES = {
    "__SHUNNO_IPC_TOKEN__": TOKEN,
    "__SHUNNO_PAGE_KEY__": KEY,
    "__SHUNNO_PAGE_WORD__": WORD,
    "__SHUNNO_POLICY_TABLE__": "{}",
    "__SHUNNO_BG_MEDIA__": "true",
    "__SHUNNO_FULL_DARK__": "false",
    "__SHUNNO_PEEK__": "true",
    "__SHUNNO_GPC__": "true",
    "__SHUNNO_FP_SESSION__": "abc123",
}
# WebView2's channel, there before any script as in the browser. `__sent` holds what the script posts.
CHANNEL = """(() => {
  if (window.top !== window) return;
  const sent = []; Object.defineProperty(window, '__sent', { value: sent });
  const post = (m) => { sent.push(m); };
  Object.defineProperty(window.chrome || (window.chrome = {}), 'webview', { value: { postMessage: post }, configurable: true });
  // What a page starts with, to see afterwards what the script changed.
  Object.defineProperty(window, '__native', { value: {
    fetch: window.fetch, open: XMLHttpRequest.prototype.open, send: XMLHttpRequest.prototype.send,
    pushState: history.pushState, replaceState: history.replaceState, parse: JSON.parse, setTimeout: window.setTimeout,
    names: new Set(Object.getOwnPropertyNames(window)),
  } });
})();"""


def script(flags):
    text = open(SCRIPT, encoding="utf8").read()
    for name, value in VALUES.items():
        text = text.replace(name, value)
    n = 5 if "length===5" in text.replace(" ", "") else 4
    on = {5: [True, True, True, False, True], 4: [True, True, False, True]}[n]
    for i, v in (flags or {}).items():
        on[i] = v
    return text.replace("__SHUNNO_POLICY_DEFAULT__", json.dumps(on))


class Page:
    """One tab: a page at `url` with `html`, and the browser's answers to what the script posts."""

    def __init__(self, browser, html, url="https://site.example/", before="", flags=None):
        self.ctx = browser.new_context(viewport={"width": 1000, "height": 700})
        self.p = self.ctx.new_page()
        self.errors = []
        self.requests = []
        self.p.on("pageerror", lambda e: self.errors.append(str(e)))
        self.p.on("request", lambda r: self.requests.append(r.url))
        self.ctx.route("**/*", lambda r: r.fulfill(status=200, content_type="text/html", body=html) if r.request.url.split("?")[0] == url.split("?")[0]
                       else r.fulfill(status=200, content_type="application/octet-stream", body="x"))
        # One script, so that nothing can run in between: the channel, then the page script.
        self.p.add_init_script(CHANNEL + "\n" + script(flags))
        if before:
            self.p.add_init_script(before)  # what a hostile page does first
        self.seen = 0
        self.log = []
        self.accounts = [{"id": 7, "u": "naim"}]
        self.p.goto(url)

    def pump(self):
        """Take what the script posted and answer as the browser does."""
        new = self.p.evaluate("(n) => window.__sent.slice(n)", self.seen)
        self.seen += len(new)
        for m in new:
            assert m.startswith(TOKEN + "|"), m
            m = m[len(TOKEN) + 1:]
            self.log.append(m)
            if m == "PW_QUERY":
                self.call("PwAccounts", self.accounts)
            elif m.startswith("PW_FILL:"):
                self.call("PwFill", "naim", "S3cret!")

    def call(self, name, *args):
        """As the browser calls into the page (main.rs `page_call`)."""
        return self.p.evaluate("([k, w, n, args]) => window[k](w, n, ...args)", [KEY, WORD, name, list(args)])

    def wait(self, ms):
        while ms > 0:
            self.p.wait_for_timeout(min(ms, 50))
            self.pump()
            ms -= 50

    def said(self, start):
        self.pump()
        return [m for m in self.log if m.startswith(start)]

    def close(self):
        self.ctx.close()


TESTS = []


def test(f):
    TESTS.append(f)
    return f


LOGIN = """<!doctype html><title>Sign in</title><body style="margin:0"><form style="padding:40px">
<input id=u type=text name=user style="width:240px"><br><br><input id=p type=password style="width:240px"></form></body>"""


@test
def password_menu_ignores_a_page_that_takes_over_its_click_handler(b):
    """A script on the site gets hold of the menu's handler and calls it itself."""
    steal = """(() => {
      const add = EventTarget.prototype.addEventListener;
      window.__got = [];
      EventTarget.prototype.addEventListener = function (type, fn, o) {
        if (type === 'mousedown' || type === 'click' || type === 'pointerdown') window.__got.push([this, fn]);
        return add.call(this, type, fn, o);
      };
    })();"""
    g = Page(b, LOGIN, before=steal)
    g.p.evaluate("() => document.getElementById('p').focus()")
    g.wait(300)
    g.p.evaluate("""() => window.__got.forEach(([el, fn]) => { try {
      const e = { isTrusted: true, target: el, currentTarget: el, button: 0, detail: 1, preventDefault() {}, stopPropagation() {}, stopImmediatePropagation() {}, composedPath: () => [el] };
      typeof fn === 'function' ? fn.call(el, e) : fn.handleEvent(e); } catch (x) {} })""")
    g.wait(800)
    assert g.said("PW_FILL:") == [], "the browser was asked to fill without a click"
    assert g.p.evaluate("() => document.getElementById('p').value") == "", "the page could read the saved password"


@test
def password_names_stay_hidden_from_the_page(b):
    """The saved user name is not the page's to read before the user picks it."""
    spy = """(() => {
      window.__roots = []; window.__texts = [];
      const at = Element.prototype.attachShadow;
      Element.prototype.attachShadow = function (o) { const r = at.call(this, o); window.__roots.push(r); return r; };
      const tc = Object.getOwnPropertyDescriptor(Node.prototype, 'textContent');
      Object.defineProperty(Node.prototype, 'textContent', { ...tc, set(v) { window.__texts.push(String(v)); tc.set.call(this, v); } });
      const ap = Node.prototype.appendChild;
      Node.prototype.appendChild = function (c) { window.__texts.push(String(c && c.textContent)); return ap.call(this, c); };
    })();"""
    g = Page(b, LOGIN, before=spy)
    g.p.evaluate("() => document.getElementById('p').focus()")
    g.wait(400)
    found = g.p.evaluate("() => window.__texts.join('|') + '|' + window.__roots.map(r => r.textContent).join('|')")
    assert "naim" not in found, "the page read the saved user name"


def password_row(g):
    """Middle of the first account, from the field's own place (the menu itself is out of reach)."""
    r = g.p.evaluate("() => { const r = document.getElementById('p').getBoundingClientRect(); return [r.left, r.bottom]; }")
    return r[0] + 60, r[1] + 4 + 4 + 22 + 16


@test
def password_is_filled_when_the_user_picks_the_account(b):
    g = Page(b, LOGIN)
    g.p.click("#p")
    g.wait(900)
    g.p.mouse.click(*password_row(g))
    g.wait(300)
    assert g.said("PW_FILL:") == ["PW_FILL:7"], g.log
    assert g.p.evaluate("() => [document.getElementById('u').value, document.getElementById('p').value]") == ["naim", "S3cret!"]


@test
def password_menu_made_invisible_does_not_fill(b):
    """Clickjacking: the page hides the menu and puts its own button there."""
    def look(accounts, how):
        g = Page(b, LOGIN)
        g.accounts = accounts
        g.p.click("#p")
        g.wait(200)
        g.p.evaluate("() => { const e = [...document.body.children].reverse().find(x => x.tagName !== 'FORM') || document.createElement('i'); %s; }" % how)
        g.wait(900)
        x, y = password_row(g)
        g.p.mouse.move(x, y)
        g.wait(100)
        picture = g.p.screenshot(clip={"x": x - 40, "y": y - 30, "width": 200, "height": 44})
        g.p.mouse.click(x, y)
        g.wait(300)
        filled = g.said("PW_FILL:") != []
        g.close()
        return picture, filled

    refused = 0
    for how in ("e.style.setProperty('opacity', '0', 'important')", "e.style.setProperty('filter', 'opacity(0)', 'important')",
                "e.style.cssText = 'all:initial!important;color:transparent!important;clip-path:inset(50%)!important;left:-999px!important'",
                "document.body.style.opacity = '0'", "document.documentElement.style.opacity = '0.02'", "document.body.style.clipPath = 'inset(0 0 100% 0)'",
                "(d => { d.style.cssText = 'position:fixed;inset:0;z-index:2147483647;background:#fff;pointer-events:none'; document.documentElement.append(d); })(document.createElement('div'))",
                "(d => { d.style.cssText = 'position:fixed;inset:0;margin:0;border:0;width:100%;height:100%;background:#fff;pointer-events:none'; d.popover = 'manual'; document.body.append(d); d.showPopover(); })(document.createElement('div'))"):
        picture, filled = look([{"id": 7, "u": "naim"}], how)
        visible = picture != look([], how)[0]
        assert visible or not filled, "filled by a click on a menu nobody could see: " + how
        refused += not visible
    assert refused >= 4, "the tricks no longer hide anything: this test proves nothing"


@test
def password_menu_ignores_a_click_right_after_it_appears(b):
    """A menu that jumps under a pointer already clicking was not chosen by the user."""
    g = Page(b, LOGIN)
    x, y = password_row(g)
    g.p.mouse.move(x, y)
    g.p.evaluate("() => document.getElementById('p').focus()")
    g.wait(100)
    g.p.mouse.click(x, y)
    g.wait(200)
    assert g.said("PW_FILL:") == [], "filled by a click that came with the menu"


@test
def network_functions_stay_the_browsers_own(b):
    """YouTube and others compare these; a changed one marks the browser as an ad blocker."""
    for url in ("https://site.example/", "https://www.youtube.com/watch?v=x"):
        g = Page(b, "<!doctype html><title>t</title><body>x</body>", url=url)
        g.wait(200)
        changed = g.p.evaluate("""() => { const n = window.__native; return [
          ['fetch', window.fetch === n.fetch], ['open', XMLHttpRequest.prototype.open === n.open], ['send', XMLHttpRequest.prototype.send === n.send],
          ['pushState', history.pushState === n.pushState], ['replaceState', history.replaceState === n.replaceState],
          ['JSON.parse', JSON.parse === n.parse], ['setTimeout', window.setTimeout === n.setTimeout]].filter(x => !x[1]).map(x => x[0]); }""")
        assert changed == [], f"{url}: changed {changed}"
        g.close()


@test
def youtube_player_is_left_alone(b):
    """The lists remove the ads. Skipping one from the page is what YouTube's decoy player looks for."""
    html = """<!doctype html><title>v</title><body><div id=movie_player class="ad-showing"><video id=v></video>
      <button class="ytp-ad-skip-button" onclick="window.__clicked=1">Skip</button></div></body>"""
    g = Page(b, html, url="https://www.youtube.com/watch?v=x")
    g.p.evaluate("""() => { const v = document.getElementById('v'); window.__touched = [];
      for (const k of ['muted', 'playbackRate', 'currentTime']) { const d = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, k);
        Object.defineProperty(v, k, { get: () => d.get.call(v), set: (x) => { window.__touched.push(k); d.set.call(v, x); } }); }
      document.getElementById('movie_player').className = 'ad-showing ad-interrupting'; v.dispatchEvent(new Event('durationchange')); document.body.append('x'); }""")
    g.wait(500)
    assert g.p.evaluate("() => [window.__clicked || 0, window.__touched]") == [0, []]


@test
def ad_decoys_are_not_hidden_by_a_fixed_rule(b):
    """The lists know on which sites these names are a trap; a rule built into the script does not."""
    g = Page(b, "<!doctype html><title>t</title><body><ins class=adsbygoogle style='display:block;height:20px'>x</ins><div id=google_ads_1 style='height:20px'>y</div></body>")
    g.wait(200)
    assert g.p.evaluate("() => [document.querySelector('ins').offsetHeight, document.getElementById('google_ads_1').offsetHeight]") == [20, 20]


@test
def cookies_and_addresses_never_leave_the_page(b):
    """Nothing the script posts carries the page's cookies, whatever is pointed at, played or selected."""
    html = """<!doctype html><title>t</title><body style="margin:0"><a id=f href="https://files.other/x.zip" style="position:absolute;left:100px;top:200px">file</a>
      <p id=s style="position:absolute;left:100px;top:300px">See <a href="https://third.example/a.pdf">this</a> and https://fourth.example/b.zip now</p></body>"""
    g = Page(b, html, url="https://site.example/account?order=PRIVATE")
    g.p.evaluate("() => { document.cookie = 'sid=TOPSECRET; path=/'; }")
    g.p.mouse.move(110, 205)
    g.p.mouse.move(112, 206)
    g.wait(400)
    g.p.evaluate("() => { fetch('https://media.other/v.mp4').catch(() => {}); const r = document.createRange(); r.selectNodeContents(document.getElementById('s')); getSelection().removeAllRanges(); getSelection().addRange(r); }")
    g.p.mouse.click(600, 500, delay=10)
    g.p.evaluate("() => { const r = document.createRange(); r.selectNodeContents(document.getElementById('s')); getSelection().removeAllRanges(); getSelection().addRange(r); document.dispatchEvent(new MouseEvent('mouseup', { bubbles: true })); }")
    g.wait(500)
    g.p.evaluate("() => { document.title = 'changed'; }")
    g.p.reload()
    g.seen = 0
    g.wait(300)
    text = "\n".join(g.log)
    assert "TOPSECRET" not in text and '"cookie"' not in text, "cookies posted: " + next((m for m in g.log if "TOPSECRET" in m or '"cookie"' in m), "")[:160]
    asks = [m for m in g.log if m.startswith(("PROBE_STREAM:", "FLOAT_DL:"))]
    assert not any("PRIVATE" in m for m in asks), "the page's full address goes with: " + asks[0][:160]


@test
def the_browser_learns_when_a_page_has_drawn(b):
    """Until then it keeps the theme's colour under the page, afterwards white, which many pages count on."""
    g = Page(b, "<!doctype html><title>x</title><p>text")
    g.wait(500)
    assert g.said("PAINTED") == ["PAINTED"], g.log
    g.p.evaluate("() => document.body.append(new Image(), 'more text')")
    g.wait(300)
    assert g.said("PAINTED") == ["PAINTED"], "once for each page"
    empty = Page(b, "<!doctype html><title>x</title>")
    empty.wait(300)
    assert empty.said("PAINTED") == [], "nothing drawn yet"


@test
def pages_do_not_see_the_browsers_name(b):
    """Nothing on the page names Shunno, so no site can single it out by that."""
    g = Page(b, "<!doctype html><title>t</title><body><video src=x.mp4 style='width:300px;height:200px'></video></body>")
    g.wait(300)
    named = g.p.evaluate("""() => [...Object.getOwnPropertyNames(window).filter(n => /shunno/i.test(n)),
      ...[...document.querySelectorAll('*')].filter(e => /shunno/i.test(e.id + ' ' + e.localName + ' ' + [...e.attributes].map(a => a.name + a.value).join(' '))).map(e => '<' + e.localName + ' ' + e.id + '>')]""")
    assert named == [], named


@test
def a_page_that_changes_its_address_reports_its_title(b):
    """Single page sites: no reload, and the browser's own history functions are not replaced."""
    g = Page(b, "<!doctype html><title>One</title><body>x</body>")
    g.wait(300)
    g.p.evaluate("() => { history.pushState({}, '', '/two'); document.title = 'Two'; }")
    g.wait(400)
    metas = [json.loads(m[5:]) for m in g.said("META:")]
    assert any(m["title"] == "Two" and m["url"].endswith("/two") for m in metas), metas
    n = len(metas)
    g.p.evaluate("() => { history.replaceState({}, '', '/three'); }")
    g.wait(400)
    metas = [json.loads(m[5:]) for m in g.said("META:")]
    assert metas[-1]["url"].endswith("/three"), metas[n:]


@test
def pages_cannot_call_what_the_browser_calls(b):
    """The one property a page can find by listing `window` answers nobody without the secret word."""
    g = Page(b, LOGIN)
    g.wait(100)
    g.seen, g.log = len(g.p.evaluate("() => window.__sent")), []
    r = g.p.evaluate("""([k]) => { const f = window[k]; const out = [];
      for (const n of ['PwAccounts', 'ReaderNotify', 'SaveOffline', 'ClearSiteStorage', 'Typed']) for (const w of [undefined, '', k, n]) out.push(f(w, n, 'prefs', {}));
      try { window[k] = 1; delete window[k]; } catch (e) {}
      return [out.filter(x => x !== undefined).length, window[k] === f, String(f).includes('tok-') || String(f).includes(word), Object.keys(window).includes(k)]; }""".replace("([k]) =>", "([k, word]) =>"), [KEY, WORD])
    g.wait(200)
    assert r[0] == 0 and r[1] and not r[2] and not r[3], r
    assert g.log == [], g.log


@test
def global_privacy_control_follows_the_setting(b):
    on = Page(b, LOGIN)
    assert on.p.evaluate("() => navigator.globalPrivacyControl") is True
    VALUES["__SHUNNO_GPC__"] = "false"
    try:
        off = Page(b, LOGIN)
        assert off.p.evaluate("() => navigator.globalPrivacyControl") is not True
    finally:
        VALUES["__SHUNNO_GPC__"] = "true"


@test
def links_opened_with_ctrl_or_the_middle_button_stay_behind(b):
    g = Page(b, "<!doctype html><title>t</title><body><a href='https://n.example/' target=_blank id=a style='display:block;height:40px'><b>link</b></a><p id=p>text</p></body>")
    g.wait(100)
    g.p.click("#a b", button="middle")
    g.p.click("#a b", modifiers=["Control"])
    g.wait(100)
    assert g.said("BEHIND") == ["BEHIND"] * 2, g.log
    g.p.click("#a b")
    g.p.click("#a b", modifiers=["Control", "Shift"])
    g.p.click("#p", modifiers=["Control"])
    g.p.evaluate("() => document.getElementById('a').dispatchEvent(new MouseEvent('click', { ctrlKey: true, bubbles: true }))")
    g.wait(100)
    assert g.said("BEHIND") == ["BEHIND"] * 2, g.log


@test
def a_link_to_another_site_is_announced_when_the_button_goes_down(b):
    """So that the scriptlets of that site are in place before its page comes."""
    g = Page(b, "<!doctype html><body><a href='https://video.example/watch?v=secret' id=a><b>video</b></a> <a href='/next' id=n>next</a> <a href='mailto:a@b.example' id=m>mail</a></body>")
    g.wait(100)
    for sel in ("#a b", "#n", "#m"):
        g.p.hover(sel)
        g.p.mouse.down()
        g.p.mouse.move(400, 400)
        g.p.mouse.up()
    g.wait(100)
    assert g.said("PREPARE:") == ["PREPARE:https://video.example/"], g.log


@test
def frames_carry_only_what_works_in_them(b):
    """A frame has no channel to the browser, so the download button there could only disappoint."""
    g = Page(b, "<!doctype html><title>t</title><body><iframe id=f srcdoc='<video style=\"width:300px;height:200px\"></video>' style='width:400px;height:300px;border:0;position:absolute;left:0;top:0'></iframe></body>")
    g.wait(200)
    f = g.p.frames[1]
    f.evaluate("() => { document.querySelector('video').dispatchEvent(new Event('play')); }")
    g.p.mouse.move(100, 100)
    g.p.mouse.move(110, 110)
    g.wait(300)
    assert f.evaluate("() => document.documentElement.children.length") == 2, "something was added to the frame"


@test
def entry_points_answer_the_toolbar(b):
    """Find, links on the page, element picker, typed fields, element hiding."""
    g = Page(b, "<!doctype html><title>t</title><body><p>one two one</p><div class=promo>ad</div><a href='https://f.example/a.zip'>z</a><textarea id=t></textarea></body>")
    g.wait(200)
    g.call("FindOnPage", "one", "next")
    g.call("FindOnPage", "one", "next")
    g.wait(100)
    assert g.said("FIND_COUNT:")[-2:] == ["FIND_COUNT:1|2", "FIND_COUNT:2|2"], g.log
    g.call("GrabAllPageLinks")
    g.wait(100)
    assert "https://f.example/a.zip" in g.said("GRAB_RESULTS:")[-1]
    g.call("ApplyCosmetic", ".promo{display:none !important}\n", True)
    assert g.p.evaluate("() => document.querySelector('.promo').offsetHeight") == 0
    g.p.click("#t")
    g.p.keyboard.type("draft")
    assert g.p.evaluate("([k, w]) => window[k](w, 'Typed').length", [KEY, WORD]) == 1
    g.call("Picker", False)
    g.wait(100)
    g.p.mouse.click(30, 60)
    g.p.keyboard.press("Escape")
    g.wait(100)
    assert g.said("PICK_DONE"), g.log


@test
def rules_by_text_by_ancestor_and_with_an_action_are_applied(b):
    """The rules a style sheet cannot express, in the form adblock-rust gives them."""
    g = Page(b, """<!doctype html><body>
      <div class=box id=ad1>Sponsored <b>x</b></div><div class=box id=ok1>News</div>
      <div id=up><div><i class=mark>1</i></div></div>
      <div id=sel><p><i class=mark2></i></p></div>
      <p id=para onclick="1" class="wide promo">t</p>
      <div class=gone id=gone>bye</div>
      <div id=tall style="min-height:250px;width:10px"></div><div id=short style="min-height:20px"></div>
      <ul><li id=l1>a</li><li id=l2>REKLAMA</li><li id=l3>b</li></ul>
      <div id=attr data-kind="banner-7">z</div><div id=attr2 data-kind="photo">z</div>
      <div id=col>c</div><div class=lbl id=lbl1>Ad</div><div class=after id=after1>after</div>
      <section id=late></section></body>""", url="https://shop.example/list/a")
    css = lambda s: {"type": "css-selector", "arg": s}
    op = lambda t, a: {"type": t, "arg": a}
    rules = [
        {"selector": [css(".box"), op("has-text", "Sponsored")]},
        {"selector": [css(".mark"), op("upward", "2")]},
        {"selector": [css(".mark2"), op("upward", "#sel")]},
        {"selector": [css("#para")], "action": {"type": "remove-attr", "arg": "onclick"}},
        {"selector": [css("#para")], "action": {"type": "remove-class", "arg": "promo"}},
        {"selector": [css(".gone")], "action": {"type": "remove"}},
        {"selector": [css("div"), op("matches-css", "min-height: 250px")]},
        {"selector": [op("xpath", "//li[contains(text(),'REKLAMA')]")]},
        {"selector": [css("div"), op("matches-attr", '"data-kind"="/^banner/"')]},
        {"selector": [op("matches-path", "/^\\/list\\//"), css(" #col")], "action": {"type": "style", "arg": "color: rgb(1, 2, 3) !important"}},
        {"selector": [op("matches-path", "/other"), css(" #ok1")]},
        {"selector": [css(".lbl"), op("has-text", "/^ad$/i"), css(" + .after")]},
        {"selector": [css("div["), op("has-text", "broken")]},  # not a selector: skipped, the others go on
    ]
    g.wait(100)
    g.call("ApplyCosmetic", "", False, [json.dumps(r) for r in rules])
    g.wait(100)
    state = lambda: g.p.evaluate("""() => { const vis = i => { const e = document.getElementById(i); return !!e && getComputedStyle(e).display !== 'none'; };
      return { seen: ['ad1','ok1','up','sel','gone','tall','short','l1','l2','l3','attr','attr2','lbl1','after1'].filter(vis),
               para: [document.getElementById('para').getAttribute('onclick'), document.getElementById('para').className],
               col: getComputedStyle(document.getElementById('col')).color }; }""")
    assert state() == {"seen": ["ok1", "short", "l1", "l3", "attr2", "lbl1"], "para": [None, "wide"], "col": "rgb(1, 2, 3)"}, state()
    # What the page adds later is found too.
    g.p.evaluate("() => { document.getElementById('late').innerHTML = '<div class=box id=ad2>Sponsored</div>'; }")
    g.wait(500)
    assert g.p.evaluate("() => getComputedStyle(document.getElementById('ad2')).display") == "none"
    assert not g.errors, g.errors


@test
def page_policies_of_the_lists_are_in_force_from_the_head_on(b):
    """`$csp` rules (assets/js/list_policy.js), on their page only."""
    js = open(os.path.join(ROOT, "assets", "js", "list_policy.js"), encoding="utf8").read()
    js = js.replace("__URL__", '"https://site.example/a?b=1"').replace("__POLICIES__", json.dumps(["script-src 'self' 'unsafe-inline'", "worker-src 'none'"]))
    p = b.new_page()
    p.add_init_script(js)
    html = """<!doctype html><html><head><title>x</title><script>window.got=[];document.addEventListener('securitypolicyviolation',e=>got.push(e.effectiveDirective))</script>
<script src="https://other.example/x.js"></script></head><body><script>window.inline=1;try{new Worker('/w.js')}catch(e){}</script></body></html>"""
    p.route("**/*", lambda r: r.fulfill(body="window.other=1", content_type="text/javascript") if r.request.url.endswith(".js") else r.fulfill(body=html, content_type="text/html"))
    p.goto("https://site.example/a?b=1")
    p.wait_for_timeout(200)
    got = p.evaluate("[!!window.other, window.inline, got.sort(), document.querySelectorAll('meta').length]")
    assert got == [False, 1, ["script-src-elem", "worker-src"], 0], got
    p.goto("https://site.example/a?b=2")
    p.wait_for_timeout(200)
    assert p.evaluate("[window.other, got]") == [1, []]
    p.close()


@test
def scriptlets_run_in_every_frame_of_their_site(b):
    """An embedded player gets its own site's scriptlets, and an empty frame has the origin of its page:
    without them there, a page could fetch untouched functions from it."""
    wrap = open(os.path.join(ROOT, "assets", "js", "scriptlet_page.js"), encoding="utf8").read()
    ctx = b.new_context()
    ctx.route("**/*", lambda r: r.fulfill(status=200, content_type="text/html", body={
        "https://site.example/": "<!doctype html><iframe name=embed src='https://player.example/v'></iframe><iframe name=boxed sandbox='allow-scripts' srcdoc='x'></iframe><script>window.early = window.__ran; const f = document.createElement('iframe'); f.name = 'empty'; document.body.append(f); window.empty = f.contentWindow.__ran;</script>",
    }.get(r.request.url, "<!doctype html><p>frame")))
    p = ctx.new_page()
    for host in ("site.example", "player.example"):
        p.add_init_script(wrap.replace("__HOST__", json.dumps(host)).replace("__CODE__", f"window.__ran = (window.__ran || '') + '{host};';"))
    p.goto("https://site.example/")
    p.wait_for_timeout(200)
    ran = dict(f.evaluate("() => [window.name || 'top', window.__ran || '']") for f in p.frames)
    assert ran == {"top": "site.example;", "embed": "player.example;", "boxed": "", "empty": "site.example;"}, ran
    assert p.evaluate("() => [window.early, window.empty]") == ["site.example;", "site.example;"], "before the page's own scripts"


class Toolbar:
    """Shunno's toolbar page (src/ui_chrome.rs) with a browser state to show."""

    def __init__(self, browser, width=1100):
        rs = open(os.path.join(ROOT, "src", "ui_chrome.rs"), encoding="utf8").read()
        start = rs.index('r##"') + 4
        font = base64.b64encode(open(os.path.join(ROOT, "assets", "fonts", "inter-latin.woff2"), "rb").read()).decode()
        html = rs[start:rs.index('"##', start)].replace("__INTER_WOFF2__", font, 1)
        self.ctx = browser.new_context(viewport={"width": width, "height": 700})
        self.p = self.ctx.new_page()
        self.errors, self.requests = [], []
        self.p.on("pageerror", lambda e: self.errors.append(str(e)))
        self.p.on("console", lambda m: self.errors.append(m.text) if m.type == "error" else None)
        self.p.add_init_script("window.__sent = []; window.ipc = { postMessage: (m) => window.__sent.push(m) };")

        def serve(r):  # what the page's policy refuses never gets here
            self.requests.append(r.request.url)
            r.fulfill(status=200, content_type="text/html", body=html)

        self.ctx.route("**/*", serve)
        self.p.goto("https://toolbar.example/")
        self.p.wait_for_timeout(100)

    def show(self, url, **more):
        tab = {"id": 1, "title": "Page", "url": url, "favicon": "", "incognito": False, "pinned": False, "sleeping": False,
               "playing_audio": False, "muted": False, "group": None}
        settings = {"theme_mode": "light", "search_engines": [{"name": "DuckDuckGo", "url": "https://duckduckgo.com/?q=%s"}],
                    "active_search_engine": 0, "quick_shortcuts": [], "speed_limit_bps": 0, "default_threads": 8, "reader_prefs": {}}
        state = {"version": "0", "tabs": [tab], "active_tab": 0, "split_tab": None, "active_url": url, "active_host": "", "active_site": "",
                 "insecure": False, "loading": False, "active_zoom": 1.0, "global": settings, "site": {}, "downloads": [], "streams": [], "bookmarks": [],
                 "history": [], "filters": {"lists": [], "user_count": 0}, "passwords": [], "permissions": [], "extensions": [],
                 "tab_groups": [], "other_windows": [], "import_sources": [], "userscripts": [], "window_key": 1, "find_current": 0,
                 "find_total": 0, "blocked_count": 0, "adblock_status": "", "menu_note": "", "update_label": "", "update_kind": "",
                 "ffmpeg_status": "", "ytdlp_status": "", "pw_status": "", "import_status": "", "ext_notice": "", **more}
        self.p.evaluate("(s) => window.renderChromeState(s)", state)
        self.p.wait_for_timeout(50)

    def address(self):
        """What the user sees in the address field."""
        return self.p.evaluate("""() => {
          const input = document.getElementById('url-input'), view = document.getElementById('url-view');
          const shown = view && view.offsetWidth > 0;
          return { text: shown ? view.textContent : input.value, field: input.value, over: !!shown,
                   hidden: getComputedStyle(input).color === 'rgba(0, 0, 0, 0)' };
        }""")

    def close(self):
        self.ctx.close()


@test
def toolbar_asks_for_its_state_and_needs_nothing_from_outside(b):
    t = Toolbar(b)
    assert "REFRESH_UI" in t.p.evaluate("() => window.__sent"), t.p.evaluate("() => window.__sent")
    t.show("https://a.example/")
    t.p.click("#btn-downloads")
    t.p.wait_for_timeout(400)
    assert not t.errors, t.errors
    assert t.requests == ["https://toolbar.example/"], t.requests


@test
def toolbar_page_cannot_load_or_send_anything(b):
    """Should text from a page ever get into the toolbar as code, it could neither fetch more nor report."""
    t = Toolbar(b)
    t.p.evaluate("""() => { const i = new Image(); i.src = 'https://out.example/i'; document.body.append(i);
      const s = document.createElement('script'); s.src = 'https://out.example/s'; document.body.append(s);
      const f = document.createElement('iframe'); f.src = 'https://out.example/f'; document.body.append(f);
      return fetch('https://out.example/x').catch(() => 0); }""")
    t.p.wait_for_timeout(200)
    assert not [r for r in t.requests if "out.example" in r], t.requests


@test
def toolbar_address_follows_the_page_when_the_caret_was_left_in_it(b):
    """Click into the address, then into the page, then follow a link: the new address must show."""
    t = Toolbar(b)
    t.show("https://bank.example/")
    t.p.click("#url-input")
    assert t.address()["text"] == "https://bank.example/"
    t.show("https://bank.example/late")
    assert t.address()["text"] == "https://bank.example/", "not while the user is in it"
    t.p.evaluate("() => { window.dispatchEvent(new Event('blur')); document.hasFocus = () => false; }")  # the page has the keyboard now
    t.show("https://other.example/")
    assert t.address()["text"] == "https://other.example/", t.address()


@test
def toolbar_address_stresses_the_site(b):
    t = Toolbar(b)
    t.show("https://www.paypal.com.sign-in.example/login?x=1", active_site="sign-in.example")
    a = t.address()
    assert a["text"] == "https://www.paypal.com.sign-in.example/login?x=1" and a["over"] and a["hidden"], a
    assert t.p.evaluate("() => document.querySelector('#url-view b').textContent") == "sign-in.example"
    # The same words elsewhere in the address are not the site.
    t.show("https://user@a.example/a.example", active_site="a.example")
    assert t.p.evaluate("() => [...document.querySelectorAll('#url-view > *')].map(e => e.textContent)") == ["https://user@", "a.example", "/a.example"]
    # A long name in front of the site does not push it out of view.
    t.show("https://" + "accounts.google.com." * 12 + "sign-in.example/" + "x" * 300, active_site="sign-in.example")
    box = t.p.evaluate("""() => { const r = e => { const q = e.getBoundingClientRect(); return [q.left, q.right]; };
      const s = document.querySelector('#url-view b'); return [r(s), r(document.getElementById('url-view')), s.scrollWidth <= s.clientWidth + 1]; }""")
    assert box[0][0] >= box[1][0] and box[0][1] <= box[1][1] + 1 and box[2], box
    # A click goes to the field with the whole address selected.
    t.p.mouse.click(box[0][0] + 5, t.p.evaluate("() => { const q = document.getElementById('url-input').getBoundingClientRect(); return q.top + q.height / 2; }"))
    assert not t.address()["over"] and not t.address()["hidden"]
    assert t.p.evaluate("() => String(getSelection())").startswith("https://accounts.google.com.")


@test
def toolbar_marks_pages_that_are_not_secure(b):
    t = Toolbar(b)
    seen = lambda: t.p.evaluate("() => { const e = document.getElementById('not-secure'); return !!e && e.offsetWidth > 0 && e.textContent.trim(); }")
    t.show("http://a.example/", active_site="a.example", insecure=True)
    assert seen() == "Not secure"
    t.show("https://a.example/", active_site="a.example")
    assert not seen()


@test
def toolbar_tabs_work_with_the_keyboard(b):
    """And say what they are to a screen reader."""
    t = Toolbar(b)
    tab = lambda i: {"id": i, "title": f"Page {i}", "url": f"https://a{i}.example/", "favicon": "", "incognito": False, "pinned": False,
                     "sleeping": False, "playing_audio": False, "muted": False, "group": None}
    t.show("https://a2.example/", tabs=[tab(1), tab(2), tab(3)], active_tab=1)
    t.p.wait_for_timeout(350)
    said = lambda: t.p.evaluate("() => [...document.querySelectorAll('#tabs-container [role=tab]')].map(e => [e.getAttribute('aria-label'), e.getAttribute('aria-selected'), e.tabIndex])")
    assert said() == [["Page 1", "false", -1], ["Page 2", "true", 0], ["Page 3", "false", -1]], said()
    assert t.p.evaluate("() => document.getElementById('tabs-container').getAttribute('role')") == "tablist"
    sent = lambda: t.p.evaluate("() => window.__sent.filter(m => /^(SWITCH|CLOSE)_TAB/.test(m))")
    t.p.evaluate("() => document.querySelector('#tabs-container [aria-selected=true]').focus()")
    t.p.keyboard.press("ArrowRight")
    t.p.keyboard.press("Enter")
    t.p.keyboard.press("ArrowRight")
    t.p.keyboard.press("Delete")
    assert sent() == ["SWITCH_TAB:2", "CLOSE_TAB:0"], sent()


@test
def toolbar_pinned_tab_keeps_its_icon(b):
    """It has no title and no close button: without its icon the open pinned tab is a blank square."""
    t = Toolbar(b)
    tab = lambda i, pinned: {"id": i, "title": f"Page {i}", "url": f"https://a{i}.example/", "favicon": "", "incognito": False, "pinned": pinned,
                             "sleeping": False, "playing_audio": False, "muted": False, "group": None}
    look = lambda: t.p.evaluate("() => [...document.querySelectorAll('#tabs-container .tab')].map(e => [getComputedStyle(e.querySelector('.tab-fav')).visibility, e.offsetWidth])")
    t.show("https://a3.example/", tabs=[tab(1, True), tab(2, True), tab(3, False)], active_tab=2)
    t.p.wait_for_timeout(500)
    first = look()
    assert [w for _, w in first][:2] == [36, 36], first  # small from the start (a restored session)
    t.show("https://a1.example/", tabs=[tab(1, True), tab(2, True), tab(3, False)], active_tab=0)
    t.p.wait_for_timeout(300)
    assert [v for v, _ in look()] == ["visible"] * 3, look()


@test
def toolbar_controls_have_names(b):
    t = Toolbar(b)
    t.show("https://a.example/")
    assert t.p.title() == "Shunno"
    nameless = t.p.evaluate("""() => [...document.querySelectorAll('select, input:not([type=hidden]), textarea')]
      .filter(e => !(e.labels && e.labels.length) && !e.getAttribute('aria-label') && !e.title && !e.placeholder).map(e => e.id || e.outerHTML.slice(0, 80))""")
    assert not nameless, nameless
    t.p.evaluate("() => { askNotice('Shunno started again', 'x'); }")
    assert t.p.evaluate("() => { const d = document.querySelector('[role=dialog]'); return document.getElementById(d.getAttribute('aria-labelledby')).textContent; }") == "Shunno started again"
    assert t.p.evaluate("() => [...document.querySelectorAll('[role=dialog] button')].map(b => b.textContent)") == ["OK"], "nothing to cancel"


@test
def little_window_shows_the_address_it_is_on(b):
    """Little Shunno's bar: the caret left in the field does not keep an old address there."""
    rs = open(os.path.join(ROOT, "src", "little.rs"), encoding="utf8").read()
    start = rs.index('BAR_HTML: &str = r##"') + 21
    p = b.new_context().new_page()
    p.add_init_script("window.ipc = { postMessage: () => {} };")
    p.set_content(rs[start:rs.index('"##', start)])
    seen = lambda: p.evaluate("() => [document.getElementById('u').value, document.getElementById('not-secure').offsetWidth > 0]")
    p.evaluate("() => window.__setUrl('https://bank.example/', false)")
    p.click("#u")
    p.evaluate("() => { document.hasFocus = () => false; window.__setUrl('http://other.example/', true); }")
    assert seen() == ["http://other.example/", True], seen()


@test
def a_page_cannot_start_a_download_with_the_pills_own_handler(b):
    """A playing video brings the pill up by itself; the page must not be able to press it."""
    steal = """(() => {
      const add = EventTarget.prototype.addEventListener;
      window.__got = [];
      EventTarget.prototype.addEventListener = function (type, fn, o) {
        if (type === 'click') window.__got.push([this, fn]);
        return add.call(this, type, fn, o);
      };
      const ap = Node.prototype.appendChild;
      window.__nodes = [];
      Node.prototype.appendChild = function (c) { window.__nodes.push(c); return ap.call(this, c); };
    })();"""
    html = """<!doctype html><title>v</title><body><video src="https://files.other/v.mp4" style="width:400px;height:300px"></video></body>"""
    g = Page(b, html, before=steal)
    g.p.evaluate("() => document.querySelector('video').dispatchEvent(new Event('play'))")
    g.wait(300)
    g.p.evaluate("""() => {
      const e = { isTrusted: true, stopPropagation() {}, preventDefault() {} };
      window.__got.forEach(([el, fn]) => { try { fn.call(el, e); } catch (x) {} });
      window.__nodes.forEach(n => { try { n.onclick && n.onclick(e); } catch (x) {} });
    }""")
    g.wait(400)
    assert g.said("FLOAT_DL:") == [], g.log


@test
def a_click_on_the_download_pill_still_downloads(b):
    html = """<!doctype html><title>t</title><body style="margin:0"><a href="https://files.other/x.zip" style="position:absolute;left:100px;top:200px">file</a></body>"""
    g = Page(b, html)
    g.p.mouse.move(110, 205)
    g.p.mouse.move(112, 206)
    g.wait(400)
    g.p.mouse.click(140, 180)
    g.wait(300)
    assert g.said("FLOAT_DL:") == ['FLOAT_DL:{"url":"https://files.other/x.zip","via":""}'], g.log


@test
def a_script_that_focuses_the_password_field_learns_nothing(b):
    """Only the user going to the field asks the browser for saved accounts."""
    g = Page(b, LOGIN, before="addEventListener('DOMContentLoaded', () => setTimeout(() => document.getElementById('p').focus(), 50));")
    g.wait(500)
    assert g.said("PW_QUERY") == [], g.log
    g.p.click("#p")
    g.wait(300)
    assert g.said("PW_QUERY"), "a click on the field asks, even when it already has the focus"


@test
def the_password_menu_has_one_size_for_any_number_of_accounts(b):
    def covered(accounts):
        g = Page(b, LOGIN)
        g.accounts = accounts
        g.p.click("#p")
        g.wait(600)
        got = g.p.evaluate("""() => { const host = [...document.body.children].reverse().find(x => x.tagName === 'DIV');
          const r = host.getBoundingClientRect(); let w = 0, h = 0;
          for (let x = 0; x < 500; x += 4) for (let y = 0; y < 500; y += 4) if (document.elementFromPoint(x, y) === host) { w = Math.max(w, x); h = Math.max(h, y); }
          return [r.width, r.height, w, h]; }""")
        g.close()
        return got
    one = covered([{"id": 1, "u": "a"}])
    many = covered([{"id": n, "u": "a-very-long-user-name-%d@example.example" % n} for n in range(6)])
    assert one == many and one[:2] == [0, 0] and one[3] > 0, (one, many)


def main():
    want = sys.argv[1:]
    failed = []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="chrome", headless=True, args=["--no-sandbox"] if hasattr(os, "geteuid") and os.geteuid() == 0 else [])
        for t in TESTS:
            if want and not any(w in t.__name__ for w in want):
                continue
            try:
                t(browser)
                print("ok    ", t.__name__)
            except Exception as e:
                failed.append(t.__name__)
                print("FAILED", t.__name__)
                line = str(e).strip().split("\n")[0]
                print("       ", re.sub(r"\s+", " ", line)[:300] or traceback.format_exc()[-300:])
            for c in list(browser.contexts):
                c.close()
        browser.close()
    print(f"{len(failed)} failed" if failed else "all passed")
    return 1 if failed else 0


@test
def a_page_that_loads_shows_it_and_can_be_stopped(b):
    t = Toolbar(b)
    look = """() => { const l = getComputedStyle(document.querySelector('.firefox-capsule'), '::after'), b = document.getElementById('btn-reload');
      return { line: l.content !== 'none' && +l.opacity > 0.5 && l.animationName !== 'none', name: b.title,
               icon: [...b.querySelectorAll('svg')].filter(s => +getComputedStyle(s).opacity > 0.5).length }; }"""
    t.show("https://a.example/")
    t.p.wait_for_timeout(400)
    assert t.p.evaluate(look) == {"line": False, "name": "Reload (Ctrl+R)", "icon": 1}, t.p.evaluate(look)
    t.p.click("#btn-reload")
    t.show("https://a.example/", loading=True)
    t.p.wait_for_timeout(400)
    assert t.p.evaluate(look) == {"line": True, "name": "Stop", "icon": 1}, t.p.evaluate(look)
    t.p.click("#btn-reload")
    t.show("https://a.example/", loading=False)
    t.p.wait_for_timeout(600)
    assert t.p.evaluate(look) == {"line": False, "name": "Reload (Ctrl+R)", "icon": 1}, t.p.evaluate(look)
    assert [m for m in t.p.evaluate("() => window.__sent") if m in ("RELOAD", "STOP")] == ["RELOAD", "STOP"]
    # Nothing loads on Shunno's own New Tab page.
    t.show("shunno://newtab", loading=True)
    t.p.wait_for_timeout(400)
    assert not t.p.evaluate(look)["line"]


@test
def download_filter_names_are_not_cut_off(b):
    t = Toolbar(b)
    def item(i, status):
        return {"id": i, "status": status, "category": "Documents", "file_name": f"f{i}.pdf", "url": "https://a.example/f", "downloaded_bytes": 1,
                "total_bytes": 2, "speed_bps": 0, "threads": 1, "supports_ranges": False, "segment_map": "", "saved_path": "", "sha256": None}
    many = [item(i, s) for i, s in enumerate(["DOWNLOADING"] * 12 + ["COMPLETED"] * 34 + ["PAUSED"] * 11 + ["FAILED"] * 13)]
    for downloads in ([], many):
        t.show("https://a.example/", downloads=downloads)
        if not t.p.evaluate("() => document.getElementById('dl-status-bar').offsetWidth"):
            t.p.click("#btn-downloads")
        t.p.wait_for_timeout(500)
        cut = t.p.evaluate("""() => [...document.querySelectorAll('#dl-status-bar button')].map(b => [b.textContent, b.scrollWidth, b.clientWidth])""")
        assert len(cut) == 5 and all(w <= c for _, w, c in cut), cut
        for k in range(5):  # the chosen one is bolder
            t.p.evaluate("(k) => document.querySelectorAll('#dl-status-bar button')[k].click()", k)
            cut = t.p.evaluate("""() => [...document.querySelectorAll('#dl-status-bar button')].map(b => [b.textContent, b.scrollWidth, b.clientWidth])""")
            assert all(w <= c for _, w, c in cut), cut


@test
def the_full_screen_notice_names_the_site(b):
    t = Toolbar(b, width=1600)
    t.show("https://www.youtube.com/watch?v=x", is_fullscreen=True)
    look = """() => { const e = document.getElementById('fs-note'), r = e.getBoundingClientRect(), s = getComputedStyle(e);
      return { text: e.innerText.replace(/\\s+/g, ' ').trim(), at: [r.left, r.top, r.width, r.height], shown: s.display !== 'none',
               solid: /^rgb\\(/.test(s.backgroundColor), fits: e.scrollWidth <= e.clientWidth }; }"""
    assert not t.p.evaluate(look)["shown"]  # F11: the user did it, nothing to tell
    t.p.evaluate("() => window.__fsNote('youtube.com')")
    # src/main.rs cuts the toolbar to exactly this place (FS_NOTE_W, FS_NOTE_H, FS_NOTE_Y).
    assert t.p.evaluate(look) == {"text": "youtube.com is now full screen. Press Esc to leave.", "at": [600, 16, 400, 44], "shown": True, "solid": True, "fits": True}, t.p.evaluate(look)
    t.p.evaluate("(n) => window.__fsNote(n)", "a" * 60 + ".example")
    assert t.p.evaluate(look)["fits"] and "Press Esc" in t.p.evaluate(look)["text"]
    t.p.evaluate("() => window.__fsNote('<img src=x onerror=alert(1)>')")
    assert t.p.evaluate("() => document.querySelectorAll('#fs-note img').length") == 0
    t.p.evaluate("() => window.__fsNote('')")
    assert t.p.evaluate(look)["text"].startswith("This page is now")
    t.show("https://www.youtube.com/watch?v=x", is_fullscreen=False)
    assert not t.p.evaluate(look)["shown"]


@test
def back_and_forward_are_off_when_there_is_nowhere_to_go(b):
    t = Toolbar(b)
    look = "() => ['Back', 'Forward'].map(n => { const e = document.querySelector(`.nav-group button[title=${n}]`); return [e.disabled, getComputedStyle(e).opacity < 0.5]; })"
    t.show("https://a.example/", can_back=False, can_forward=False)
    t.p.wait_for_timeout(300)
    assert t.p.evaluate(look) == [[True, True], [True, True]], t.p.evaluate(look)
    t.show("https://a.example/", can_back=True, can_forward=False)
    t.p.wait_for_timeout(300)
    assert t.p.evaluate(look) == [[False, False], [True, True]], t.p.evaluate(look)
    t.p.click(".nav-group button[title=Back]")
    assert "BACK" in t.p.evaluate("() => window.__sent")


@test
def a_panel_the_browser_has_closed_leaves_nothing_behind(b):
    t = Toolbar(b)
    t.show("https://a.example/")
    look = "() => [document.getElementById('drawer').classList.contains('open'), document.querySelectorAll('.tb.open').length, document.getElementById('floating-sheet').offsetHeight > 0]"
    t.p.click("#btn-downloads")
    t.p.wait_for_timeout(500)
    assert t.p.evaluate(look) == [True, 1, True], t.p.evaluate(look)
    t.p.evaluate("() => { window.__sent.length = 0; window.__panelGone(); }")
    assert t.p.evaluate(look) == [False, 0, False], t.p.evaluate(look)
    assert t.p.evaluate("() => window.__sent.filter(m => m.startsWith('DRAWER'))") == ["DRAWER_CLOSE"]
    t.p.wait_for_timeout(300)
    assert t.p.evaluate("() => window.__sent.filter(m => m.startsWith('DRAWER'))") == ["DRAWER_CLOSE"]
    t.p.evaluate("() => window.__panelGone()")  # nothing open: nothing to do
    t.p.click("#btn-downloads")  # one click opens it again
    t.p.wait_for_timeout(500)
    assert t.p.evaluate(look) == [True, 1, True], t.p.evaluate(look)


# Text that would run as script if some place in the toolbar forgot to escape it.
ATTACKS = [
    """\"'><img src=x onerror=__x(1)>""", "');__x(2);//", "\\');__x(3);//", "&#39;);__x(4);//", "\u2028');__x(5);//", "</script><script>__x(6)</script>",
    "${__x(7)}", '" onmouseover="__x(8)" onclick="__x(8)', "javascript:__x(9)", "\n');__x(10);//", "\\\\');__x(11);//", "%27);__x(12);//",
    "x\\\" onclick=__x(13) y=\\\"",
]


@test
def a_backup_asks_for_its_password_twice(b):
    t = Toolbar(b)
    t.show("https://site.example/")
    sent = lambda: [m for m in t.p.evaluate("window.__sent") if "BACKUP" in m]
    def answer(*words):
        for i, w in enumerate(words):
            t.p.fill(f"#ask-f{i}", w)
        t.p.click("#ask-card .ok")
        t.p.wait_for_timeout(260)
    t.p.evaluate("makeBackup()")
    t.p.wait_for_timeout(60)
    assert t.p.get_attribute("#ask-f0", "type") == "password"
    answer("short", "short")
    assert "too short" in t.p.inner_text("#ask-card") and not sent()
    answer("long enough 1", "long enough 2")
    assert "did not match" in t.p.inner_text("#ask-card") and not sent()
    answer("long enough: <1>", "long enough: <1>")
    assert sent()[-1].endswith("BACKUP_SAVE:long enough: <1>"), sent()
    t.p.evaluate("void window.__askBackupPassword('Wrong password.')")
    t.p.wait_for_timeout(60)
    assert "Wrong password." in t.p.inner_text("#ask-card")
    answer("the password")
    assert sent()[-1].endswith("BACKUP_RESTORE:the password"), sent()
    t.p.evaluate("void window.__askBackupPassword('')")
    t.p.wait_for_timeout(60)
    t.p.keyboard.press("Escape")
    t.p.wait_for_timeout(260)
    assert sent()[-1].endswith("BACKUP_FORGET"), sent()
    assert not t.errors, t.errors


@test
def translation_asks_once_and_leads_back(b):
    t = Toolbar(b)
    sent = lambda: [m for m in t.p.evaluate("window.__sent") if "TRANSLATE" in m]
    label = lambda: t.p.evaluate("document.getElementById('menu-translate-t').textContent")
    t.show("https://site.example/")
    assert label() == "Translate Page"
    t.p.evaluate("translatePage()")
    t.p.wait_for_timeout(60)
    assert "Google" in t.p.inner_text("#ask-card") and not sent(), "nothing goes to Google unasked"
    t.p.click("#ask-card .ok")
    t.p.wait_for_timeout(260)
    assert sent()[-1].endswith("TRANSLATE:ok"), sent()
    t.show("https://site-example.translate.goog/?_x_tr_tl=en")
    assert label() == "Show Original"
    t.p.evaluate("translatePage()")
    assert sent()[-1].endswith("TRANSLATE") and len(sent()) == 2, sent()
    t.show("shunno://newtab")
    assert t.p.evaluate("document.getElementById('menu-translate').style.display") == "none"
    assert not t.errors, t.errors


@test
def this_site_lists_what_was_blocked_and_pauses_the_lists(b):
    t = Toolbar(b)
    t.p.evaluate("() => { window.__sent = []; window.send = (c) => window.__sent.push(c); }")
    t.show("https://example.org/", active_host="example.org", blocked=[["ads.example", 2], ["<img src=x onerror=window.__hit=1>", 1]], paused_min=0)
    t.p.evaluate("() => openSettings('site')")
    t.p.wait_for_timeout(400)
    seen = """() => [...document.querySelectorAll('#blocked-list .sr')].map(r => r.querySelector('b').textContent + '|' + r.querySelector('i').textContent)"""
    assert t.p.evaluate(seen) == ["ads.example|2 requests", "<img src=x onerror=window.__hit=1>|1 request"], t.p.evaluate(seen)
    assert t.p.evaluate("() => window.__hit") is None
    t.p.evaluate("() => { document.querySelector('#blocked-list button').click(); document.getElementById('btn-pause').click(); }")
    assert t.p.evaluate("() => window.__sent.filter((c) => /BLOCK/.test(c))") == ["BLOCKED_ALLOW:ads.example", "BLOCK_PAUSE"]
    t.show("https://example.org/", active_host="example.org", blocked=[], paused_min=7)
    assert t.p.evaluate("() => [document.getElementById('btn-pause').textContent, document.getElementById('blocked-list').offsetWidth]") == ["Resume", 0]
    assert not t.errors, t.errors


@test
def settings_show_the_folder_for_downloads(b):
    t = Toolbar(b)
    t.p.evaluate("() => { window.__sent = []; window.send = (c) => window.__sent.push(c); }")
    row = """() => { const q = (i) => document.getElementById(i), r = q('dl-dir-path').closest('.sr').getBoundingClientRect(), c = q('btn-dl-dir').getBoundingClientRect();
      return [q('dl-dir-name').textContent, q('dl-dir-path').textContent, q('btn-dl-dir-reset').offsetWidth > 0, c.width > 0 && c.right <= r.right]; }"""
    t.show("https://example.org/", downloads_dir="C:\\Users\\me\\Downloads")
    t.p.evaluate("() => openSettings('downloads')")
    t.p.wait_for_timeout(400)
    assert t.p.evaluate(row) == ["Downloads", "C:\\Users\\me\\Downloads", False, True], t.p.evaluate(row)
    if os.environ.get("SHOTS"):
        t.p.screenshot(path=os.environ["SHOTS"] + "/default.png")
    far = "D:\\" + "A rather long folder name\\" * 8 + "Files"
    t.show("https://example.org/", downloads_dir=far, **{"global": {"theme_mode": "light", "search_engines": [{"name": "x", "url": "https://x/?q=%s"}], "active_search_engine": 0,
           "quick_shortcuts": [], "speed_limit_bps": 0, "default_threads": 8, "reader_prefs": {}, "custom_downloads_dir": far}})
    assert t.p.evaluate(row) == ["Files", far, True, True], t.p.evaluate(row)
    if os.environ.get("SHOTS"):
        t.p.screenshot(path=os.environ["SHOTS"] + "/chosen.png")
    t.p.evaluate("() => { document.getElementById('btn-dl-dir').click(); document.getElementById('btn-dl-dir-reset').click(); }")
    assert t.p.evaluate("() => window.__sent.filter((c) => c.includes('DOWNLOAD_DIR'))") == ["CHOOSE_DOWNLOAD_DIR", "RESET_DOWNLOAD_DIR"]


@test
def nothing_a_site_names_runs_in_the_toolbar(b):
    t = Toolbar(b)
    t.p.evaluate("() => { window.__hit = []; window.__x = (n) => window.__hit.push(n); }")
    fields = {}
    for bad in ATTACKS:
        tab = {"id": 1, "title": bad, "url": bad, "favicon": bad, "incognito": False, "pinned": False, "sleeping": False, "playing_audio": True, "muted": False, "group": 1}
        dl = {"id": 7, "url": bad, "file_name": bad, "total_bytes": 10, "downloaded_bytes": 5, "speed_bps": 1, "threads": 8, "category": bad, "supports_ranges": True,
              "referer": bad, "cookie": None, "sha256": bad, "saved_path": bad, "error_message": bad, "segment_map": bad, "scheduled_start_epoch": None, "kind": bad}
        settings = {"theme_mode": "light", "search_engines": [{"name": bad, "query_url": bad}, {"name": "x", "query_url": bad}], "active_search_engine": 0,
                    "quick_shortcuts": [{"title": bad, "url": bad}], "speed_limit_bps": 0, "default_threads": 8, "reader_prefs": bad, "show_favorites_bar": True,
                    "custom_downloads_dir": bad, "dns_provider": "custom", "dns_custom": bad, "on_queue_complete": "NONE", "approved_script_hashes": [bad]}
        state = {
            "tabs": [tab, {**tab, "id": 2, "pinned": True}, {**tab, "id": 3, "group": None}], "active_url": bad, "active_host": bad, "active_site": bad, "global": settings,
            "downloads": [{**dl, "id": n, "status": s} for n, s in enumerate(["DOWNLOADING", "QUEUED", "PAUSED", "COMPLETED", "FAILED", "MUXING", bad])],
            "streams": [{"url": bad, "name": bad, "size_label": bad}], "bookmarks": [{"title": bad, "url": bad, "folder": f, "created_at": 1} for f in (bad, "Favorites", "Other")],
            "history": [{"title": bad, "url": bad, "visited_at": 1}], "userscripts": [{"file_name": bad, "sha256": bad, "match_pattern": bad, "approved": a} for a in (True, False)],
            "filters": {"lists": [{"id": bad, "name": bad, "group": bad, "on": True, "have": False, "included_in": bad}], "auto_update": True, "interval_days": 4, "user_rules": 1,
                        "user_count": 1, "status": bad, "notice": bad, "busy": False},
            "passwords": [{"id": 1, "origin": bad, "username": bad}], "permissions": [{"origin": bad, "kind": bad, "label": bad, "icon": bad, "decision": "allow"}],
            "extensions": [{"id": bad, "name": bad, "enabled": True, "version": bad, "description": bad, "icon": bad, "popup": True, "options": True, "next": bad, "asks": [bad]}],
            "tab_groups": [{"id": 1, "name": bad, "color": bad, "collapsed": False}], "other_windows": [{"key": 2, "title": bad}],
            "import_sources": [{"browser": bad, "profile": bad, "has_bookmarks": True, "has_history": True}], "adblock_status": bad, "menu_note": bad, "downloads_dir": bad, "update_label": bad,
            "update_kind": "available", "ffmpeg_status": bad, "ytdlp_status": bad, "pw_status": bad, "pw_csv_pending": True, "import_status": bad, "ext_notice": bad,
            "peek": {"url": bad, "rect": [10, 10, 100, 100]}, "pw_offer": {"origin": bad, "username": bad, "kind": "New"}, "has_closed_tabs": True,
            "perm_prompt": {"id": 1, "origin": bad, "host": bad, "kind": bad, "label": bad, "icon": bad, "private": False}, "duplicate_alert": {**dl, "status": "COMPLETED"},
        }
        fields[bad] = state
    panels = ["bookmarks", "controls", "downloads", "extensions", "streams", "tabsearch", "find"]
    pages = ["about", "appearance", "blocker", "dns", "downloads", "general", "keys", "passwords", "permissions", "privacy", "scripts", "search", "site", "tabs"]
    touch = """() => { let n = 0;
      for (const e of [...document.querySelectorAll('*')]) {
        for (const h of ['onclick', 'onauxclick', 'oncontextmenu', 'onmouseover', 'onmouseenter', 'onerror', 'ondblclick']) {
          if (typeof e[h] !== 'function') continue;
          n++;
          try { e[h].call(e, new MouseEvent(h.slice(2), { button: h === 'onauxclick' ? 1 : 0, bubbles: true, cancelable: true })); } catch (x) {}
        }
      }
      return n; }"""
    seen = 0
    for bad, state in fields.items():
        for where in [None] + panels + ["s:" + p for p in pages]:
            t.show(state["active_url"], **{k: v for k, v in state.items() if k != "active_url"})
            t.p.evaluate("""(w) => { if (typeof askResolve !== 'undefined' && askResolve) askClose(null);
              if (w && w.startsWith('s:')) openSettings(w.slice(2)); else if (w) { if (activeDrawer !== w) toggleDrawer(w); } }""", where)
            t.p.wait_for_timeout(20)
            strange = t.p.evaluate("() => document.querySelectorAll('img[src=\"x\"], [onmouseover*=\"__x\"], script:not([src]) + script').length")
            hit = t.p.evaluate("() => window.__hit.slice()")
            assert not hit and not strange, (bad, where, "drawn", hit, strange)
            seen += t.p.evaluate(touch)
            hit = t.p.evaluate("() => window.__hit.slice()")
            assert not hit, (bad, where, "clicked", hit)
    assert seen > 2000, seen
    # An icon that is no "data:" picture is refused by the toolbar's own policy; nothing else complains.
    assert not [e for e in t.errors if "img-src data:" not in e], [e for e in t.errors if "img-src data:" not in e][:3]


@test
def a_closed_downloads_panel_is_not_rebuilt_on_every_update(b):
    t = Toolbar(b)
    def item(name, done):
        return {"id": 1, "status": "DOWNLOADING", "category": "Documents", "file_name": name, "url": "https://a.example/f", "downloaded_bytes": done,
                "total_bytes": 100, "speed_bps": 1, "threads": 1, "supports_ranges": False, "segment_map": "", "saved_path": "", "sha256": None}
    t.show("https://a.example/", downloads=[item("old.pdf", 1)])
    t.p.evaluate("""() => { window.__work = 0; new MutationObserver(m => window.__work += m.length)
      .observe(document.getElementById('panel-downloads'), {subtree: true, childList: true, attributes: true, characterData: true}); }""")
    t.show("https://a.example/", downloads=[item("new.pdf", 50)])
    assert t.p.evaluate("window.__work") == 0, "nobody sees the panel, so nothing is drawn in it"
    assert t.p.evaluate("document.getElementById('dl-count').textContent") == "1", "the toolbar button still counts"
    names = "() => [...document.querySelectorAll('#downloads-list .dl-row')].map(r => r.querySelector('.dl-name').textContent)"
    t.p.click("#btn-downloads")
    assert t.p.evaluate(names) == ["new.pdf"], ("opening shows what is true now", t.p.evaluate(names))
    t.show("https://a.example/", downloads=[item("third.pdf", 60)])
    assert t.p.evaluate(names) == ["third.pdf"], ("an open panel follows", t.p.evaluate(names))
    assert not t.errors, t.errors


@test
def an_update_that_changes_nothing_rebuilds_no_list(b):
    t = Toolbar(b)
    t.show("https://a.example/")
    t.p.evaluate("""() => { window.__work = [];
      for (const id of ['engine-logo-btn', 'engine-menu', 'streams-list', 'userscripts-list', 'search-engines-list'])
        new MutationObserver(() => window.__work.push(id)).observe(document.getElementById(id), {subtree: true, childList: true}); }""")
    t.show("https://a.example/")
    assert t.p.evaluate("window.__work") == [], t.p.evaluate("window.__work")
    t.show("https://a.example/", streams=[{"url": "https://a.example/v.mp4", "name": "v.mp4", "size_label": "1 MB"}])
    assert t.p.evaluate("window.__work") == ["streams-list"], t.p.evaluate("window.__work")
    t.show("https://a.example/")
    assert "No direct media" in t.p.evaluate("document.getElementById('streams-list').textContent")
    assert not t.errors, t.errors


if __name__ == "__main__":
    sys.exit(main())
