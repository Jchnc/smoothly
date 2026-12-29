//! Text and pictures on the clipboard.
use crate::image::Pixels;
use crate::util::text;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};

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
    let bytes: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    replace(&[(CF_UNICODETEXT.0 as u32, &bytes)])
}
/// `png` is the same picture as a file, for those who take it that way.
pub fn write_picture(p: &Pixels, png: &[u8]) -> bool {
    let head =
        BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: p.w as i32, biHeight: p.h as i32, biPlanes: 1, biBitCount: 32, biSizeImage: p.w * p.h * 4, ..Default::default() };
    let head = unsafe { std::slice::from_raw_parts(&head as *const _ as *const u8, size_of::<BITMAPINFOHEADER>()) };
    // There the last row comes first.
    let rows = p.bgra.chunks_exact(p.w as usize * 4).rev().flatten();
    let dib: Vec<u8> = head.iter().chain(rows).copied().collect();
    let name = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    replace(&[(name, png), (CF_DIB.0 as u32, &dib)])
}

/// One thing in several forms, in place of what was there.
fn replace(forms: &[(u32, &[u8])]) -> bool {
    if !open() {
        return false;
    }
    unsafe {
        let done = EmptyClipboard().is_ok() && forms.iter().all(|(form, bytes)| give(*form, bytes).is_ok());
        let _ = CloseClipboard();
        done
    }
}
unsafe fn give(form: u32, bytes: &[u8]) -> Result<()> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(h));
            return Err(Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        // From here on it belongs to Windows.
        SetClipboardData(form, Some(HANDLE(h.0))).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::HBITMAP;
    use windows::Win32::System::Ole::CF_BITMAP;
    use windows::Win32::System::StationsAndDesktops::*;
    #[test]
    #[ignore = "moves the whole process to a clipboard of its own, so run it alone"]
    fn a_picture_comes_back_as_it_was() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            // Nobody's clipboard is touched: another window station has another one.
            let apart = CreateWindowStationW(None, 0, 0x37f, None).unwrap();
            SetProcessWindowStation(apart).unwrap();
            let p = Pixels { w: 3, h: 2, bgra: (0..24).map(|i| if i % 4 == 3 { 255 } else { i * 9 }).collect() };
            let png = crate::image::png(&p).unwrap();
            assert!(write_picture(&p, &png));
            assert!(open());
            let made = GetClipboardData(CF_BITMAP.0 as u32).unwrap();
            let back = crate::image::from_hbitmap(HBITMAP(made.0)).unwrap();
            let h = HGLOBAL(GetClipboardData(RegisterClipboardFormatW(w!("PNG"))).unwrap().0);
            let bytes = std::slice::from_raw_parts(GlobalLock(h) as *const u8, png.len()).to_vec();
            let _ = CloseClipboard();
            assert_eq!((back.w, back.h, back.colour(0, 0), back.colour(2, 1)), (3, 2, p.colour(0, 0), p.colour(2, 1)));
            assert_eq!(crate::image::decode(&bytes, 0).unwrap(), p);
            assert!(write("texto") && read().as_deref() == Some("texto"));
        }
    }
}
