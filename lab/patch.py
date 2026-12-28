import sys,os
os.chdir(sys.argv[1])
p='src/state.rs'; s=open(p,encoding='utf8').read()
a='    if force_dark_pages {\n        // Chromium auto'; assert a in s
s=s.replace(a,'    if let Ok(x) = std::env::var("SHUNNO_LAB_ARGS") {\n        a.push(\' \');\n        a.push_str(&x);\n    }\n'+a); open(p,'w',encoding='utf8',newline='\n').write(s)

import glob
FILES={f.replace(chr(92),'/'):open(f,encoding='utf8').read() for f in glob.glob('src/*.rs')}
def r(a,b):
    hit=[f for f,t in FILES.items() if t.count(a)==1]; assert len(hit)==1 and sum(t.count(a) for t in FILES.values())==1,(hit,a); FILES[hit[0]]=FILES[hit[0]].replace(a,b)
r('    let core2 = core.clone();\n    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {\n        let waiting = SCRIPTLETS','    let core2 = core.clone();\n    let lh = host.to_string();\n    lab(&format!("script asked for {lh}"));\n    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {\n        lab(&format!("script in place {lh}"));\n        let waiting = SCRIPTLETS')
r('            let _ = unsafe { core2.Navigate(&url2) };','            lab(&format!("opens {url2}"));\n            let _ = unsafe { core2.Navigate(&url2) };')
r('                drop_scriptlets(&sender, tab_id, |h| h != scriptlets::leads_to(&host));','                lab(&format!("starts {uri}"));\n                drop_scriptlets(&sender, tab_id, |h| h != scriptlets::leads_to(&host));')
r('extensions::store_crx_url(store, &id, &ver);\n                        let eng','extensions::store_crx_url(store, &id, &ver);\n                        let keyed = std::env::var("SHUNNO_LAB_UNKEYED").is_err();\n                        let eng')
r('fetch_extension(&eng, store, id, crx_url, true)','fetch_extension(&eng, store, id, crx_url, keyed)')
if any('fn in_shared_engine' in t for t in FILES.values()):
    r("match ENGINE.with(|e| e.borrow().clone()) {","match ENGINE.with(|e| e.borrow().clone()).filter(|_| std::env::var(\"SHUNNO_LAB_OWN\").is_err()) {")
if any('.build_as_child(window)?;' in t for t in FILES.values()): r('.build_as_child(window)?;','.build_as_child(window)?;\n    lab(&format!("view made in {:.1} ms", lab_t.elapsed().as_secs_f64() * 1e3));')
else: r('        .build()?;\n\n    // A tab that was unloaded','        .build()?;\n    lab(&format!("view made in {:.1} ms", lab_t.elapsed().as_secs_f64() * 1e3));\n\n    // A tab that was unloaded')
r('    let title_proxy = proxy.clone();\n    let nav_proxy','    let lab_t = std::time::Instant::now();\n    let title_proxy = proxy.clone();\n    let nav_proxy')
r("            blocker::global().open_gate();\n","            blocker::global().open_gate();\n            lab(\"gate opens\");\n")
r("let lists = std::thread::spawn(|| blocker::global().load_cache());","lab(\"start\");\n    let lists = std::thread::spawn(|| { let r = blocker::global().load_cache(); lab(\"lists loaded\"); r });")
FILES["src/main.rs"]+="""
pub(crate) fn lab(t: &str) {
    use std::io::Write;
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let ms = T.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1e3;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open("out/trace.txt") {
        let _ = writeln!(f, "{ms:.1} {t}");
    }
}
"""
for f,t in FILES.items(): open(f,'w',encoding='utf8',newline='\n').write(t)

p='src/updater.rs'; s=open(p,encoding='utf8').read()
import re
def u(a,b):
    global s
    s,n=re.subn(a,b,s); assert n==1,(a,n)
u(r'UPDATE_PUBLIC_KEY_HEX: &str = "[0-9a-f]+"','UPDATE_PUBLIC_KEY_HEX: &str = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c"')
u(r'MANIFEST_URL: &str = "[^"]+"','MANIFEST_URL: &str = "http://127.0.0.1:8088/latest.json"')
u(r'ALLOWED_URL_PREFIX: &str = "[^"]+"','ALLOWED_URL_PREFIX: &str = "http://127.0.0.1:8088/rel/"')
open(p,'w',encoding='utf8',newline='\n').write(s)
