exec(open('lab/ytmock.py',encoding='utf8').read().split("import http.server,ssl")[0])
import http.server,threading
D=os.path.join(os.environ['USERPROFILE'],'Downloads'); os.makedirs(D,exist_ok=True)
DATA={'/report.pdf':b'%PDF-site','/a.zip':b'PK'+b'z'*3000000,'/b.zip':b'PK'+b'b'*900000,'/notes.txt':b'hello','/clip.mp4':b''}
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def do_HEAD(s): s.do_GET()
    def do_GET(s):
        p=s.path.split('?')[0]
        if p in DATA:
            b=DATA[p]; s.send_response(200); s.send_header('Content-Type','video/mp4' if p.endswith('mp4') else 'application/octet-stream'); s.send_header('ETag','"1"')
        else: b=('<title>page one</title><h1>x</h1>'+''.join(f'<p><a id="{k[1:].split(".")[0]}" href="{k}" download style="font-size:40px">{k}</a>' for k in DATA)).encode(); s.send_response(200); s.send_header('Content-Type','text/html')
        s.send_header('Content-Length',str(len(b))); s.end_headers()
        if s.command=='GET': s.wfile.write(b)
    def log_message(s,*a): pass
S=http.server.ThreadingHTTPServer(('127.0.0.1',8077),H); S.daemon_threads=True; threading.Thread(target=S.serve_forever,daemon=True).start(); U='http://127.0.0.1:8077'
ARGS='--remote-debugging-port=9222 --remote-allow-origins=*'
fails=[]
def ok(n,c,x=''): print('OK  ' if c else 'FAIL',n,x,flush=True); c or fails.append(n)
def start():
    os.path.exists(APP+'/running') and os.remove(APP+'/running')
    json.dump([dict(title='f',url=U+'/start')],open(APP+'/session.json','w')); subprocess.Popen([os.path.abspath('new.exe')],env=dict(os.environ,SHUNNO_LAB_ARGS=ARGS))
def bar(t=40):
    for i in range(t*2):
        for q in targets(9222):
            if q.url.startswith('http'): continue
            try:
                if q.ev('typeof window.renderChromeState==="function"&&!!lastState'): return q
            except Exception: pass
        time.sleep(.5)
def until(f,t=30):
    for _ in range(t*5):
        try:
            r=f()
            if r: return r
        except Exception: pass
        time.sleep(.2)
def ls(d=D): return sorted(os.path.relpath(os.path.join(r,f),d) for r,_,fs in os.walk(d) for f in fs if f.lower()!='desktop.ini')
def dirs(d=D): return sorted(x for x in os.listdir(d) if os.path.isdir(os.path.join(d,x)))
def done(b,name): return until(lambda: b.ev('(lastState.downloads.find(d=>d.file_name===%s&&d.status==="COMPLETED")||{}).saved_path'%json.dumps(name)),60)
u=ctypes.windll.user32; V=ctypes.c_void_p; T_='Choose the folder for downloads'
CB=ctypes.WINFUNCTYPE(ctypes.c_bool,V,V)
def dialog():
    hit=[]
    def cb(h,_):
        s=ctypes.create_unicode_buffer(200); u.GetWindowTextW(V(h),s,200)
        if s.value==T_ and u.IsWindowVisible(V(h)): hit.append(h)
        return True
    u.EnumWindows(CB(cb),None); return hit and hit[0]
def choose(b,path,press='ok',pic=None):
    b.ev('setTimeout(()=>send("CHOOSE_DOWNLOAD_DIR"),50),1')
    h=until(dialog,20); ok('folder dialog opens',bool(h)); time.sleep(1.5)
    if pic: shot(pic)
    if not h: return
    if press=='ok':
        kids=[]
        def cb(c,_):
            s=ctypes.create_unicode_buffer(60); u.GetClassNameW(V(c),s,60); kids.append((s.value,c,u.GetDlgCtrlID(V(c)))); return True
        u.EnumChildWindows(V(h),CB(cb),None)
        e=[c for n,c,i in kids if n=='Edit' and i==1152] or [c for n,c,i in kids if n=='Edit']
        u.SendMessageW(V(e[0]),0x000C,None,ctypes.create_unicode_buffer(path)); time.sleep(.4)
    u.PostMessageW(V(h),0x0111,V(1 if press=='ok' else 2),None); time.sleep(1.5)
    if press=='ok' and dialog(): print('   typed path opened in the dialog, second OK'); u.PostMessageW(V(h),0x0111,V(1),None)
    ok('dialog closes ('+press+')',bool(until(lambda: not dialog(),10))); time.sleep(1)
def shown(b): return b.ev('[document.getElementById("dl-dir-name").textContent,document.getElementById("dl-dir-path").textContent,document.getElementById("btn-dl-dir-reset").style.display]')
def page(): return until(lambda: next(q for q in targets(9222) if q.url.startswith(U)))
def main():
    kill(); shutil.rmtree(APP,ignore_errors=True); os.makedirs(APP+'/filters',exist_ok=True)
    json.dump(dict(auto_update=False,https_only=False,download_takeover=True,block_popups=True),open(APP+'/global_settings.json','w'))
    open(D+'/report.pdf','w').write('the user own'); open(D+'/clip [clip].mp4','w').write('the user own video'); d0=dirs(); print('before',ls(),d0)
    start(); b=bar(); print(b.ev('lastState.version')); go=lambda c: b.ev('send('+json.dumps(c)+')')
    b.ev('openSettings("downloads"),1'); time.sleep(1.5); shot('settings'); ok('shows Windows Downloads',shown(b)==['Downloads',D,'none'],shown(b))
    page().ev('document.getElementById("report").click()'); p=done(b,'report (1).pdf'); ok('link, same name as a file of the user',p==D+'\\report (1).pdf' and open(D+'/report.pdf').read()=='the user own',p)
    page().ev('document.getElementById("a").click()'); time.sleep(2); print('asks',b.ev('JSON.stringify(lastState.perm_prompt)')); shot('asks'); pp=b.ev('lastState.perm_prompt&&[...document.querySelectorAll("button")].filter(x=>x.offsetWidth&&x.textContent.trim()==="Allow").map(x=>x.click()).length'); print('allowed',pp); p=done(b,'a.zip'); ok('link, large file',p==D+'\\a.zip' and os.path.getsize(p)==3000002,p)
    go(f'ENQUEUE_SCHED:8|0|{U}/b.zip'); 
    for i in range(12): time.sleep(.5); print('  b',i,os.path.exists(D+'/b.zip'),b.ev('JSON.stringify(lastState.downloads.filter(d=>d.url.includes("b.zip")).map(d=>[d.file_name,d.status,d.saved_path,d.total_bytes,d.downloaded_bytes,d.kind,d.error_message]))'))
    p=done(b,'b.zip'); ok('typed link, own engine',p==D+'\\b.zip' and os.path.getsize(p)==900002,p)
    for cmd,n,t in(('PRINT_TO_PDF','PDF of the page',lambda x:x.endswith('.pdf') and 'report' not in x),('CAPTURE_SCREENSHOT','screenshot',lambda x:x.endswith('.png')),('SAVE_OFFLINE_HTML','saved page',lambda x:x.endswith('.html'))):
        go(cmd); f=until(lambda:[x for x in ls() if t(x)]); ok(n,bool(f) and '\\' not in f[0],f)
    go('INSTALL_FFMPEG'); ff=until(lambda: next(iter(glob.glob(APP+'/**/ffmpeg.exe',recursive=True)),None),240); time.sleep(8); print('ffmpeg',ff)
    if ff:
        subprocess.run([ff,'-y','-loglevel','error','-f','lavfi','-i','testsrc=d=1:s=64x64','-pix_fmt','yuv420p','v.mp4']); DATA['/clip.mp4']=open('v.mp4','rb').read(); print('clip',len(DATA['/clip.mp4']))
        go(f'ENQUEUE_SCHED:8|0|ytdlp:{U}/clip.mp4'); p=done(b,'clip [clip] (1).mp4') or done(b,'clip [clip] (1).mp4'); ok('yt-dlp beside a file of the user',p==D+'\\clip [clip] (1).mp4' and open(D+'/clip [clip].mp4').read()=='the user own video' and os.path.getsize(p)>500,p)
        if not p: print(b.ev('JSON.stringify(lastState.downloads.map(d=>[d.file_name,d.status,d.error_message,d.saved_path]))'),b.ev('lastState.ytdlp_status'))
        time.sleep(1); left=glob.glob(APP+'/**/*_ytdlp',recursive=True); ok('yt-dlp work folder removed',not left,left)
    ok('no folders made in Downloads',dirs()==d0,dirs()); print('now',ls())
    X=os.path.abspath('My Files ü'); os.makedirs(X,exist_ok=True)
    choose(b,X,'cancel','dialog'); ok('Cancel changes nothing',shown(b)[1]==D)
    choose(b,X); ok('chosen folder shown',shown(b)==['My Files ü',X,''],shown(b)); shot('settings_chosen')
    page().ev('document.getElementById("notes").click()'); p=done(b,'notes.txt'); ok('link goes to the chosen folder',p==X+'\\notes.txt',p)
    go(f'ENQUEUE_SCHED:8|0|{U}/b.zip?2'); ok('engine goes to the chosen folder',bool(until(lambda: os.path.getsize(X+'/b.zip')==900002)),ls(X))
    N=os.path.abspath('NoWrite'); os.makedirs(N,exist_ok=True); subprocess.run(['icacls',N,'/deny','*S-1-1-0:(WD,AD)'],capture_output=True)
    choose(b,N); ok('a folder without write access is refused',shown(b)[1]==X,b.ev('(document.getElementById("ask-card")||document.body).innerText.slice(-400)')); shot('refused'); ok('nothing left behind',ls(X)==['b.zip','notes.txt'] and not ls(N),ls(X))
    kill(); start(); b=bar(); time.sleep(1); ok('kept after a restart',shown(b)[1]==X)
    b.ev('send("RESET_DOWNLOAD_DIR")'); time.sleep(1); ok('Use Default',shown(b)==['Downloads',D,'none']); kill()
    f=APP+'/global_settings.json'; g=json.load(open(f,encoding='utf8')); g['custom_downloads_dir']='Q:\\gone'; json.dump(g,open(f,'w')); start(); b=bar(); time.sleep(1)
    page().ev('document.getElementById("notes").click()'); ok('a drive that is not there: Downloads',bool(until(lambda: os.path.exists(D+'/notes.txt'))),shown(b)); kill()
    cl=APP+'/crash.log'; print('crash log',os.path.exists(cl) and open(cl,encoding='utf8').read()[-500:])
try: main()
except Exception: traceback.print_exc(); shot('error'); fails.append('exception')
print('\nFAILED:',fails or 'none')
