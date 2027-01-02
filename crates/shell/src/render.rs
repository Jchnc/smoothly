//! `--render <folder>`: every piece of the interface as a picture, over an invented desktop.
use crate::act::{Fold, Panel, Tab};
use crate::modules::{self, apps, lyrics::Said, notes::Toast, pill, switcher, Cx, Model};
use crate::ui::Page;
use crate::{look, place, sample, screen};
use place::Room;
use smoothly_compose::blob::Pose;
use smoothly_compose::{Gfx, Painter};
use smoothly_core::color::Color;
use smoothly_core::lyrics::Words;
use smoothly_core::settings::{Alerts, Align, Dock, Edge, Island, Language, Stat, Tool};
use smoothly_core::theme::Theme;
use smoothly_core::unread::Told;
use smoothly_core::{rect, Rect};
use smoothly_platform::image::{save_png, Pixels};
use std::path::Path;
use std::rc::Rc;
use windows::core::Result;

const ROOM: Room = Room { w: 1260.0, h: 760.0, gap: 8.0, dock: Dock { edge: Edge::Bottom, align: Align::Center } };

struct Studio {
    gfx: Rc<Gfx>,
    scale: f32,
    room: Room,
    sharp: Pixels,
    blurred: Rc<smoothly_compose::Bitmap>,
}
impl Studio {
    fn new(scale: f32, dock: Dock) -> Result<Studio> {
        let gfx = Gfx::new()?;
        let (w, h) = ((ROOM.w * scale) as u32, (ROOM.h * scale) as u32);
        let sharp = Pixels { w, h, bgra: gfx.offscreen(w, h, scale, |p| sample::wallpaper(p, rect(0.0, 0.0, ROOM.w, ROOM.h)))? };
        let mut small = sharp.shrink(w / 6, h / 6);
        small.blur((5.0 * scale) as usize);
        Ok(Studio { gfx, scale, room: Room { dock, ..ROOM }, sharp, blurred: sample::shared(small) })
    }
    /// A piece of glass and what lies on it.
    fn glass(&self, p: &mut Painter, t: &Theme, a: Rect, radius: f32, page: &Page) {
        for i in 0..10 {
            let g = i as f32 * 2.2;
            p.fill(a.offset(0.0, 9.0).inset(8.0 - g, 8.0 - g), radius + g, Color::BLACK.alpha(0.022));
        }
        let s = look::skin(t);
        p.round_clip(a, radius, |p| p.image(&self.blurred, rect(0.0, 0.0, ROOM.w, ROOM.h), 0.0, 1.0));
        p.fill_slanted(a, radius, &s.tint, (a.x, a.y), (a.x + a.w * 0.25, a.bottom()));
        p.stroke(a, radius, 1.0, Color::WHITE.alpha(0.15));
        p.inner(a, |p| page.paint(p, t));
    }
    fn shot(&self, dir: &Path, name: &str, m: &Model, hot: Option<crate::act::Act>, extra: impl Fn(&Studio, &mut Painter, Cx, &place::Bar)) -> Result<()> {
        let (w, h) = (self.sharp.w, self.sharp.h);
        let sharp = sample::shared(self.sharp.clone());
        let bgra = self.gfx.offscreen(w, h, self.scale, |p| {
            p.image(&sharp, rect(0.0, 0.0, ROOM.w, ROOM.h), 0.0, 1.0);
            let cx = Cx { m, fonts: p.shared(), hot: hot.as_ref(), screen: 1, room: ROOM.w, tall: ROOM.h, edge: self.room.dock.edge, still: false };
            let bar = place::bar(cx, self.room, &m.settings.row("", true));
            for (own, at) in &bar.plates {
                match screen::tongue(cx, &bar, own) {
                    Some(told) => self.tongue(p, cx, &bar, (own, *at), told),
                    None => self.glass(p, &m.theme, *at, m.theme.r.island.min(at.w.min(at.h) / 2.0), &Page::new(0.0, 0.0)),
                }
            }
            for (own, at, page) in &bar.islands {
                let own = (*own == Island::Pill).then(|| pill::page(cx, at.w));
                p.inner(*at, |p| own.as_ref().unwrap_or(page).paint(p, &m.theme));
            }
            if let Some(which) = m.panel {
                let page = modules::panel(cx, which);
                let at = place::panel(&bar, modules::home(m, which), (page.w, page.h));
                self.glass(p, &m.theme, at, m.theme.r.panel, &page);
            }
            extra(self, p, cx, &bar);
        })?;
        save_png(&dir.join(format!("{name}.png")), &Pixels { w, h, bgra })
    }
    /// Glass with something that has grown out of it.
    fn tongue(&self, p: &mut Painter, cx: Cx, bar: &place::Bar, plate: (&[Island], Rect), told: (Island, modules::Tongue)) {
        let t = &cx.m.theme;
        let form = screen::shape((1.0, (ROOM.w, ROOM.h)), bar, plate, Some(&told), cx, None);
        let (_, at) = screen::tongue_at(bar, &told);
        let pose = Pose { up: form.pill.y - self.room.flat(at).y, out: form.wide };
        let outline = |inset| form.outline(pose, inset).stand(self.room.dock.edge, (ROOM.w, ROOM.h));
        let s = look::skin(t);
        for (col, o) in [(Color::BLACK, 0.10), (t.glass, 0.90)] {
            p.fill_path(&outline(0.0), (0.0, if o < 0.5 { 6.0 } else { 0.0 }), 1.0, col.alpha(o));
        }
        let shine = [(0.0, Color::WHITE.alpha(0.07)), (0.4, Color::WHITE.alpha(0.0))];
        p.fill_path_gradient(&outline(0.0), (0.0, 0.0), 1.0, &shine, (at.x, at.y), (at.x + 80.0, at.bottom() + 60.0));
        p.stroke_path(&outline(0.5), (0.0, 0.0), 1.0, 1.0, s.rim[3].1);
        p.inner(at, |p| told.1.page.paint(p, t));
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let dir = Path::new(args.first().map_or("render", |a| a));
    let scale = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let radius: Option<f32> = args.get(2).and_then(|s| s.parse().ok());
    crate::lang::set(if args.get(3).is_some_and(|l| l == "en") { Language::En } else { Language::Es });
    let _ = std::fs::create_dir_all(dir);
    let of = |n: usize| args.get(n).map_or("", |a| a.as_str());
    let edge = match of(4) {
        "top" => Edge::Top,
        "left" => Edge::Left,
        "right" => Edge::Right,
        _ => Edge::Bottom,
    };
    let align = match of(5) {
        "start" => Align::Start,
        "end" => Align::End,
        "spread" => Align::Spread,
        _ => Align::Center,
    };
    let s = Studio::new(scale, Dock { edge, align })?;
    let make = |screens: usize| {
        let mut m = sample::model(&s.gfx, screens);
        (m.settings.bar.edge, m.settings.bar.align) = (edge, align);
        if !of(6).is_empty() {
            m.settings.look.accent = of(6).into();
        }
        if let Some(r) = radius {
            m.settings.look.radius = r;
            m.theme = Theme::new(r, m.settings.look.accent(), m.settings.look.tint);
        }
        m
    };
    let nothing = |_: &Studio, _: &mut Painter, _: Cx, _: &place::Bar| {};
    let mut m = make(2);
    m.settings.bar.islands.insert(7, Island::Language);
    for (p, name) in [
        (Panel::Start, "start"),
        (Panel::Music, "music"),
        (Panel::Performance, "performance"),
        (Panel::Ai, "ai"),
        (Panel::Controls, "controls"),
        (Panel::Tray, "tray"),
        (Panel::Language, "language"),
        (Panel::Calendar, "calendar"),
        (Panel::Settings, "settings"),
    ] {
        m.panel = Some(p);
        s.shot(dir, name, &m, None, nothing)?;
    }
    // What has not been read, on the bar and behind it.
    m.panel = Some(Panel::Tray);
    m.badges.now = [("Chrome", Told::Something), ("Discord", Told::Count(3)), ("Steam", Told::Count(27)), ("T3 Code", Told::Count(1)), ("Spotify", Told::Count(5))].map(|(a, n)| (a.into(), n)).into();
    m.badges.tray = vec![None, Some("Spotify".into())];
    s.shot(dir, "badges", &m, None, nothing)?;
    m.badges = Default::default();
    m.panel = Some(Panel::Settings);
    for (tab, name) in [
        (Tab::Place, "settings-place"),
        (Tab::Islands, "settings-islands"),
        (Tab::Apps, "settings-apps"),
        (Tab::Music, "settings-music"),
        (Tab::Performance, "settings-performance"),
        (Tab::Tools, "settings-tools"),
        (Tab::Notices, "settings-notices"),
        (Tab::Rest, "settings-rest"),
        (Tab::Hide, "settings-hide"),
        (Tab::Windows, "settings-windows"),
        (Tab::System, "settings-system"),
    ] {
        m.options.tab = tab;
        s.shot(dir, name, &m, None, nothing)?;
    }
    // Where what depends on a switch is seen, and what is found.
    (m.settings.rest.on, m.settings.hide.on, m.settings.windows.on) = (true, true, true);
    for (tab, name) in [(Tab::Rest, "settings-rest-on"), (Tab::Hide, "settings-hide-on"), (Tab::Windows, "settings-windows-on")] {
        m.options.tab = tab;
        s.shot(dir, name, &m, None, nothing)?;
    }
    (m.settings.rest.on, m.settings.hide.on, m.settings.windows.on) = (false, false, false);
    m.options.field.set("vol");
    s.shot(dir, "settings-found", &m, None, nothing)?;
    m.options.field.set(crate::lang::t("letra fija", "pinned lyrics"));
    s.shot(dir, "settings-found-lyrics", &m, None, nothing)?;
    m.options.field.set("");
    m.panel = Some(Panel::Performance);
    let usual = std::mem::replace(&mut m.settings.bar.stats, Stat::ALL.to_vec());
    s.shot(dir, "performance-all", &m, None, nothing)?;
    m.settings.bar.stats = usual;
    m.panel = Some(Panel::Controls);
    for (fold, name) in [(Fold::Network, "controls-network"), (Fold::Outputs, "controls-outputs"), (Fold::Mixer, "controls-mixer")] {
        m.controls.fold = Some(fold);
        s.shot(dir, name, &m, None, nothing)?;
    }
    m.controls.fold = Some(Fold::Network);
    m.controls.password = Some(modules::controls::Password { ssid: "Casa 5G".into(), ..Default::default() });
    if let Some(p) = &mut m.controls.password {
        p.field.set("secreto");
    }
    s.shot(dir, "controls-password", &m, None, nothing)?;
    m.controls.password = None;
    m.panel = Some(Panel::Tools);
    s.shot(dir, "tools", &m, None, nothing)?;
    m.tools = sample::tools(&s.gfx);
    m.settings.tools.wide = true;
    s.shot(dir, "tools-recent", &m, None, nothing)?;
    m.tools.open = Some(Tool::Awake);
    m.tools.wake(Some(60), 0);
    s.shot(dir, "tools-awake", &m, None, nothing)?;
    m.tools.open = Some(Tool::Code);
    m.tools.film = Some(-12_000);
    s.shot(dir, "tools-code", &m, None, nothing)?;
    (m.tools, m.settings.tools.wide) = Default::default();
    m.panel = Some(Panel::Start);
    m.start.asks = true;
    s.shot(dir, "start-power", &m, None, nothing)?;
    (m.start.asks, m.start.all, m.start.said) = (false, true, Some("Este equipo".into()));
    s.shot(dir, "start-all", &m, None, nothing)?;
    (m.start.all, m.start.said) = (false, None);
    m.start.field.set("apagar");
    m.start.look(&m.apps, &m.settings);
    s.shot(dir, "search-power", &m, None, nothing)?;
    m.start.field.set("ca");
    m.start.look(&m.apps, &m.settings);
    s.shot(dir, "search", &m, None, nothing)?;
    m.start.field.set("12,5*4");
    m.start.comma = true;
    m.start.look(&m.apps, &m.settings);
    s.shot(dir, "calculator", &m, None, nothing)?;
    m.start.field.set("noche");
    m.start.look(&m.apps, &m.settings);
    s.shot(dir, "command", &m, None, nothing)?;
    m.panel = Some(Panel::Calendar);
    m.controls.fold = Some(Fold::Timer);
    s.shot(dir, "timer-set", &m, None, nothing)?;
    m.timer.start(0);
    m.media.now = 9 * 60_000;
    s.shot(dir, "timer", &m, None, nothing)?;

    // Islands on one piece of glass, the pill among them.
    let mut m = make(2);
    s.shot(dir, "rest", &m, None, nothing)?;
    m.settings.bar.joined = vec![vec![Island::Performance, Island::Ai, Island::Pill], vec![Island::Tray, Island::Controls, Island::Clock]];
    s.shot(dir, "joined", &m, None, nothing)?;
    m.notes.all = (1..=4).map(|i| sample::note(i, m.utc - 60)).collect();
    m.notes.toasts = vec![Toast { id: 3, left: 5000 }];
    m.notes.near = true;
    s.shot(dir, "joined-card", &m, None, nothing)?;
    m.notes.near = false;
    m.notes.toasts.clear();
    m.settings.bar.app_name = false;
    m.panel = Some(Panel::Settings);
    m.options.tab = Tab::Islands;
    s.shot(dir, "joined-settings", &m, None, nothing)?;
    // More words than there is room for.
    m.panel = Some(Panel::Music);
    if let Some(t) = m.media.track.as_mut() {
        t.title = "Una canción con un título larguísimo que no cabe en ninguna parte (en directo)".into();
        t.artist = "Una orquesta con un nombre que tampoco cabe, y varios invitados más".into();
    }
    s.shot(dir, "long", &m, None, nothing)?;

    // The words of a song, and what there is without them.
    let mut m = make(2);
    m.panel = Some(Panel::Music);
    m.lyrics.asks = true;
    s.shot(dir, "lyrics-ask", &m, None, nothing)?;
    sample::sing(&mut m, |l| Said::Found(Words::Timed(l)));
    m.settings.lyrics.island = true;
    s.shot(dir, "lyrics", &m, None, nothing)?;
    m.settings.lyrics.later = -5.0;
    s.shot(dir, "lyrics-silence", &m, None, nothing)?;
    m.settings.lyrics.later = 5.0;
    s.shot(dir, "lyrics-before", &m, None, nothing)?;
    m.settings.lyrics = Default::default();
    sample::sing(&mut m, |l| Said::Found(Words::Plain(l.into_iter().map(|l| l.text).collect())));
    s.shot(dir, "lyrics-plain", &m, None, nothing)?;
    for (name, said) in
        [("lyrics-none", Said::Found(Words::Unknown)), ("lyrics-instrumental", Said::Found(Words::Instrumental)), ("lyrics-no-song", Said::NoSong), ("lyrics-failed", Said::Failed(None))]
    {
        sample::sing(&mut m, |_| said);
        s.shot(dir, name, &m, None, nothing)?;
    }
    m.lyrics = Default::default();
    m.lyrics.hear(m.media.track.as_ref(), std::time::Instant::now() - std::time::Duration::from_secs(1));
    s.shot(dir, "lyrics-waiting", &m, None, nothing)?;

    let mut m = make(4);
    m.panel = Some(Panel::Controls);
    s.shot(dir, "controls-many", &m, None, nothing)?;
    let mut m = make(1);
    m.panel = Some(Panel::Controls);
    s.shot(dir, "controls-one", &m, None, nothing)?;

    let mut m = make(2);
    m.panel = None;
    s.shot(dir, "previews", &m, None, |s, p, cx, bar| {
        let page = apps::previews(cx, "Chrome", ROOM.w);
        let button = bar.find(Island::Apps).map_or(Rect::default(), |r| apps::places(cx)[1].1.offset(r.x, r.y));
        s.glass(p, cx.t(), place::above(bar, place::along(&s.room, button), (page.w, page.h)), cx.t().r.panel, &page);
        let page = switcher::page(cx, ROOM.w, ROOM.h);
        let at = rect((ROOM.w - page.w) / 2.0, 120.0, page.w, page.h);
        s.glass(p, cx.t(), at, cx.t().r.panel, &page);
    })?;
    // What an island in a column has to say when the pointer is on it.
    let usual = std::mem::replace(&mut m.settings.bar.islands, vec![Island::Start, Island::Apps, Island::Pill, Island::Performance, Island::Ai, Island::Clock]);
    for (i, name) in [(Island::Pill, "out-music"), (Island::Performance, "out-performance")] {
        m.out = Some((1, i));
        s.shot(dir, name, &m, None, nothing)?;
    }
    m.out = None;
    m.panel = Some(Panel::Performance);
    s.shot(dir, "few", &m, None, nothing)?;
    m.panel = None;
    m.rest.screens = vec![1];
    s.shot(dir, "asleep", &m, None, nothing)?;
    m.rest.notice = Some(3);
    s.shot(dir, "asleep-told", &m, None, nothing)?;
    m.rest = Default::default();
    m.settings.tasks.on = true;
    sample::jobs(&mut m);
    s.shot(dir, "jobs", &m, None, nothing)?;
    m.settings.tasks.place = smoothly_core::settings::Spot::Bubble;
    s.shot(dir, "jobs-bubble", &m, None, nothing)?;
    m.jobs = Default::default();
    m.settings.tasks = Default::default();
    m.settings.bar.islands = usual;
    // The pill in all its states.
    m.notes.all = (1..=4).map(|i| sample::note(i, m.utc - 60)).collect();
    let toast = |id| Toast { id, left: 5000 };
    m.notes.toasts = vec![toast(3)];
    s.shot(dir, "pill-note", &m, None, nothing)?;
    m.notes.toasts = vec![toast(4), toast(3)];
    s.shot(dir, "pill-code", &m, None, nothing)?;
    m.notes.all.push(sample::film(5, m.utc));
    m.notes.toasts = vec![toast(5)];
    s.shot(dir, "pill-film", &m, None, nothing)?;
    m.notes.near = true;
    m.notes.toasts = vec![toast(3), toast(4), toast(1), toast(2)];
    s.shot(dir, "card", &m, None, nothing)?;
    m.notes.toasts = vec![toast(5)];
    s.shot(dir, "card-film", &m, None, nothing)?;
    m.notes.toasts.push(toast(3));
    m.ai.agents[0].phase = smoothly_core::agents::Phase::Approval;
    s.shot(dir, "card-agent", &m, None, nothing)?;
    m.notes.near = false;
    m.settings.notices.alerts = Alerts::Discreet;
    s.shot(dir, "pill-agent", &m, None, nothing)?;
    m.pill.flash = Some(pill::Flash::Volume);
    s.shot(dir, "pill-volume", &m, None, nothing)?;
    let exe = m.controls.sound.sessions[0].exe.clone();
    m.pill.flash = Some(pill::Flash::App(exe, 0.45));
    s.shot(dir, "pill-app-volume", &m, None, nothing)?;
    m.pill.flash = Some(pill::Flash::Shot(1280, 720));
    s.shot(dir, "pill-shot", &m, None, nothing)?;
    m.panel = Some(Panel::Ai);
    m.pill.flash = None;
    s.shot(dir, "ai-agent", &m, None, nothing)?;

    // An island of one's own, in its different forms.
    m.panel = Some(Panel::Settings);
    m.settings.custom.file = "x".into();
    m.settings.bar.islands = vec![Island::Start, Island::Pill, Island::Custom, Island::Controls, Island::Clock];
    for (name, text) in [
        ("custom", r#"{"text": "3 abiertas", "detail": "Incidencias", "value": 0.4}"#),
        ("custom-hot", r#"{"text": "92 %", "detail": "Disco D", "value": 0.92, "hot": true}"#),
        ("custom-plain", r#"{"text": "21 °C"}"#),
    ] {
        m.custom = smoothly_core::custom::parse(text);
        s.shot(dir, name, &m, None, nothing)?;
    }
    // A bar that is too long for the screen.
    m.panel = None;
    m.settings.bar.islands = Island::ALL.into_iter().chain([Island::Custom]).collect();
    let many: Vec<_> = (0..6).flat_map(|_| m.apps.tasks.clone()).collect();
    let few = std::mem::replace(&mut m.apps.tasks, many);
    s.shot(dir, "narrow", &m, None, nothing)?;
    m.apps.tasks = few;
    m.settings = Default::default();
    m.switcher = switcher::Switcher::new(vec![1, 2, 4, 5, 3]);
    // The letters of a name that two of the windows have.
    "chr".bytes().for_each(|c| {
        m.switcher.typed(c.to_ascii_uppercase() as u16, |h| if h < 3 { "Chrome".into() } else { String::new() });
    });
    s.shot(dir, "switcher-typed", &m, None, |s, p, cx, _| {
        let page = switcher::page(cx, ROOM.w, ROOM.h);
        s.glass(p, cx.t(), rect((ROOM.w - page.w) / 2.0, 120.0, page.w, page.h), cx.t().r.panel, &page);
    })?;

    let mut m = Model::new(m.settings.clone());
    m.now = 1_000_000_000;
    m.utc = m.now;
    for (p, name) in [(Panel::Music, "empty-music"), (Panel::Ai, "empty-ai"), (Panel::Calendar, "empty-calendar"), (Panel::Start, "empty-start"), (Panel::Controls, "empty-controls")] {
        m.panel = Some(p);
        s.shot(dir, name, &m, None, nothing)?;
    }
    Ok(())
}
