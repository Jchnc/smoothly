//! `--stage <folder>`: the real glass and its movements, in a small window with an invented desktop
//! behind it, and pictures of what that looks like. Touches nothing of the system.
use crate::act::Panel;
use crate::act::Tab;
use crate::lang::t as tr;
use crate::modules::menu::{Menu, Of, Ties};
use crate::modules::{lyrics::Said, notes::Toast, pill::Flash, Model};
use crate::screen::{Screen, View};
use crate::snip::{self, Aim, Snip, Use};
use crate::win::{Button, Ev};
use crate::{place::Room, sample, win};
use smoothly_compose::Gfx;
use smoothly_core::lyrics::Words;
use smoothly_core::rect;
use smoothly_core::settings::{Alerts, Align, Dock, Edge, Island, Language, Spot};
use smoothly_core::theme::Theme;
use smoothly_motion::{Motion, Speed, Style};
use smoothly_platform::image::{save_png, Pixels};
use smoothly_platform::screen;
use smoothly_platform::util::{self, hwnd, Monitor};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_numerics::Vector2;

const SIZE: Room = Room { w: 1300.0, h: 720.0, gap: 8.0, dock: Dock { edge: Edge::Bottom, align: Align::Center } };

#[derive(Clone, Default)]
struct Shown {
    panel: Option<Panel>,
    previews: Option<String>,
    switcher: bool,
    menu: Option<Menu>,
}
type Step = (&'static str, fn(&mut Model, &mut Shown), &'static [u64]);

/// What happens, and after how many milliseconds pictures are taken.
const STEPS: &[Step] = &[
    ("rest", |_, _| {}, &[500]),
    ("bare-bar", |m, _| m.settings.bar.islands = smoothly_core::settings::Settings::default().bar.islands, &[500]),
    ("taken-off", |m, _| m.settings.bar.islands.retain(|i| *i != Island::Performance), &[30, 70, 120, 500]),
    ("put-back", |m, _| m.settings.bar.islands = smoothly_core::settings::Settings::default().bar.islands, &[30, 70, 120, 180, 500]),
    ("start", |_, s| s.panel = Some(Panel::Start), &[30, 90, 180, 600]),
    ("start-to-music", |_, s| s.panel = Some(Panel::Music), &[30, 60, 120, 200, 600]),
    ("music-closes", |_, s| s.panel = None, &[40, 80, 130, 180, 400]),
    ("controls", |_, s| s.panel = Some(Panel::Controls), &[90, 600]),
    ("performance", |_, s| s.panel = Some(Panel::Performance), &[700]),
    ("ai", |_, s| s.panel = Some(Panel::Ai), &[700]),
    ("tools", |_, s| s.panel = Some(Panel::Tools), &[90, 700]),
    ("calendar", |_, s| s.panel = Some(Panel::Calendar), &[700]),
    ("settings", |_, s| s.panel = Some(Panel::Settings), &[90, 700]),
    ("settings-windows", |m, _| m.options.tab = Tab::Windows, &[40, 100, 180, 600]),
    ("settings-switch", |m, _| m.settings.windows.on = true, &[40, 100, 180, 600]),
    ("settings-off", |m, _| m.settings.windows.on = false, &[30, 60, 600]),
    ("menu-on-panel", |_, s| (s.panel, s.menu) = (Some(Panel::Start), Some(Menu { of: Of::App("Chrome".into()), x: 420.0, bottom: 500.0 })), &[700]),
    (
        "menu",
        |_, s| (s.panel, s.menu) = (None, Some(Menu { of: Of::Bar(Ties { island: Some(Island::Clock), spare: true, together: 1, ..Default::default() }), x: 700.0, bottom: 640.0 })),
        &[40, 90, 600],
    ),
    (
        "note",
        |m, s| {
            (s.panel, s.menu) = (None, None);
            m.notes.all = (1..=4).map(|i| sample::note(i, m.utc - 60)).collect();
            m.notes.toasts = vec![Toast { id: 3, left: 5000 }];
        },
        &[600],
    ),
    ("card", |m, _| m.notes.near = true, &[50, 110, 180, 700]),
    ("card-grows", |m, _| m.notes.toasts.push(Toast { id: 4, left: 5000 }), &[90, 600]),
    ("card-closes", |m, _| m.notes.near = false, &[60, 140, 600]),
    ("joined", |m, _| m.settings.bar.joined = vec![vec![Island::Pill, Island::Performance, Island::Ai]], &[60, 160, 700]),
    ("joined-card", |m, _| m.notes.near = true, &[90, 700]),
    (
        "parted",
        |m, _| {
            m.notes.near = false;
            m.settings.bar.joined.clear();
        },
        &[60, 160, 700],
    ),
    ("volume", |m, _| m.pill.flash = Some(Flash::Volume), &[300]),
    ("app-volume", |m, _| m.pill.flash = Some(Flash::App("C:\\Discord.exe".into(), 0.45)), &[60, 400]),
    (
        "app-in-front",
        |m, _| {
            m.pill.flash = None;
            m.notes.toasts.clear();
            m.apps.active = 0;
        },
        &[60, 500],
    ),
    (
        "previews",
        |m, s| {
            m.apps.active = 1;
            m.settings.notices.alerts = Alerts::Discreet;
            s.previews = Some("Chrome".into());
        },
        &[60, 600],
    ),
    (
        "jobs-app",
        |m, s| {
            s.previews = None;
            sample::jobs(m);
        },
        &[60, 500],
    ),
    ("jobs-bubble", |m, _| m.settings.tasks.place = Spot::Bubble, &[30, 80, 160, 600]),
    ("jobs-card", |_, s| s.previews = Some(crate::modules::jobs::ALL.into()), &[60, 700]),
    (
        "jobs-over",
        |m, s| {
            s.previews = None;
            m.settings.tasks.on = false;
        },
        &[60, 160, 600],
    ),
    ("asleep", |m, _| m.rest.screens = vec![1], &[40, 100, 200, 700]),
    ("told", |m, _| m.rest.notice = Some(3), &[60, 600]),
    ("awake", |m, _| m.rest = Default::default(), &[30, 80, 160, 700]),
    ("beat", |_, _| {}, &[40, 90, 400]),
    ("to-left", |m, _| dock(m, Edge::Left, Align::Spread), &[60, 160, 280, 420, 1100]),
    ("left-out", |m, _| m.out = Some((1, Island::Performance)), &[60, 500]),
    ("left-panel", |m, s| (m.out, s.panel) = (None, Some(Panel::Settings)), &[90, 700]),
    ("to-top", |m, _| dock(m, Edge::Top, Align::Center), &[60, 160, 280, 1100]),
    ("top-music", |_, s| s.panel = Some(Panel::Music), &[90, 700]),
    ("to-right", |m, s| (dock(m, Edge::Right, Align::Center), s.panel = None).0, &[60, 160, 280, 1100]),
    (
        "right-card",
        |m, _| {
            m.settings.notices.alerts = Alerts::Full;
            m.notes.toasts = vec![Toast { id: 3, left: 5000 }];
            m.notes.near = true;
        },
        &[90, 180, 700],
    ),
    (
        "to-bottom",
        |m, _| {
            (m.notes.near, m.notes.toasts) = (false, vec![]);
            dock(m, Edge::Bottom, Align::Center);
        },
        &[60, 160, 280, 1100],
    ),
    // The words of a song: they come, go on, and are not there.
    ("lyrics-off", |_, s| (s.panel, s.previews, s.switcher, s.menu) = (Some(Panel::Music), None, false, None), &[700]),
    (
        "lyrics-on",
        |m, _| {
            sample::sing(m, |l| Said::Found(Words::Timed(l)));
            m.settings.lyrics.island = true;
        },
        &[60, 130, 200, 300, 700],
    ),
    ("lyrics-next", |m, _| m.settings.lyrics.later = -5.0, &[60, 130, 220, 700]),
    ("lyrics-far", |m, _| m.settings.lyrics.later = -20.0, &[60, 130, 700]),
    ("lyrics-none", |m, _| sample::sing(m, |_| Said::Found(Words::Unknown)), &[60, 130, 700]),
    ("lyrics-plain", |m, _| sample::sing(m, |l| Said::Found(Words::Plain(l.into_iter().map(|l| l.text).collect()))), &[60, 700]),
    (
        "verse",
        |m, s| {
            sample::sing(m, |l| Said::Found(Words::Timed(l)));
            (s.panel, m.verse) = (None, Some(1));
            (m.settings.lyrics.pinned, m.settings.lyrics.later) = (true, 0.0);
        },
        &[40, 90, 160, 700],
    ),
    ("verse-next", |m, _| m.settings.lyrics.later = -4.5, &[40, 90, 160, 240, 700]),
    ("verse-silence", |m, _| m.settings.lyrics.later = -9.0, &[40, 90, 160, 700]),
    ("verse-again", |m, _| m.settings.lyrics.later = -13.5, &[40, 90, 160, 700]),
    ("verse-one", |m, _| m.settings.lyrics.next = false, &[60, 700]),
    ("verse-top", |m, _| (m.settings.lyrics.next, m.settings.lyrics.place) = (true, smoothly_core::settings::Perch::Top), &[60, 130, 700]),
    ("verse-gone", |m, _| m.verse = None, &[40, 90, 160, 400]),
    ("lyrics-gone", |m, _| m.settings.lyrics = Default::default(), &[60, 130, 700]),
];

/// The tools that lie over the screen, and where the pointer goes.
type Drag = (&'static str, Aim, &'static [(i32, i32)]);
const SNIPS: &[Drag] = &[
    ("snip-area", Aim::Area(Use::Capture), &[(300, 180), (420, 260), (760, 430)]),
    ("snip-color", Aim::Color, &[(880, 150)]),
    ("snip-measure", Aim::Measure, &[(560, 677)]),
    ("snip-measure-drag", Aim::Measure, &[(500, 200), (690, 250)]),
    ("snip-zoom", Aim::Zoom, &[(880, 150)]),
];

type Scene = (u64, &'static str, fn(&mut Model, &mut Shown));
/// What the film shows: for how many milliseconds, and what is written over it from then on.
const SCENES: &[Scene] = &[
    (1500, "A taskbar made of islands", |_, _| {}),
    (1900, "Apps, files and one search", |_, s| s.panel = Some(Panel::Start)),
    (4300, "Lyrics that follow the song", |m, s| {
        sample::sing(m, |l| Said::Found(Words::Timed(l)));
        m.settings.lyrics.island = true;
        // A line is about to end.
        if let Some(t) = m.media.track.as_mut() {
            (t.position, t.at) = (85.9, Instant::now());
        }
        s.panel = Some(Panel::Music);
    }),
    (3300, "Line by line on the bar, too", |m, s| {
        if let Some(t) = m.media.track.as_mut() {
            (t.position, t.at) = (99.4, Instant::now());
        }
        s.panel = None;
    }),
    (2400, "Will your AI limits last?", |m, s| {
        m.settings.lyrics = Default::default();
        s.panel = Some(Panel::Ai);
    }),
    (1000, "Notifications grow out of the bar", |m, s| {
        s.panel = None;
        m.notes.all = (1..=4).map(|i| sample::note(i, m.utc - 60)).collect();
        m.notes.toasts = vec![Toast { id: 3, left: 5000 }];
    }),
    (1700, "", |m, _| m.notes.near = true),
    (700, "", |m, _| (m.notes.near, m.notes.toasts) = (false, vec![])),
    (1500, "Drop islands together, pull them apart", |m, _| m.settings.bar.joined = vec![vec![Island::Pill, Island::Performance, Island::Ai]]),
    (1100, "", |m, _| m.settings.bar.joined.clear()),
    (1900, "On any edge of every monitor", |m, _| dock(m, Edge::Left, Align::Spread)),
    (1500, "", |m, _| dock(m, Edge::Top, Align::Center)),
    (1300, "", |m, _| dock(m, Edge::Bottom, Align::Center)),
    (900, "Yours down to the corners", |_, s| s.panel = Some(Panel::Settings)),
    (800, "", |m, _| paint(m, "#22d3ee")),
    (800, "", |m, _| paint(m, "#f472b6")),
    (120, "", |m, _| round(m, 18.0)),
    (120, "", |m, _| round(m, 12.0)),
    (120, "", |m, _| round(m, 6.0)),
    (900, "", |m, _| round(m, 0.0)),
    (120, "", |m, _| round(m, 8.0)),
    (120, "", |m, _| round(m, 16.0)),
    (300, "", |m, _| round(m, 24.0)),
    (700, "", |m, _| paint(m, "#facc15")),
    (900, "", |_, s| s.panel = None),
];
fn paint(m: &mut Model, accent: &str) {
    m.settings.look.accent = accent.into();
    round(m, m.settings.look.radius);
}
fn dock(m: &mut Model, edge: Edge, align: Align) {
    (m.settings.bar.edge, m.settings.bar.align) = (edge, align);
}
fn round(m: &mut Model, r: f32) {
    m.settings.look.radius = r;
    m.theme = Theme::new(r, m.settings.look.accent(), m.settings.look.tint);
}
/// Between two pictures of the film.
const FRAME: Duration = Duration::from_millis(50);

fn view<'v>(m: &'v Model, s: &'v Shown) -> View<'v> {
    View {
        m,
        motion: Motion { style: Style::Springy, speed: Speed::Snappy, reduced: false },
        hot: None,
        panel: s.panel,
        previews: s.previews.as_deref(),
        switcher: s.switcher,
        menu: s.menu.as_ref(),
        carried: None,
    }
}

/// What can be seen in a part of the desktop.
fn capture(x: i32, y: i32, w: i32, h: i32) -> Option<Pixels> {
    screen::grab(screen::Area::new(x, y, w, h))
}

/// Let messages through until then, and finish what has arrived meanwhile.
fn wait(screen: &mut Screen, until: Instant) {
    unsafe {
        let mut m = MSG::default();
        while Instant::now() < until {
            screen.tick(Instant::now());
            let left = until.saturating_duration_since(Instant::now()).as_millis() as u32;
            let t = SetTimer(None, 0, left.clamp(1, 10), None);
            if GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
            let _ = KillTimer(None, t);
        }
    }
    while win::next().is_some() {}
}

fn record(screen: &mut Screen, m: &mut Model, shown: &mut Shown, dir: &Path) -> Result<()> {
    // A title that does not fit, to see it pass.
    if let Some(t) = m.media.track.as_mut() {
        t.title = tr("Luz de invierno (sesión en directo)", "Winter light (live at the lake)").into();
    }
    let (mut frames, mut titles) = (vec![], String::new());
    let mut next = Instant::now();
    let at = screen.m.clone();
    for (ms, title, step) in SCENES {
        if !title.is_empty() {
            titles += &format!("{}\t{title}\n", frames.len());
        }
        step(m, shown);
        m.panel = shown.panel;
        m.pill.covered = matches!(shown.panel, Some(Panel::Start | Panel::Music | Panel::Performance));
        let end = next + Duration::from_millis(*ms);
        while next < end {
            // As much later as this picture is.
            m.media.now = (frames.len() as u128 * FRAME.as_millis()) as i64;
            screen.update(view(m, shown))?;
            next += FRAME;
            wait(screen, next);
            frames.extend(capture(at.x, at.y, at.w, at.h));
        }
    }
    // From which picture on something is written over it, see `tools/pictures`.
    let _ = std::fs::write(dir.join("titles.txt"), titles);
    for (i, p) in frames.iter().enumerate() {
        save_png(&dir.join(format!("{i:04}.png")), p)?;
    }
    Ok(())
}

pub fn run(args: &[String], film: bool) -> Result<()> {
    let dir = Path::new(args.first().map_or("stage", |a| a));
    let scale: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let radius: Option<f32> = args.get(2).and_then(|s| s.parse().ok());
    crate::lang::set(if args.get(3).is_some_and(|l| l == "en") { Language::En } else { Language::Es });
    let _ = std::fs::create_dir_all(dir);
    let main = util::monitors().into_iter().find(|m| m.primary).ok_or_else(Error::from_thread)?;
    let (w, h) = ((SIZE.w * scale) as i32, (SIZE.h * scale) as i32);
    let at = Monitor { id: 1, name: "stage".into(), key: "stage".into(), x: main.x + (main.w - w) / 2, y: main.y + (main.h - h) / 3, w, h, scale, primary: true };
    win::register()?;
    let gfx = Gfx::new()?;

    // The desktop behind it.
    let (ground, unused) = win::pair(at.x, at.y, w, h)?;
    let target = unsafe { gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(ground), false)? };
    let picture = gfx.layer()?;
    picture.paint(SIZE.w, SIZE.h, scale, |p| sample::wallpaper(p, rect(0.0, 0.0, SIZE.w, SIZE.h)))?;
    picture.visual.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
    target.SetRoot(&picture.visual)?;
    win::visible(ground, true);

    let mut m = sample::model(&gfx, 2);
    if let Some(r) = radius {
        round(&mut m, r);
    }
    let mut shown = Shown::default();
    let mut screen = Screen::new(&gfx, &m, &at, 0)?;
    screen.update(view(&m, &shown))?;
    screen.vanish(false);
    win::raise(ground);
    screen.raise();
    if film {
        let done = record(&mut screen, &mut m, &mut shown, dir);
        drop(screen);
        win::destroy(ground);
        win::destroy(unused);
        return done;
    }
    let mut log = String::new();
    // From this step on, to look at only a part of it.
    let mut wanted = args.get(4).map(String::as_str);
    let part = wanted.is_some();
    for (name, step, times) in STEPS {
        step(&mut m, &mut shown);
        wanted = wanted.filter(|w| w != name);
        m.panel = shown.panel;
        m.peek = shown.previews.clone();
        m.pill.covered = matches!(shown.panel, Some(Panel::Start | Panel::Music | Panel::Performance)) || shown.previews.is_some() || shown.switcher;
        let since = Instant::now();
        screen.update(view(&m, &shown))?;
        screen.beat(if *name == "beat" { 1.0 } else { 0.0 });
        log += &format!("{name}: {:.2} ms, {} parts so far\n", since.elapsed().as_secs_f32() * 1000.0, screen.painted());
        for ms in times.iter().filter(|_| wanted.is_none()) {
            wait(&mut screen, since + Duration::from_millis(*ms));
            if let Some(p) = capture(at.x, at.y, w, h) {
                save_png(&dir.join(format!("{name}-{ms:03}.png")), &p)?;
            }
        }
    }
    // What the tools show over it. The desktop ends where the picture does.
    for (name, aim, path) in SNIPS.iter().filter(|_| !part) {
        let to = |(x, y): (i32, i32)| (at.x + (x as f32 * scale) as i32, at.y + (y as f32 * scale) as i32);
        let first = to(path[0]);
        let mut snip = Snip::new(&gfx, m.theme, view(&m, &shown).motion, 1.0, std::slice::from_ref(&at), *aim, first)?;
        wait(&mut screen, Instant::now() + Duration::from_millis(90));
        let take = |screen: &mut Screen, n: &str, ms: u64| -> Result<()> {
            wait(screen, Instant::now() + Duration::from_millis(ms));
            capture(at.x, at.y, w, h).map_or(Ok(()), |p| save_png(&dir.join(format!("{name}-{n}.png")), &p))
        };
        take(&mut screen, "a", 250)?;
        if path.len() > 1 {
            let (x, y) = first;
            snip.input(&Ev::Press(0, Button::Left, x, y));
        }
        for p in &path[1..] {
            let (x, y) = to(*p);
            snip.input(&Ev::Move(0, x, y));
            wait(&mut screen, Instant::now() + Duration::from_millis(30));
        }
        take(&mut screen, "b", 160)?;
        snip.leave();
        take(&mut screen, "c", 60)?;
    }
    let edge = snip::Edge::new(&gfx, 1.0, std::slice::from_ref(&at), smoothly_platform::screen::Area::new(at.x + 300, at.y + 150, 500, 300))?;
    edge.reveal();
    wait(&mut screen, Instant::now() + Duration::from_millis(300));
    if let Some(p) = capture(at.x, at.y, w, h) {
        save_png(&dir.join("film-edge.png"), &p)?;
    }
    drop(edge);
    // Once it has begun, a movement is the business of Windows: it goes on while we are busy with something else.
    shown.panel = Some(Panel::Controls);
    shown.previews = None;
    m.panel = shown.panel;
    screen.update(view(&m, &shown))?;
    wait(&mut screen, Instant::now() + Duration::from_millis(20));
    let mut frames = vec![];
    for _ in 0..5 {
        frames.extend(capture(at.x, at.y, w, h).map(|p| p.bgra));
        std::thread::sleep(Duration::from_millis(30));
    }
    let moved = frames.windows(2).filter(|f| f[0] != f[1]).count();
    log += &format!("while the thread was blocked: {moved} of {} frames differ\n", frames.len().saturating_sub(1));
    let _ = std::fs::write(dir.join("times.txt"), log);
    drop(screen);
    win::destroy(ground);
    win::destroy(unused);
    Ok(())
}

/// How long each tool that lies over the screen takes to come, and to follow the pointer.
pub fn bench() -> Result<()> {
    let main = util::monitors().into_iter().find(|m| m.primary).ok_or_else(Error::from_thread)?;
    win::register()?;
    let gfx = Gfx::new()?;
    let m = sample::model(&gfx, 2);
    let motion = view(&m, &Shown::default()).motion;
    let pump = |until: Instant| unsafe {
        let mut g = MSG::default();
        loop {
            while PeekMessageW(&mut g, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&g);
            }
            if Instant::now() >= until {
                break;
            }
            std::thread::sleep(Duration::from_micros(500));
        }
    };
    for (name, aim) in [("area", Aim::Area(Use::Capture)), ("window", Aim::Window(Use::Capture)), ("measure", Aim::Measure), ("color", Aim::Color), ("zoom", Aim::Zoom)] {
        let since = Instant::now();
        let mut s = Snip::new(&gfx, m.theme, motion, 1.0, std::slice::from_ref(&main), aim, (main.x + 300, main.y + 200))?;
        let came = since.elapsed();
        pump(Instant::now() + Duration::from_millis(300));
        if matches!(aim, Aim::Area(_)) {
            s.input(&Ev::Press(0, Button::Left, main.x + 300, main.y + 200));
        }
        println!("begin {name}");
        let mut took = vec![];
        for i in 0..500 {
            let a = i as f32 / 40.0;
            let at = (main.x + main.w / 2 + (a.cos() * main.w as f32 * 0.4) as i32, main.y + main.h / 2 + (a.sin() * main.h as f32 * 0.4) as i32);
            let t = Instant::now();
            s.input(&Ev::Move(0, at.0, at.1));
            took.push(t.elapsed().as_secs_f32() * 1000.0);
            pump(t + Duration::from_millis(4));
        }
        took.sort_by(f32::total_cmp);
        println!("{name}: comes in {:.0} ms, follows in {:.2} ms, slowest {:.2} ms", came.as_secs_f32() * 1000.0, took[took.len() / 2], took[took.len() - 5]);
        s.leave();
    }
    Ok(())
}
