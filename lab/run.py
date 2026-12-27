import sys; sys.stdout.reconfigure(encoding="utf8",errors="replace")
import json,os,subprocess,time,threading,http.server,urllib.request,glob,ctypes,sqlite3,shutil,traceback,hashlib
import psutil
from PIL import ImageGrab
APP=os.path.join(os.environ['LOCALAPPDATA'],'ShunnoBrowser'); EXE=os.path.abspath('new.exe')
BASE=dict(full_dark_mode=False,block_popups=True,save_passwords=True,auto_update=False,https_only=False,strip_tracking_params=True,auto_archive_hours=0,vertical_tabs=False,peek_links=False,download_takeover=True,search_engines=[dict(name="DuckDuckGo",query_url="https://duckduckgo.com/?q=%s")],active_search_engine=0,quick_shortcuts=[])
ARGS='--remote-debugging-port=9222 --host-resolver-rules="MAP bench.test 127.0.0.1, MAP player.test 127.0.0.1"'
RULES='''bench.test##+js(set-constant, shunnoProbe, true)
player.test##+js(set-constant, shunnoProbe, true)
bench.test##.labbox:has-text(Sponsored)
bench.test##body:style(outline: 3px solid rgb(1, 2, 3) !important)
||player.test^*/ad.js$script,redirect=noopjs
||player.test^*/plain.js$script
||player.test^*/adframe$subdocument
||player.test^*/data.json$xhr,redirect=noopjson
'''
H2=[]; BIG=os.urandom(60<<20); HITS=[]; U='http://bench.test:8088'; V='http://player.test:8088'
P={
 '/probe':f'<title>x</title><script>document.title="early "+(window.shunnoProbe===true);window.got=[];addEventListener("message",e=>got.push(e.data));</script><div class=labbox>Sponsored</div><div class=labbox>News</div><iframe name=f src="{V}/frame"></iframe><iframe name=blocked src="{V}/adframe" width=300 height=120></iframe><script>window.ev=[];for(const u of ["ad.js","plain.js"]){{const s=document.createElement("script");s.src="{V}/"+u;s.onload=()=>ev.push(u+" loaded");s.onerror=()=>ev.push(u+" error");document.head.append(s)}}</script>',
 '/frame':'<script>parent.postMessage("frame early "+(window.shunnoProbe===true),"*")</script>',
 '/adframe':'<h1>AN AD</h1>',
 '/quick':'<title>q</title><script>document.title=(window.shunnoProbe===true)?"yes":"no"</script>',
 '/pop':f'<title>pop</title><script>window.msgs=[];addEventListener("message",e=>msgs.push(e.data));window.auto=window.open("{U}/w?auto")===null</script><button id=b style="width:300px;height:80px" onclick="window.w=window.open(\'{U}/child\')">open</button>',
 '/child':'<title>child</title><script>window.hasOpener=!!opener;if(opener){opener.postMessage("hello from child","*")}setTimeout(()=>close(),3500)</script>child',
 '/dl':'<title>dl</title><script>document.cookie="sid=1;path=/"</script><a id=a href="/file/one?t=1" style="display:block;height:60px">get</a>',
 '/links':f'<title>links</title><a id=a href="{U}/w?mid" style="display:block;height:60px">middle</a><a id=c href="{U}/w?ctrl" style="display:block;height:60px">ctrl</a><a id=t target=_blank href="{U}/w?front" style="display:block;height:60px">plain</a>',
 '/one':'<title>one</title><script>window.mark=1;History.prototype.back=()=>{};history.back=()=>{}</script>one',
 '/two':'<title>two</title><script>window.mark=1;History.prototype.back=()=>{window.stolen=1};history.back=()=>{window.stolen=1}</script>two',
}
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def do_GET(s):
        HITS.append((s.headers.get('Host','').split(':')[0]+s.path,time.time())); k=s.path.split('?')[0]
        if s.path.startswith('/file'):
            H2.append(dict(path=s.path,range=s.headers.get('Range'),cookie=s.headers.get('Cookie'),referer=s.headers.get('Referer')))
            if 'sid=1' not in (s.headers.get('Cookie') or ''): s.send_response(403); s.send_header('Content-Length','0'); s.end_headers(); return
            a,e=0,len(BIG)-1; r=s.headers.get('Range')
            if r: x=r.split('=')[1].split('-'); a=int(x[0]); e=int(x[1]) if x[1] else e; s.send_response(206); s.send_header('Content-Range',f'bytes {a}-{e}/{len(BIG)}')
            else: s.send_response(200)
            s.send_header('Accept-Ranges','bytes'); s.send_header('Content-Type','application/octet-stream'); s.send_header('Content-Disposition','attachment; filename="big file.bin"'); s.send_header('ETag','"v1"'); s.send_header('Content-Length',str(e-a+1)); s.end_headers()
            for k in range(a,e+1,1<<18): s.wfile.write(BIG[k:min(e+1,k+(1<<18))])
            return
        if s.path.startswith('/hls/'):
            try: b=open('hls/'+s.path[5:].split('?')[0],'rb').read()
            except Exception: s.send_response(404); s.send_header('Content-Length','0'); s.end_headers(); return
            s.send_response(200); s.send_header('Content-Type','application/vnd.apple.mpegurl' if '.m3u8' in s.path else 'video/mp2t'); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b); return
        if 'slow' in s.path: time.sleep(.3)
        import re; w=re.search(r'&d(\d+)',s.path)
        if w: time.sleep(int(w.group(1))/1000)
        b=P.get(k); ct='text/html'
        if b is None: b=('<title>page '+s.path+'</title><h1>'+s.path+'</h1>') if k=='/w' else 'x'; 
        if k.endswith('.js'): b='window.realAd=1;'; ct='application/javascript'
        b=b.encode(); s.send_response(200); s.send_header('Content-Type',ct); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def log_message(s,*a): pass
class S(http.server.ThreadingHTTPServer): daemon_threads=True; request_queue_size=128; handle_error=lambda s,*a:None
threading.Thread(target=S(('127.0.0.1',8088),H).serve_forever,daemon=True).start()
open(r'C:\Windows\System32\drivers\etc\hosts','a').write('\n127.0.0.1 bench.test\n127.0.0.1 player.test\n')
def kill():
    for n in('new.exe','msedgewebview2.exe'): subprocess.run(['taskkill','/F','/T','/IM',n],capture_output=True)
    time.sleep(3)
def wait(port=9222,t=60):
    for i in range(t):
        try: urllib.request.urlopen(f'http://127.0.0.1:{port}/json/version',timeout=2); time.sleep(2.5); return
        except Exception: time.sleep(1)
    raise RuntimeError('no port')
def start(session=None,clean=True):
    kill(); os.makedirs(APP,exist_ok=True); json.dump(BASE,open(APP+'/global_settings.json','w')); os.makedirs(APP+'/filters',exist_ok=True); open(APP+'/filters/user.txt','w').write(RULES)
    if session is not None: json.dump(session,open(APP+'/session.json','w'))
    subprocess.Popen([EXE],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); wait()
import websocket
def targets():
    try: return json.load(urllib.request.urlopen('http://127.0.0.1:9222/json/list',timeout=5))
    except Exception: return []
class T:
    """One page, spoken to only while a question is asked: no debugger stays attached."""
    def __init__(s,t): s.t=t; s.url=t['url']
    def send(s,*calls,t=10):
        w=websocket.create_connection(s.t['webSocketDebuggerUrl'],timeout=t,suppress_origin=True); out=None
        try:
            for n,(m,a) in enumerate(calls,1):
                w.send(json.dumps(dict(id=n,method=m,params=a)))
                while True:
                    r=json.loads(w.recv())
                    if r.get('id')==n: out=r; break
        finally: w.close()
        if 'error' in out: raise RuntimeError(out['error']['message'])
        return out['result']
    def evaluate(s,x,a=None):
        if a is not None: x=f'({x})({json.dumps(a)})'
        r=s.send(('Runtime.evaluate',dict(expression=x,returnByValue=True,awaitPromise=True)))
        if 'exceptionDetails' in r: raise RuntimeError(r['exceptionDetails'].get('exception',{}).get('description','?')[:200])
        return r['result'].get('value')
    def title(s): return s.evaluate('document.title')
    def click(s,sel,button='left',mod=0):
        x,y=s.evaluate('(q=>{const r=document.querySelector(q).getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]})('+json.dumps(sel)+')')
        m=dict(x=x,y=y,button=button,clickCount=1,modifiers=mod); s.send(('Input.dispatchMouseEvent',dict(m,type='mousePressed')),('Input.dispatchMouseEvent',dict(m,type='mouseReleased')))
def allpages(b=None): return [T(t) for t in targets() if t['type'] in('page','iframe','webview')]
def bar_of(b=None,t=20):
    for _ in range(t*2):
        for q in allpages():
            if q.url.startswith('http'): continue
            try:
                if q.evaluate('typeof window.renderChromeState==="function"&&!!lastState'): return q
            except Exception: pass
        time.sleep(.5)
def page(b,part): return next((q for q in allpages() if part in q.url),None)
def cmd(bar,c): bar.evaluate('c=>send(c)',c)
def tabs(bar): return bar.evaluate('lastState.tabs.map((t,i)=>[t.title.slice(0,30),t.url.slice(0,50),i===lastState.active_tab])')
def shot(n): ImageGrab.grab().save(f'out/{n}.png')
def log(): 
    try: return open(APP+'/crash.log',encoding='utf8').read().strip().split('\n')
    except Exception as e: return [repr(e)]
def sect(n): print('\n#### '+n,flush=True)
def go(f):
    try: f()
    except Exception: print('   EXCEPTION',traceback.format_exc()[-900:])
ENV={}
def connect(p): return None,bar_of()
def nav(b,bar,u,part=None,t=15):
    cmd(bar,'NAV:'+u)
    for _ in range(t*4):
        q=page(b,part or u[7:])
        if q:
            try:
                if q.evaluate('document.readyState')=='complete': return q
            except Exception: pass
        time.sleep(.25)
p=None
if True:
    sect('start, toolbar, lazy tabs')
    S3=[dict(title='First',url=U+'/w?1'),dict(title='Second saved title',url=U+'/w?2',pinned=True),dict(title='Third',url=U+'/w?3')]
    t0=time.time(); start(S3); b,bar=connect(p); print('toolbar up',bar is not None,'after',round(time.time()-t0,1)); print('tabs',tabs(bar)); print('asked for by the pages so far',[h[0] for h in HITS]); print('pinned',bar.evaluate('lastState.tabs.map(t=>t.pinned)'))
    print('toolbar address',bar.evaluate('location.href').split(',')[0][:40],'insecure mark',bar.evaluate('[lastState.insecure,document.getElementById("not-secure").offsetWidth>0,document.getElementById("url-view").textContent,lastState.active_site]'))
    cmd(bar,'SWITCH_TAB:1'); time.sleep(3); print('after a switch',tabs(bar),[h[0] for h in HITS]); shot('start')
    for i in range(90):
        if glob.glob(APP+'/filters/engine-*'): break
        time.sleep(1)
    print('lists',bar.evaluate('[lastState.adblock_status,lastState.filters.user_count||lastState.filters.user_rules]'),i,'s')
    def f():
        sect('rules in page and frame, stand-ins, blocked frame')
        q=nav(b,bar,U+'/probe'); time.sleep(3); print('title',q.title(),'| frame',q.evaluate('got'),'| scripts',q.evaluate('ev'),'| real ad ran',q.evaluate('!!window.realAd'))
        print('boxes',q.evaluate('[...document.querySelectorAll(".labbox")].map(e=>[e.textContent,getComputedStyle(e).display])'),'outline',q.evaluate('getComputedStyle(document.body).outline')); shot('probe')
        print('   blocked frame',q.evaluate('(()=>{try{const d=document.querySelector("[name=blocked]").contentDocument;return d?["same origin",d.URL,d.body&&d.body.innerText]:"another origin"}catch(e){return String(e)}})()'))
        for fr in allpages():
            if 'player.test' in fr.url or 'chrome-error' in fr.url:
                try: print('   frame',fr.t['type'],fr.url[:60],'|',repr(fr.evaluate('document.body?document.body.innerText.slice(0,80):null')))
                except Exception as e: print('   frame',fr.url[:60],str(e)[:80])
        for v in('fast','slow'):
            r=[]
            for i in range(6):
                q.evaluate("""([v,n])=>{window.got=[];const f=document.createElement('iframe');f.src=n+'/frame?'+v+Math.random();document.body.append(f)}""",[v,V]); time.sleep(1.2); r+=q.evaluate('got')
            print('   frames added later,',v,r)
        nav(b,bar,U+'/w?between'); 
        q=nav(b,bar,U+'/probe?slowframe'); 
        r=[]
        for i in range(6):
            cmd(bar,'NAV:about:blank' if False else 'NAV:'+U+f'/w?b{i}'); time.sleep(1.2); q=nav(b,bar,U+f'/probe?{i}'); time.sleep(1.5); r+=q.evaluate('got')
        print('   first frame of each new page',r)
        print('   fetch of a replaced file',q.evaluate("""fetch('%s/data.json').then(r=>r.text().then(t=>[r.status,t])).catch(e=>String(e))"""%V))
        yes=no=0; ms=[]
        for i in range(40):
            cmd(bar,'NAV:'+(U if i%2 else V)+f'/quick?{i}')
            for _ in range(60):
                time.sleep(.05); q=page(b,f'/quick?{i}')
                try: t=q.title() if q else ''
                except Exception: t=''
                if t in('yes','no'): break
            yes+=t=='yes'; no+=t!='yes'
            try: ms.append(round(q.evaluate("(()=>{const n=performance.getEntriesByType('navigation')[0];return n.responseStart-n.startTime})()"),1))
            except Exception: pass
        ms.sort(); print('   first visit to a site, start to first byte: middle',ms[len(ms)//2],'ms, slowest',ms[-3:])
        ms=[]
        for i in range(20):
            cmd(bar,'NAV:'+U+f'/quick?again{i}'); time.sleep(.5); q=page(b,f'/quick?again{i}')
            try: ms.append(round(q.evaluate("(()=>{const n=performance.getEntriesByType('navigation')[0];return n.responseStart-n.startTime})()"),1))
            except Exception: pass
        ms.sort(); print('   next page of the same site: middle',ms[len(ms)//2],'ms, slowest',ms[-3:])
        print('scriptlet there before the first script of the page:',yes,'of',yes+no,'(opened by Shunno, site changes each time)')
        def until(part,t=60):
            for _ in range(t):
                time.sleep(.05); q=page(b,part)
                try: x=q.title() if q else ''
                except Exception: x=''
                if x in('yes','no'): return x,q
            return '?',None
        cmd(bar,'NAV:'+U+'/quick?start'); x,q=until('quick?start')
        for how in('link','script'):
            for wait in('0','60','150'):
                r=[]
                for i in range(12):
                    k=f'{how}{wait}_{i}'; to=(V if i%2==0 else U)+f'/quick?{k}&d{wait}'
                    if how=='link':
                        q.evaluate('u=>{document.body.innerHTML="<a id=L style=\\"display:block;width:300px;height:80px\\">go</a>";document.getElementById("L").href=u}',to)
                        x0,y0=100,40; m=dict(x=x0,y=y0,button='left',clickCount=1); q.send(('Input.dispatchMouseEvent',dict(m,type='mousePressed'))); time.sleep(.09)
                        q.send(('Input.dispatchMouseEvent',dict(m,type='mouseReleased')))
                    else: q.evaluate('u=>{setTimeout(()=>location.href=u,10)}',to)
                    x,q2=until('quick?'+k); r.append(x)
                    q=q2 or page(b,'/quick')
                print('   to another site by',how,', server answers after',wait,'ms:',r.count('yes'),'of',len(r))
    go(f)
    def f():
        sect('pop-ups')
        q=nav(b,bar,U+'/pop'); time.sleep(2); print('opened without a click: refused',q.evaluate('auto'),'| asks',bar.evaluate('lastState.perm_prompt'),'| tabs',len(tabs(bar))); shot('popup_ask')
        q.click('#b'); time.sleep(2); c=page(b,'/child'); print('by a click:',tabs(bar),'| child has opener',c and c.evaluate('window.hasOpener'),'| opener got',q.evaluate('msgs'),'| window object',q.evaluate('!!window.w&&!w.closed'))
        time.sleep(4); print('closed itself:',tabs(bar),'| w.closed',q.evaluate('w.closed'))
        pr=bar.evaluate('lastState.perm_prompt')
        if pr: 
            cmd(bar,f"PERM_DECIDE:{pr.get('id')}|allow"); time.sleep(3); print('allowed:',tabs(bar)); 
        print('page scripts in a pop-up:',[ (x.url[:40],x.evaluate('typeof chrome.webview')) for x in allpages(b) if 'w?auto' in x.url])
    go(f)
    def f():
        sect('links behind the page')
        q=nav(b,bar,U+'/links'); q.click('#a','middle'); time.sleep(2); print('middle button',tabs(bar)[-2:],'front',[t[0] for t in tabs(bar) if t[2]])
        q=page(b,'/links'); q.click('#c','left',2); time.sleep(2); print('Ctrl+click',tabs(bar)[-2:],'front',[t[0] for t in tabs(bar) if t[2]])
        q=page(b,'/links'); q.click('#t'); time.sleep(2); print('plain click',tabs(bar)[-2:],'front',[t[0] for t in tabs(bar) if t[2]])
        while len(tabs(bar))>4: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
    go(f)
    def f():
        sect('YouTube in the real browser')
        q=nav(b,bar,'https://www.youtube.com/','youtube.com',20); time.sleep(6); q=page(b,'youtube.com'); print('home',q.title(),q.url[:60]); 
        q.evaluate("(()=>{const a=document.createElement('a');a.href='/watch?v=aqz-KE-bpKQ';document.body.append(a);a.click()})()"); time.sleep(3); 
        for i in range(2):
            time.sleep(5); q=page(b,'youtube.com')
            r=q.evaluate("""(()=>{const v=document.querySelector('video'),e=document.querySelector('ytd-enforcement-message-view-model');return [location.pathname+location.search,v?[Math.round(v.currentTime*10)/10,v.paused,v.readyState]:null,'wall',!!(e&&e.offsetParent),'error',(document.querySelector('.ytp-error')||{}).innerText||'', 'ad',!!document.querySelector('.ad-showing')]})()""")
            print('   ',i*5+8,'s',r)
        shot('youtube')
        print('blocked in this session',bar.evaluate('lastState.blocked_count'))
    go(f)
    def f():
        sect('Back, Forward, Reload against a page that replaces them; F5 in the toolbar')
        nav(b,bar,U+'/one'); q=nav(b,bar,U+'/two') or page(b,'/two'); cmd(bar,'BACK'); time.sleep(2); print('back',[t for t in tabs(bar) if t[2]]); cmd(bar,'FORWARD'); time.sleep(2); print('forward',[t for t in tabs(bar) if t[2]])
        q=page(b,'/two'); q.evaluate('window.mark=7'); cmd(bar,'RELOAD'); time.sleep(2); print('reloaded',page(b,'/two').evaluate('window.mark'))
        page(b,'/two').evaluate('window.mark=9'); bar.evaluate('window.__same=1'); bar.click('#url-input'); time.sleep(.5)
        h=ctypes.windll.user32.FindWindowW(None,None); 
        for k in(0x74,): ctypes.windll.user32.keybd_event(k,0,0,0); time.sleep(.05); ctypes.windll.user32.keybd_event(k,0,2,0)
        time.sleep(2); print('F5 with the caret in the address: toolbar still the same page',bar.evaluate('window.__same===1'),'| page reloaded',page(b,'/two').evaluate('window.mark')==1)
    go(f)
    def f():
        sect('Clear History')
        db=glob.glob(APP+'/**/EBWebView/Default/History',recursive=True)[0]
        def count():
            shutil.copy(db,'h.db'); c=sqlite3.connect('h.db'); n=c.execute('select count(*) from urls').fetchone()[0]; c.close(); return n
        time.sleep(12); print('engine list before',count(),'shunno',bar.evaluate('lastState.history.length')); cmd(bar,'CLEAR_HISTORY'); time.sleep(12); print('after',count(),'shunno',bar.evaluate('lastState.history.length'))
    go(f)
    def f():
        sect('cookies and cache')
        q=nav(b,bar,U+'/w?cookie'); q.evaluate("document.cookie='a=1;max-age=9999';localStorage.x=1"); print('before',q.evaluate('[document.cookie,localStorage.x]')); cmd(bar,'CLEAR_ALL_SITE_DATA'); time.sleep(4); q=nav(b,bar,U+'/w?cookie2'); print('after',q.evaluate('[document.cookie,localStorage.x||null]'))
    go(f)
    def f():
        sect('certificate')
        q=nav(b,bar,'https://expired.badssl.com/','badssl',10); time.sleep(4); 
        for x in allpages(b): print('   ',x.url[:60])
        g=page(b,'badssl') or page(b,'chrome-error'); 
        try: g.evaluate('document.getElementById("details-button").click()'); time.sleep(.5); g.evaluate('document.getElementById("proceed-link").click()')
        except Exception as e: print('   ',str(e)[:100])
        time.sleep(5); print('after going on',bar.evaluate('[lastState.active_url,lastState.insecure,document.getElementById("not-secure").offsetWidth>0]')); shot('cert')
        nav(b,bar,'https://example.com/'); time.sleep(2); print('good site',bar.evaluate('[lastState.active_url,lastState.insecure]'))
    go(f)
    def f():
        sect('a page crashes, the toolbar crashes')
        q=nav(b,bar,U+'/w?crash'); 
        try: q.send(('Page.crash',{}),t=3)
        except Exception as e: print('   ',str(e)[:80])
        time.sleep(3); print('log',log()[-3:]); cmd(bar,'RELOAD'); time.sleep(3); print('hits',[h[0] for h in HITS if 'crash' in h[0]])
        try: bar.send(('Page.crash',{}),t=3)
        except Exception as e: print('   ',str(e)[:80])
        time.sleep(4); print('log',log()[-3:]); shot('toolbar_back')
    go(f)
    def f():
        global b,bar
        b,bar=connect(p); print('toolbar again',bar is not None,tabs(bar) if bar else None)
    go(f)
    def f():
        global b,bar
        sect('the tabs are saved while Shunno runs; the whole engine ends')
        nav(b,bar,U+'/w?kept'); time.sleep(70); print('session.json',[ (t['title'],t['url'][:50],t.get('pinned')) for t in json.load(open(APP+'/session.json'))])
        me=[q for q in psutil.process_iter(['name','pid']) if q.info['name']=='new.exe']; print('shunno',[q.pid for q in me])
        root=[q for q in psutil.process_iter(['name','pid','cmdline']) if q.info['name']=='msedgewebview2.exe' and not any('--type=' in a for a in q.info['cmdline'] or [])]; print('engine main processes',len(root))
        for q in root: q.kill()
        t0=time.time()
        for _ in range(4):
            time.sleep(4); print('   ',round(time.time()-t0),'s:',[(q.pid,(q.info['cmdline'] or [])[1:]) for q in psutil.process_iter(['name','pid','cmdline']) if q.info['name']=='new.exe'],'engine processes',len([1 for q in psutil.process_iter(['name']) if q.info['name']=='msedgewebview2.exe']),'| log',log()[-3:])
        shot('engine_gone'); wait(); me2=[q for q in psutil.process_iter(['name','pid','cmdline']) if q.info['name']=='new.exe']; print('new shunno',[(q.pid,q.info['cmdline'][1:]) for q in me2],'after',round(time.time()-t0,1)); print('log',log()[-4:])
        b,bar=connect(p); time.sleep(3); print('tabs back',tabs(bar),'loaded',[h[0] for h in HITS][-2:]); print('told',bar.evaluate('document.getElementById("ask-card")?document.getElementById("ask-card").innerText.slice(0,200):null')); shot('after_crash')
        for n in(2,3):
            print('--- killed again, within a minute:',n)
            for q in [q for q in psutil.process_iter(['name','pid','cmdline']) if q.info['name']=='msedgewebview2.exe' and not any('--type=' in a for a in q.info['cmdline'] or [])]: q.kill()
            time.sleep(12); print('   ',[(q.info['cmdline'] or [])[1:] for q in psutil.process_iter(['name','pid','cmdline']) if q.info['name']=='new.exe'],'log',log()[-1:]); shot(f'killed{n}')
            bar=bar_of(t=8); print('   tabs',tabs(bar) if bar else None)
        kill(); start(None); bar=bar_of(); print('started by hand:',tabs(bar) if bar else None)
    go(f)
    def f():
        sect('tools')
        cmd(bar,'INSTALL_YTDLP'); cmd(bar,'INSTALL_FFMPEG')
        for i in range(150):
            time.sleep(2); s=bar.evaluate('[lastState.ytdlp_status,lastState.ffmpeg_status]')
            if all(x in('Installed!','Ready') or x.startswith('Failed') for x in s): break
        print(s); x=APP+'/bin/ffmpeg.exe'; print(repr(subprocess.run([x,'-version'],capture_output=True,text=True).stdout.split('\n')[0]))
        print('yt-dlp is the published file',hashlib.sha256(open(APP+'/bin/yt-dlp.exe','rb').read()).hexdigest() in urllib.request.urlopen('https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS').read().decode())
    go(f)
    def f():
        sect('downloads')
        q=nav(b,bar,U+'/dl'); time.sleep(1); q.click('#a')
        for i in range(40):
            time.sleep(1); d=bar.evaluate('lastState.downloads.map(d=>[d.file_name,d.status,d.downloaded_bytes,d.total_bytes,d.threads,d.sha256&&d.sha256.slice(0,12),d.error_message,d.saved_path])')
            if d and d[0][1] in('COMPLETED','FAILED'): break
        print(i,'s',d); print('right content',bool(d) and bool(d[0][7]) and os.path.exists(d[0][7]) and hashlib.sha256(open(d[0][7],'rb').read()).digest()==hashlib.sha256(BIG).digest())
        print('requests',len(H2),'with ranges',len([1 for h in H2 if h['range']]),'cookie',{h['cookie'] for h in H2},'referer',{h['referer'] for h in H2})
        os.makedirs('hls',exist_ok=True); r=subprocess.run([APP+'/bin/ffmpeg.exe','-y','-f','lavfi','-i','testsrc=duration=12:size=640x360:rate=25','-f','lavfi','-i','sine=duration=12','-c:v','libx264','-preset','ultrafast','-c:a','aac','-hls_time','3','-hls_list_size','0','hls/out.m3u8'],capture_output=True,text=True); print('made',os.listdir('hls'))
        cmd(bar,'ENQUEUE_DL:4|'+U+'/hls/out.m3u8')
        for i in range(40):
            time.sleep(1); d=[x for x in bar.evaluate('lastState.downloads.map(d=>[d.file_name,d.status,d.kind,d.error_message,d.saved_path])') if 'big file' not in x[0]]
            if d and d[0][1] in('COMPLETED','FAILED'): break
        print('stream',i,'s',d,'bytes',os.path.getsize(d[0][4]) if d and d[0][4] and os.path.exists(d[0][4]) else None); shot('downloads')
    go(f)
    kill()
    def f():
        sect('start and memory with 8 tabs of the last session: published v2.54.0 and this one')
        urllib.request.urlretrieve('https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe','old.exe'); print('EXE size',os.path.getsize('old.exe'),os.path.getsize('new.exe'))
        W=['https://en.wikipedia.org/wiki/Bangladesh','https://www.bbc.com/news','https://www.theguardian.com/international','https://github.com/servo/servo','https://developer.mozilla.org/en-US/docs/Web/JavaScript','https://docs.python.org/3/library/asyncio.html','https://news.ycombinator.com/']
        for turn in range(3):
            for exe in('old.exe','new.exe'):
                kill(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); time.sleep(4)
                key=f'front{turn}{exe[:3]}'; json.dump([dict(title='f',url=U+'/w?'+key)]+[dict(title='t',url=u) for u in W],open(APP+'/session.json','w'))
                t0=time.time(); subprocess.Popen([os.path.abspath(exe)]); t1=None
                while time.time()-t0<30 and not t1:
                    t1=next((h[1] for h in HITS if key in h[0]),None); time.sleep(.01)
                time.sleep(max(0,30-(time.time()-t0)))
                ps=[q for q in psutil.process_iter(['name']) if q.info['name'] in(exe,'msedgewebview2.exe')]; cpu=mem=0
                for q in ps:
                    try: c=q.cpu_times(); cpu+=c.user+c.system; mem+=q.memory_full_info().uss
                    except Exception: pass
                print('  ',exe,'front page asked for after',round(t1-t0,2) if t1 else None,'s | after 30 s: processor',round(cpu,1),'s, memory',round(mem/1048576),'MB,',len(ps),'processes')
    go(f)
    kill()
