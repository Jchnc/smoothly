//! A second, tiny process that waits for the first one to end. However that happens, the Windows
//! taskbar comes back. Adapted from Smooth, see NOTICE.md.
use smoothly_platform::{taskbar, util};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;

/// What a program that has panicked ends with.
pub const PANIC: u32 = 101;

/// What a program ends with that was asked to make way for an installer. It is back a little later.
pub const ASIDE: u32 = 102;

/// Tells a copy that is started after a crash how many there were in a row.
const CRASHES: &str = "SMOOTHLY_CRASHES";

fn spawn(how: &str, pid: u32, trial: bool, crashes: u32) {
    if let Ok(exe) = std::env::current_exe() {
        // Its own process group, so closing a console does not take it along.
        let _ =
            Command::new(exe).args([how, &pid.to_string(), if trial { "--try" } else { "" }]).env(CRASHES, crashes.to_string()).creation_flags(CREATE_NEW_PROCESS_GROUP.0 | DETACHED_PROCESS.0).spawn();
    }
}
fn crashes() -> u32 {
    let n = std::env::var(CRASHES).ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    // Nothing that is started from here has to know.
    std::env::remove_var(CRASHES);
    n
}
/// `trial`: the taskbar is somebody else's business.
pub fn start(trial: bool) {
    spawn("--guard", std::process::id(), trial, crashes());
}
/// The guard is started by a process that ends at once. That way it belongs to nobody, and
/// "End process tree" in Task Manager does not reach it.
pub fn detach(pid: u32, trial: bool) {
    spawn("--watch", pid, trial, crashes());
}

/// Come back after a crash, but not in circles, and not when somebody ended it on purpose. Says how many crashes in a row
/// that makes, and how long to wait. After the sixth the taskbar stays with Windows.
fn again(code: u32, lived: Duration, before: u32) -> Option<(u32, Duration)> {
    const WAITS: [u64; 6] = [0, 1, 3, 10, 30, 60];
    if code == ASIDE {
        return Some((before, Duration::from_secs(60)));
    }
    let crashed = code == PANIC || code >= 0xC000_0000;
    let row = if lived < Duration::from_secs(10 * 60) { before + 1 } else { 1 };
    let wait = WAITS.get(row as usize - 1).filter(|_| crashed)?;
    Some((row, Duration::from_secs(*wait)))
}
/// Wait until it has ended. One that has not listened for more than a minute is ended, as it would never do so by itself.
fn outlive(p: HANDLE) {
    const LOOK: u32 = 15_000;
    let mut deaf = 0;
    unsafe {
        while WaitForSingleObject(p, LOOK) == WAIT_TIMEOUT {
            let asked = Instant::now();
            deaf = if crate::win::answers(Duration::from_secs(5)) { 0 } else { deaf + 1 };
            // While the computer slept nobody could answer.
            if asked.elapsed() > Duration::from_secs(20) {
                deaf = 0;
            }
            if deaf == 4 {
                util::note(crate::app::CRASH, "started anew: it did not answer any more");
                let _ = TerminateProcess(p, PANIC);
            }
        }
    }
}

/// The guard itself.
pub fn watch(pid: u32, trial: bool) {
    let before = crashes();
    // It may have ended before we could look. Then nobody knows how, but the taskbar is still to be put back.
    let end = unsafe {
        OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, pid).ok().map(|p| {
            // Holds almost nothing in memory while it waits.
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            let since = Instant::now();
            outlive(p);
            let mut code = 0;
            let _ = GetExitCodeProcess(p, &mut code);
            let _ = CloseHandle(p);
            (code, since.elapsed())
        })
    };
    // The next copy may be there already, or come at any time. It looks after the taskbar itself.
    let put_back = || {
        if !running() {
            taskbar::restore();
        }
        std::thread::sleep(Duration::from_secs(2));
        if !running() {
            taskbar::settle();
        }
    };
    if !trial {
        if !running() {
            smoothly_platform::wins::peek(None);
        }
        put_back();
    }
    if let Some((row, wait)) = end.and_then(|(code, lived)| again(code, lived, before)) {
        std::thread::sleep(wait);
        if let (false, Ok(exe)) = (running(), std::env::current_exe()) {
            if Command::new(exe).args(trial.then_some("--try")).env(CRASHES, row.to_string()).spawn().is_ok() {
                return;
            }
        }
    }
    if trial {
        return;
    }
    // It keeps crashing. If it is a new version, the one before may do better.
    if let (Some((code, _)), false) = (end, running()) {
        if code == PANIC || code >= 0xC000_0000 {
            if let Some(exe) = crate::update::back() {
                if Command::new(exe).spawn().is_ok() {
                    return;
                }
            }
        }
    }
    // Explorer itself may be down, or just starting. Wait until there is a taskbar to give back.
    for _ in 0..300 {
        if !taskbar::hidden() || running() {
            break;
        }
        put_back();
    }
}

/// Each data folder has its own instance.
fn name() -> HSTRING {
    let id = util::data_dir().to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    HSTRING::from(format!("Local\\SmoothlyShell-{id:016x}"))
}
fn running() -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name()).map(|m| CloseHandle(m)).is_ok() }
}
/// `true` when this is the only instance using this data folder.
pub fn alone() -> bool {
    unsafe {
        let Ok(m) = CreateMutexW(None, false, &name()) else { return false };
        // Kept open until the process ends, but not if it belongs to somebody else: it would outlive them.
        let ours = GetLastError() != ERROR_ALREADY_EXISTS;
        if !ours {
            let _ = CloseHandle(m);
        }
        ours
    }
}
/// Wait for a process to end, but not for longer than that.
pub fn ended(pid: u32, time: Duration) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { return true };
        let gone = WaitForSingleObject(p, time.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_back_after_a_crash_and_only_then() {
        let (soon, late) = (Duration::from_secs(5), Duration::from_secs(3000));
        for lived in [soon, late] {
            assert!(again(PANIC, lived, 0).is_some() && again(0xC000_0005, lived, 0).is_some());
            assert!(again(0, lived, 0).is_none() && again(1, lived, 0).is_none(), "ended by somebody");
        }
    }
    #[test]
    fn it_makes_way_for_an_installer_and_comes_back() {
        assert_eq!(again(ASIDE, Duration::from_secs(5), 2), Some((2, Duration::from_secs(60))));
    }
    #[test]
    fn whoever_keeps_crashing_leaves_the_taskbar_to_windows() {
        let (soon, day) = (Duration::from_secs(5), Duration::from_secs(86_400));
        let row = |lived, n| again(PANIC, lived, n).map(|a| (a.0, a.1.as_secs()));
        assert_eq!([0, 1, 5, 6].map(|n| row(soon, n)), [Some((1, 0)), Some((2, 1)), Some((6, 60)), None]);
        assert_eq!(row(day, 6), Some((1, 0)), "it went well for long");
    }
}
