import json,os,subprocess,time,sys,shutil,urllib.request,glob
sys.path.insert(0,'lab'); import srv
from playwright.sync_api import sync_playwright
from PIL import ImageGrab
APP=os.path.join(os.environ['LOCALAPPDATA'],'ShunnoBrowser'); NEW=os.path.abspath('target/release/ShunnoBrowser.exe'); OLD=os.path.abspath('old.exe')
BASE=dict(full_dark_mode=False,background_media_play=True,strip_tracking_params=True,block_popups=True,auto_pip_on_blur=False,auto_clean_completed=False,max_concurrent_downloads=3,on_queue_complete="NONE",custom_downloads_dir=None,save_passwords=True,auto_update=False,https_only=False,strict_tracking=False,auto_archive_hours=0,default_threads=16,speed_limit_bps=0,active_search_engine=0,search_engines=[dict(name="DuckDuckGo",query_url="https://duckduckgo.com/?q=%s")],quick_shortcuts=[dict(title="Wikipedia",url="https://www.wikipedia.org")])
def kill():
    for n in('ShunnoBrowser.exe','old.exe','msedgewebview2.exe'): subprocess.run(['taskkill','/F','/T','/IM',n],capture_output=True)
    time.sleep(3)
def start(exe,**k):
    os.makedirs(APP,exist_ok=True); json.dump({**BASE,**k},open(APP+'/global_settings.json','w'))
    e=dict(os.environ,SHUNNO_LAB_ARGS='--remote-debugging-port=9222 --autoplay-policy=no-user-gesture-required'+EXTRA); subprocess.Popen([exe],env=e)
    for i in range(60):
        try: urllib.request.urlopen('http://127.0.0.1:9222/json/version',timeout=2); time.sleep(3); return
        except Exception: time.sleep(1)
    shot('noport'); print(subprocess.run('tasklist | findstr /i "shunno webview old"',shell=True,capture_output=True,text=True).stdout); raise RuntimeError('no devtools port')
def shot(n):
    try: ImageGrab.grab().save(f'out/{n}.png')
    except Exception as e: print('shot',e)

def pages(b):
    pg=[p for c in b.contexts for p in c.pages]; bar=None; t=None
    for p in pg:
        try:
            if p.evaluate('typeof window.renderChromeState==="function"'): bar=p
            else: t=p
        except Exception as e: print('  page',e)
    return bar,t
def netlog(f):
    try: s=open(f,encoding='utf8',errors='replace').read()
    except Exception as e: print('   netlog',e); return
    import re
    print('   netlog size',len(s),'modes',sorted(set(re.findall(r'"secure_dns_mode":[^,}]{1,20}',s))),'doh',sorted(set(re.findall(r'"doh_(?:config|servers)":.{0,160}',s)))[:3],'our port seen',s.count('127.0.0.1:8443'),'errors',sorted(set(re.findall(r'"net_error":-?\d+',s)))[:12])
def dns(p,name,args='',**k):
    kill(); srv.Q.clear(); log=os.path.abspath(f'out/net_{name}.json'); k2=dict(k); os.environ['X']=''
    global EXTRA; EXTRA=f' --log-net-log="{log}" --net-log-capture-mode=Default '+args
    start(NEW,**k2); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); bar,g=pages(b)
    bar.evaluate("send('NAV:http://shunno-doh-test.example:8088/')"); time.sleep(8)
    try: r=g.title()+' '+g.url
    except Exception as e: r=str(e)[:100]
    print('DNS',name,'->',r,'| our server saw',[q for q in srv.Q if 'shunno' in q][:2],'total',len(srv.Q)); b.close(); subprocess.run(['taskkill','/IM','ShunnoBrowser.exe'],capture_output=True); time.sleep(5); netlog(log); EXTRA=''
    if os.path.exists(log) and os.path.getsize(log)>30e6: os.remove(log)
JS="""()=>{const v=document.querySelector('#movie_player video'),p=document.getElementById('movie_player');return {t:v?v.currentTime:-1,ad:!!(p&&p.classList.contains('ad-showing')),err:(document.querySelector('.ytp-error-content-wrap-reason')||{}).innerText||'',dlg:!!document.querySelector('ytd-enforcement-message-view-model'),url:location.href,vis:document.visibilityState,cls:p?p.className.slice(0,160):''}}"""
VIDS=('kJQP7kiw5Fk','JGwWNGJdvx8','OPf0YbXqDm0','fRh_vgS2dFE')
def watch(g,nav,name):
    for vid in VIDS:
        t=time.time(); ad=False; s={}
        nav('https://www.youtube.com/watch?v='+vid)
        while time.time()-t<25:
            try: s=g.evaluate(JS)
            except Exception: time.sleep(.05); continue
            if vid not in s['url']: time.sleep(.03); continue
            ad|=s['ad']
            if (s['t']>0.1 and not s['ad']) or s['err']: break
            time.sleep(.03)
        print('  %s %-9s %.2f s ad=%s %s'%(name,vid,time.time()-t,ad,s if s.get('t',0)<=0.1 else {'dlg':s['dlg']}))
def yt(p,name,exe):
    kill(); start(exe)
    for i in range(90):
        if os.path.exists(APP+'/filters/resources.json') and glob.glob(APP+'/filters/engine-*'): break
        time.sleep(1)
    time.sleep(12 if i else 4); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); bar,g=pages(b)
    watch(g,lambda u:bar.evaluate('u=>send("NAV:"+u)',u),name); time.sleep(5); shot('yt_'+name); b.close()
def edge(p):
    kill(); d=os.path.abspath('edgeprof'); ex=r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
    pr=subprocess.Popen([ex,'--remote-debugging-port=9333','--user-data-dir='+d,'--no-first-run','--autoplay-policy=no-user-gesture-required','about:blank']); time.sleep(8)
    b=p.chromium.connect_over_cdp('http://127.0.0.1:9333'); g=b.contexts[0].pages[0]
    def nav(u):
        try: g.goto(u,wait_until='commit')
        except Exception as e: print(str(e)[:80])
    watch(g,nav,'plain Edge'); time.sleep(3); shot('yt_edge'); b.close(); subprocess.run(['taskkill','/F','/IM','msedge.exe'],capture_output=True)
def ui(p):
    kill(); start(NEW); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); bar,g=pages(b); time.sleep(2); shot('ui_newtab')
    bar.evaluate("send('NAV:https://www.wikipedia.org/')"); time.sleep(6); shot('ui_page')
    bar.evaluate("toggleDrawer('controls',document.getElementById('btn-controls'))"); time.sleep(1.5); shot('ui_menu')
    for s in('general','privacy','dns'): bar.evaluate(f"openSettings('{s}')"); time.sleep(1.2); shot('ui_'+s)
    b.close()
EXTRA=''
with sync_playwright() as p:
    print(subprocess.run(r'reg query HKLM\SOFTWARE\Policies\Microsoft /s & reg query HKCU\SOFTWARE\Policies\Microsoft /s & systeminfo | findstr /B /C:"Domain"',shell=True,capture_output=True,text=True).stdout[:3000])
    def real(prov):
        global EXTRA; kill(); log=os.path.abspath(f'out/net_{prov}.json'); EXTRA=f' --log-net-log="{log}"'
        start(NEW,dns_provider=prov); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); bar,g=pages(b); t=time.time(); bar.evaluate("send('NAV:https://example.com/')"); time.sleep(7); print('REAL',prov,g.title(),g.url); b.close(); subprocess.run(['taskkill','/IM','ShunnoBrowser.exe'],capture_output=True); time.sleep(4); netlog(log); EXTRA=''
    def ui2():
        kill(); start(NEW); b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); bar,g=pages(b); time.sleep(2)
        bar.evaluate("send('WIN_MAXIMIZE')"); time.sleep(2); shot('a_newtab')
        bar.evaluate("toggleDrawer('controls',document.getElementById('btn-controls'))"); time.sleep(1.5); shot('a_menu')
        for s in('general','privacy','dns','site','about'): bar.evaluate(f"openSettings('{s}')"); time.sleep(1.2); shot('a_'+s)
        bar.evaluate("pickDns('cloudflare')"); bar.evaluate("openSettings('dns')"); time.sleep(1.5); shot('a_dns_pending'); print('saved',json.load(open(APP+'/global_settings.json')).get('dns_provider'))
        bar.evaluate("closeDrawer()"); time.sleep(1); bar.evaluate("send('NAV:https://www.wikipedia.org/')"); time.sleep(6); bar.evaluate("toggleDrawer('controls',document.getElementById('btn-controls'))"); time.sleep(1.5); shot('a_menu_page'); b.close()
    for a in(ui2,(lambda:real('cloudflare')),(lambda:real('google')),(lambda:real('quad9')),(lambda:real('adguard')),(lambda:real('opendns')),(lambda:real('cleanbrowsing')),(lambda:real('system'))):
        try: a()
        except Exception as e: print('FAILED',repr(e)[:300])
    kill()
