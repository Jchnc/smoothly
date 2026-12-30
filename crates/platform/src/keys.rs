//! The keys the shell answers instead of Windows. The hook has a thread to itself: whatever the
//! rest of the program does, typing stays immediate.
//!
//! Over a program that runs as administrator the hook hears nothing. But Windows still tells whoever has registered a key
//! that it goes down, whatever is in front, and lets them come forward. So Win is registered there, and with it a window
//! nobody sees takes the keyboard for as long as the key is held: the hook hears the rest. If it becomes a shortcut of
//! Windows after all, the program gets the keyboard back before that key arrives.
//!
//! A click can take the keyboard away from us while Win is down, and then nobody tells us that it goes up. So Windows must
//! not be waiting for that: as soon as Win is down another key follows that means nothing, and with that Win no longer
//! counts as pressed alone. From then on Windows opens no Start, wherever Win is let go of.
use crate::explorer::Ear;
use crate::util::{hwnd, id};
use crate::{wins, Post};
use smoothly_core::settings::Tool;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::{GetTickCount, GetTickCount64};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    /// The Windows key on its own.
    Win,
    /// Win+1…9, counted from 0; with Shift: a new window.
    App(usize, bool),
    Quick,
    /// Win+N: the notifications in the home panel.
    Notifications,
    Tray,
    Search,
    /// Win+V: what was copied.
    Clips,
    /// Ctrl+Win+V: the volume of each app, and where the sound goes.
    Sound,
    /// Alt+Tab pressed; true goes backwards.
    Switch(bool),
    /// Alt released: go to the chosen window.
    SwitchDone,
    /// A key pressed while the switcher is open.
    SwitchKey(u16),
    VolumeUp,
    VolumeDown,
    Mute,
    /// Win+Shift and the letter of a tool.
    Tool(Tool),
    /// Keys that may have changed the language of the keyboard, or how its input method writes.
    Language,
    /// A shortcut that belongs to Windows, but Windows did not get to see it. With Shift?
    Native(u16, bool),
}

/// Handle standalone Win while leaving Win combinations to Windows.
pub static WIN_ONLY: AtomicBool = AtomicBool::new(false);
pub static WIN: AtomicBool = AtomicBool::new(false);
pub static ALT_TAB: AtomicBool = AtomicBool::new(false);
pub static VOLUME: AtomicBool = AtomicBool::new(false);
pub static CLIPS: AtomicBool = AtomicBool::new(false);
pub static NOTES: AtomicBool = AtomicBool::new(false);
pub static TOOLS: AtomicBool = AtomicBool::new(false);
/// Whether anybody wants to know of `Key::Language`: 1 for another language, 2 also for another way to write the same one.
pub static LANGUAGE: AtomicU8 = AtomicU8::new(0);
/// Set by the shell while the window switcher is open.
pub static SWITCHING: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// The window in front if it belongs to a program whose keys do not reach us, else 0. Windows of ours do not count.
static OVER: AtomicIsize = AtomicIsize::new(0);
/// The last one there was. As long as it exists a click may bring it back at any moment, faster than Win can be registered.
static LAST: AtomicIsize = AtomicIsize::new(0);
/// The window that takes the keyboard from it, while there is one.
static HOLDS: AtomicIsize = AtomicIsize::new(0);
/// Who is to have the keyboard next, see `give`.
static GIVING: AtomicIsize = AtomicIsize::new(0);
/// When keys for a screenshot were pressed last, in milliseconds since the start of Windows; 0 for never.
static SNIP: AtomicU64 = AtomicU64::new(0);

/// Seconds since keys for a screenshot were pressed: Print Screen or Win+Shift+S.
pub fn since_snip() -> Option<u64> {
    let t = SNIP.load(Relaxed);
    (t != 0).then(|| unsafe { GetTickCount64() }.saturating_sub(t) / 1000)
}

const SHIFTS: [VIRTUAL_KEY; 3] = [VK_LSHIFT, VK_RSHIFT, VK_SHIFT];

/// What to do with one key event. No system calls, so it can be tested.
#[derive(Debug)]
struct Machine {
    win: bool,
    /// By a finger, not by a program.
    by_hand: bool,
    /// Windows itself has seen a Win key held during this press.
    win_async: bool,
    /// Hardware timestamp when `win` became true.
    win_at: u32,
    /// Something else was pressed while Win was down, and Windows saw it.
    used: bool,
    /// Something was pressed and we kept it, so Windows thinks Win was pressed alone.
    kept: bool,
    /// Ctrl, Alt or Shift was held too, as at the beginning of a shortcut. Then letting go of Win does not mean Start.
    with: bool,
    alt: bool,
    /// Alt as Windows held it before this event. A remapping tool may swallow the Alt that we saw and send Win instead.
    held_alt: bool,
    shift: bool,
    /// Windows itself has seen a Shift key held during this press, and when that began.
    shift_async: bool,
    shift_at: u32,
    alt_kept: bool,
    /// Windows does not know that Win is down, see `On::deaf`.
    hidden: bool,
    down: [bool; 256],
    /// Keys whose press never got to Windows.
    eaten: [bool; 256],
}
impl Default for Machine {
    fn default() -> Self {
        Self {
            win: false,
            by_hand: false,
            win_async: false,
            win_at: 0,
            used: false,
            kept: false,
            with: false,
            alt: false,
            held_alt: false,
            shift: false,
            shift_async: false,
            shift_at: 0,
            alt_kept: false,
            hidden: false,
            down: [false; 256],
            eaten: [false; 256],
        }
    }
}
#[derive(Debug, PartialEq, Default)]
struct Verdict {
    swallow: bool,
    /// Slip a meaningless key in, so that releasing Win or Alt does not count as pressing it alone.
    mask: bool,
    key: Option<Key>,
}
struct On {
    win_only: bool,
    win: bool,
    alt_tab: bool,
    volume: bool,
    clips: bool,
    notes: bool,
    tools: bool,
    switching: bool,
    /// Windows refuses the keys we would slip in. Some games see to that, even while they are minimised. Then the only
    /// way to keep its Start menu closed is not to tell it about Win at all.
    deaf: bool,
}

/// The modifiers as Windows sees them.
#[derive(Clone, Copy)]
struct Held {
    win: bool,
    alt: bool,
    shift: bool,
    ctrl: bool,
}

fn held(v: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(v.0 as i32) < 0 }
}
impl Held {
    fn now() -> Held {
        Held { win: held(VK_LWIN) || held(VK_RWIN), alt: held(VK_MENU), shift: held(VK_SHIFT), ctrl: held(VK_CONTROL) }
    }
}

impl Machine {
    /// Win went down where the hook could not see it. Nobody says whether by hand, so any release counts.
    fn win_began(&mut self, vk: u16, h: Held, now: u32) {
        *self = Self { win: true, win_async: true, win_at: now, with: h.alt || h.shift || h.ctrl, alt: h.alt, held_alt: h.alt, shift: h.shift, shift_async: true, shift_at: now, ..Self::default() };
        self.down[vk as usize & 255] = true;
        self.down[VK_LCONTROL.0 as usize] = h.ctrl;
        self.down[VK_LSHIFT.0 as usize] = h.shift;
    }
    /// Alt+Tab was pressed where the hook could not see it.
    fn switch_began(&mut self, back: bool, now: u32) {
        *self = Self { alt: true, held_alt: true, alt_kept: true, shift: back, shift_async: true, shift_at: now, ..Self::default() };
        self.down[VK_LMENU.0 as usize] = true;
        self.down[VK_LSHIFT.0 as usize] = back;
    }
    /// Some releases never arrive: after Win+L they go to the lock screen, and a program
    /// running as administrator keeps its keys to itself. Without this the letters typed next
    /// would be taken for shortcuts.
    fn agree(&mut self, vk: u16, h: Held, now: u32) {
        let win = matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN);
        self.held_alt = h.alt;
        if matches!(VIRTUAL_KEY(vk), VK_LMENU | VK_RMENU | VK_MENU | VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LCONTROL | VK_RCONTROL | VK_CONTROL) {
            // These change with this very event.
            return;
        }
        if self.win && !win && self.hidden {
            // Windows is no help here. Long after the last key it was let go of where we could not see it.
            if now.wrapping_sub(self.win_at) >= 5000 {
                (self.win, self.used, self.hidden) = (false, true, false);
                self.down[VK_LWIN.0 as usize] = false;
                self.down[VK_RWIN.0 as usize] = false;
            }
        } else if self.win && !win {
            if h.win {
                self.win_async = true;
            } else if self.win_async || self.used || now.wrapping_sub(self.win_at) >= 2000 {
                self.used = true;
                self.win = false;
                self.win_async = false;
                self.down[VK_LWIN.0 as usize] = false;
                self.down[VK_RWIN.0 as usize] = false;
            }
        }
        self.alt &= h.alt;
        // After a quick press Windows may hear of Shift only later than we do.
        self.shift_async |= h.shift;
        self.shift = h.shift || self.shift && !self.shift_async && now.wrapping_sub(self.shift_at) < 2000;
        if !self.shift {
            for v in SHIFTS {
                self.down[v.0 as usize] = false;
            }
        }
        if !h.ctrl {
            self.down[VK_LCONTROL.0 as usize] = false;
            self.down[VK_RCONTROL.0 as usize] = false;
        }
    }
    /// A release has to go where the press went. If Windows saw one and not the other, the key
    /// would stay down for every program.
    fn step(&mut self, vk: u16, down: bool, on: &On, now: u32, injected: bool) -> Verdict {
        let i = vk as usize & 255;
        if matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN) {
            // Whoever keeps Win back for a moment sends it again while the finger is still on it. Without a finger on it,
            // it is a press like any other: from a remote desktop, or the button of a mouse.
            if injected && (self.win && self.by_hand || !down && !self.down[i]) {
                return Verdict::default();
            }
            if down && !self.win {
                self.by_hand = !injected;
            }
        }
        let was = std::mem::replace(&mut self.down[i], down);
        let mut out = self.decide(vk, down, was, injected, on, now);
        if !down {
            out.swallow = std::mem::take(&mut self.eaten[i]);
        } else if !out.swallow {
            self.eaten[i] = false;
        } else if !was {
            self.eaten[i] = true;
        }
        out
    }
    fn decide(&mut self, vk: u16, down: bool, was: bool, injected: bool, on: &On, now: u32) -> Verdict {
        let v = VIRTUAL_KEY(vk);
        let mut out = Verdict::default();
        match v {
            VK_LWIN | VK_RWIN => {
                if down {
                    if !was && !self.win {
                        let with = self.alt || self.shift || self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
                        (self.win, self.win_async, self.used, self.with, self.kept, self.win_at) = (true, false, false, with, false, now);
                        self.hidden = on.deaf && (on.win || on.win_only);
                    }
                    if self.hidden {
                        self.win_at = now;
                        out.swallow = true;
                    }
                } else if !self.down[VK_LWIN.0 as usize] && !self.down[VK_RWIN.0 as usize] {
                    self.win_async = false;
                    let active = std::mem::replace(&mut self.win, false);
                    // Still holding an Alt that came after Win, even one whose press passed for a repeat above.
                    self.used |= self.held_alt && !self.with;
                    // In a game Ctrl or Shift is often held for the game itself.
                    if active && !self.used && (self.kept || on.win_only || on.win && !self.with) {
                        // Again, for those who hold Win back and give it to Windows only after the other key.
                        out.mask = true;
                        if !self.kept && !self.with {
                            out.key = Some(Key::Win);
                        }
                    }
                }
                return out;
            }
            VK_LMENU | VK_RMENU | VK_MENU => {
                if !down {
                    if on.switching {
                        out.key = Some(Key::SwitchDone);
                    }
                    out.mask = std::mem::take(&mut self.alt_kept);
                }
                self.alt = down;
                // Not for the release or the repeats of an Alt that Windows never saw.
                self.used |= self.win && (self.held_alt || down && (injected || !was));
                return out;
            }
            VK_LSHIFT | VK_RSHIFT | VK_SHIFT => {
                if down && !self.shift {
                    (self.shift_async, self.shift_at) = (false, now);
                }
                // The other one may still be held.
                self.shift = SHIFTS.iter().any(|v| self.down[v.0 as usize]);
                self.with |= self.win && down;
                return out;
            }
            VK_LCONTROL | VK_RCONTROL | VK_CONTROL => {
                self.used |= self.win && down;
                return out;
            }
            _ => {}
        }
        if on.volume && !self.win {
            let k = match v {
                VK_VOLUME_UP => Some(Key::VolumeUp),
                VK_VOLUME_DOWN => Some(Key::VolumeDown),
                VK_VOLUME_MUTE => Some(Key::Mute),
                _ => None,
            };
            if let Some(k) = k {
                return Verdict { swallow: true, mask: false, key: (down && !(was && k == Key::Mute)).then_some(k) };
            }
        }
        if v == VK_TAB && self.alt && !self.win && on.alt_tab {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: down.then_some(Key::Switch(self.shift)) };
        }
        // Ctrl+Esc is the standard Windows fallback for Start; Ctrl+Shift+Esc stays Task Manager.
        if (on.win || on.win_only) && v == VK_ESCAPE && !self.win && !self.alt && !self.shift && (self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize]) {
            return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Win) };
        }
        if on.switching && self.alt {
            self.alt_kept = true;
            return Verdict { swallow: true, mask: false, key: down.then_some(Key::SwitchKey(vk)) };
        }
        if self.win {
            let ctrl = self.down[VK_LCONTROL.0 as usize] || self.down[VK_RCONTROL.0 as usize];
            if !self.alt && ctrl && !self.shift && vk == 0x56 && on.win {
                self.kept = true;
                return Verdict { swallow: true, mask: down && !was, key: (down && !was).then_some(Key::Sound) };
            }
            if !self.alt && !ctrl {
                let k = match vk {
                    0x56 if on.clips && !self.shift => Some(Key::Clips),
                    _ if on.tools && self.shift && tool(vk).is_some() => tool(vk).map(Key::Tool),
                    _ if !on.win => None,
                    0x31..=0x39 => Some(Key::App(vk as usize - 0x31, self.shift)),
                    0x41 if !self.shift => Some(Key::Quick),
                    0x42 if !self.shift => Some(Key::Tray),
                    0x4E if on.notes && !self.shift => Some(Key::Notifications),
                    // Win+Shift+S is a screenshot and stays with Windows.
                    0x53 | 0x51 if !self.shift => Some(Key::Search),
                    _ => None,
                };
                if let Some(k) = k {
                    self.kept = true;
                    // At once: under load the release of Win may get to Windows without us.
                    return Verdict { swallow: true, mask: down && !was, key: (down && !was).then_some(k) };
                }
            }
            if down {
                self.used = true;
            }
            if self.hidden {
                self.win_at = now;
                let alone = !self.alt && !self.down[VK_LCONTROL.0 as usize] && !self.down[VK_RCONTROL.0 as usize];
                if alone && native(v, self.shift) {
                    return Verdict { swallow: true, mask: false, key: (down && !was).then_some(Key::Native(vk, self.shift)) };
                }
            }
        }
        out
    }
}

/// Whether Windows may type differently after this key. `h` is from before it. Nobody has to be right here: whoever is told
/// looks for themselves.
fn may_change_language(vk: u16, down: bool, h: Held, modes: bool) -> bool {
    let several = [h.win, h.alt, h.shift, h.ctrl].iter().filter(|x| **x).count() > 1;
    match VIRTUAL_KEY(vk) {
        // Win+Space changes it when Win is let go.
        VK_LWIN | VK_RWIN => !down,
        VK_LSHIFT | VK_RSHIFT | VK_SHIFT => !down && (several || modes),
        VK_LMENU | VK_RMENU | VK_MENU | VK_LCONTROL | VK_RCONTROL | VK_CONTROL => !down && several,
        VK_SPACE => !down && (h.win || modes && (h.ctrl || h.shift)),
        // The key above Tab does it in Thailand.
        VK_OEM_3 => !down,
        VK_CAPITAL => !down && modes,
        // Keys for input methods. Some of them are never let go, as far as Windows says.
        VIRTUAL_KEY(0x15..=0x1A | 0x1C..=0x1F | 0xF0..=0xF6) => down && modes,
        _ => false,
    }
}

/// The tool with this letter.
fn tool(vk: u16) -> Option<Tool> {
    Some(match vk {
        0x53 => Tool::Capture,
        0x52 => Tool::Record,
        0x54 => Tool::Text,
        0x43 => Tool::Color,
        0x44 => Tool::Measure,
        0x5A => Tool::Zoom,
        0x51 => Tool::Code,
        0x41 => Tool::Awake,
        _ => return None,
    })
}

/// The shortcuts of Windows that the shell can carry out by itself.
fn native(v: VIRTUAL_KEY, shift: bool) -> bool {
    if shift {
        v == VK_S
    } else {
        matches!(v, VK_D | VK_E | VK_G | VK_I | VK_L | VK_M | VK_P | VK_R | VK_UP | VK_DOWN)
    }
}

thread_local! {
    static STATE: RefCell<(Machine, Option<Post<Key>>)> = RefCell::new((Machine::default(), None));
}

const OURS: usize = 0x534d_4f4f;

/// Windows did not take the last key that we slipped in, see `On::deaf`.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// Whether to try out if Windows takes our keys before it sees Win. Other programs see that key too, and some lose the next
/// letter over it. So only in a game, and outside of one after Windows has refused a key.
fn should_probe_deaf(vk: u16, down: bool, win_held: bool, other_mod_held: bool, on: &On, refused: bool) -> bool {
    down && matches!(VIRTUAL_KEY(vk), VK_LWIN | VK_RWIN) && !win_held && (on.win_only || on.win && refused && !other_mod_held)
}

/// False if Windows did not take it.
fn mask_key() -> bool {
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    let taken = unsafe { SendInput(&[press(NOTHING, false), press(NOTHING, true)], size_of::<INPUT>() as i32) == 2 };
    REFUSED.store(!taken, Relaxed);
    taken
}

fn press(v: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: v, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, dwExtraInfo: OURS, ..Default::default() } } }
}
/// Press Ctrl+V for the user.
pub fn paste() {
    unsafe {
        SendInput(&[press(VK_CONTROL, false), press(VK_V, false), press(VK_V, true), press(VK_CONTROL, true)], size_of::<INPUT>() as i32);
    }
}
/// The right to come to the front a moment later, when a program that runs as administrator may be there: Windows takes no
/// input from us then. It lets whoever's hotkey is pressed come forward, so one is pressed that is on no keyboard.
pub struct Right;
impl Right {
    pub fn earn() -> Right {
        const NOWHERE: VIRTUAL_KEY = VIRTUAL_KEY(0x97);
        unsafe {
            // Ctrl may still be down, from Ctrl+Esc.
            for (id, with) in [(1, Default::default()), (2, MOD_CONTROL)] {
                let _ = RegisterHotKey(None, id, with, NOWHERE.0 as u32);
            }
            SendInput(&[press(NOWHERE, false), press(NOWHERE, true)], size_of::<INPUT>() as i32);
        }
        Right
    }
}
impl Drop for Right {
    fn drop(&mut self) {
        for id in [1, 2] {
            let _ = unsafe { UnregisterHotKey(None, id) };
        }
    }
}
/// Is something held down that would turn Ctrl+V into something else, or Enter, which would repeat?
pub fn busy() -> bool {
    [VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU, VK_RETURN, VK_V].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

/// Is the user pressing Ctrl+V right now?
pub fn pasting_by_hand() -> bool {
    [VK_CONTROL, VK_V].iter().all(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // A key must reach somebody whatever happens here.
    crate::util::shield(LRESULT(0), || unsafe { pressed(code, w, l) })
}
unsafe fn pressed(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != OURS {
                let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                let injected = k.flags.contains(LLKHF_INJECTED);
                let mut on = On {
                    win_only: WIN_ONLY.load(Relaxed),
                    win: WIN.load(Relaxed),
                    alt_tab: ALT_TAB.load(Relaxed),
                    volume: VOLUME.load(Relaxed),
                    clips: CLIPS.load(Relaxed),
                    notes: NOTES.load(Relaxed),
                    tools: TOOLS.load(Relaxed),
                    switching: SWITCHING.load(Relaxed),
                    deaf: false,
                };
                let vk = k.vkCode as u16;
                let v = VIRTUAL_KEY(vk);
                if v == VK_SNAPSHOT || down && v == VK_S && held(VK_SHIFT) && (held(VK_LWIN) || held(VK_RWIN)) {
                    SNIP.store(GetTickCount64(), Relaxed);
                }
                let h = Held::now();
                let language = LANGUAGE.load(Relaxed);
                if language > 0 && may_change_language(vk, down, h, language > 1) {
                    STATE.with_borrow(|(_, post)| post.iter().for_each(|p| p(Key::Language)));
                }
                let probe = STATE.with_borrow_mut(|(m, post)| {
                    m.agree(vk, h, k.time);
                    if on.switching && !m.alt && !h.alt {
                        // Alt was released where we could not see it.
                        SWITCHING.store(false, Relaxed);
                        if let Some(p) = post.as_ref() {
                            p(Key::SwitchDone);
                        }
                    }
                    let other_mod = h.ctrl || h.alt || h.shift || m.alt || m.shift || m.down[VK_LCONTROL.0 as usize] || m.down[VK_RCONTROL.0 as usize];
                    should_probe_deaf(vk, down, m.win, other_mod, &on, REFUSED.load(Relaxed))
                });
                // Tried out before it matters: once Windows has seen Win it is too late.
                on.deaf = probe && !mask_key();
                let v = STATE.with_borrow_mut(|(m, _)| m.step(vk, down, &on, k.time, injected));
                if v.key == Some(Key::Native(VK_S.0, true)) {
                    SNIP.store(GetTickCount64(), Relaxed);
                }
                // First of all: what the shell does with the key may bring a program to the front that runs as administrator,
                // and with that in front Windows takes no keys from us.
                if v.mask {
                    mask_key();
                }
                if let Some(key) = v.key {
                    if key == Key::Win {
                        // Start opens again and wants to keep the keyboard.
                        GIVING.store(0, Relaxed);
                    }
                    // Before the shell gets to it, so the next key already goes to the switcher.
                    if matches!(key, Key::Switch(_)) {
                        SWITCHING.store(true, Relaxed);
                    }
                    STATE.with_borrow(|(_, post)| {
                        if let Some(p) = post {
                            p(key);
                        }
                    });
                }
                hand_back(vk, down, &v);
                if v.swallow {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

/// Install the hook. Does nothing if it is already there. If Windows refuses, the next call tries again.
pub fn start(post: Post<Key>) {
    if THREAD.load(Relaxed) != 0 {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    crate::util::thread("keys", move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        STATE.set((Machine::default(), Some(post)));
        let Ok(mut h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) else { return };
        let own = GetCurrentThreadId();
        THREAD.store(own, Relaxed);
        let _ = tx.send(());
        let mut m = MSG::default();
        let mut above = Above::default();
        let front = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(came_forward), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        see_front();
        above.look();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            match (m.hwnd.is_invalid(), m.message) {
                (true, RENEW) => {
                    if let Ok(new) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
                        let _ = UnhookWindowsHookEx(std::mem::replace(&mut h, new));
                    }
                }
                (true, LOOK) => above.look(),
                (true, WM_HOTKEY) => crate::util::shield((), || win_pressed((m.lParam.0 >> 16) as u16)),
                (true, GIVE) => crate::util::shield((), given),
                (false, SWITCH) => crate::util::shield((), || switch_pressed(m.wParam.0 != 0)),
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
        let _ = UnhookWinEvent(front);
        drop(above);
        let _ = UnhookWindowsHookEx(h);
        // Another one may have taken over already.
        let _ = THREAD.compare_exchange(own, 0, Relaxed, Relaxed);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}
const RENEW: u32 = WM_APP + 1;
const LOOK: u32 = WM_APP + 2;
const GIVE: u32 = WM_APP + 3;
/// Explorer was asked for Alt+Tab; `wparam`: backwards. It and the class are written down in `explorer/explorer.rs` too.
const SWITCH: u32 = WM_APP + 0x51;
const HOLDER: PCWSTR = w!("SmoothlyKeys");

/// What is needed over a program that runs as administrator, and only there.
#[derive(Default)]
struct Above {
    window: Option<HWND>,
    win: bool,
    ear: Option<Ear>,
}
/// Win by itself, and with what is often held in a game anyway.
const WINS: [(i32, HOT_KEY_MODIFIERS, VIRTUAL_KEY); 6] =
    [(11, HOT_KEY_MODIFIERS(0), VK_LWIN), (12, HOT_KEY_MODIFIERS(0), VK_RWIN), (13, MOD_SHIFT, VK_LWIN), (14, MOD_SHIFT, VK_RWIN), (15, MOD_CONTROL, VK_LWIN), (16, MOD_CONTROL, VK_RWIN)];
impl Above {
    fn look(&mut self) {
        let over = OVER.load(Relaxed) != 0;
        let (win, switch) = (LAST.load(Relaxed) != 0 && (WIN.load(Relaxed) || WIN_ONLY.load(Relaxed)), over && ALT_TAB.load(Relaxed));
        if (win || switch) && self.window.is_none() {
            self.window = unsafe { make_holder() }.ok();
            HOLDS.store(self.window.map_or(0, id), Relaxed);
        }
        let there = self.window.is_some();
        if (win && there) != self.win {
            self.win = win && there;
            for (id, with, key) in WINS {
                unsafe {
                    let _ = if self.win { RegisterHotKey(None, id, MOD_WIN | MOD_NOREPEAT | with, key.0 as u32) } else { UnregisterHotKey(None, id) };
                }
            }
        }
        if (switch && there) != self.ear.is_some() {
            self.ear = (switch && there).then(Ear::new).flatten();
        }
    }
}
impl Drop for Above {
    fn drop(&mut self) {
        OVER.store(0, Relaxed);
        LAST.store(0, Relaxed);
        self.look();
        HOLDS.store(0, Relaxed);
        if let Some(w) = self.window {
            let _ = unsafe { DestroyWindow(w) };
        }
    }
}
/// It has to be there for Windows to give it the keyboard, but nowhere anybody could see it.
unsafe fn make_holder() -> Result<HWND> {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe {
        let hi = GetModuleHandleW(None)?;
        // It may be there from an earlier thread.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: HOLDER, ..Default::default() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT, HOLDER, None, WS_POPUP, -32000, -32000, 1, 1, None, None, Some(hi.into()), None)?;
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        Ok(h)
    }
}

thread_local! {
    /// Whom the keyboard was taken from, until somebody has it again.
    static FROM: Cell<isize> = const { Cell::new(0) };
}
fn ours(h: isize) -> bool {
    wins::pid(hwnd(h)) == unsafe { GetCurrentProcessId() }
}
unsafe extern "system" fn came_forward(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    crate::util::shield((), see_front);
}
/// See whether the program in front hides its keys. This thread looks for itself: the shell may be busy.
fn see_front() {
    let h = wins::foreground();
    if h == 0 || ours(h) || wins::start_host(h) {
        return;
    }
    let over = if wins::hides_keys(h) { h } else { 0 };
    let last = LAST.load(Relaxed);
    let now = if over != 0 || !wins::exists(last) { over } else { last };
    if over != 0 {
        // What was held down is let go of where we do not see it.
        FROM.set(0);
        STATE.with_borrow_mut(|(m, _)| *m = Machine::default());
    }
    if (OVER.swap(over, Relaxed), LAST.swap(now, Relaxed)) != (over, now) {
        look_again();
    }
}
/// Take the keyboard from a program that hides its keys.
fn take() -> bool {
    let (from, to) = (wins::foreground(), HOLDS.load(Relaxed));
    // Anywhere else the hook has heard the key itself.
    if to == 0 || from != OVER.load(Relaxed) && (ours(from) || !wins::hides_keys(from)) {
        return false;
    }
    unsafe {
        // A click at the same moment earns that program the right to stay. Then only the way Alt+Tab goes is open.
        if !SetForegroundWindow(hwnd(to)).as_bool() {
            SwitchToThisWindow(hwnd(to), true);
        }
    }
    let taken = wins::foreground() == to;
    FROM.set(if taken { from } else { 0 });
    taken
}
fn tell(k: Key) {
    STATE.with_borrow(|(_, post)| post.iter().for_each(|p| p(k)));
}
fn win_pressed(vk: u16) {
    /// Long enough for a click to be over, and too short for anybody to notice.
    const TRIES: u32 = 20;
    let mut taken = false;
    for i in 0..TRIES {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        taken |= take();
        // Now, and not when it is let go of: by then the keyboard may be with somebody who hides that. If a click brings
        // that program back at this very moment, Windows refuses the key.
        if mask_key() {
            break;
        }
    }
    if !taken {
        return;
    }
    let h = Held::now();
    if h.win {
        STATE.with_borrow_mut(|(m, _)| m.win_began(vk, h, unsafe { GetTickCount() }));
    } else {
        // Gone again already.
        FROM.set(0);
        tell(Key::Win);
    }
}
fn switch_pressed(back: bool) {
    if !take() {
        // Explorer has given the key away already. Without the keyboard there is nothing to choose with, so go straight on.
        tell(Key::Switch(back));
        return tell(Key::SwitchDone);
    }
    STATE.with_borrow_mut(|(m, _)| m.switch_began(back, unsafe { GetTickCount() }));
    FROM.set(0);
    SWITCHING.store(true, Relaxed);
    tell(Key::Switch(back));
    if !held(VK_MENU) {
        STATE.with_borrow_mut(|(m, _)| *m = Machine::default());
        SWITCHING.store(false, Relaxed);
        tell(Key::SwitchDone);
    }
}
/// Win was held over a program that hides its keys. As soon as it is clear that nothing of ours comes of it, that program has
/// the keyboard back: what Windows does with the key is meant for its window.
fn hand_back(vk: u16, down: bool, v: &Verdict) {
    let from = FROM.get();
    if from == 0 {
        return;
    }
    if wins::foreground() != HOLDS.load(Relaxed) {
        return FROM.set(0);
    }
    let key = VIRTUAL_KEY(vk);
    let win = matches!(key, VK_LWIN | VK_RWIN);
    let modifier = matches!(key, VK_LSHIFT | VK_RSHIFT | VK_SHIFT | VK_LCONTROL | VK_RCONTROL | VK_CONTROL | VK_LMENU | VK_RMENU | VK_MENU);
    if win == down || modifier {
        return;
    }
    if v.key.is_some() {
        // The shell answers, and says who comes next.
        return FROM.set(0);
    }
    if win || !v.swallow {
        FROM.set(0);
        let _ = unsafe { SetForegroundWindow(hwnd(from)) };
        if !win {
            // From here on the hook is deaf again.
            STATE.with_borrow_mut(|(m, _)| *m = Machine::default());
        }
    }
}

/// Give the keyboard back to a program that hides its keys. Not while Win is down: it would be let go of out of our sight,
/// and Windows would open its Start. This thread hears the keys too, so none is pressed unheard in between.
/// False if `h` is no such program, or this is not all it takes.
pub fn give(h: isize) -> bool {
    let t = THREAD.load(Relaxed);
    if h == 0 || h != OVER.load(Relaxed) || HOLDS.load(Relaxed) == 0 || t == 0 || wins::minimized(h) || wins::start_open() {
        return false;
    }
    GIVING.store(h, Relaxed);
    unsafe { PostThreadMessageW(t, GIVE, WPARAM(0), LPARAM(0)) }.is_ok()
}
fn given() {
    let to = GIVING.swap(0, Relaxed);
    let front = wins::foreground();
    if to == 0 || front != 0 && !ours(front) {
        // Somebody else has come forward since.
        return;
    }
    // Windows knows of a key only after the hook does.
    const LATE: u32 = 100;
    let pressed = STATE.with_borrow(|(m, _)| m.win && unsafe { GetTickCount() }.wrapping_sub(m.win_at) < LATE);
    if pressed || Held::now().win {
        // The same as if it had been pressed over that program: `hand_back` does the rest.
        let _ = unsafe { SetForegroundWindow(hwnd(HOLDS.load(Relaxed))) };
        return FROM.set(to);
    }
    wins::front(to);
    // Pressed at this very moment, while the hotkey still found us in front.
    if let Some(v) = [VK_LWIN, VK_RWIN].into_iter().find(|v| held(*v)) {
        win_pressed(v.0);
    }
}

/// What the keys mean has changed.
pub fn look_again() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        let _ = unsafe { PostThreadMessageW(t, LOOK, WPARAM(0), LPARAM(0)) };
    }
}
/// The window that has the keyboard while Win is held over such a program. It is nobody's place to be.
pub fn holder() -> isize {
    HOLDS.load(Relaxed)
}
/// Put the hook in place again. Windows takes away one that once took too long, as it may after sleep, and tells nobody.
pub fn renew() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        let _ = unsafe { PostThreadMessageW(t, RENEW, WPARAM(0), LPARAM(0)) };
    }
}
/// Remove the hook entirely.
pub fn stop() {
    let t = THREAD.load(Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        for _ in 0..50 {
            if THREAD.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // One that is still at it ends by itself, and is not in the way of the next.
        let _ = THREAD.compare_exchange(t, 0, Relaxed, Relaxed);
        SWITCHING.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ALL: On = On { win_only: false, win: true, alt_tab: true, volume: true, clips: true, notes: true, tools: false, switching: false, deaf: false };
    fn run(m: &mut Machine, on: &On, keys: &[(u16, bool)]) -> Vec<Verdict> {
        keys.iter().map(|k| m.step(k.0, k.1, on, 0, false)).collect()
    }
    const LWIN: u16 = VK_LWIN.0;
    const ALT: u16 = VK_LMENU.0;
    const TAB: u16 = VK_TAB.0;

    #[test]
    fn win_alone_opens_start_and_hides_it_from_windows() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (LWIN, true), (LWIN, false)]);
        assert_eq!(v[2], Verdict { swallow: false, mask: true, key: Some(Key::Win) });
        assert!(v.iter().all(|v| !v.swallow));
    }
    #[test]
    fn win_that_began_out_of_sight_opens_start() {
        let only = Held { win: true, alt: false, shift: false, ctrl: false };
        let mut m = Machine::default();
        m.win_began(LWIN, only, 0);
        // It repeats while it is held.
        let v = run(&mut m, &ALL, &[(LWIN, true), (LWIN, false)]);
        assert_eq!((&v[0], &v[1]), (&Verdict::default(), &Verdict { swallow: false, mask: true, key: Some(Key::Win) }));
        // A shortcut of Windows stays one, and one of ours is ours.
        m.win_began(LWIN, only, 0);
        assert!(run(&mut m, &ALL, &[(VK_E.0, true), (VK_E.0, false), (LWIN, false)]).iter().all(|v| *v == Verdict::default()));
        m.win_began(LWIN, only, 0);
        assert_eq!(run(&mut m, &ALL, &[(VK_N.0, true)])[0].key, Some(Key::Notifications));
        // With something held for a game neither Start opens.
        let game = On { win_only: true, win: false, clips: false, notes: false, ..ALL };
        m.win_began(LWIN, Held { shift: true, ..only }, 0);
        assert_eq!(run(&mut m, &game, &[(LWIN, false)])[0], Verdict { swallow: false, mask: true, key: None });
    }
    #[test]
    fn a_switch_that_began_out_of_sight_goes_on() {
        let mut m = Machine::default();
        m.switch_began(false, 0);
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(TAB, false), (TAB, true), (TAB, false), (ALT, false)]);
        assert_eq!([v[1].key, v[3].key], [Some(Key::Switch(false)), Some(Key::SwitchDone)]);
        // Windows has seen the first press of Tab, so it sees its release too.
        assert_eq!([v[0].swallow, v[1].swallow, v[2].swallow, v[3].mask], [false, true, true, true]);
    }
    #[test]
    fn only_some_keys_change_the_language() {
        let none = Held { win: false, alt: false, shift: false, ctrl: false };
        let shift = Held { shift: true, ..none };
        let says = |v: VIRTUAL_KEY, down, h, modes| may_change_language(v.0, down, h, modes);
        // Alt+Shift, Ctrl+Shift and Win+Space, when they are let go.
        for (v, h) in [(VK_LSHIFT, Held { alt: true, ..shift }), (VK_LMENU, Held { alt: true, ..shift }), (VK_LCONTROL, Held { ctrl: true, ..shift }), (VK_LWIN, Held { win: true, ..none })] {
            assert_eq!([says(v, true, h, false), says(v, false, h, false)], [false, true]);
        }
        // Capital letters are written all the time. Only an input method takes Shift for more.
        assert_eq!([says(VK_LSHIFT, false, shift, false), says(VK_LSHIFT, false, shift, true)], [false, true]);
        assert_eq!([says(VK_KANJI, true, none, false), says(VK_KANJI, true, none, true)], [false, true]);
        assert!(!says(VK_ESCAPE, true, none, true) && !says(VK_A, false, shift, true) && !says(VK_SPACE, false, none, true));
    }
    #[test]
    fn windows_shortcuts_stay_with_windows() {
        // Win+E, Win+Shift+S
        for keys in [&[(LWIN, true), (0x45, true), (0x45, false), (LWIN, false)][..], &[(LWIN, true), (VK_LSHIFT.0, true), (0x53, true), (0x53, false), (VK_LSHIFT.0, false), (LWIN, false)]] {
            assert!(run(&mut Machine::default(), &ALL, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn game_mode_keeps_win_combinations_native() {
        let on = On { win_only: true, win: false, alt_tab: false, volume: false, clips: false, notes: false, tools: false, switching: false, deaf: false };
        for win in [LWIN, VK_RWIN.0] {
            let press = [(win, true), (win, false)];
            assert_eq!(run(&mut Machine::default(), &on, &press)[1], Verdict { swallow: false, mask: true, key: Some(Key::Win) });
            for key in [VK_A.0, VK_S.0, VK_V.0, VK_E.0, VK_1.0] {
                let chord = [(win, true), (key, true), (key, false), (win, false)];
                assert!(run(&mut Machine::default(), &on, &chord).iter().all(|v| *v == Verdict::default()));
            }
        }
        let keys = [(ALT, true), (TAB, true), (TAB, false), (ALT, false), (VK_VOLUME_UP.0, true), (VK_VOLUME_UP.0, false)];
        assert!(run(&mut Machine::default(), &on, &keys).iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn when_windows_takes_no_keys_from_us() {
        for on in [On { deaf: true, ..ALL }, On { deaf: true, win_only: true, win: false, clips: false, notes: false, ..ALL }] {
            // On its own: Windows hears nothing of it, so it cannot open its Start either.
            let v = run(&mut Machine::default(), &on, &[(LWIN, true), (LWIN, true), (LWIN, false)]);
            assert!(v.iter().all(|v| v.swallow));
            assert_eq!((v[0].key, v[1].key, v[2].key), (None, None, Some(Key::Win)));
            // What Windows would do with it is left to the shell, and what nobody can do goes to the game.
            let v = run(&mut Machine::default(), &on, &[(LWIN, true), (VK_E.0, true), (VK_E.0, false), (VK_W.0, true), (VK_W.0, false), (LWIN, false), (VK_E.0, true)]);
            assert_eq!((v[1].key, v[1].swallow, v[2].swallow), (Some(Key::Native(VK_E.0, false)), true, true));
            assert!(v[3..5].iter().all(|v| *v == Verdict::default()));
            assert_eq!((v[5].swallow, v[5].key), (true, None), "Start must not open afterwards");
            assert_eq!(v[6], Verdict::default());
        }
        let v = run(&mut Machine::default(), &On { deaf: true, ..ALL }, &[(LWIN, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert_eq!((v[1].key, v[3].key), (Some(Key::App(2, false)), None));
        // Win left to Windows stays with Windows, whatever becomes of our keys.
        let v = run(&mut Machine::default(), &On { deaf: true, win: false, ..ALL }, &[(LWIN, true), (LWIN, false)]);
        assert!(v.iter().all(|v| !v.swallow && v.key.is_none()));
        // Several while it is held, although Windows says that it is not.
        let mut m = Machine::default();
        let on = On { deaf: true, ..ALL };
        let none = Held { win: false, alt: false, shift: false, ctrl: false };
        let mut at = |vk: u16, down: bool, now: u32| {
            m.agree(vk, none, now);
            m.step(vk, down, &on, now, false)
        };
        at(LWIN, true, 0);
        for t in [1000, 3000, 6000] {
            assert_eq!(at(VK_UP.0, true, t).key, Some(Key::Native(VK_UP.0, false)));
            at(VK_UP.0, false, t + 50);
        }
        assert_eq!(at(VK_E.0, true, 20_000), Verdict::default(), "nobody holds it for that long");
    }
    #[test]
    fn game_switcher_works_with_or_without_start() {
        for win_only in [false, true] {
            let on = On { win_only, win: false, alt_tab: true, volume: false, clips: false, notes: false, tools: false, switching: false, deaf: false };
            let mut m = Machine::default();
            let start = run(&mut m, &on, &[(ALT, true), (TAB, true)]);
            assert_eq!(start[1], Verdict { swallow: true, mask: false, key: Some(Key::Switch(false)) });
            let switching = On { switching: true, ..on };
            let next = run(&mut m, &switching, &[(TAB, false), (VK_LSHIFT.0, true), (TAB, true), (TAB, false), (VK_LSHIFT.0, false), (ALT, false)]);
            assert!(next[0].swallow);
            assert_eq!(next[2].key, Some(Key::Switch(true)));
            assert_eq!(next[5].key, Some(Key::SwitchDone));
        }
    }
    #[test]
    fn tools_have_letters_of_their_own() {
        let on = On { tools: true, ..ALL };
        let chord = |k: u16| [(LWIN, true), (VK_LSHIFT.0, true), (k, true), (k, false), (VK_LSHIFT.0, false), (LWIN, false)];
        let v = run(&mut Machine::default(), &on, &chord(VK_S.0));
        assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::Tool(Tool::Capture)) });
        assert!(v[3].swallow && v[5].key.is_none(), "letting go opens nothing");
        // Without Shift the same letter is still the search, and other letters are not touched.
        assert_eq!(run(&mut Machine::default(), &on, &[(LWIN, true), (VK_S.0, true)])[1].key, Some(Key::Search));
        assert_eq!(run(&mut Machine::default(), &on, &chord(VK_E.0))[2], Verdict::default());
    }
    #[test]
    fn numbered_apps() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (0x33, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: true, key: Some(Key::App(2, false)) });
        assert_eq!(v[2], Verdict { swallow: true, ..Default::default() }, "holding the key does not repeat");
        assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
    }
    #[test]
    fn win_n_opens_notifications() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (0x4E, true), (0x4E, false), (LWIN, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: true, key: Some(Key::Notifications) });
        assert!(v[2].swallow);
        assert_eq!(v[3], Verdict { swallow: false, mask: true, key: None });
        // With nothing to show here, it stays with Windows.
        let v = run(&mut Machine::default(), &On { notes: false, ..ALL }, &[(LWIN, true), (0x4E, true), (0x4E, false), (LWIN, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn what_was_copied() {
        const V: u16 = 0x56;
        let press = [(LWIN, true), (V, true), (V, true), (V, false), (LWIN, false)];
        // With and without the Windows key itself; neither opens the Start menu of Windows afterwards.
        for on in [ALL, On { win: false, ..ALL }] {
            let v = run(&mut Machine::default(), &on, &press);
            assert_eq!(v[1], Verdict { swallow: true, mask: true, key: Some(Key::Clips) });
            assert_eq!((v[2].key, v[2].swallow, v[3].swallow), (None, true, true));
            assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None });
        }
        // Otherwise the list of Windows opens, and Win+Shift+V is somebody else's.
        for (on, keys) in [(On { clips: false, ..ALL }, &press[..]), (ALL, &[(LWIN, true), (VK_LSHIFT.0, true), (V, true), (V, false)])] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
        // Nothing else is touched when only this is on.
        let v = run(&mut Machine::default(), &On { win: false, ..ALL }, &[(LWIN, true), (0x33, true), (0x33, false), (LWIN, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn sound_shortcut() {
        const CTRL: u16 = VK_LCONTROL.0;
        const V: u16 = 0x56;
        // Ctrl then Win then V.
        let v = run(&mut Machine::default(), &ALL, &[(CTRL, true), (LWIN, true), (V, true), (V, true), (V, false), (LWIN, false), (CTRL, false)]);
        assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::Sound) });
        assert_eq!((v[3].key, v[3].swallow, v[4].swallow), (None, true, true));
        assert_eq!(v[5], Verdict { swallow: false, mask: true, key: None }, "start must not open afterwards");
        // Win then Ctrl then V.
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, true), (CTRL, true), (V, true), (V, false), (CTRL, false), (LWIN, false)]);
        assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::Sound) });
        assert!(v[3].swallow);
        // Ctrl+Win+Shift+V and win: false stay with Windows.
        for (on, keys) in [
            (ALL, &[(CTRL, true), (LWIN, true), (VK_LSHIFT.0, true), (V, true), (V, false), (VK_LSHIFT.0, false), (LWIN, false), (CTRL, false)][..]),
            (On { win: false, ..ALL }, &[(CTRL, true), (LWIN, true), (V, true), (V, false), (LWIN, false), (CTRL, false)][..]),
        ] {
            assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
        }
    }
    #[test]
    fn alt_tab() {
        let mut m = Machine::default();
        let v = run(&mut m, &ALL, &[(ALT, true), (TAB, true)]);
        assert_eq!(v[1].key, Some(Key::Switch(false)));
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(TAB, false), (0x31, true), (ALT, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::SwitchKey(0x31)) });
        assert_eq!(v[2], Verdict { swallow: false, mask: true, key: Some(Key::SwitchDone) });
    }
    #[test]
    fn releases_follow_their_presses() {
        const CTRL: u16 = VK_LCONTROL.0;
        const W: u16 = 0x57;
        let mut m = Machine::default();
        // AltGr is Ctrl and Alt together; W was held before.
        run(&mut m, &ALL, &[(W, true), (CTRL, true), (VK_RMENU.0, true), (TAB, true)]);
        let on = On { switching: true, ..ALL };
        let v = run(&mut m, &on, &[(W, true), (W, false), (CTRL, false), (TAB, false), (0x31, true), (VK_RMENU.0, false)]);
        assert!(v[0].swallow, "repeats belong to the switcher");
        assert!(!v[1].swallow && !v[2].swallow, "Windows saw these go down");
        assert!(v[3].swallow, "and this one it did not");
        assert!(run(&mut m, &ALL, &[(0x31, false)])[0].swallow, "even when the switcher is gone");
        // Win+3, and Win is let go first: what repeats now is typed.
        let v = run(&mut m, &ALL, &[(LWIN, true), (0x33, true), (LWIN, false), (0x33, true), (0x33, false)]);
        assert!(v[1].swallow && !v[3].swallow && !v[4].swallow);
    }
    #[test]
    fn a_release_that_never_came() {
        let mut m = Machine::default();
        // Win+L; Win is let go on the lock screen.
        run(&mut m, &ALL, &[(LWIN, true), (0x4C, true)]);
        m.agree(0x41, Held { win: false, alt: false, shift: false, ctrl: false }, 100);
        assert_eq!(m.step(0x41, true, &ALL, 100, false), Verdict::default(), "just the letter a");
    }
    #[test]
    fn deferred_win_and_injected_replay_for_win_space() {
        let no_win = Held { win: false, alt: false, shift: false, ctrl: false };
        let mut m = Machine::default();
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        m.agree(VK_SPACE.0, no_win, 110);
        assert_eq!(m.step(VK_SPACE.0, true, &ALL, 110, false), Verdict::default());
        // A downstream hook (e.g. PowerToys) re-injects Win down.
        assert_eq!(m.step(LWIN, true, &ALL, 110, true), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 220, false), Verdict::default());
        m.agree(VK_SPACE.0, no_win, 236);
        assert_eq!(m.step(VK_SPACE.0, false, &ALL, 236, false), Verdict::default());
    }
    #[test]
    fn deferred_win_and_injected_replay_for_win_v_passthrough_and_kept() {
        const V: u16 = 0x56;
        let no_win = Held { win: false, alt: false, shift: false, ctrl: false };

        // Passthrough (clips: false): system Win+V opens and releasing Win neither masks nor opens Start.
        let mut m = Machine::default();
        let off = On { clips: false, ..ALL };
        assert_eq!(m.step(LWIN, true, &off, 0, false), Verdict::default());
        m.agree(V, no_win, 200);
        assert_eq!(m.step(V, true, &off, 200, false), Verdict::default());
        assert_eq!(m.step(LWIN, true, &off, 200, true), Verdict::default());
        assert_eq!(m.step(V, false, &off, 300, false), Verdict::default());
        assert_eq!(m.step(LWIN, false, &off, 360, false), Verdict::default());

        // Kept (clips: true): Win+V is swallowed and emits Key::Clips; releasing Win only masks.
        let mut m = Machine::default();
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        m.agree(V, no_win, 200);
        assert_eq!(m.step(V, true, &ALL, 200, false), Verdict { swallow: true, mask: true, key: Some(Key::Clips) });
        assert_eq!(m.step(LWIN, true, &ALL, 200, true), Verdict::default());
        assert_eq!(m.step(V, false, &ALL, 300, false), Verdict { swallow: true, mask: false, key: None });
        assert_eq!(m.step(LWIN, false, &ALL, 360, false), Verdict { swallow: false, mask: true, key: None });
    }
    #[test]
    fn a_win_key_sent_by_a_program() {
        let mut m = Machine::default();
        let mut sent = |vk, down| m.step(vk, down, &ALL, 0, true);
        assert_eq!(sent(LWIN, true), Verdict::default());
        assert_eq!(sent(LWIN, false), Verdict { swallow: false, mask: true, key: Some(Key::Win) });
        sent(LWIN, true);
        assert_eq!(sent(0x56, true), Verdict { swallow: true, mask: true, key: Some(Key::Clips) });
        sent(0x56, false);
        assert_eq!(sent(LWIN, false), Verdict { swallow: false, mask: true, key: None });
        // The next one is by hand again, and only the finger ends it.
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 0, true), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 0, false).key, Some(Key::Win));
    }
    #[test]
    fn stray_win_release_does_not_open_start() {
        let v = run(&mut Machine::default(), &ALL, &[(LWIN, false)]);
        assert_eq!(v[0], Verdict::default());
    }
    #[test]
    fn agree_clearing_win_suppresses_start_on_release() {
        let mut m = Machine::default();
        assert_eq!(m.step(LWIN, true, &ALL, 0, false), Verdict::default());
        // After 2s without Windows reporting Win held, agree() clears win and marks used.
        m.agree(VK_SPACE.0, Held { win: false, alt: false, shift: false, ctrl: false }, 2500);
        assert_eq!(m.step(VK_SPACE.0, true, &ALL, 2500, false), Verdict::default());
        assert_eq!(m.step(VK_SPACE.0, false, &ALL, 2510, false), Verdict::default());
        assert_eq!(m.step(LWIN, false, &ALL, 2520, false), Verdict::default());
    }
    #[test]
    fn both_win_keys_held() {
        let mut m = Machine::default();
        let v = run(&mut m, &ALL, &[(LWIN, true), (VK_RWIN.0, true), (0x33, true), (VK_RWIN.0, false), (LWIN, false)]);
        assert_eq!(v[0], Verdict::default());
        assert_eq!(v[1], Verdict::default());
        assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::App(2, false)) });
        assert_eq!(v[3], Verdict::default());
        assert_eq!(v[4], Verdict { swallow: false, mask: true, key: None });
    }
    #[test]
    fn win_release_after_modifiers_or_without_press() {
        const CTRL: u16 = VK_LCONTROL.0;
        const SHIFT: u16 = VK_LSHIFT.0;
        // Modifiers held before Win, or Shift pressed with Win, must not open Start on Win release.
        for keys in [
            &[(CTRL, true), (LWIN, true), (LWIN, false), (CTRL, false)][..],
            &[(ALT, true), (LWIN, true), (LWIN, false), (ALT, false)][..],
            &[(SHIFT, true), (LWIN, true), (LWIN, false), (SHIFT, false)][..],
            &[(LWIN, true), (SHIFT, true), (SHIFT, false), (LWIN, false)][..],
        ] {
            assert!(run(&mut Machine::default(), &ALL, keys).iter().all(|v| !v.swallow && !v.mask && v.key.is_none()));
        }
        // Win+Shift+1 still launches a new window and masks Windows Start on release, in either modifier order.
        for keys in [
            &[(LWIN, true), (SHIFT, true), (0x31, true), (0x31, false), (SHIFT, false), (LWIN, false)][..],
            &[(SHIFT, true), (LWIN, true), (0x31, true), (0x31, false), (LWIN, false), (SHIFT, false)][..],
        ] {
            let v = run(&mut Machine::default(), &ALL, keys);
            assert_eq!(v[2], Verdict { swallow: true, mask: true, key: Some(Key::App(0, true)) });
            let release = v.iter().zip(keys).find(|(_, k)| *k == &(LWIN, false)).unwrap().0;
            assert_eq!(*release, Verdict { swallow: false, mask: true, key: None });
        }
        // Alt was let go where we could not see it, over a program running as administrator.
        let mut m = Machine::default();
        m.step(ALT, true, &ALL, 0, false);
        m.agree(LWIN, Held { win: false, alt: false, shift: false, ctrl: false }, 0);
        assert_eq!(run(&mut m, &ALL, &[(LWIN, true), (LWIN, false)])[1].key, Some(Key::Win));
    }
    #[test]
    fn ctrl_esc_opens_start() {
        const CTRL: u16 = VK_LCONTROL.0;
        const ESC: u16 = VK_ESCAPE.0;
        let v = run(&mut Machine::default(), &ALL, &[(CTRL, true), (ESC, true), (ESC, true), (ESC, false), (CTRL, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::Win) });
        assert_eq!(v[2], Verdict { swallow: true, ..Default::default() }, "holding the key does not repeat");
        assert!(v[3].swallow && !v[4].swallow);
        // During a game too, where only Win alone is ours.
        let game = On { win_only: true, win: false, alt_tab: false, volume: false, clips: false, notes: false, tools: false, switching: false, deaf: false };
        let v = run(&mut Machine::default(), &game, &[(CTRL, true), (ESC, true), (ESC, false), (CTRL, false)]);
        assert_eq!(v[1], Verdict { swallow: true, mask: false, key: Some(Key::Win) });
        assert!(v[2].swallow && !v[3].swallow);
        let v = run(&mut Machine::default(), &game, &[(CTRL, true), (VK_LSHIFT.0, true), (ESC, true), (ESC, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
        // Ctrl+Shift+Esc stays Task Manager, and handing Win back to Windows leaves Ctrl+Esc alone.
        let v = run(&mut Machine::default(), &ALL, &[(CTRL, true), (VK_LSHIFT.0, true), (ESC, true), (ESC, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
        let v = run(&mut Machine::default(), &On { win: false, ..ALL }, &[(CTRL, true), (ESC, true), (ESC, false), (CTRL, false)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }
    #[test]
    fn ctrl_win_in_either_order_emits_no_mask_or_key() {
        const CTRL: u16 = VK_LCONTROL.0;
        for on in [ALL, On { win: false, ..ALL }] {
            for keys in [
                &[(LWIN, true), (CTRL, true), (CTRL, false), (LWIN, false)][..],
                &[(LWIN, true), (CTRL, true), (LWIN, false), (CTRL, false)][..],
                &[(CTRL, true), (LWIN, true), (LWIN, false), (CTRL, false)][..],
                &[(CTRL, true), (LWIN, true), (CTRL, false), (LWIN, false)][..],
            ] {
                assert!(run(&mut Machine::default(), &on, keys).iter().all(|v| *v == Verdict::default()));
            }
        }
    }
    #[test]
    fn no_key_is_tried_out_where_windows_takes_them() {
        let game = On { win_only: true, win: false, ..ALL };
        let off = On { win: false, ..ALL };
        for win in [LWIN, VK_RWIN.0] {
            // Win+Space on the desktop: nothing extra for the program that is typed into.
            assert!(!should_probe_deaf(win, true, false, false, &ALL, false));
            // After a game that is still running refused one.
            assert!(should_probe_deaf(win, true, false, false, &ALL, true));
            assert!(!should_probe_deaf(win, true, false, true, &ALL, true), "Ctrl+Win belongs to others");
            for refused in [false, true] {
                assert!(should_probe_deaf(win, true, false, false, &game, refused));
                assert!(should_probe_deaf(win, true, false, true, &game, refused), "Ctrl held for the game");
                assert!(!should_probe_deaf(win, true, false, false, &off, refused));
                for on in [&ALL, &game] {
                    assert!(!should_probe_deaf(win, true, true, false, on, refused), "held");
                    assert!(!should_probe_deaf(win, false, false, false, on, refused), "let go");
                }
            }
        }
        for other in [VK_LCONTROL.0, 0x41] {
            assert!(!should_probe_deaf(other, true, false, false, &game, true));
        }
    }
    #[test]
    fn win_with_ctrl_held_opens_nothing_in_a_game() {
        let game = On { win_only: true, win: false, ..ALL };
        let v = run(&mut Machine::default(), &game, &[(VK_LCONTROL.0, true), (LWIN, true), (LWIN, false), (VK_LCONTROL.0, false)]);
        assert_eq!(v[2], Verdict { swallow: false, mask: true, key: None });
    }
    #[test]
    fn alt_shift_tab_goes_backwards_whatever_windows_knows_of_shift() {
        let held = |shift| Held { win: false, alt: true, shift, ctrl: false };
        let tab = |m: &mut Machine, shift, now| {
            m.agree(TAB, held(shift), now);
            m.step(TAB, true, &ALL, now, false).key
        };
        let mut m = Machine::default();
        m.step(ALT, true, &ALL, 0, false);
        assert_eq!(tab(&mut m, true, 5), Some(Key::Switch(true)), "held since before we could see it");
        assert_eq!(tab(&mut m, false, 6), Some(Key::Switch(false)), "let go of where we could not see it");
        m.step(VK_LSHIFT.0, true, &ALL, 10, false);
        assert_eq!(tab(&mut m, false, 20), Some(Key::Switch(true)), "Windows is late");
        assert_eq!(tab(&mut m, false, 2500), Some(Key::Switch(false)), "but not that late");
    }
    #[test]
    fn letting_go_of_one_shift_leaves_the_other() {
        let mut m = Machine::default();
        let keys = [(ALT, true), (VK_LSHIFT.0, true), (VK_RSHIFT.0, true), (VK_RSHIFT.0, false), (TAB, true), (VK_LSHIFT.0, false), (TAB, true)];
        let v = run(&mut m, &ALL, &keys);
        assert_eq!((v[4].key, v[6].key), (Some(Key::Switch(true)), Some(Key::Switch(false))));
    }
    #[test]
    fn everything_off_changes_nothing() {
        let off = On { win: false, alt_tab: false, volume: false, clips: false, notes: false, ..ALL };
        let v = run(&mut Machine::default(), &off, &[(LWIN, true), (0x31, true), (0x56, true), (LWIN, false), (ALT, true), (TAB, true), (ALT, false), (VK_VOLUME_UP.0, true)]);
        assert!(v.iter().all(|v| *v == Verdict::default()));
    }

    // A remapping tool such as PowerToys that swaps Win and Alt, as on a Mac keyboard. A hook installed after the
    // tool's sees the key as it was typed, then what the tool sends in its place, and Windows never learns of the first.
    // The keys on the right may be swapped for the ones on the left, or for each other.
    const SWAPPED: [[(u16, u16); 4]; 2] = [[(LWIN, ALT), (ALT, LWIN), (VK_RWIN.0, ALT), (VK_RMENU.0, LWIN)], [(LWIN, ALT), (ALT, LWIN), (VK_RWIN.0, VK_RMENU.0), (VK_RMENU.0, VK_RWIN.0)]];
    #[derive(Clone, Copy, Debug)]
    enum Order {
        NoRemap,
        SmoothFirst,
        ToolFirst,
    }
    const BOTH: [Order; 2] = [Order::SmoothFirst, Order::ToolFirst];
    /// Types the keys; what the shell was told, and how often the Start menu of Windows would open.
    fn type_keys(order: Order, keys: &[(u16, bool)]) -> (Vec<Key>, usize) {
        let [left, same] = SWAPPED.map(|table| type_on(&table, order, keys));
        assert_eq!(left, same, "{order:?} {keys:?}: the right keys swapped for left or for right ones");
        left
    }
    fn type_on(table: &[(u16, u16)], order: Order, keys: &[(u16, bool)]) -> (Vec<Key>, usize) {
        let (mut m, mut system, mut on) = (Machine::default(), [false; 256], ALL);
        let (mut told, mut alone, mut starts, mut now) = (vec![], false, 0, 0);
        for &(typed, down) in keys {
            now += 10;
            let sent = match order {
                Order::NoRemap => typed,
                _ => table.iter().find(|s| s.0 == typed).map_or(typed, |s| s.1),
            };
            let mut see = |m: &mut Machine, vk: u16, injected: bool, system: &[bool; 256], on: &mut On| {
                let held = |k: &[VIRTUAL_KEY]| k.iter().any(|k| system[k.0 as usize]);
                m.agree(vk, Held { win: held(&[VK_LWIN, VK_RWIN]), alt: held(&[VK_LMENU, VK_RMENU]), shift: held(&[VK_LSHIFT]), ctrl: held(&[VK_LCONTROL]) }, now);
                let v = m.step(vk, down, on, now, injected);
                if let Some(k) = v.key {
                    on.switching = matches!(k, Key::Switch(_) | Key::SwitchKey(_));
                    told.push(k);
                }
                v
            };
            if matches!(order, Order::SmoothFirst) && sent != typed {
                assert!(!see(&mut m, typed, false, &system, &mut on).swallow);
            }
            let v = see(&mut m, sent, sent != typed, &system, &mut on);
            if v.mask {
                alone = false;
            }
            if v.swallow {
                continue;
            }
            if sent == LWIN || sent == VK_RWIN.0 {
                if !down {
                    starts += usize::from(std::mem::take(&mut alone));
                } else if !system[sent as usize] {
                    alone = !system[ALT as usize] && !system[VK_RMENU.0 as usize];
                }
            } else {
                alone = false;
            }
            system[sent as usize] = down;
        }
        (told, starts)
    }
    fn chord(keys: &[u16]) -> Vec<(u16, bool)> {
        keys.iter().map(|k| (*k, true)).chain(keys.iter().rev().map(|k| (*k, false))).collect()
    }
    /// The keys that act as Win once swapped, and those that act as Alt.
    const AS_WIN: [u16; 2] = [ALT, VK_RMENU.0];
    const AS_ALT: [u16; 2] = [LWIN, VK_RWIN.0];

    #[test]
    fn a_remapped_win_key_alone_opens_our_start() {
        for order in BOTH {
            for k in AS_WIN {
                assert_eq!(type_keys(order, &chord(&[k])), (vec![Key::Win], 0), "{order:?} {k}");
                // Held long enough to repeat.
                assert_eq!(type_keys(order, &[(k, true), (k, true), (k, true), (k, false)]), (vec![Key::Win], 0), "{order:?} {k} held");
            }
        }
    }
    #[test]
    fn shortcuts_with_a_remapped_win_key() {
        for order in BOTH {
            for k in AS_WIN {
                // The remapped key let go after and before the other one.
                for keys in [chord(&[k, 0x31]), vec![(k, true), (0x31, true), (k, false), (0x31, false)]] {
                    assert_eq!(type_keys(order, &keys), (vec![Key::App(0, false)], 0), "{order:?} {k}");
                }
                assert_eq!(type_keys(order, &chord(&[k, 0x45])), (vec![], 0), "{order:?} {k} E");
            }
        }
    }
    #[test]
    fn a_win_key_remapped_to_alt() {
        for order in BOTH {
            for k in AS_ALT {
                assert_eq!(type_keys(order, &chord(&[k])), (vec![], 0), "{order:?} {k}");
                assert_eq!(type_keys(order, &chord(&[k, TAB])), (vec![Key::Switch(false), Key::SwitchDone], 0), "{order:?} {k} Tab");
            }
        }
    }
    #[test]
    fn a_press_of_alt_after_a_lost_release_still_counts() {
        let none = Held { win: false, alt: false, shift: false, ctrl: false };
        let alt_held = Held { alt: true, ..none };
        // The Win key after it may be a real one, or one sent by a program, as for a button of a mouse.
        for (deaf, sent) in [(false, false), (false, true), (true, false), (true, true)] {
            for (win, alt) in [(LWIN, ALT), (LWIN, VK_RMENU.0), (VK_RWIN.0, ALT), (VK_RWIN.0, VK_RMENU.0)] {
                let on = On { deaf, ..ALL };
                let mut m = Machine::default();
                // Let go of where we could not see it, as over a program running as administrator.
                m.agree(alt, none, 0);
                m.step(alt, true, &on, 0, false);
                // Later: Win down, the same Alt down, Win up.
                m.agree(win, none, 5000);
                m.step(win, true, &on, 5000, sent);
                m.agree(alt, none, 5010);
                m.step(alt, true, &on, 5010, false);
                m.agree(win, alt_held, 5020);
                let v = m.step(win, false, &on, 5020, sent);
                assert_eq!((v.key, v.mask), (None, false), "deaf {deaf}, sent {sent}, Win {win}, Alt {alt}");
            }
        }
    }
    #[test]
    fn a_lost_release_does_not_hide_an_alt_that_a_tool_sends() {
        let none = Held { win: false, alt: false, shift: false, ctrl: false };
        let mut m = Machine::default();
        m.agree(ALT, none, 0);
        m.step(ALT, true, &ALL, 0, false);
        // Later the typed Win key, the Alt sent in its place, and Tab.
        m.agree(LWIN, none, 5000);
        m.step(LWIN, true, &ALL, 5000, false);
        m.agree(ALT, none, 5000);
        m.step(ALT, true, &ALL, 5000, true);
        m.agree(TAB, Held { alt: true, ..none }, 5010);
        assert_eq!(m.step(TAB, true, &ALL, 5010, false).key, Some(Key::Switch(false)));
    }
    #[test]
    fn real_win_and_alt_together_open_nothing() {
        // Also when both are remapped: what one key types, the tool sends for the other.
        for order in [Order::NoRemap, Order::SmoothFirst, Order::ToolFirst] {
            for keys in [[ALT, LWIN], [LWIN, ALT]] {
                let [a, b] = keys;
                assert_eq!(type_keys(order, &chord(&keys)), (vec![], 0), "{order:?} {keys:?}");
                assert_eq!(type_keys(order, &[(a, true), (b, true), (a, false), (b, false)]), (vec![], 0), "{order:?} {keys:?}");
            }
        }
        assert_eq!(type_keys(Order::NoRemap, &chord(&[LWIN])), (vec![Key::Win], 0));
    }
}
