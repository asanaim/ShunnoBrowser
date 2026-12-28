import sys,os
os.chdir(sys.argv[1])
p='src/state.rs'; s=open(p,encoding='utf8').read()
a='    if force_dark_pages {\n        // Chromium auto'; assert a in s
s=s.replace(a,'    if let Ok(x) = std::env::var("SHUNNO_LAB_ARGS") {\n        a.push(\' \');\n        a.push_str(&x);\n    }\n'+a); open(p,'w',encoding='utf8',newline='\n').write(s)

p='src/main.rs'; s=open(p,encoding='utf8').read()
def r(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
r('    let core2 = core.clone();\n    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {\n        let waiting = SCRIPTLETS','    let core2 = core.clone();\n    let lh = host.to_string();\n    lab(&format!("script asked for {lh}"));\n    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {\n        lab(&format!("script in place {lh}"));\n        let waiting = SCRIPTLETS')
r('            let _ = unsafe { core2.Navigate(&url2) };','            lab(&format!("opens {url2}"));\n            let _ = unsafe { core2.Navigate(&url2) };')
r('                drop_scriptlets(&sender, tab_id, |h| h != scriptlets::leads_to(&host));','                lab(&format!("starts {uri}"));\n                drop_scriptlets(&sender, tab_id, |h| h != scriptlets::leads_to(&host));')
r('extensions::store_crx_url(store, &id, &ver);\n                        let eng','extensions::store_crx_url(store, &id, &ver);\n                        let keyed = std::env::var("SHUNNO_LAB_UNKEYED").is_err();\n                        let eng')
r('fetch_extension(&eng, store, id, crx_url, true)','fetch_extension(&eng, store, id, crx_url, keyed)')
s+="""
fn lab(t: &str) {
    use std::io::Write;
    static T: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let ms = T.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1e3;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open("out/trace.txt") {
        let _ = writeln!(f, "{ms:.1} {t}");
    }
}
"""
open(p,'w',encoding='utf8',newline='\n').write(s)

p='src/updater.rs'; s=open(p,encoding='utf8').read()
import re
def u(a,b):
    global s
    s,n=re.subn(a,b,s); assert n==1,(a,n)
u(r'UPDATE_PUBLIC_KEY_HEX: &str = "[0-9a-f]+"','UPDATE_PUBLIC_KEY_HEX: &str = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c"')
u(r'MANIFEST_URL: &str = "[^"]+"','MANIFEST_URL: &str = "http://127.0.0.1:8088/latest.json"')
u(r'ALLOWED_URL_PREFIX: &str = "[^"]+"','ALLOWED_URL_PREFIX: &str = "http://127.0.0.1:8088/rel/"')
open(p,'w',encoding='utf8',newline='\n').write(s)
