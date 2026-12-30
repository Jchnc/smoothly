//! New versions: looked for now and then, fetched in silence, and put in place when the user says so or at the next start.
//! The copy before stays until the new one has shown that it runs.
use crate::install;
use crate::link::{Link, Msg};
use smoothly_core::store;
use smoothly_core::update::{self as core, Release, State, Version};
use smoothly_platform::http;
use smoothly_platform::util::{self, shield};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX};
use windows::Win32::System::Threading::CREATE_DEFAULT_ERROR_MODE;

/// One that turned out not to run here is not tried again.
const BAD: &str = "skip.txt";
/// A new version that runs for so long is a good one.
pub const PROVEN: Duration = Duration::from_secs(90);

fn folder() -> PathBuf {
    util::data_dir().join("update")
}
fn place(v: Version) -> PathBuf {
    folder().join(format!("smoothly-{v}.exe"))
}
fn bad() -> Option<Version> {
    Version::parse(&std::fs::read_to_string(folder().join(BAD)).ok()?)
}
/// Newer than this one, and not known to fail.
fn wanted(v: Version) -> bool {
    v > Version::own() && Some(v) != bad()
}

/// Ask whether there is a newer version, and fetch it. `by_hand`: somebody waits for the answer.
pub fn look(link: &Link, by_hand: bool) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, SeqCst) {
        return;
    }
    let link = link.clone();
    util::thread("update", move || {
        let say = |s| link.send(Msg::Update(s, by_hand));
        say(State::Looking);
        let done = shield(None, || {
            let text = http::get(&core::latest(), 1 << 20).ok()?;
            let Some(r) = core::parse(&String::from_utf8_lossy(&text)).filter(|r| wanted(r.version)) else { return Some(State::Newest) };
            say(State::Fetching(r.version));
            fetch(&r)?;
            Some(State::Ready(r.version))
        });
        say(done.unwrap_or(State::Failed));
        BUSY.store(false, SeqCst);
    });
}
fn fits(r: &Release, b: &[u8]) -> bool {
    b.len() as u64 == r.size && b.starts_with(b"MZ") && util::sha256(b) == r.sum
}
/// What it has to add up to lies beside it: a power cut can leave a file with its name and size, but nothing in it.
fn sum(exe: &Path) -> PathBuf {
    exe.with_extension("sum")
}
fn whole(exe: &Path) -> bool {
    let told = std::fs::read_to_string(sum(exe)).unwrap_or_default();
    !told.is_empty() && std::fs::read(exe).is_ok_and(|b| b.starts_with(b"MZ") && util::sha256(&b) == told)
}
/// It only gets its name once it is known to be whole.
fn fetch(r: &Release) -> Option<PathBuf> {
    let to = place(r.version);
    if std::fs::read(&to).is_ok_and(|b| fits(r, &b)) {
        store::write_atomic(&sum(&to), r.sum.as_bytes()).ok()?;
        return Some(to);
    }
    let all = http::get(&r.url, core::MOST).ok().filter(|b| fits(r, b))?;
    store::write_atomic(&sum(&to), r.sum.as_bytes()).ok()?;
    store::write_atomic(&to, &all).ok()?;
    Some(to)
}

/// The newest one that lies ready in this folder.
fn ready_in(dir: &Path) -> Option<Version> {
    let of = |e: std::fs::DirEntry| Version::parse(e.file_name().to_str()?.strip_prefix("smoothly-")?.strip_suffix(".exe")?);
    std::fs::read_dir(dir).ok()?.flatten().filter_map(of).max()
}
/// Put the newest one that is ready in the place of the installed copy. Returns what to start, see `launch`.
pub fn apply() -> Option<(PathBuf, Version)> {
    let v = ready_in(&folder()).filter(|v| wanted(*v))?;
    if !install::installed() {
        return None;
    }
    if !whole(&place(v)) {
        // It is fetched again the next time.
        let _ = std::fs::remove_file(place(v));
        return None;
    }
    Some((install::replace(&place(v)).ok()?, v))
}
/// Start the new version. If Windows does not let it run, or it ends at once, the one before takes its place again.
/// Returns whether the new one runs.
pub fn launch((exe, v): &(PathBuf, Version)) -> bool {
    const SOON: Duration = Duration::from_millis(400);
    // Windows would rather ask somebody about a file it cannot start, and wait for the answer.
    let quiet = unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX) };
    let started = Command::new(exe).creation_flags(CREATE_DEFAULT_ERROR_MODE.0).spawn();
    unsafe { SetErrorMode(quiet) };
    let runs = started.is_ok_and(|mut c| {
        std::thread::sleep(SOON);
        // It waits until this one is gone, so it cannot be done yet.
        c.try_wait().is_ok_and(|s| s.is_none())
    });
    if !runs {
        let _ = install::go_back();
        skip(*v);
    }
    runs
}
fn skip(v: Version) {
    let _ = std::fs::create_dir_all(folder());
    let _ = std::fs::write(folder().join(BAD), v.to_string());
}
/// This version runs: what it took the place of is no longer needed.
pub fn proven() {
    install::forget_old();
    let of = |n: &str| Version::parse(n.strip_prefix("smoothly-")?.rsplit_once('.').filter(|e| ["exe", "sum"].contains(&e.1))?.0);
    // The next one may just be on its way.
    store::tidy(&folder());
    let done = |e: &std::fs::DirEntry| e.file_name().to_str().filter(|n| !n.ends_with(".tmp")).is_some_and(|n| of(n).is_none_or(|v| v <= Version::own()));
    std::fs::read_dir(folder()).into_iter().flatten().flatten().filter(|e| e.file_name() != BAD).filter(done).for_each(|e| {
        let _ = std::fs::remove_file(e.path());
    });
}
/// This version keeps crashing. Go back to the one before, if it is still there. Returns what to start.
pub fn back() -> Option<PathBuf> {
    let exe = install::go_back()?;
    skip(Version::own());
    Some(exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_newest_whole_one_is_ready() {
        let dir = std::env::temp_dir().join(format!("smoothly-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["smoothly-0.9.0.exe", "smoothly-0.10.0.exe", "smoothly-2.0.0.part", "smoothly-x.exe", "skip.txt"] {
            std::fs::write(dir.join(n), "x").unwrap();
        }
        assert_eq!(ready_in(&dir), Some(Version(0, 10, 0)));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(ready_in(&dir), None);
    }
    #[test]
    fn what_was_lost_on_the_disk_is_not_put_in_place() {
        let dir = std::env::temp_dir().join(format!("smoothly-whole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("smoothly-9.0.0.exe");
        std::fs::write(&exe, b"MZ and more").unwrap();
        assert!(!whole(&exe), "nobody knows what it has to be");
        std::fs::write(sum(&exe), util::sha256(b"MZ and more")).unwrap();
        assert!(whole(&exe));
        std::fs::write(&exe, [0; 11]).unwrap();
        assert!(!whole(&exe));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn what_is_not_what_was_promised_is_not_taken() {
        let b = b"MZ and more".to_vec();
        let r = Release { version: Version(9, 0, 0), url: String::new(), size: b.len() as u64, sum: util::sha256(&b) };
        assert!(fits(&r, &b));
        assert!(!fits(&r, b"MZ and mora") && !fits(&r, b"MZ") && !fits(&Release { size: 3, ..r.clone() }, &b));
    }
}
