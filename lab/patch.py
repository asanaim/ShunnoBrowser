import sys,os
os.chdir(sys.argv[1])
p='src/state.rs'; s=open(p,encoding='utf8').read()
a='    if force_dark_pages {\n        // Chromium auto'; assert a in s
s=s.replace(a,'    if let Ok(x) = std::env::var("SHUNNO_LAB_ARGS") {\n        a.push(\' \');\n        a.push_str(&x);\n    }\n'+a); open(p,'w',encoding='utf8',newline='\n').write(s)
