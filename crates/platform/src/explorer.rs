//! Puts `explorer/explorer.rs` into Explorer, and takes it out again.
use crate::util::data_dir;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static LIBRARY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/explorer.dll"));

/// The library as a file, because Windows loads nothing else. Explorer may still hold on to the one of another version, so
/// each has its own name.
fn file() -> Option<PathBuf> {
    if LIBRARY.is_empty() {
        return None;
    }
    let mut h = DefaultHasher::new();
    LIBRARY.hash(&mut h);
    let (dir, name) = (data_dir(), format!("explorer-{:016x}.dll", h.finish()));
    let path = dir.join(&name);
    if std::fs::read(&path).is_ok_and(|b| b == LIBRARY) {
        return Some(path);
    }
    for f in std::fs::read_dir(&dir).ok()?.flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if n.starts_with("explorer-") && n.ends_with(".dll") {
            let _ = std::fs::remove_file(f.path());
        }
    }
    std::fs::write(&path, LIBRARY).ok()?;
    Some(path)
}

/// Hears Alt+Tab in Explorer for as long as it lives.
pub struct Ear {
    hook: HHOOK,
    thread: u32,
    library: HMODULE,
}
impl Ear {
    pub fn new() -> Option<Ear> {
        unsafe {
            let h = FindWindowW(w!("ApplicationManager_DesktopShellWindow"), None).ok()?;
            let thread = GetWindowThreadProcessId(h, None);
            let path = file()?;
            let library = LoadLibraryExW(&HSTRING::from(path.as_path()), None, LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR).ok()?;
            let ear = GetProcAddress(library, s!("heard")).and_then(|f| {
                let f = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT>(f);
                SetWindowsHookExW(WH_GETMESSAGE, Some(f), Some(library.into()), thread).ok()
            });
            let Some(hook) = ear else {
                let _ = FreeLibrary(library);
                return None;
            };
            Some(Ear { hook, thread, library })
        }
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWindowsHookEx(self.hook);
            // Explorer lets go of the library with its next message.
            let _ = PostThreadMessageW(self.thread, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = FreeLibrary(self.library);
        }
    }
}
