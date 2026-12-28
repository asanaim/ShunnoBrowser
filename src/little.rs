//! Little Shunno (Arc's "Little Arc") and the Windows integration it needs:
//! * a small quick window for links opened from other apps and for Ctrl+Alt+N anywhere;
//! * single instance: a second launch hands its link to the running browser (WM_COPYDATA);
//! * registration as a browser, so Windows can make Shunno the default for web links.

/// WM_COPYDATA tag for "open this" messages between Shunno processes.
pub const COPYDATA_TAG: usize = 0x5348_4E4F; // "SHNO"
/// Global hotkey id for Ctrl+Alt+N.
pub const HOTKEY_ID: i32 = 0x534E;

/// What a command-line argument asks for: a web/file URL to open, or nothing usable.
pub fn url_from_arg(arg: &str) -> Option<String> {
    let a = arg.trim().trim_matches('"');
    if a.is_empty() || a.starts_with('-') {
        return None;
    }
    let lower = a.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return url::Url::parse(a).ok().map(|u| u.to_string());
    }
    if lower.starts_with("file:///") {
        return Some(a.to_string());
    }
    // A local .htm/.html/.pdf/.svg path handed over by Explorer.
    let p = std::path::Path::new(a);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if p.is_absolute() && matches!(ext.as_str(), "htm" | "html" | "xhtml" | "pdf" | "svg") {
        return url::Url::from_file_path(p).ok().map(|u| u.to_string());
    }
    None
}

/// First URL among the process arguments (skipping the executable).
pub fn url_from_args<I: IntoIterator<Item = String>>(args: I) -> Option<String> {
    args.into_iter().skip(1).find_map(|a| url_from_arg(&a))
}

/// Named mutex that marks a running profile (the default keeps the original name).
pub fn instance_mutex_name(profile: &str) -> String {
    if profile == crate::state::DEFAULT_PROFILE {
        "Local\\ShunnoBrowser.SingleInstance".to_string()
    } else {
        format!("Local\\ShunnoBrowser.SingleInstance.{profile}")
    }
}

/// Is a profile open in some Shunno process right now?
#[cfg(windows)]
pub fn profile_running(profile: &str) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    let name: Vec<u16> = instance_mutex_name(profile).encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, windows::core::PCWSTR(name.as_ptr())) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}
#[cfg(not(windows))]
pub fn profile_running(_profile: &str) -> bool {
    false
}

fn hwnd_file() -> std::path::PathBuf {
    crate::state::BrowserStorage::app_data_dir().join("instance.hwnd")
}

/// Record the main window so a later launch can find it.
pub fn publish_main_window(hwnd: isize) {
    let _ = std::fs::write(hwnd_file(), hwnd.to_string());
}

/// Payload asking a running profile to open Little Shunno (Ctrl+Alt+N routed to it).
pub const LITTLE_PAYLOAD: &str = "shunno:little";

/// Give `payload` (a URL, LITTLE_PAYLOAD, or "" for "come forward") to the main window of a
/// running profile. True when that window took it.
#[cfg(windows)]
pub fn send_to_profile(profile: &str, payload: &str) -> bool {
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, GetWindowThreadProcessId, IsWindow, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_COPYDATA};
    let file = crate::state::profile_dir_in(&crate::state::BrowserStorage::shared_data_dir(), profile).join("instance.hwnd");
    let Some(hwnd) = std::fs::read_to_string(file).ok().and_then(|s| s.trim().parse::<isize>().ok()) else {
        return false;
    };
    unsafe {
        let target = HWND(hwnd as *mut _);
        if !IsWindow(Some(target)).as_bool() {
            return false;
        }
        // Window handles are reused: only talk to a window that belongs to a Shunno process
        // (same EXE as this one), and let only that process take the foreground.
        let mut pid = 0u32;
        GetWindowThreadProcessId(target, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return false;
        }
        let Ok(proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let named = QueryFullProcessImageNameW(proc, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(proc);
        let theirs = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
        if !named || !same_program(&theirs) {
            return false;
        }
        let _ = AllowSetForegroundWindow(pid);
        let data: Vec<u16> = payload.encode_utf16().collect();
        let cds = COPYDATASTRUCT { dwData: COPYDATA_TAG, cbData: (data.len() * 2) as u32, lpData: data.as_ptr() as *mut core::ffi::c_void };
        let mut result = 0usize;
        SendMessageTimeoutW(target, WM_COPYDATA, WPARAM(0), LPARAM(&cds as *const _ as isize), SMTO_ABORTIFHUNG, 3000, Some(&mut result)).0 != 0
    }
}
#[cfg(not(windows))]
pub fn send_to_profile(_profile: &str, _payload: &str) -> bool {
    false
}

/// Is `other` this program? Same folder, and a file name starting with ours, so an instance whose
/// EXE was just renamed by an update (`ShunnoBrowser.old.exe`) still counts.
pub fn same_program(other: &std::path::Path) -> bool {
    let Ok(ours) = std::env::current_exe() else { return false };
    let low = |p: Option<&std::ffi::OsStr>| p.map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (Some(our_dir), Some(their_dir)) = (ours.parent(), other.parent()) else { return false };
    let stem = low(ours.file_stem());
    // Exactly this EXE, or its `.old.exe` name during an update; not any file that starts the same.
    let theirs = low(other.file_name());
    !stem.is_empty()
        && low(Some(our_dir.as_os_str())) == low(Some(their_dir.as_os_str()))
        && (theirs == low(ours.file_name()) || theirs == format!("{stem}.old.exe"))
}

/// If this profile is already running, give it `url` (or ask it to come forward) and return true:
/// the caller should exit. Holds a named mutex for the life of the first instance.
#[cfg(windows)]
pub fn hand_off_to_running_instance(url: Option<&str>) -> bool {
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
    let handle = unsafe {
        // One instance per profile: each profile is its own process and window.
        let name: Vec<u16> = instance_mutex_name(crate::state::profile_id()).encode_utf16().chain(std::iter::once(0)).collect();
        let m = CreateMutexW(None, true, windows::core::PCWSTR(name.as_ptr()));
        match m {
            Ok(h) if GetLastError() == ERROR_ALREADY_EXISTS => h,
            // First instance: keep the handle open (leaked on purpose) so the name stays taken.
            other => {
                std::mem::forget(other);
                return false;
            }
        }
    };
    // The running instance may still be starting (its window not published yet): wait for it
    // rather than starting a second copy of the same profile, which would share its data folder.
    // It may also be on its way out (restart after an update): once its owning thread has exited
    // the mutex can be taken, and this launch becomes the instance.
    for _ in 0..40 {
        let taken = send_to_profile(crate::state::profile_id(), url.unwrap_or(""));
        // One that took it may still be closing (the versions before 2.56 restart like that after an
        // update): it is watched a little before this process leaves.
        const STAYS_MS: u32 = 2000;
        let w = unsafe { WaitForSingleObject(handle, if taken { STAYS_MS } else { 0 }) };
        if w == WAIT_OBJECT_0 || w == WAIT_ABANDONED {
            // Owned now; the handle stays open for the life of the process.
            return false;
        }
        if taken {
            unsafe {
                let _ = CloseHandle(handle);
            }
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    unsafe {
        let _ = CloseHandle(handle);
    }
    true
}
#[cfg(not(windows))]
pub fn hand_off_to_running_instance(_url: Option<&str>) -> bool {
    false
}

/// Read a COPYDATASTRUCT sent by `hand_off_to_running_instance`.
#[cfg(windows)]
pub unsafe fn read_copydata(lparam: isize) -> Option<String> {
    use windows::Win32::System::DataExchange::COPYDATASTRUCT;
    let cds = (lparam as *const COPYDATASTRUCT).as_ref()?;
    if cds.dwData != COPYDATA_TAG || cds.cbData % 2 != 0 || cds.cbData > 64 * 1024 {
        return None;
    }
    if cds.cbData == 0 {
        return Some(String::new());
    }
    if cds.lpData.is_null() {
        return None;
    }
    // Read bytes (no alignment assumption) and decode UTF-16LE.
    let bytes = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(String::from_utf16_lossy(&units))
}

/// Register Shunno as a browser for this user (no admin rights needed) and open the Windows
/// "Default apps" page on it. Windows requires the user to confirm the choice there.
#[cfg(windows)]
pub fn register_as_browser() -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows::Win32::UI::Shell::{SHChangeNotify, ShellExecuteW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().to_string();
    let open_cmd = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let set = |key: &str, name: Option<&str>, val: &str| -> Result<(), String> {
        let wide: Vec<u16> = val.encode_utf16().chain(Some(0)).collect();
        let k = HSTRING::from(key);
        let n = name.map(HSTRING::from);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &k,
                n.as_ref().map(|h| PCWSTR(h.as_ptr())).unwrap_or(PCWSTR::null()),
                REG_SZ.0,
                Some(wide.as_ptr() as *const core::ffi::c_void),
                (wide.len() * 2) as u32,
            )
            .ok()
            .map_err(|e| format!("{key}: {e}"))
        }
    };
    let cap = r"Software\Clients\StartMenuInternet\ShunnoBrowser\Capabilities";
    set(r"Software\Classes\ShunnoURL", None, "Shunno Browser Document")?;
    set(r"Software\Classes\ShunnoURL\DefaultIcon", None, &icon)?;
    set(r"Software\Classes\ShunnoURL\shell\open\command", None, &open_cmd)?;
    set(r"Software\Clients\StartMenuInternet\ShunnoBrowser", None, "Shunno Browser")?;
    set(r"Software\Clients\StartMenuInternet\ShunnoBrowser\DefaultIcon", None, &icon)?;
    set(r"Software\Clients\StartMenuInternet\ShunnoBrowser\shell\open\command", None, &format!("\"{exe}\""))?;
    set(cap, Some("ApplicationName"), "Shunno Browser")?;
    set(cap, Some("ApplicationDescription"), "Lightweight, private browser with a built-in download manager.")?;
    set(cap, Some("ApplicationIcon"), &icon)?;
    for scheme in ["http", "https"] {
        set(&format!(r"{cap}\URLAssociations"), Some(scheme), "ShunnoURL")?;
    }
    for ext in [".htm", ".html", ".xhtml", ".svg", ".pdf"] {
        set(&format!(r"{cap}\FileAssociations"), Some(ext), "ShunnoURL")?;
    }
    set(r"Software\RegisteredApplications", Some("Shunno Browser"), cap)?;
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from("ms-settings:defaultapps?registeredAppUser=Shunno%20Browser"), None, None, SW_SHOWNORMAL);
    }
    Ok(())
}
#[cfg(not(windows))]
pub fn register_as_browser() -> Result<(), String> {
    Err("Windows only".into())
}

/// Register Ctrl+Alt+N for Little Shunno on `hwnd` (delivered as WM_HOTKEY). False if taken.
#[cfg(windows)]
pub fn register_hotkey(hwnd: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT};
    if HOTKEY_HELD.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    // Only one process can own Ctrl+Alt+N; the others retry, so it survives that window closing.
    let ok = unsafe { RegisterHotKey(Some(HWND(hwnd as *mut _)), HOTKEY_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x4E).is_ok() };
    HOTKEY_HELD.store(ok, std::sync::atomic::Ordering::Relaxed);
    ok
}
/// The window holding Ctrl+Alt+N closed (Windows frees the shortcut): allow registering again.
pub fn hotkey_owner_closed() {
    HOTKEY_HELD.store(false, std::sync::atomic::Ordering::Relaxed);
}
static HOTKEY_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(not(windows))]
pub fn register_hotkey(_hwnd: isize) -> bool {
    false
}

/// The Little window's own toolbar: address/search field, "Open in Shunno", theme-aware.
pub const BAR_HTML: &str = r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>Little Shunno</title><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"><style>
  :root { --bg:#f0f0f3; --field:#ffffff; --text:#1c2024; --muted:#60646c; --blue:#0062eb; --focus:#0062eb; --border:#d9d9e0; }
  body.dark { --bg:#18191b; --field:#212225; --text:#edeef0; --muted:#b0b4ba; --border:#363a3f; }
  html,body { margin:0; height:100%; background:var(--bg); color:var(--text);
    font:14px "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif; overflow:hidden; user-select:none; }
  .bar { display:flex; align-items:center; gap:8px; height:100%; padding:0 10px; box-sizing:border-box; border-bottom:1px solid var(--border); }
  input { flex:1; height:28px; border:1px solid var(--border); border-radius:9999px; background:var(--field); color:var(--text);
    padding:0 14px; font:inherit; outline:none; user-select:text; }
  input:focus { outline:2px solid var(--focus); outline-offset:-1px; }
  button { height:28px; border:none; border-radius:8px; padding:0 12px; font-family:inherit; font-size:12px; font-weight:400; cursor:pointer; }
  .open { background:var(--blue); color:#fff; border-radius:9999px; }
  button:active { transform:scale(.95); }
  .ghost { background:transparent; color:var(--muted); padding:0 10px; font-size:20px; font-weight:400; line-height:1; }
  .ghost:hover { background:var(--border); color:var(--text); }
  #not-secure { font-size:12px; font-weight:600; color:#b7272c; white-space:nowrap; }
  body.dark #not-secure { color:#ff9592; }
  /* Permission request: a pill that slides in beside the address, instead of a dialog. */
  .perm { display:none; align-items:center; gap:6px; height:30px; padding:0 4px 0 10px; border-radius:9999px;
    background:rgba(0,98,235,.10); font-size:12px; white-space:nowrap; max-width:60%; animation:pin .22s cubic-bezier(.2,.8,.2,1) both; }
  .perm.on { display:flex; }
  .perm .t { overflow:hidden; text-overflow:ellipsis; }
  .perm button { height:22px; border-radius:9999px; padding:0 10px; font-size:12px; }
  .perm .deny { background:rgba(118,118,128,.18); color:var(--text); }
  .perm .allow { background:var(--blue); color:#fff; }
  @keyframes pin { from { opacity:0; transform:translateY(-4px) scale(.97); } to { opacity:1; transform:none; } }
</style></head><body>
<div class="bar">
  <button class="ghost" title="Back" onclick="send('BACK')">&#8249;</button>
  <span id="not-secure" style="display:none" title="This page is not encrypted, or its certificate is wrong. Others on the way can read and change it: type no password here.">Not secure</span>
  <input id="u" placeholder="Search or enter address" aria-label="Search or enter address" spellcheck="false"
    onkeydown="if(event.key==='Enter'){send('NAV:'+this.value);this.blur();} if(event.key==='Escape'){send('CLOSE');}">
  <div class="perm" id="perm"></div>
  <button class="open" title="Move this page into the main Shunno window" onclick="send('OPEN')">Open in Shunno</button>
</div>
<script>
  function send(m){ window.ipc.postMessage(m); }
  // `bad`: not encrypted, or a wrong certificate. The caret may still be in the field while the page
  // has the keyboard: the address shown is the page's all the same.
  window.__setUrl = function(u, bad){
    const i = document.getElementById('u');
    if (document.activeElement !== i || !document.hasFocus()) i.value = (u==='about:blank') ? '' : u;
    document.getElementById('not-secure').style.display = bad ? '' : 'none';
  };
  window.__setDark = function(d){ document.body.classList.toggle('dark', !!d); };
  window.__perm = function(o){
    const el = document.getElementById('perm');
    if (!o) { el.className = 'perm'; el.dataset.k = ''; el.textContent = ''; return; }
    if (el.dataset.k === String(o.id)) return;
    el.dataset.k = String(o.id);
    el.textContent = '';
    const t = document.createElement('span'); t.className = 't';
    const b = document.createElement('b'); b.textContent = o.host;
    t.append(o.icon + ' ', b, ' wants to ' + o.label);
    t.title = o.origin;
    const mk = (cls, text, d) => { const x = document.createElement('button'); x.className = cls; x.textContent = text; x.onclick = () => send('PERM:' + o.id + '|' + d); return x; };
    el.append(t, mk('deny', 'Block', 'block'), mk('allow', 'Allow', 'allow'));
    el.className = 'perm on';
  };
  window.__focus = function(){ const i=document.getElementById('u'); i.focus(); i.select(); };
</script></body></html>"##;
