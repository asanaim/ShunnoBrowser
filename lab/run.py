import sys; sys.stdout.reconfigure(encoding="utf8",errors="replace")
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
HITS=[]
BLK=os.urandom(1<<20)
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def o(s,b,ct='text/plain'):
        s.send_response(200);s.send_header('Content-Type',ct);s.send_header('Cache-Control','no-store');s.send_header('Content-Length',str(len(b)));s.end_headers();s.wfile.write(b)
    def do_GET(s):
        if s.path.startswith('/big'):
            s.send_response(200);s.send_header('Content-Type','video/mp4');s.send_header('Content-Length',str(200<<20));s.end_headers()
            for _ in range(200): s.wfile.write(BLK)
        elif s.path.startswith('/w'): HITS.append((s.path,time.time())); s.o(b'<title>wake</title><body style="height:9000px;margin:0;background:#cfe8cf"><div style="background:#c00;height:12px"></div><h1>wake</h1>'+b'<p>line</p>'*150,'text/html')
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
import psutil,re,base64
def tree(names):
    ps=[]
    for q in psutil.process_iter(['name']):
        if (q.info['name'] or '').lower() in names: ps.append(q)
    return ps
def mem(label,names):
    best=None
    for _ in range(3):
        t=n=c=0
        for q in tree(names):
            try: t+=q.memory_full_info().uss; c+=q.memory_info().private; n+=1
            except Exception: pass
        best=(t,n,c) if best is None or t<best[0] else best; time.sleep(2)
    print(f'MEM {label}: {best[0]/1048576:.0f} MB private in RAM, {best[2]/1048576:.0f} MB reserved in all, {best[1]} processes'); return best
SH=('new.exe','msedgewebview2.exe')
URLS=['https://en.wikipedia.org/wiki/Bangladesh','https://www.bbc.com/news','https://www.theguardian.com/international','https://github.com/servo/servo','https://developer.mozilla.org/en-US/docs/Web/JavaScript','https://docs.python.org/3/library/asyncio.html','https://www.youtube.com/watch?v=kJQP7kiw5Fk','https://www.thedailystar.net/','https://www.prothomalo.com/','https://news.ycombinator.com/']
WAKE='http://bench.test:8088/w'
def shot(n): time.sleep(.8); ImageGrab.grab().save(f'out/{n}.png')
def lab(**k):
    for a,v in k.items(): open(f'lab_{a}.txt','w').write(str(v))
def st(bar): return bar.evaluate("lastState.tabs.map((t,i)=>[i,t.title.slice(0,28),t.sleeping])")
lab(LOW=999999,PAUSE=999999,UNLOAD=999999)
def ptabs(b):
    out={}
    for q in [q for c in b.contexts for q in c.pages]:
        try: out[q.url[:60]]=q
        except Exception: pass
    return out
with sync_playwright() as p:
    BASE['vertical_tabs']=False; shunno('','ui_m')
    for i in range(90):
        if os.path.exists(APP+'/filters/resources.json') and glob.glob(APP+'/filters/engine-*'): break
        time.sleep(1)
    time.sleep(15)
    def conn():
        b=p.chromium.connect_over_cdp('http://127.0.0.1:9222')
        for _ in range(20):
            bar=pages(b)[0]
            if bar: return b,bar
            time.sleep(1)
    AD=['https://googleads.g.doubleclick.net/pagead/id','https://static.doubleclick.net/instream/ad_status.js','https://www.googletagmanager.com/gtag/js?id=G-1','https://www.youtube.com/robots.txt']
    def check(label,part):
        b,bar=conn(); g=next(q for k,q in ptabs(b).items() if part in k); got=[]
        g.on('response',lambda x:got.append((x.url[8:44],x.status))); g.on('requestfailed',lambda x:got.append((x.url[8:44],str(x.failure)[:40])))
        for u in AD: g.evaluate("u=>{fetch(u,{mode:'no-cors',cache:'no-store'}).catch(()=>0)}",u)
        time.sleep(3); print(label,g.url[:45],[x for x in got if any(z in x[0] for z in('doubleclick','tagmanager','robots'))]); b.close()
    b,bar=conn()
    for u in ('https://www.youtube.com/watch?v=kJQP7kiw5Fk','https://docs.python.org/3/library/asyncio.html','https://example.com/'): bar.evaluate('u=>send("NAV_NEW_TAB:"+u)',u); time.sleep(8)
    print(st(bar)); b.close()
    def sw(i,w=7):
        b,bar=conn(); bar.evaluate("i=>{setTimeout(()=>send('SWITCH_TAB:'+i),1000)}",i); b.close(); time.sleep(w+1)
    n=0
    sw(0); check('fresh','youtube'); sw(1); check('fresh','docs.python'); sw(2)
    lab(LOW=1,PAUSE=1); time.sleep(20); lab(UNLOAD=1); time.sleep(15); lab(LOW=999999,PAUSE=999999,UNLOAD=999999); b,bar=conn(); print('loaded',list(ptabs(b))); b.close()
    sw(0); check('loaded again','youtube'); sw(1); check('loaded again','docs.python')
    kill()
