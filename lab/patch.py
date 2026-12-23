p='src/state.rs'; s=open(p,encoding='utf8').read()
a='    if force_dark_pages {\n        // Chromium auto'; assert a in s
s=s.replace(a,'    if let Ok(x) = std::env::var("SHUNNO_LAB_ARGS") {\n        a.push(\' \');\n        a.push_str(&x);\n    }\n'+a); open(p,'w',encoding='utf8',newline='\n').write(s)
p='src/main.rs'; s=open(p,encoding='utf8').read()
def r(a,b):
    global s
    assert s.count(a)==1,(s.count(a),a); s=s.replace(a,b)
s=s.replace('let added = match core.cast::<ICoreWebView2_22>() {','let lab = std::env::var("SHUNNO_LAB_NET").unwrap_or_default();\n            let added = if lab.contains("none") { true } else { match core.cast::<ICoreWebView2_22>() {',1)
i=s.index('let added = if lab.contains'); j=s.index('};\n',i); s=s[:j]+'}'+s[j:]
s=s.replace('let _ = core2.add_WebResourceResponseReceived(','if !std::env::var("SHUNNO_LAB_NET").unwrap_or_default().contains("noresp") { let _ = core2.add_WebResourceResponseReceived(',1)
i=s.index('contains("noresp")'); j=s.index(';\n',i); s=s[:j+1]+' }'+s[j+1:]
r('WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {','WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {\n                let _lab = LabT(std::time::Instant::now(), "NET".into());')
r('    event_loop.run(move |event, elwt, control_flow| {\n','    event_loop.run(move |event, elwt, control_flow| {\n        let _lab = LabT(std::time::Instant::now(), match &event { Event::UserEvent(AppEvent::ChromeIpc(c)) => format!("IPC {}", c.chars().take(24).collect::<String>()), Event::UserEvent(AppEvent::ContentIpc(_, m)) => format!("PAGE {}", m.chars().skip(33).take(12).collect::<String>()), Event::UserEvent(e) => format!("{:?}", std::mem::discriminant(e)), _ => "win".into() });\n')
s+='''
struct LabT(std::time::Instant, String);
impl Drop for LabT {
    fn drop(&mut self) {
        use std::io::Write;
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static T: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let us = self.0.elapsed().as_micros() as u64;
        let net = self.1 == "NET";
        if net { N.fetch_add(1, Ordering::Relaxed); T.fetch_add(us, Ordering::Relaxed); }
        if us > 2000 || (net && N.load(Ordering::Relaxed) % 100 == 0) {
            if let Ok(p) = std::env::var("SHUNNO_LAB_LOG") {
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(p) {
                    let _ = writeln!(f, "{} {}us (net n={} total={}us)", self.1, us, N.load(Ordering::Relaxed), T.load(Ordering::Relaxed));
                }
            }
        }
    }
}
'''
open(p,'w',encoding='utf8',newline='\n').write(s)
