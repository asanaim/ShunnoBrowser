# YouTube side by side: Shunno, Shunno without its blocker, Brave. Same machine, same videos.
import sys; sys.stdout.reconfigure(encoding='utf8',errors='replace')
import os,json,time,subprocess,glob,shutil,urllib.request,zipfile,ctypes,traceback,re
import websocket
from PIL import ImageGrab
APP=os.path.join(os.environ['LOCALAPPDATA'],'ShunnoBrowser'); BRV=os.path.abspath('bravedata')
VID='0e3GPea1Tyg kJQP7kiw5Fk hT_nvWreIhg JGwWNGJdvx8 OPf0YbXqDm0 YQHsXMglC9A fJ9rUzIMcZQ 9bZkp7q19f0'.split()
class T:
    def __init__(s,t): s.t=t; s.url=t['url']
    def send(s,m,a,t=10):
        w=websocket.create_connection(s.t['webSocketDebuggerUrl'],timeout=t,suppress_origin=True)
        try:
            w.send(json.dumps(dict(id=1,method=m,params=a)))
            while True:
                r=json.loads(w.recv())
                if r.get('id')==1: break
        finally: w.close()
        if 'error' in r: raise RuntimeError(r['error']['message'])
        return r['result']
    def ev(s,x):
        r=s.send('Runtime.evaluate',dict(expression=x,returnByValue=True,awaitPromise=True,userGesture=True))
        if 'exceptionDetails' in r: raise RuntimeError(r['exceptionDetails'].get('exception',{}).get('description','?')[:200])
        return r['result'].get('value')
def targets(port): 
    try: return [T(t) for t in json.load(urllib.request.urlopen(f'http://127.0.0.1:{port}/json/list',timeout=5)) if t['type'] in('page','webview')]
    except Exception: return []
def yt(port): return next((q for q in targets(port) if 'youtube.com' in q.url),None)
def kill():
    for n in('new.exe','msedgewebview2.exe','brave.exe'): subprocess.run(['taskkill','/F','/T','/IM',n],capture_output=True)
    time.sleep(3)
def shot(n): ImageGrab.grab().save(f'out/{n}.png')
LOOK='''(()=>{const p=document.getElementById('movie_player'),r=p&&p.getPlayerResponse&&p.getPlayerResponse(),v=document.querySelector('#movie_player video'),s=p&&p.getStatsForNerds&&p.getStatsForNerds();
const c=(window.ytcfg&&ytcfg.data_&&ytcfg.data_.INNERTUBE_CONTEXT||{}).client||{};
return {u:location.href.slice(24,70),ad:!!p&&/ad-showing|ad-interrupting/.test(p.className),id:r&&r.videoDetails&&r.videoDetails.videoId,ps:r&&r.playabilityStatus&&r.playabilityStatus.status,why:r&&r.playabilityStatus&&(r.playabilityStatus.reason||'').slice(0,60),
ap:r&&r.adPlacements?r.adPlacements.length:0,as:r&&r.adSlots?r.adSlots.length:0,t:v?+v.currentTime.toFixed(1):null,d:v?Math.round(v.duration):null,pa:v?v.paused:null,dbg:s&&(s.debug_info||'').slice(0,60),ua:(c.userAgent||'').replace(/.*?\\(([^)]*)\\).*?(Edg.*)?$/,'$1 $2').slice(0,60),
feed:[...document.querySelectorAll('ytd-ad-slot-renderer,ytd-in-feed-ad-layout-renderer,ytd-promoted-sparkles-web-renderer,#player-ads > *,ytd-companion-slot-renderer')].filter(e=>e.offsetHeight>5).length}})()'''
def watch(port,label,secs,rows):
    t0=time.time(); seen=[]; adt=0; first=None; last={}
    while time.time()-t0<secs:
        q=yt(port)
        try: x=q.ev(LOOK) if q else None
        except Exception as e: x=None
        if x:
            last=x; now=time.time()-t0
            if x['ad']:
                if not adt: shot(f'ad_{rows["n"]}_{len(rows["r"])}')
                adt+=1; seen.append(round(now,1))
            elif first is None and x['t'] and x['t']>.3 and not x['pa']: first=round(now,1)
        time.sleep(.45)
    r=dict(how=label,ad_seconds=round(adt*.5,1),ad_from=seen[:1],video_from=first,**{k:last.get(k) for k in('u','id','ps','why','ap','as','t','d','dbg','ua','feed')}); rows['r'].append(r); print('  ',json.dumps(r),flush=True)
def tour(name,port,go):
    rows=dict(n=name,r=[]); print('\n####',name,time.strftime('%H:%M:%S'),flush=True)
    try:
        go('https://www.youtube.com/'); time.sleep(9); watch(port,'home',2,rows); shot(name+'_home')
        for k,v in enumerate(VID):
            go('https://www.youtube.com/watch?v='+v); time.sleep(.5); watch(port,'open',13,rows)
            if k==1: shot(name+'_watch')
            if k%2==0:
                for j in range(2):
                    q=yt(port)
                    try: hit=q.ev('''(()=>{const a=[...document.querySelectorAll('ytd-watch-next-secondary-results-renderer a[href*="/watch?v="], #related a[href*="/watch?v="]')].filter(a=>a.offsetHeight>5&&!/list=|start_radio/.test(a.href));const x=a[%d];if(!x)return null;x.click();return x.href.slice(-30)})()'''%(j+1))
                    except Exception as e: hit=repr(e)[:80]
                    if not hit: print('   no next video to click'); continue
                    time.sleep(.5); watch(port,'click',13,rows)
        go('https://www.youtube.com/results?search_query=best+laptop+2026'); time.sleep(7); watch(port,'search',2,rows); shot(name+'_search')
    except Exception: print('   EXCEPTION',traceback.format_exc()[-600:])
    v=[r for r in rows['r'] if r['how'] in('open','click')]
    print(f"== {name}: {sum(r['ad_seconds']>0 for r in v)} of {len(v)} videos with an ad, {sum(r['ad_seconds'] for r in v)} s of ads; played {sum(bool(r['video_from']) for r in v)}; feed ads {sum((r['feed'] or 0)>0 for r in rows['r'])}",flush=True)
ARGS='--remote-debugging-port=9222 --remote-allow-origins=*'
BASE=dict(full_dark_mode=False,block_popups=True,save_passwords=True,auto_update=False,https_only=False,strip_tracking_params=True,auto_archive_hours=0,vertical_tabs=False,peek_links=False,download_takeover=True)
def shunno(name,settings={},policy=None,lists=None,keep=False):
    kill()
    if not keep: shutil.rmtree(APP,ignore_errors=True)
    else: shutil.rmtree(APP+'/WebView2',ignore_errors=True)
    os.makedirs(APP+'/filters',exist_ok=True); json.dump(dict(BASE,**settings),open(APP+'/global_settings.json','w'))
    if policy: json.dump(policy,open(APP+'/site_policies.json','w'))
    if lists: json.dump(dict(enabled=lists,auto_update=True,interval_days=1,last_update=0,last_quick=0,catalog_rev=3),open(APP+'/filters/settings.json','w'))
    json.dump([dict(title='f',url='https://example.com/')],open(APP+'/session.json','w'))
    subprocess.Popen([os.path.abspath('new.exe')],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); bar=None
    for i in range(80):
        for q in targets(9222):
            if q.url.startswith('http'): continue
            try:
                if q.ev('typeof window.renderChromeState==="function"&&!!lastState'): bar=q
            except Exception: pass
        if bar: break
        time.sleep(1)
    for i in range(120):
        if glob.glob(APP+'/filters/engine-*') and os.path.exists(APP+'/filters/resources.json'): break
        time.sleep(1)
    time.sleep(12); print('\nlists ready after',i,'s',bar and bar.ev('[lastState.version,lastState.adblock_status]'),{os.path.basename(f):os.path.getsize(f) for f in glob.glob(APP+'/filters/*')})
    tour(name,9222,lambda u: bar.ev('send('+json.dumps('NAV:'+u)+')'))
def brave():
    kill(); rel=json.load(urllib.request.urlopen(urllib.request.Request('https://api.github.com/repos/brave/brave-browser/releases/latest',headers={'Authorization':'Bearer '+os.environ['GH_TOKEN']} if os.environ.get('GH_TOKEN') else {})))
    a=next(x for x in rel['assets'] if re.fullmatch(r'brave-v[\d.]+-win32-x64\.zip',x['name'])); print('\nBrave',rel['tag_name'],a['name']); urllib.request.urlretrieve(a['browser_download_url'],'brave.zip'); zipfile.ZipFile('brave.zip').extractall('brave')
    exe=os.path.abspath(glob.glob('brave/**/brave.exe',recursive=True)[0])
    run=lambda: subprocess.Popen([exe,'--user-data-dir='+BRV,'--remote-debugging-port=9333','--remote-allow-origins=*','--no-first-run','--no-default-browser-check','--window-position=60,40','--window-size=1240,800','https://example.com/'])
    run()
    for i in range(150):
        big=[(f,os.path.getsize(f)) for f in glob.glob(BRV+'/**/list.txt',recursive=True)+glob.glob(BRV+'/**/resources.json',recursive=True)]
        if sum(s for f,s in big)>4e6: break
        time.sleep(2)
    print('Brave lists after',i*2,'s',[(f[len(BRV):],s) for f,s in big]); time.sleep(20); kill(); run(); time.sleep(15)
    os.makedirs('out/bravelists',exist_ok=True)
    for n,(f,s) in enumerate(big):
        t=open(f,encoding='utf8',errors='replace').read(); open(f'out/bravelists/{n}_{os.path.basename(f)}','w',encoding='utf8').write(t if f.endswith('.txt') else t[:100])
    def go(u):
        q=yt(9333) or next(q for q in targets(9333) if q.url.startswith('http')); q.send('Page.navigate',dict(url=u))
    tour('brave',9333,go)
USER=["brave-default","brave-privacy","brave-firstparty","brave-cookies","brave-mobile-promo","easylist","ubo-filters","peter-lowe","ubo-unbreak"]
OFF={h:dict(adblock=False,js_enabled=True,images_enabled=True,auto_reject_cookies=False,fp_protect=True,zoom=1.0) for h in('youtube.com','www.youtube.com')}
WHAT=[lambda:shunno('shunno'),brave,lambda:shunno('shunno_no_blocker',policy=OFF),lambda:shunno('shunno_as_user',dict(strict_tracking=True,https_only=True,vertical_tabs=True,dns_provider='cloudflare',unload_after_mins=30,default_threads=16),lists=USER)]
for f in WHAT:
    try: f()
    except Exception: print('EXCEPTION',traceback.format_exc()[-900:])
kill()
