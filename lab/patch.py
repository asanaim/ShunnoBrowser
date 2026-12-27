import sys,os
os.chdir(sys.argv[1])
p='src/state.rs'; s=open(p,encoding='utf8').read()
a='    if force_dark_pages {\n        // Chromium auto'; assert a in s
s=s.replace(a,'    if let Ok(x) = std::env::var("SHUNNO_LAB_ARGS") {\n        a.push(\' \');\n        a.push_str(&x);\n    }\n'+a); open(p,'w',encoding='utf8',newline='\n').write(s)

p='src/main.rs'; s=open(p,encoding='utf8').read()
def r(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
r('                    install_scriptlets(&sender, tab_id, &uri, &extract_host(&uri), blocking);','                    lab(&format!("frame starts {uri} blocking {blocking}"));\n                    install_scriptlets(&sender, tab_id, &uri, &extract_host(&uri), blocking);')
r('    let core2 = core.clone();\n    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {\n        let waiting = SCRIPTLETS','    let core2 = core.clone();\n    let lh = host.to_string();\n    lab(&format!("script asked for {lh}"));\n    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |res, id| {\n        lab(&format!("script in place {lh}"));\n        let waiting = SCRIPTLETS')
r('    if first == Some(true) {','    lab(&format!("document {host} held: {first:?}"));\n    if first == Some(true) {')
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
