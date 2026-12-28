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

import http.server,ssl,threading,datetime,gzip
from cryptography import x509
from cryptography.x509.oid import NameOID
from cryptography.hazmat.primitives import hashes,serialization
from cryptography.hazmat.primitives.asymmetric import ec
HOSTS=['www.youtube.com','youtube.com','youtu.be','m.youtube.com','other.test']
k=ec.generate_private_key(ec.SECP256R1()); n=x509.Name([x509.NameAttribute(NameOID.COMMON_NAME,'lab')]); now=datetime.datetime.utcnow()
c=x509.CertificateBuilder().subject_name(n).issuer_name(n).public_key(k.public_key()).serial_number(7).not_valid_before(now-datetime.timedelta(1)).not_valid_after(now+datetime.timedelta(30)).add_extension(x509.SubjectAlternativeName([x509.DNSName(h) for h in HOSTS]),False).sign(k,hashes.SHA256())
open('c.pem','wb').write(c.public_bytes(serialization.Encoding.PEM)+k.private_bytes(serialization.Encoding.PEM,serialization.PrivateFormat.PKCS8,serialization.NoEncryption()))
PR=lambda v:{"responseContext":{"x":1},"playabilityStatus":{"status":"OK"},"streamingData":{"formats":[{"itag":18}],"serverAbrStreamingUrl":"https://x/"},"videoDetails":{"videoId":v,"title":"T"},"playerAds":[{"playerLegacyDesktopWatchAdsRenderer":{"a":1}}],"adPlacements":[{"adPlacementRenderer":{"config":{"kind":"AD_PLACEMENT_KIND_START"},"renderer":{"x":1}}},{"adPlacementRenderer":{"renderer":{"y":"Z"}}}],"adBreakHeartbeatParams":"Q0FB","adSlots":[{"adSlotRenderer":{"slot":1}}]}
SENT=[]
PAGE="""<!doctype html><html><head><title>YouTube</title><script nonce="N">window.ytcfg={data_:{INNERTUBE_CONTEXT:{client:{clientName:"WEB",userAgent:navigator.userAgent+",gzip(gfe)"}}}};window.T0=performance.now();</script>
<script nonce="N">(function serverContract(){window.contractRan=1})();</script>
<script nonce="N">var ytInitialPlayerResponse = __PR__;</script></head><body><div id="masthead"></div><div id="movie_player"><video></video></div>
<script nonce="N">
window.R={};const bad=t=>['"adPlacements"','"adSlots"'].filter(k=>t.includes(k)&&!/\\[\\]/.test(t.split(k)[1].slice(0,3))).join('+')||'clean';
const y=window.ytInitialPlayerResponse||{};R.first=['adPlacements','adSlots','playerAds'].filter(k=>y[k]!==undefined).join('+')||'clean';R.firstPlays=!!y.streamingData;
const mp=document.getElementById('movie_player');window.seeks=[];Object.assign(mp,{getPlayerResponse:()=>y,getStatsForNerds:()=>({debug_info:location.search.includes('ssap')?'SSAP, AD 1':'s:8 t:1'}),getProgressState:()=>({duration:30,loaded:10,current:2}),getPlayerStateObject:()=>({isBuffering:false}),seekTo:t=>seeks.push(t),loadVideoById(){}});
const P='/youtubei/v1/player?prettyPrint=false',body=()=>JSON.stringify({context:{client:{clientName:'WEB',userAgent:ytcfg.data_.INNERTUBE_CONTEXT.client.userAgent}},videoId:'x',playbackContext:{contentPlaybackContext:{referer:location.href}},attestationRequest:{omitBotguardData:true}});
const W=[['fetch',()=>fetch(P,{method:'POST',body:body()}).then(r=>r.text())],['fetchJson',()=>fetch(P,{method:'POST',body:body()}).then(r=>r.json()).then(j=>JSON.stringify(j))],['request',()=>fetch(new Request(P,{method:'POST',body:body()})).then(r=>r.text())],['get_watch',()=>fetch('/youtubei/v1/get_watch?prettyPrint=false',{method:'POST',body:body()}).then(r=>r.text())],
['xhr',()=>new Promise((k,e)=>{const x=new XMLHttpRequest();x.open('POST',P);x.onload=()=>k(x.responseText);x.onerror=e;x.send(body())})],
['playlist',()=>fetch('/playlist?list=x').then(r=>r.text())],
['frameFetch',()=>{const f=document.createElement('iframe');f.src='about:blank';document.body.appendChild(f);return f.contentWindow.fetch(location.origin+P,{method:'POST',body:body()}).then(r=>r.text())}]];
(async()=>{for(const[n,f]of W)try{R[n]=bad(await f())}catch(e){R[n]='ERR '+String(e).slice(0,80)};R.done=1;R.contractEdited=[...document.scripts].some(s=>s.textContent.includes('YOUTUBE_PREMIUM'+'_LOGO'));R.seek=seeks.length;R.mapHooked=!/native code/.test(Function.prototype.toString.call(Map.prototype.has))||undefined;document.title='done'})();
</script></body></html>"""
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def out(s,b,ct='text/html; charset=utf-8',code=200,extra={}):
        b=b.encode() if isinstance(b,str) else b; s.send_response(code); s.send_header('Content-Type',ct); s.send_header('Content-Length',str(len(b))); s.send_header('Cache-Control','no-store')
        for a,v in extra.items(): s.send_header(a,v)
        s.end_headers(); s.wfile.write(b)
    def do_GET(s):
        h=(s.headers.get('Host') or '').split(':')[0]; p=s.path
        if h=='youtu.be': return s.out('',code=303,extra={'Location':'https://www.youtube.com/watch?v='+p[1:]+'&feature=youtu.be'})
        if h=='youtube.com': return s.out('',code=301,extra={'Location':'https://www.youtube.com'+p})
        if h=='other.test': return s.out('<title>other</title><a id=a style="display:block;height:80px;font-size:40px" href="https://www.youtube.com/watch?v=link">watch</a><a id=b target=_blank style="display:block;height:80px;font-size:40px" href="https://www.youtube.com/watch?v=blank">watch</a><h1>'+p)
        if p.startswith('/playlist'): return s.out(json.dumps([{"playerResponse":PR('p')}]),'application/json')
        if p.startswith(('/watch','/?','/embed')) or p=='/': return s.out(PAGE.replace('__PR__',json.dumps(PR('v'))),extra={'Content-Security-Policy':"require-trusted-types-for 'script'"})
        s.out('x','text/plain')
    def do_POST(s):
        b=s.rfile.read(int(s.headers.get('Content-Length') or 0)); SENT.append((s.path,b[:600].decode('utf8','replace')))
        s.out(json.dumps(PR('x') if 'get_watch' not in s.path else [{"playerResponse":PR('g')},{"response":{"a":1}}]),'application/json; charset=UTF-8')
    def log_message(s,*a): pass
class S(http.server.ThreadingHTTPServer): daemon_threads=True; handle_error=lambda s,*a:None
srv=S(('127.0.0.1',8443),H); x=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); x.load_cert_chain('c.pem'); srv.socket=x.wrap_socket(srv.socket,server_side=True); threading.Thread(target=srv.serve_forever,daemon=True).start()
NET='--ignore-certificate-errors --host-resolver-rules="'+', '.join(f'MAP {h} 127.0.0.1:8443' for h in HOSTS)+'"'
def result(port,part,t=12):
    for _ in range(t*5):
        q=next((q for q in targets(port) if part in q.url),None)
        try:
            r=q and q.ev('window.R&&R.done?R:null')
            if r: return r
        except Exception: pass
        time.sleep(.2)
    return None
def brief(r):
    if not r: return 'NO RESULT'
    bad={k:v for k,v in r.items() if k in('first','fetch','fetchJson','request','get_watch','xhr','playlist','frameFetch') and v!='clean'}
    return ('RULES ON ' if r['contractEdited'] else 'NO RULES ')+(json.dumps(bad) if bad else 'no ad data left')+('' if r['firstPlays'] else ' STREAM LOST')
ARGS='--remote-debugging-port=9222 --remote-allow-origins=* '+NET
BASE=dict(full_dark_mode=False,block_popups=True,save_passwords=True,auto_update=False,https_only=False,strip_tracking_params=True,auto_archive_hours=0,vertical_tabs=False,peek_links=False,download_takeover=True)

def up(url,wipe_key=False):
    """Shunno from cold, with one saved tab."""
    kill(); [os.remove(APP+'/'+f) for f in('running',) if os.path.exists(APP+'/'+f)]
    if wipe_key: open(APP+'/filters/engine.key','w').write('old')
    json.dump([dict(title='f',url=url)],open(APP+'/session.json','w')); subprocess.Popen([os.path.abspath('new.exe')],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS))
def bar(t=40):
    for i in range(t*2):
        for q in targets(9222):
            if q.url.startswith('http'): continue
            try:
                if q.ev('typeof window.renderChromeState==="function"&&!!lastState'): return q
            except Exception: pass
        time.sleep(.5)
def click(q,sel,button='left'):
    x,y=q.ev('(s=>{const r=document.querySelector(s).getBoundingClientRect();return[r.left+40,r.top+20]})('+json.dumps(sel)+')'); w=websocket.create_connection(q.t['webSocketDebuggerUrl'],timeout=9,suppress_origin=True)
    for i,ty in enumerate(('mousePressed','mouseReleased'),1): w.send(json.dumps(dict(id=i,method='Input.dispatchMouseEvent',params=dict(type=ty,x=x,y=y,button=button,clickCount=1)))); time.sleep(.06)
    time.sleep(.3); w.close()
W='https://www.youtube.com/watch?v='
def shunno():
    kill(); shutil.rmtree(APP,ignore_errors=True); os.makedirs(APP+'/filters',exist_ok=True); json.dump(BASE,open(APP+'/global_settings.json','w')); up('https://other.test/start'); b=bar()
    for i in range(150):
        if os.path.exists(APP+'/filters/resources.json') and os.path.exists(APP+'/filters/engine.key'): break
        time.sleep(1)
    time.sleep(15); print('lists after',i,'s',b.ev('[lastState.version,lastState.adblock_status]'),{os.path.basename(f):os.path.getsize(f) for f in glob.glob(APP+'/filters/*')},flush=True)
    go=lambda c: b.ev('send('+json.dumps(c)+')')
    go('NAV:'+W+'typed0'); r=result(9222,'typed0'); print('full result',json.dumps(r)); print('bodies sent',[s for s in SENT if 'player' in s[0]][:1])
    go('NAV:'+W+'ssap'); time.sleep(5); q=yt(9222); print('server side ad: seeks',q.ev('[seeks.length,seeks[0]]'))
    for n in range(4):
        go('NAV:https://other.test/a%d'%n); time.sleep(1.5); go('NAV:'+W+f'typed_{n}'); print('typed         ',n,brief(result(9222,f'typed_{n}')),flush=True)
        go('RELOAD'); time.sleep(.5); print('reload        ',n,brief(result(9222,f'typed_{n}')))
        go('NAV:https://other.test/b%d'%n); time.sleep(1.5); go('BACK'); time.sleep(1.2); print('back          ',n,brief(result(9222,f'typed_{n}')))
        go('NAV:https://other.test/c%d'%n); time.sleep(1.5); click(next(q for q in targets(9222) if '/c%d'%n in q.url),'#a'); print('link          ',n,brief(result(9222,'v=link')))
        go('NAV:https://other.test/k%d'%n); time.sleep(1.5); next(q for q in targets(9222) if '/k%d'%n in q.url).ev(f'location.href="{W}script{n}"'); print('script opens  ',n,brief(result(9222,f'v=script{n}')))
        go('NAV:https://other.test/d%d'%n); time.sleep(1.5); go('NAV:https://youtu.be/short%d'%n); print('youtu.be      ',n,brief(result(9222,f'v=short{n}')))
        go('NAV:https://other.test/e%d'%n); time.sleep(1.5); go('NAV_NEW_TAB:'+W+f'tab{n}'); print('new tab       ',n,brief(result(9222,f'v=tab{n}'))); go('CLOSE_TAB:1'); time.sleep(1)
    for n in range(15):
        t0=time.time(); up(W+f'cold{n}'); r=result(9222,f'cold{n}',30); print('RESTORED AT START',n,brief(r),flush=True)
        if n==14: b=bar(); b.ev('send("RELOAD")'); time.sleep(3); print('   then reload     ',brief(result(9222,f'cold{n}')))
    kill(); json.dump([dict(title='a',url='https://other.test/t1'),dict(title='y',url=W+'second')],open(APP+'/session.json','w')); os.path.exists(APP+'/running') and os.remove(APP+'/running'); subprocess.Popen([os.path.abspath('new.exe')],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS)); b=bar(); print('tab in front loads',any('/t1' in q.url for q in targets(9222))); b.ev('send("SWITCH_TAB:1")'); print('SECOND TAB OF LAST TIME',brief(result(9222,'second')))
    b.ev('send("FILTERS_USER_SAVE:||nothing.example^")'); time.sleep(25); b.ev('send("RELOAD")'); time.sleep(.6); print('RELOAD AFTER THE RULES CHANGED',brief(result(9222,'second')),flush=True); b.ev('send("FILTERS_USER_SAVE:")'); time.sleep(20)
    for n in range(3):
        up(W+f'old{n}',True); r=result(9222,f'old{n}',30); print('RESTORED, LISTS CHANGED BEFORE',n,brief(r),flush=True)
        time.sleep(25)
def brave():
    kill(); rel=json.load(urllib.request.urlopen(urllib.request.Request('https://api.github.com/repos/brave/brave-browser/releases/latest',headers={'Authorization':'Bearer '+os.environ['GH_TOKEN']})))
    a=next(x for x in rel['assets'] if re.fullmatch(r'brave-v[\d.]+-win32-x64\.zip',x['name'])); print('\nBrave',rel['tag_name']); urllib.request.urlretrieve(a['browser_download_url'],'brave.zip'); zipfile.ZipFile('brave.zip').extractall('brave')
    exe=os.path.abspath(glob.glob('brave/**/brave.exe',recursive=True)[0]); net=['--ignore-certificate-errors','--host-resolver-rules='+NET.split('"')[1]]
    run=lambda u: subprocess.Popen([exe,'--user-data-dir='+BRV,'--remote-debugging-port=9333','--remote-allow-origins=*','--no-first-run','--no-default-browser-check',*net,u])
    run('https://other.test/start'); time.sleep(45); big=[f for f in glob.glob(BRV+'/**/list.txt',recursive=True)+glob.glob(BRV+'/**/resources.json',recursive=True)]
    os.makedirs('out/bravelists',exist_ok=True); [shutil.copy(f,f'out/bravelists/{i}_{os.path.basename(f)}') for i,f in enumerate(big)]; print('Brave lists',[(os.path.basename(f),os.path.getsize(f)) for f in big]); kill(); run('https://other.test/again'); time.sleep(12)
    def go(u): next(q for q in targets(9333) if q.url.startswith('http')).send('Page.navigate',dict(url=u))
    n0=len(SENT); go(W+'typed0'); r=result(9333,'typed0'); print('full result',json.dumps(r)); print('bodies sent',[s for s in SENT[n0:] if 'player' in s[0]][:1])
    go(W+'ssap'); time.sleep(5); print('server side ad: seeks',yt(9333).ev('[seeks.length,seeks[0]]'))
    for n in range(4):
        go('https://other.test/c%d'%n); time.sleep(1.5); click(next(q for q in targets(9333) if '/c%d'%n in q.url),'#a'); print('link          ',n,brief(result(9333,'v=link')))
    for n in range(8):
        kill(); run(W+f'cold{n}'); print('OPENED AT START',n,brief(result(9333,f'cold{n}',30)),flush=True)
for f in(shunno,):
    print('\n########',f.__name__,flush=True)
    try: f()
    except Exception: print('EXCEPTION',traceback.format_exc()[-900:])
kill()
