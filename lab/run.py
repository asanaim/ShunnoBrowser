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
        elif s.path.startswith('/w'): HITS.append((s.path,time.time())); s.o(b'<title>wake</title><h1>wake</h1>','text/html')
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
    b,bar=conn(); mem('Shunno, one empty tab',SH)
    for u in [WAKE]+URLS: bar.evaluate('u=>send("NAV_NEW_TAB:"+u)',u); time.sleep(7)
    t=ptabs(b); print('open',list(t))
    f=lambda s:next(q for k,q in ptabs(b).items() if s in k)
    f('wikipedia').evaluate("scrollTo(0,6000);sessionStorage.setItem('shunnotest','kept')")
    f('docs.python').evaluate("location.href='https://docs.python.org/3/library/threading.html'"); time.sleep(4)
    m=f('developer.mozilla'); m.evaluate("(()=>{const e=document.createElement('textarea');e.id='zz';document.body.prepend(e)})()")
    idx={x[1]:x[0] for x in st(bar)}; print(st(bar))
    mi=[i for i,x in enumerate(st(bar)) if 'JavaScript' in x[1]][0]; bar.evaluate(f"send('SWITCH_TAB:{mi}')"); time.sleep(1.5); m.click('#zz'); m.keyboard.type('unsaved words'); time.sleep(.5)
    bar.evaluate(f"send('SWITCH_TAB:{len(st(bar))-1}')"); time.sleep(1); b.close()
    time.sleep(30); mem('Shunno, 10 tabs, all awake',SH)
    lab(LOW=1); time.sleep(20); mem('Shunno, background tabs low memory',SH)
    lab(PAUSE=1); time.sleep(25); mem('Shunno, background tabs paused',SH)
    lab(UNLOAD=1); time.sleep(25); mem('Shunno, background tabs unloaded',SH); shot('m_unloaded')
    lab(LOW=999999,PAUSE=999999,UNLOAD=999999); b,bar=conn(); print('still loaded',[k for k in ptabs(b) if k.startswith('http')]); s=st(bar); print(s)
    wi=[i for i,x in enumerate(s) if 'Bangladesh' in x[1]][0]; t0=time.time(); bar.evaluate(f"send('SWITCH_TAB:{wi}')")
    for _ in range(60):
        try:
            w0=f('wikipedia')
            w=w0
            if w.evaluate("document.readyState")=='complete': break
        except Exception: pass
        time.sleep(.1)
    print('pages now',[k for k in ptabs(b)]); print(st(bar)[wi],bar.evaluate('lastState.active_tab_idx')); shot('m_back0'); time.sleep(5); print('pages later',[k for k in ptabs(b)])
    if 'w' not in globals():
        b.close(); b,bar=conn(); print('after a new connection',[k for k in ptabs(b)]); w=f('wikipedia')
    print('wikipedia back after s',round(time.time()-t0,2)); time.sleep(2); print('scroll',w.evaluate('scrollY'),'session',w.evaluate("sessionStorage.getItem('shunnotest')")); shot('m_back'); print(st(bar)[wi])
    w.evaluate("sessionStorage.clear();scrollTo(0,0);setTimeout(()=>location.reload(),50)"); time.sleep(8); w=f('wikipedia'); print('after a reload: scroll',w.evaluate('scrollY'),'session',w.evaluate("sessionStorage.getItem('shunnotest')"),'(0 and None: restored only once)')
    di=[i for i,x in enumerate(st(bar)) if 'threading' in x[1].lower() or 'docs.python' in x[1].lower()]; print('python tab',di)
    if di:
        bar.evaluate(f"send('SWITCH_TAB:{di[0]}')"); time.sleep(4); print('at',f('docs.python').url); bar.evaluate("send('BACK')"); time.sleep(4); print('back to',f('docs.python').url); bar.evaluate("send('BACK')"); time.sleep(2); print('back again',f('docs.python').url)
        f('docs.python').evaluate("location.href='https://docs.python.org/3/library/os.html'"); time.sleep(3); bar.evaluate("send('BACK')"); time.sleep(3); print('forward then back',f('docs.python').url)
    bar.evaluate(f"send('SWITCH_TAB:{mi}')"); time.sleep(1.5); print('typed text',f('developer.mozilla').evaluate("document.getElementById('zz').value"))
    yi=[i for i,x in enumerate(st(bar)) if 'YouTube' in x[1] or 'youtube' in x[1].lower() or 'Despacito' in x[1]]; print('yt',yi)
    if yi: bar.evaluate(f"send('SWITCH_TAB:{yi[0]}')"); time.sleep(8); shot('m_yt'); print('yt url',f('youtube').url)
    ads=[]; g=f('youtube') if yi else w; g.on('response',lambda x:ads.append((x.url[8:40],x.status))); g.evaluate("fetch('https://googleads.g.doubleclick.net/pagead/id',{mode:'no-cors'}).catch(()=>0)"); time.sleep(2); print('blocking works in a tab loaded again',[a for a in ads if 'doubleclick' in a[0]])
    lab(LOW=999999,PAUSE=999999,UNLOAD=999999); b.close(); print('running',subprocess.run('tasklist /FI "IMAGENAME eq new.exe"',capture_output=True,text=True).stdout[-90:]); kill()
    # How long until a tab asks its server for the page, with no debugger attached: loaded again, and simply new
    shunno('','ui_k'); time.sleep(20); b,bar=conn()
    for k in range(6): bar.evaluate('u=>send("NAV_NEW_TAB:"+u)',WAKE+'?'+str(k)); time.sleep(2)
    bar.evaluate('send("NAV_NEW_TAB:https://example.com/")'); time.sleep(4); b.close(); lab(LOW=1,PAUSE=1); time.sleep(20); lab(UNLOAD=1); time.sleep(15); lab(LOW=999999,PAUSE=999999,UNLOAD=999999)
    b,bar=conn(); print('before',st(bar),len(ptabs(b))); HITS.clear()
    t0=time.time(); bar.evaluate("[0,1,2,3].forEach(k=>setTimeout(()=>{send('SWITCH_TAB:'+(k+1))},4000+k*5000))"); b.close(); time.sleep(26); print('loaded again: request after s',[round(t-t0-4-5*k,2) for k,(u,t) in enumerate(HITS)],[u for u,_ in HITS])
    b,bar=conn(); HITS.clear(); t0=time.time(); bar.evaluate("[0,1,2,3].forEach(k=>setTimeout(()=>{send('NAV_NEW_TAB:'+'"+WAKE+"?n'+k)},4000+k*5000))"); b.close(); time.sleep(26); print('new tab: request after s',[round(t-t0-4-5*k,2) for k,(u,t) in enumerate(HITS)])
    kill()
    # Brave, Edge: the same ten pages
    for name,exe,ns in(('Brave',next(iter(glob.glob('C:/Program Files*/BraveSoftware/Brave-Browser/Application/brave.exe')),None),('brave.exe',)),('Edge',next(iter(glob.glob('C:/Program Files*/Microsoft/Edge/Application/msedge.exe')),None),('msedge.exe',))):
        if not exe: print(name,'missing'); continue
        kill(); prof=os.path.abspath('prof_'+name); subprocess.Popen([exe,'--remote-debugging-port=9222','--user-data-dir='+prof,'--no-first-run','--no-default-browser-check','about:blank']); wait(9222); time.sleep(40 if name=='Brave' else 8)
        mem(name+', one empty tab',ns); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); c=b.contexts[0]
        for u in URLS:
            q=c.new_page()
            try: q.goto(u,wait_until='commit',timeout=20000)
            except Exception as e: print(name,u,str(e)[:60])
            time.sleep(7)
        b.close(); time.sleep(30); mem(name+', 10 tabs, all awake',ns); kill()
# Servo
def api(u): return json.load(urllib.request.urlopen(urllib.request.Request(u,headers={'User-Agent':'lab'}),timeout=60))
try:
    rel=[x for x in api('https://api.github.com/repos/servo/servo/releases?per_page=12') if not x['draft']]
    print('servo releases',[(x['tag_name'],x['published_at'][:10]) for x in rel][:6])
    hit=next((x,a) for x in rel for a in x['assets'] if 'windows' in a['name'].lower() and a['name'].endswith(('.zip','.exe')))
    print('servo asset',hit[0]['tag_name'],[(a['name'],a['size']>>20) for a in hit[0]['assets'] if 'windows' in a['name'].lower()])
    a=next((a for a in hit[0]['assets'] if 'windows' in a['name'].lower() and a['name'].endswith('.zip')),hit[1]); os.makedirs('servo',exist_ok=True); fn='servo/'+a['name']; urllib.request.urlretrieve(a['browser_download_url'],fn)
    if fn.endswith('.zip'):
        import zipfile; zipfile.ZipFile(fn).extractall('servo')
    else: subprocess.run([os.path.abspath(fn),'/S','/quiet','/norestart'],timeout=240)
    ex=[x for x in glob.glob('servo/**/*.exe',recursive=True)+glob.glob('C:/Program Files*/Servo/**/*.exe',recursive=True)+glob.glob(os.environ['LOCALAPPDATA']+'/**/servo*.exe',recursive=True) if re.search(r'servo(shell)?\.exe$',x,re.I)]
    print('servo exe',ex,[round(sum(os.path.getsize(os.path.join(d,f)) for d,_,fs in os.walk(os.path.dirname(x)) for f in fs)/1048576) for x in ex],'MB on disk')
    exe=os.path.abspath(ex[0]); nm=(os.path.basename(exe).lower(),)
    log=open('out/servo_log.txt','w'); pr=subprocess.Popen([exe,'--webdriver=7000','about:blank'],stdout=log,stderr=log); time.sleep(12); print('servo runs',pr.poll())
    def wd(m,u,d=None):
        q=urllib.request.Request('http://127.0.0.1:7000'+u,method=m,data=None if d is None else json.dumps(d).encode(),headers={'Content-Type':'application/json'}); return json.load(urllib.request.urlopen(q,timeout=45))['value']
    mem('Servo, one empty tab',nm); sid=wd('POST','/session',{'capabilities':{}})['sessionId']; S0='/session/'+sid
    for k,u in enumerate(URLS):
        try:
            if k: h=wd('POST',S0+'/window/new',{'type':'tab'}); wd('POST',S0+'/window',{'handle':h['handle']})
            t0=time.time()
            try: wd('POST',S0+'/url',{'url':u})
            except Exception as e: print('  servo load',u,str(e)[:70])
            dt=time.time()-t0; time.sleep(5); r=wd('POST',S0+'/execute/sync',{'script':"var v=document.querySelector('video');return [document.title,document.body?document.body.innerText.length:0,document.images.length,v?[v.readyState,v.currentTime,String(v.error&&v.error.code)]:null,typeof WebAssembly,!!window.MediaSource]",'args':[]}); print('  servo',u[8:40],round(dt,1),'s',r)
            if k in(0,1,3,6,8): open(f'out/s{k}.png','wb').write(base64.b64decode(wd('GET',S0+'/screenshot')))
        except Exception as e: print('  servo FAIL',u,str(e)[:120],'exit',pr.poll())
        if pr.poll() is not None: print('servo ended at',u,pr.poll()); break
    if pr.poll() is None: time.sleep(30); mem('Servo, 10 tabs',nm); shot('s_window')
    pr.kill()
except Exception as e:
    import traceback; traceback.print_exc()
