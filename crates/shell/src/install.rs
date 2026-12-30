//! Everything written outside the data folder: starting with Windows, and the installed copy.
//! All of it belongs to the current user and can be undone.
use crate::guard;
use crate::lang::t;
use crate::win::{call, Call};
use smoothly_core::{store, APP};
use smoothly_platform::{apps, taskbar, util};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows::core::{Error, Result, HSTRING};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::*;

const FILE: &str = "smoothly.exe";
/// The version before, until the new one has shown that it runs.
const OLD: &str = "smoothly.old.exe";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager's switch for it.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const REMOVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Smoothly";

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
fn wrong(m: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, m.to_string())
}
fn folder(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}
fn home() -> PathBuf {
    folder("LOCALAPPDATA", r"Programs\Smoothly")
}
fn shortcut() -> PathBuf {
    folder("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Smoothly.lnk")
}
fn command(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

pub fn autostart() -> bool {
    let off = util::reg_bytes(HKEY_CURRENT_USER, APPROVED, APP).is_some_and(|b| b.first().is_some_and(|b| b & 1 != 0));
    !off && util::reg_text(HKEY_CURRENT_USER, RUN, APP).is_some()
}
pub fn set_autostart(on: bool) -> Result<()> {
    set_start(&exe(), on)
}
fn set_start(file: &Path, on: bool) -> Result<()> {
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, APP);
    if on {
        return util::reg_set_text(HKEY_CURRENT_USER, RUN, APP, &command(file));
    }
    util::reg_delete(HKEY_CURRENT_USER, RUN, APP);
    Ok(())
}

/// Whether this is the installed copy.
pub fn installed() -> bool {
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    same(&exe(), &home().join(FILE))
}

/// How to go on after a double click.
pub enum Start {
    Full,
    Trial,
    Nothing,
}
/// Somebody has downloaded it and opened it: offer to install it. From then on it is the installed copy that runs.
pub fn welcome() -> Start {
    // Built here, or told where its data goes: whoever does that knows what they want.
    let own = exe().components().any(|c| c.as_os_str() == "target") || std::env::var_os("SMOOTHLY_HOME").is_some();
    if installed() || own {
        return Start::Full;
    }
    crate::lang::set(smoothly_core::settings::Settings::parse(&crate::app::settings()).look.language);
    let there = home().join(FILE).exists();
    let text = if there {
        t(
            "Smoothly ya está instalado. ¿Sustituirlo por esta versión?\n\nSí: actualizar y abrir.\nNo: probar esta versión junto a la barra de Windows, sin cambiar nada.",
            "Smoothly is already installed. Replace it with this version?\n\nYes: update and open it.\nNo: try this version beside the Windows taskbar, without changing anything.",
        )
    } else {
        t(
            "¿Instalar Smoothly?\n\nSí: se instala solo para tu usuario, sin permisos de administrador, y se abre cada vez que inicies Windows. Puedes cambiarlo en Ajustes, o quitarlo como cualquier otra app.\nNo: pruébalo junto a la barra de Windows, sin instalar ni cambiar nada.",
            "Install Smoothly?\n\nYes: it is installed for you alone, without administrator rights, and opens whenever you start Windows. You can change that in its settings, or uninstall it like any other app.\nNo: try it beside the Windows taskbar, without installing or changing anything.",
        )
    };
    match unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), MB_YESNOCANCEL | MB_ICONQUESTION | MB_SETFOREGROUND) } {
        IDNO => return Start::Trial,
        IDYES => {}
        _ => return Start::Nothing,
    }
    let to = home().join(FILE);
    let done = install().and_then(|_| if there { Ok(()) } else { set_start(&to, true) }).and_then(|_| Command::new(&to).spawn().map_err(wrong));
    if let Err(e) = done {
        // The one that was there has been asked to leave. It comes back.
        if there {
            let _ = Command::new(&to).spawn();
        }
        let text = format!("{}\n\n{}", t("No se pudo instalar.", "It could not be installed."), e.message());
        unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), MB_OK | MB_ICONWARNING | MB_SETFOREGROUND) };
    }
    Start::Nothing
}

/// Put a new version in the place of the installed one, which goes on running from another name. Returns what to start.
pub fn replace(new: &Path) -> Result<PathBuf> {
    swap(&home(), new)
}
fn swap(home: &Path, new: &Path) -> Result<PathBuf> {
    let (to, old) = (home.join(FILE), home.join(OLD));
    let bytes = std::fs::read(new).map_err(wrong)?;
    if old.exists() {
        std::fs::remove_file(&old).map_err(wrong)?;
    }
    // All of it is on the disk before anything changes its name.
    let fresh = home.join("smoothly.new.exe");
    store::write_atomic(&fresh, &bytes).map_err(wrong)?;
    std::fs::rename(&to, &old).map_err(wrong)?;
    if let Err(e) = std::fs::rename(&fresh, &to) {
        let _ = std::fs::rename(&old, &to);
        let _ = std::fs::remove_file(&fresh);
        return Err(wrong(e));
    }
    Ok(to)
}
/// The version before takes its place again, if it is still there.
pub fn go_back() -> Option<PathBuf> {
    if !installed() {
        return None;
    }
    unswap(&home())
}
fn unswap(home: &Path) -> Option<PathBuf> {
    let (to, old, bad) = (home.join(FILE), home.join(OLD), home.join("smoothly.bad.exe"));
    if !old.exists() {
        return None;
    }
    let _ = std::fs::remove_file(&bad);
    std::fs::rename(&to, &bad).ok()?;
    if std::fs::rename(&old, &to).is_err() {
        let _ = std::fs::rename(&bad, &to);
        return None;
    }
    Some(to)
}
/// The new version has shown that it runs. What Windows lists is brought up to date too.
pub fn forget_old() {
    for f in [OLD, "smoothly.bad.exe", "smoothly.new.exe"] {
        let _ = std::fs::remove_file(home().join(f));
    }
    if util::reg_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion").is_some_and(|v| v != env!("CARGO_PKG_VERSION")) {
        let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion", env!("CARGO_PKG_VERSION"));
    }
}

/// Ask the running copy to leave, and wait until its file is free.
fn stop(file: &Path) -> Result<()> {
    if let Some(pid) = call(Call::Quit) {
        guard::ended(pid, Duration::from_secs(10));
    }
    for _ in 0..60 {
        if !file.exists() || std::fs::OpenOptions::new().write(true).open(file).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(wrong("Smoothly is still running"))
}

/// Copy this program to the user's programs, with a shortcut in Start and an entry in Installed apps.
/// Does not start it, and leaves starting with Windows as it is.
pub fn install() -> Result<()> {
    let to = home().join(FILE);
    if exe() != to {
        stop(&to)?;
    }
    write(&to)?;
    println!("{}", to.display());
    Ok(())
}
fn write(to: &Path) -> Result<()> {
    // Shortcuts are written by a COM object.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let from = exe();
    if from != to {
        std::fs::create_dir_all(home()).map_err(wrong)?;
        // Its contents alone, without the mark of a download: that was answered when it was opened.
        // The copy that is there stays whole if this goes wrong.
        store::write_atomic(to, &std::fs::read(&from).map_err(wrong)?).map_err(wrong)?;
    }
    let path = to.to_string_lossy();
    apps::write_link(&shortcut(), &path, "", "A personal shell for Windows 11")?;
    for (k, v) in [
        ("DisplayName", APP),
        ("DisplayVersion", env!("CARGO_PKG_VERSION")),
        ("Publisher", APP),
        ("DisplayIcon", &path),
        ("InstallLocation", &home().to_string_lossy()),
        ("UninstallString", &format!("{} --uninstall", command(to))),
        ("QuietUninstallString", &format!("{} --uninstall quiet", command(to))),
    ] {
        util::reg_set_text(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    let size = to.metadata().map_or(0, |m| m.len() / 1024) as u32;
    for (k, v) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        util::reg_set_u32(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    // From now on Windows starts the installed copy, not the one that was downloaded.
    if util::reg_text(HKEY_CURRENT_USER, RUN, APP).is_some() {
        util::reg_set_text(HKEY_CURRENT_USER, RUN, APP, &command(to))?;
    }
    Ok(())
}

/// Undo all of it. The settings stay where they are.
pub fn uninstall(quiet: bool) -> Result<()> {
    let ask = |text: &str, kind| unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), kind | MB_SETFOREGROUND) };
    if !quiet && ask(t("¿Quitar Smoothly de este equipo? Tus ajustes se conservan.", "Remove Smoothly from this computer? Your settings are kept."), MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    if let Some(pid) = call(Call::Quit) {
        guard::ended(pid, Duration::from_secs(10));
    }
    taskbar::restore();
    remove(&home().join(FILE))
}
fn remove(to: &Path) -> Result<()> {
    set_autostart(false)?;
    let _ = std::fs::remove_file(shortcut());
    util::reg_delete_tree(HKEY_CURRENT_USER, REMOVE);
    if exe() == to {
        // A running program cannot delete itself, so a command does it a moment later:
        // this one file, and its folder if nothing else is in it.
        let line =
            format!("/C ping -n 4 127.0.0.1 >nul & del /q \"{}\" \"{}\" \"{}\" & rmdir \"{}\"", to.display(), home().join(OLD).display(), home().join("smoothly.bad.exe").display(), home().display());
        Command::new(util::system("cmd.exe")).raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW.0).spawn().map_err(wrong)?;
    } else {
        for f in [to.to_path_buf(), home().join(OLD), home().join("smoothly.bad.exe")] {
            let _ = std::fs::remove_file(f);
        }
        let _ = std::fs::remove_dir(home());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::System::Registry::*;

    #[test]
    fn a_new_version_takes_the_place_and_gives_it_back() {
        let dir = std::env::temp_dir().join(format!("smoothly-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (to, new) = (dir.join(FILE), dir.join("new"));
        let is = |s: &str| std::fs::read_to_string(&to).unwrap() == s;
        std::fs::write(&to, "one").unwrap();
        std::fs::write(&new, "two").unwrap();
        assert!(swap(&dir, &dir.join("missing")).is_err() && is("one"));
        assert!(swap(&dir, &new).is_ok_and(|p| p == to) && is("two"));
        assert!(swap(&dir, &new).is_ok() && is("two"), "again, over what is left of the last time");
        std::fs::write(dir.join(OLD), "one").unwrap();
        assert!(unswap(&dir).is_some() && is("one"));
        assert!(unswap(&dir).is_none() && is("one"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// With folders and a registry of its own, so nothing of the user's is touched.
    #[test]
    #[ignore = "redirects the registry of the whole process; run it alone"]
    fn everything_that_is_written_goes_away_again() {
        const TEST: windows::core::PCWSTR = w!("Software\\SmoothlyTest");
        let dir = std::env::temp_dir().join(format!("smoothly-install-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(r"Microsoft\Windows\Start Menu\Programs")).unwrap();
        unsafe {
            std::env::set_var("LOCALAPPDATA", &dir);
            std::env::set_var("APPDATA", &dir);
            let mut key = HKEY::default();
            RegCreateKeyW(HKEY_CURRENT_USER, TEST, &mut key).ok().unwrap();
            RegOverridePredefKey(HKEY_CURRENT_USER, Some(key)).ok().unwrap();
        }
        let to = home().join(FILE);
        assert!(to.starts_with(&dir) && !autostart());
        write(&to).unwrap();
        assert!(to.is_file() && shortcut().is_file() && !autostart());
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, REMOVE, "DisplayName").as_deref(), Some(APP));
        set_autostart(true).unwrap();
        assert!(autostart());
        // Once more, as an update does. Windows now starts the installed copy.
        write(&to).unwrap();
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, RUN, APP), Some(command(&to)));
        // Task Manager can switch it off without taking the entry away.
        util::reg_set_bytes(HKEY_CURRENT_USER, APPROVED, APP, &[3, 0, 0, 0]).unwrap();
        assert!(!autostart());
        remove(&to).unwrap();
        assert!(!home().exists() && !shortcut().exists() && !autostart());
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, REMOVE, "DisplayName"), None);
        assert_eq!(util::reg_text(HKEY_CURRENT_USER, RUN, APP), None);
        unsafe {
            RegOverridePredefKey(HKEY_CURRENT_USER, None).ok().unwrap();
            RegDeleteTreeW(HKEY_CURRENT_USER, TEST).ok().unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
