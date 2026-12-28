//! Page translation through Google's public page translator (translate.google.com, which shows the
//! page under translate.goog). WebView2 has no translation of its own. Google opens the page itself,
//! so it learns the address, and only pages that need no sign in can be translated. Nothing is sent
//! before the user asks for it.

use url::Url;

/// Languages to translate into: Google's code and the name.
pub const LANGS: &[(&str, &str)] = &[
    ("ar", "Arabic"), ("bn", "Bengali"), ("bg", "Bulgarian"), ("zh-CN", "Chinese (Simplified)"), ("zh-TW", "Chinese (Traditional)"),
    ("cs", "Czech"), ("da", "Danish"), ("nl", "Dutch"), ("en", "English"), ("fi", "Finnish"), ("fr", "French"), ("de", "German"),
    ("el", "Greek"), ("gu", "Gujarati"), ("he", "Hebrew"), ("hi", "Hindi"), ("hu", "Hungarian"), ("id", "Indonesian"), ("it", "Italian"),
    ("ja", "Japanese"), ("ko", "Korean"), ("ms", "Malay"), ("mr", "Marathi"), ("ne", "Nepali"), ("no", "Norwegian"), ("fa", "Persian"),
    ("pl", "Polish"), ("pt", "Portuguese"), ("pa", "Punjabi"), ("ro", "Romanian"), ("ru", "Russian"), ("es", "Spanish"), ("sv", "Swedish"),
    ("ta", "Tamil"), ("te", "Telugu"), ("th", "Thai"), ("tr", "Turkish"), ("uk", "Ukrainian"), ("ur", "Urdu"), ("vi", "Vietnamese"),
];

pub fn is_lang(code: &str) -> bool {
    LANGS.iter().any(|l| l.0 == code)
}

/// The language to translate into: the chosen one, else Windows' display language (`system`, such
/// as "en-US"), else English.
pub fn target(chosen: &str, system: &str) -> &'static str {
    let find = |c: &str| LANGS.iter().find(|l| l.0.eq_ignore_ascii_case(c)).map(|l| l.0);
    let sys = system.to_ascii_lowercase();
    let main = sys.split('-').next().unwrap_or("");
    let of_system = match main {
        "zh" if ["tw", "hk", "mo", "hant"].iter().any(|r| sys.contains(r)) => "zh-TW",
        "zh" => "zh-CN",
        "nb" | "nn" => "no",
        m => m,
    };
    find(chosen).or_else(|| find(of_system)).unwrap_or("en")
}

/// Where the page at `url` is shown translated. None for pages Google cannot reach (local ones,
/// Shunno's own), and for one that is translated already.
pub fn page_url(url: &str, lang: &str) -> Option<String> {
    if !crate::sanitizer::is_public_http_url(url) || original_of(url).is_some() {
        return None;
    }
    let mut page = Url::parse(url).ok()?;
    // Never a name and password from the address.
    let _ = page.set_username("");
    let _ = page.set_password(None);
    page.set_fragment(None);
    let mut to = Url::parse("https://translate.google.com/translate").ok()?;
    to.query_pairs_mut().append_pair("sl", "auto").append_pair("tl", lang).append_pair("hl", "en").append_pair("u", page.as_str());
    Some(to.into())
}

pub fn text_url(text: &str, lang: &str) -> String {
    let text: String = text.chars().take(4000).collect();
    let mut to = Url::parse("https://translate.google.com/").expect("a constant");
    to.query_pairs_mut().append_pair("sl", "auto").append_pair("tl", lang).append_pair("op", "translate").append_pair("text", &text);
    to.into()
}

/// The page behind a translated one. Google writes "a-b.example.org" as "a--b-example-org.translate.goog".
pub fn original_of(url: &str) -> Option<String> {
    let u = Url::parse(url).ok()?;
    if u.host_str()? == "translate.google.com" && u.path() == "/translate" {
        let page = u.query_pairs().find(|(k, _)| k == "u")?.1.into_owned();
        return crate::sanitizer::is_public_http_url(&page).then_some(page);
    }
    let coded = u.host_str()?.strip_suffix(".translate.goog")?;
    let host = coded.replace("--", "\u{1}").replace('-', ".").replace('\u{1}', "-");
    let pairs: Vec<(String, String)> = u.query_pairs().into_owned().collect();
    let http = pairs.iter().any(|(k, v)| k == "_x_tr_sch" && v == "http");
    let port = pairs.iter().find(|(k, _)| k == "_x_tr_port").and_then(|(_, v)| v.parse::<u16>().ok()).map(|p| format!(":{p}")).unwrap_or_default();
    let mut to = Url::parse(&format!("{}://{host}{port}/", if http { "http" } else { "https" })).ok()?;
    to.set_path(u.path());
    // As they stand in the address: taken apart and put together again they could read differently.
    let own: Vec<&str> = u.query().unwrap_or("").split('&').filter(|p| !p.is_empty() && !p.starts_with("_x_tr_")).collect();
    to.set_query((!own.is_empty()).then(|| own.join("&")).as_deref());
    to.set_fragment(u.fragment());
    let to = String::from(to);
    crate::sanitizer::is_public_http_url(&to).then_some(to)
}
