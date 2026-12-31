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
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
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

/// Windows has the ones it opens, maximises or snaps fly to where they go, and nobody can fly along. The corners come when
/// one has arrived.
const FLIGHT: Duration = Duration::from_millis(230);
const OPEN: Duration = Duration::from_millis(180);
/// All windows are looked at no more often than this, except for what the user has just done.
const PAUSE: Duration = Duration::from_millis(12);
/// Not everything is told, least of all by programs with more rights than ours.
const LOOK: Duration = Duration::from_millis(1000);
/// So often it may go wrong before it is given up.
const WRONGS: u32 = 5;

#[derive(Clone, Copy, PartialEq)]
enum News {
    /// Something is there, gone, or in another order.
    Around,
    /// Another one is in front.
    Front,
    Moved(isize),
    Gone(isize),
    /// The user has taken hold of a window, or let go.
    Held(isize, bool),
}
/// Ours over the window of somebody else, as far as it takes to have it follow.
#[derive(Clone, Copy)]
struct Follow {
    win: isize,
    /// From the other one to ours, and how large the other one was.
    off: (i32, i32),
    size: (i32, i32),
}
thread_local! {
    static FOLLOWS: RefCell<HashMap<isize, Follow>> = RefCell::new(HashMap::new());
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
    match ev {
        EVENT_OBJECT_LOCATIONCHANGE => follow(h, false),
        EVENT_SYSTEM_FOREGROUND => follow(h, true),
        EVENT_OBJECT_REORDER => follow(unsafe { GetForegroundWindow() }, true),
        _ => {}
    }
    let what = match ev {
        EVENT_OBJECT_LOCATIONCHANGE => News::Moved(id(h)),
        EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_CLOAKED | EVENT_SYSTEM_MINIMIZESTART => News::Gone(id(h)),
        EVENT_SYSTEM_MOVESIZESTART => News::Held(id(h), true),
        EVENT_SYSTEM_MOVESIZEEND => News::Held(id(h), false),
        EVENT_SYSTEM_FOREGROUND => News::Front,
        _ => News::Around,
    };
    NEWS.with_borrow_mut(|n| {
        if !n.contains(&what) {
            n.push(what);
        }
    });
}

/// Go along with a window that has moved, or that has come to the front. It is done here, before anything is worked out: the
/// screen is drawn at any moment, and until then ours is seen where the other one no longer is.
fn follow(h: HWND, order: bool) {
    let Some(f) = FOLLOWS.with_borrow(|f| f.get(&id(h)).copied()) else { return };
    unsafe {
        let mut r = RECT::default();
        if order {
            above(hwnd(f.win), h, None);
        } else if GetWindowRect(h, &mut r).is_ok() && (r.right - r.left, r.bottom - r.top) == f.size {
            let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW | SWP_NOSENDCHANGING | SWP_NOZORDER | SWP_NOSIZE;
            let _ = SetWindowPos(hwnd(f.win), None, r.left + f.off.0, r.top + f.off.1, 0, 0, flags);
        }
    }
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

/// One window of somebody else, and ours over it. It stays for as long as the other one is there, and goes wherever that
/// goes.
struct Cover {
    win: isize,
    cut: Cut,
    pose: Pose,
    seen: bool,
    /// Not before then, as the other one is still flying.
    from: Instant,
}
impl Cover {
    fn hide(&mut self) {
        if std::mem::take(&mut self.seen) {
            let _ = unsafe { ShowWindow(hwnd(self.win), SW_HIDE) };
        }
    }
}
impl Drop for Cover {
    fn drop(&mut self) {
        FOLLOWS.with_borrow_mut(|f| f.retain(|_, f| f.win != self.win));
        let _ = unsafe { DestroyWindow(hwnd(self.win)) };
    }
}

fn run() {
    THREAD.store(unsafe { GetCurrentThreadId() }, Relaxed);
    // It has next to nothing to do, but that at once: a corner that comes too late is seen.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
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
    let mut w = Work { kit: Kit::new()?, style, covers: HashMap::new(), threads: HashMap::new(), seen: vec![], held: None, looked: None, known: vec![] };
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
        let mut again = false;
        if !news.is_empty() {
            let (all, one) = w.hear(&news);
            again = one;
            if all {
                due = due.min(w.looked.map_or(now, |l| now.max(l + PAUSE)));
            }
            if news.contains(&News::Front) {
                due = now;
            }
        }
        if now >= look {
            look = now + LOOK;
            if !w.kit.valid() {
                return Err(DXGI_ERROR_DEVICE_REMOVED.into());
            }
            // Whoever lets go is not always heard.
            if w.held.is_some() && unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } >= 0 {
                w.held = None;
                due = now;
            }
            if wins::lying() != w.seen {
                due = now;
            }
        }
        if now >= due {
            w.look();
            again = true;
            due = now + Duration::from_secs(3600);
        }
        if again {
            if let Some(next) = w.arrange(now)? {
                due = due.min(next);
            }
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
    /// What there is, from the front to the back.
    seen: Vec<Lying>,
    /// The window the user has hold of. Nothing can go along with it without being late at times, so it has the corners
    /// that Windows gives it, and they open again when it is let go.
    held: Option<isize>,
    looked: Option<Instant>,
    /// Those that were there the last time but one.
    known: Vec<isize>,
}
impl Work {
    /// Take in what has happened. Says whether all windows have to be looked at, and whether anything known has changed.
    fn hear(&mut self, news: &[News]) -> (bool, bool) {
        let (mut all, mut one) = (false, false);
        for n in news {
            match n {
                News::Around | News::Front => all = true,
                News::Held(h, on) => {
                    // At once: it is about to move.
                    if let Some(c) = self.covers.get_mut(h).filter(|_| *on) {
                        c.hide();
                    }
                    self.held = on.then_some(*h);
                    all = true;
                }
                News::Gone(h) => {
                    if let Some(c) = self.covers.get_mut(h) {
                        c.hide();
                    }
                    all |= self.seen.iter().any(|w| w.hwnd == *h);
                }
                News::Moved(h) => {
                    let Some(w) = self.seen.iter_mut().find(|w| w.hwnd == *h) else { continue };
                    match wins::lying_one(*h) {
                        Some(now) if now == *w => {}
                        Some(now) => {
                            *w = now;
                            one = true;
                        }
                        None => all = true,
                    }
                }
            }
        }
        (all, one)
    }
    fn look(&mut self) {
        let first = self.looked.is_none();
        let all = wins::lying();
        self.looked = Some(Instant::now());
        self.covers.retain(|h, _| all.iter().any(|w| w.hwnd == *h && w.plain));
        self.listen(&all);
        // Those that were there before stand where they are.
        self.known = if first { all.iter().map(|w| w.hwnd).collect() } else { self.seen.iter().map(|w| w.hwnd).collect() };
        self.seen = all;
    }
    /// Have all corners be where they belong now. Comes back with when to do that again.
    fn arrange(&mut self, now: Instant) -> Result<Option<Instant>> {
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
        let panes: Vec<Pane> = self.seen.iter().map(pane).collect();
        let desktop = wins::desktop().and_then(|d| Some((d, wins::whole(d)?)));
        let mut next: Option<Instant> = None;
        let (mut gone, mut lost, mut come) = (vec![], vec![], vec![]);
        for (i, w) in self.seen.iter().enumerate() {
            let Some(shape) = panes[i].shape else { continue };
            let is = pose(w);
            if !self.covers.contains_key(&w.hwnd) {
                let win = window()?;
                let cut = self.kit.cut(win).inspect_err(|_| drop(unsafe { DestroyWindow(hwnd(win)) }))?;
                let from = if self.known.contains(&w.hwnd) { now } else { now + FLIGHT };
                self.covers.insert(w.hwnd, Cover { win, cut, pose: is, seen: false, from });
            }
            let Some(c) = self.covers.get_mut(&w.hwnd) else { continue };
            let held = self.held == Some(w.hwnd);
            let changed = std::mem::replace(&mut c.pose, is) != is;
            let least = 8.0 * scale(w) / style.size;
            if held {
                c.from = now;
                c.hide();
                continue;
            }
            if changed {
                c.from = now + FLIGHT;
                c.hide();
            }
            if now < c.from {
                next = Some(next.map_or(c.from, |n| n.min(c.from)));
            }
            let k = scale(w);
            let outer = frames::grown(w.at, shape.ring);
            // First of all, as this is what is seen when it is late.
            if c.seen {
                put(c, w, outer);
            }
            let here = |r: Rect| rect(r.x - outer.x, r.y - outer.y, r.w, r.h);
            let picture = |id: isize, at: Rect, corners| {
                // The edges nobody sees belong to the picture as well.
                Picture { id, whole: here(wins::whole(id).unwrap_or(at)), at: here(at), corners }
            };
            let corners = frames::patches(&panes, i)
                .into_iter()
                .map(|p| {
                    let back = desktop.filter(|_| p.desktop).map(|(id, at)| picture(id, at, [0.0; 4]));
                    let behind = p.behind.iter().rev().map(|b| picture(b.id, b.at, b.corners));
                    let own = picture(w.hwnd, w.at, shape.corners);
                    Corner { which: p.corner, at: here(p.at), pictures: back.into_iter().chain(behind).chain([own]).collect() }
                })
                .collect();
            let line = if w.hwnd == front { style.front } else { style.line }.filter(|_| is != Pose::Full);
            let ink = Ink {
                ring: shape.ring,
                glass: style.glass,
                line,
                stroke: k.round().max(1.0),
                border: if w.maximised { 0.0 } else { w.border as f32 },
                shadow: (!w.maximised).then_some(Shadow { scale: k / style.size, dark: w.dark, front: w.hwnd == front }),
            };
            match c.cut.draw(&self.kit, Drawing { at: here(w.at), radii: shape.corners, corners, ink }) {
                Ok(old) => gone.extend(old),
                // Windows come to an end at any time, also while they are being looked at.
                Err(_) => {
                    lost.push(w.hwnd);
                    continue;
                }
            }
            if !c.seen && now >= c.from {
                c.cut.open(&self.kit, least, OPEN)?;
                come.push(i);
            }
        }
        self.kit.commit()?;
        corners::drop_all(&gone);
        for i in come {
            let (w, ring) = (&self.seen[i], panes[i].shape.map_or(0.0, |s| s.ring));
            if let Some(c) = self.covers.get_mut(&w.hwnd) {
                c.seen = true;
                put(c, w, frames::grown(w.at, ring));
            }
        }
        if !lost.is_empty() {
            lost.iter().for_each(|h| drop(self.covers.remove(h)));
            if !self.kit.valid() {
                return Err(DXGI_ERROR_DEVICE_REMOVED.into());
            }
            next = Some(now + FLIGHT);
        }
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
    if let Some(r) = wins::whole(w.hwnd) {
        let f = Follow { win: c.win, off: ((at.x - r.x) as i32, (at.y - r.y) as i32), size: (r.w as i32, r.h as i32) };
        FOLLOWS.with_borrow_mut(|all| all.insert(w.hwnd, f));
    }
    // It may have gone along already, so where it was put last says nothing.
    let here = wins::whole(c.win) == Some(at) && unsafe { IsWindowVisible(hwnd(c.win)) }.as_bool();
    above(hwnd(c.win), hwnd(w.hwnd), (!here).then_some(at));
}
/// Put ours directly over the other one, and there if it is not yet.
fn above(own: HWND, other: HWND, at: Option<Rect>) {
    unsafe {
        let top = |h: HWND| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        let next = GetWindow(other, GW_HWNDPREV).ok().filter(|h| !h.is_invalid());
        let there = next == Some(own);
        if there && at.is_none() {
            return;
        }
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW | SWP_NOSENDCHANGING;
        if there {
            flags |= SWP_NOZORDER;
        }
        let at = match at {
            Some(at) => {
                flags |= SWP_SHOWWINDOW;
                at
            }
            None => {
                flags |= SWP_NOMOVE | SWP_NOSIZE;
                Rect::default()
            }
        };
        if !there && top(own) != top(other) {
            let _ = SetWindowPos(own, Some(if top(other) { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
        // Behind the one that is over the other one. To be the first of all is not granted to a program that is not in front.
        let _ = SetWindowPos(own, Some(next.unwrap_or(HWND_TOP)), at.x as i32, at.y as i32, at.w as i32, at.h as i32, flags);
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
