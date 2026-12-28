import sys; sys.stdout.reconfigure(encoding="utf8",errors="replace")
import json,os,subprocess,time,threading,http.server,urllib.request,glob,ctypes,sqlite3,shutil,traceback,hashlib
import psutil
from PIL import ImageGrab
APP=os.path.join(os.environ['LOCALAPPDATA'],'ShunnoBrowser'); EXE=os.path.abspath('new.exe')
BASE=dict(full_dark_mode=False,block_popups=True,save_passwords=True,auto_update=False,https_only=False,strip_tracking_params=True,auto_archive_hours=0,vertical_tabs=False,peek_links=False,download_takeover=True,search_engines=[dict(name="DuckDuckGo",query_url="https://duckduckgo.com/?q=%s")],active_search_engine=0,quick_shortcuts=[])
ARGS='--remote-debugging-port=9222 --host-resolver-rules="MAP bench.test 127.0.0.1, MAP player.test 127.0.0.1, MAP old.test 127.0.0.1"'
RULES='''bench.test##+js(set-constant, shunnoProbe, true)
player.test##+js(set-constant, shunnoProbe, true)
bench.test##.labbox:has-text(Sponsored)
bench.test##body:style(outline: 3px solid rgb(1, 2, 3) !important)
||player.test^*/ad.js$script,redirect=noopjs
||player.test^*/plain.js$script
||player.test^*/adframe$subdocument
||player.test^*/data.json$xhr,redirect=noopjson
||bench.test^*/stream$xhr,removeparam=ads
||bench.test^*/csp$csp=script-src 'self' 'unsafe-inline'
player.test##.frame-ad
##.generic-ad
'''
UPD={}; H2=[]; BIG=os.urandom(60<<20); HITS=[]; U='http://bench.test:8088'; V='http://player.test:8088'
P={
 '/probe':f'<title>x</title><script>document.title="early "+(window.shunnoProbe===true);window.got=[];addEventListener("message",e=>got.push(e.data));</script><div class=labbox>Sponsored</div><div class=labbox>News</div><iframe name=f src="{V}/frame"></iframe><iframe name=blocked src="{V}/adframe" width=300 height=120></iframe><script>window.ev=[];for(const u of ["ad.js","plain.js"]){{const s=document.createElement("script");s.src="{V}/"+u;s.onload=()=>ev.push(u+" loaded");s.onerror=()=>ev.push(u+" error");document.head.append(s)}}</script>',
 '/frame':'<script>parent.postMessage("frame early "+(window.shunnoProbe===true),"*")</script>',
 '/adframe':'<h1>AN AD</h1>',
 '/drag':'<title>drag</title><body style="margin:0"><div id=d style="height:400px;background:#a42;app-region:drag">drag me</div>',
 '/size':'<title>size</title><style>body{margin:0;background:#264}</style><script>const r=()=>fetch("/report?"+location.search.slice(1)+"_"+innerWidth+"x"+innerHeight);addEventListener("resize",r);r()</script><h1 style="color:#fff">a page as wide as the window',
 '/streams':'<title>streams</title><script>window.r=[];(async()=>{for(const u of ["/live/stream?x=1&ads=5&y=%20","/live/stream?x=2"]){const a=await fetch(u);r.push([a.status,a.url,(await a.text()).length])}const a=await fetch("/live/stream?ads=9&p=1",{method:"POST",body:"hello"});r.push(await a.json())})()</script>',
 '/csp':f'<!doctype html><html><head><title>csp</title><script>window.got=[];document.addEventListener("securitypolicyviolation",e=>got.push(e.violatedDirective+" "+e.blockedURI))</script><script src="{V}/x.js"></script><script src="/x.js?own"></script></head><body><script>window.inline=1</script></body></html>',
 '/hides':f'<title>hides</title><iframe name=f src="{V}/adpage" width=500 height=300></iframe>',
 '/adpage':'<title>f</title><div class=frame-ad>AD</div><div class=generic-ad>AD</div><div class=fine>fine</div><script>addEventListener("load",()=>0);setTimeout(()=>{},0);window.seen=()=>[...document.querySelectorAll("div")].map(e=>[e.className,e.offsetHeight>0])</script>',
 '/quick':'<title>q</title><script>document.title=(window.shunnoProbe===true)?"yes":"no"</script>',
 '/pop':f'<title>pop</title><script>window.msgs=[];addEventListener("message",e=>msgs.push(e.data));window.auto=window.open("{U}/w?auto")===null</script><button id=b style="width:300px;height:80px" onclick="window.w=window.open(\'{U}/child\')">open</button>',
 '/child':'<title>child</title><script>window.hasOpener=!!opener;if(opener){opener.postMessage("hello from child","*")}setTimeout(()=>close(),3500)</script>child',
 '/dl':'<title>dl</title><script>document.cookie="sid=1;path=/"</script><a id=a href="/file/one?t=1" style="display:block;height:60px">get</a>',
 '/links':f'<title>links</title><a id=a href="{U}/w?mid" style="display:block;height:60px">middle</a><a id=c href="{U}/w?ctrl" style="display:block;height:60px">ctrl</a><a id=t target=_blank href="{U}/w?front" style="display:block;height:60px">plain</a>',
 '/writes':f'<title>writes</title><button id=b style="width:300px;height:80px" onclick="window.w=window.open(\'{U}/hang?pop\')">open</button>',
 '/takes':f'<title>takes</title><button id=b style="width:300px;height:80px" onclick="window.w=window.open(\'{U}/w?shown\')">open</button>',
 '/hanglink':f'<title>hanglink</title><a id=a href="{U}/hang?link" style="display:block;height:60px">go</a>',
 '/leave':'<title>leave</title><script>addEventListener("beforeunload",e=>{e.preventDefault();e.returnValue="x"})</script><button id=b style="width:300px;height:80px">x</button>',
 '/made':'<title>made</title><script>const mk=(t,x)=>URL.createObjectURL(new Blob([x],{type:t}));const PDF="%PDF-1.4\\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj 2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj 3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\\ntrailer<</Root 1 0 R>>";const q=location.search;if(q.includes("same"))setTimeout(()=>location.href=mk("text/html","<title>blob page</title><h1>made here</h1>"),1500);if(q.includes("pdf"))setTimeout(()=>location.href=mk("application/pdf",PDF),1500)</script><button id=b style="width:300px;height:80px" onclick="window.open(mk(\'text/html\',\'<title>blob window</title><h1>made here</h1>\'))">open</button>',
 '/fs':'<title>fs</title><style>#v{width:200px;height:100px;background:#264;color:#fff}</style><button id=b style="width:300px;height:80px" onclick="document.getElementById(\'v\').requestFullscreen()">full</button><div id=v>video</div><script>window.log=[];document.addEventListener("fullscreenchange",()=>log.push(!!document.fullscreenElement));addEventListener("click",()=>{if(location.search.includes("report"))setTimeout(()=>fetch("/report?"+[innerWidth,innerHeight,screen.width,screen.height,!!document.fullscreenElement].join("_")),1500)})</script>',
 '/up':'<title>up</title><input type=file id=f multiple style="display:block;width:400px;height:80px"><script>window.got=[];window.sent=[];f.onchange=async()=>{for(const x of f.files){got.push([x.name,x.size]);const r=await fetch("/post",{method:"POST",body:x});sent.push(await r.text())}};f.oncancel=()=>got.push("cancel")</script>',
 '/article':'<title>The river</title><style>.advert{width:300px;height:60px;background:#fc0}</style><div class=advert id=ad1>BUY</div><article><h1>The river</h1>'+''.join(f'<p>Paragraph {i}. The river runs past the town and the people of the town sit by the river in the evening, when the light is low and the boats come home. '+'It is a long and quiet story about water, stones and time. '*6+'</p>' for i in range(14))+'</article>',
 '/geo':'<title>geo</title><button id=b style="width:300px;height:80px" onclick="navigator.geolocation.getCurrentPosition(p=>window.r=\'got\',e=>window.r=\'no \'+e.code)">where</button>',
 '/long':'<title>long</title><div style="height:9000px">top</div><input id=i>',
 '/set':'<title>set</title><script>document.cookie="who=me;path=/";localStorage.x="1"</script>',
 '/scheme':'<title>scheme</title><meta name="color-scheme" content="dark"><p>hello',
 '/own':'<title>own</title><body style="background:#104010;color:#fff">hello',
 '/writes2':f'<title>writes2</title><button id=b style="width:300px;height:80px" onclick="window.w=window.open();w.document.write(\'<title>w</title><p>written\')">open</button>',
 '/login':'<title>login</title><form action="/w"><input name=u id=u autocomplete=username><input name=p id=p type=password><button id=b style="width:200px;height:60px">Sign in</button></form>',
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
            for k in range(a,e+1,1<<18):
                if 'drip' in s.path and not UPD.get('fast'): time.sleep(.45)
                s.wfile.write(BIG[k:min(e+1,k+(1<<18))])
            return
        if k in UPD or k=='/latest.json':
            b=UPD.get(k); s.send_response(200 if b is not None else 404); s.send_header('Content-Length',str(len(b or b''))); s.end_headers(); s.wfile.write(b or b''); return
        if s.path.startswith('/hls/'):
            try: b=open('hls/'+s.path[5:].split('?')[0],'rb').read()
            except Exception: s.send_response(404); s.send_header('Content-Length','0'); s.end_headers(); return
            s.send_response(200); s.send_header('Content-Type','application/vnd.apple.mpegurl' if '.m3u8' in s.path else 'video/mp2t'); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b); return
        if 'slow' in s.path: time.sleep(.3)
        if k=='/hang': time.sleep(25)
        if k in('/halves','/late'):
            a=b'<title>half</title><p>first half'+b' '*3000; e=b'<p>second half'; s.send_response(200); s.send_header('Content-Type','text/html'); s.send_header('Content-Length',str(len(a)+len(e))); s.end_headers(); s.wfile.flush()
            if k=='/late': time.sleep(2.5)
            s.wfile.write(a); s.wfile.flush(); time.sleep(3 if k=='/halves' else 0); s.wfile.write(e); return
        import re; w=re.search(r'&d(\d+)',s.path)
        if w: time.sleep(int(w.group(1))/1000)
        b=P.get(k); ct='text/html'
        if b is None: b=('<title>page '+s.path+'</title><h1>'+s.path+'</h1>') if k=='/w' else 'x'; 
        if k.endswith('.js'): b='window.realAd=1;'; ct='application/javascript'
        if k.endswith('.txt'): b='plain text '*40; ct='text/plain'
        b=b.encode(); s.send_response(200); s.send_header('Content-Type',ct); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def do_POST(s):
        n=int(s.headers.get('Content-Length') or 0); h=hashlib.sha256(); left=n
        while left>0:
            c=s.rfile.read(min(1<<20,left))
            if not c: break
            h.update(c); left-=len(c)
        b=json.dumps([n-left,h.hexdigest()[:16]]).encode(); s.send_response(200); s.send_header('Content-Type','application/json'); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def log_message(s,*a): pass
class S(http.server.ThreadingHTTPServer): daemon_threads=True; request_queue_size=128; handle_error=lambda s,*a:None
threading.Thread(target=S(('127.0.0.1',8088),H).serve_forever,daemon=True).start()
for n in('W3SVC','http'): subprocess.run(['net','stop',n,'/y'],capture_output=True)
try: threading.Thread(target=S(('127.0.0.1',80),H).serve_forever,daemon=True).start(); P80=True
except Exception as e: P80=False; print('port 80',e)
open(r'C:\Windows\System32\drivers\etc\hosts','a').write('\n127.0.0.1 bench.test\n127.0.0.1 player.test\n127.0.0.1 old.test\n')
def kill():
    for n in('new.exe','ShunnoBrowser.exe','msedgewebview2.exe'): subprocess.run(['taskkill','/F','/T','/IM',n],capture_output=True)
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
ONLY=['race']
class Skip(Exception): pass
def sect(n):
    if ONLY and not any(n.startswith(o) for o in ONLY): raise Skip()
    print('\n#### '+n,time.strftime('%H:%M:%S'),flush=True)
def go(f):
    try: f()
    except Skip: pass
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
    print('#### start')
    S3=[dict(title='First',url=U+'/w?1'),dict(title='Second saved title',url=U+'/w?2',pinned=True),dict(title='Third',url=U+'/w?3')]
    t0=time.time(); start(S3); b,bar=connect(p); print('toolbar up',bar is not None,'after',round(time.time()-t0,1)); print('tabs',tabs(bar)); print('asked for by the pages so far',[h[0] for h in HITS]); print('pinned',bar.evaluate('lastState.tabs.map(t=>t.pinned)'))
    print('toolbar address',bar.evaluate('location.href').split(',')[0][:40],'insecure mark',bar.evaluate('[lastState.insecure,document.getElementById("not-secure").offsetWidth>0,document.getElementById("url-view").textContent,lastState.active_site]'))
    cmd(bar,'SWITCH_TAB:1'); time.sleep(3); print('after a switch',tabs(bar),[h[0] for h in HITS]); shot('start')
    for i in range(90):
        if glob.glob(APP+'/filters/engine-*'): break
        time.sleep(1)
    print('lists',bar.evaluate('[lastState.adblock_status,lastState.filters.user_count||lastState.filters.user_rules]'),i,'s')
    def pick(path,t=20):
        """Types a path into Windows' own file window (any top window of that kind that has a text field)."""
        u=ctypes.windll.user32; P=ctypes.WINFUNCTYPE(ctypes.c_bool,ctypes.c_void_p,ctypes.c_void_p); V=ctypes.c_void_p
        def name(f,h): b=ctypes.create_unicode_buffer(200); f(V(h),b,200); return b.value
        tops=[]; fields=[]; seen=set()
        ctop=P(lambda h,_: (tops.append(h),True)[1]); cfield=P(lambda c,_: ((name(u.GetClassNameW,c)=='Edit' and u.IsWindowVisible(V(c))) and fields.append(c),True)[1])
        for _ in range(t*4):
            tops.clear(); u.EnumWindows(ctop,None)
            for h in tops:
                if name(u.GetClassNameW,h)!='#32770' or not u.IsWindowVisible(V(h)): continue
                seen.add(name(u.GetWindowTextW,h)); fields.clear(); u.EnumChildWindows(V(h),cfield,None)
                if fields:
                    time.sleep(1); fields.clear(); u.EnumChildWindows(V(h),cfield,None); title=name(u.GetWindowTextW,h)
                    u.SendMessageW.argtypes=[V,ctypes.c_uint,V,ctypes.c_wchar_p]; u.SendMessageW(fields[0],0xc,None,path); time.sleep(.5); u.PostMessageW(V(h),0x111,1,0); time.sleep(1.5); return title
            time.sleep(.25)
        shot('no_dialog'); raise RuntimeError(f'no file window; seen {seen}')
    def fresh(exe='new.exe',wipe=(),env2={}):
        try: ctypes.windll.user32.PostMessageW(ctypes.c_void_p(int(open(APP+'/instance.hwnd').read())),0x10,0,0); time.sleep(5)
        except Exception as e: print('quit',e)
        kill(); [os.remove(APP+'/'+w) for w in ('running',)+tuple(wipe) if os.path.exists(APP+'/'+w)]
        json.dump([dict(title='f',url=U+'/w?b')],open(APP+'/session.json','w')); subprocess.Popen([os.path.abspath(exe)],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS,**env2)); wait(); return bar_of()
    def f():
        sect('new: rules')
        q=nav(b,bar,U+'/streams','/streams'); time.sleep(2); print('address rules',q.evaluate('r'),[h[0] for h in HITS if '/live/' in h[0]])
        q=nav(b,bar,U+'/csp','/csp'); time.sleep(1.5); print('policy',q.evaluate('[got,window.realAd,window.inline]'),[h[0] for h in HITS if 'x.js' in h[0]])
        q=nav(b,bar,U+'/w?nocsp','nocsp'); q.evaluate(f'(()=>{{const x=document.createElement("script");x.src="{V}/x.js?2";document.documentElement.append(x)}})()'); time.sleep(1); print('no policy on another page of the site',q.evaluate('window.realAd'))
        q=nav(b,bar,U+'/hides','/hides'); time.sleep(2); fr=page(b,'/adpage'); print('frame',fr and fr.evaluate('seen()')); shot('frame_hiding')
    go(f)
    def f():
        sect('new: disguised trackers and silent updates')
        D='aa.com'; open(r'C:\Windows\System32\drivers\etc\hosts','a').write(f'\n127.0.0.1 www.{D}\n127.0.0.1 metrics.{D}\n127.0.0.1 fine.{D}\n')
        W=f'http://www.{D}:8088/w?'
        def tryit(tag):
            q=nav(b,bar,W+tag,'w?'+tag); r=[]
            for host in('metrics','fine'): r.append((host,q.evaluate(f'new Promise(k=>{{const x=document.createElement("script");x.src="http://{host}.{D}:8088/x.js?{tag}";x.onload=()=>k("loaded");x.onerror=()=>k("blocked");document.documentElement.append(x)}})')))
            return r
        print('list off',tryit('t1')); cmd(bar,'FILTER_LIST:adguard-cname|1'); n=0
        while n<90 and not os.path.exists(APP+'/filters/list-adguard-cname.txt'): time.sleep(1); n+=1
        time.sleep(15); print('downloaded after',n,'s',bar.evaluate('lastState.adblock_status')); print('list on',tryit('t2')); cmd(bar,'FILTER_LIST:adguard-cname|0'); time.sleep(15); print('off again',tryit('t3'))
        for days in(13,15):
            open(APP+'/update-heard','w').write(str(int(time.time())-days*86400)); cmd(bar,'CHECK_UPDATES'); time.sleep(4); print(' ',days,'days',bar.evaluate('[lastState.update_kind,lastState.update_label]'))
        shot('silent')
    go(f)
    def f():
        sect('new: window from the taskbar')
        urllib.request.urlretrieve('https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe','old.exe')
        import ctypes.wintypes as wt; u32=ctypes.windll.user32
        for exe in('old.exe','new.exe'):
            for big in(False,True):
                kill(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); time.sleep(3); os.path.exists(APP+'/running') and os.remove(APP+'/running'); key=f'k{exe[:3]}{int(big)}'; json.dump([dict(title='f',url=U+'/size?'+key)],open(APP+'/session.json','w')); subprocess.Popen([os.path.abspath(exe)]); time.sleep(13)
                h=ctypes.c_void_p(int(open(APP+'/instance.hwnd').read()))
                if big: u32.ShowWindow(h,3); time.sleep(3)
                rep=lambda n0: [x[0].split('?')[1] for x in HITS[n0:] if '/report?'+key in x[0]]
                n0=len(HITS); u32.ShowWindow(h,6); time.sleep(3); a=rep(n0); n0=len(HITS); u32.ShowWindow(h,9)
                for k in range(4): time.sleep(.05); shot(f'restore_{key}_{k}')
                time.sleep(2); print('  ',exe,'maximised' if big else 'normal','| sizes the page saw while minimised',a,'| and after',rep(n0),'| at the end maximised',bool(u32.IsZoomed(h)))
    go(f)
    def f():
        sect('new: extensions')
        CH='ddkjiahejlhfcafbddmgiahcphecmpfh'; ED='cimighlppcgcoapaliogpjjdehbnofhn'
        reg=lambda: json.load(open(APP+'/extensions.json',encoding='utf8')) if os.path.exists(APP+'/extensions.json') else {}
        brief=lambda: {k:dict(v=m['version'],dir=os.path.basename(m['path']),store=m.get('store'),sid=m.get('store_id'),checked=bool(m.get('checked')),next=m.get('next') and (m['next']['version'],m['next']['asks'])) for k,m in reg().items()}
        X='lastState.extensions.map(e=>[e.id,e.version,e.enabled,e.next,e.asks])'
        env=dict(os.environ,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=ARGS.replace(' --host','  --host'))
        def quit():
            try: ctypes.windll.user32.PostMessageW(ctypes.c_void_p(int(open(APP+'/instance.hwnd').read())),0x10,0,0); time.sleep(6)
            except Exception as e: print('quit',e)
            kill()
        def run(exe,auto=False,env2={}):
            quit(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); time.sleep(3); os.path.exists(APP+'/running') and os.remove(APP+'/running'); json.dump(dict(BASE,auto_update=auto),open(APP+'/global_settings.json','w')); json.dump([dict(title='f',url=U+'/w?e')],open(APP+'/session.json','w'))
            subprocess.Popen([os.path.abspath(exe)],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS,**env2)); wait(); return bar_of()
        def add(bar,u,t=60):
            n=len(reg()); cmd(bar,'EXT_STORE:'+u)
            for i in range(t):
                time.sleep(1)
                if len(reg())>n: break
            time.sleep(2); print('   added',i,'s',brief(),'| note',bar.evaluate('document.getElementById("ext-notice").textContent'))
        def older(perm=None):
            r=reg()
            for k,m in r.items():
                f=os.path.join(m['path'],'manifest.json'); d=json.load(open(f,encoding='utf8')); d['version']='0.0.1'; m['version']='0.0.1'; m['checked']=0; m['next']=None
                if perm: d['permissions']=[x for x in d.get('permissions',[]) if x!=perm]
                json.dump(d,open(f,'w',encoding='utf8'))
            json.dump(r,open(APP+'/extensions.json','w',encoding='utf8'))
        def until(f,t=150):
            for i in range(t):
                time.sleep(1)
                if f(): return i
            return 'never'
        br=run('new.exe',False,dict(SHUNNO_LAB_UNKEYED='1')); print(' installed as before this version (no key)'); add(br,'https://chromewebstore.google.com/detail/ubol/'+CH); quit(); r=reg()
        for m in r.values(): m['store']=None; m['store_id']=''
        json.dump(r,open(APP+'/extensions.json','w',encoding='utf8')); br=run('new.exe'); time.sleep(3); print('   after a restart',br.evaluate(X),'store id known',br.evaluate('lastState.extensions.map(e=>e.store_id)'))
        add(br,'https://microsoftedge.microsoft.com/addons/detail/ubol/'+ED)
        br=run('new.exe'); time.sleep(3); print('   listed after a restart',br.evaluate(X))
        quit(); older(); br=run('new.exe',True); print(' made old',br.evaluate(X)); print('   found after',until(lambda: sum(bool(m.get('next')) for m in reg().values())==len(reg())),'s',brief()); br.evaluate('c=>toggleDrawer("extensions")',1); time.sleep(2); shot('ext_ready')
        br=run('new.exe'); time.sleep(3); print(' next start',brief(),br.evaluate(X),'folders',sorted(os.listdir(APP+'/extensions')))
        k=next(iter(reg())); cmd(br,f'EXT_OPEN:{k}|options'); time.sleep(4); print('   its page',[ (t['url'][:70],t['title'][:30]) for t in targets() if 'chrome-extension' in t['url']]); shot('ext_page')
        quit(); older('declarativeNetRequest'); br=run('new.exe',True); print(' with a permission less: found after',until(lambda: any(m.get('next') for m in reg().values())),'s'); time.sleep(12); print('   ',brief()); br.evaluate('c=>toggleDrawer("extensions")',1); time.sleep(2); shot('ext_asks')
        br=run('new.exe'); time.sleep(2); print(' next start, not allowed',brief())
        for k in reg(): cmd(br,f'EXT_SET:{k}|update'); time.sleep(.5)
        br=run('new.exe'); time.sleep(2); print(' allowed, next start',brief(),br.evaluate(X))
        for k in list(reg()): cmd(br,f'EXT_SET:{k}|remove'); time.sleep(2)
        print(' removed',brief(),'folders',os.listdir(APP+'/extensions'))
    go(f)
    bar=bar_of()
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
        sect('the address while a page loads')
        A='[lastState.active_url.slice(0,70),lastState.loading,document.getElementById("url-input").value.slice(0,70)]'
        a=lambda w=1: (time.sleep(w),bar.evaluate(A))[1]
        while len(tabs(bar))>1: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
        q=nav(b,bar,U+'/hanglink'); print('there',a()); q.click('#a'); print('link clicked, no answer yet',a()); shot('loading'); cmd(bar,'STOP'); print('stopped',a())
        q.evaluate("setTimeout(()=>location.href='/hang?script',50)"); print('by script, no answer yet',a()); cmd(bar,'STOP'); print('stopped',a())
        cmd(bar,'NAV:'+U+'/hang?typed'); print('typed, no answer yet',a(.4)); q.evaluate("setTimeout(()=>location.href='/hang?instead',50)"); print('the page starts something else by script',a(1.5)); cmd(bar,'STOP'); print('stopped',a())
        cmd(bar,'NAV:'+U+'/w?arrives'); print('typed and there',a(2))
        cmd(bar,'NAV:'+U+'/w?arrives#place'); print('a place on the same page',a(1.5)); print('title',bar.evaluate('lastState.tabs[lastState.active_tab].title')); print('three seconds later',a(3))
        q=nav(b,bar,U+'/dl'); time.sleep(1); q.click('#a'); print('a link that is a download',a(3))
        cmd(bar,'NAV:'+U+'/file/two?t=2'); print('a typed download',a(3));print('title',bar.evaluate('lastState.tabs[lastState.active_tab].title'))
        cmd(bar,'NEW_TAB'); print('new tab',a(2),[t for t in tabs(bar) if t[2]]); cmd(bar,'NAV:'+U+'/file/three?t=3'); print('download typed there',a(3),'start page shown',bar.evaluate('document.getElementById("home-canvas").classList.contains("active")'),[t for t in tabs(bar) if t[2]])
        nav(b,bar,U+'/w?fromnew'); print('page',a()); cmd(bar,'BACK'); print('back to the new tab',a(2),'start page shown',bar.evaluate('document.getElementById("home-canvas").classList.contains("active")'),[t for t in tabs(bar) if t[2]]); shot('back_home'); cmd(bar,'FORWARD'); print('forward',a(2),'start page shown',bar.evaluate('document.getElementById("home-canvas").classList.contains("active")'))
        q=nav(b,bar,U+'/leave'); time.sleep(1.5); q=page(b,'/leave'); q.click('#b'); time.sleep(.5); cmd(bar,'NAV:'+U+'/w?left'); print('"Leave?" is asked',a(.6)); shot('leave'); print('later',a(4))
        for k in(0x1B,): ctypes.windll.user32.keybd_event(k,0,0,0); time.sleep(.05); ctypes.windll.user32.keybd_event(k,0,2,0)
        print('stayed',a(1.5))
    go(f)
    def f():
        sect('windows of a page')
        A='[lastState.active_url.slice(0,70),lastState.loading,document.getElementById("url-input").value.slice(0,70),lastState.tabs[lastState.active_tab].title]'
        for k in range(6):
            if any('/leave' in t[1] for t in tabs(bar)) and len(tabs(bar))>1: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(1)
        ctypes.windll.user32.keybd_event(0x0D,0,0,0); time.sleep(.05); ctypes.windll.user32.keybd_event(0x0D,0,2,0); time.sleep(1); print(tabs(bar))
        q=nav(b,bar,U+'/writes'); n=len(tabs(bar)); q.click('#b'); time.sleep(1.5); print('opened, no answer yet',bar.evaluate(A)); q.evaluate("(()=>{w.document.write('<title>written</title><h1>written by the opener</h1>')})()"); time.sleep(1.5); print('its opener writes in it',bar.evaluate(A)); shot('written')
        while len(tabs(bar))>n: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
        q=nav(b,bar,U+'/takes'); q.click('#b'); time.sleep(2); print('a page is there',bar.evaluate(A)); q.evaluate("(()=>{w.location='about:blank'})()"); time.sleep(1.5); print('taken to an empty one',bar.evaluate(A)); q.evaluate("(()=>{w.document.write('<title>written</title><h1>written by the opener</h1>')})()"); time.sleep(1); print('written in',bar.evaluate(A)); shot('taken')
        cmd(bar,'NAV:shunno://newtab'); time.sleep(1.5); print('made a new tab by the user',bar.evaluate(A))
        while len(tabs(bar))>n: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
    go(f)
    def f():
        sect('HTTPS only'); global bar; bar=bar_of()
        A='[lastState.active_url.slice(0,70),lastState.loading,lastState.insecure,lastState.tabs[lastState.active_tab].title]'
        if not bar.evaluate('lastState.global.https_only'): cmd(bar,'TOGGLE_GLOBAL:https_only'); time.sleep(1)
        print('port 80',P80,'on',bar.evaluate('lastState.global.https_only')); nav(b,bar,U+'/w?before'); time.sleep(1)
        cmd(bar,'NAV:http://old.test/w?old#part-2'); 
        for w in(.3,1,3,4): time.sleep(w); print('  ',w,bar.evaluate(A))
        shot('warning'); g=[x for x in allpages() if not x.url.startswith('http')]
        for x in g:
            try: t=x.evaluate('document.body.innerText.slice(0,60)')
            except Exception as e: t=str(e)[:60]
            print('   view',x.url[:40],repr(t))
        def tx(x):
            try: return x.evaluate('document.body?document.body.innerText:""') or ''
            except Exception: return ''
        find=lambda: next((x for x in allpages() if 'no secure connection' in tx(x)),None)
        w=find(); print('history while the warning shows',w and w.evaluate('[history.length,location.href]'))
        if w:
            w.click('.primary'); time.sleep(2); print('Go back',bar.evaluate(A)); cmd(bar,'NAV:http://old.test/w?old#part-2'); time.sleep(6); w=find()
            w.click('.ghost'); time.sleep(2.5); print('went on',bar.evaluate(A)); q=page(b,'/w?old'); print('the site sees',q and q.evaluate('[location.href,document.title,history.length]')); time.sleep(6); print('in the history',[(h['title'],h['url']) for h in json.load(open(APP+'/history.json',encoding='utf8'))][:3]); shot('went_on')
            cmd(bar,'BACK'); time.sleep(2); print('back',bar.evaluate(A)); cmd(bar,'FORWARD'); time.sleep(2); print('forward',bar.evaluate(A))
        cmd(bar,'NAV:http://www.wikipedia.org/no-such-page-xyz'); time.sleep(6); print('secure, but not found',bar.evaluate(A)); w=find(); print('   warning',bool(w)); shot('not_found')
        cmd(bar,'NAV:http://old.test/w?again'); time.sleep(5); cmd(bar,'RELOAD'); time.sleep(5); print('allowed once, then again',bar.evaluate(A))
    go(f)
    def f():
        sect('pages made by a page, a local file, a very long address')
        A='[lastState.active_url.slice(0,60),lastState.active_url.length,lastState.tabs[lastState.active_tab].title.slice(0,40)]'
        nav(b,bar,U+'/made?1'); time.sleep(2); q=page(b,'/made?1'); q.click('#b'); time.sleep(3); print('window',bar.evaluate(A)); shot('blob')
        cmd(bar,'NAV:'+U+'/made?same'); time.sleep(5); print('same tab',bar.evaluate(A))
        cmd(bar,'NAV:'+U+'/made?pdf'); time.sleep(6); print('PDF',bar.evaluate(A)); shot('pdf')
        os.makedirs('C:/labfiles',exist_ok=True); open('C:/labfiles/a page.html','w').write('<title>local file</title><h1>local</h1>'); cmd(bar,'NAV:file:///C:/labfiles/a%20page.html'); time.sleep(3); print('file',bar.evaluate(A),'| in the history',bar.evaluate('(lastState.history||[]).slice(0,2).map(h=>[h.title,h.url.slice(0,60)])'))
        nav(b,bar,U+'/w?long'); time.sleep(2); q=page(b,'/w?long'); q.evaluate("history.replaceState(0,'','/w?'+'a'.repeat(70000));document.title='long one'"); time.sleep(3); print('long',bar.evaluate(A)); cmd(bar,'NAV:'+U+'/w?after'); time.sleep(2); print('after',bar.evaluate(A)); print('shunno runs',[q.pid for q in psutil.process_iter(['name','pid']) if q.info['name']=='new.exe'],log()[-1:])
    go(f)
    def real(q,sel):
        q.evaluate("addEventListener('mousemove',e=>window.__o=[e.screenX-e.clientX,e.screenY-e.clientY],{once:true})"); q.send(('Input.dispatchMouseEvent',dict(type='mouseMoved',x=5,y=5))); time.sleep(.2); o=q.evaluate('window.__o')
        x,y=q.evaluate('(q=>{const r=document.querySelector(q).getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]})('+json.dumps(sel)+')')
        ctypes.windll.user32.SetCursorPos(int(o[0]+x),int(o[1]+y)); time.sleep(.15); ctypes.windll.user32.mouse_event(2,0,0,0,0); time.sleep(.06); ctypes.windll.user32.mouse_event(4,0,0,0,0); return o
    def at(q,x,y):
        # a real mouse click at a place of the page
        q.evaluate("addEventListener('mousemove',e=>window.__o=[e.screenX-e.clientX,e.screenY-e.clientY],{once:true})"); q.send(('Input.dispatchMouseEvent',dict(type='mouseMoved',x=5,y=5))); time.sleep(.2); o=q.evaluate('window.__o')
        ctypes.windll.user32.SetCursorPos(int(o[0]+x)-3,int(o[1]+y)); time.sleep(.2); ctypes.windll.user32.SetCursorPos(int(o[0]+x),int(o[1]+y)); time.sleep(.3); ctypes.windll.user32.mouse_event(2,0,0,0,0); time.sleep(.06); ctypes.windll.user32.mouse_event(4,0,0,0,0)
    def key(*ks):
        for k in ks: ctypes.windll.user32.keybd_event(k,0,0,0); time.sleep(.04)
        for k in reversed(ks): ctypes.windll.user32.keybd_event(k,0,2,0); time.sleep(.04)
    F='[innerWidth,innerHeight,screen.width,screen.height,!!document.fullscreenElement,document.hasFocus()]'
    def f():
        sect('a video fills the screen')
        while len(tabs(bar))>1: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
        fs=lambda: bar.evaluate('[lastState.is_fullscreen,lastState.tabs.length,lastState.active_tab]')
        nav(b,bar,U+'/fs?1'); time.sleep(1); q=page(b,'/fs?1'); print('before',q.evaluate(F),fs()); real(q,'#b'); time.sleep(.9); shot('fs_note'); print('on',q.evaluate(F),fs(),q.evaluate('log'),'| note',bar.evaluate('document.getElementById("fs-note").innerText')); time.sleep(4.5); shot('fs_later'); print('later',q.evaluate(F),fs())
        key(0x1B); time.sleep(1.2); print('Esc',q.evaluate(F),fs(),q.evaluate('log')); shot('fs_left')
        real(q,'#b'); time.sleep(1.2); print('again',q.evaluate(F),fs()); key(0x7A); time.sleep(1.5); print('F11 ends it',q.evaluate(F),fs())
        key(0x7A); time.sleep(1.5); print('F11 alone',q.evaluate(F),fs()); real(q,'#b'); time.sleep(1.2); print('video in F11',q.evaluate(F),fs()); key(0x1B); time.sleep(1.2); print('Esc: still F11',q.evaluate(F),fs()); key(0x7A); time.sleep(1.5); print('F11 off',q.evaluate(F),fs())
        cmd(bar,'NEW_TAB'); time.sleep(1); nav(b,bar,U+'/fs?2'); time.sleep(1); q2=page(b,'/fs?2'); real(q2,'#b'); time.sleep(1.2); print('second tab',q2.evaluate(F),fs()); cmd(bar,'SWITCH_TAB:0'); time.sleep(1.5); print('another tab in front',q2.evaluate(F),fs())
        cmd(bar,'SWITCH_TAB:1'); time.sleep(1); real(q2,'#b'); time.sleep(1.2); print('on',q2.evaluate(F),fs()); cmd(bar,'CLOSE_TAB:1'); time.sleep(1.5); print('its tab closed',fs()); shot('fs_closed')
        cmd(bar,'NEW_TAB'); time.sleep(1); nav(b,bar,U+'/fs?3'); time.sleep(1); cmd(bar,'SWITCH_TAB:0'); time.sleep(.7); cmd(bar,'TOGGLE_SPLIT_VIEW'); time.sleep(1); q3=page(b,'/fs?3'); print('split',q.evaluate(F),q3.evaluate(F)); real(q3,'#b'); time.sleep(1.2); shot('fs_split'); print('right half fills the screen',q3.evaluate(F),fs()); key(0x1B); time.sleep(1.2); print('Esc: the halves as before',q.evaluate(F),q3.evaluate(F),bar.evaluate('[lastState.active_tab,lastState.split_tab]')); cmd(bar,'TOGGLE_SPLIT_VIEW'); time.sleep(.7); len(tabs(bar))>1 and cmd(bar,'CLOSE_TAB:1'); time.sleep(.7)
        q=page(b,'/fs?1'); real(q,'#b'); time.sleep(1); key(0x11,0x54); time.sleep(1.5); print('Ctrl+T in it',fs(),tabs(bar)); len(tabs(bar))>1 and cmd(bar,'CLOSE_TAB:1'); time.sleep(.7)
        real(q,'#b'); time.sleep(1); print('on',fs())
        try: q.send(('Page.crash',{}),t=3)
        except Exception: pass
        time.sleep(2); print('its page crashed',fs()); cmd(bar,'RELOAD'); time.sleep(2)
    go(f)
    def f():
        sect('Esc while the page hangs; YouTube; a panel closed by the browser')
        fs=lambda: bar.evaluate('[lastState.is_fullscreen,lastState.tabs.length,lastState.active_tab]')
        nav(b,bar,U+'/fs?hang'); time.sleep(1); q=page(b,'/fs?hang'); real(q,'#b'); time.sleep(1.5); print('on',fs()); q.evaluate("setTimeout(()=>{const t=Date.now();while(Date.now()-t<9000){}},100)"); time.sleep(.6); t0=time.time(); key(0x1B); 
        for _ in range(60):
            time.sleep(.1)
            if not fs()[0]: break
        print('Esc: window back after',round(time.time()-t0,1),'s',fs()); shot('fs_hang'); time.sleep(9)
        bar.evaluate("toggleDrawer('extensions')"); time.sleep(1); print('panel',bar.evaluate('activeDrawer')); bar.evaluate("document.querySelector('[onclick*=chromewebstore]').click()"); time.sleep(2.5); print('store opened',bar.evaluate('[activeDrawer,document.querySelectorAll(".tb.open").length]'),tabs(bar)[-1:]); shot('panel')
        while len(tabs(bar))>1: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
        q=nav(b,bar,'https://www.youtube.com/watch?v=aqz-KE-bpKQ','youtube.com',20); time.sleep(8); q=page(b,'youtube.com'); print(q.title()); real(q,'#movie_player'); time.sleep(1); key(0x46); time.sleep(2); print('YouTube, F',q.evaluate('[innerWidth,innerHeight,!!document.fullscreenElement,document.fullscreenElement&&document.fullscreenElement.id]'),fs()); shot('yt_full'); key(0x46); time.sleep(2); print('F again',q.evaluate('[innerWidth,innerHeight,!!document.fullscreenElement]'),fs())
    go(f)
    def f():
        sect('zoom by the wheel, per site')
        def pol():
            try: return {k:round(v.get('zoom',1)*100) for k,v in json.load(open(APP+'/site_policies.json')).items()}
            except Exception as e: return repr(e)[:60]
        def z(part):
            q=page(b,part); return bar.evaluate('[lastState.active_url.slice(7,45),Math.round(lastState.active_zoom*100)]'),'page really',q and round(q.evaluate('devicePixelRatio')*100),'saved',pol()
        def wheel(q,n):
            q.evaluate("addEventListener('mousemove',e=>window.__o=[e.screenX-e.clientX,e.screenY-e.clientY],{once:true})"); q.send(('Input.dispatchMouseEvent',dict(type='mouseMoved',x=5,y=5))); time.sleep(.2); o=q.evaluate('window.__o'); ctypes.windll.user32.SetCursorPos(int(o[0]+400),int(o[1]+300)); time.sleep(.2); ctypes.windll.user32.keybd_event(0x11,0,0,0)
            for _ in range(abs(n)): ctypes.windll.user32.mouse_event(0x0800,0,0,120 if n>0 else -120&0xffffffff,0); time.sleep(.3)
            ctypes.windll.user32.keybd_event(0x11,0,2,0)
        while len(tabs(bar))>1: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
        nav(b,bar,U+'/w?z1'); time.sleep(1.5); print('start',z('/w?z1')); wheel(page(b,'/w?z1'),3); time.sleep(1.5); print('Ctrl+wheel 3 up',z('/w?z1'))
        cmd(bar,'RELOAD'); time.sleep(2.5); print('reloaded',z('/w?z1'))
        page(b,'/w?z1').evaluate("location.href='"+V+"/w?z2'"); time.sleep(3); print('another site by a link',z('/w?z2'))
        cmd(bar,'BACK'); time.sleep(3); print('back',z('/w?z1'))
        nav(b,bar,V+'/w?z3'); time.sleep(2); print('typed, the other site',z('/w?z3')); wheel(page(b,'/w?z3'),-1); time.sleep(1.5); print('Ctrl+wheel 1 down',z('/w?z3'))
        nav(b,bar,U+'/w?z4'); time.sleep(2); print('typed, the first site',z('/w?z4')); nav(b,bar,V+'/w?z5'); time.sleep(2); print('and the other',z('/w?z5'))
        cmd(bar,'NEW_INCOGNITO'); time.sleep(1.5); nav(b,bar,V+'/w?p1'); time.sleep(2); print('private tab',z('/w?p1')); wheel(page(b,'/w?p1'),2); time.sleep(1.5); print('Ctrl+wheel 2 up',z('/w?p1')); page(b,'/w?p1').evaluate("history.pushState(0,'','/w?p2')"); time.sleep(1.5); print('moved within the site',z('/w?p2')); cmd(bar,'CLOSE_TAB:1'); time.sleep(1)
        cmd(bar,'ZOOM_RESET'); time.sleep(1); nav(b,bar,U+'/w?z6'); time.sleep(2); cmd(bar,'ZOOM_RESET'); time.sleep(1); print('reset',z('/w?z6'))
    go(f)
    def f():
        sect('Little Shunno')
        n=len(tabs(bar)); cmd(bar,'LITTLE_OPEN'); time.sleep(3)
        def lb():
            for x in allpages():
                if x.url.startswith('http'): continue
                try:
                    if x.evaluate('typeof window.__setUrl==="function"'): return x
                except Exception: pass
        l=lb(); print('there',l is not None); l.evaluate('send("NAV:'+U+'/fs?little")'); time.sleep(2.5); q=page(b,'/fs?little'); print('address',l.evaluate('document.getElementById("u").value'),q.evaluate(F)); shot('little')
        l.evaluate('send("NAV:'+U+'/hang?little")'); time.sleep(1); print('typed, no answer yet',l.evaluate('document.getElementById("u").value')); time.sleep(4); q=page(b,'/fs?little'); q and print('still loading',l.evaluate('document.getElementById("u").value'))
        l.evaluate('send("NAV:'+U+'/fs?little2")'); time.sleep(2.5); q=page(b,'/fs?little2'); real(q,'#b'); time.sleep(1); shot('little_full'); print('video',q.evaluate(F)); time.sleep(4); print('later',q.evaluate(F)); shot('little_full2'); key(0x1B); time.sleep(1.3); print('Esc',q.evaluate(F)); key(0x7A); time.sleep(1.3); print('F11 there',q.evaluate(F),'main window',bar.evaluate('lastState.is_fullscreen')); key(0x7A); time.sleep(1.3)
        key(0x11,0x57); time.sleep(1.5); print('Ctrl+W: little window there',lb() is not None,'| tabs of the main window',len(tabs(bar)),'of',n)
        cmd(bar,'LITTLE_OPEN'); time.sleep(3); l=lb(); l.evaluate('send("NAV:'+U+'/w?little3")'); time.sleep(2); key(0x11,0x54); time.sleep(1.5); print('Ctrl+T there opens a tab in the main one',len(tabs(bar)),'of',n); l=lb(); l and l.evaluate('send("OPEN")'); time.sleep(2); print('moved into the main window',tabs(bar)[-2:]); shot('little_moved')
        while len(tabs(bar))>n: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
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
        global bar
        sect('updates: refused, installed, restarted')
        from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
        K=Ed25519PrivateKey.from_private_bytes(b'\x07'*32); K2=Ed25519PrivateKey.from_private_bytes(b'\x08'*32)
        app='C:/labapp'; shutil.rmtree(app,ignore_errors=True); os.makedirs(app); x=app+'/ShunnoBrowser.exe'; shutil.copy('new.exe',x); old=open(x,'rb').read(); newer=old+b'lab '*4096
        def man(v='9.0.0',url='http://127.0.0.1:8088/rel/ShunnoBrowser.exe',key=K,sha=None,exe=newer):
            sha=sha or hashlib.sha256(newer).hexdigest(); m='\n'.join(['shunno-update-v1',v,sha,url]); UPD['/latest.json']=json.dumps(dict(version=v,url=url,sha256=sha,signature=key.sign(m.encode()).hex())).encode(); UPD['/rel/ShunnoBrowser.exe']=exe
        json.dump([dict(title='One',url=U+'/w?u1'),dict(title='Two',url=U+'/w?u2')],open(APP+'/session.json','w')); subprocess.Popen([x],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); wait(); bar=bar_of(); time.sleep(3)
        def check(): cmd(bar,'CHECK_UPDATES'); time.sleep(3); return bar.evaluate('[lastState.update_kind,lastState.update_label]'),'EXE unchanged',open(x,'rb').read()==old,sorted(os.listdir(app))
        UPD.clear(); print('no manifest',check())
        man(v='2.0.0'); print('an older version',check())
        man(key=K2); print('another key',check())
        man(); m=json.loads(UPD['/latest.json']); m['version']='9.9.9'; UPD['/latest.json']=json.dumps(m).encode(); print('changed after signing',check())
        man(url='http://127.0.0.1:8088/other/x.exe'); print('another place',check())
        man(exe=newer[:-1]+b'X'); print('another file',check())
        UPD['/latest.json']=b'{'+b' '*70000; print('too large',check())
        man(); print('good',check(),'| new file in place',open(x,'rb').read()==newer)
        a=[q.pid for q in psutil.process_iter(['name','pid']) if q.info['name']=='ShunnoBrowser.exe']; cmd(bar,'RESTART_FOR_UPDATE'); time.sleep(10); wait(); bar=bar_of(); time.sleep(2); print('restarted',a,'->',[(q.pid,q.info['exe'],q.info['cmdline'][1:]) for q in psutil.process_iter(['name','pid','exe','cmdline']) if q.info['name']=='ShunnoBrowser.exe'],tabs(bar) if bar else None,sorted(os.listdir(app))); shot('updated')
        kill()
    go(f)
    def f():
        sect('a second Shunno starts while the first one closes')
        urllib.request.urlretrieve('https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe','old.exe') if not os.path.exists('old.exe') else None
        for exe in('old.exe','new.exe'):
            r=[]
            for i in range(6):
                kill(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); json.dump([dict(title='One',url=U+'/w?r')],open(APP+'/session.json','w'))
                a=subprocess.Popen([os.path.abspath(exe)]); time.sleep(9); h=int(open(APP+'/instance.hwnd').read()); c=subprocess.Popen([os.path.abspath(exe),'--profile=default']); time.sleep(.02*i); ctypes.windll.user32.PostMessageW(ctypes.c_void_p(h),0x10,0,0); time.sleep(9); r.append('one' if (a.poll() is None)!=(c.poll() is None) else 'none' if a.poll() is not None else 'both')
            print('  ',exe,'left running:',r)
        subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); kill()
    go(f)
    def f():
        sect('Shunno ends within a minute of its start')
        s2=[dict(title='One',url=U+'/w?s1',active=True),dict(title='Two',url=U+'/w?s2')]; start(s2); bar=bar_of(); print('first',tabs(bar),os.path.exists(APP+'/running')); subprocess.run(['taskkill','/F','/IM','new.exe'],capture_output=True); time.sleep(2); kill()
        subprocess.Popen([EXE],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); wait(); bar=bar_of(); print('next',tabs(bar)); time.sleep(75); print('running says',open(APP+'/running').read()); subprocess.run(['taskkill','/F','/IM','new.exe'],capture_output=True); time.sleep(2); kill(); json.dump(s2,open(APP+'/session.json','w'))
        subprocess.Popen([EXE],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); wait(); bar=bar_of(); print('after more than a minute',tabs(bar)); cmd(bar,'WIN_CLOSE'); time.sleep(4); print('closed properly: file there',os.path.exists(APP+'/running'))
    go(f)
    kill()
    def f():
        sect('what shows under a page')
        kill(); os.path.exists(APP+'/running') and os.remove(APP+'/running'); start([dict(title='a',url=V+'/w?a',active=True)]); bar=bar_of()
        def px():
            import ctypes.wintypes as wt; r=wt.RECT(); ctypes.windll.user32.GetWindowRect(ctypes.c_void_p(int(open(APP+'/instance.hwnd').read())),ctypes.byref(r)); i=ImageGrab.grab().convert('RGB'); return '#%02x%02x%02x'%i.getpixel((r.left+700,r.top+420))
        def there(u,name,w=1.6): cmd(bar,'NAV:'+u); time.sleep(w); print('  ',name,px())
        for theme in('dark','light','dark'):
            cmd(bar,'SET_THEME:'+theme); time.sleep(1.2); print(theme,'| the page that is open',px())
            there(V+'/w?plain','page without a background'); theme=='dark' and shot('base_plain'); there(V+'/scheme','page with a dark scheme'); there(V+'/own','page with its own background'); there(V+'/x.txt','text file'); theme=='dark' and shot('base_txt')
            there(V+'/late','no byte of the page yet',1.2); time.sleep(2.2); print('   then',px()); there(V+'/halves','half of the page is there',1.6); time.sleep(3); print('   then',px())
            cmd(bar,'BACK'); time.sleep(1.5); print('   back',px()); cmd(bar,'NEW_TAB'); time.sleep(1.2); print('   New Tab',px()); q=nav(None,bar,V+'/writes2'); time.sleep(.5); q.click('#b'); time.sleep(1.5); print('   window written by its opener',px(),tabs(bar)[-1][:2]); shot('base_written_'+theme)
            while len(tabs(bar))>1: cmd(bar,f'CLOSE_TAB:{len(tabs(bar))-1}'); time.sleep(.7)
    go(f)
    kill()
    def f():
        sect('every function once')
        kill(); os.path.exists(APP+'/running') and os.remove(APP+'/running'); os.makedirs(APP+'/scripts',exist_ok=True); open(APP+'/scripts/lab.js','w').write('// @match bench.test\nwindow.labScript=1;')
        start([dict(title='art',url=U+'/article',active=True),dict(title='two',url=U+'/w?two'),dict(title='long',url=U+'/long')]); bar=bar_of(); st=lambda x,b=None: (b or bar).evaluate('lastState.'+x)
        D=os.path.join(os.environ['USERPROFILE'],'Downloads','ShunnoBrowser'); made=lambda: {os.path.relpath(x,D):os.path.getsize(x) for x in glob.glob(D+'/**/*',recursive=True) if os.path.isfile(x)}
        q=page(None,'/article'); print('tabs',tabs(bar))
        def step(name,g):
            try: print('  ',name,'|',g())
            except Exception as e: print('  ',name,'| PROBLEM',repr(e)[:260])
        def find():
            cmd(bar,'FIND:river'); time.sleep(1); a=[st('find_current'),st('find_total')]; cmd(bar,'FIND_NEXT'); time.sleep(.6); b=[st('find_current'),st('find_total')]; cmd(bar,'FIND:nowhere7'); time.sleep(.6); c=[st('find_current'),st('find_total')]; cmd(bar,'FIND:'); return a,b,c
        step('find',find)
        def reader():
            r=[st('active_reader_available')]; cmd(bar,'READER_MODE'); time.sleep(2); r.append(st('active_reader')); shot('fn_reader'); cmd(bar,'READER_PREFS:{"size":24,"font":"sans","theme":"dark","width":"wide"}'); time.sleep(1); shot('fn_reader2'); cmd(bar,'READER_MODE'); time.sleep(1.2); r.append(st('active_reader')); return r
        step('reader: offered, on, off',reader)
        def files():
            a=made(); cmd(bar,'PRINT_TO_PDF'); time.sleep(5); cmd(bar,'CAPTURE_SCREENSHOT'); time.sleep(3); cmd(bar,'SAVE_OFFLINE_HTML'); time.sleep(4); return {k:v for k,v in made().items() if k not in a}
        step('PDF, screenshot, page saved',files)
        def pick():
            cmd(bar,'PICK_ELEMENT'); time.sleep(1); real(q,'#ad1'); time.sleep(.6); shot('fn_pick'); w,h=q.evaluate('[innerWidth,innerHeight]'); o=q.evaluate('[window.screenX,window.screenY]')
            at(q,w-16-12-40,h-16-12-14); time.sleep(1.2); d=q.evaluate('getComputedStyle(document.getElementById("ad1")).display'); r=open(APP+'/filters/user.txt',encoding='utf8').read().strip().split('\n')[-1]; cmd(bar,'RELOAD'); time.sleep(2.5); return d,r,'after a reload',page(None,'/article').evaluate('getComputedStyle(document.getElementById("ad1")).display')
        step('hide an element for good',pick)
        def scripts():
            l=st('userscripts'); a=page(None,'/article').evaluate('typeof labScript'); cmd(bar,'TOGGLE_SCRIPT:'+l[0]['sha256']); time.sleep(.6); cmd(bar,'RELOAD'); time.sleep(2.5); return [x['file_name'] for x in l],'before approval',a,'after',page(None,'/article').evaluate('typeof labScript')
        step('user script',scripts)
        def sleep_wake():
            cmd(bar,'SWITCH_TAB:2'); time.sleep(2); page(None,'/long').evaluate('scrollTo(0,4000),i.value="typed"'); time.sleep(.5); cmd(bar,'SWITCH_TAB:0'); time.sleep(1); cmd(bar,'SLEEP_INACTIVE_TABS'); time.sleep(1.5); a=st('tabs.map(t=>t.sleeping)'); cmd(bar,'SWITCH_TAB:2'); time.sleep(2); return a,st('tabs.map(t=>t.sleeping)'),page(None,'/long').evaluate('[scrollY,i.value]')
        step('tabs sleep and wake',sleep_wake)
        def closed():
            n=len(tabs(bar)); cmd(bar,'CLOSE_TAB:2'); time.sleep(.8); a=len(tabs(bar)); cmd(bar,'REOPEN_CLOSED_TAB'); time.sleep(2); return n,a,tabs(bar)[-1]
        step('closed tab comes back',closed)
        def private():
            nav(None,bar,U+'/set'); cmd(bar,'NEW_INCOGNITO'); time.sleep(1.5); p=nav(None,bar,U+'/w?secret'); time.sleep(1); r=[st('tabs[lastState.active_tab].incognito'),p.evaluate('[document.cookie,localStorage.x||null]')]; time.sleep(6)
            r.append(['in the history','secret' in open(APP+'/history.json',encoding='utf8').read()]); r.append(['in the session',any('secret' in (x['url']) for x in json.load(open(APP+'/session.json'))) if os.path.exists(APP+'/session.json') else None]); cmd(bar,f"CLOSE_TAB:{st('active_tab')}"); time.sleep(1); return r
        step('private tab',private)
        def windows():
            cmd(bar,'SWITCH_TAB:0'); time.sleep(.6); n=len(tabs(bar)); cmd(bar,'MOVE_TAB_NEW_WINDOW:1'); time.sleep(3); B=[x for x in allpages() if not x.url.startswith('http')]; B=[x for x in B if x.evaluate('typeof window.renderChromeState==="function"&&!!lastState')]; r=[n,[[x.evaluate('lastState.window_key'),len(tabs(x)),x.evaluate('lastState.other_windows.length')] for x in B]]; shot('fn_windows')
            new=max(B,key=lambda x:x.evaluate('lastState.window_key')); old=min(B,key=lambda x:x.evaluate('lastState.window_key')); cmd(new,f"MOVE_TAB_TO_WINDOW:0|{old.evaluate('lastState.window_key')}"); time.sleep(2.5); b2=bar_of(); r.append(['back in one',len(tabs(b2))]); return r
        step('a tab in its own window and back',windows)
        bar=bar_of()
        def geo():
            g=nav(None,bar,'http://localhost:8088/geo'); g.click('#b'); time.sleep(1.5); p=st('perm_prompt'); shot('fn_perm'); r=[p and [p['host'],p['kind']]]; cmd(bar,f"PERM_DECIDE:{p['id']}|block") if p else None; time.sleep(1.5); r.append(g.evaluate('window.r||null')); r.append([x for x in st('permissions') if x['kind']=='location']); return r
        step('asked for the location, refused',geo)
        def password():
            g=nav(None,bar,U+'/login'); time.sleep(.8); g.evaluate("(()=>{for(const [i,v] of [['u','naim'],['p','lab-word-1']]){const x=document.getElementById(i);x.value=v;x.dispatchEvent(new Event('input',{bubbles:true}));x.dispatchEvent(new Event('change',{bubbles:true}))}})()"); g.click('#b'); time.sleep(2); r=['offer',bool(st('pw_offer'))]; cmd(bar,'PW_SAVE'); time.sleep(1.5); r+=['saved',len(st('passwords'))]
            g=nav(None,bar,U+'/login?again'); time.sleep(1); real(g,'#p'); time.sleep(1.4); shot('fn_password'); x,y=g.evaluate('(()=>{const r=document.getElementById("p").getBoundingClientRect();return [r.left+60,r.bottom+4+4+22+16]})()'); r+=['before the pick',g.evaluate('[document.getElementById("u").value,document.getElementById("p").value]')]; at(g,x,y); time.sleep(1.5); r+=['after',g.evaluate('[document.getElementById("u").value,document.getElementById("p").value]')]; return r
        step('password saved and filled by a click',password)
        def peek():
            on=st('global.peek_links'); g=nav(None,bar,U+'/links'); time.sleep(.5); g.click('#a',mod=8); time.sleep(2.5); a=st('peek'); shot('fn_peek'); i=ImageGrab.grab().convert('RGB'); a and a.update(url=a['url']+' | card and page start at '+str([next((x for x in range(60,300) if sum(abs(i.getpixel((x,y))[c]-i.getpixel((x-1,y))[c]) for c in range(3))>60),None) for y in (150,500)])); n=len(tabs(bar)); cmd(bar,'PEEK_OPEN'); time.sleep(1.5); return on,a and a['url'],n,len(tabs(bar)),tabs(bar)[-1]
        step('peek, opened as a tab',peek)
        def more():
            r=[]; cmd(bar,f"TOGGLE_MUTE_TAB:{st('active_tab')}"); time.sleep(.6); r.append(['muted',st('tabs[lastState.active_tab].muted')]); cmd(bar,'SET_PLAYBACK_SPEED:1.5'); cmd(bar,'TRIGGER_PIP'); cmd(bar,'IMPORT_SCAN'); time.sleep(1.5); r.append(['import from',[x['browser'] for x in st('import_sources')]]); cmd(bar,'SET_THEME:dark'); time.sleep(.8); r.append(st('global.theme_mode')); shot('fn_dark'); cmd(bar,'TOGGLE_GLOBAL:vertical_tabs'); time.sleep(1); shot('fn_vertical'); r.append(['vertical',st('global.vertical_tabs')]); cmd(bar,'TOGGLE_GLOBAL:vertical_tabs'); cmd(bar,'GRAB_PAGE_LINKS'); time.sleep(1.5); cmd(bar,'RESET_SETTINGS'); time.sleep(1.5); r.append(['after reset',st('global.theme_mode'),len(st('passwords'))]); return r
        step('mute, speed, import, dark, vertical tabs, reset',more)
        print('runs',sum(x.info['name']=='new.exe' for x in psutil.process_iter(['name'])),'errors in the toolbar',bar.evaluate('window.__errs||null'),'crash log',log()[-2:])
    go(f)
    kill()
    def f():
        sect('keys, links and files from outside, a second profile')
        kill(); os.path.exists(APP+'/running') and os.remove(APP+'/running'); os.makedirs('C:/labfiles',exist_ok=True); open('C:/labfiles/a page.html','w').write('<title>local file</title><h1>local</h1>')
        start([dict(title='k1',url=U+'/w?k1',active=True),dict(title='k2',url=U+'/w?k2'),dict(title='k3',url=U+'/w?k3')]); bar=bar_of(); st=lambda x: bar.evaluate('lastState.'+x); C,SH,ALT=0x11,0x10,0x12; n=lambda: [len(tabs(bar)),st('active_tab')]
        def typed(t):
            for c in t:
                v=ctypes.windll.user32.VkKeyScanW(ord(c)); (key(SH,v&0xff) if v>>8&1 else key(v&0xff)); time.sleep(.02)
        q=page(None,'/w?k1'); real(q,'h1'); time.sleep(.5); r={}
        def k(name,*ks,look=None,w=1.0):
            key(*ks); time.sleep(w); r[name]=look() if look else n()
        drawer=lambda: bar.evaluate('typeof activeDrawer!=="undefined"?activeDrawer:null')
        k('Ctrl+T from the first tab',C,0x54); k('Ctrl+W: back in the first',C,0x57); real(page(None,'/w?k1'),'h1'); k('Ctrl+Tab',C,9,w=2); real(page(None,'/w?k2'),'h1'); k('Ctrl+W after going there: the neighbour',C,0x57,w=2); real(page(None,'/w?k3'),'h1'); k('Ctrl+Shift+T',C,SH,0x54,look=lambda: n()+[tabs(bar)[-1][1]],w=2); real(page(None,'/w?k2'),'h1'); k('Ctrl+Shift+Tab',C,SH,9)
        cmd(bar,'SWITCH_TAB:0'); time.sleep(1); g=nav(None,bar,U+'/links'); time.sleep(.6); g.click('#t'); time.sleep(2); a=n(); real(page(None,'/w?front'),'h1'); key(C,0x57); time.sleep(1.2); r['a link that opened a tab, then Ctrl+W']=[a,n()]; nav(None,bar,U+'/w?k1'); time.sleep(.5)
        real(page(None,'/w?k1'),'h1'); k('Ctrl+F',C,0x46,look=drawer); key(0x1b); time.sleep(.6); r['Esc']=drawer()
        for name,ks in(('Ctrl+H',(C,0x48)),('Ctrl+J',(C,0x4a)),('Ctrl+Shift+A',(C,SH,0x41)),('Ctrl+Shift+O',(C,SH,0x4f))): real(page(None,'/w?k1'),'h1'); k(name,*ks,look=drawer); key(0x1b); time.sleep(.6)
        real(page(None,'/w?k1'),'h1'); k('Ctrl+comma',C,0xbc,look=lambda: bar.evaluate('!!document.querySelector("#settings.open,.settings.open,#settings-win.open")||document.body.className')); shot('k_settings'); key(0x1b); time.sleep(.6)
        real(page(None,'/w?k1'),'h1'); k('Ctrl+K',C,0x4b,look=lambda: bar.evaluate('getComputedStyle(document.getElementById("cmd-palette")).display')); key(0x1b); time.sleep(.6)
        real(page(None,'/w?k1'),'h1'); key(C,0x4c); time.sleep(.7); typed('bench.test:8088/w?typed'); key(0x0d); time.sleep(2); r['Ctrl+L, typed, Enter']=st('active_url'); real(page(None,'/w?typed'),'h1'); k('Alt+Left',ALT,0x25,look=lambda: st('active_url'),w=1.5); real(page(None,'/w?k1'),'h1'); m=len(HITS); k('F5',0x74,look=lambda: [h[0] for h in HITS[m:]][:1],w=1.5); k('Ctrl+plus',C,0xbb,look=lambda: st('active_zoom')); k('Ctrl+0',C,0x30,look=lambda: st('active_zoom'))
        for a,b in r.items(): print('  ',a,'|',b)
        x=subprocess.Popen([EXE,U+'/w?outside']); time.sleep(4); print('link from another program: hander over',x.poll(),'| pages',[p.url for p in allpages() if 'outside' in p.url],'| tabs',tabs(bar)); shot('k_outside'); cmd(bar,'TOGGLE_GLOBAL:little_for_links'); time.sleep(.5)
        x=subprocess.Popen([EXE,U+'/w?outside2']); time.sleep(3); print('the same with links as tabs',x.poll(),tabs(bar)[-1]); x=subprocess.Popen([EXE,'C:\\labfiles\\a page.html']); time.sleep(3); print('a file from Explorer',x.poll(),tabs(bar)[-1]); x=subprocess.Popen([EXE,'javascript:alert(1)']); time.sleep(2); print('a script as an address',x.poll(),tabs(bar)[-1])
        y=subprocess.Popen([EXE,'--profile=two',U+'/w?second']); time.sleep(8); print('second profile runs beside it',y.poll() is None,sorted(os.listdir(APP+'/Profiles')) if os.path.isdir(APP+'/Profiles') else None,'| first one still',len(tabs(bar)),'tabs; asked for',[h[0] for h in HITS if 'second' in h[0]][:1]); shot('k_two'); y.terminate(); time.sleep(1)
        kill(); os.path.exists(APP+'/running') and os.remove(APP+'/running'); json.dump([dict(title='s',url=U+'/w?s',active=True)],open(APP+'/session.json','w')); subprocess.Popen([EXE,U+'/w?first'],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); wait(); bar=bar_of(); time.sleep(1); print('started by a link',tabs(bar),[p.url for p in allpages() if 'first' in p.url],'crash log',log()[-2:])
    go(f)
    kill()
    def dialog(t=12):
        """The Windows "Open" window."""
        u=ctypes.windll.user32; u.FindWindowW.restype=ctypes.c_void_p
        for _ in range(t*10):
            h=u.FindWindowW('#32770',None)
            if h and u.IsWindowVisible(ctypes.c_void_p(h)): return h
            time.sleep(.1)
    def choose(h,path):
        u=ctypes.windll.user32; u.GetDlgItem.restype=ctypes.c_void_p; u.SendMessageW.argtypes=[ctypes.c_void_p,ctypes.c_uint,ctypes.c_void_p,ctypes.c_wchar_p]
        time.sleep(1); e=u.GetDlgItem(ctypes.c_void_p(h),0x47c); u.SendMessageW(e,0xc,None,path); time.sleep(.4); u.PostMessageW(ctypes.c_void_p(h),0x111,1,0)
    def f():
        sect('files sent to a site')
        os.makedirs('C:/labfiles',exist_ok=True); A='C:\\labfiles\\small one.txt'; B='C:\\labfiles\\big one.bin'; open(A,'w').write('hello '*2000)
        with open(B,'wb') as x: [x.write(os.urandom(1<<20)) for _ in range(300)]
        sha=lambda p: hashlib.sha256(open(p,'rb').read()).hexdigest()[:16]
        kill(); os.path.exists(APP+'/running') and os.remove(APP+'/running'); start([dict(title='up',url=U+'/up',active=True),dict(title='two',url=U+'/w?two')]); bar=bar_of(); print(tabs(bar)); alive=lambda: sum(q.info['name']=='new.exe' for q in psutil.process_iter(['name']))
        def ask():
            q=page(None,'/up'); real(q,'#f'); h=dialog(); return q,h
        def seen(q,n,t=60):
            for _ in range(t*2):
                r=q.evaluate('[got,sent]')
                if len(r[1])>=n: return r
                time.sleep(.5)
            return r
        q,h=ask(); print('window there',bool(h)); choose(h,A); print('small file',seen(q,1),'right',sha(A)); shot('up1')
        q,h=ask(); choose(h,B); r=seen(q,2); print('300 MB',r,'right',sha(B)); print('still there',alive(),tabs(bar))
        q,h=ask(); time.sleep(1); ctypes.windll.user32.PostMessageW(ctypes.c_void_p(h),0x111,2,0); time.sleep(1.5); print('cancelled',q.evaluate('got.at(-1)'),alive())
        q,h=ask(); shot('up_dialog'); cmd(bar,'NAV:'+U+'/w?away'); time.sleep(2); print('page left while the window is open: window',bool(dialog(1)),'tabs',tabs(bar)); h=dialog(1); h and choose(h,A); time.sleep(2); print('   then a file chosen',alive(),tabs(bar))
        nav(None,bar,U+'/up'); q,h=ask(); cmd(bar,'CLOSE_TAB:0'); time.sleep(2); print('tab closed while the window is open: window',bool(dialog(1)),'tabs',tabs(bar)); h=dialog(1); h and choose(h,A); time.sleep(3); print('   then a file chosen',alive(),tabs(bar))
        nav(None,bar,U+'/up'); q,h=ask(); t=next(x for x in psutil.process_iter(['name','cmdline']) if x.info['name']=='msedgewebview2.exe' and '--type=renderer' in ' '.join(x.info['cmdline'] or []))
        q.evaluate('setTimeout(()=>location.reload(),300)'); time.sleep(2); print('page reloaded while the window is open: window',bool(dialog(1))); h=dialog(1); h and choose(h,A); time.sleep(2.5); print('   then a file chosen',alive(),tabs(bar),page(None,'/up').evaluate('[got,sent]'))
        for i in range(12):
            q=page(None,'/up'); real(q,'#f'); h=dialog(6); h and choose(h,A if i%2 else B) ; time.sleep(.3 if i%3 else 1.5)
            if i%4==3: cmd(bar,'RELOAD'); time.sleep(1.5)
        time.sleep(3); print('12 more in a row',alive(),tabs(bar)); print('crash log',log()[-3:])
        q=page(None,'/up'); q.send(('Input.dispatchDragEvent',dict(type='dragEnter',x=120,y=40,data=dict(items=[],files=[A],dragOperationsMask=1))),('Input.dispatchDragEvent',dict(type='dragOver',x=120,y=40,data=dict(items=[],files=[A],dragOperationsMask=1))),('Input.dispatchDragEvent',dict(type='drop',x=120,y=40,data=dict(items=[],files=[A],dragOperationsMask=1)))); time.sleep(2); print('a file dropped on the field',q.evaluate('[got.at(-1),sent.at(-1)]'),alive())
        kill()
    go(f)
    REAL=os.path.abspath('up/ShunnoBrowser.exe'); OLD_COPY=os.path.abspath('up/ShunnoBrowser.old.exe'); UPENV=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)
    def published(port=False):
        if not os.path.exists('old.exe'): urllib.request.urlretrieve('https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe','old.exe')
        os.makedirs('up',exist_ok=True)
        for f in(REAL,OLD_COPY):
            for _ in range(20):
                try: os.path.exists(f) and os.remove(f); break
                except PermissionError: time.sleep(.5)
        b=open('old.exe','rb').read(); sw=b'--disable-features=msWebOOUI,msPdfOOUI'; pt=b'--remote-debugging-port=9222'.ljust(len(sw))
        open(REAL,'wb').write(b.replace(sw,pt) if port else b)   # the published program; with a port only where its data are read
    def swap(): os.rename(REAL,OLD_COPY); shutil.copy('new.exe',REAL)   # as the published updater does it
    SEE="""(()=>{const s=lastState,g=s.global;return {version:s.version,tabs:s.tabs.map((t,i)=>[t.title.slice(0,24),t.url.replace('http://bench.test:8088',''),!!t.pinned,t.group===undefined?null:t.group,i===s.active_tab]),groups:s.tab_groups.map(x=>[x.id,x.name,x.color,x.collapsed]),theme:g.theme_mode,conc:g.max_concurrent_downloads,engines:g.search_engines.map(x=>x.name),engine:g.active_search_engine,shortcuts:g.quick_shortcuts.map(x=>x.title),toggles:Object.entries(g).filter(x=>typeof x[1]==='boolean').map(x=>x[0]+'='+(x[1]?1:0)).join(' '),passwords:s.passwords.map(x=>[x.origin||x.site||x.host,x.username||x.user]),permissions:s.permissions,downloads:s.downloads.map(d=>[d.file_name,d.status,d.total_bytes,Math.round(d.downloaded_bytes/1048576)+' MB'])}})()"""
    def files():
        r={}
        for f in('bookmarks.json','history.json','session.json','tab_groups.json','site_policies.json','permissions.json','downloads_queue.json'):
            try: v=json.load(open(APP+'/'+f,encoding='utf8')); r[f]=len(v)
            except Exception as e: r[f]=type(e).__name__
        return r
    def bm():
        try: return [(b['title'],b['folder'],b['url'][22:]) for b in json.load(open(APP+'/bookmarks.json',encoding='utf8'))]
        except Exception as e: return repr(e)
    def f():
        sect('upgrade from the published v2.54.0')
        kill(); shutil.rmtree(APP,ignore_errors=True); published(True); print('profile empty',not os.path.exists(APP))
        a=subprocess.Popen([REAL],env=UPENV); wait(); bar=bar_of(); print('toolbar of the old one',bar is not None, bar and bar.evaluate('lastState.version'))
        cmd(bar,'SET_THEME:dark'); cmd(bar,'SET_MAX_CONCURRENT:5'); cmd(bar,'ADD_SEARCH_ENGINE:Lab|'+U+'/w?q=%s'); cmd(bar,'SHORTCUT_SAVE:'+json.dumps(dict(idx=-1,title='Short',url=U+'/w?short')))
        for k in('https_only','download_takeover','vertical_tabs','bookmarks_bar','auto_update'): cmd(bar,'TOGGLE_GLOBAL:'+k)
        cmd(bar,'FILTERS_USER_SAVE:bench.test##.labbox\n||player.test^*/plain.js$script'); time.sleep(1)
        cmd(bar,'PERM_SET:'+U+'|camera|block'); cmd(bar,'PERM_SET:'+V+'|notifications|allow')
        q=nav(None,bar,U+'/w?up1'); time.sleep(1); cmd(bar,'ADD_BOOKMARK:Work'); cmd(bar,'BOOKMARK_SAVE:'+json.dumps(dict(orig_url='',url=U+'/w?bm2',title='Second',folder='Favorites')))
        for i in range(2,5): cmd(bar,'NEW_TAB'); time.sleep(1.2); nav(None,bar,U+f'/w?up{i}'); time.sleep(.6)
        for i in range(8): nav(None,bar,U+f'/w?h{i%3}'); time.sleep(.3)
        for i in range(3): cmd(bar,'ZOOM_IN'); time.sleep(.3)
        cmd(bar,'TAB_GROUP_NEW:1'); time.sleep(.5); cmd(bar,'GROUP_EDIT:1|'+json.dumps(dict(name='Bank',color='#30D158'))); time.sleep(.3); cmd(bar,'TAB_GROUP_ADD:2|1'); time.sleep(.5); cmd(bar,'TOGGLE_PIN_TAB:3'); time.sleep(.8)
        try:
            cmd(bar,'NEW_TAB'); time.sleep(1.2); q=nav(None,bar,U+'/login'); time.sleep(1); q=page(None,'/login'); q.evaluate("const U=document.getElementById('u'),W=document.getElementById('p');U.value='naim';W.value='lab-word-1';for(const x of [U,W]){x.dispatchEvent(new Event('input',{bubbles:true}));x.dispatchEvent(new Event('change',{bubbles:true}))}"); q.click('#b'); time.sleep(2); print('offer to save',bar.evaluate('!!lastState.pw_offer')); cmd(bar,'PW_SAVE'); time.sleep(1.5)
        except Exception as e: print('login',repr(e)[:150],tabs(bar))
        q=nav(None,bar,U+'/dl'); time.sleep(1); cmd(bar,'ENQUEUE_DL:8|'+U+'/file/drip.bin?t=1'); time.sleep(4)
        d=bar.evaluate('lastState.downloads.map(d=>[d.id,d.status])'); print('download',d); [cmd(bar,f'DL_PAUSE:{x[0]}') for x in d]; time.sleep(2); cmd(bar,'STATE_FULL'); time.sleep(1)
        before=bar.evaluate(SEE); print('BEFORE',json.dumps(before)); shot('up_old'); print('files',files(),bm())
        q0=open(APP+'/downloads_queue.json',encoding='utf8').read() if os.path.exists(APP+'/downloads_queue.json') else ''; print('queue of the old one says',q0[:60].replace('\n',' '),'| cookie in it',('sid=1' in q0))
        swap(); t0=time.time(); c=subprocess.Popen([REAL,'--profile=default'],env=UPENV); cmd(bar,'WIN_CLOSE')
        while a.poll() is None and time.time()-t0<30: time.sleep(.02)
        print('old one ended after',round(time.time()-t0,2),'s'); time.sleep(4); wait(); bar=bar_of(); time.sleep(2); print('new one runs',c.poll() is None,'toolbar',bar is not None)
        cmd(bar,'STATE_FULL'); time.sleep(1); after=bar.evaluate(SEE); print('AFTER ',json.dumps(after)); shot('up_new'); print('files',files(),bm())
        for k in before:
            if before[k]!=after[k]: print('   differs:',k,json.dumps(before[k])[:700],'->',json.dumps(after[k])[:900])
        print('my rules kept',repr(open(APP+'/filters/user.txt',encoding='utf8').read()),'| old exe still there',os.path.exists(OLD_COPY)); print('history',bar.evaluate('typeof historyData!=="undefined"?historyData.length:null'),[h['url'][22:] for h in json.load(open(APP+'/history.json',encoding='utf8'))][:14])
        i=next((i for i,t in enumerate(after['tabs']) if t[1]=='/w?h1'),0); cmd(bar,f'SWITCH_TAB:{i}'); time.sleep(2.5); print('zoom of the site',bar.evaluate('[lastState.active_url,lastState.active_zoom]'))
        q=nav(None,bar,U+'/probe'); time.sleep(3); print('my rule works',q.evaluate('[...document.querySelectorAll(".labbox")].map(e=>getComputedStyle(e).display)'))
        d=bar.evaluate('lastState.downloads.map(d=>[d.id,d.status])'); UPD['fast']=b'1'; [cmd(bar,f'DL_RESUME:{x[0]}') for x in d]
        for _ in range(40):
            time.sleep(.5); d=bar.evaluate('lastState.downloads.map(d=>[d.status,d.saved_path,d.error_message])')
            if d and d[0][0] in('COMPLETED','FAILED'): break
        print('download goes on',d,'content right',[hashlib.sha256(open(x[1],'rb').read()).digest()==hashlib.sha256(BIG).digest() for x in d if x[1] and os.path.exists(x[1])]); UPD.pop('fast',None)
        cmd(bar,'WIN_CLOSE'); time.sleep(5); b=subprocess.Popen([REAL],env=UPENV); wait(); bar=bar_of(); time.sleep(2); again=bar.evaluate(SEE); print('started once more: tabs',len(again['tabs']),'groups',again['groups'],'old exe there',os.path.exists(OLD_COPY),'crash log',log()[-3:])
    go(f)
    def f():
        sect('many tabs: from the published v2.54.0 to this one')
        W=['https://en.wikipedia.org/wiki/Bangladesh','https://www.bbc.com/news','https://www.theguardian.com/international','https://github.com/servo/servo','https://developer.mozilla.org/en-US/docs/Web/JavaScript','https://docs.python.org/3/library/asyncio.html','https://news.ycombinator.com/']
        CLEAN={k:v for k,v in os.environ.items() if not k.startswith('WEBVIEW2')}
        for name,urls,turns in(('1 tab',[U+'/w?m1'],6),('8 tabs',[U+'/w?m1']+W,4),('30 tabs',[U+'/w?m1']+[U+f'/w?m{i}' for i in range(2,17)]+W*2,3)):
            r=[]
            for i in range(turns):
                kill(); shutil.rmtree(APP,ignore_errors=True); os.makedirs(APP,exist_ok=True); published(); json.dump(BASE,open(APP+'/global_settings.json','w')); json.dump([dict(title='t',url=u) for u in urls],open(APP+'/session.json','w'))
                a=subprocess.Popen([REAL],env=CLEAN); time.sleep(12 if len(urls)==1 else 25); h=int(open(APP+'/instance.hwnd').read()); swap(); n0=len(HITS)
                t0=time.time(); c=subprocess.Popen([REAL,'--profile=default'],env=CLEAN); time.sleep(.03*i); ctypes.windll.user32.PostMessageW(ctypes.c_void_p(h),0x10,0,0)
                while a.poll() is None and time.time()-t0<40: time.sleep(.02)
                t1=time.time()-t0; time.sleep(9); seen=[x[1]-t0 for x in HITS[n0:] if '/w?m1' in x[0]]; r.append(['new one runs' if c.poll() is None else 'NONE LEFT','old ended after',round(t1,2),'first page after',round(seen[0],2) if seen else None])
            print('  ',name); [print('     ',x) for x in r]
        kill()
    go(f)
    def f():
        sect('compare the published v2.54.0 and this one')
        urllib.request.urlretrieve('https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe','old.exe'); print('EXE size',os.path.getsize('old.exe'),os.path.getsize('new.exe'))
        W=['https://en.wikipedia.org/wiki/Bangladesh','https://www.bbc.com/news','https://www.theguardian.com/international','https://github.com/servo/servo','https://developer.mozilla.org/en-US/docs/Web/JavaScript','https://docs.python.org/3/library/asyncio.html','https://news.ycombinator.com/']
        for exe in('old.exe','new.exe'):
            kill(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); time.sleep(3); os.path.exists(APP+'/running') and os.remove(APP+'/running'); json.dump(BASE,open(APP+'/global_settings.json','w')); json.dump([dict(title='f',url=U+'/fs?report'+exe[:3])],open(APP+'/session.json','w')); n0=len(HITS); x=subprocess.Popen([os.path.abspath(exe)]); time.sleep(12)
            import ctypes.wintypes as wt; r=wt.RECT(); ctypes.windll.user32.GetWindowRect(ctypes.c_void_p(int(open(APP+'/instance.hwnd').read())),ctypes.byref(r)); ctypes.windll.user32.SetCursorPos(r.left+150,r.top+130); time.sleep(.3); ctypes.windll.user32.mouse_event(2,0,0,0,0); time.sleep(.1); ctypes.windll.user32.mouse_event(4,0,0,0,0); time.sleep(4); shot('video_'+exe[:3]); print('  ',exe,"a video's own full screen button: page width, height, screen width, height, full screen",[h[0].split('?')[1] for h in HITS[n0:] if '/report' in h[0]])
        for u in('/made?same','/made?pdf','file:///C:/labfiles/a%20page.html'):
            for exe in('old.exe','new.exe'):
                kill(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); time.sleep(3); json.dump([dict(title='f',url=u if u.startswith('file') else U+u)],open(APP+'/session.json','w')); x=subprocess.Popen([os.path.abspath(exe)]); time.sleep(14); print('  ',exe,u,'runs' if x.poll() is None else f'ended with {x.poll()&0xffffffff:#x}')
        for turn in range(2):
            for exe in('old.exe','new.exe'):
                kill(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); time.sleep(4)
                key=f'front{turn}{exe[:3]}'; os.path.exists(APP+'/running') and os.remove(APP+'/running'); json.dump([dict(title='f',url=U+'/w?'+key)]+[dict(title='t',url=u) for u in W],open(APP+'/session.json','w'))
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
    def f():
        sect('new58: backup')
        global bar
        ask=lambda q: q.evaluate('(document.getElementById("ask-scrim")||{}).classList?.contains("show")?document.getElementById("ask-card").innerText:null')
        ok=lambda q: (q.evaluate('document.querySelector("#ask-card .ok").click()'),time.sleep(.6))
        W=lambda q: q.evaluate('({passwords:lastState.passwords.map(p=>[p.origin,p.username]),bookmarks:lastState.bookmarks.map(b=>b.title),dark:lastState.global.theme_mode,vertical:lastState.global.vertical_tabs,rules:lastState.filters.user_rules,scripts:(lastState.user_scripts||[]).map(x=>[x.file_name,x.approved]),site:lastState.global.translate_to})')
        os.makedirs('C:/labfiles',exist_ok=True); open('C:/labfiles/pw.csv','w').write('name,url,username,password\na,https://a.example/,naim,first-secret\nb,https://b.example/login,other,second-secret\n')
        bar=fresh(); cmd(bar,'PW_IMPORT'); print('dialog',pick('C:\\labfiles\\pw.csv'));
        cmd(bar,'SET_THEME:dark'); cmd(bar,'SET_TRANSLATE_TO:bn'); cmd(bar,'TOGGLE_GLOBAL:vertical_tabs'); cmd(bar,'FILTERS_USER_SAVE:lab.example##.x'); os.makedirs(APP+'/scripts',exist_ok=True); open(APP+'/scripts/mine.js','w').write('// @match bench.test\nwindow.mine=1;'); time.sleep(3)
        nav(None,bar,U+'/w?bookmarked','bookmarked'); cmd(bar,'ADD_BOOKMARK'); time.sleep(1.5); before=W(bar); print('before',before)
        F='C:\\labfiles\\mine.shunnobackup'; os.path.exists(F) and os.remove(F)
        t0=time.time(); cmd(bar,'BACKUP_SAVE:a long password'); print('dialog',pick(F))
        for _ in range(40):
            if ask(bar): break
            time.sleep(.25)
        shot('backup_saved'); print('told',ask(bar),'after',round(time.time()-t0,1),'s'); ok(bar)
        if not os.path.exists(F):
            got=[x for r in (os.path.expanduser('~'),'C:/labfiles','D:/a') for x in glob.glob(r+'/**/*.shunnobackup',recursive=True)]; print('kept as',got); shutil.move(got[0],F)
        d=open(F,'rb').read(); print('file',len(d),d[:8],'secret readable',b'first-secret' in d or b'naim' in d)
        bar=fresh(wipe=('passwords.vault','bookmarks.json','global_settings.json','site_policies.json','permissions.json','filters/user.txt','scripts/mine.js')); time.sleep(2); print('a new PC',W(bar))
        cmd(bar,'BACKUP_OPEN'); print('dialog',pick('C:\\labfiles\\pw.csv')); time.sleep(1); print('another file:',ask(bar)); ok(bar)
        cmd(bar,'BACKUP_OPEN'); pick(F); time.sleep(1); print('asks',ask(bar)); shot('backup_ask'); bar.evaluate('document.getElementById("ask-f0").value="wrong password"'); ok(bar); time.sleep(2.5); print('wrong:',ask(bar),W(bar)['passwords'])
        bar.evaluate('document.getElementById("ask-f0").value="a long password"'); ok(bar); time.sleep(4); shot('backup_restored'); print('right:',ask(bar)); ok(bar); time.sleep(1); after=W(bar); print('after',after); print('SAME',{k:before[k]==after[k] for k in before})
        i=bar.evaluate('lastState.passwords.find(p=>p.username=="naim").id'); cmd(bar,f'PW_COPY:{i}'); time.sleep(2); print('the password itself',subprocess.run(['powershell','-c','Get-Clipboard'],capture_output=True,text=True).stdout.strip())
        cmd(bar,'BACKUP_OPEN'); pick(F); time.sleep(1); bar.evaluate('document.getElementById("ask-f0").value="a long password"'); ok(bar); time.sleep(4); print('a second time:',ask(bar)); ok(bar)
        bar=fresh(); time.sleep(2); print('script back',os.path.exists(APP+'/scripts/mine.js')); print('SAME after a restart',{k:before[k]==W(bar)[k] for k in before})
    go(f)
    def f():
        sect('new58: a page is no title bar')
        import ctypes.wintypes as wt; u=ctypes.windll.user32
        for exe in('old.exe','new.exe'):
            if exe=='old.exe' and not os.path.exists(exe): urllib.request.urlretrieve('https://github.com/asanaim/ShunnoBrowser/releases/latest/download/ShunnoBrowser.exe','old.exe')
            kill(); subprocess.run(['taskkill','/F','/T','/IM','old.exe'],capture_output=True); time.sleep(3); os.path.exists(APP+'/running') and os.remove(APP+'/running'); json.dump([dict(title='f',url=U+'/drag')],open(APP+'/session.json','w')); subprocess.Popen([os.path.abspath(exe)],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); time.sleep(13)
            h=ctypes.c_void_p(int(open(APP+'/instance.hwnd').read())); r=lambda: (lambda q:(u.GetWindowRect(h,ctypes.byref(q)),(q.left,q.top,q.right,q.bottom))[1])(wt.RECT()); a=r(); x,y=a[0]+500,a[1]+250
            u.SetCursorPos(x,y); time.sleep(.3); u.mouse_event(2,0,0,0,0)
            for k in range(12): u.SetCursorPos(x+k*10,y+k*5); time.sleep(.04)
            u.mouse_event(4,0,0,0,0); time.sleep(1); print('  ',exe,'before',a,'after a drag on the page',r(),'MOVED' if r()!=a else 'stays')
        kill(); global bar; bar=fresh()
    go(f)
    def f():
        sect('new58: translation')
        global bar; bar=bar_of(); A='[lastState.active_url,lastState.tabs[lastState.active_tab].title,document.getElementById("menu-translate-t").textContent]'
        for lang,u in(('bn','https://example.com/'),('de','https://www.rust-lang.org/tools/install')):
            cmd(bar,'SET_TRANSLATE_TO:'+lang); nav(None,bar,u,u[8:]); time.sleep(1); cmd(bar,'TRANSLATE:ok'); time.sleep(9); print(lang,bar.evaluate(A)); q=next((x for x in allpages() if 'translate' in x.url and x.url.startswith('http')),None)
            for x in allpages():
                if '.goog' in x.url[:80]: print('   ',x.url[:110],'|',repr((x.evaluate('document.body?document.body.innerText:""') or '')[-260:]))
            shot('translate_'+lang); cmd(bar,'TRANSLATE'); time.sleep(5); print('   original again',bar.evaluate(A))
        nav(None,bar,'http://127.0.0.1:8088/w?local','local'); cmd(bar,'TRANSLATE'); time.sleep(2); print('a page in the local network stays',bar.evaluate(A))
    go(f)
    def f():
        sect('new59: how fast a tab is made')
        import re as _re,statistics as st
        for turn in range(2):
            for own in(True,False):
                try: os.remove('out/trace.txt')
                except Exception: pass
                q=fresh(env2=dict(SHUNNO_LAB_OWN='1') if own else {}); n0=len(HITS)
                ts=[]
                for k in range(15):
                    t0=time.time(); cmd(q,f'NAV_NEW_TAB:{U}/w?made{turn}{int(own)}{k}'); t1=None
                    while time.time()-t0<6 and not t1: t1=next((h[1] for h in HITS if f'made{turn}{int(own)}{k}' in h[0] and h[0].endswith(f'{k}')),None); time.sleep(.002)
                    if t1: ts.append((t1-t0)*1000)
                    time.sleep(.6)
                ms=[float(x) for x in _re.findall(r'view made in ([\d.]+)',open('out/trace.txt').read())]
                print('  ','own engine each' if own else 'shared engine  ','| view made: middle',round(st.median(ms),1),'ms, slowest',max(ms),'of',len(ms),'| command to request: middle',round(st.median(ts),1),'ms of',len(ts))
        q=fresh(); cmd(q,'TOGGLE_GLOBAL:force_dark_pages'); time.sleep(1); cmd(q,f'NAV_NEW_TAB:{U}/w?afterdark'); time.sleep(4); print('a new tab after "Darken all sites" was changed',tabs(q),'asked for',any('afterdark' in h[0] for h in HITS)); cmd(q,'TOGGLE_GLOBAL:force_dark_pages'); time.sleep(1)
    go(f)
    def f():
        sect('race')
        def there(q):
            try: return q.evaluate('!!(document.documentElement&&document.querySelector("h1"))')
            except Exception: return False
        q0=fresh(); time.sleep(3); empty=0; longest=0; reqs=[]; shown=[]
        for k in range(150):
            u=(U if k%2 else V)+f'/w?race{k}x'; t0=time.time(); q=nav(None,q0,u,f'race{k}x'); t1=time.time(); had=there(q)
            if not had:
                empty+=1
                while time.time()-t1<3 and not there(q): pass
                longest=max(longest,time.time()-t1)
            h=next((x[1] for x in HITS if f'race{k}x' in x[0]),None); reqs.append((h-t0)*1000 if h else 9999)
            time.sleep(.15)
            try: v=q.evaluate('(()=>{const n=performance.getEntriesByType("navigation")[0];return n?[n.responseEnd-n.startTime,n.domContentLoadedEventEnd-n.startTime,n.loadEventEnd-n.startTime]:null})()')
            except Exception as e: v=None
            if v: shown.append(v)
        import statistics as st
        print('   never asked for',[k for k,x in enumerate(reqs) if x==9999],'\n   empty at first',empty,'of 150, longest',round(longest*1000),'ms | command to request: middle',round(st.median(reqs),1),'ms, 95th',round(sorted(reqs)[142],1),'| in the page: answer, read, loaded',[round(st.median(x),1) for x in zip(*shown)])
    go(f)
    kill()
