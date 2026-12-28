//! Crash record: Shunno is built with `panic = "abort"`, so a panic or a native fault ends the
//! process with no message. Both are written to `crash.log` in the app data folder (appended, the
//! file kept under 64 KB) so a crash can be traced from the user's report. Nothing is sent anywhere.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

const MAX_LOG: u64 = 64 * 1024;

fn stamp() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Appends one entry. Called while the process is failing, so it allocates little and ignores errors.
pub fn write(kind: &str, detail: &str) {
    let Some(p) = LOG_PATH.get() else { return };
    if std::fs::metadata(p).map(|m| m.len() > MAX_LOG).unwrap_or(false) {
        let _ = std::fs::remove_file(p);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "[{}] Shunno {} {}: {}", stamp(), env!("CARGO_PKG_VERSION"), kind, detail);
    }
}

/// The file `running`: when Shunno started and when it was last seen, in seconds. It goes at a proper
/// end, so one that is there at the start tells how long the run before lasted.
static RUNNING: OnceLock<(PathBuf, u64)> = OnceLock::new();

/// Did that run end within its first minute? (The page in front may be the reason.)
pub fn ended_at_once(running: &str) -> bool {
    let mut n = running.split_whitespace().filter_map(|x| x.parse::<u64>().ok());
    matches!((n.next(), n.next()), (Some(start), Some(seen)) if seen.saturating_sub(start) < 60)
}

pub fn begin(dir: &Path) -> bool {
    let p = dir.join("running");
    let before = std::fs::read_to_string(&p).unwrap_or_default();
    let _ = RUNNING.set((p, stamp()));
    alive();
    ended_at_once(&before)
}

/// Once a minute.
pub fn alive() {
    if let Some((p, start)) = RUNNING.get() {
        let _ = std::fs::write(p, format!("{start} {}", stamp()));
    }
}

pub fn end() {
    if let Some((p, _)) = RUNNING.get() {
        let _ = std::fs::remove_file(p);
    }
}

/// Text of one entry for a panic (message and source location).
pub fn panic_text(info: &std::panic::PanicHookInfo<'_>) -> String {
    let msg = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_string());
    let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
    let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
    format!("panic in thread {thread} at {at}: {msg}")
}

/// Installs the panic hook and, on Windows, a last chance handler for native faults.
pub fn install(dir: PathBuf) {
    let _ = LOG_PATH.set(dir.join("crash.log"));
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write("crash", &panic_text(info));
        default(info);
    }));
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter;
        SetUnhandledExceptionFilter(Some(native_fault));
    }
}

#[cfg(windows)]
unsafe extern "system" fn native_fault(info: *const windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    let (code, addr) = if !info.is_null() && !(*info).ExceptionRecord.is_null() {
        let r = &*(*info).ExceptionRecord;
        (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize)
    } else {
        (0, 0)
    };
    // Offset inside the EXE, so the address means something without the load address.
    let base = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).map(|h| h.0 as usize).unwrap_or(0);
    let off = if addr >= base && base != 0 { format!("ShunnoBrowser.exe+0x{:x}", addr - base) } else { format!("0x{addr:x} (outside the EXE)") };
    write("native fault", &format!("code 0x{code:08x} at {off}"));
    0 // EXCEPTION_CONTINUE_SEARCH: Windows' own error handling (and WER) still runs
}
