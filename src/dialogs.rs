//! Windows' own dialogs, and what Windows says about itself.

use super::*;

/// Open a file the way double-clicking it in Explorer does.
#[cfg(windows)]
pub(crate) fn open_with_default_app(path: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let dir = std::path::Path::new(path).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(path), None, &HSTRING::from(dir), SW_SHOWNORMAL);
    }
}

#[cfg(not(windows))]
pub(crate) fn open_with_default_app(_path: &str) {}

pub(crate) fn backup_file_kind() -> FileKind {
    FileKind { label: "Shunno backup", ext: backup::EXTENSION, name: format!("Shunno backup.{}", backup::EXTENSION), save: "Save Backup", open: "Restore Backup" }
}

/// The kind of file a dialog is about: its description, extension, suggested name and the titles of
/// the Save and the Open dialog.
pub(crate) struct FileKind {
    pub(crate) label: &'static str,
    pub(crate) ext: &'static str,
    pub(crate) name: String,
    pub(crate) save: &'static str,
    pub(crate) open: &'static str,
}

/// Windows' own Open or Save dialog.
#[cfg(windows)]
pub(crate) fn file_dialog(hwnd: isize, save: bool, kind: &FileKind) -> Option<std::path::PathBuf> {
    use windows::core::{w, Interface, HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, SIGDN_FILESYSPATH};
    unsafe {
        let dlg: IFileDialog = if save {
            let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            d.cast().ok()?
        } else {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
            d.cast().ok()?
        };
        let (label, spec) = (HSTRING::from(format!("{} (*.{})", kind.label, kind.ext)), HSTRING::from(format!("*.{}", kind.ext)));
        let filters = [
            COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) },
            COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
        ];
        let _ = dlg.SetFileTypes(&filters);
        let _ = dlg.SetTitle(&HSTRING::from(if save { kind.save } else { kind.open }));
        if save {
            let _ = dlg.SetFileName(&HSTRING::from(kind.name.as_str()));
            let _ = dlg.SetDefaultExtension(&HSTRING::from(kind.ext));
        }
        dlg.Show(Some(HWND(hwnd as *mut _))).ok()?;
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
        out.map(std::path::PathBuf::from)
    }
}

#[cfg(not(windows))]
pub(crate) fn file_dialog(_hwnd: isize, _save: bool, _kind: &FileKind) -> Option<std::path::PathBuf> {
    None
}

/// Windows' own dialog for choosing a folder, opened at `start`.
#[cfg(windows)]
pub(crate) fn folder_dialog(hwnd: isize, title: &str, start: &std::path::Path) -> Option<std::path::PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dlg.SetOptions(dlg.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = dlg.SetTitle(&HSTRING::from(title));
        if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start), None) {
            let _ = dlg.SetFolder(&item);
        }
        dlg.Show(Some(HWND(hwnd as *mut _))).ok()?;
        let p = dlg.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let out = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
        out.map(std::path::PathBuf::from)
    }
}

#[cfg(not(windows))]
pub(crate) fn folder_dialog(_hwnd: isize, _title: &str, _start: &std::path::Path) -> Option<std::path::PathBuf> {
    None
}

/// The window's native handle.
#[cfg(windows)]
pub(crate) fn window_handle(window: &Window) -> isize {
    use tao::platform::windows::WindowExtWindows;
    window.hwnd() as isize
}

#[cfg(not(windows))]
pub(crate) fn window_handle(_window: &Window) -> isize {
    0
}

/// Windows' display language, such as "en-US".
#[cfg(windows)]
pub(crate) fn windows_language() -> String {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES};
    let mut buf = [0u16; 85];
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut buf), LOCALE_ALLOW_NEUTRAL_NAMES) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

#[cfg(not(windows))]
pub(crate) fn windows_language() -> String {
    String::new()
}
