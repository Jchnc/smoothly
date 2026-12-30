//! What sits inside Explorer while a program that runs as administrator is in front, and only then. Windows hands Alt+Tab
//! to Explorer and to nobody else. This passes it on to the shell, sees nothing else, and leaves everything as it is
//! when the shell does not answer.
//!
//! `build.rs` makes a library of a few kilobytes out of this one file. It has no runtime and nothing in it that can fail:
//! an error here would take the desktop with it.
#![no_std]
#![allow(clippy::missing_safety_doc)]
use core::ffi::c_void;
use core::ptr::null_mut;

type Handle = *mut c_void;

#[repr(C)]
pub struct Msg {
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    at: [i32; 2],
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CallNextHookEx(hook: Handle, code: i32, wparam: usize, lparam: isize) -> isize;
    fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
    fn IsHungAppWindow(window: Handle) -> i32;
    fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
    fn AllowSetForegroundWindow(process: u32) -> i32;
    fn PostMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> i32;
}

const fn wide<const N: usize>(s: &[u8; N]) -> [u16; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = s[i] as u16;
        i += 1;
    }
    out
}
/// `keys::HOLDER` and `keys::SWITCH`.
static HOLDER: [u16; 13] = wide(b"SmoothlyKeys\0");
const SWITCH: u32 = 0x8051;

const HC_ACTION: i32 = 0;
const PM_REMOVE: usize = 1;
const WM_NULL: u32 = 0;
const WM_HOTKEY: u32 = 0x312;
const MOD_ALT: usize = 1;
const MOD_SHIFT: usize = 4;
const VK_TAB: usize = 9;

#[unsafe(no_mangle)]
pub unsafe extern "system" fn heard(code: i32, wparam: usize, lparam: isize) -> isize {
    if code == HC_ACTION && wparam == PM_REMOVE && lparam != 0 {
        let m = unsafe { &mut *(lparam as *mut Msg) };
        let (with, key) = (m.lparam as usize & 0xFFFF, m.lparam as usize >> 16 & 0xFFFF);
        if m.message == WM_HOTKEY && key == VK_TAB && with & !MOD_SHIFT == MOD_ALT && unsafe { pass_on(with & MOD_SHIFT != 0) } {
            m.message = WM_NULL;
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}
unsafe fn pass_on(back: bool) -> bool {
    unsafe {
        let to = FindWindowW(HOLDER.as_ptr(), null_mut());
        if to.is_null() || IsHungAppWindow(to) != 0 {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(to, &mut process);
        // The key was Explorer's, and with it the right to bring something to the front.
        AllowSetForegroundWindow(process);
        PostMessageW(to, SWITCH, back as usize, 0) != 0
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn entry(_: Handle, _: u32, _: Handle) -> i32 {
    1
}
#[panic_handler]
fn never(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
