//! The windows of all apps with the corners of the bar. Nothing is changed in any of them: over each lies a window of ours
//! that lets everything through, and paints what is seen where the corners were. All of it happens on a thread of its own,
//! so nothing here can hold up the bar.
use smoothly_compose::corners::{self, Corner, Cut, Drawing, Ink, Kit, Picture, Shadow};
use smoothly_core::color::Color;
use smoothly_core::frames::{self, Pane, Pose};
use smoothly_core::{rect, Rect};
use smoothly_platform::util::{hwnd, id, monitors, note, shield, thread};
use smoothly_platform::wins::{self, Lying};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How the windows are to look, in units of the design.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub radius: f32,
    /// How large everything is, beside the scale of the screen.
    pub size: f32,
    pub ring: f32,
    pub glass: Color,
    pub line: Option<Color>,
    /// That of the one in front.
    pub front: Option<Color>,
    /// One that is maximised has room on all sides.
    pub float: bool,
}

static WANTED: Mutex<Option<Style>> = Mutex::new(None);
/// The thread, while there is one.
static THREAD: AtomicU32 = AtomicU32::new(0);

/// Have them look like that, or leave them alone.
pub fn set(style: Option<Style>) {
    let mut wanted = WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    if *wanted == style {
        return;
    }
    *wanted = style;
    match THREAD.load(Relaxed) {
        0 if style.is_some() && Kit::can() => {
            // Until it is there itself.
            THREAD.store(u32::MAX, Relaxed);
            thread("frames", run);
        }
        0 | u32::MAX => {}
        t => {
            let _ = unsafe { PostThreadMessageW(t, WM_NULL, WPARAM(0), LPARAM(0)) };
        }
    }
}
fn wanted() -> Option<Style> {
    *WANTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// So long after the last change around it everything is looked at again.
const SOON: Duration = Duration::from_millis(16);
/// A window that moves is left alone until it has been still for so long.
const STILL: Duration = Duration::from_millis(90);
/// One that has another size is still being moved there by Windows.
const GROWN: Duration = Duration::from_millis(260);
const COME: Duration = Duration::from_millis(140);
/// Not everything is told, least of all by programs with more rights than ours.
const LOOK: Duration = Duration::from_millis(1000);
/// So often it may go wrong before it is given up.
const WRONGS: u32 = 5;

#[derive(Clone, Copy, PartialEq)]
enum News {
    /// Something is somewhere else, or no longer there.
    Around,
    Moved(isize),
    Gone(isize),
    /// Somebody has taken hold of it, or let go.
    Held(isize, bool),
}
thread_local! {
    static NEWS: RefCell<Vec<News>> = const { RefCell::new(vec![]) };
}

unsafe extern "system" fn hook(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    // The order of the windows is told by the desktop, about its own children.
    let order = ev == EVENT_OBJECT_REORDER;
    if h.is_invalid() || child != 0 || obj != OBJID_WINDOW.0 && !(order && obj == OBJID_CLIENT.0) {
        return;
    }
    let desktop = unsafe { GetDesktopWindow() };
    if order && h != desktop || !order && ev != EVENT_OBJECT_DESTROY && unsafe { GetAncestor(h, GA_ROOT) } != h {
        return;
    }
    let what = match ev {
        EVENT_OBJECT_LOCATIONCHANGE => News::Moved(id(h)),
        EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_CLOAKED | EVENT_SYSTEM_MINIMIZESTART => News::Gone(id(h)),
        EVENT_SYSTEM_MOVESIZESTART => News::Held(id(h), true),
        EVENT_SYSTEM_MOVESIZEEND => News::Held(id(h), false),
        _ => News::Around,
    };
    NEWS.with_borrow_mut(|n| {
        if !n.contains(&what) {
            n.push(what);
        }
    });
}

struct Hooks(Vec<HWINEVENTHOOK>);
impl Hooks {
    fn new(events: &[(u32, u32)], thread: u32) -> Hooks {
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        Hooks(events.iter().map(|(a, b)| unsafe { SetWinEventHook(*a, *b, None, Some(hook), 0, thread, flags) }).filter(|h| !h.is_invalid()).collect())
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        for h in &self.0 {
            let _ = unsafe { UnhookWinEvent(*h) };
        }
    }
}

/// One window of somebody else, and ours over it.
struct Cover {
    win: isize,
    cut: Cut,
    /// Where the other one was when this was drawn.
    at: Rect,
    placed: Rect,
    seen: bool,
    /// Not before then, as it is still on its way.
    from: Instant,
    held: bool,
}
impl Drop for Cover {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(hwnd(self.win)) };
    }
}

fn run() {
    THREAD.store(unsafe { GetCurrentThreadId() }, Relaxed);
    // From here on there is a queue for what is posted.
    let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE) };
    let mut wrongs = 0;
    while let Some(style) = wanted() {
        let done = shield(Err(Error::from(E_UNEXPECTED)), || work(style));
        if let Err(e) = done {
            wrongs += 1;
            note("frames.txt", &e.to_string());
            if wrongs >= WRONGS {
                break;
            }
            // The graphics card may be on its way back.
            std::thread::sleep(Duration::from_secs(u64::from(wrongs)));
        }
    }
    let wanted = WANTED.lock().unwrap_or_else(PoisonError::into_inner);
    THREAD.store(0, Relaxed);
    // Asked for again in the meantime. After too many mistakes it stays off until the settings change.
    if wanted.is_some() && wrongs < WRONGS {
        THREAD.store(u32::MAX, Relaxed);
        thread("frames", run);
    }
}

/// Until nobody wants it any more, or something is wrong with the graphics.
fn work(style: Style) -> Result<()> {
    let mut w = Work { kit: Kit::new()?, style, covers: HashMap::new(), threads: HashMap::new(), seen: vec![] };
    let _hooks = Hooks::new(
        &[
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_REORDER),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ],
        0,
    );
    let mut due = Instant::now();
    let mut look = Instant::now() + LOOK;
    let mut m = MSG::default();
    loop {
        let now = Instant::now();
        let wait = due.min(look).saturating_duration_since(now).as_millis() as u32;
        unsafe {
            MsgWaitForMultipleObjectsEx(None, wait + 1, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        match wanted() {
            None => return Ok(()),
            Some(s) if s != w.style => {
                w.style = s;
                due = Instant::now();
            }
            _ => {}
        }
        let now = Instant::now();
        let news = NEWS.with_borrow_mut(std::mem::take);
        if !news.is_empty() && w.hear(&news, now)? {
            due = due.min(now + SOON);
        }
        if now >= look {
            look = now + LOOK;
            if !w.kit.valid() {
                return Err(DXGI_ERROR_DEVICE_REMOVED.into());
            }
            // Whoever lets go is not always heard.
            if unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } >= 0 && w.covers.values().any(|c| c.held) {
                w.covers.values_mut().for_each(|c| c.held = false);
                due = now;
            }
            if wins::lying() != w.seen {
                due = now;
            }
        }
        if now >= due {
            due = w.sync(now)?.unwrap_or(now + Duration::from_secs(3600));
        }
    }
}
const DXGI_ERROR_DEVICE_REMOVED: HRESULT = HRESULT(0x887A_0005_u32 as i32);

struct Work {
    kit: Kit,
    style: Style,
    covers: HashMap<isize, Cover>,
    /// Places are told for everything that moves, so only the threads are listened to that have a window here.
    threads: HashMap<u32, Hooks>,
    seen: Vec<Lying>,
}
impl Work {
    /// Whether anything has to be looked at again.
    fn hear(&mut self, news: &[News], now: Instant) -> Result<bool> {
        let (mut again, mut hidden) = (false, false);
        for n in news {
            let of = match n {
                News::Around => None,
                News::Moved(h) | News::Gone(h) | News::Held(h, _) => Some(*h),
            };
            let Some(c) = of.and_then(|h| self.covers.get_mut(&h)) else {
                // What moves without being cut may still be seen behind one that is.
                again |= !matches!(n, News::Moved(h) | News::Gone(h) if !self.seen.iter().any(|w| w.hwnd == *h));
                continue;
            };
            let mut hide = false;
            match n {
                News::Moved(h) => {
                    let Some(at) = wins::place(*h) else { continue };
                    if at == c.at {
                        continue;
                    }
                    let grown = (at.w, at.h) != (c.at.w, c.at.h) && !c.held;
                    c.from = c.from.max(now + if grown { GROWN } else { STILL });
                    c.at = at;
                    hide = true;
                }
                News::Gone(_) => (c.from, hide) = (now + GROWN, true),
                News::Held(_, on) => c.held = *on,
                News::Around => {}
            }
            again = true;
            if hide && c.seen {
                c.seen = false;
                c.cut.show(&self.kit, false, Duration::ZERO)?;
                hidden = true;
            }
        }
        if hidden {
            self.kit.commit()?;
        }
        Ok(again)
    }
    /// Make everything as it should be now. Comes back with when to look again.
    fn sync(&mut self, now: Instant) -> Result<Option<Instant>> {
        let all = wins::lying();
        let style = self.style;
        let screens = monitors();
        let front = id(unsafe { GetForegroundWindow() });
        let scale = |w: &Lying| screens.iter().find(|m| m.id == w.monitor).map_or(1.0, |m| m.scale) * style.size;
        let pose = |w: &Lying| match (w.maximised, w.arranged) {
            (true, _) if style.float => Pose::Floating,
            (true, _) => Pose::Full,
            (_, true) => Pose::Tiled,
            _ => Pose::Free,
        };
        let pane = |w: &Lying| {
            let k = scale(w);
            let shape = w.plain.then(|| frames::shape(w.at, pose(w), style.radius * k, (style.ring * k).round(), (8.0 * k / style.size).round()));
            Pane { id: w.hwnd, at: w.at, shape }
        };
        let panes: Vec<Pane> = all.iter().map(pane).collect();
        self.covers.retain(|h, _| all.iter().any(|w| w.hwnd == *h && w.plain));
        self.listen(&all);
        let desktop = wins::desktop().and_then(|d| Some((d, wins::whole(d)?)));
        let mut next: Option<Instant> = None;
        let mut gone = vec![];
        for (i, w) in all.iter().enumerate() {
            let Some(shape) = panes[i].shape else { continue };
            let patches = frames::patches(&panes, i);
            if patches.is_empty() && shape.ring == 0.0 {
                self.covers.remove(&w.hwnd);
                continue;
            }
            if !self.covers.contains_key(&w.hwnd) {
                let win = window()?;
                let cut = self.kit.cut(win).inspect_err(|_| drop(unsafe { DestroyWindow(hwnd(win)) }))?;
                // One that was there before does not have to wait.
                let from = if self.seen.iter().any(|s| s.hwnd == w.hwnd) || self.seen.is_empty() { now } else { now + GROWN };
                self.covers.insert(w.hwnd, Cover { win, cut, at: w.at, placed: Rect::default(), seen: false, from, held: false });
            }
            let Some(c) = self.covers.get_mut(&w.hwnd) else { continue };
            if c.at != w.at {
                c.at = w.at;
                c.from = c.from.max(now + STILL);
            }
            if c.held || now < c.from {
                if c.seen {
                    c.seen = false;
                    c.cut.show(&self.kit, false, Duration::ZERO)?;
                }
                if !c.held {
                    next = Some(next.map_or(c.from, |n| n.min(c.from)));
                }
                continue;
            }
            let k = scale(w);
            let outer = frames::grown(w.at, shape.ring);
            let here = |r: Rect| rect(r.x - outer.x, r.y - outer.y, r.w, r.h);
            let picture = |id: isize, at: Rect, corners| {
                // The edges nobody sees belong to the picture as well.
                Picture { id, whole: here(wins::whole(id).unwrap_or(at)), at: here(at), corners }
            };
            let corners = patches
                .into_iter()
                .map(|p| {
                    let back = desktop.filter(|_| p.desktop).map(|(id, at)| picture(id, at, [0.0; 4]));
                    let behind = p.behind.iter().rev().map(|b| picture(b.id, b.at, b.corners));
                    let own = picture(w.hwnd, w.at, shape.corners);
                    Corner { which: p.corner, at: here(p.at), pictures: back.into_iter().chain(behind).chain([own]).collect() }
                })
                .collect();
            let full = pose(w) == Pose::Full;
            let line = if w.hwnd == front { style.front } else { style.line }.filter(|_| !full);
            let ink = Ink {
                ring: shape.ring,
                glass: style.glass,
                line,
                stroke: k.round().max(1.0),
                border: if w.maximised { 0.0 } else { w.border as f32 },
                shadow: (!w.maximised).then_some(Shadow { scale: k / style.size, dark: w.dark, front: w.hwnd == front }),
            };
            gone.extend(c.cut.draw(&self.kit, &Drawing { at: here(w.at), radii: shape.corners, corners, ink })?);
            put(c, w, outer);
            if !c.seen {
                c.seen = true;
                c.cut.show(&self.kit, true, COME)?;
            }
        }
        self.kit.commit()?;
        corners::drop_all(&gone);
        self.seen = all;
        Ok(next)
    }
    fn listen(&mut self, all: &[Lying]) {
        let of = |w: &Lying| unsafe { GetWindowThreadProcessId(hwnd(w.hwnd), None) };
        let now: HashSet<u32> = all.iter().map(of).filter(|t| *t != 0).collect();
        self.threads.retain(|t, _| now.contains(t));
        for t in now {
            self.threads.entry(t).or_insert_with(|| Hooks::new(&[(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE)], t));
        }
    }
}

/// Bring ours to where the other one is, directly over it.
fn put(c: &mut Cover, w: &Lying, at: Rect) {
    unsafe {
        let (own, other) = (hwnd(c.win), hwnd(w.hwnd));
        let above = GetWindow(other, GW_HWNDPREV).ok().filter(|h| !h.is_invalid());
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW | SWP_SHOWWINDOW | SWP_NOSENDCHANGING;
        let mut after = HWND_TOP;
        if above == Some(own) {
            flags |= SWP_NOZORDER;
            if c.placed == at {
                return;
            }
        } else {
            let top = |h: HWND| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            after = match above {
                Some(h) if top(h) == w.topmost => h,
                _ if w.topmost => HWND_TOPMOST,
                // What is above it is always in front, so this is the first of the others.
                _ => HWND_TOP,
            };
            if !w.topmost && top(own) {
                let _ = SetWindowPos(own, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        if SetWindowPos(own, Some(after), at.x as i32, at.y as i32, at.w as i32, at.h as i32, flags).is_ok() {
            c.placed = at;
        }
    }
}

const CLASS: PCWSTR = w!("SmoothlyFrame");
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
fn window() -> Result<isize> {
    thread_local!(static KNOWN: Cell<bool> = const { Cell::new(false) });
    unsafe {
        let hi = GetModuleHandleW(None)?;
        if !KNOWN.replace(true) {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, ..Default::default() });
        }
        let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let h = CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(hi.into()), None)?;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        let on = BOOL(1);
        let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, 4);
        Ok(id(h))
    }
}

/// `--frames <seconds> [thin|wide]`: only this, without a bar.
pub fn trial(seconds: u64, how: &str) {
    let ring = [("thin", 4.0), ("wide", 9.0)].into_iter().find(|r| r.0 == how).map_or(0.0, |r| r.1);
    let white = Color::WHITE;
    set(Some(Style { radius: 24.0, size: 1.0, ring, glass: Color::BLACK.alpha(0.45), line: Some(white.alpha(0.22)), front: Some(white.alpha(0.22)), float: false }));
    std::thread::sleep(Duration::from_secs(seconds));
    set(None);
    std::thread::sleep(Duration::from_millis(300));
}
