//! What the slow parts of the program say to the interface, and the work that is done out of its sight.
use smoothly_core::agents::Agent;
use smoothly_core::commands;
use smoothly_core::custom::{self, Custom};
use smoothly_core::settings::Source;
use smoothly_core::tasks::Shortcut;
use smoothly_core::usage::{self, Plan};
use smoothly_core::{search, tasks};
use smoothly_platform as os;
use smoothly_platform::image::Pixels;
use smoothly_platform::util::{hwnd, thread, Monitor};
use smoothly_platform::Post;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::*};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{WaitForSingleObject, CREATE_NO_WINDOW, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum Msg {
    Key(os::keys::Key),
    Track(Option<os::media::Track>),
    Sound(os::audio::Sound),
    Keyboard(smoothly_platform::keyboard::Now),
    Net(os::net::Net),
    Lights(Vec<os::power::Screen>),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Windows(os::wins::Change),
    Stats(os::stats::Stats, Option<os::gpu::Gpu>, Option<Vec<os::stats::Process>>),
    Picture(String, Option<Pixels>),
    Pins(Vec<Shortcut>),
    /// Installed apps, and the ids of those used most.
    Apps(Vec<os::apps::App>, Vec<String>),
    AppsChanged,
    Name(String, String),
    Recent(Vec<(String, String)>),
    Limits(Vec<Plan>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// What the user's own island is to show.
    Custom(Option<Custom>),
    /// The wallpaper may have changed.
    DesktopChanged,
    /// A small picture of each screen's desktop.
    Walls(Vec<(isize, Pixels)>),
    /// What was looked for, and the files that were found.
    Files(String, Vec<os::files::Hit>),
    /// Something was written in our own folder, by us or by somebody else.
    DataChanged,
    /// A beat of what plays, and how strong it is, up to 1.
    Beat(f32),
    /// A picture of the screen is on the clipboard, and in a file.
    Shot(Option<crate::toolbox::Taken>),
    /// The words that were in a part of the screen, if there were any.
    Words(Option<String>),
    /// What a code on the screen says.
    Code(Option<String>),
    /// Which film it was, by its number, and what became of it.
    Filmed(u32, Option<os::film::Made>),
    /// Where what plays is.
    Player(os::who::Way),
    /// Which song it is about, how long that is, and what is known of its words.
    Lyrics(u64, f64, crate::modules::lyrics::Said),
    /// How far a new version has come, and whether somebody asked for it.
    Update(smoothly_core::update::State, bool),
    /// Something nobody waits for.
    Nothing,
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap_or_else(|e| e.into_inner()).send(wrap(v)))
    }
    pub fn job(&self, name: &str, f: impl FnOnce(&Link) + Send + 'static) {
        let link = self.clone();
        thread(name, move || f(&link));
    }
}

/// Pixels of an app icon; depends on how fine the screens are.
pub static ICON: AtomicI32 = AtomicI32::new(96);

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<(String, Option<isize>)>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<(String, Option<isize>)>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..3 {
            let rx = rx.clone();
            link.job("pictures", move |link| loop {
                let Ok((key, window)) = rx.lock().unwrap_or_else(|e| e.into_inner()).recv() else { return };
                // A picture that cannot be read costs that one picture, not all that come after it.
                let p = os::util::shield(None, || picture(&key, window));
                link.send(Msg::Picture(key, p));
            });
        }
        Loader(tx)
    }
    /// `window` is one of the app's, if it has any.
    pub fn load(&self, key: String, window: Option<isize>) {
        let _ = self.0.send((key, window));
    }
}
/// A key is an app id, a path, or one of these prefixes.
fn picture(key: &str, window: Option<isize>) -> Option<Pixels> {
    use os::{apps, image, wins};
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix("face:") {
        return image::load(p, 128).ok();
    }
    // Without an icon in the program Windows would only give a blank one.
    let own = window.filter(|_| key.to_lowercase().ends_with(".exe") && !apps::has_icon(key)).and_then(wins::icon);
    own.or_else(|| apps::icon(key, ICON.load(Relaxed), false)).or_else(|| apps::sender_icon(key)).or_else(|| window.and_then(wins::icon))
}

/// Measures the computer when asked; `true` also lists what takes the most memory.
/// What to find out besides the usual.
#[derive(Clone, Copy, Default)]
pub struct Wish {
    /// Which programs take the most memory.
    pub top: bool,
    /// How much memory of the graphics card is taken.
    pub vram: bool,
    pub disks: bool,
}
pub fn stats(link: &Link) -> Sender<Wish> {
    let (tx, rx) = channel::<Wish>();
    link.job("stats", move |link| {
        let mut s = os::stats::Sampler::default();
        /// So often another look is taken at which card there is, if nothing is heard of the one that was there.
        const AGAIN: Duration = Duration::from_secs(60);
        let mut g: Option<os::gpu::Meter> = None;
        let mut looked: Option<Instant> = None;
        while let Ok(first) = rx.recv() {
            let Wish { top, vram, disks } = rx.try_iter().last().unwrap_or(first);
            os::util::shield((), || {
                let now = s.sample(disks, disks);
                if g.as_ref().is_none_or(|m| m.unknown) && looked.is_none_or(|t| t.elapsed() > AGAIN) {
                    looked = Some(Instant::now());
                    g = os::gpu::Meter::new();
                }
                let gpu = g.as_mut().map(|m| m.read(vram));
                let list = if top {
                    Some(s.top(5, true))
                } else {
                    s.clear_top();
                    None
                };
                link.send(Msg::Stats(now, gpu, list));
            });
        }
    });
    tx
}

/// Looks for files by their names; only the last of several questions is answered.
pub fn finder(link: &Link) -> Sender<String> {
    const MOST: usize = 3;
    let (tx, rx) = channel::<String>();
    link.job("files", move |link| {
        while let Ok(first) = rx.recv() {
            let q = rx.try_iter().last().unwrap_or(first);
            let mut found = os::files::search(&q, MOST).unwrap_or_default();
            if found.len() < MOST {
                found.extend(os::files::elsewhere(&q, MOST - found.len()));
            }
            link.send(Msg::Files(q, found));
        }
    });
    tx
}

/// The ids of the apps Windows counts starts of, the most used first.
fn used(apps: &[os::apps::App]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for name in os::apps::used() {
        let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        let link = name.to_lowercase().ends_with(".lnk");
        let same = |a: &&os::apps::App| a.id.eq_ignore_ascii_case(&name) || a.target.eq_ignore_ascii_case(&name) || link && a.name.to_lowercase() == stem;
        if let Some(a) = apps.iter().find(same).filter(|a| !out.contains(&a.id)) {
            out.push(a.id.clone());
        }
    }
    out
}

pub fn apps(link: &Link) {
    static TURN: AtomicU64 = AtomicU64::new(0);
    let turn = TURN.fetch_add(1, SeqCst) + 1;
    link.job("apps", move |link| {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        let games = os::apps::steam();
        fn key(a: &os::apps::App) -> (&str, &str) {
            (&a.id, &a.name)
        }
        let shortcuts = tasks::steam_shortcuts(v.iter().map(key), games.iter().map(key));
        for (g, shortcut) in games.into_iter().zip(shortcuts) {
            // Keep the Start shortcut and let the manifest supply the game folder.
            match shortcut {
                Some(i) if v[i].id == g.id && v[i].place.is_empty() => v[i].place = g.place,
                Some(_) => {}
                None => v.push(g),
            }
        }
        v.sort_by_cached_key(|a| search::plain(&a.name));
        let used = used(&v);
        // A newer look has started in the meantime.
        if TURN.load(SeqCst) == turn {
            link.send(Msg::Apps(v, used));
        }
    });
}
pub fn describe(link: &Link, exe: String) {
    link.job("name", move |link| link.send(Msg::Name(exe.clone(), os::wins::describe(&exe))));
}
pub fn recent(link: &Link) {
    link.job("recent", |link| link.send(Msg::Recent(os::apps::recent(3))));
}
pub fn agents(link: &Link) {
    link.job("agents", |link| {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| smoothly_core::agents::agents(&r))));
    });
}
/// Look at what the user's own island gets its words from.
pub fn custom(link: &Link, from: Source) {
    // A slow program is not started again while it still runs.
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, SeqCst) {
        return;
    }
    link.job("custom", move |link| {
        let read = || {
            let text = if from.file.trim().is_empty() { printed(&from.command) } else { few(std::fs::File::open(from.file.trim())) };
            text.and_then(|t| custom::parse(&t))
        };
        link.send(Msg::Custom(os::util::shield(None, read)));
        BUSY.store(false, SeqCst);
    });
}
/// Nothing that fits on the bar is longer than this.
fn few(from: std::io::Result<impl std::io::Read>) -> Option<String> {
    use std::io::Read;
    let mut b = vec![];
    from.ok()?.take(16 << 10).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}
/// What a program prints within a reasonable time.
fn printed(line: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const PATIENCE: Duration = Duration::from_secs(10);
    let (program, args) = commands::split(line)?;
    let mut child = Command::new(program).raw_arg(args).creation_flags(CREATE_NO_WINDOW.0).stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn().ok()?;
    let out = child.stdout.take()?;
    let (tx, rx) = channel();
    thread("printed", move || drop(tx.send(few(Ok(out)))));
    let text = rx.recv_timeout(PATIENCE).ok().flatten();
    // It has said what there was to say, or never will.
    let _ = child.kill();
    let _ = child.wait();
    text
}
/// A small picture of every desktop, for the screens in the controls.
pub fn walls(link: &Link, screens: Vec<Monitor>) {
    link.job("walls", move |link| {
        let small = |m: &Monitor| {
            // The controls draw them some two hundred units wide.
            let k = 480.0 / m.w.max(m.h) as f32;
            let p = os::wallpaper::current(m.x + m.w / 2, m.y + m.h / 2);
            os::wallpaper::pixels(&p, (m.w as f32 * k) as u32, (m.h as f32 * k) as u32)
        };
        link.send(Msg::Walls(screens.iter().map(|m| (m.id, small(m))).collect()));
    });
}
/// Tell when something is written in our folder.
pub fn watch_data(link: &Link) {
    link.job("data", |link| unsafe {
        let dir = HSTRING::from(os::util::data_dir().as_os_str());
        let Ok(h) = FindFirstChangeNotificationW(&dir, false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME) else { return };
        while WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
            // An editor writes a file in several steps.
            std::thread::sleep(std::time::Duration::from_millis(150));
            link.send(Msg::DataChanged);
            if FindNextChangeNotification(h).is_err() {
                break;
            }
        }
        let _ = FindCloseChangeNotification(h);
    });
}

// The limits of the AI services, as their own programs leave them on this computer. Adapted from Smooth, see NOTICE.md.

type Dated = (SystemTime, PathBuf);

fn age(p: &Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
pub fn limits(link: &Link) {
    link.job("limits", |link| {
        let mut all: Vec<Plan> = claude_app_file().and_then(claude_app).into_iter().collect();
        let home = codex_home();
        let since = home.as_ref().and_then(|p| age(&p.join("auth.json")));
        all.extend(home.as_ref().and_then(|h| codex(h.join("sessions"), since)));
        let mut t3: Vec<Plan> = os::agents::limits(true).iter().flatten().filter_map(|t| usage::t3(t)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        all.extend(t3);
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        // Reading may have taken so long that somebody has signed in with another account meanwhile.
        if home.as_ref().and_then(|p| age(&p.join("auth.json"))) == since {
            link.send(Msg::Limits(all));
        }
    });
}
/// The Claude app writes its limits down a few times an hour.
fn claude_app_file() -> Option<Dated> {
    let dir = |v: &str| std::env::var_os(v).map(PathBuf::from);
    let inside = |d: PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten();
    let local = dir("LOCALAPPDATA");
    let editions = local.iter().flat_map(|d| inside(d.join("Claude-Data")).map(|e| e.path()));
    let store = local.iter().flat_map(|d| {
        let ours = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("claude_");
        inside(d.join("Packages")).filter(ours).map(|e| e.path().join(r"LocalCache\Roaming\Claude"))
    });
    let files = editions.chain(store).chain(dir("APPDATA").map(|d| d.join("Claude"))).map(|d| d.join("plan-usage-history.json"));
    files.filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f))).max_by_key(|f| f.0)
}
fn claude_app(f: Dated) -> Option<Plan> {
    static KEPT: Mutex<Option<(Dated, String)>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if kept.as_ref().is_none_or(|k| k.0 != f) {
        let text = os::util::read(&f.1)?;
        *kept = Some((f, text));
    }
    usage::claude_app(&kept.as_ref()?.1, os::util::now())
}
fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".codex")))
}
fn codex(root: PathBuf, since: Option<i64>) -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    /// The limits are repeated all the time, so the end of a file is enough.
    const END: u64 = 512 << 10;
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.truncate(12);
    // Nothing has to be read again while none of them has grown.
    type Seen = (Option<i64>, Vec<(PathBuf, u64)>);
    static KEPT: Mutex<Option<(Seen, Option<Plan>)>> = Mutex::new(None);
    let seen = (since, files.iter().map(|(_, f)| (f.clone(), f.metadata().map_or(0, |m| m.len()))).collect());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, plan)) = kept.as_ref().filter(|k| k.0 == seen) {
        return plan.clone();
    }
    let plan = usage::newest_codex(&files, since, |f| {
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(END))).ok()?;
        let mut b = vec![];
        f.take(END).read_to_end(&mut b).ok()?;
        Some(b)
    });
    *kept = Some((seen, plan.clone()));
    plan
}
