//! Notification-area icons. Programs send them to whatever window is called `Shell_TrayWnd`;
//! this one stands in front of Explorer's, keeps a copy, and passes every message on.
use crate::image::{self, Pixels};
use crate::util::{hwnd, id, text};
use crate::Post;
use smoothly_core::jobs::Said;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Memory::{VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Controls::{WM_MOUSEHOVER, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icon {
    pub hwnd: isize,
    pub uid: u32,
    guid: u128,
    /// Window handles, list positions and tooltips can all change during a session.
    pub pin_key: String,
    pub tip: String,
    pub image: Option<std::sync::Arc<Pixels>>,
    pub hidden: bool,
    /// Its program, as far as it is known without asking the window.
    pub exe: String,
    /// The kind of window that keeps it, and whose it is.
    class: String,
    pid: u32,
    callback: u32,
    version: u32,
}

impl Icon {
    /// One that belongs to nobody, to look at.
    pub fn example(uid: u32, tip: &str, image: Pixels) -> Icon {
        Icon { uid, tip: tip.into(), image: Some(std::sync::Arc::new(image)), ..Default::default() }
    }
    /// The program it belongs to.
    pub fn program(&self) -> String {
        if self.exe.is_empty() {
            crate::util::process_path(owner_pid(self)).unwrap_or_default()
        } else {
            self.exe.clone()
        }
    }
    /// Whether there is somebody to tell about a click.
    pub fn answers(&self) -> bool {
        reachable(self)
    }
    pub fn available(&self) -> bool {
        !self.hidden && !self.of_windows() && self.image.is_some()
    }

    /// Volume, network, battery and notifications, which Windows itself puts there.
    pub fn of_windows(&self) -> bool {
        (0x7820_AE73..=0x7820_AE76).contains(&(self.guid as u32))
    }

    fn matches(&self, guid: u128, hwnd: isize, uid: u32) -> bool {
        if guid != 0 {
            self.guid == guid
        } else {
            self.guid == 0 && self.hwnd == hwnd && self.uid == uid
        }
    }
}

fn pin_key(r: &Request, by_guid: bool) -> String {
    if by_guid {
        return format!("guid:{:032x}", r.guid);
    }
    let h = hwnd(r.hwnd);
    if let Some(path) = crate::util::process_path(crate::wins::pid(h)) {
        return format!("app:{}:{}", crate::util::file_stem(&path).to_lowercase(), r.uid);
    }
    // A higher-integrity process may not allow a query for its executable.
    let mut name = [0u16; 256];
    let len = unsafe { GetClassNameW(h, &mut name) };
    format!("class:{}:{}", String::from_utf16_lossy(&name[..len as usize]), r.uid)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Icons(Vec<Icon>),
    /// A program says to the taskbar how far one of its windows is.
    Progress(isize, Said),
    /// A program puts a sign over the button of one of its windows, and says in words what it means. Without words it
    /// takes it away.
    Sign(isize, Option<String>),
    /// An old-style balloon: icon owner, title, text.
    Balloon {
        hwnd: isize,
        title: String,
        body: String,
        /// Unknown when it was there before us.
        icon: Option<Icon>,
    },
}

/// One request to add, change or remove an icon, as it travels between processes.
#[derive(Clone, Debug, PartialEq)]
struct Request {
    what: u32,
    hwnd: isize,
    uid: u32,
    flags: u32,
    callback: u32,
    hicon: isize,
    tip: String,
    state: u32,
    mask: u32,
    info: String,
    version: u32,
    title: String,
    guid: u128,
}
impl Request {
    /// The GUID, if it says that it names its icon by one.
    fn named(&self) -> u128 {
        if self.flags & NIF_GUID.0 != 0 {
            self.guid
        } else {
            0
        }
    }
}
fn parse(b: &[u8]) -> Option<Request> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let s = |at: usize, n: usize| b.get(at..at + n * 2).map(|x| text(&x.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())).unwrap_or_default();
    if u(0)? != 0x3475_3423 {
        return None;
    }
    const N: usize = 8;
    Some(Request {
        what: u(4)?,
        // Handles travel as 32 bits and are sign-extended.
        hwnd: u(N + 4)? as i32 as isize,
        uid: u(N + 8)?,
        flags: u(N + 12)?,
        callback: u(N + 16)?,
        hicon: u(N + 20)? as i32 as isize,
        tip: s(N + 24, 128),
        state: u(N + 280).unwrap_or(0),
        mask: u(N + 284).unwrap_or(0),
        info: s(N + 288, 256),
        version: u(N + 800).unwrap_or(0),
        title: s(N + 804, 64),
        guid: b.get(N + 936..N + 952).map_or(0, |x| u128::from_le_bytes(x.try_into().unwrap())),
    })
}

/// An icon and its place on screen.
struct Located {
    hwnd: isize,
    uid: u32,
    guid: u128,
    place: RECT,
}
impl Located {
    fn new(i: &Icon, place: RECT) -> Self {
        Self { hwnd: i.hwnd, uid: i.uid, guid: i.guid, place }
    }
}
/// The one under the pointer, and the one clicked last: its menu stays after the pointer has gone.
static HOVERED: Mutex<Option<Located>> = Mutex::new(None);
static CLICKED: Mutex<Option<Located>> = Mutex::new(None);

/// A program asks where its icon is (`Shell_NotifyIconGetRect`), often to put a menu there. It asks
/// twice, for the corner and for the size. Explorer would name a place on its hidden taskbar.
/// Questions about icons that nobody touches still go to Explorer.
fn whereabouts(b: &[u8], icon: &Located) -> Option<isize> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    if u(0)? != 0x3475_3423 {
        return None;
    }
    let guid = u128::from_le_bytes(b.get(24..40)?.try_into().unwrap());
    let same = if guid != 0 { guid == icon.guid } else { (u(16)? as i32 as isize, u(20)?) == (icon.hwnd, icon.uid) };
    let (x, y) = match u(4)? {
        1 => (icon.place.left, icon.place.top),
        2 => (icon.place.right - icon.place.left, icon.place.bottom - icon.place.top),
        _ => return None,
    };
    same.then_some(((y as i16 as i32) << 16 | x as u16 as i32) as isize)
}

const ADD: u32 = 0;
const MODIFY: u32 = 1;
const DELETE: u32 = 2;
const SETVERSION: u32 = 4;

/// Apply a request. Returns whether the list changed, or `None` if there was no such icon.
fn apply(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>, removed: impl FnOnce(Icon)) -> Option<bool> {
    let guid = r.named();
    // A program may have an icon named by GUID and one by number, with the same number in both. Only when a change fits none
    // of them is it for the one whose GUID was left out this time.
    let same = |i: &Icon| guid == 0 && r.what != ADD && (i.hwnd, i.uid) == (r.hwnd, r.uid);
    let at = list.iter().position(|i| i.matches(guid, r.hwnd, r.uid)).or_else(|| list.iter().position(same));
    match r.what {
        DELETE => at.map(|i| {
            removed(list.remove(i));
            true
        }),
        SETVERSION => at.map(|i| {
            // Clicks are sent from a copy of the list, which has to learn it too.
            std::mem::replace(&mut list[i].version, r.version) != r.version
        }),
        ADD | MODIFY => {
            if r.what == MODIFY && at.is_none() {
                return None;
            }
            let i = at.unwrap_or_else(|| {
                list.push(Icon { hwnd: r.hwnd, uid: r.uid, guid, pin_key: pin_key(r, guid != 0), ..Default::default() });
                list.len() - 1
            });
            let before = list[i].clone();
            let o = &mut list[i];
            // A program that names its icon by GUID may leave its window out of later requests.
            // Keep the one we know, or the icon is taken for dead and removed.
            if r.hwnd != 0 {
                if o.hwnd != r.hwnd || o.pid == 0 {
                    (o.class, o.pid) = (crate::wins::class(hwnd(r.hwnd)), window_pid(r.hwnd));
                }
                (o.hwnd, o.uid) = (r.hwnd, r.uid);
            }
            if r.flags & NIF_MESSAGE.0 != 0 {
                o.callback = r.callback;
            }
            if r.flags & NIF_TIP.0 != 0 {
                o.tip = r.tip.clone();
            }
            if r.flags & NIF_ICON.0 != 0 {
                // No picture is one half of blinking. The icon keeps its place until the other half comes.
                if let (0, Some(p)) = (r.hicon, &mut o.image) {
                    std::sync::Arc::make_mut(p).bgra.fill(0);
                } else if let Some(p) = image(r.hicon) {
                    if o.image.as_deref() != Some(&p) {
                        o.image = Some(p.into());
                    }
                }
            }
            if r.flags & NIF_STATE.0 != 0 && r.mask & NIS_HIDDEN.0 != 0 {
                o.hidden = r.state & NIS_HIDDEN.0 != 0;
            }
            Some(before != list[i] || at.is_none())
        }
        _ => Some(false),
    }
}

/// A program that was running before us sent its icon to Explorer, and may from then on only change it. Such a change can say
/// all there is to know, and then the icon is taken over.
fn adopt(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>) -> bool {
    let all = NIF_MESSAGE.0 | NIF_ICON.0;
    r.hwnd != 0 && r.flags & all == all && apply(list, &Request { what: ADD, ..r.clone() }, image, drop) == Some(true)
}

/// On TaskbarCreated some programs (e.g. Proton VPN) delete their icon before adding it
/// again. The delete can come to us and the add go to Explorer's new window.
#[derive(Default)]
struct Restart {
    bar: isize,
    wait: u8,
    removed: Vec<Removed>,
}
struct Removed {
    guid: u128,
    hwnd: isize,
    uid: u32,
    pid: u32,
}
impl Restart {
    fn remember(&mut self, i: &Icon, owner: impl Fn(isize) -> u32) {
        // A delete can precede the first tick of a restart. Ignore ordinary deletes
        // while the taskbar from the last tick is still alive.
        if !i.available() || (self.wait == 0 && owner(self.bar) != 0) {
            return;
        }
        let pid = owner(i.hwnd);
        if pid != 0 && pid != std::process::id() {
            self.removed.push(Removed { guid: i.guid, hwnd: i.hwnd, uid: i.uid, pid });
        }
    }

    /// Once the new taskbar has settled, ask only owners whose icons never came back.
    fn tick(&mut self, bar: isize, in_front: bool, icons: &[Icon], pid: impl Fn(isize) -> u32) -> Vec<isize> {
        if bar != self.bar {
            self.bar = bar;
            self.wait = 2;
            return vec![];
        }
        if self.wait == 0 {
            self.removed.clear();
            return vec![];
        }
        self.wait -= 1;
        if self.wait > 0 {
            return vec![];
        }
        let mut ask = vec![];
        for r in self.removed.drain(..) {
            if bar == 0 || !in_front || icons.iter().any(|i| i.matches(r.guid, r.hwnd, r.uid)) {
                continue;
            }
            if !ask.contains(&r.hwnd) && pid(r.hwnd) == r.pid {
                ask.push(r.hwnd);
            }
        }
        ask
    }
}

/// While Explorer's window is in front, icons go there and never reach us. Afterwards the programs without an
/// icon here are asked again. Those that have one are left alone: they would take it away and add it again.
fn without_icon(windows: impl IntoIterator<Item = isize>, icons: &[Icon], pid: impl Fn(isize) -> u32) -> Vec<isize> {
    let known: Vec<u32> = icons.iter().map(|i| pid(i.hwnd)).chain([std::process::id()]).collect();
    windows.into_iter().filter(|w| !known.contains(&pid(*w))).collect()
}

/// How often each window was asked for its icon. Most programs never had one, so there has to be an end to it. What is new
/// since is asked like any other.
#[derive(Default)]
struct Asked(HashMap<isize, u8>);
const TRIES: u8 = 5;
impl Asked {
    /// May this one be asked once more?
    fn again(&mut self, w: isize) -> bool {
        let n = self.0.entry(w).or_default();
        let more = *n < TRIES;
        *n += more as u8;
        more
    }
    /// `windows` are all there are; the others are forgotten.
    fn missing(&mut self, windows: Vec<isize>, icons: &[Icon], pid: impl Fn(isize) -> u32) -> Vec<isize> {
        let there: HashSet<isize> = windows.iter().copied().collect();
        self.0.retain(|w, _| there.contains(w));
        without_icon(windows, icons, pid).into_iter().filter(|w| self.again(*w)).collect()
    }
}

struct Host {
    icons: Vec<Icon>,
    post: Post<Event>,
    restart: Restart,
    asked: Asked,
    /// As a guest: the icons that were taken away.
    parted: Vec<Icon>,
    /// How many of `CALLS` are over.
    calls: usize,
}
thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });
static WINDOW: AtomicIsize = AtomicIsize::new(0);

/// Whether another program like us keeps the icons, and we only look at them for a moment.
static GUEST: AtomicBool = AtomicBool::new(false);
/// Who gets the messages after us: Explorer, or as a guest the one that was in front before.
fn below() -> Option<HWND> {
    if !GUEST.load(Relaxed) {
        return explorer();
    }
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, w!("Shell_TrayWnd"), None) } {
        if crate::wins::pid(h) != std::process::id() {
            return Some(h);
        }
        last = Some(h);
    }
    None
}
fn explorer() -> Option<HWND> {
    crate::taskbar::explorer_bars().into_iter().next()
}
/// Explorer sends this to whichever window is called `Shell_TrayWnd` while it starts its taskbar.
/// Forwarded with `SendMessage`, Explorer runs the startup inside our synchronous send and
/// aborts; posted, Explorer handles it in its own loop, as it expects.
const START_TASKBAR: u32 = 0x574;
fn forward(m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(h) = below() else { return LRESULT(0) };
    if m == START_TASKBAR {
        let _ = unsafe { PostMessageW(Some(h), m, w, l) };
        return LRESULT(0);
    }
    let mut out = 0usize;
    unsafe {
        SendMessageTimeoutW(h, m, w, l, SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 1500, Some(&mut out));
    }
    LRESULT(out as isize)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AppBarDataV2 {
    size: u32,
    hwnd: u32,
    callback: u32,
    edge: u32,
    rect: RECT,
    param: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AppBarMsg {
    data: AppBarDataV2,
    message: u32,
    _pad0: u32,
    shared: i64,
    source_pid: u32,
    _pad1: u32,
}

type FarProc = unsafe extern "system" fn() -> isize;
type ShAllocSharedFn = unsafe extern "system" fn(*const c_void, u32, u32) -> *mut c_void;
type ShLockSharedFn = unsafe extern "system" fn(*mut c_void, u32) -> *mut c_void;
type ShUnlockSharedFn = unsafe extern "system" fn(*mut c_void) -> BOOL;
type ShFreeSharedFn = unsafe extern "system" fn(*mut c_void, u32) -> BOOL;

struct ShShared {
    alloc: ShAllocSharedFn,
    lock: ShLockSharedFn,
    unlock: ShUnlockSharedFn,
    free: ShFreeSharedFn,
}

fn sh_shared() -> Option<&'static ShShared> {
    static API: OnceLock<Option<ShShared>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let m = LoadLibraryExW(w!("shlwapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let alloc = std::mem::transmute::<FarProc, ShAllocSharedFn>(GetProcAddress(m, s!("SHAllocShared"))?);
        let lock = std::mem::transmute::<FarProc, ShLockSharedFn>(GetProcAddress(m, s!("SHLockShared"))?);
        let unlock = std::mem::transmute::<FarProc, ShUnlockSharedFn>(GetProcAddress(m, s!("SHUnlockShared"))?);
        let free = std::mem::transmute::<FarProc, ShFreeSharedFn>(GetProcAddress(m, s!("SHFreeShared"))?);
        Some(ShShared { alloc, lock, unlock, free })
    })
    .as_ref()
}

fn appbar_needs_remarshal(cb_data: u32, msg: &AppBarMsg) -> bool {
    cb_data as usize == size_of::<AppBarMsg>() && msg.data.size as usize == size_of::<AppBarDataV2>() && msg.shared != 0 && msg.source_pid != 0
}

/// `SHAppBarMessage` allocates its shared `APPBARDATA` block for whichever process owns the
/// topmost `Shell_TrayWnd` (us). Re-allocate it for Explorer's process before forwarding so
/// in-process, elevated, and third-party AppBar calls (`ABM_QUERYPOS`, `ABM_SETPOS`, etc.) all
/// succeed and receive Explorer's updated rectangle back.
unsafe fn forward_appbar(w: WPARAM, c: &COPYDATASTRUCT) -> LRESULT {
    let raw = || forward(WM_COPYDATA, w, LPARAM(c as *const _ as isize));
    if c.lpData.is_null() || c.cbData as usize != size_of::<AppBarMsg>() {
        return raw();
    }
    let mut msg = unsafe { std::ptr::read_unaligned(c.lpData as *const AppBarMsg) };
    if !appbar_needs_remarshal(c.cbData, &msg) {
        return raw();
    }
    let (Some(eh), Some(sh)) = (below(), sh_shared()) else {
        return raw();
    };
    let mut explorer_pid = 0u32;
    unsafe { GetWindowThreadProcessId(eh, Some(&mut explorer_pid)) };
    if explorer_pid == 0 {
        return raw();
    }
    let old = unsafe { (sh.lock)(msg.shared as *mut c_void, msg.source_pid) };
    if old.is_null() {
        return raw();
    }
    let new_h = unsafe { (sh.alloc)(old, size_of::<AppBarDataV2>() as u32, explorer_pid) };
    if new_h.is_null() {
        unsafe {
            let _ = (sh.unlock)(old);
        }
        return raw();
    }
    msg.shared = new_h as isize as i64;
    msg.source_pid = explorer_pid;
    let fwd = COPYDATASTRUCT { dwData: c.dwData, cbData: size_of::<AppBarMsg>() as u32, lpData: &mut msg as *mut _ as *mut c_void };
    let mut out = 0usize;
    let sent = unsafe { SendMessageTimeoutW(eh, WM_COPYDATA, w, LPARAM(&fwd as *const _ as isize), SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 1500, Some(&mut out)) };
    if sent.0 != 0 {
        let back = unsafe { (sh.lock)(new_h, explorer_pid) };
        if !back.is_null() {
            unsafe {
                std::ptr::copy_nonoverlapping(back as *const u8, old as *mut u8, size_of::<AppBarDataV2>());
                let _ = (sh.unlock)(back);
            }
        }
    }
    unsafe {
        let _ = (sh.free)(new_h, explorer_pid);
        let _ = (sh.unlock)(old);
    }
    LRESULT(out as isize)
}

/// The window that hears what programs say about their own windows, and the one of Explorer it passes that on to.
static EAR: AtomicIsize = AtomicIsize::new(0);
static TASKS: AtomicIsize = AtomicIsize::new(0);
/// What `ITaskbarList3` sends: how far a window is as a share of 65535, and in what state.
const PROGRESS: u32 = WM_USER + 64;
const STATE: u32 = WM_USER + 65;
/// The sign over a button, and right after it the words for it.
const SIGN: u32 = WM_USER + 79;
const WORDS: u32 = WM_USER + 85;
fn said(m: u32, l: isize) -> Option<Said> {
    match (m, l) {
        (PROGRESS, _) => Some(Said::Share(l.clamp(0, 0xffff) as f32 / 65535.0)),
        (STATE, 0) => Some(Said::Over),
        (STATE, 1) => Some(Said::Busy),
        (STATE, 2) => Some(Said::Running),
        (STATE, 4) => Some(Said::Failed),
        (STATE, 8) => Some(Said::Paused),
        _ => None,
    }
}
unsafe extern "system" fn ear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    crate::util::shield(LRESULT(0), || unsafe {
        if m < WM_USER && m != WM_COPYDATA {
            return DefWindowProcW(h, m, w, l);
        }
        let real = hwnd(TASKS.load(Relaxed));
        let mut l = l;
        let mut lent = None;
        let event = match m {
            SIGN => {
                SIGNED.set((w.0 as isize, l.0 != 0));
                (l.0 == 0).then_some(Event::Sign(w.0 as isize, None))
            }
            WORDS => {
                let words = take_shared(l.0);
                if let Some(v) = &words {
                    lent = share(v, crate::wins::pid(real));
                }
                l = LPARAM(lent.map_or(0, |h: HANDLE| h.0 as isize));
                (SIGNED.take() == (w.0 as isize, true)).then(|| Event::Sign(w.0 as isize, Some(text(&words.unwrap_or_default()))))
            }
            _ => said(m, l.0).map(|s| Event::Progress(w.0 as isize, s)),
        };
        let post = HOST.with_borrow(|host| host.as_ref().map(|h| h.post.clone()));
        if let (Some(p), Some(e)) = (post, event) {
            p(e);
        }
        // Explorer keeps its own books, and is right as soon as we are gone.
        let mut out = 0usize;
        if !real.is_invalid() {
            SendMessageTimeoutW(real, m, w, l, SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 1500, Some(&mut out));
        }
        LRESULT(out as isize)
    })
}
thread_local! {
    /// The window whose sign came last, and whether that was a new one.
    static SIGNED: Cell<(isize, bool)> = const { Cell::new((0, false)) };
}
/// The most letters that are read of what a program says about its sign.
const LETTERS: usize = 512;
/// Words travel in memory that is made for the one process they are sent to, and that one has to clear it away.
unsafe fn take_shared(handle: isize) -> Option<Vec<u16>> {
    if handle == 0 {
        return None;
    }
    unsafe {
        let (h, own) = (HANDLE(handle as _), GetCurrentProcessId());
        let p = SHLockShared(h, own);
        let words = (!p.is_null()).then(|| {
            // Nobody says how long they are, but never read past what is there.
            let mut about = MEMORY_BASIC_INFORMATION::default();
            let known = VirtualQuery(Some(p), &mut about, size_of::<MEMORY_BASIC_INFORMATION>()) != 0 && about.State == MEM_COMMIT;
            let room = if known { (about.BaseAddress as usize + about.RegionSize).saturating_sub(p as usize) / 2 } else { 0 };
            let at = p as *const u16;
            (0..room.min(LETTERS)).map(|i| at.add(i).read_unaligned()).take_while(|c| *c != 0).collect()
        });
        if !p.is_null() {
            let _ = SHUnlockShared(p);
            let _ = SHFreeShared(h, own);
        }
        words
    }
}
/// The same words for another process, which clears them away.
unsafe fn share(words: &[u16], process: u32) -> Option<HANDLE> {
    if process == 0 {
        return None;
    }
    let all: Vec<u16> = words.iter().copied().chain([0]).collect();
    let h = unsafe { SHAllocShared(Some(all.as_ptr() as _), all.len() as u32 * 2, process) };
    (!h.is_invalid()).then_some(h)
}
/// Make that window. It lives as long as this thread, which has to be the one of the icons.
unsafe fn listen(hi: HINSTANCE) {
    unsafe {
        let wc = WNDCLASSW { lpfnWndProc: Some(ear), hInstance: hi, lpszClassName: w!("SmoothlyTasks"), ..Default::default() };
        RegisterClassW(&wc);
        if let Ok(h) = CreateWindowExW(Default::default(), w!("SmoothlyTasks"), None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi), None) {
            for m in [WM_COPYDATA].into_iter().chain(WM_USER..WM_USER + 1024) {
                let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
            }
            EAR.store(id(h), Relaxed);
        }
    }
}

/// Programs look on the first taskbar for the window that keeps the list of tasks. Without it `ITaskbarList` refuses to
/// work at all, which some programs do not survive. Explorer still has one, and a new one whenever it starts again. They
/// find ours, which passes everything on to that one.
unsafe fn lend_tasks(h: HWND) -> isize {
    const NAME: PCWSTR = w!("TaskbandHWND");
    unsafe {
        let bar = explorer();
        let real = bar.map(|e| GetPropW(e, NAME)).unwrap_or_default();
        TASKS.store(real.0 as isize, Relaxed);
        let ear = EAR.load(Relaxed);
        let show = if real.is_invalid() || ear == 0 { real } else { HANDLE(ear as _) };
        if show != GetPropW(h, NAME) {
            let _ = if show.is_invalid() { RemovePropW(h, NAME).map(|_| ()) } else { SetPropW(h, NAME, Some(show)) };
        }
        bar.map_or(0, id)
    }
}

const RAISE: usize = 1;
const CALL: usize = 2;
const END: usize = 3;
/// Not every program hears the first call, above all while Windows is still starting. Seconds between the ones after it.
const CALLS: [u32; 3] = [3, 12, 40];

/// Windows of other programs that may have an icon. Many keep it in a window that only takes messages, which no broadcast
/// reaches. Of Explorer only those that keep the icons of Windows itself.
fn owners() -> Vec<isize> {
    let shell = explorer().map(crate::wins::pid);
    every_window().into_iter().filter(|h| Some(crate::wins::pid(*h)) != shell || of_shell(*h)).map(id).collect()
}
/// With those that only take messages.
fn every_window() -> Vec<HWND> {
    let mut all = crate::wins::all();
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(Some(HWND_MESSAGE), last, None, None) } {
        all.push(h);
        last = Some(h);
        // The order can change while we walk through it.
        if all.len() > 20_000 {
            break;
        }
    }
    all
}
/// Whether a window of Explorer keeps an icon: Bluetooth in one, removing drives safely and the like in the other.
fn of_shell(h: HWND) -> bool {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut name) } as usize;
    ["BluetoothNotificationAreaIconWindowClass", "SystemTray_Main"].contains(&String::from_utf16_lossy(&name[..n]).as_str())
}
/// Ask programs to add their icon again. Posted, so one that hangs cannot hold us up.
fn call(owners: Vec<isize>) {
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    for w in owners {
        let _ = unsafe { PostMessageW(Some(hwnd(w)), created, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    crate::util::shield(LRESULT(0), || unsafe { heard(h, m, w, l) })
}
unsafe fn heard(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COPYDATA => {
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.dwData == 3 && !c.lpData.is_null() {
                    let bytes = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                    let look = |i: &Mutex<Option<Located>>| i.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|i| whereabouts(bytes, i));
                    if let Some(at) = look(&HOVERED).or_else(|| look(&CLICKED)) {
                        return LRESULT(at);
                    }
                }
                let through = if c.dwData == 0 { forward_appbar(w, c) } else { forward(m, w, l) };
                if c.dwData != 1 || c.lpData.is_null() {
                    return through;
                }
                let bytes = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                let Some(r) = parse(bytes) else { return through };
                let mut ok = through;
                let mut events = vec![];
                let mut ask = vec![];
                HOST.with_borrow_mut(|host| {
                    let Some(host) = host else { return };
                    let image = |i| image::from_hicon(HICON(i as _));
                    let guest = GUEST.load(Relaxed);
                    if guest && r.what == DELETE {
                        // Steam takes its icon away when it is asked, and adds it again when we are long gone. It says on
                        // leaving all there is to know.
                        let known = host.icons.iter().find(|i| i.matches(r.named(), r.hwnd, r.uid)).cloned();
                        let gone = known.or_else(|| {
                            let mut one = vec![];
                            adopt(&mut one, &r, image);
                            one.pop()
                        });
                        host.parted.extend(gone);
                    }
                    match apply(&mut host.icons, &r, image, |i| host.restart.remember(&i, window_pid)) {
                        Some(changed) => {
                            ok = LRESULT(1);
                            if changed {
                                events.push((host.post.clone(), Event::Icons(host.icons.clone())));
                            }
                        }
                        // Explorer knows this icon, so it is a real one that we missed. Its program hears that there is none, and
                        // may add it in the proper way, with all we cannot learn from a change.
                        None if r.what == MODIFY && through.0 != 0 => {
                            ok = LRESULT(0);
                            if adopt(&mut host.icons, &r, image) {
                                events.push((host.post.clone(), Event::Icons(host.icons.clone())));
                            }
                            if host.asked.again(r.hwnd) {
                                ask.push(r.hwnd);
                            }
                        }
                        None => {}
                    }
                    if r.what <= MODIFY && r.flags & NIF_INFO.0 != 0 && !r.info.is_empty() {
                        let icon = host.icons.iter().find(|i| i.matches(r.named(), r.hwnd, r.uid)).cloned();
                        // Without a window, it is the one that came with the icon.
                        let hwnd = if r.hwnd != 0 { r.hwnd } else { icon.as_ref().map_or(0, |i| i.hwnd) };
                        events.push((host.post.clone(), Event::Balloon { hwnd, title: r.title.clone(), body: r.info.clone(), icon }));
                    }
                });
                for (p, e) in events {
                    p(e);
                }
                call(ask);
                ok
            }
            WM_TIMER if w.0 == END => {
                let _ = DestroyWindow(h);
                LRESULT(0)
            }
            WM_TIMER if w.0 == CALL => {
                let windows = if GUEST.load(Relaxed) { but_the_host(owners()) } else { owners() };
                let ask = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    host.calls += 1;
                    let _ = match CALLS.get(host.calls) {
                        Some(s) => SetTimer(Some(h), CALL, s * 1000, None) != 0,
                        None => KillTimer(Some(h), CALL).is_ok(),
                    };
                    Some(host.asked.missing(windows, &host.icons, window_pid))
                });
                call(ask.unwrap_or_default());
                LRESULT(0)
            }
            WM_TIMER => {
                let bar = lend_tasks(h);
                // Explorer raises its own window now and then; whoever is in front gets the icons.
                let mut first = FindWindowW(w!("Shell_TrayWnd"), None).ok();
                let mut back = false;
                if first.is_some_and(|f| f != h) {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    first = FindWindowW(w!("Shell_TrayWnd"), None).ok();
                    back = first == Some(h);
                }
                let mut ask = vec![];
                let dead = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    let n = host.icons.len();
                    host.icons.retain(|i| IsWindow(Some(hwnd(i.hwnd))).as_bool());
                    if bar != host.restart.bar {
                        host.asked = Asked::default();
                    }
                    ask = host.restart.tick(bar, first == Some(h), &host.icons, window_pid);
                    if back {
                        let more = host.asked.missing(owners(), &host.icons, window_pid);
                        ask.extend(more.into_iter().filter(|w| !ask.contains(w)).collect::<Vec<_>>());
                    }
                    (n != host.icons.len()).then(|| (host.post.clone(), host.icons.clone()))
                });
                if let Some((p, i)) = dead {
                    p(Event::Icons(i));
                }
                call(ask);
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(h);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = RemovePropW(h, w!("TaskbandHWND"));
                let ear = EAR.swap(0, Relaxed);
                if ear != 0 {
                    let _ = DestroyWindow(hwnd(ear));
                }
                PostQuitMessage(0);
                LRESULT(0)
            }
            // Everything else that programs ask of the taskbar goes to the real one.
            _ if m >= WM_USER => forward(m, w, l),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// The icons Windows remembers, of programs that run right now. They can only be looked at: this is for when another
/// taskbar has the real ones.
fn remembered() -> Vec<Icon> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    const LIST: &str = r"Control Panel\NotifyIconSettings";
    let running = crate::stats::running();
    let mut out: Vec<Icon> = vec![];
    for k in crate::util::reg_keys(HKEY_CURRENT_USER, LIST) {
        let key = format!(r"{LIST}\{k}");
        let Some(exe) = crate::util::reg_text(HKEY_CURRENT_USER, &key, "ExecutablePath").map(|p| crate::apps::whole_path(&p)) else { continue };
        let name = exe.rsplit('\\').next().unwrap_or_default().to_lowercase();
        // Others may have the same name. Of some Windows does not say where they lie.
        let runs = |pid: &u32| crate::util::process_path(*pid).is_none_or(|p| p.eq_ignore_ascii_case(&exe));
        if name == "explorer.exe" || !running.get(&name).is_some_and(|all| all.iter().any(runs)) || out.iter().any(|i| i.exe.to_lowercase().ends_with(&format!("\\{name}"))) {
            continue;
        }
        let image = crate::util::reg_bytes(HKEY_CURRENT_USER, &key, "IconSnapshot").and_then(|b| image::decode(&b, 64).ok());
        let tip = crate::util::reg_text(HKEY_CURRENT_USER, &key, "InitialTooltip").unwrap_or_default();
        out.push(Icon { exe, tip, image: image.map(std::sync::Arc::new), ..Default::default() });
    }
    out
}

static HEARD: Mutex<Vec<Icon>> = Mutex::new(vec![]);
/// The one that has the taskbar is no program with an icon, and would take the question for a new Explorer.
fn but_the_host(mut windows: Vec<isize>) -> Vec<isize> {
    let host = below().and_then(|b| crate::util::process_path(crate::wins::pid(b)));
    let mut theirs: HashMap<u32, bool> = HashMap::from([(std::process::id(), true)]);
    windows.retain(|w| !*theirs.entry(window_pid(*w)).or_insert_with_key(|p| host.is_some() && crate::util::process_path(*p) == host));
    windows
}
/// Learn the icons without keeping them, while another program has the place of the taskbar. For a moment we stand in
/// front of it and pass everything on to it. Programs are asked to say their icons once more, and from then on hear of
/// clicks directly. Those that did not answer are there as Windows remembers them.
pub fn borrow(post: Post<Event>) {
    if WINDOW.load(Relaxed) != 0 || GUEST.swap(true, Relaxed) {
        return;
    }
    crate::util::thread("tray", move || unsafe {
        let Ok(hi) = GetModuleHandleW(None) else { return GUEST.store(false, Relaxed) };
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&wc);
        HOST.set(Some(Host { icons: vec![], post: std::sync::Arc::new(|_| ()), restart: Restart::default(), asked: Asked::default(), parted: vec![], calls: 0 }));
        if let Ok(h) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None) {
            let _ = CreateWindowExW(Default::default(), w!("Static"), None, WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(hi.into()), None);
            for m in [WM_COPYDATA].into_iter().chain(WM_USER..WM_USER + 1024) {
                let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
            }
            lend_tasks(h);
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            WINDOW.store(id(h), Relaxed);
            call(but_the_host(owners()));
            // Some do not hear it the first time.
            SetTimer(Some(h), CALL, 900, None);
            SetTimer(Some(h), END, 2600, None);
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        }
        WINDOW.store(0, Relaxed);
        let _ = UnregisterClassW(w!("Shell_TrayWnd"), Some(hi.into()));
        GUEST.store(false, Relaxed);
        let (mut icons, parted) = HOST.with_borrow_mut(|h| h.take()).map(|h| (h.icons, h.parted)).unwrap_or_default();
        icons.retain(reachable);
        for i in parted {
            if reachable(&i) && !icons.iter().any(|o| owner_pid(o) == owner_pid(&i)) {
                icons.push(i);
            }
        }
        // By the name of the file: an update may have moved it since.
        let file = |path: &str| path.rsplit('\\').next().unwrap_or_default().to_lowercase();
        // Who has answered once can still be told of clicks, even if it kept silent this time.
        {
            let mut heard = HEARD.lock().unwrap_or_else(|e| e.into_inner());
            let silent = |o: &Icon| reachable(o) && !icons.iter().any(|i| owner_pid(i) == owner_pid(o));
            let more: Vec<Icon> = heard.iter().filter(|o| silent(o)).cloned().collect();
            icons.extend(more);
            *heard = icons.iter().filter(|i| reachable(i)).cloned().collect();
        }
        let known: Vec<String> = icons.iter().map(|i| file(&i.program())).collect();
        for r in remembered() {
            match known.iter().position(|k| *k == file(&r.exe)) {
                None => icons.push(r),
                // It answered, but without its picture.
                Some(at) if icons[at].image.is_none() => icons[at].image = r.image,
                Some(_) => {}
            }
        }
        post(Event::Icons(icons));
    });
}

/// Start collecting icons. Programs are asked to send theirs again.
pub fn start(post: Post<Event>) {
    if WINDOW.load(Relaxed) != 0 {
        return;
    }
    crate::util::thread("tray", move || unsafe {
        let Ok(hi) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&wc);
        HOST.set(Some(Host { icons: vec![], post, restart: Restart::default(), asked: Asked::default(), parted: vec![], calls: 0 }));
        let Ok(h) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
        // Programs look for the notification area inside.
        let _ = CreateWindowExW(Default::default(), w!("Static"), None, WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(hi.into()), None);
        // Programs running as administrator are allowed to talk to us, and so are the ones below. If it is us who run as
        // administrator, the one below is Explorer, with what it tells its own taskbar.
        for m in [WM_COPYDATA].into_iter().chain(WM_USER..WM_USER + 1024) {
            let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
        }
        listen(hi.into());
        let bar = lend_tasks(h);
        HOST.with_borrow_mut(|host| {
            if let Some(host) = host {
                host.restart.bar = bar;
            }
        });
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        WINDOW.store(id(h), Relaxed);
        SetTimer(Some(h), RAISE, 2000, None);
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        SetTimer(Some(h), CALL, CALLS[0] * 1000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        WINDOW.store(0, Relaxed);
        let _ = UnregisterClassW(w!("Shell_TrayWnd"), Some(hi.into()));
    });
}
pub fn stop() {
    let h = WINDOW.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        for _ in 0..100 {
            if WINDOW.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Left,
    /// The second click; the first was already sent.
    Double,
    Right,
    Middle,
}

/// How the icon's owner is told what happened to it, which depends on the version it asked for.
fn wording(i: &Icon, msg: u32, x: i32, y: i32) -> (WPARAM, LPARAM) {
    if i.version >= 4 {
        (WPARAM(((y as u16 as usize) << 16) | x as u16 as usize), LPARAM(((i.uid << 16) | msg) as isize))
    } else {
        (WPARAM(i.uid as usize), LPARAM(msg as isize))
    }
}
fn tell(i: &Icon, msg: u32, x: i32, y: i32) {
    let (w, l) = wording(i, msg, x, y);
    if let Some(h) = window(i) {
        let _ = unsafe { SendNotifyMessageW(hwnd(h), i.callback, w, l) };
    }
}
fn reachable(i: &Icon) -> bool {
    i.callback != 0 && window(i).is_some()
}
/// The window that keeps the icon. Some programs, like Wallpaper Engine, make a new one whenever the taskbar is another,
/// which only the taskbar that is in charge hears of.
fn window(i: &Icon) -> Option<isize> {
    if i.hwnd == 0 || crate::wins::exists(i.hwnd) {
        return Some(i.hwnd).filter(|h| *h != 0);
    }
    if i.pid == 0 || i.class.is_empty() {
        return None;
    }
    let same = |h: &isize| window_pid(*h) == i.pid && crate::wins::class(hwnd(*h)) == i.class;
    every_window().into_iter().map(id).find(same)
}
/// Tell the icon's owner that its message was clicked. False if there is nobody to tell.
pub fn balloon_clicked(i: &Icon) -> bool {
    let there = reachable(i);
    if there {
        let (x, y) = crate::util::cursor();
        let _ = unsafe { AllowSetForegroundWindow(owner_pid(i)) };
        tell(i, NIN_BALLOONUSERCLICK, x, y);
    }
    there
}

/// The icon under the pointer. Some programs show more than a tooltip then, and look only at that moment how things are.
#[derive(Default)]
pub struct Hover {
    /// With the place of the pointer, and whether it has rested there.
    over: Option<(Icon, (i32, i32), bool)>,
}
impl Hover {
    pub fn to(&mut self, i: &Icon, x: i32, y: i32, place: RECT) {
        // The picture, the text and the place in the list may change meanwhile.
        let same = |o: &Icon| (o.hwnd, o.uid, o.guid, o.callback, o.version) == (i.hwnd, i.uid, i.guid, i.callback, i.version);
        if !self.over.as_ref().is_some_and(|o| same(&o.0)) {
            self.end();
            if !reachable(i) {
                return;
            }
            self.over = Some((i.clone(), (i32::MIN, 0), false));
        }
        let Some((_, at, _)) = &mut self.over else { return };
        // Known before the owner hears of the pointer, since it may ask at once.
        *HOVERED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Located::new(i, place));
        if std::mem::replace(at, (x, y)) != (x, y) {
            tell(i, WM_MOUSEMOVE, x, y);
        }
    }
    /// The pointer has rested there for as long as it takes to show a tooltip.
    pub fn rest(&mut self) {
        if let Some((i, (x, y), rested @ false)) = &mut self.over {
            *rested = true;
            tell(i, WM_MOUSEHOVER, *x, *y);
            if i.version >= 4 {
                tell(i, NIN_POPUPOPEN, *x, *y);
            }
        }
    }
    pub fn end(&mut self) {
        let Some((i, (x, y), rested)) = self.over.take() else { return };
        *HOVERED.lock().unwrap_or_else(|e| e.into_inner()) = None;
        tell(&i, WM_MOUSELEAVE, x, y);
        if rested && i.version >= 4 {
            tell(&i, NIN_POPUPCLOSE, x, y);
        }
    }
}

/// Tell the icon's owner it was clicked at a point on screen. `place`: where the icon itself is.
pub fn click(i: &Icon, c: Click, x: i32, y: i32, place: RECT) {
    unsafe {
        if !reachable(i) {
            return;
        }
        *CLICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Located::new(i, place));
        let _ = AllowSetForegroundWindow(owner_pid(i));
        let send = |msg| tell(i, msg, x, y);
        send(WM_MOUSEMOVE);
        match c {
            Click::Left => {
                send(WM_LBUTTONDOWN);
                send(WM_LBUTTONUP);
                if i.version >= 3 {
                    send(NIN_SELECT);
                }
            }
            Click::Double => {
                send(WM_LBUTTONDBLCLK);
                send(WM_LBUTTONUP);
            }
            Click::Right => {
                send(WM_RBUTTONDOWN);
                send(WM_RBUTTONUP);
                if i.version >= 3 {
                    send(WM_CONTEXTMENU);
                }
            }
            Click::Middle => {
                send(WM_MBUTTONDOWN);
                send(WM_MBUTTONUP);
            }
        }
    }
}
pub fn window_pid(w: isize) -> u32 {
    crate::wins::pid(hwnd(w))
}
pub fn owner_pid(i: &Icon) -> u32 {
    window(i).map_or(0, window_pid)
}
pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Which programs of this computer hear of clicks: `cargo test -p smoothly-platform who_answers -- --ignored --nocapture`.
    #[test]
    #[ignore = "asks the programs that are running"]
    fn who_answers() {
        let (tx, rx) = std::sync::mpsc::channel();
        borrow(std::sync::Arc::new(move |e| {
            let _ = tx.send(e);
        }));
        if let Ok(Event::Icons(all)) = rx.recv_timeout(std::time::Duration::from_secs(20)) {
            for i in all {
                let name = i.program().rsplit('\\').next().unwrap_or_default().to_string();
                println!("{:5} {name:36} v{} msg {:x} uid {} hidden {} picture {} '{}'", i.answers(), i.version, i.callback, i.uid, i.hidden, i.image.is_some(), i.tip);
                if !i.answers() || std::env::var_os("SMOOTHLY_MENUS").is_none() {
                    continue;
                }
                let pid = owner_pid(&i);
                let mut family = if crate::wins::is_shell(pid) { vec![] } else { crate::stats::children(pid) };
                family.push(pid);
                let before = crate::wins::popups(&family);
                click(&i, Click::Right, 1500, 900, RECT { left: 1490, top: 890, right: 1510, bottom: 910 });
                let since = std::time::Instant::now();
                let new = loop {
                    let new: Vec<isize> = crate::wins::popups(&family).into_iter().filter(|h| !before.contains(h)).collect();
                    if !new.is_empty() || since.elapsed().as_secs() >= 3 {
                        break new;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(30));
                };
                println!("      menu {:?} after {} ms", new, since.elapsed().as_millis());
                for h in new {
                    unsafe {
                        let _ = PostMessageW(Some(hwnd(h)), WM_KEYDOWN, WPARAM(27), LPARAM(0));
                        let _ = PostMessageW(Some(hwnd(h)), WM_KEYUP, WPARAM(27), LPARAM(0));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
        }
    }
    fn wire(what: u32, uid: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, 0x3475_3423);
        put(4, what);
        put(8 + 4, 0xFFFF_FF00);
        put(8 + 8, uid);
        put(8 + 12, flags);
        put(8 + 16, 1234);
        for (i, u) in tip.encode_utf16().enumerate() {
            b[8 + 24 + i * 2..][..2].copy_from_slice(&u.to_le_bytes());
        }
        b
    }
    #[test]
    fn life_of_an_icon() {
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, b: Vec<u8>| apply(l, &parse(&b).unwrap(), |_| None, drop);
        assert_eq!(go(&mut l, wire(MODIFY, 7, 5, "x")), None, "changing an unknown icon fails");
        assert_eq!(go(&mut l, wire(ADD, 7, 5, "Zażółć")), Some(true));
        assert_eq!((l[0].tip.as_str(), l[0].hwnd, l[0].callback), ("Zażółć", -256, 1234));
        assert_eq!(go(&mut l, wire(MODIFY, 7, 4, "Zażółć")), Some(false), "same tip, nothing to redraw");
        let mut version = wire(SETVERSION, 7, 0, "");
        version[8 + 800] = 4;
        assert_eq!(go(&mut l, version.clone()), Some(true), "clicks are sent differently now");
        assert_eq!((l[0].version, go(&mut l, version)), (4, Some(false)));
        assert_eq!(go(&mut l, wire(DELETE, 7, 0, "")), Some(true));
        assert!(l.is_empty());
    }
    /// Its program was there before us, and only ever changes it.
    #[test]
    fn a_change_that_says_everything_brings_the_icon() {
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, flags| adopt(l, &parse(&wire(MODIFY, 7, flags, "x")).unwrap(), |_| None);
        assert!(!go(&mut l, NIF_TIP.0 | NIF_MESSAGE.0), "no picture");
        assert!(!go(&mut l, NIF_TIP.0 | NIF_ICON.0), "nobody to tell about clicks");
        assert!(l.is_empty());
        assert!(go(&mut l, 7));
        assert_eq!((l[0].uid, l[0].callback, l[0].tip.as_str()), (7, 1234, "x"));
        assert_eq!(apply(&mut l, &parse(&wire(ADD, 7, 7, "x")).unwrap(), |_| None, drop), Some(false), "added properly later, it stays one icon");
    }
    #[test]
    fn a_click_is_told_in_the_way_that_was_asked_for() {
        let icon = |version| Icon { uid: 7, version, ..Default::default() };
        assert_eq!(wording(&icon(3), NIN_BALLOONUSERCLICK, 5, 6), (WPARAM(7), LPARAM(0x405)));
        assert_eq!(wording(&icon(4), NIN_BALLOONUSERCLICK, 5, -1), (WPARAM(0xFFFF_0005), LPARAM(0x7_0405)));
    }
    /// As Proton VPN does it: the window comes with the icon and is left out afterwards.
    #[test]
    fn an_icon_named_by_guid_keeps_its_window() {
        let named = |what: u32, window: u32, state: u32| {
            let mut b = wire(what, 0, NIF_GUID.0 | NIF_STATE.0, "");
            let mut put = |at: usize, v: u32| b[8 + at..][..4].copy_from_slice(&v.to_le_bytes());
            put(4, window);
            put(280, state);
            put(284, NIS_HIDDEN.0);
            put(936, 0x5048_7227);
            b
        };
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, b: Vec<u8>| apply(l, &parse(&b).unwrap(), |_| None, drop);
        assert_eq!(go(&mut l, named(ADD, 67296, NIS_HIDDEN.0)), Some(true));
        let key = l[0].pin_key.clone();
        assert_eq!(go(&mut l, named(MODIFY, 0, 0)), Some(true), "it comes out of hiding");
        assert_eq!((l.len(), l[0].hwnd, l[0].hidden), (1, 67296, false));
        go(&mut l, named(DELETE, 67296, 0));
        go(&mut l, named(ADD, 72951, 0));
        assert_eq!(l[0].pin_key, key);
    }
    #[test]
    fn an_icon_by_number_leaves_the_one_by_guid_alone() {
        let mut l = vec![];
        let go = |l: &mut Vec<Icon>, what: u32, guid: u128, tip: &str| {
            let flags = NIF_TIP.0 | if guid != 0 { NIF_GUID.0 } else { 0 };
            apply(l, &Request { guid, ..parse(&wire(what, 7, flags, tip)).unwrap() }, |_| None, drop)
        };
        go(&mut l, ADD, 5, "Named");
        go(&mut l, MODIFY, 0, "Renamed");
        assert_eq!((l.len(), l[0].tip.as_str()), (1, "Renamed"), "it left out the GUID");
        go(&mut l, ADD, 0, "Numbered");
        assert_eq!(l.len(), 2);
        go(&mut l, DELETE, 0, "");
        assert_eq!((l.len(), l[0].tip.as_str()), (1, "Renamed"));
    }
    #[test]
    fn ask_once_for_an_icon_that_went_to_explorer() {
        let mut restart = Restart { bar: 10, ..Default::default() };
        let owner = |h| if h == 42 { 7 } else { 0 };
        let icon = Icon { hwnd: 42, guid: 123, image: Some(Pixels { w: 1, h: 1, bgra: vec![0; 4] }.into()), ..Default::default() };
        let mut list = vec![icon.clone()];
        let mut delete = parse(&wire(DELETE, 0, NIF_GUID.0, "")).unwrap();
        delete.hwnd = 0;
        delete.guid = 123;
        // The old bar is gone, but we haven't had a timer tick yet.
        assert_eq!(apply(&mut list, &delete, |_| None, |i| restart.remember(&i, owner)), Some(true));
        assert!(list.is_empty());
        assert_eq!(restart.removed.len(), 1);
        assert!(restart.tick(0, true, &list, owner).is_empty());
        assert!(restart.tick(0, true, &list, owner).is_empty());
        assert!(restart.tick(11, false, &list, owner).is_empty());
        restart.remember(&Icon { guid: 456, ..icon }, owner);
        assert!(restart.tick(12, false, &list, owner).is_empty());
        assert!(restart.tick(12, true, &list, owner).is_empty());
        assert_eq!(restart.tick(12, true, &list, owner), [42], "one message even for two icons");
        assert!(restart.tick(12, true, &list, owner).is_empty());
    }
    #[test]
    fn ask_again_only_who_has_no_icon() {
        // Two windows each of a program whose icon came and one whose icon did not, and one of our own.
        let owner = |h| match h {
            1 | 2 => 7,
            3 | 4 => 8,
            _ => std::process::id(),
        };
        let icon = Icon { hwnd: 2, ..Default::default() };
        assert_eq!(without_icon(1..=5, &[icon], owner), [3, 4]);
        assert_eq!(without_icon(1..=5, &[], owner), [1, 2, 3, 4]);
    }
    #[test]
    fn nobody_is_asked_for_an_icon_forever() {
        let mut asked = Asked::default();
        let owner = |h| h as u32 + 1_000_000;
        for _ in 0..TRIES {
            assert_eq!(asked.missing(vec![1, 2], &[], owner), [1, 2]);
        }
        assert!(asked.missing(vec![1, 2], &[], owner).is_empty());
        assert_eq!(asked.missing(vec![2, 3], &[], owner), [3], "a program that has just started");
        assert_eq!(asked.missing(vec![1, 2], &[], owner), [1], "another window by the same name");
    }
    #[test]
    fn skip_normal_deletes_returned_icons_and_reused_windows() {
        let mut restart = Restart { bar: 10, ..Default::default() };
        let icon = Icon { hwnd: 42, guid: 123, image: Some(Pixels { w: 1, h: 1, bgra: vec![0; 4] }.into()), ..Default::default() };
        restart.remember(&icon, |_| 7);
        assert!(restart.removed.is_empty(), "old taskbar still alive");
        let owner = |h| if h == 10 { 0 } else { 7 };
        restart.remember(&icon, owner);
        restart.remember(&Icon { hwnd: 43, guid: 0, ..icon.clone() }, owner);
        assert_eq!(restart.removed.len(), 2);
        let list = [Icon { hwnd: 44, ..icon }];
        for _ in 0..3 {
            assert!(restart.tick(11, true, &list, |h| if h == 43 { 8 } else { 7 }).is_empty());
        }
        assert!(restart.removed.is_empty());
    }
    #[test]
    fn a_program_learns_where_its_icon_was_clicked() {
        let ask = |what: u32, window: u32, uid: u32, guid: u128| {
            let mut b: Vec<u8> = [0x3475_3423, what, 40, 0, window, uid].iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
            b.extend(guid.to_le_bytes());
            b
        };
        // On a screen to the left of the main one.
        let mut i = Located { hwnd: -256, uid: 7, guid: 0, place: RECT { left: -300, top: 1030, right: -268, bottom: 1062 } };
        let pair = |v: Option<isize>| v.map(|v| (v as i16, (v >> 16) as i16));
        assert_eq!(pair(whereabouts(&ask(1, 0xFFFF_FF00, 7, 0), &i)), Some((-300, 1030)));
        assert_eq!(pair(whereabouts(&ask(2, 0xFFFF_FF00, 7, 0), &i)), Some((32, 32)), "the size and not the other corner");
        assert_eq!(whereabouts(&ask(1, 0xFFFF_FF00, 8, 0), &i), None, "another icon");
        assert_eq!(whereabouts(&ask(1, 0, 0, 5), &i), None);
        i.guid = 5;
        assert_eq!(pair(whereabouts(&ask(1, 0, 0, 5), &i)), Some((-300, 1030)));
        assert_eq!(whereabouts(&ask(1, 0, 0, 5)[..30], &i), None);
        assert_eq!(whereabouts(&[], &i), None);
    }
    #[test]
    fn a_blinking_icon_keeps_its_place() {
        let mut l = vec![];
        let mut go = |what, hicon| {
            let r = Request { hicon, ..parse(&wire(what, 7, NIF_ICON.0, "")).unwrap() };
            apply(&mut l, &r, |i| (i != 0).then(|| Pixels { w: 1, h: 1, bgra: vec![255; 4] }), drop);
            (l[0].available(), l[0].image.as_ref().map(|p| p.bgra[0]))
        };
        assert_eq!(go(ADD, 0), (false, None));
        assert_eq!(go(MODIFY, 1), (true, Some(255)));
        assert_eq!(go(MODIFY, 0), (true, Some(0)));
        assert_eq!(go(MODIFY, 1), (true, Some(255)));
    }
    #[test]
    fn an_icon_hears_of_the_pointer() {
        const CALLBACK: u32 = WM_APP + 8;
        thread_local!(static GOT: RefCell<Vec<(usize, isize)>> = const { RefCell::new(vec![]) });
        unsafe extern "system" fn hear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == CALLBACK {
                GOT.with_borrow_mut(|v| v.push((w.0, l.0 & 0xFFFF)));
            }
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let h = unsafe {
            let wc = WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: w!("SmoothlyTrayTest"), ..Default::default() };
            RegisterClassW(&wc);
            CreateWindowExW(Default::default(), wc.lpszClassName, None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap()
        };
        let mut i = Icon { hwnd: id(h), callback: CALLBACK, uid: 3, version: 4, ..Default::default() };
        let mut hover = Hover::default();
        let place = RECT { left: -40, ..Default::default() };
        hover.to(&i, -30, 20, place);
        assert_eq!(HOVERED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|l| l.place), Some(place));
        i.tip = "new".into();
        hover.to(&i, -30, 20, place);
        hover.rest();
        hover.rest();
        hover.end();
        hover.end();
        assert!(HOVERED.lock().unwrap_or_else(|e| e.into_inner()).is_none());
        i.version = 0;
        hover.to(&i, 5, 6, place);
        hover.rest();
        hover.end();
        let _ = unsafe { DestroyWindow(h) };
        let got = GOT.take();
        assert_eq!(got[0], (0x0014_FFE2, WM_MOUSEMOVE as isize));
        let said: Vec<u32> = got.iter().map(|g| g.1 as u32).collect();
        assert_eq!(said, [WM_MOUSEMOVE, WM_MOUSEHOVER, NIN_POPUPOPEN, WM_MOUSELEAVE, NIN_POPUPCLOSE, WM_MOUSEMOVE, WM_MOUSEHOVER, WM_MOUSELEAVE]);
        assert_eq!(got[5].0, 3);
    }
    #[test]
    fn rubbish_is_refused() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[1; 40]), None);
        assert!(parse(&wire(ADD, 1, 0, "a")[..40]).is_some_and(|r| r.tip.is_empty()));
    }
    #[test]
    fn appbar_wire_layout_matches_windows() {
        assert_eq!(size_of::<AppBarDataV2>(), 40);
        assert_eq!(size_of::<AppBarMsg>(), 64);
        assert_eq!(std::mem::offset_of!(AppBarDataV2, rect), 16);
        assert_eq!(std::mem::offset_of!(AppBarMsg, message), 40);
        assert_eq!(std::mem::offset_of!(AppBarMsg, shared), 48);
        assert_eq!(std::mem::offset_of!(AppBarMsg, source_pid), 56);
        let mut msg =
            AppBarMsg { data: AppBarDataV2 { size: 40, hwnd: 1, callback: 0, edge: 3, rect: RECT::default(), param: 0 }, message: ABM_SETPOS, _pad0: 0, shared: 0x1234, source_pid: 42, _pad1: 0 };
        assert!(appbar_needs_remarshal(64, &msg));
        assert!(!appbar_needs_remarshal(32, &msg));
        msg.shared = 0;
        assert!(!appbar_needs_remarshal(64, &msg));
        msg.shared = 0x1234;
        msg.data.size = 48;
        assert!(!appbar_needs_remarshal(64, &msg));
    }
}
