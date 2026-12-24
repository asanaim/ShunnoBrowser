import json,os,subprocess,time,threading,http.server,urllib.request,glob,statistics,collections
from playwright.sync_api import sync_playwright
from PIL import ImageGrab
APP=os.path.join(os.environ['LOCALAPPDATA'],'ShunnoBrowser'); EXE=os.path.abspath('new.exe'); OLD=os.path.abspath('old.exe')
BASE=dict(full_dark_mode=False,background_media_play=True,strip_tracking_params=True,block_popups=True,auto_pip_on_blur=False,auto_clean_completed=False,max_concurrent_downloads=3,on_queue_complete="NONE",custom_downloads_dir=None,save_passwords=True,auto_update=False,https_only=False,strict_tracking=False,auto_archive_hours=0,vertical_tabs=True,default_threads=16,speed_limit_bps=0,active_search_engine=0,search_engines=[dict(name="DuckDuckGo",query_url="https://duckduckgo.com/?q=%s")],quick_shortcuts=[dict(title="Wikipedia",url="https://www.wikipedia.org")])
HR='--host-resolver-rules="MAP bench.test 127.0.0.1"'
PAGE=b'''<!doctype html><title>b</title><script>
async function run(){const R={};let t=performance.now();
for(let i=0;i<200;i++)await (await fetch('/s?'+i)).text(); R.seq200=performance.now()-t;
t=performance.now(); for(let k=0;k<6;k++)await Promise.all([...Array(50)].map((_,i)=>fetch('/p?'+k+'_'+i).then(r=>r.text()))); R.par300=performance.now()-t;
let fb=[],tot=[];for(let i=0;i<25;i++){t=performance.now();const r=await fetch('/stream?'+i,{method:'POST',body:new Uint8Array(3000)});const rd=r.body.getReader();await rd.read();fb.push(performance.now()-t);while(!(await rd.read()).done);tot.push(performance.now()-t);}
fb.sort((a,b)=>a-b);tot.sort((a,b)=>a-b);R.post_first_byte=fb[12];R.post_total=tot[12];
t=performance.now();const r=await fetch('/big');const rd=r.body.getReader();let n=0;for(;;){const x=await rd.read();if(x.done)break;n+=x.value.length}R.big200MB=performance.now()-t;return R}
</script>'''
BLK=os.urandom(1<<20)
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def o(s,b,ct='text/plain'):
        s.send_response(200);s.send_header('Content-Type',ct);s.send_header('Cache-Control','no-store');s.send_header('Content-Length',str(len(b)));s.end_headers();s.wfile.write(b)
    def do_GET(s):
        if s.path.startswith('/big'):
            s.send_response(200);s.send_header('Content-Type','video/mp4');s.send_header('Content-Length',str(200<<20));s.end_headers()
            for _ in range(200): s.wfile.write(BLK)
        elif s.path=='/': s.o(PAGE,'text/html')
        else: s.o(b'x'*900)
    def do_POST(s):
        s.rfile.read(int(s.headers['Content-Length']));s.send_response(200);s.send_header('Content-Type','application/vnd.yt-ump');s.send_header('Transfer-Encoding','chunked');s.end_headers()
        for i in range(8): s.wfile.write(b'10000\r\n'+BLK[:65536]+b'\r\n');s.wfile.flush();time.sleep(.004)
        s.wfile.write(b'0\r\n\r\n')
    def log_message(s,*a):pass
class S(http.server.ThreadingHTTPServer): daemon_threads=True; request_queue_size=128; handle_error=lambda s,*a:None
threading.Thread(target=S(('127.0.0.1',8088),H).serve_forever,daemon=True).start()
def kill():
    for n in('new.exe','old.exe','msedgewebview2.exe','msedge.exe','brave.exe'): subprocess.run(['taskkill','/F','/T','/IM',n],capture_output=True)
    time.sleep(3)
def wait(port):
    for i in range(60):
        try: urllib.request.urlopen(f'http://127.0.0.1:{port}/json/version',timeout=2); time.sleep(3); return
        except Exception: time.sleep(1)
    raise RuntimeError('no port')
def shunno(net,log,exe=EXE):
    kill(); os.makedirs(APP,exist_ok=True); json.dump(BASE,open(APP+'/global_settings.json','w'))
    subprocess.Popen([exe],env=dict(os.environ,SHUNNO_LAB_NET=net,SHUNNO_LAB_LOG=os.path.abspath(f'out/{log}.txt'),SHUNNO_LAB_ARGS='--remote-debugging-port=9222 '+HR)); wait(9222)
def pages(b):
    bar=t=None
    for p in [p for c in b.contexts for p in c.pages]:
        try:
            if p.evaluate('typeof window.renderChromeState==="function"'): bar=p
            else: t=p
        except Exception: pass
    return bar,t
YT='https://www.youtube.com/watch?v=kJQP7kiw5Fk'
POLL='''()=>{const n=performance.getEntriesByType('navigation')[0];const m=document.getElementById('movie_player');if(!n||!m||!window.__a){window.__a=window.__a||performance.now();}if(m&&!window.__pl)window.__pl=performance.now();const w=document.querySelector('ytd-watch-metadata h1');if(w&&w.innerText&&!window.__ti)window.__ti=performance.now();const e=document.querySelector('.ytp-error');if(e&&!window.__er)window.__er=performance.now();return n?{ttfb:n.responseStart,dcl:n.domContentLoadedEventEnd,load:n.loadEventEnd,player:window.__pl||0,title:window.__ti||0,playerreply:window.__er||0,n:performance.getEntriesByType('resource').length,url:location.href}:null}'''
CLICK="""async(k)=>{const sel='ytd-watch-next-secondary-results-renderer a[href*="/watch"], yt-lockup-view-model a[href*="/watch"]';const t0=performance.now();let l=[];while(performance.now()-t0<9000){l=[...document.querySelectorAll(sel)].filter(a=>a.offsetParent&&!a.href.includes('list='));if(l.length>3)break;await new Promise(r=>setTimeout(r,100))}if(l.length<2)return -1;await new Promise(r=>setTimeout(r,2500));const h=()=>((document.querySelector('ytd-watch-metadata h1')||{}).innerText||'');const was=h();const t=performance.now();l[k%l.length].click();return await new Promise(r=>{const f=()=>h()&&h()!==was?r(performance.now()-t):performance.now()-t>12000?r(-2):setTimeout(f,8);f()})}"""
def prof(g,name,k):
    c=g.context.new_cdp_session(g); c.send('Profiler.enable'); c.send('Profiler.setSamplingInterval',{'interval':500}); c.send('Profiler.start'); ms=g.evaluate(CLICK,k); P=c.send('Profiler.stop')['profile']; json.dump(P,open(f'out/prof_{name}_{k}.json','w')); return round(ms)
def nettl(g,name):
    c=g.context.new_cdp_session(g); c.send('Network.enable'); ev={}; t0=[None]
    def rq(e):
        u=e['request']['url']
        if t0[0] is None: t0[0]=e['timestamp']
        if 'youtubei' in u or 'videoplayback' in u or '/watch' in u: ev[e['requestId']]=[u.split('?')[0][-40:],e['type'],round((e['timestamp']-t0[0])*1e3),None,None,None]
    def rs(e):
        if e['requestId'] in ev: ev[e['requestId']][3]=round((e['timestamp']-t0[0])*1e3)
    def da(e):
        x=ev.get(e['requestId'])
        if x and x[4] is None: x[4]=round((e['timestamp']-t0[0])*1e3)
    def fi(e):
        if e['requestId'] in ev: ev[e['requestId']][5]=round((e['timestamp']-t0[0])*1e3)
    c.on('Network.requestWillBeSent',rq); c.on('Network.responseReceived',rs); c.on('Network.dataReceived',da); c.on('Network.loadingFinished',fi)
    ms=g.evaluate(CLICK,3); time.sleep(1); print('  timeline',name,'title at',round(ms),'[url,type,sent,headers,first data,end]')
    for x in list(ev.values())[:16]: print('     ',x)
    c.detach()
def yt(g,nav,name):
    rs=[]; cl=[]
    for i in range(7):
        nav('about:blank'); time.sleep(1); nav(YT+f'&t={i}'); t=time.time(); s=None
        while time.time()-t<15:
            try: s=g.evaluate(POLL)
            except Exception: time.sleep(.02); continue
            if s and 'watch' in s['url'] and s['load'] and s['title']: break
            time.sleep(.025)
        if s: rs.append(s)
        try: cl.append(round(g.evaluate(CLICK,i)))
        except Exception as e: cl.append(str(e)[:40])
    try: nettl(g,name)
    except Exception as e: print('tl',str(e)[:100])
    med=lambda k: round(statistics.median([x[k] for x in rs[1:]])) if rs else None
    ok=[c for c in cl[1:] if isinstance(c,int) and c>0]
    print('YT ',name,{k:med(k) for k in('ttfb','dcl','load','player','title')},'click',round(statistics.median(ok)) if ok else None,cl)
def bench(g,nav,name):
    nav('http://bench.test:8088/'); time.sleep(3); out=[]
    for _ in range(2): out.append(g.evaluate('run()'))
    print('NET',name,{k:round(statistics.median([o[k] for o in out]),1) for k in out[0]})
def desk(p,name,ex):
    kill(); subprocess.Popen([ex,'--remote-debugging-port=9333','--user-data-dir='+os.path.abspath('prof_'+name),'--no-first-run','--host-resolver-rules=MAP bench.test 127.0.0.1','about:blank']); wait(9333)
    b=p.chromium.connect_over_cdp('http://127.0.0.1:9333'); g=b.contexts[0].new_page()
    def nav(u):
        try: g.goto(u,wait_until='commit')
        except Exception as e: print(str(e)[:80])
    if name=='brave': time.sleep(40)
    bench(g,nav,name); yt(g,nav,name); b.close()
def sh(p,name,net,exe=EXE,full=False):
    shunno(net,'ui_'+name,exe)
    for i in range(60):
        if os.path.exists(APP+'/filters/resources.json') and glob.glob(APP+'/filters/engine-*'): break
        time.sleep(1)
    if i: time.sleep(10)
    b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); bar,g=pages(b)
    nav=lambda u: bar.evaluate('u=>send("NAV:"+u)',u) if u!='about:blank' else g.goto(u)
    bench(g,nav,name); yt(g,nav,name)
    if full:
        def ad():
            got=[]; f=lambda x: got.append((x.url[:52],x.status)); g.on('response',f)
            for u in('https://googleads.g.doubleclick.net/pagead/id','https://static.doubleclick.net/instream/ad_status.js','https://cdn.taboola.com/libtrc/x/loader.js'): g.evaluate('u=>{fetch(u,{mode:"no-cors"}).catch(()=>0)}',u)
            time.sleep(2); g.remove_listener('response',f); return [x for x in got if 'doubleclick' in x[0] or 'taboola' in x[0]]
        try: print('ads on',g.url[:40],ad()); nav('https://example.com/'); time.sleep(4); print('ads on',g.url,ad())
        except Exception as e: print('adcheck',str(e)[:200])
        def shot(n): ImageGrab.grab().save(f'out/{n}.png')
        bar.evaluate("send('WIN_MAXIMIZE')"); time.sleep(1.5); nav('https://www.wikipedia.org/'); time.sleep(4); bar.evaluate("toggleVtabsOpen()"); 
        for i in range(6): shot(f'rail{i}')
        time.sleep(1); shot('rail_open')
        bar.evaluate("openSettings('blocker')"); time.sleep(1.5); shot('blocker'); bar.evaluate("closeDrawer()"); time.sleep(.6); bar.evaluate("openBookmarks('history')"); time.sleep(1.2); shot('history'); print('state',bar.evaluate('[lastState.history.length,!!lastState.__partial,(document.getElementById("cb-lists").children.length)]'))
    b.close(); f=f'out/ui_{name}.txt'
    if os.path.exists(f):
        L=[l for l in open(f,encoding='utf8',errors='replace')]; print('   last net',[l.strip() for l in L if l.startswith('NET')][-1:]); 
        c=collections.defaultdict(list)
        for l in L:
            if not l.startswith('NET'): a=l.rsplit(' (net',1)[0].rsplit(' ',1); c[a[0]].append(int(a[1][:-2])/1000)
        for k,v in sorted(c.items(),key=lambda x:-sum(x[1]))[:14]: print('    UI',k,'n',len(v),'sum ms',round(sum(v)),'max',round(max(v),1))
def find(*g):
    for x in g:
        h=glob.glob(x)
        if h: return h[0]
import ctypes
from ctypes import wintypes as W
U=ctypes.windll.user32; U.SetProcessDPIAware()
def rect(h):
    r=W.RECT(); U.GetWindowRect(h,ctypes.byref(r)); return r.left,r.top,r.right-r.left,r.bottom-r.top
def shunno_wins():
    out=[]
    @ctypes.WINFUNCTYPE(ctypes.c_bool,W.HWND,W.LPARAM)
    def cb(h,l):
        b=ctypes.create_unicode_buffer(200); U.GetWindowTextW(h,b,200); q=rect(h)
        if U.IsWindowVisible(h) and 'hunno' in b.value and q[2]>300: out.append((h,b.value))
        return True
    U.EnumWindows(cb,0); return out
def shot(n): time.sleep(.6); ImageGrab.grab().save(f'out/{n}.png')
def drag(x,y,dx,dy):
    U.SetCursorPos(int(x),int(y)); time.sleep(.1); U.mouse_event(2,0,0,0,0)
    for k in range(1,21): U.SetCursorPos(int(x+dx*k/20),int(y+dy*k/20)); time.sleep(.012)
    U.mouse_event(4,0,0,0,0); time.sleep(.2)
with sync_playwright() as p:
    shunno('','ui_c'); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); bar=None
    for _ in range(30):
        bar=pages(b)[0]
        if bar: break
        time.sleep(1)
    w=shunno_wins(); print('windows',w); h=w[0][0]
    U.ShowWindow(h,9); time.sleep(1); U.SetWindowPos(h,0,200,80,1300,820,0x40); U.SetForegroundWindow(h); time.sleep(1); print('window',rect(h))
    bar.evaluate('u=>send("NAV:"+u)','https://example.com/'); time.sleep(5); shot('c_plain')
    def halo():
        out=[]
        @ctypes.WINFUNCTYPE(ctypes.c_bool,W.HWND,W.LPARAM)
        def cb(q,l):
            b=ctypes.create_unicode_buffer(60); U.GetClassNameW(q,b,60)
            if b.value=='ShunnoWindowShadow': out.append((rect(q),bool(U.IsWindowVisible(q)),U.GetWindow(h,2)==q))
            return True
        U.EnumWindows(cb,0); return out
    G=ctypes.windll.gdi32
    def rgn():
        a=G.CreateRectRgn(0,0,0,0); return U.GetWindowRgn(h,a)
    print('normal',halo(),'region',rgn())
    bar.evaluate("openSettings('general')"); time.sleep(.6); shot('c_settings'); bar.keyboard.press('Escape'); time.sleep(.4)
    bar.evaluate("toggleDrawer('controls',document.getElementById('btn-controls'))"); shot('c_menu'); bar.keyboard.press('Escape'); time.sleep(.4)
    t=[]
    for k in range(60):
        a=time.perf_counter(); U.SetWindowPos(h,0,200,80,1300+k*4,820+k*2,0x14); t.append((time.perf_counter()-a)*1e3)
    t.sort(); print('one resize step ms: median',round(t[30],1),'p95',round(t[57],1)); time.sleep(1); shot('c_bigger'); print('after resize',rect(h),halo())
    t=[]
    for k in range(60):
        a=time.perf_counter(); U.SetWindowPos(h,0,200+k*3,80+k,0,0,0x15); t.append((time.perf_counter()-a)*1e3)
    t.sort(); print('one move step ms: median',round(t[30],1),'p95',round(t[57],1),rect(h),halo())
    U.ShowWindow(h,3); time.sleep(1.5); shot('c_max'); print('maximized',halo(),'region',rgn())
    U.ShowWindow(h,9); time.sleep(1.5); print('restored',rect(h),halo(),'region',rgn())
    U.ShowWindow(h,6); time.sleep(1); shot('c_min'); print('minimized',halo()); U.ShowWindow(h,9); time.sleep(1.5); print('back',halo(),'region',rgn())
    U.SetForegroundWindow(h); time.sleep(.5)
    def fg(n):
        q=U.GetForegroundWindow(); b=ctypes.create_unicode_buffer(80); U.GetClassNameW(q,b,80); t=ctypes.create_unicode_buffer(80); U.GetWindowTextW(q,t,80); print(n,'ours' if q==h else (q,h,b.value,t.value))
    fg('foreground after restore')
    class GI(ctypes.Structure): _fields_=[('s',W.DWORD),('f',W.DWORD),('a',W.HWND),('fo',W.HWND),('c',W.HWND),('m',W.HWND),('mv',W.HWND),('ca',W.HWND),('r',W.RECT)]
    q=rect(h); U.SetCursorPos(q[0]+700,q[1]+500); time.sleep(.2); U.mouse_event(2,0,0,0,0); U.mouse_event(4,0,0,0,0); time.sleep(.6); fg('after a click in the page')
    U.WindowFromPoint.argtypes=[W.POINT]; hit=U.WindowFromPoint(W.POINT(q[0]+700,q[1]+500)); print('under the pointer',hit,U.GetAncestor(hit,2)==h)
    hw=shunno_wins(); print('windows',hw)
    U.keybd_event(0x5B,0,0,0); U.keybd_event(0x25,0,0,0); U.keybd_event(0x25,0,2,0); U.keybd_event(0x5B,0,2,0); time.sleep(2); shot('c_snap'); print('snapped',rect(h),halo(),'region',rgn())
    U.keybd_event(0x1B,0,0,0); U.keybd_event(0x1B,0,2,0); U.ShowWindow(h,9); U.SetWindowPos(h,0,200,80,1300,820,0x40); time.sleep(1.5)
    bar.evaluate("send('TOGGLE_FULLSCREEN')"); time.sleep(2.5); print('full screen',rect(h),halo(),'region',rgn()); shot('c_full'); bar.evaluate("send('TOGGLE_FULLSCREEN')"); time.sleep(2.5); print('left',rect(h),halo(),'region',rgn())
    bar.evaluate("send('TOGGLE_GLOBAL:full_dark')"); time.sleep(2); shot('c_dark')
    bar.evaluate("send('TOGGLE_GLOBAL:vertical_tabs')"); time.sleep(1.5); shot('c_dark_tabs')
    x,y,w1,h1=rect(h); drag(x+w1-22,y+h1-2,-120,-90); print('resized by the corner',rect(h)); drag(x+500,y+16,80,60); time.sleep(1); print('moved',rect(h),halo()); shot('c_end')
    bar.evaluate("send('NEW_WINDOW')"); time.sleep(5); print('two windows',len(shunno_wins()),halo()); shot('c_two')
    for q,_ in shunno_wins():
        if q!=h: U.PostMessageW(q,0x10,0,0)
    time.sleep(2); print('one closed',halo()); kill()

def steps(name):
    with sync_playwright() as p:
        shunno('','ui_'+name); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222')
        for _ in range(30):
            if pages(b)[0]: break
            time.sleep(1)
        h=shunno_wins()[0][0]; U.ShowWindow(h,9); time.sleep(1); U.SetWindowPos(h,0,200,80,1300,820,0x40); time.sleep(2); pages(b)[0].evaluate('u=>send("NAV:"+u)','https://example.com/'); time.sleep(5)
        for rnd in(1,2):
            t=[]
            for k in range(60): a=time.perf_counter(); U.SetWindowPos(h,0,200,80,1300+k*4,820+k*2,0x14); t.append((time.perf_counter()-a)*1e3); time.sleep(.02)
            t.sort(); print(name,'resize step ms median',round(t[30],1),'p95',round(t[57],1))
        kill()
steps('shape'); os.environ['SHUNNO_LAB_NOSHAPE']='1'; steps('noshape'); del os.environ['SHUNNO_LAB_NOSHAPE']; steps('shape again')

os.environ['SHUNNO_LAB_NOSHAPE']='1'
with sync_playwright() as p:
    shunno('','ui_f'); time.sleep(8); h=shunno_wins()[0][0]; fg('noshape at start'); U.ShowWindow(h,6); time.sleep(1); U.ShowWindow(h,9); time.sleep(1.5); fg('noshape after restore')
    q=rect(h); U.SetCursorPos(q[0]+700,q[1]+500); time.sleep(.2); U.mouse_event(2,0,0,0,0); U.mouse_event(4,0,0,0,0); time.sleep(.6); fg('noshape after a click')
    kill()
