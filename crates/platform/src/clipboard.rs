//! Text on the clipboard.
use crate::util::text;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// Longer than anybody pastes into a field, in UTF-16 units.
const MOST: usize = 1 << 16;

/// Another program may be busy with it for a moment.
fn open() -> bool {
    (0..10).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        unsafe { OpenClipboard(None).is_ok() }
    })
}

pub fn read() -> Option<String> {
    if !open() {
        return None;
    }
    unsafe {
        let found = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let h = HGLOBAL(h.0);
            let p = GlobalLock(h) as *const u16;
            if p.is_null() {
                return None;
            }
            let n = (GlobalSize(h) / 2).min(MOST);
            let s = text(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(h);
            Some(s)
        });
        let _ = CloseClipboard();
        found
    }
}

pub fn write(s: &str) -> bool {
    let units: Vec<u16> = s.encode_utf16().chain([0]).collect();
    if !open() {
        return false;
    }
    unsafe {
        let done = (|| {
            EmptyClipboard()?;
            let h = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2)?;
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                let _ = GlobalFree(Some(h));
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
            let _ = GlobalUnlock(h);
            // From here on it belongs to Windows.
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(h.0)))
        })();
        let _ = CloseClipboard();
        done.is_ok()
    }
}
