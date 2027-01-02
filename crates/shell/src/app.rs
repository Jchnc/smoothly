//! The program itself: it hears what happens, keeps the model up to date and has the screens show it.
//! One thread does all of this and never waits for anything slow; that is done by the threads in `link`.
use crate::act::{Act, Fold, Panel};
use crate::frames;
use crate::icon::Icon;
use crate::install;
use crate::lang::{self, t};
use crate::link::{self, Link, Loader, Msg};
use crate::modules::menu::Menu;
use crate::modules::{controls, jobs, pill::Flash, rest::Rest, start::Recent, Model};
use crate::place::{Aim, Plan};
use crate::screen::{Hit, Id, Screen, View};
use crate::toolbox::Overlay;
use crate::update;
use crate::win::{self, Call, Ev};
use smoothly_compose::{Bitmap, Gfx};
use smoothly_core::agents::Phase;
use smoothly_core::jobs::{work_of, Said};
use smoothly_core::settings::{Alerts, Feel, Glimpse, Island, Language, Outline, Pace, Row, Settings, Stat, Which};
use smoothly_core::store::{self, KeptTimer, Writer};
use smoothly_core::theme::Theme;
use smoothly_core::unread::{self, Told, Unread};
use smoothly_core::update::{State, Version};
use smoothly_core::{rect, tasks};
use smoothly_motion::{Motion, Speed, Style};
use smoothly_platform::film;
use smoothly_platform::util::{self, hwnd, Monitor};
use smoothly_platform::{agents, audio, image, keyboard, keys, media, net, night, notify, power, taskbar, tray, who, wins};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};
use windows::core::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// How it was started.
#[derive(Clone, Copy, Debug, Default)]
pub struct Run {
    /// Beside the Windows taskbar: nothing of Windows is hidden, and no keys are taken.
    pub trial: bool,
}

/// Things that are done later, or again and again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Minute,
    /// The hand of a timer or of a song.
    Second,
    /// See what has not been read.
    Count,
    Stats,
    /// The pointer has rested on an app, or left it.
    Preview,
    PreviewOver,
    /// The same for the pill.
    Near,
    NearOver,
    /// And for what comes out of a column.
    Out,
    Toasts,
    Flash,
    Limits,
    Agents,
    Custom,
    /// Look for files with what has been typed.
    Files,
    /// Files have been held over an app for a while.
    Reach,
    /// An island has been held still over another one.
    Join,
    /// See whether the pointer is near a bar that hides.
    Hide,
    /// See whether the pointer is near the lyrics.
    Verse,
    /// See what the keyboard types. Not every change is told.
    Typing,
    /// Look for networks while the list of them is open.
    Networks,
    /// See whether the menu of a program in the background is still open.
    Guest,
    /// Give the keyboard back to whom it was taken from for a shortcut.
    HandBack,
    /// Look at the list of windows again.
    Windows,
    /// See whether something is in full screen.
    Look,
    Display,
    Cover,
    /// Another line of the song is sung.
    Line,
    /// Look for the words of what plays.
    Lyrics,
    Switcher,
    Trim,
    Prepare,
    /// See how far everything is that takes a while.
    Jobs,
    /// See whether anybody is there.
    Idle,
    /// What came in while nobody was there has been told.
    Told,
    /// A tool begins, goes on or has gone.
    Snip,
    /// See whether there is a new version.
    Update,
    /// This version has run long enough to be trusted.
    Proven,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// On which screen, and what.
    pub panel: Option<(isize, Panel)>,
    pub previews: Option<(isize, String)>,
    pub switcher: Option<isize>,
    pub menu: Option<(isize, Menu)>,
}

/// The ways to the threads that do the work.
pub struct Services {
    pub audio: Sender<audio::Cmd>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    pub notes: Sender<notify::Cmd>,
    pub keyboard: Sender<keyboard::Ask>,
    pub light: Sender<power::Cmd>,
    stats: Sender<link::Wish>,
    files: Sender<String>,
    loader: Loader,
}

/// Something is held down with the mouse.
#[derive(Clone, Debug)]
pub struct Held {
    pub screen: isize,
    pub id: Id,
    pub act: Act,
    pub drag: bool,
}

/// An island is held with the mouse, and carried once it has been moved.
#[derive(Clone, Debug)]
pub struct Grip {
    pub screen: isize,
    pub island: Island,
    /// All of its glass comes along, and not only the island itself.
    pub whole: bool,
    pub plan: Plan,
    /// What letting go of it now would do, and whether that is shown as one piece of glass already.
    pub aim: Aim,
    pub joined: bool,
    /// Where it was taken, on the desktop, and how far from the left end of what moves, in units.
    pub from: (i32, i32),
    pub inside: f32,
    /// The order meanwhile, and where its left end is. Not there: it has not been moved yet.
    pub carried: Option<(Row, f32)>,
}

/// A program that was asked for the menu of its icon.
#[derive(Clone, Debug)]
pub struct Guest {
    /// It, and what it has started.
    pub family: Vec<u32>,
    /// The small windows it had before, and who was in front.
    pub known: Vec<isize>,
    pub front: isize,
    /// Those that were put above ours.
    pub raised: Vec<isize>,
    pub since: Instant,
    /// Its menu has been seen, and since how many looks it is no longer there.
    pub shown: bool,
    pub gone: u8,
}

pub struct App {
    pub m: Model,
    pub run: Run,
    pub gfx: std::rc::Rc<Gfx>,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    pub to: Services,
    pub screens: Vec<Screen>,
    pub shown: Shown,
    pub motion: Motion,
    pub dirty: bool,
    timers: Vec<(Tick, Instant)>,
    lister: wins::Lister,
    writer: Writer,
    /// The settings as they are in the file.
    written: String,
    /// What was written before that and may be read again before its turn: the disk is slower than somebody who holds a key.
    writes: Vec<String>,
    /// The screen is on and nobody has locked it.
    visible: bool,
    /// Screens on which something is in full screen.
    covered: Vec<isize>,
    /// The island in a column that the pointer is on. It comes out when that stays there.
    pub reaches: Option<(isize, Island)>,
    pub game: bool,
    /// Whose keyboard it was before a panel took it.
    pub before: isize,
    /// Who was in front last, apart from us and the Start menu of Windows.
    front: isize,
    /// Windows says that a game has the screen to itself.
    alone: bool,
    pub hover: Option<(isize, Hit)>,
    /// Which glass the pointer is on.
    pub over: Option<(isize, Id)>,
    /// The window it is in, and where on the desktop.
    pub pointer: Option<(isize, i32, i32)>,
    pub held: Option<Held>,
    pub grip: Option<Grip>,
    /// The place the keyboard has chosen in a panel.
    pub focus: Option<usize>,
    /// That place is lit.
    pub lit: bool,
    /// The app whose windows are to be shown soon.
    pub wanted: Option<(isize, String)>,
    /// The app that was just clicked. Its windows stay hidden until the pointer has been elsewhere.
    pub clicked: Option<String>,
    /// When a trial last asked for the icons.
    pub borrowed: Instant,
    pub tray_click: Option<(usize, Instant)>,
    /// How far the wheel has been turned on the way to its next notch.
    pub turned: i32,
    /// A program that shows the menu of its icon over our panel.
    pub guest: Option<Guest>,
    agents_at: Option<(u64, SystemTime)>,
    since: Instant,
    /// When something went wrong lately, and whether the screens have to be made anew for it.
    wrongs: Vec<Instant>,
    broken: bool,
    /// How often in a row a screen could not show what it should.
    failures: u32,
    /// Whose beat is followed, and how much later it is heard.
    hears: Option<(String, f32)>,
    /// What the tools show over everything else.
    pub overlay: Overlay,
    /// How often it was not known which monitors these are.
    unnamed: u32,
    pub quit: bool,
    /// The space bar has just pressed a button.
    pub pressed_space: bool,
    /// What to start after that.
    pub next: Option<(PathBuf, Version)>,
    /// It only makes way for an installer, and has to be back later.
    pub aside: bool,
}

const SETTINGS: &str = "settings.toml";
/// The last settings that could be read, for when those cannot.
const SOUND: &str = "settings.last";
const TIMER: &str = "timer.json";
const HABITS: &str = "habits.json";
/// What has not been read, from one of us to the next.
const NEWS: &str = "unread.json";
/// What went wrong, for whoever is to put it right.
pub const CRASH: &str = "crash.txt";
/// So often within a minute.
const ENOUGH: usize = 12;
/// What the settings say. Somebody new finds what suits their Windows.
pub fn settings() -> String {
    readable(store::read(&file(SETTINGS)), || store::read(&file(SOUND))).unwrap_or_else(|| {
        let mut s = Settings::default();
        s.look.language = if util::speaks_spanish() { Language::Es } else { Language::En };
        (s.clock.h24, s.clock.monday) = util::clock_habits();
        if keyboard::ids().len() > 1 {
            s.toggle_island("", true, Island::Language);
        }
        s.text()
    })
}
/// What is there, or the last that made sense when that does not: a power cut can damage a file. One that is not there at all
/// has been taken away on purpose.
fn readable(there: Option<String>, last: impl FnOnce() -> Option<String>) -> Option<String> {
    let sound = |s: &String| !s.trim().is_empty() && Settings::understood(s).is_some();
    let there = there?;
    if sound(&there) {
        return Some(there);
    }
    last().filter(sound).or(Some(there)).filter(|s| !s.trim().is_empty())
}
/// Between two looks for a new version.
const LOOKS: u64 = 6 * 3600 * 1000;
pub fn file_of_settings() -> String {
    file(SETTINGS).to_string_lossy().into()
}
fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

/// How long something is said in the pill.
const SAY: u64 = 1800;
const TOASTS: u64 = 250;
/// How long something that comes in is told while the bar rests.
const TELLS: u64 = 3600;
/// Between two looks for somebody who comes back.
const BACK: u64 = 100;

/// What the icons beside the clock say is numbered down from the highest number, and never as far as this.
const BALLOONS: u32 = u32::MAX - 100_000;

/// How often a trial asks for the icons at most.
const BORROW: Duration = Duration::from_secs(60);

impl App {
    pub fn new(run: Run) -> Result<App> {
        let _ = std::fs::create_dir_all(util::data_dir());
        store::tidy(&util::data_dir());
        let written = settings();
        let there = store::read(&file(SETTINGS));
        if there.as_ref().is_some_and(|t| *t != written && !t.trim().is_empty()) {
            // The next change writes a new file, and somebody may have put work into this one.
            let _ = store::keep_bad(&file(SETTINGS), true);
        }
        win::register()?;
        let host = win::host()?;
        let (link, rx) = Link::new(host);
        let gfx = Gfx::new()?;
        let known = Settings::understood(&written);
        if known.is_some() && store::read(&file(SOUND)).as_ref() != Some(&written) {
            let _ = store::write_atomic(&file(SOUND), written.as_bytes());
        }
        let mut m = Model::new(known.unwrap_or_default());
        m.start.hibernates = util::session::can_hibernate();
        m.start.habits = store::load(&file(HABITS));
        (m.start.comma, m.start.points) = (util::decimal_comma(), util::thousand_points());
        (m.now, m.utc) = (util::local_now(), util::now());
        m.notes.seen = true;
        // One on trial leaves it to the one that is really in use.
        let kept = if run.trial { Unread::default() } else { store::load(&file(NEWS)) };
        m.badges.unread = Unread::new(kept, m.utc, util::booted());
        m.badges.unread.signs.retain(|s| wins::exists(s.window) && wins::pid(hwnd(s.window)) == s.process);
        m.timer.wake(&store::load::<KeptTimer>(&file(TIMER)), 0, m.utc);
        let to = Services {
            audio: audio::start(link.post(Msg::Sound)),
            media: media::start(link.post(Msg::Track), link.post(|_| Msg::Nothing)),
            net: net::start(link.post(Msg::Net), link.post(|()| Msg::Nothing)),
            notes: notify::start(link.post(Msg::Notes)),
            keyboard: keyboard::start(link.post(Msg::Keyboard)),
            light: power::brightness(link.post(Msg::Lights)),
            stats: link::stats(&link),
            files: link::finder(&link),
            loader: Loader::new(&link),
        };
        let _ = to.audio.send(audio::Cmd::Control(m.settings.volume.output.clone()));
        let mut a = App {
            m,
            run,
            gfx,
            link,
            rx,
            host,
            to,
            screens: vec![],
            shown: Shown::default(),
            motion: Motion::default(),
            dirty: true,
            timers: vec![],
            lister: wins::Lister::default(),
            writer: Writer::new(|p| eprintln!("cannot write {}", p.display())),
            written,
            writes: vec![],
            visible: true,
            covered: vec![],
            reaches: None,
            game: false,
            before: 0,
            front: 0,
            alone: false,
            hover: None,
            over: None,
            pointer: None,
            held: None,
            grip: None,
            focus: None,
            lit: false,
            wanted: None,
            clicked: None,
            borrowed: Instant::now(),
            tray_click: None,
            turned: 0,
            guest: None,
            agents_at: None,
            since: Instant::now(),
            wrongs: vec![],
            broken: false,
            failures: 0,
            hears: None,
            overlay: Overlay::default(),
            unnamed: 0,
            quit: false,
            pressed_space: false,
            next: None,
            aside: false,
        };
        a.look_changed();
        a.windows();
        a.build()?;
        a.take_over();
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        smoothly_platform::apps::watch(a.link.post(|()| Msg::AppsChanged));
        smoothly_platform::wallpaper::watch(a.link.post(|()| Msg::DesktopChanged));
        link::watch_data(&a.link);
        link::apps(&a.link);
        a.walls();
        for (t, ms) in [
            (Tick::Minute, 0),
            (Tick::Limits, 300),
            (Tick::Agents, 300),
            (Tick::Custom, 100),
            (Tick::Look, 0),
            (Tick::Stats, 0),
            (Tick::Second, 0),
            (Tick::Prepare, 1500),
            (Tick::Idle, 5000),
            (Tick::Hide, 0),
            (Tick::Typing, 0),
            (Tick::Update, 45_000),
        ] {
            a.after(t, ms);
        }
        if !run.trial && install::installed() {
            a.after(Tick::Proven, update::PROVEN.as_millis() as u64);
        }
        Ok(a)
    }

    // Time.

    /// Do this `ms` from now; an earlier appointment is kept.
    pub fn after(&mut self, t: Tick, ms: u64) {
        let when = Instant::now() + Duration::from_millis(ms);
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    /// Milliseconds on the clock of the timer.
    pub fn clock(&self) -> i64 {
        self.since.elapsed().as_millis() as i64
    }

    /// Do this. If it goes wrong, everything else goes on: closing is up to the user. Returns whether it went well.
    fn safely(&mut self, f: impl FnOnce(&mut App)) -> bool {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self))).is_ok() {
            return true;
        }
        let now = Instant::now();
        self.wrongs.retain(|t| now - *t < Duration::from_secs(60));
        self.wrongs.push(now);
        self.dirty = true;
        match self.wrongs.len() {
            // It may have come of what is open.
            2..=4 => {
                if let Some(p) = self.shown.panel {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.closed(p.1)));
                }
                (self.shown, self.hover, self.over, self.held, self.grip, self.guest) = Default::default();
                win::capture(None);
            }
            // This does not get any better. Whoever watches over us starts another one.
            ENOUGH.. => {
                util::note(CRASH, "started anew: too much went wrong");
                self.leave();
                std::process::exit(crate::guard::PANIC as i32);
            }
            _ => {}
        }
        false
    }
    pub fn main_loop(&mut self) {
        while !self.quit {
            if std::mem::take(&mut self.broken) {
                self.safely(|a| a.rebuild());
            }
            let mut next = None;
            // What is on the screens may be half of the old and half of the new.
            if !self.safely(|a| next = a.settle()) {
                self.broken = true;
                continue;
            }
            // The compositor sends what was changed from inside `GetMessageW`. Waiting in any other way, however
            // similar, leaves its changes lying around until something else happens.
            unsafe {
                let mut m = MSG::default();
                if next.is_none_or(|t| t > Instant::now()) {
                    let ms = next.map_or(60_000, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
                    SetTimer(Some(hwnd(self.host)), 1, ms, None);
                    // Being told to end is not the same as the user ending us, so that message changes nothing.
                    let _ = GetMessageW(&mut m, None, 0, 0);
                    // Without this the key that wakes us up types nothing.
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(e) = win::next() {
                self.safely(|a| a.event(e));
            }
            self.link.awake();
            while let Ok(m) = self.rx.try_recv() {
                self.safely(|a| a.message(m));
            }
            let now = Instant::now();
            let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
            for t in due {
                self.cancel(t);
                if !self.safely(|a| a.tick(t)) {
                    // Those that come again and again go on doing so.
                    self.after(t, 5000);
                }
            }
        }
        self.leave();
    }
    /// Repaint what has changed, and find out when something happens next.
    fn settle(&mut self) -> Option<Instant> {
        if std::mem::take(&mut self.dirty) {
            self.refresh();
        }
        let now = Instant::now();
        let next: Vec<Instant> = self.screens.iter_mut().filter_map(|s| s.tick(now)).collect();
        self.timers.iter().map(|t| t.1).chain(next).min()
    }
    fn refresh(&mut self) {
        let on = |p: &Option<(isize, Panel)>| p.map(|p| p.1);
        (self.m.panel, self.m.panel_on) = (on(&self.shown.panel), self.shown.panel.map(|p| p.0));
        self.m.media.now = self.clock();
        self.m.verse = self.stage_of_verse();
        self.sing();
        self.m.peek = self.shown.previews.as_ref().map(|p| p.1.clone());
        // What came out of a column makes way at once for what is opened there.
        self.m.out = self.m.out.filter(|o| self.shown.panel.is_none_or(|p| p.0 != o.0) && self.shown.menu.as_ref().is_none_or(|p| p.0 != o.0));
        self.m.pill.covered = {
            let main = self.main();
            let over = matches!(self.shown.panel, Some((s, Panel::Start | Panel::Music | Panel::Performance)) if s == main);
            // Out of a column it would lie on anything that is open there.
            let aside = self.screen(main).is_some_and(|s| s.room.upright()) && (self.shown.panel.is_some_and(|p| p.0 == main) || self.shown.menu.as_ref().is_some_and(|p| p.0 == main));
            over || aside || self.shown.previews.as_ref().is_some_and(|p| p.0 == main) || self.shown.switcher == Some(main)
        };
        self.come_out();
        let mut failed = false;
        for s in self.screens.iter_mut() {
            let id = s.m.id;
            let v = View {
                m: &self.m,
                motion: self.motion,
                hot: self.hover.as_ref().filter(|h| h.0 == id).map(|h| &h.1.zone.act),
                panel: self.shown.panel.filter(|p| p.0 == id).map(|p| p.1),
                previews: self.shown.previews.as_ref().filter(|p| p.0 == id).map(|p| p.1.as_str()),
                switcher: self.shown.switcher == Some(id),
                menu: self.shown.menu.as_ref().filter(|p| p.0 == id).map(|p| &p.1),
                carried: self.grip.as_ref().filter(|g| g.screen == id).and_then(|g| g.carried.as_ref().map(|c| (&c.0, g.island, (!g.joined).then_some(c.1)))),
            };
            failed |= s.update(v).is_err();
        }
        if self.m.verse.is_some() {
            self.after(Tick::Verse, 0);
        }
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        self.failures = if failed { self.failures + 1 } else { 0 };
        if failed {
            self.gfx.recover();
            self.after(Tick::Display, 500);
            // Not the device, but something else that does not go away by itself.
            self.broken |= self.failures.is_multiple_of(4) && self.failures < 40;
            self.dirty = self.failures < 40;
        }
        self.look_again();
        // Load the pictures that were missing while painting.
        for k in self.m.pictures.orders() {
            // Remember that it is on its way, or it would be asked for with every repaint.
            self.m.pictures.expect(k.clone());
            let window = self.m.apps.tasks.iter().find(|t| t.id == k).and_then(|t| t.windows.first().copied());
            self.to.loader.load(k, window);
        }
    }

    // Screens.

    /// The main screen.
    pub fn main(&self) -> isize {
        self.screens.iter().find(|s| s.m.primary).or(self.screens.first()).map_or(0, |s| s.m.id)
    }
    pub fn screen(&self, id: isize) -> Option<&Screen> {
        self.screens.iter().find(|s| s.m.id == id)
    }
    /// The screen the user is working on.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let id = util::monitor_at(x, y);
        self.screen(id).map_or(self.main(), |s| s.m.id)
    }
    fn build(&mut self) -> Result<()> {
        let all = self.monitors();
        let there: Vec<_> = all.iter().map(|m| (m.key.as_str(), m.name.as_str())).collect();
        if self.m.settings.adopt(&there) {
            self.keep_settings();
        }
        if self.unnamed < 5 && there.iter().any(|(key, name)| key == name) {
            // Right after the start it may be too early to ask.
            self.unnamed += 1;
            self.after(Tick::Display, 3000);
        }
        self.shown = Shown::default();
        (self.hover, self.over, self.held, self.focus) = (None, None, None, None);
        self.grip = None;
        self.screens.clear();
        let fine = all.iter().map(|m| m.scale * self.m.settings.look.size).fold(1.0, f32::max);
        link::ICON.store((48.0 * fine).ceil() as i32, Relaxed);
        // One that cannot have its bar yet does not keep the others from theirs.
        let mut wrong = None;
        for m in &all {
            match Screen::new(&self.gfx, &self.m, m, self.footing(m, all[0].id)) {
                Ok(s) => self.screens.push(s),
                Err(e) => wrong = Some(e),
            }
        }
        self.name_screens(&all);
        self.veils();
        self.dirty = true;
        self.settle();
        for s in &mut self.screens {
            s.vanish(self.covered.contains(&s.m.id));
        }
        wrong.map_or(Ok(()), Err)
    }
    /// How many pixels at the lower edge belong to somebody else: beside the taskbar of Windows, or whatever is in
    /// its place, the bar stands on it.
    fn footing(&self, m: &Monitor, main: isize) -> i32 {
        if !self.run.trial {
            return 0;
        }
        taskbar::work_area(m.id).or_else(|| taskbar::work_area(main)).map_or(0, |w| (m.y + m.h - w.3).max(0))
    }
    /// The monitors there are. A trial can cut the main one into several, to see how the bars share the work:
    /// `SMOOTHLY_SPLIT=3`.
    fn monitors(&self) -> Vec<Monitor> {
        let mut all = util::monitors();
        for m in all.iter_mut().filter(|m| m.key == m.name) {
            // Windows does not always say. It is still the one that was there a moment ago.
            if let Some(s) = self.screens.iter().find(|s| s.m.id == m.id && s.m.name == m.name) {
                m.key = s.m.key.clone();
            }
        }
        let n = std::env::var("SMOOTHLY_SPLIT").ok().and_then(|n| n.parse::<i32>().ok()).filter(|n| self.run.trial && (2..=4).contains(n));
        match (n, all.first()) {
            (Some(n), Some(main)) => (0..n)
                .map(|i| Monitor {
                    id: if i == 0 { main.id } else { -(i as isize) },
                    name: format!("{} {i}", main.name),
                    key: format!("{} {i}", main.key),
                    x: main.x + main.w / n * i,
                    w: main.w / n,
                    primary: i == 0,
                    ..main.clone()
                })
                .collect(),
            _ => all,
        }
    }
    fn name_screens(&mut self, all: &[Monitor]) {
        let c = &mut self.m.controls;
        let old = std::mem::take(&mut c.screens);
        let named = names(all);
        c.screens = all
            .iter()
            .zip(named)
            .map(|(m, name)| {
                let before = old.iter().find(|s| s.id == m.id);
                let own = self.m.settings.monitors.get(&m.key).map(|o| o.name.clone()).filter(|n| !n.is_empty());
                controls::Screen {
                    device: m.key.clone(),
                    primary: m.primary,
                    id: m.id,
                    name: own.unwrap_or(name),
                    at: rect(m.x as f32, m.y as f32, m.w as f32, m.h as f32),
                    light: before.and_then(|b| b.light),
                    soft: before.is_some_and(|b| b.soft),
                    wall: before.and_then(|b| b.wall.clone()),
                }
            })
            .collect();
        c.screens.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
        let _ = self.to.light.send(power::Cmd::Refresh);
    }
    /// Darken the screens whose own light cannot be changed.
    fn veils(&mut self) {
        for s in &mut self.screens {
            let own = self.m.controls.screens.iter().find(|c| c.id == s.m.id && c.soft);
            s.veil(own.and_then(|c| c.light).unwrap_or(1.0));
        }
    }
    /// Give a screen this brightness. `done`: it has been let go, and is kept.
    pub fn lighten(&mut self, id: isize, v: f32, done: bool) {
        let Some(s) = self.m.controls.screens.iter_mut().find(|s| s.id == id && s.light.is_some()) else { return };
        let device = s.device.clone();
        if s.light != Some(v) {
            s.light = Some(v);
            if s.soft {
                self.veils();
            } else {
                let _ = self.to.light.send(power::Cmd::Set(id, v));
            }
        }
        if done {
            self.set(|s| s.monitors.entry(device).or_default().light = Some(v));
        }
    }
    fn walls(&self) {
        link::walls(&self.link, self.screens.iter().map(|s| s.m.clone()).collect());
    }
    /// Take the keys, and the place of the taskbar.
    fn take_over(&mut self) {
        self.take_keys();
        if self.run.trial {
            // The real icons belong to the taskbar that is there. These can only be looked at.
            return tray::borrow(self.link.post(Msg::Tray));
        }
        taskbar::hide();
        self.after(Tick::Cover, 500);
        // Better before there is a tray of ours in between, but not at any price.
        taskbar::finish(Duration::from_millis(300));
        tray::start(self.link.post(Msg::Tray));
        self.reserve();
    }
    fn take_keys(&self) {
        let k = &self.m.settings.keys;
        let on = !self.run.trial && !self.game;
        // A game keeps the shortcuts, but Win alone, or Ctrl+Esc, always means Start.
        let win_only = !self.run.trial && self.game && k.win;
        keys::WIN_ONLY.store(win_only, Relaxed);
        keys::WIN.store(on && k.win, Relaxed);
        keys::NOTES.store(on && k.win, Relaxed);
        // Nothing can be shown over a game that has the screen to itself.
        let alt_tab = !self.run.trial && !self.alone && k.alt_tab;
        keys::ALT_TAB.store(alt_tab, Relaxed);
        keys::VOLUME.store(on && k.volume, Relaxed);
        // Only for those who have the tools: some of these mean something to Windows.
        let tools = on && self.m.settings.tools.keys && self.screens.iter().any(|s| self.m.settings.islands(&s.m.key, s.m.primary).contains(&Island::Tools));
        keys::TOOLS.store(tools, Relaxed);
        let typing = on && self.tells_language();
        keys::LANGUAGE.store(if typing { 2 } else { 0 }, Relaxed);
        if win_only || alt_tab || on && (k.win || k.volume || tools || typing) {
            keys::start(self.link.post(Msg::Key));
            keys::look_again();
        } else {
            keys::stop();
        }
    }
    /// Keep maximised windows off the bars that are always there.
    fn reserve(&mut self) {
        if self.run.trial {
            return;
        }
        let hides: Vec<bool> = self.screens.iter().map(|s| self.hides(s.m.id)).collect();
        let float = self.m.settings.windows.on && self.m.settings.windows.float;
        self.screens.iter_mut().zip(hides).for_each(|(s, h)| {
            s.float = float;
            s.reserve(!h);
        });
    }
    /// Whether this is one of those screens.
    fn among(&self, which: Which, screen: isize) -> bool {
        match which {
            Which::All => true,
            Which::Main => screen == self.main(),
            Which::Others => screen != self.main(),
        }
    }
    /// Whether the bar of this screen goes away when nobody is near it.
    fn hides(&self, screen: isize) -> bool {
        self.m.settings.hide.on && self.among(self.m.settings.hide.screens, screen)
    }
    /// Whether something keeps the bar of this screen where it is.
    fn needed(&self, screen: isize) -> bool {
        let s = &self.shown;
        let open = [s.panel.map(|p| p.0), s.previews.as_ref().map(|p| p.0), s.switcher, s.menu.as_ref().map(|m| m.0)].contains(&Some(screen));
        let held = self.held.as_ref().is_some_and(|h| h.screen == screen) || self.grip.as_ref().is_some_and(|g| g.screen == screen);
        let told = !self.m.notes.toasts.is_empty() || self.m.pill.flash.is_some();
        !self.hides(screen) || open || held || self.m.settings.hide.notices && told
    }
    /// Bring back every bar that is needed.
    fn come_out(&mut self) {
        let back: Vec<isize> = self.screens.iter().filter(|s| s.tucked() && self.needed(s.m.id)).map(|s| s.m.id).collect();
        for s in self.screens.iter_mut().filter(|s| back.contains(&s.m.id)) {
            let _ = s.tuck(false, self.motion);
        }
        if !back.is_empty() {
            self.after(Tick::Stats, 0);
            self.listen();
        }
    }
    /// Hide the bars nobody is near, and bring back the one somebody comes to.
    fn hide(&mut self) {
        /// Between two looks: close to a bar, further away, and with nobody to see it.
        const LOOKS: [u64; 3] = [30, 110, 1000];
        /// So close is close.
        const CLOSE: f32 = 220.0;
        let h = self.m.settings.hide.clone();
        if !h.on {
            return self.come_out();
        }
        let (now, at) = (Instant::now(), util::cursor());
        let needed: Vec<bool> = self.screens.iter().map(|s| self.needed(s.m.id)).collect();
        let (mut next, mut changed) = (LOOKS[1], false);
        let hides: Vec<bool> = self.screens.iter().map(|s| self.hides(s.m.id)).collect();
        for ((s, needed), hides) in self.screens.iter_mut().zip(needed).zip(hides).filter(|s| !s.0 .0.gone()) {
            if needed || s.near(at, h.reach, 0.0) {
                changed |= s.tucked();
                s.alone = None;
                let _ = s.tuck(false, self.motion);
            } else if !s.tucked() {
                let since = *s.alone.get_or_insert(now);
                if now - since >= Duration::from_secs_f32(h.after) {
                    let _ = s.tuck(true, self.motion);
                    changed = true;
                }
            }
            // One that is always there needs nobody to look after it.
            if hides && (!s.tucked() || s.near(at, h.reach, CLOSE)) {
                next = LOOKS[0];
            }
        }
        if changed {
            (self.dirty, self.over) = (true, None);
            self.after(Tick::Stats, 0);
            self.listen();
        }
        self.after(Tick::Hide, if self.visible { next } else { LOOKS[2] });
    }
    /// Whether the language of the keyboard is on any bar.
    fn tells_language(&self) -> bool {
        self.screens.iter().any(|s| self.m.settings.islands(&s.m.key, s.m.primary).contains(&Island::Language))
    }
    /// See what the window in front is typed into with.
    pub fn look_at_keyboard(&self) {
        let front = self.front();
        if front != 0 && !self.ours(front) && self.tells_language() {
            let _ = self.to.keyboard.send(keyboard::Ask::Look(front));
        }
    }
    fn leave(&mut self) {
        // From now on nobody is told that this copy is running, so another one can take its place.
        win::destroy(self.host);
        self.put_away();
        film::end_all(Duration::from_secs(5));
        self.keep_timer();
        // For whoever takes over: programs say it once, and not again to the next one.
        if !self.run.trial {
            let _ = store::save(&file(NEWS), &self.m.badges.unread.to_keep(util::now()));
        }
        self.writer.finish();
        let _ = self.to.notes.send(notify::Cmd::Stop);
        audio::stop_listening();
        keys::stop();
        tray::stop();
        self.screens.clear();
        if !self.run.trial {
            taskbar::give_back(Duration::from_secs(2));
        }
    }

    // Settings.

    /// Everything that follows from the settings and does not belong to a screen.
    fn look_changed(&mut self) {
        let s = &self.m.settings;
        lang::set(s.look.language);
        self.m.theme = Theme::new(s.look.radius, s.look.accent(), s.look.tint);
        self.gfx.shared.set_family(&s.look.font);
        self.motion = Motion {
            style: if s.look.motion == Feel::Calm { Style::Calm } else { Style::Springy },
            speed: match s.look.speed {
                Pace::Relaxed => Speed::Relaxed,
                Pace::Normal => Speed::Normal,
                Pace::Snappy => Speed::Snappy,
            },
            reduced: !util::system_look().animations,
        };
        self.m.calendar.place = s.clock.place.or_else(util::home_place);
        self.frame_windows();
    }
    /// Have the windows of all apps look as the settings say.
    fn frame_windows(&self) {
        let (s, th) = (&self.m.settings, &self.m.theme);
        let w = &s.windows;
        let soft = (w.outline != Outline::None).then(|| th.text.alpha(0.2));
        frames::set(w.on.then(|| frames::Style {
            radius: s.look.radius,
            size: s.look.size,
            ring: w.frame.width(),
            glass: th.glass,
            line: soft,
            front: if w.outline == Outline::Accent { Some(th.accent) } else { soft },
            float: w.float && !self.run.trial,
        }));
    }
    /// Change the settings, and keep them.
    pub fn set(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.m.settings.clone();
        change(&mut self.m.settings);
        if self.m.settings != before {
            self.keep_settings();
            self.apply(&before);
            if self.m.settings.look.size != before.look.size {
                self.resize(true);
            }
        }
    }
    /// Write them down even if nothing has changed.
    pub fn keep_settings(&mut self) {
        let text = self.m.settings.text();
        // Nothing is written over what is there if this goes wrong.
        if text.is_empty() {
            return;
        }
        let old = std::mem::replace(&mut self.written, text.clone());
        self.writes.push(old);
        let text = text.into_bytes();
        let _ = self.writer.write(file(SETTINGS), text.clone());
        // One after the other, so that a power cut can only hit one of them.
        let _ = self.writer.write(file(SOUND), text);
    }
    /// Change them as something is being dragged; they are kept once it is let go.
    pub fn turn(&mut self, change: impl FnOnce(&mut Settings), done: bool) {
        let before = self.m.settings.clone();
        change(&mut self.m.settings);
        if self.m.settings != before {
            self.apply(&before);
        }
        if done {
            self.resize(true);
        }
        if done && self.m.settings.text() != self.written {
            self.keep_settings();
        }
    }
    fn apply(&mut self, before: &Settings) {
        let now = &self.m.settings;
        let (a, b) = (&now.look, &before.look);
        let (sized, words) = (a.size != b.size, a.font != b.font || a.language != b.language);
        let (look, keys) = (now.look != before.look || now.bar.gap != before.bar.gap, now.keys != before.keys);
        let names = |s: &Settings| s.monitors.iter().map(|m| (m.0.clone(), m.1.name.clone())).filter(|m| !m.1.is_empty()).collect::<Vec<_>>();
        let named = names(now) != names(before);
        let tasks = now.tasks != before.tasks;
        let hides = now.hide != before.hide;
        let windows = now.windows != before.windows;
        let tools = now.tools != before.tools || now.bar.islands != before.bar.islands || now.monitors != before.monitors;
        if now.volume.output != before.volume.output {
            let _ = self.to.audio.send(audio::Cmd::Control(now.volume.output.clone()));
        }
        let custom = now.custom != before.custom || now.bar.islands != before.bar.islands || now.monitors != before.monitors;
        self.dirty = true;
        if look || named || now.clock.place != before.clock.place {
            self.look_changed();
        }
        if named || words {
            let all = self.monitors();
            self.name_screens(&all);
        }
        if words {
            self.screens.iter_mut().for_each(|s| s.stale());
        }
        if sized {
            self.resize(false);
        }
        if look {
            let m = &self.m;
            for s in &mut self.screens {
                if let Err(e) = s.restyle(m) {
                    eprintln!("{e}");
                }
            }
        }
        if keys || tools {
            self.take_keys();
        }
        if tasks {
            self.after(Tick::Jobs, 0);
        }
        self.after(Tick::Idle, 0);
        self.after(Tick::Hide, 0);
        self.after(Tick::Typing, 0);
        if windows {
            self.frame_windows();
        }
        if hides || windows {
            self.reserve();
        }
        self.listen();
        if custom {
            self.later(Tick::Custom, 0);
        }
        self.windows();
    }
    /// Have the screens take on the size that is set. `done`: nobody is still trying out others.
    fn resize(&mut self, done: bool) {
        let m = &self.m;
        for s in &mut self.screens {
            if let Err(e) = s.resize(m, done) {
                eprintln!("{e}");
            }
        }
        if done {
            // Icons are read as large as they are shown.
            let fine = self.screens.iter().map(|s| s.m.scale * m.settings.look.size).fold(1.0, f32::max);
            let now = (48.0 * fine).ceil() as i32;
            if now > link::ICON.swap(now, Relaxed) {
                self.m.pictures.renew();
            }
        }
        self.dirty = true;
    }
    fn rebuild(&mut self) {
        let open = self.shown.panel;
        if let Err(e) = self.build() {
            // Without a bar there is no way to anything, so this goes on until there is one.
            eprintln!("{e}");
            self.gfx.recover();
            self.after(Tick::Display, 1500);
        }
        self.reserve();
        self.after(Tick::Hide, 0);
        // What is on the bars may be on another screen now, or on none.
        self.after(Tick::Typing, 0);
        self.take_keys();
        // What was open comes back, as long as its screen does.
        match open {
            Some(p) if self.screen(p.0).is_some() => {
                self.shown.panel = Some(p);
                if let Some(s) = self.screen(p.0) {
                    win::focus(s.input);
                }
            }
            Some(p) => self.closed(p.1),
            None => {}
        }
    }
    fn data_changed(&mut self) {
        // Editors take a file away for a moment while they save it.
        let Some(now) = store::read(&file(SETTINGS)) else { return };
        if now == self.written {
            return self.writes.clear();
        }
        if self.writes.contains(&now) {
            return;
        }
        let Some(new) = Settings::understood(&now) else {
            // Everything stays as it is, and what somebody wrote is kept where the next change does not reach it.
            let _ = store::keep_bad(&file(SETTINGS), true);
            // That copy is another change in this folder, but this text has been seen by then.
            self.written = now;
            return self.say(Icon::Settings, t("Los ajustes tienen un error", "The settings have a mistake"));
        };
        self.writes.clear();
        let before = std::mem::replace(&mut self.m.settings, new);
        self.written = now;
        if self.m.settings != before {
            self.apply(&before);
            self.resize(true);
        }
    }
    pub fn keep_timer(&self) {
        let _ = self.writer.save(file(TIMER), &self.m.timer.keep(self.clock(), util::now()));
    }
    pub fn keep_habits(&self) {
        let _ = self.writer.save(file(HABITS), &self.m.start.habits);
    }

    // Windows and apps.

    pub fn windows(&mut self) {
        let list = self.lister.list();
        let s = &self.m.settings.bar;
        for exe in self.m.apps.see(list, s.pins.as_ref(), &s.hidden) {
            self.m.apps.names.insert(exe.clone(), util::file_stem(&exe));
            link::describe(&self.link, exe);
        }
        self.m.apps.recent.retain(|h| wins::exists(*h));
        self.activated();
        self.count();
        if self.shown.previews.as_ref().is_some_and(|p| !self.shows(&p.1)) {
            self.shown.previews = None;
        }
        self.dirty = true;
    }
    /// Whether there is anything to show for an app, or for what takes a while.
    pub fn shows(&self, id: &str) -> bool {
        if id == jobs::ALL {
            jobs::bubbles(&self.m)
        } else {
            !self.m.apps.windows_of(id).is_empty()
        }
    }
    /// See what has not been read in which app.
    pub fn count(&mut self) {
        let m = &mut self.m;
        let now = util::now();
        let (a, b) = (&m.apps, &mut m.badges);
        // What comes in while one looks at it has been seen.
        if let Some(front) = a.owner.get(&a.active) {
            b.unread.looked(front, now);
        }
        b.unread.signs.retain(|s| wins::exists(s.window));
        let programs: Vec<u32> = m.controls.tray.iter().map(tray::owner_pid).collect();
        let titles = wins::titles(&programs);
        if !self.run.trial {
            titles.iter().filter(|w| !b.greeted.contains(&w.0)).for_each(|w| wins::has_button(w.0));
        }
        b.greeted = titles.iter().map(|w| w.0).collect();
        b.tray = m.controls.tray_of.iter().map(|exe| (!exe.is_empty()).then(|| a.of_program(0, exe))).collect();
        let signs: Vec<(String, unread::Sign)> = b.unread.signs.iter().map(|s| (a.of_program(s.window, &s.exe), s.clone())).collect();
        let kept: Vec<(String, Told)> = b.kept.iter().map(|(app, t)| (a.of_sender(app, ""), *t)).collect();
        let mut senders: HashMap<&str, String> = HashMap::new();
        let mut notes: Vec<(String, i64)> = vec![];
        for n in m.notes.all.iter().map(|n| &n.note).filter(|n| !n.aumid.is_empty()) {
            notes.push((senders.entry(&n.aumid).or_insert_with(|| a.of_sender(&n.aumid, &n.app)).clone(), n.at));
        }
        let mut apps: Vec<&String> = a.tasks.iter().map(|t| &t.id).chain(b.tray.iter().flatten()).collect();
        apps.sort();
        apps.dedup();
        let mut all = HashMap::new();
        for app in apps {
            let name = a.name(app);
            let behind = b.tray.iter().zip(&programs).filter(|(t, _)| t.as_ref() == Some(app)).flat_map(|(_, p)| titles.iter().filter(move |t| t.1 == *p)).map(|t| &t.2);
            let title = a.windows_of(app).into_iter().map(|w| &w.title).chain(behind).filter_map(|t| unread::of_title(t, &name)).max();
            let title = title.filter(|_| {
                let exes = || a.windows_of(app).iter().map(|w| w.exe.clone()).collect::<Vec<_>>();
                !*b.browsers.entry(app.clone()).or_insert_with(|| who::is_browser(&name, &exes()))
            });
            if title.is_some() {
                b.titled.insert(app.clone());
            } else if b.titled.remove(app) {
                // It was read, here or on the phone.
                b.unread.looked(app, now);
            }
            let own = signs.iter().filter(|s| s.0 == *app).map(|s| &s.1);
            let badge = kept.iter().filter(|k| k.0 == *app).map(|k| k.1).max();
            let told = b.unread.of(app, own, badge, title, notes.iter().filter(|n| n.0 == *app).map(|n| n.1));
            if told != Told::Nothing {
                all.insert(app.clone(), told);
            }
        }
        if b.now != all {
            b.now = all;
            self.dirty = true;
        }
    }
    /// A program says how far one of its windows is.
    fn progress(&mut self, window: isize, said: Said) {
        let now = self.clock();
        let a = &self.m.apps;
        let who = || {
            let exe = util::process_path(wins::pid(hwnd(window))).unwrap_or_default();
            let root = wins::root_owner(window);
            let known = [window, root].iter().find_map(|h| a.owner.get(h).cloned());
            let app = known.unwrap_or_else(|| a.installed.iter().find(|i| i.target.eq_ignore_ascii_case(&exe)).map_or(exe.clone(), |i| i.id.clone()));
            (app, work_of(&exe), String::new())
        };
        self.m.jobs.hear(window, said, now, who);
        // Some say it a hundred times a second.
        self.after(Tick::Jobs, 90);
    }
    /// The agents that are at work count as well.
    fn employ(&mut self) {
        let now = self.clock();
        let m = &mut self.m;
        let Some(app) = m.apps.tasks.iter().find(|t| m.apps.name(&t.id).starts_with("T3 Code")).map(|t| t.id.clone()) else { return m.jobs.agents("", now, &[], &[]) };
        // One that waits for an answer is not done.
        let at = |p: Phase| matches!(p, Phase::Working | Phase::Question | Phase::Approval);
        let busy: Vec<(String, String)> = m.ai.agents.iter().filter(|a| at(a.phase)).map(|a| (a.id.clone(), a.title.clone())).collect();
        let failed: Vec<String> = m.ai.agents.iter().filter(|a| a.phase == Phase::Failed).map(|a| a.id.clone()).collect();
        m.jobs.agents(&app, now, &busy, &failed);
        self.after(Tick::Jobs, 0);
    }
    /// Whether the island of the music is to be seen on any screen.
    fn sees_music(&self) -> bool {
        let has = |x: &Screen| self.m.settings.islands(&x.m.key, x.m.primary).contains(&Island::Pill) && !self.m.rest.screens.contains(&x.m.id);
        self.visible && self.screens.iter().any(|x| !x.gone() && !x.tucked() && has(x))
    }
    /// The screen that shows the line that is sung on a strip: the one that was chosen, the main one, or else one that has the island of the music.
    fn stage_of_verse(&self) -> Option<isize> {
        if !self.visible || !crate::modules::verse::wanted(&self.m) {
            return None;
        }
        // One that was chosen has it even beside a game, but not in front of something in full screen.
        if let Some(s) = self.screens.iter().find(|s| s.m.key == self.m.settings.lyrics.screen) {
            return (!s.gone()).then_some(s.m.id);
        }
        if self.game {
            return None;
        }
        let free = || self.screens.iter().filter(|s| !s.gone());
        let has = |s: &&Screen| self.m.settings.islands(&s.m.key, s.m.primary).contains(&Island::Pill);
        let main = |s: &&Screen| s.m.primary;
        free().find(|s| main(s) && has(s)).or_else(|| free().find(has)).or_else(|| free().find(main)).map(|s| s.m.id)
    }
    /// Keep the strip with the lyrics out of the way of the pointer.
    fn look_at_verse(&mut self) {
        let (at, motion) = (util::cursor(), self.motion);
        let next = self.screens.iter_mut().filter_map(|s| s.look_at_verse(at, motion)).min();
        if let Some(ms) = next.filter(|_| self.visible) {
            self.after(Tick::Verse, ms);
        }
    }
    /// Find the words of what plays and go along with them, but only while somebody sees them.
    fn sing(&mut self) {
        let now = Instant::now();
        self.cancel(Tick::Line);
        self.m.lyrics.hear(self.m.media.track.as_ref(), now);
        let s = &self.m.settings.lyrics;
        let panel = s.panel && self.visible && self.shown.panel.is_some_and(|p| p.1 == Panel::Music);
        let island = s.island && self.m.media.playing() && self.sees_music();
        if !s.agreed || !(panel || island || self.m.verse.is_some()) {
            return self.cancel(Tick::Lyrics);
        }
        if let (Some(due), Some(track)) = (self.m.lyrics.due(), &self.m.media.track) {
            if due <= now {
                let ask = self.m.lyrics.ask(track);
                let exes = self.programs_of(&ask.app);
                crate::asking::look(&self.link, ask, exes);
            } else {
                self.later(Tick::Lyrics, (due - now).as_millis() as u64 + 1);
            }
        }
        let sign = self.m.lyrics.sign(now).filter(|_| panel);
        if let Some(next) = [sign, crate::modules::lyrics::next(&self.m)].into_iter().flatten().min() {
            self.later(Tick::Line, next.as_millis() as u64 + 1);
        }
    }
    /// Follow what can be heard, as long as there is somebody to see it.
    fn listen(&mut self) {
        let s = &self.m.settings.cover;
        let held = s.rests_in_games && self.game || s.rests_on_battery && power::battery().is_some_and(|b| !b.plugged);
        let seen = !self.motion.reduced && self.sees_music();
        let on = s.on && !held && seen && self.m.media.playing();
        let to = self.m.media.track.as_ref().filter(|_| on).map(|t| (t.app.clone(), s.late));
        if to == self.hears {
            return;
        }
        self.hears = to.clone();
        match to {
            Some((app, late)) => {
                let exes = self.programs_of(&app);
                audio::listen(audio::Player { app, exes, late: Duration::from_secs_f32(late) }, self.link.post(Msg::Beat))
            }
            None => audio::stop_listening(),
        }
    }
    /// Become one quiet piece once nobody has touched anything for a while, and come back as soon as somebody does.
    fn look_for_somebody(&mut self) {
        let r = self.m.settings.rest.clone();
        let idle = util::idle_seconds() as f32;
        // Many programs keep the screen on while they work. Only with something that plays or fills a screen is it being watched.
        let film = !self.covered.is_empty() || self.m.media.track.as_ref().is_some_and(|t| t.playing);
        let watched = r.waits_for_video && (self.game || self.busy_with_tool() || film && self.m.tools.awake.is_none() && power::watched());
        let busy = self.shown != Shown::default() || self.held.is_some() || self.grip.is_some() || !self.visible;
        let rests = !self.m.rest.screens.is_empty();
        if !r.on || watched || busy || idle < r.minutes * 60.0 {
            if rests {
                (self.m.rest.screens, self.m.rest.notice) = (vec![], None);
                self.dirty = true;
                self.listen();
            }
            if r.on {
                let left = ((r.minutes * 60.0 - idle).max(1.0) * 1000.0) as u64;
                self.after(Tick::Idle, if watched || busy { left.max(5000) } else { left });
            }
            return;
        }
        if !rests {
            self.m.rest.screens = self.screens.iter().map(|s| s.m.id).filter(|s| self.among(r.screens, *s)).collect();
            self.m.rest.shift = 0.0;
            (self.m.notes.near, self.hover, self.over) = (false, None, None);
            self.dirty = true;
            self.listen();
        }
        self.after(Tick::Idle, BACK);
    }
    /// Is this one of our windows that takes clicks?
    pub fn ours(&self, h: isize) -> bool {
        self.screens.iter().any(|s| s.input == h)
    }
    fn activated(&mut self) {
        let front = self.front();
        // While a panel has the keyboard, or a menu over it, the app it was opened over is still the one in use.
        if self.ours(front) || self.guest.is_some() {
            return;
        }
        let a = &mut self.m.apps;
        let known = [front, wins::root_owner(front)].into_iter().find(|h| a.owner.contains_key(h)).unwrap_or(0);
        if known != 0 {
            tasks::used(&mut a.recent, known);
        }
        let was = std::mem::replace(&mut a.active, known);
        if was != known {
            let of = |h| a.owner.get(&h).cloned();
            // Until now, and from now on.
            for app in [of(was), of(known)].into_iter().flatten() {
                self.m.badges.unread.looked(&app, util::now());
            }
            self.count();
            self.dirty = true;
        }
        self.look_at_keyboard();
    }
    /// Step aside on screens where something covers everything.
    fn look_around(&mut self) {
        self.look_front();
        let front = self.front();
        let behind = wins::behind_desktop();
        let sight = |w: &&wins::Win| !w.minimized && !behind.contains(&w.hwnd);
        let all = &self.m.apps.windows;
        let mut covered = vec![];
        for s in &self.screens {
            // What is in front on that screen decides, not only what has the keyboard.
            let top = all.iter().filter(sight).find(|w| w.monitor == s.m.id).map(|w| w.hwnd);
            if [Some(front).filter(|h| !behind.contains(h)), top].into_iter().flatten().any(|h| wins::fullscreen(h) == Some(s.m.id)) {
                covered.push(s.m.id);
            }
        }
        let game = !covered.is_empty() && {
            let exe = all.iter().find(|w| w.hwnd == front).map(|w| w.exe.to_lowercase()).unwrap_or_default();
            wins::fullscreen(front).is_some() && (exe.contains(r"\steamapps\common\") || wins::listed_game(&exe)) || wins::game_running()
        };
        let alone = game && wins::game_running();
        if (game, alone) != (self.game, self.alone) {
            (self.game, self.alone) = (game, alone);
            self.take_keys();
        }
        if covered != self.covered {
            if self.shown.panel.is_some_and(|p| covered.contains(&p.0)) {
                self.close(false);
            }
            self.covered = covered;
            self.dirty = true;
        }
        self.listen();
        let called = |s: isize| self.shown.panel.is_some_and(|p| p.0 == s) || self.shown.switcher == Some(s);
        for s in &mut self.screens {
            let on = self.covered.contains(&s.m.id) && !called(s.m.id);
            s.vanish(on);
        }
    }

    // What happens.

    fn event(&mut self, e: Ev) {
        if self.overlaid(&e) {
            return;
        }
        match e {
            Ev::Active(h, on) => {
                // Clicking anywhere else closes what is open. On another screen the keyboard has only gone there.
                let is = |s: isize| self.screen(s).is_none_or(|s| s.input == h);
                let (panel, menu) = (self.shown.panel.is_some_and(|p| is(p.0)), self.shown.menu.as_ref().is_some_and(|m| is(m.0)));
                // It may have come back since.
                let on = on || self.ours(wins::foreground());
                if !on && menu {
                    self.shown.menu = None;
                    self.dirty = true;
                }
                if !on && panel && self.guest.is_none() {
                    self.close(false);
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Settings(_) => {
                let before = self.motion;
                self.look_changed();
                if self.motion != before {
                    self.dirty = true;
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => self.after(Tick::Display, 400),
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.after(Tick::Minute, 0);
                self.later(Tick::Limits, 8000);
                let _ = self.to.net.send(net::Cmd::Refresh);
                keys::renew();
            }
            Ev::Visible(on) => {
                self.visible = on;
                if on {
                    keys::renew();
                    self.after(Tick::Display, 1500);
                    for t in [Tick::Look, Tick::Minute, Tick::Stats, Tick::Second, Tick::Agents, Tick::Custom] {
                        self.later(t, 0);
                    }
                }
            }
            Ev::Power => {}
            Ev::Explorer => {
                // A new taskbar knows nothing about the old one, nor about our strips.
                if !self.run.trial {
                    taskbar::cover_again();
                    self.screens.iter_mut().for_each(|s| s.forget_strips());
                    self.reserve();
                    self.after(Tick::Cover, 1500);
                }
            }
            Ev::Strip => self.screens.iter_mut().for_each(|s| s.reserve_again()),
            Ev::Ending => {
                self.keep_timer();
                self.writer.finish();
            }
            Ev::Call(Call::Quit) => self.quit = true,
            Ev::Aside => (self.aside, self.quit) = (true, true),
            Ev::Call(Call::Show) => self.open(Panel::Start, self.here()),
            e => self.input(e),
        }
    }
    /// A program was asked for the menu of its icon. The panel waits behind it.
    fn attend(&mut self) {
        let Some(mut g) = self.guest.take() else { return };
        let Some((screen, Panel::Tray)) = self.shown.panel else { return };
        let front = wins::foreground();
        let waited = g.since.elapsed().as_millis();
        // Its window may not have the keyboard, or be below ours.
        let new: Vec<isize> = wins::popups(&g.family).into_iter().filter(|h| !g.known.contains(h)).collect();
        if !new.is_empty() || g.family.iter().any(|p| wins::menu_of(*p, |_| true)) {
            (g.shown, g.gone) = (true, 0);
            for h in new {
                if !g.raised.contains(&h) {
                    wins::raise(h);
                    g.raised.push(h);
                }
            }
        } else if g.shown {
            // One menu may give way to the next.
            g.gone += 1;
        }
        let ours = self.ours(front);
        // Somebody has gone to another window, or the program shows its own.
        let left = !ours && front != g.front && waited > 250 && (wins::stays(front) || wins::of_desktop(front));
        if g.gone < 2 && (g.shown || !left && waited < 5000) {
            self.guest = Some(g);
            return self.after(Tick::Guest, 100);
        }
        self.activated();
        if ours {
            return;
        }
        // It was closed without going anywhere else: back to the panel.
        let here = !left || self.over.is_some_and(|o| o.0 == screen);
        match self.screen(screen).filter(|_| g.shown && here) {
            Some(s) => win::focus(s.input),
            None => self.close(false),
        }
    }
    /// Who is in front, apart from the window that holds the keyboard for a moment, see `keys`.
    pub fn front(&self) -> isize {
        let h = wins::foreground();
        if h == 0 || h == keys::holder() {
            self.front
        } else {
            h
        }
    }
    /// Remember who came to the front.
    fn look_front(&mut self) {
        let h = self.front();
        if h != self.front && !self.ours(h) && !wins::start_host(h) {
            self.front = h;
        }
    }
    /// The keyboard was taken from somebody for a shortcut, and nothing came of it that wants it.
    fn hand_back(&mut self) {
        let h = wins::foreground();
        if h != 0 && h == keys::holder() && self.shown.panel.is_none() && self.shown.switcher.is_none() && self.m.switcher.windows.is_empty() && !keys::give(self.front) {
            wins::front(self.front);
        }
    }
    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        /// The title or the icon of a window is another one.
        const REDRAW: u32 = 6;
        if ACTIVATED.contains(&code) && self.guest.is_some() {
            // Nothing of ours goes above its menu.
            self.activated();
        } else if ACTIVATED.contains(&code) {
            self.look_front();
            self.activated();
            let front = self.front();
            // A panel that never got the keyboard does not hear that it has gone elsewhere.
            if front != self.before && !self.ours(front) {
                if self.shown.menu.take().is_some() {
                    self.dirty = true;
                }
                if self.shown.panel.is_some() {
                    self.close(false);
                }
            }
            // Nothing of ours goes above what has just taken the whole screen: a game may lose it again over that.
            let full = wins::fullscreen(front);
            self.screens.iter().filter(|s| full != Some(s.m.id)).for_each(|s| s.raise());
            self.raise_tools();
        }
        // Some programs count in their title, many times a second. A window that is not known yet cannot wait.
        let only_words = code == REDRAW && self.m.apps.owner.contains_key(&h);
        self.after(Tick::Windows, if only_words { 500 } else { 40 });
    }

    fn message(&mut self, m: Msg) {
        match m {
            Msg::Nothing => return,
            Msg::Shot(s) => self.taken(s),
            Msg::Words(s) => self.words(s),
            Msg::Code(s) => self.code(s),
            Msg::Filmed(n, f) => self.filmed(n, f),
            Msg::Player(way) => return self.go_to_player(way),
            Msg::Key(k) => return self.key_of_windows(k),
            // One may still be on its way when nobody listens any more.
            Msg::Beat(v) => return self.screens.iter().filter(|_| self.hears.is_some()).for_each(|s| s.beat(v)),
            Msg::Track(t) => {
                self.m.media.hear(t);
                self.listen();
                self.later(Tick::Second, 0);
            }
            Msg::Lyrics(song, length, said) => {
                let luck = (Instant::now() - self.since).subsec_micros() as f64 / 1e6;
                self.m.lyrics.learn(song, length, said, luck, Instant::now());
            }
            Msg::Sound(mut s) => {
                // What is being dragged is ahead of what Windows says.
                match self.held.as_ref().map(|h| &h.act) {
                    Some(Act::Volume) => s.volume = self.m.controls.sound.volume,
                    Some(Act::AppVolume(exe)) => {
                        let was = |l: &[audio::Session]| l.iter().find(|x| x.exe == *exe).map(|x| x.volume);
                        if let (Some(v), Some(x)) = (was(&self.m.controls.sound.sessions), s.sessions.iter_mut().find(|x| x.exe == *exe)) {
                            x.volume = v;
                        }
                    }
                    _ => {}
                }
                if self.m.controls.sound == s {
                    return;
                }
                let turned = (s.turned.0 != self.m.controls.sound.turned.0).then(|| s.turned.1.clone());
                self.m.controls.sound = s;
                match turned {
                    Some(Some((exe, volume))) => self.show_volume_of(exe, volume),
                    // It plays, but not here: on a speaker or a phone that it only controls.
                    Some(None) if self.m.media.playing() => self.say(Icon::Music, t("Lo que suena no usa el sonido de este PC", "What plays does not use the sound of this PC")),
                    Some(None) => self.show_volume(),
                    None => {}
                }
            }
            Msg::Net(mut n) => {
                // It was read before the last switch was used.
                if n.switched < self.m.controls.switched {
                    n.keep_switches(&self.m.controls.net);
                }
                if self.m.controls.net == n {
                    return;
                }
                self.m.controls.net = n;
            }
            Msg::Keyboard(k) => {
                if self.m.keyboard == k {
                    return;
                }
                self.m.keyboard = k;
            }
            Msg::Lights(l) => {
                if self.held.as_ref().is_some_and(|h| matches!(h.act, Act::Brightness(_))) {
                    return;
                }
                for s in &mut self.m.controls.screens {
                    let kept = self.m.settings.monitors.get(&s.device).and_then(|m| m.light).unwrap_or(1.0);
                    match l.iter().find(|x| x.monitor == s.id) {
                        Some(x) => (s.light, s.soft) = (Some(x.level.unwrap_or(kept)), false),
                        // It has answered before and will again.
                        None if s.light.is_some() && !s.soft => {}
                        None => (s.light, s.soft) = (Some(kept), true),
                    }
                }
                self.veils();
            }
            Msg::Notes(notify::Event::Denied) => self.m.notes.denied = true,
            Msg::Notes(notify::Event::All(mut all, fresh)) => {
                // Windows knows nothing of what the icons say, so its list is without that.
                let own = self.m.notes.all.iter().map(|n| &n.note).filter(|n| n.id > BALLOONS && !all.iter().any(|a| a.id == n.id));
                let own: Vec<_> = own.cloned().collect();
                all.extend(own);
                self.m.notes.denied = false;
                let n = &self.m.settings.notices;
                let quiet = n.do_not_disturb || n.alerts == Alerts::Dot;
                let millis = (n.seconds * 1000.0) as i64;
                let open = self.shown.panel.is_some_and(|p| p.1 == Panel::Calendar);
                if self.m.notes.hear(all, &fresh, quiet, open, millis) {
                    if !self.m.rest.screens.is_empty() && self.m.settings.rest.shows.contains(&Glimpse::Notices) {
                        self.m.rest.notice = self.m.notes.newest().map(|n| n.note.id);
                        self.later(Tick::Told, TELLS);
                    }
                    self.after(Tick::Toasts, TOASTS);
                }
                self.count();
            }
            Msg::Notes(notify::Event::Badges(all)) => {
                self.m.badges.kept = all.into_iter().filter_map(|(app, v)| Some((app, unread::of_badge(&v)?))).collect();
                self.count();
            }
            Msg::Tray(tray::Event::Sign(h, words)) => {
                let window = wins::root_owner(h);
                let process = wins::pid(hwnd(window));
                let exe = util::process_path(process).unwrap_or_default();
                let told = words.map_or(Some(Told::Nothing), |w| unread::of_sign(&w, &exe));
                if self.m.badges.unread.sign(window, process, exe.clone(), told) {
                    let app = self.m.apps.of_program(window, &exe);
                    self.m.badges.unread.looked(&app, util::now());
                }
                self.count();
            }
            Msg::Tray(tray::Event::Progress(h, said)) => return self.progress(h, said),
            Msg::Tray(tray::Event::Icons(all)) => {
                let c = &mut self.m.controls;
                let all: Vec<tray::Icon> = all.into_iter().filter(|i| i.available()).collect();
                if c.tray == all {
                    return;
                }
                // Some are drawn in black, for a light taskbar.
                let art = |i: &tray::Icon| i.image.as_ref().map(|p| image::for_dark(p).unwrap_or_else(|| p.as_ref().clone())).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                // The same picture stays the same, so nothing is painted again.
                let kept = |i: &tray::Icon| c.tray.iter().position(|o| o.image.is_some() && o.image == i.image).and_then(|n| c.tray_art.get(n).cloned().flatten());
                c.tray_art = all.iter().map(|i| kept(i).or_else(|| art(i))).collect();
                c.tray_of = all.iter().map(|i| i.program()).collect();
                c.tray = all;
                for exe in self.m.controls.tray_of.clone() {
                    if !exe.is_empty() && !self.m.apps.names.contains_key(&exe) {
                        self.m.apps.names.insert(exe.clone(), util::file_stem(&exe));
                        link::describe(&self.link, exe);
                    }
                }
                // Many draw a number into their icon. What they write in their title comes at about the same time.
                self.after(Tick::Count, 250);
            }
            Msg::Tray(tray::Event::Balloon { hwnd, title, body, icon }) => {
                let exe = util::process_path(tray::window_pid(hwnd)).unwrap_or_default();
                let app = self.m.apps.installed.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                return self.notify(notify::Note { id: 0, app: self.m.apps.name(&app), aumid: app, title, body, at: util::now(), face: None, link: None, source: None, tray: icon });
            }
            Msg::Windows(wins::Change::List) => return self.after(Tick::Windows, 60),
            Msg::Windows(wins::Change::Foreground) => {
                self.look_front();
                self.activated();
                return self.after(Tick::Look, 60);
            }
            Msg::Windows(wins::Change::Taskbar) if !self.run.trial => {
                taskbar::cover();
                return self.after(Tick::Cover, 300);
            }
            Msg::Windows(_) => return,
            Msg::Stats(s, g, top) => self.m.performance.hear(s, g, top),
            // What was there before is better than nothing.
            Msg::Picture(k, None) => self.m.pictures.expect(k),
            Msg::Picture(k, p) => self.m.pictures.put(k, p),
            Msg::Pins(p) => {
                self.m.apps.shortcuts = p;
                return self.windows();
            }
            Msg::Apps(all, used) => {
                (self.m.apps.installed, self.m.start.used) = (all, used);
                return self.windows();
            }
            Msg::AppsChanged => return link::apps(&self.link),
            Msg::Name(exe, name) => {
                if name.is_empty() {
                    return;
                }
                self.m.apps.names.insert(exe, name);
            }
            Msg::Recent(all) => {
                let new: Vec<Recent> = all.into_iter().map(|(name, path)| Recent { name, path }).collect();
                for old in self.m.start.recent.iter().filter(|r| !new.contains(r)) {
                    self.m.pictures.forget(&format!("preview:{}", old.path));
                }
                self.m.start.recent = new;
            }
            Msg::Limits(all) => self.m.ai.plans = all,
            Msg::Agents(all) => {
                self.m.ai.agents = all.unwrap_or_default();
                self.employ();
            }
            Msg::Custom(c) => {
                if self.m.custom == c {
                    return;
                }
                self.m.custom = c;
            }
            Msg::Files(q, found) => {
                if q != self.m.start.query() {
                    return;
                }
                self.m.start.files = found;
                self.m.start.look_again(&self.m.apps, &self.m.settings);
            }
            Msg::DesktopChanged => return self.walls(),
            Msg::Walls(all) => {
                for (id, p) in all {
                    if let Some(s) = self.m.controls.screens.iter_mut().find(|s| s.id == id) {
                        s.wall = Some(Bitmap::new(p.w, p.h, p.bgra));
                    }
                }
            }
            Msg::DataChanged => return self.data_changed(),
            Msg::Update(s, by_hand) => {
                let news = s != self.m.update;
                self.m.update = s;
                match s {
                    State::Ready(v) if news => self.say(Icon::Download, &t(format!("La versión {v} está lista"), format!("Version {v} is ready"))),
                    State::Newest if by_hand => self.say(Icon::Check, t("Tienes la última versión", "This is the latest version")),
                    State::Failed if by_hand => self.say(Icon::Offline, t("GitHub no responde", "GitHub cannot be reached")),
                    _ => {}
                }
            }
        }
        self.dirty = true;
    }
    /// A number for a message Windows has none for.
    /// Tell something that Windows knows nothing of.
    pub fn notify(&mut self, note: notify::Note) {
        let id = self.balloon();
        let mut all: Vec<_> = self.m.notes.all.iter().map(|n| n.note.clone()).collect();
        all.push(notify::Note { id, ..note });
        self.message(Msg::Notes(notify::Event::All(all, vec![id])));
    }
    fn balloon(&self) -> u32 {
        let top = u32::MAX;
        (0..).map(|i| top - i).find(|id| self.m.notes.find(*id).is_none()).unwrap_or(top)
    }

    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Count => self.count(),
            Tick::Minute => {
                (self.m.now, self.m.utc) = (util::local_now(), util::now());
                self.m.rest.shift = if self.m.settings.rest.oled { Rest::wander(self.m.now / 60) } else { 0.0 };
                self.listen();
                self.dirty = true;
                self.after(Tick::Minute, (60 - self.m.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second => {
                let run = self.m.timer.run.is_some_and(|r| r.since.is_some());
                if self.m.timer.over(self.clock()) {
                    self.keep_timer();
                    self.say(Icon::Timer, crate::lang::t("Se acabó el tiempo", "Time is up"));
                    audio::chime();
                }
                if self.m.tools.over(self.clock()) {
                    power::awake(false);
                    self.say(Icon::Cup, crate::lang::t("Ya puede dormir", "It may sleep again"));
                }
                let films = self.m.tools.film.is_some();
                let looks = self.shown.panel.is_some_and(|p| matches!(p.1, Panel::Music | Panel::Calendar | Panel::Tools));
                if run || films || self.m.media.playing() || self.m.tools.awake.is_some_and(|a| a.until.is_some()) {
                    self.dirty = true;
                    self.after(Tick::Second, if run || looks || films { 1000 } else { 5000 });
                }
            }
            Tick::Line | Tick::Lyrics => self.dirty = true,
            Tick::Stats => {
                let shows = self.screens.iter().any(|s| !s.gone() && !s.tucked() && s.at(Id::Island(Island::Performance)).is_some());
                let top = self.shown.panel.is_some_and(|p| p.1 == Panel::Performance);
                if self.visible && (shows || top) {
                    let on = |s| shows && self.m.settings.bar.stats.contains(&s);
                    let _ = self.to.stats.send(link::Wish { top, vram: top || on(Stat::Vram), disks: top || on(Stat::Disk) });
                }
                self.after(Tick::Stats, if self.visible { 2000 } else { 30_000 });
            }
            Tick::Preview => {
                if let Some(w) = self.wanted.take().filter(|w| self.shown.panel.is_none() && self.shows(&w.1)) {
                    self.shown.previews = Some(w);
                    self.dirty = true;
                }
            }
            Tick::PreviewOver => {
                if self.shown.previews.take().is_some() {
                    self.dirty = true;
                }
            }
            Tick::Out => {
                self.dirty |= self.m.out != self.reaches;
                self.m.out = self.reaches;
            }
            Tick::Near => {
                self.m.notes.near = true;
                self.dirty = true;
            }
            Tick::NearOver => {
                self.m.notes.near = false;
                self.dirty = true;
            }
            Tick::Toasts => {
                // Nothing runs out while it is being read, or cannot be seen.
                let away = !self.m.rest.screens.is_empty();
                if !away && !self.m.notes.near && !self.m.pill.covered && self.visible && self.m.notes.pass(TOASTS as i64) {
                    self.dirty = true;
                }
                if !self.m.notes.toasts.is_empty() {
                    self.after(Tick::Toasts, TOASTS);
                }
            }
            Tick::Idle => self.look_for_somebody(),
            Tick::Told => {
                self.m.rest.notice = None;
                self.dirty = true;
            }
            Tick::Jobs => {
                let now = self.clock();
                self.m.jobs.windows(wins::exists, now);
                if let Some(ms) = self.m.jobs.pass(&self.m.settings.tasks, now) {
                    self.after(Tick::Jobs, ms);
                }
                if self.shown.previews.as_ref().is_some_and(|p| p.1 == jobs::ALL) && !jobs::bubbles(&self.m) {
                    self.shown.previews = None;
                }
                self.dirty = true;
            }
            Tick::Flash => {
                self.m.pill.flash = None;
                self.dirty = true;
            }
            Tick::Limits => {
                link::limits(&self.link);
                self.after(Tick::Limits, if self.visible { 120_000 } else { 900_000 });
            }
            Tick::Agents => {
                // Costs next to nothing to ask for, and nothing is read while it stays the same.
                let at = agents::root().and_then(|r| agents::stamp(&r));
                if at.is_some() && at != self.agents_at {
                    self.agents_at = at;
                    link::agents(&self.link);
                }
                self.after(Tick::Agents, if self.visible { 2000 } else { 30_000 });
            }
            Tick::Files => {
                let q = self.m.start.query();
                // Fewer letters are in half of all names.
                if q.chars().count() > 2 {
                    let _ = self.to.files.send(q);
                }
            }
            Tick::Snip => self.begin(),
            Tick::Reach => self.reach(),
            Tick::Join => self.fuse(),
            Tick::Hide => self.hide(),
            Tick::Verse => self.look_at_verse(),
            Tick::Typing => {
                if self.tells_language() {
                    if self.visible {
                        self.look_at_keyboard();
                    }
                    self.after(Tick::Typing, 2000);
                }
            }
            Tick::Networks => {
                let c = &self.m.controls;
                if self.shown.panel.is_some_and(|p| p.1 == Panel::Controls) && c.fold == Some(Fold::Network) {
                    if c.password.is_none() && c.net.wifi == Some(true) && c.net.joining.is_none() {
                        let _ = self.to.net.send(net::Cmd::Scan);
                    }
                    self.after(Tick::Networks, 10_000);
                }
            }
            Tick::Guest => self.attend(),
            Tick::HandBack => self.hand_back(),
            Tick::Custom => {
                let s = &self.m.settings;
                let shows = self.visible && self.screens.iter().any(|x| s.islands(&x.m.key, x.m.primary).contains(&Island::Custom));
                if !s.custom.is_set() {
                    self.m.custom = None;
                    self.dirty = true;
                    return;
                }
                if shows {
                    link::custom(&self.link, s.custom.clone());
                }
                self.after(Tick::Custom, s.custom.every as u64 * 1000);
            }
            Tick::Windows => {
                self.windows();
                self.look_around();
            }
            Tick::Look => self.look_around(),
            Tick::Display => {
                let now = self.monitors();
                let same = now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m && self.footing(a, now[0].id) == b.lift);
                if self.gfx.recover() || !same {
                    self.rebuild();
                    self.walls();
                }
                self.screens.iter_mut().for_each(|s| s.recover());
                self.look_around();
            }
            Tick::Cover => taskbar::cover_again(),
            Tick::Update => {
                if self.m.settings.updates.auto && !matches!(self.m.update, State::Ready(_)) {
                    update::look(&self.link, false);
                }
                self.after(Tick::Update, LOOKS);
            }
            Tick::Proven => {
                util::thread("proven", update::proven);
            }
            Tick::Switcher => {
                if !self.m.switcher.windows.is_empty() {
                    self.shown.previews = None;
                    self.shown.switcher = Some(self.here());
                    self.look_around();
                    self.dirty = true;
                }
            }
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::Prepare => {
                // Painted ahead, so the first press of the key is as quick as all others.
                link::recent(&self.link);
                let main = self.main();
                let m = &self.m;
                if let Some(s) = self.screens.iter_mut().find(|s| s.m.id == main) {
                    let _ = s.prepare(m, Panel::Start);
                }
                self.dirty = true;
                self.after(Tick::Trim, 4000);
            }
        }
    }

    /// Change to the version that is ready, or look for one.
    pub fn update(&mut self) {
        if !matches!(self.m.update, State::Ready(_)) {
            return update::look(&self.link, true);
        }
        if self.run.trial || !install::installed() {
            // A copy that lies just anywhere is not ours to replace.
            self.close(false);
            return self.open_file(smoothly_core::update::page());
        }
        match update::apply() {
            Some(new) => (self.next, self.quit) = (Some(new), true),
            None => self.say(Icon::Offline, t("No se pudo actualizar", "The update did not work")),
        }
    }

    // What is open.

    pub fn say(&mut self, i: Icon, text: &str) {
        self.m.pill.flash = Some(Flash::Message(i, text.into()));
        self.later(Tick::Flash, SAY);
        self.dirty = true;
    }
    pub fn toggle(&mut self, p: Panel, screen: isize) {
        // Below the Start menu of Windows nobody sees it. Then it is meant to come out.
        if self.shown.panel == Some((screen, p)) && !wins::start_open() {
            self.close(true);
        } else {
            self.open(p, screen);
        }
    }
    pub fn open(&mut self, p: Panel, screen: isize) {
        let _right = wins::leave_start();
        self.end_switch();
        self.guest = None;
        match self.shown.panel {
            Some((_, old)) => self.closed(old),
            None => self.remember(),
        }
        // Its menu would take the keys that are meant for the panel.
        self.shown.menu = None;
        self.shown.previews = None;
        self.wanted = None;
        self.focus = None;
        self.cancel(Tick::Trim);
        self.shown.panel = Some((screen, p));
        self.opened(p);
        self.dirty = true;
        self.settle();
        self.look_around();
        if let Some(s) = self.screen(screen) {
            win::focus(s.input);
        }
    }
    fn opened(&mut self, p: Panel) {
        match p {
            Panel::Start => {
                self.m.start.clear();
                (self.m.start.all, self.m.start.asks, self.m.start.said) = (false, false, None);
                link::recent(&self.link);
            }
            Panel::Controls => {
                self.m.controls.fold = None;
                self.m.controls.night = night::get();
                for c in [audio::Cmd::Watch(true), audio::Cmd::WatchMicrophones(true), audio::Cmd::Refresh] {
                    let _ = self.to.audio.send(c);
                }
                let _ = self.to.light.send(power::Cmd::Refresh);
                let _ = self.to.net.send(net::Cmd::Refresh);
            }
            Panel::Calendar => {
                self.m.calendar.month = 0;
                self.m.controls.fold = self.m.timer.run.is_some().then_some(Fold::Timer);
                self.m.notes.toasts.clear();
                (self.m.notes.near, self.m.notes.seen) = (false, true);
            }
            Panel::Language => self.look_at_keyboard(),
            Panel::Performance => self.later(Tick::Stats, 0),
            Panel::Ai => self.later(Tick::Limits, 0),
            Panel::Music => self.later(Tick::Second, 0),
            Panel::Tray => {
                // Nobody tells a trial when a program starts or ends.
                if self.run.trial {
                    if self.borrowed.elapsed() > BORROW {
                        self.borrowed = Instant::now();
                        tray::borrow(self.link.post(Msg::Tray));
                    }
                    let c = &mut self.m.controls;
                    let gone: Vec<bool> = c.tray.iter().map(|i| i.hwnd != 0 && !i.answers()).collect();
                    let mut at = 0..;
                    c.tray.retain(|_| !gone[at.next().unwrap_or(0)]);
                    let mut at = 0..;
                    c.tray_art.retain(|_| !gone[at.next().unwrap_or(0)]);
                    let mut at = 0..;
                    c.tray_of.retain(|_| !gone[at.next().unwrap_or(0)]);
                }
            }
            Panel::Tools => {
                // What was read or made is shown until the next time.
                if self.m.tools.code.is_none() {
                    self.m.tools.open = None;
                }
                self.later(Tick::Second, 0);
            }
            Panel::Settings => {
                self.m.autostart = install::autostart();
                self.m.options.screen = None;
                self.m.options.field = smoothly_core::edit::TextBox::new("");
            }
        }
    }
    fn closed(&mut self, p: Panel) {
        match p {
            Panel::Controls => {
                self.m.controls.password = None;
                let _ = self.to.audio.send(audio::Cmd::Watch(false));
                let _ = self.to.audio.send(audio::Cmd::WatchMicrophones(false));
            }
            Panel::Start => win::cursor(win::Cursor::Arrow),
            Panel::Music => self.m.lyrics.asks = false,
            Panel::Tools => (self.m.tools.open, self.m.tools.code) = (None, None),
            _ => {}
        }
    }
    /// Whose keyboard it is, to give it back later.
    pub fn remember(&mut self) {
        let front = self.front();
        if !self.ours(front) {
            // Just after Start of Windows has closed nobody may be in front yet.
            self.before = if wins::start_host(front) { self.front } else { front };
        }
    }
    pub fn open_menu(&mut self, screen: isize, menu: Menu) {
        self.end_switch();
        self.shown.previews = None;
        self.wanted = None;
        self.focus = None;
        if self.shown.panel.is_none() && self.shown.menu.is_none() {
            self.remember();
        }
        self.shown.menu = Some((screen, menu));
        self.dirty = true;
        self.settle();
        if let Some(s) = self.screen(screen) {
            win::focus(s.input);
        }
    }
    pub fn close_menu(&mut self, back: bool) {
        if self.shown.menu.take().is_some() {
            self.focus = None;
            self.dirty = true;
            if self.shown.panel.is_none() {
                self.give_back(back);
                self.later(Tick::Trim, 5000);
            }
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        self.close_menu(back);
        self.guest = None;
        let Some((_, p)) = self.shown.panel.take() else { return };
        self.closed(p);
        self.focus = None;
        self.dirty = true;
        self.later(Tick::Trim, 5000);
        self.after(Tick::Look, 0);
        self.give_back(back);
    }
    pub fn give_back(&mut self, back: bool) {
        let front = wins::foreground();
        let mine = self.ours(front) || self.overlay.snip.as_ref().is_some_and(|s| s.ours(front));
        let before = std::mem::take(&mut self.before);
        if back && mine {
            // The window that was in front may be the one that was just closed.
            let there = |w: &wins::Win| !w.minimized && wins::exists(w.hwnd);
            let next = Some(before).filter(|w| *w != 0 && wins::exists(*w)).or_else(|| self.m.apps.windows.iter().find(|w| there(w)).map(|w| w.hwnd));
            if let Some(w) = next.filter(|w| !keys::give(*w)) {
                wins::activate(w);
            }
        }
    }
    pub fn end_switch(&mut self) {
        keys::SWITCHING.store(false, Relaxed);
        self.cancel(Tick::Switcher);
        self.m.switcher.windows.clear();
        if self.shown.switcher.take().is_some() {
            self.dirty = true;
            self.after(Tick::Look, 0);
        }
        self.after(Tick::HandBack, 200);
    }
}

/// What to call each screen: by where it stands, seen from the main one.
fn names(all: &[Monitor]) -> Vec<String> {
    let main = all.iter().find(|m| m.primary);
    let place = |m: &Monitor| {
        let Some(p) = main.filter(|p| p.id != m.id) else { return t("Principal", "Main") };
        if m.x + m.w <= p.x {
            t("Izquierdo", "Left")
        } else if m.x >= p.x + p.w {
            t("Derecho", "Right")
        } else if m.y < p.y {
            t("Superior", "Upper")
        } else {
            t("Inferior", "Lower")
        }
    };
    let mut out: Vec<String> = vec![];
    for m in all {
        let name = place(m);
        let same = out.iter().filter(|o| o.starts_with(name)).count();
        out.push(if same > 0 { format!("{name} {}", same + 1) } else { name.into() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_settings_give_way_to_the_last_that_could_be_read() {
        let (good, last) = ("[look]\nradius = 3.0".to_string(), "[look]\nradius = 5.0".to_string());
        let with = |there: Option<&str>, last: &String| readable(there.map(Into::into), || Some(last.clone()));
        assert_eq!(with(Some(&good), &last), Some(good));
        for bad in ["", " \n", "no toml [", "\0\0\0"] {
            assert_eq!(with(Some(bad), &last), Some(last.clone()), "{bad:?}");
        }
        assert_eq!(with(None, &last), None, "taken away on purpose");
        assert_eq!(with(Some("no toml ["), &"[".into()).as_deref(), Some("no toml ["));
        assert_eq!(with(Some(""), &"[".into()), None);
    }
    #[test]
    fn screens_are_named_by_their_place() {
        let m = |id, x, y, primary| Monitor { id, name: String::new(), key: String::new(), x, y, w: 1000, h: 800, scale: 1.0, primary };
        let all = [m(1, 0, 0, true), m(2, -1000, 200, false), m(3, 1000, 0, false), m(4, 100, -800, false), m(5, 2000, 0, false)];
        assert_eq!(names(&all), ["Principal", "Izquierdo", "Derecho", "Superior", "Derecho 2"]);
    }
}
