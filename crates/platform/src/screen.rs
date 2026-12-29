//! What is on the screens: pictures of it, the windows that can be seen, and where things begin and end.
use crate::image::Pixels;
use crate::util::{hwnd, id};
use crate::wins;
use std::path::PathBuf;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A part of the desktop, in its pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area { x, y, w, h }
    }
    /// Between two corners, whichever they are. Both belong to it.
    pub fn between(a: (i32, i32), b: (i32, i32)) -> Area {
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        Area { x, y, w: (a.0 - b.0).abs() + 1, h: (a.1 - b.1).abs() + 1 }
    }
    pub fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    /// What the two have in common.
    pub fn within(&self, o: &Area) -> Option<Area> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (r, b) = ((self.x + self.w).min(o.x + o.w), (self.y + self.h).min(o.y + o.h));
        (r > x && b > y).then_some(Area { x, y, w: r - x, h: b - y })
    }
}

/// Takes pictures of a size again and again.
pub struct Camera {
    screen: HDC,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}
impl Camera {
    pub fn new(w: i32, h: i32) -> Option<Camera> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) if !bits.is_null() => Some(Camera { screen, dc, bitmap, old: SelectObject(dc, bitmap.into()), bits: bits as *mut u8, w, h }),
                _ => {
                    let _ = DeleteDC(dc);
                    ReleaseDC(None, screen);
                    None
                }
            }
        }
    }
    /// Look at what has its upper left corner there. `pointer`: with the pointer of the mouse in it.
    pub fn look(&self, x: i32, y: i32, pointer: bool) -> bool {
        unsafe {
            if BitBlt(self.dc, 0, 0, self.w, self.h, Some(self.screen), x, y, SRCCOPY | CAPTUREBLT).is_err() {
                return false;
            }
            if pointer {
                self.pointer(x, y);
            }
            let _ = GdiFlush();
        }
        true
    }
    unsafe fn pointer(&self, x: i32, y: i32) {
        unsafe {
            let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
            if GetCursorInfo(&mut c).is_err() || c.flags != CURSOR_SHOWING {
                return;
            }
            let mut i = ICONINFO::default();
            if GetIconInfo(HICON(c.hCursor.0), &mut i).is_ok() {
                let at = (c.ptScreenPos.x - x - i.xHotspot as i32, c.ptScreenPos.y - y - i.yHotspot as i32);
                let _ = DrawIconEx(self.dc, at.0, at.1, HICON(c.hCursor.0), 0, 0, 0, None, DI_NORMAL);
                let _ = DeleteObject(i.hbmMask.into());
                let _ = DeleteObject(i.hbmColor.into());
            }
        }
    }
    /// What was seen, row after row from the top.
    pub fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, self.w as usize * self.h as usize * 4) }
    }
    pub fn pixels(&self) -> Pixels {
        let mut bgra = self.bytes().to_vec();
        // The desktop is not see-through, but that is not written there.
        bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|c| c[3] = 255);
        Pixels { w: self.w as u32, h: self.h as u32, bgra }
    }
}
impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
            ReleaseDC(None, self.screen);
        }
    }
}
/// What can be seen in a part of the desktop.
pub fn grab(a: Area) -> Option<Pixels> {
    let c = Camera::new(a.w, a.h)?;
    c.look(a.x, a.y, false).then(|| c.pixels())
}

/// Several parts at the same moment.
pub fn grab_all(of: &[Area]) -> Vec<Option<Pixels>> {
    std::thread::scope(|s| {
        let all: Vec<_> = of.iter().map(|a| s.spawn(|| grab(*a))).collect();
        all.into_iter().map(|t| t.join().ok().flatten()).collect()
    })
}

/// Where Windows keeps captures, or films. It is made if it is not there yet.
pub fn folder(films: bool) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_Screenshots, FOLDERID_Videos};
    let at = crate::apps::known_dir(if films { &FOLDERID_Videos } else { &FOLDERID_Screenshots })?;
    std::fs::create_dir_all(&at).ok()?;
    Some(at)
}

/// Where the windows are that can be seen, front to back. Ours are none.
pub fn windows() -> Vec<Area> {
    let own = unsafe { GetCurrentProcessId() };
    let seen = |h: HWND| unsafe {
        let there = IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && wins::pid(h) != own && wins::stays(id(h));
        let mut r = RECT::default();
        let known = there && DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).is_ok();
        known.then(|| Area::new(r.left, r.top, r.right - r.left, r.bottom - r.top)).filter(|a| a.w > 40 && a.h > 40)
    };
    wins::all().into_iter().filter_map(seen).collect()
}
/// Whether a window of ours is in the pictures that are taken of the screen.
pub fn camera_shy(h: isize, on: bool) {
    unsafe {
        let _ = SetWindowDisplayAffinity(hwnd(h), if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
    }
}

/// Colours that differ by no more than this in any part are taken for the same.
const ALIKE: i32 = 12;
impl Pixels {
    fn at(&self, x: i32, y: i32) -> [i32; 3] {
        let i = (y as usize * self.w as usize + x as usize) * 4;
        [0, 1, 2].map(|c| self.bgra[i + c] as i32)
    }
    /// The colour there, as `0xrrggbb`.
    pub fn colour(&self, x: i32, y: i32) -> u32 {
        let [b, g, r] = self.at(x.clamp(0, self.w as i32 - 1), y.clamp(0, self.h as i32 - 1));
        (r << 16 | g << 8 | b) as u32
    }
    pub fn crop(&self, a: Area) -> Pixels {
        let Some(a) = a.within(&Area::new(0, 0, self.w as i32, self.h as i32)) else { return Pixels { w: 0, h: 0, bgra: vec![] } };
        let long = a.w as usize * 4;
        let mut bgra = Vec::with_capacity(long * a.h as usize);
        for y in a.y..a.y + a.h {
            let from = (y as usize * self.w as usize + a.x as usize) * 4;
            bgra.extend_from_slice(&self.bgra[from..from + long]);
        }
        Pixels { w: a.w as u32, h: a.h as u32, bgra }
    }
    /// From one point to where the colour changes on each side: how large what lies there is.
    pub fn extent(&self, x: i32, y: i32) -> Area {
        let (w, h) = (self.w as i32, self.h as i32);
        let (x, y) = (x.clamp(0, w - 1), y.clamp(0, h - 1));
        let of = self.at(x, y);
        let same = |x: i32, y: i32| self.at(x, y).iter().zip(of).all(|(a, b)| (a - b).abs() <= ALIKE);
        let go = |dx: i32, dy: i32| {
            let (mut x, mut y) = (x, y);
            while (0..w).contains(&(x + dx)) && (0..h).contains(&(y + dy)) && same(x + dx, y + dy) {
                (x, y) = (x + dx, y + dy);
            }
            (x, y)
        };
        Area::between((go(-1, 0).0, go(0, -1).1), (go(1, 0).0, go(0, 1).1))
    }
    /// Twice as large, softly. Small letters are easier to read that way.
    pub fn doubled(&self) -> Pixels {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut bgra = vec![0; w * h * 16];
        let at = |x: usize, y: usize, c: usize| self.bgra[(y.min(h - 1) * w + x.min(w - 1)) * 4 + c] as u32;
        for y in 0..h * 2 {
            for x in 0..w * 2 {
                let (x0, y0, fx, fy) = (x / 2, y / 2, x % 2, y % 2);
                for c in 0..4 {
                    let sum = at(x0, y0, c) + at(x0 + fx, y0, c) + at(x0, y0 + fy, c) + at(x0 + fx, y0 + fy, c);
                    bgra[(y * w * 2 + x) * 4 + c] = (sum / 4) as u8;
                }
            }
        }
        Pixels { w: self.w * 2, h: self.h * 2, bgra }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A light box of 6 by 3 on dark ground, with its corner at (4, 2).
    fn drawn() -> Pixels {
        let of = |x: u32, y: u32| if (4..10).contains(&x) && (2..5).contains(&y) { [200u8, 210, 220, 255] } else { [10, 10, 10, 255] };
        Pixels { w: 16, h: 9, bgra: (0..9).flat_map(|y| (0..16).flat_map(move |x| of(x, y))).collect() }
    }
    #[test]
    fn a_measure_ends_where_the_colour_changes() {
        let p = drawn();
        assert_eq!(p.extent(6, 3), Area::new(4, 2, 6, 3));
        assert_eq!(p.extent(0, 0), Area::new(0, 0, 16, 9));
    }
    #[test]
    fn a_part_is_cut_out_of_a_picture() {
        let c = drawn().crop(Area::new(9, 4, 40, 2));
        assert_eq!((c.w, c.h, c.colour(0, 0), c.colour(1, 0)), (7, 2, 0xdcd2c8, 0x0a0a0a));
        assert_eq!(drawn().crop(Area::new(50, 0, 3, 3)).w, 0);
    }
    #[test]
    fn corners_come_in_any_order() {
        assert_eq!(Area::between((9, 8), (3, 2)), Area::new(3, 2, 7, 7));
        assert_eq!(Area::new(0, 0, 10, 10).within(&Area::new(10, 0, 5, 5)), None);
    }
    #[test]
    fn twice_as_large_keeps_its_colours() {
        let d = drawn().doubled();
        assert_eq!((d.w, d.h, d.colour(12, 6), d.colour(0, 0)), (32, 18, 0xdcd2c8, 0x0a0a0a));
    }
}
