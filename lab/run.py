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
class S(http.server.ThreadingHTTPServer): daemon_threads=True; request_queue_size=128
    def handle_error(s,*a): pass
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
def yt(g,nav,name):
    rs=[]
    for i in range(6):
        nav('about:blank'); time.sleep(1.2); nav(YT+f'&t={i}'); t=time.time(); s=None
        while time.time()-t<20:
            try: s=g.evaluate(POLL)
            except Exception: time.sleep(.02); continue
            if s and 'watch' in s['url'] and s['load'] and s['title'] and s['playerreply']: break
            time.sleep(.025)
        if s: rs.append(s)
    med=lambda k: round(statistics.median([r[k] for r in rs[1:]])) if rs else None
    spa=[]
    for i in range(4):
        try:
            time.sleep(1.5); v=g.evaluate("""async()=>{const l=[...document.querySelectorAll('ytd-watch-next-secondary-results-renderer a[href*="/watch"], yt-lockup-view-model a[href*="/watch"]')].filter(a=>a.offsetParent);if(!l.length)return -1;const h=()=>((document.querySelector('ytd-watch-metadata h1')||{}).innerText||'');const was=h();const t=performance.now();l[%d%%l.length].click();return await new Promise(r=>{const f=()=>h()&&h()!==was?r(performance.now()-t):performance.now()-t>15000?r(-2):setTimeout(f,10);f()})}"""%(i+1)); spa.append(round(v))
        except Exception as e: spa.append(str(e)[:50])
    print('YT ',name,{k:med(k) for k in('ttfb','dcl','load','player','title')},'next video click',spa)
def bench(g,nav,name):
    nav('http://bench.test:8088/'); time.sleep(3); out=[]
    for _ in range(3): out.append(g.evaluate('run()'))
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
        g2='fetch("https://securepubads.g.doubleclick.net/tag/js/gpt.js",{mode:"no-cors"}).then(()=>"LOADED",()=>"blocked")'
        try:
            print('ad on youtube',g.evaluate(g2)); nav('https://example.com/'); time.sleep(3); print('ad after youtube on',g.url,g.evaluate(g2), 'taboola', g.evaluate('fetch("https://cdn.taboola.com/libtrc/x/loader.js",{mode:"no-cors"}).then(()=>"LOADED",()=>"blocked")'))
        except Exception as e: print('adcheck',str(e)[:200])
        def shot(n): ImageGrab.grab().save(f'out/{n}.png')
        bar.evaluate("send('WIN_MAXIMIZE')"); time.sleep(1.5); nav('https://www.wikipedia.org/'); time.sleep(4); bar.evaluate("toggleVtabsOpen()"); 
        for i in range(6): shot(f'rail{i}')
        time.sleep(1); shot('rail_open')
        bar.evaluate("openSettings('blocker')"); time.sleep(1.5); shot('blocker'); bar.evaluate("openBookmarks('history')"); time.sleep(1.2); shot('history'); print('state',bar.evaluate('[lastState.history.length,!!lastState.__partial,(document.getElementById("cb-lists").children.length)]'))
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
with sync_playwright() as p:
    ed=r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
    br=find(r'C:\Program Files*\BraveSoftware\Brave-Browser\Application\brave.exe',os.path.expandvars(r'%LOCALAPPDATA%\BraveSoftware\Brave-Browser\Application\brave.exe')); print('brave',br)
    for a in((lambda:sh(p,'old','',OLD)),(lambda:sh(p,'new','',full=False)),(lambda:sh(p,'new_noguard','noguard')),(lambda:sh(p,'new_noscriptlets','noscriptlets')),(lambda:sh(p,'new_bare','noguard noscriptlets')),(lambda:desk(p,'edge',ed)),(lambda:br and desk(p,'brave',br)),(lambda:sh(p,'old2','',OLD)),(lambda:sh(p,'new2','',full=True))):
        try: a()
        except Exception as e: print('FAILED',repr(e)[:400])
    kill()
