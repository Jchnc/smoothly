//! Which processes and windows belong to a player. Windows is asked for it, so it does not matter what a player is made with.
#![allow(non_snake_case)] // for `IApplicationResolver`, whose names are not ours
use crate::util::{hwnd, process_path, take};
use crate::{audio, tabs, util, wins};
use smoothly_core::tasks;
use smoothly_core::who::{self as core, Tie};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::*;
use windows::Win32::Foundation::{CloseHandle, LocalFree, FILETIME, HANDLE, HLOCAL, HWND};
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::CommandLineToArgvW;

const RESOLVER: GUID = GUID::from_u128(0x660b90c8_73a9_4b58_8cae_355b7f55341b);
/// What the taskbar of Windows itself asks which app something belongs to. It is not in the documentation, but has been
/// the same since Windows 8. Without it there are still the names of the programs.
#[interface("de25675a-72de-44b4-9373-05170450c140")]
unsafe trait IApplicationResolver: IUnknown {
    fn GetAppIDForShortcut(&self, item: *mut std::ffi::c_void, id: *mut PWSTR) -> HRESULT;
    fn GetAppIDForShortcutObject(&self, link: *mut std::ffi::c_void, item: *mut std::ffi::c_void, id: *mut PWSTR) -> HRESULT;
    fn GetAppIDForWindow(&self, window: HWND, id: *mut PWSTR, unpinnable: *mut i32, explicit: *mut i32, shortcut: *mut i32) -> HRESULT;
    fn GetAppIDForProcess(&self, process: u32, id: *mut PWSTR, unpinnable: *mut i32, explicit: *mut i32, shortcut: *mut i32) -> HRESULT;
}
#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(process: HANDLE, class: i32, into: *mut std::ffi::c_void, len: u32, needed: *mut u32) -> i32;
}

/// What is known of a process.
#[derive(Clone, Debug, Default)]
struct Known {
    exe: String,
    /// What Windows calls it.
    id: String,
    /// It chose that name itself, so it is an app and not a part of one.
    named: bool,
}
/// The processes of a moment.
pub struct People {
    resolver: Option<IApplicationResolver>,
    parents: HashMap<u32, u32>,
    known: RefCell<HashMap<u32, Known>>,
}
impl People {
    pub fn now() -> People {
        let mut parents = HashMap::new();
        unsafe {
            if let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
                let mut more = Process32FirstW(s, &mut e).is_ok();
                while more {
                    parents.insert(e.th32ProcessID, e.th32ParentProcessID);
                    more = Process32NextW(s, &mut e).is_ok();
                }
                let _ = CloseHandle(s);
            }
            People { resolver: CoCreateInstance(&RESOLVER, None, CLSCTX_INPROC_SERVER).ok(), parents, known: Default::default() }
        }
    }
    fn of_process(&self, pid: u32) -> Known {
        let ask = || {
            let (mut id, mut a, mut named, mut b) = (PWSTR::null(), 0, 0, 0);
            let r = self.resolver.as_ref().map(|r| unsafe { r.GetAppIDForProcess(pid, &mut id, &mut a, &mut named, &mut b) });
            let id = if r.is_some_and(|r| r.is_ok()) { take(id) } else { String::new() };
            Known { exe: process_path(pid).unwrap_or_default(), named: named != 0 && !id.is_empty(), id }
        };
        self.known.borrow_mut().entry(pid).or_insert_with(ask).clone()
    }
    /// One program can have windows of several apps, as browsers do.
    fn of_window(&self, h: isize) -> String {
        let (mut id, mut a, mut b, mut c) = (PWSTR::null(), 0, 0, 0);
        let r = self.resolver.as_ref().map(|r| unsafe { r.GetAppIDForWindow(hwnd(h), &mut id, &mut a, &mut b, &mut c) });
        if r.is_some_and(|r| r.is_ok()) {
            take(id)
        } else {
            String::new()
        }
    }
    /// The process itself and those it comes from, up to what is not a part of the same app any more: whatever started
    /// an app is not that app.
    fn line(&self, pid: u32) -> Vec<u32> {
        let mut out = vec![pid];
        while let Some(&last) = out.last().filter(|_| out.len() < 8) {
            let Some(&up) = self.parents.get(&last).filter(|p| **p > 4 && **p != std::process::id() && !out.contains(p)) else { break };
            // Windows gives the number of one that has ended to another.
            if !born(up).zip(born(last)).is_some_and(|(a, b)| a <= b) {
                break;
            }
            let (own, above) = (self.of_process(last), self.of_process(up));
            let same = !own.exe.is_empty() && own.exe.eq_ignore_ascii_case(&above.exe);
            if !same && (own.named || wins::is_shell(up) || has_window(last)) {
                break;
            }
            out.push(up);
        }
        out
    }
    /// How a process belongs to the player with this name. `exes`: programs known to be behind it.
    pub fn tie(&self, app: &str, exes: &[String], pid: u32) -> Tie {
        let own = self.of_process(pid);
        let mine = |k: &Known| core::is(app, &k.id, &k.exe) || !k.exe.is_empty() && exes.iter().any(|e| e.eq_ignore_ascii_case(&k.exe));
        match self.line(pid).into_iter().map(|p| self.of_process(p)).find(mine) {
            Some(k) if k.exe.eq_ignore_ascii_case(&own.exe) => Tie::Own,
            Some(_) => Tie::Helper,
            None if core::alike(app, &own.exe) => Tie::Name,
            None => Tie::None,
        }
    }
    /// Start it again without what it was given: does that lead to the same program?
    fn alone(&self, pid: u32) -> bool {
        arguments(pid).is_none_or(|a| core::stands_alone(&a))
    }
}
/// Whether a player is a browser, where anything can play. They all tell Windows that they are one.
pub fn is_browser(app: &str, exes: &[String]) -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    const ALL: &str = r"SOFTWARE\Clients\StartMenuInternet";
    let file = |p: &str| p.trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().any(|root| {
        util::reg_keys(root, ALL).into_iter().any(|key| {
            let Some(run) = util::reg_text(root, &format!(r"{ALL}\{key}\shell\open\command"), "") else { return false };
            let exe = run.strip_prefix('"').and_then(|r| r.split('"').next()).unwrap_or(&run);
            exes.iter().any(|e| file(e) == file(exe)) || core::is(app, "", exe) || core::alike(app, exe)
        })
    })
}
fn has_window(pid: u32) -> bool {
    wins::all().into_iter().any(|h| wins::pid(h) == pid && wins::stays(h.0 as isize))
}
fn with<T>(pid: u32, f: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let out = f(p);
        let _ = CloseHandle(p);
        out
    }
}
/// When a process began.
fn born(pid: u32) -> Option<u64> {
    let (mut from, mut a, mut b, mut c) = <(FILETIME, FILETIME, FILETIME, FILETIME)>::default();
    with(pid, |p| unsafe { GetProcessTimes(p, &mut from, &mut a, &mut b, &mut c) }.ok())?;
    Some((from.dwHighDateTime as u64) << 32 | from.dwLowDateTime as u64)
}
fn arguments(pid: u32) -> Option<Vec<String>> {
    const COMMAND_LINE: i32 = 60;
    // The text, its length and where it begins come in one piece.
    let mut b = vec![0u64; 8200];
    let len = size_of_val(&b[..]) as u32;
    with(pid, |p| (unsafe { NtQueryInformationProcess(p, COMMAND_LINE, b.as_mut_ptr() as _, len, &mut 0) } >= 0).then_some(()))?;
    unsafe {
        let s = &*(b.as_ptr() as *const windows::Win32::Foundation::UNICODE_STRING);
        if s.Buffer.is_null() || s.Length == 0 {
            return None;
        }
        let line = HSTRING::from_wide(std::slice::from_raw_parts(s.Buffer.0, s.Length as usize / 2));
        let mut n = 0;
        let all = CommandLineToArgvW(&line, &mut n);
        if all.is_null() {
            return None;
        }
        let out = (0..n as usize).map(|i| (*all.add(i)).to_string().unwrap_or_default()).collect();
        let _ = LocalFree(Some(HLOCAL(all as _)));
        Some(out)
    }
}

/// How to get to a player.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    Window(isize),
    /// It plays on without a window. This app or program, started anew, brings that back; `process` is where it runs.
    Start {
        what: Option<String>,
        process: u32,
    },
    Nowhere,
}
/// What is playing, and what the bar knows of it.
#[derive(Clone, Debug, Default)]
pub struct Playing {
    pub app: String,
    pub title: String,
    pub artist: String,
    /// The app in the Start menu, and the programs that may be behind it.
    pub installed: Option<String>,
    pub exes: Vec<String>,
    /// Windows by when they were used, the last one first.
    pub recent: Vec<isize>,
}
/// Find the window that plays, and turn to the tab in it if it has some. Not for the thread of the interface.
pub fn way_to(p: &Playing) -> Way {
    let people = People::now();
    let all: Vec<isize> = wins::all().into_iter().map(|h| h.0 as isize).collect();
    let within = |h: isize| wins::process_in(h);
    // The controls of Windows are given to a window, be it a hidden one, so whoever plays has at least one.
    let mut own: Vec<u32> = all.iter().map(|h| within(*h)).collect();
    own.sort_unstable();
    own.dedup();
    own.retain(|pid| *pid != std::process::id() && core::is(&p.app, &people.of_process(*pid).id, &people.of_process(*pid).exe));
    let shown: Vec<isize> = all.into_iter().filter(|h| wins::reachable(*h) && within(*h) != std::process::id()).collect();
    let exe = |h: isize| people.of_process(within(h)).exe;
    let of = |f: &dyn Fn(isize) -> bool| tasks::by_use(&shown.iter().copied().filter(|h| f(*h)).collect::<Vec<_>>(), &p.recent);
    let mut found = of(&|h| core::is(&p.app, &people.of_window(h), &exe(h)) || own.contains(&within(h)));
    // A page that is an app of its own has a name of its own, but its sound is that of the browser.
    let mut exes: Vec<String> = own.iter().map(|o| people.of_process(*o).exe).chain(p.exes.iter().cloned()).filter(|e| !e.is_empty()).collect();
    exes.dedup();
    let more = of(&|h| exes.iter().any(|e| e.eq_ignore_ascii_case(&exe(h))));
    found.extend(more.into_iter().filter(|h| !found.contains(h)).collect::<Vec<_>>());
    let voice = audio::voice_of(&people, &p.app, &p.exes);
    if found.is_empty() {
        let line = voice.map(|v| people.line(v)).unwrap_or_default();
        let whose: Vec<String> = line.iter().map(|l| people.of_process(*l).exe).collect();
        found = of(&|h| line.contains(&within(h)) || whose.iter().any(|e| !e.is_empty() && e.eq_ignore_ascii_case(&exe(h))));
    }
    if found.is_empty() {
        found = of(&|h| core::alike(&p.app, &exe(h)));
    }
    if let Some(first) = found.first() {
        let titled = || {
            let titles: Vec<String> = found.iter().map(|h| wins::title(*h)).collect();
            smoothly_core::tabs::best(titles.iter().map(String::as_str), &p.title, &p.artist).map(|i| found[i])
        };
        // A page that is an app of its own has no tabs, but is called like what it plays.
        return Way::Window(tabs::turn_to(&found, &p.title, &p.artist).or_else(titled).unwrap_or(*first));
    }
    let process = own.first().copied().or(voice);
    let again = || {
        let (pid, k) = process.map(|p| (p, people.of_process(p)))?;
        // Apps of the Store are started by their name only.
        if k.id.contains('!') {
            return Some(k.id);
        }
        (!k.exe.is_empty() && people.alone(pid)).then_some(k.exe)
    };
    match (p.installed.clone().or_else(again), process) {
        (None, None) => Way::Nowhere,
        (what, process) => Way::Start { what, process: process.unwrap_or(0) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_process_and_what_it_comes_from_are_known() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        let (people, me) = (People::now(), std::process::id());
        let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        assert!(people.of_process(me).exe.eq_ignore_ascii_case(&exe));
        assert_eq!(people.tie(exe.rsplit('\\').next().unwrap(), &[], me), Tie::Own);
        assert_eq!(people.tie("somebody else", &[], me), Tie::None);
        assert_eq!(people.tie("somebody else", &[exe], me), Tie::Own);
        assert!(born(me).is_some() && !arguments(me).unwrap().is_empty());
        assert_eq!(people.line(me)[0], me);
        assert_eq!(arguments(0), None);
    }
    /// Says who is behind every player of this computer and the one named in `WHO`, and turns to its tab if it has some:
    /// `cargo test -p smoothly-platform who_plays -- --ignored --nocapture`.
    #[test]
    #[ignore = "looks at the players that are running"]
    fn who_plays() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
        let all = Manager::RequestAsync().unwrap().join().unwrap().GetSessions().unwrap();
        let names = all.into_iter().map(|s| s.SourceAppUserModelId().unwrap().to_string());
        for app in names.chain(std::env::var("WHO")) {
            let at = std::time::Instant::now();
            let people = People::now();
            let voice = audio::voice_of(&people, &app, &[]);
            println!("{app}\n  sound {voice:?} {:?} in {:?}", voice.map(|v| (people.of_process(v).exe, people.tie(&app, &[], v))), at.elapsed());
            let at = std::time::Instant::now();
            println!("  {:?} in {:?}", way_to(&Playing { app, ..Default::default() }), at.elapsed());
        }
    }
}
