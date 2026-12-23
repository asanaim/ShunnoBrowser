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
    e=dict(os.environ,SHUNNO_LAB_ARGS='--remote-debugging-port=9222 --autoplay-policy=no-user-gesture-required'); subprocess.Popen([exe],env=e)
    for i in range(60):
        try: urllib.request.urlopen('http://127.0.0.1:9222/json/version',timeout=2); time.sleep(3); return
        except Exception: time.sleep(1)
    shot('noport'); print(subprocess.run('tasklist | findstr /i "shunno webview old"',shell=True,capture_output=True,text=True).stdout); raise RuntimeError('no devtools port')
def shot(n):
    try: ImageGrab.grab().save(f'out/{n}.png')
    except Exception as e: print('shot',e)
def tab(b):
    pg=[p for c in b.contexts for p in c.pages]; print('  targets',[p.url[:60] for p in pg])
    # the toolbar is the page that has renderChromeState
    for p in pg:
        try:
            if not p.evaluate('typeof window.renderChromeState==="function"'): return p
        except Exception: pass
def dns(p,name,**k):
    kill(); srv.Q.clear(); start(NEW,**k)
    b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); g=tab(b)
    try: g.goto('http://shunno-doh-test.example:8088/',timeout=15000); r=g.title()
    except Exception as e: r=str(e).split('\n')[0][:100]
    print('DNS',name,'->',r,'| our server saw',[q for q in srv.Q if 'shunno' in q][:2],'total',len(srv.Q)); b.close()
    try: print('   Local State:',json.load(open(APP+'/WebView2/EBWebView/Local State',encoding='utf8')).get('dns_over_https'))
    except Exception as e: print('   ',e)
JS='''()=>{const v=document.querySelector('#movie_player video'),p=document.getElementById('movie_player');return {t:v?v.currentTime:-1,ad:!!(p&&p.classList.contains('ad-showing')),err:(document.querySelector('.ytp-error-content-wrap-reason')||{}).innerText||'',dlg:!!document.querySelector('ytd-enforcement-message-view-model'),body:document.title}}'''
def yt(p,name,exe):
    kill(); start(exe); 
    for i in range(90):
        if os.path.exists(APP+'/filters/resources.json') and glob.glob(APP+'/filters/engine-*'): break
        time.sleep(1)
    time.sleep(12 if i else 4); print('YT',name,'lists ready after',i,'s')
    b=p.chromium.connect_over_cdp('http://127.0.0.1:9222'); g=tab(b); g.bring_to_front()
    for vid in('kJQP7kiw5Fk','JGwWNGJdvx8','OPf0YbXqDm0','kJQP7kiw5Fk'):
        t=time.time(); ad=False; s={}
        try: g.goto('https://www.youtube.com/watch?v='+vid,wait_until='commit',timeout=30000)
        except Exception as e: print('  goto',str(e)[:80])
        while time.time()-t<30:
            try: s=g.evaluate(JS)
            except Exception: time.sleep(.05); continue
            ad|=s['ad']
            if s['t']>0.15 and not s['ad']: break
            if s['err']: break
            time.sleep(.05)
        print('  %s first frame %.2f s'%(vid,time.time()-t),'ad',ad,s)
    shot('yt_'+name); time.sleep(6)
    try: print('   after 6 s',g.evaluate(JS))
    except Exception as e: print(e)
    b.close()
with sync_playwright() as p:
    try:
        dns(p,'system'); shot('newtab')
        dns(p,'custom',dns_provider='custom',dns_custom='https://127.0.0.1:8443/dns-query')
        dns(p,'back to system',dns_provider='system')
    except Exception as e: print('DNS FAILED',repr(e)[:300])
    for n,x in(('old',OLD),('new',NEW),('old2',OLD),('new2',NEW)):
        try: yt(p,n,x)
        except Exception as e: print('YT FAILED',n,e)
    kill()
