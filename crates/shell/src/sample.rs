//! Invented data, for pictures of the interface and for looking at it without touching anything real.
use crate::icon::{self, Icon};
use crate::lang::t;
use crate::modules::{
    controls::Screen,
    lyrics::Said,
    notes::{Item, FILM},
    start::Recent,
    Model,
};
use smoothly_compose::{Bitmap, Gfx, Painter, Path, TextStyle};
use smoothly_core::agents::{Agent, Phase};
use smoothly_core::color::{rgb, Color};
use smoothly_core::date::{Date, DAY};
use smoothly_core::lyrics::Line;
use smoothly_core::removal::Remove;
use smoothly_core::settings::{Language, Settings};
use smoothly_core::tasks::Shortcut;
use smoothly_core::toast::Face;
use smoothly_core::usage::{Plan, Window};
use smoothly_core::{rect, Rect};
use smoothly_platform::apps::App;
use smoothly_platform::audio::{Device, Session, Sound};
use smoothly_platform::gpu::Gpu;
use smoothly_platform::image::Pixels;
use smoothly_platform::media::Track;
use smoothly_platform::net;
use smoothly_platform::notify::Note;
use smoothly_platform::stats::{Process, Stats};
use smoothly_platform::tray;
use smoothly_platform::wins::Win;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

#[rustfmt::skip]
fn bar() -> [(&'static str, u32, Icon, usize); 6] { [
    ("T3 Code", 0x34383b, Icon::Agent, 1),
    ("Chrome", 0x3d7be0, Icon::Web, 2),
    ("Discord", 0x5b66d6, Icon::Chat, 1),
    ("Steam", 0x25506f, Icon::Game, 1),
    (t("Explorador", "Files"), 0xc98a1b, Icon::Folder, 0),
    ("Terminal", 0x44494c, Icon::Terminal, 0),
] }
#[rustfmt::skip]
fn tiles() -> [(&'static str, u32, Icon); 12] { [
    ("Editor", 0x2d6fb0, Icon::Code),
    (t("Música", "Music"), 0x2f8f5b, Icon::Music),
    (t("Fotos", "Photos"), 0xa3547f, Icon::Picture),
    (t("Notas", "Notes"), 0xb98a1f, Icon::Document),
    (t("Calculadora", "Calculator"), 0x50575b, Icon::Calculator),
    (t("Dibujo", "Paint"), 0xb3563f, Icon::Sun),
    (t("Correo", "Mail"), 0x3f78b8, Icon::Chat),
    (t("Vídeo", "Video"), 0x7a4fb0, Icon::Film),
    (t("Grabadora", "Recorder"), 0xb0434a, Icon::Microphone),
    (t("Mapas", "Maps"), 0x3c8a6a, Icon::Web),
    (t("Procesos", "Processes"), 0x3d7f86, Icon::Terminal),
    (t("Ajustes", "Settings"), 0x6a7075, Icon::Settings),
] }

fn picture(g: &Gfx, w: u32, h: u32, draw: impl FnOnce(&mut Painter)) -> Pixels {
    Pixels { w, h, bgra: g.offscreen(w, h, 1.0, draw).unwrap_or_else(|_| vec![0; (w * h * 4) as usize]) }
}
fn tile(g: &Gfx, colour: u32, i: Icon) -> Pixels {
    picture(g, 96, 96, |p| {
        let a = rect(0.0, 0.0, 96.0, 96.0);
        p.fill(a, 25.0, rgb(colour));
        p.fill_gradient(a, 25.0, &[(0.0, Color::WHITE.alpha(0.2)), (0.6, Color::WHITE.alpha(0.0))], false);
        icon::draw(p, i, a, 56.0, Color::WHITE);
    })
}

/// What somebody has done with the tools.
pub fn tools(g: &Gfx) -> crate::modules::tools::Tools {
    let seen = picture(g, 320, 200, |p| wallpaper(p, rect(0.0, 0.0, 320.0, 200.0)));
    let says = "https://example.com/menu".to_string();
    crate::modules::tools::Tools {
        last: Some(crate::modules::tools::Last { file: Some("x.png".into()), small: Some(shared(seen)) }),
        color: Some(0xe27a58),
        text: Some(t("Reunión a las 4, sala norte. Llevar el informe.", "Meeting at 4, north room. Bring the report.").into()),
        code: smoothly_platform::read::encode(&says).map(|c| (c, says)),
        ..Default::default()
    }
}

/// A quiet evening over a lake: something to see the glass against.
pub fn wallpaper(p: &Painter, a: Rect) {
    // Drawn on 1180 × 738, and cut where the screen has another shape.
    let k = (a.w / 1180.0).max(a.h / 738.0);
    let at = (a.cx() - 590.0 * k, a.cy() - 369.0 * k);
    let y = |v: f32| at.1 + v * k;
    p.fill_gradient(a, 0.0, &[(0.0, rgb(0x2f6675)), (0.45, rgb(0x86aeb0)), (0.62, rgb(0xf0cfa4)), (1.0, rgb(0xf0cfa4))], false);
    p.circle(at.0 + 792.0 * k, y(330.0), 44.0 * k, rgb(0xfff0cf));
    let hills = [
        (
            "M0 372C70 340 110 290 170 268c40-14 66 34 112 44 60 14 92-68 150-78 54-8 88 72 150 92 66 22 112-20 172-6 74 18 116 66 178 40 66-28 110-84 160-82 40 2 62 36 88 50v160H0z",
            0x7d9da1,
            0xa9b3a8,
            1.0,
        ),
        ("M0 330c50-14 88-74 140-84 44-8 74 62 128 92 70 38 128 44 206 72 60 22 130 34 196 30 90-6 130-52 206-92 66-34 108-94 168-88 54 6 92 52 136 70v160H0z", 0x46707b, 0x64878a, 1.0),
        ("M140 246c44-8 74 62 128 92 70 38 128 44 206 72l40 80H210c30-90-20-150-70-244z", 0x173944, 0x173944, 0.5),
        ("M0 398c62-6 108-34 160-22 70 16 112 66 196 78 90 14 160 12 240 14 110 2 178-14 262-46 92-34 172-88 322-72v150H0z", 0x234a56, 0x2f5964, 1.0),
    ];
    for (d, top, bottom, o) in hills {
        p.fill_path_gradient(&Path::parse(d), at, k, &[(0.0, rgb(top).alpha(o)), (1.0, rgb(bottom).alpha(o))], (0.0, y(240.0)), (0.0, y(480.0)));
    }
    let lake = rect(a.x, y(478.0), a.w, a.bottom() - y(478.0));
    p.fill_gradient(lake, 0.0, &[(0.0, rgb(0xd9b98f)), (0.3, rgb(0x5d8a90)), (1.0, rgb(0x173842))], false);
    for (x, top, w) in [(742.0, 486.0, 100.0), (756.0, 499.0, 76.0), (728.0, 514.0, 118.0), (764.0, 531.0, 58.0), (748.0, 552.0, 84.0)] {
        p.fill(rect(at.0 + x * k, y(top), w * k, 4.0 * k), 0.0, rgb(0xffe9c4).alpha(0.6));
    }
    p.fill_path(&Path::parse("M0 640c90-26 150-60 250-56 96 4 150 52 262 66 128 16 212-2 330 4 130 6 220-44 338-50v134H0z"), at, k, rgb(0x0e2830));
}
/// Words of an invented song, one every four seconds around the place it is at.
pub fn sing(m: &mut Model, words: impl FnOnce(Vec<Line>) -> Said) {
    let lines = [
        t("Se enciende la ciudad despacio", "The city lights up slowly"),
        t("y tu ventana sigue igual", "and your window stays the same"),
        t("Yo cuento luces en el río por si una de ellas sabe regresar", "I count the lights along the river in case one of them knows the way"),
        "",
        t("Quédate un rato más conmigo", "Stay with me a little longer"),
        t("que la tarde no tiene prisa", "the evening is in no hurry"),
        t("Si el viento pregunta tu nombre", "If the wind asks for your name"),
        t("le respondo con tu risa", "I answer with your laughter"),
    ];
    let lines = lines.iter().enumerate().map(|(i, l)| Line { at: 78.0 + 4.5 * i as f64, text: l.to_string() }).collect();
    let Some(track) = m.media.track.clone() else { return };
    let l = &mut m.settings.lyrics;
    (l.agreed, l.panel) = (true, true);
    m.lyrics = Default::default();
    m.lyrics.hear(Some(&track), Instant::now());
    let ask = m.lyrics.ask(&track);
    m.lyrics.learn(ask.id, track.duration, words(lines), 0.0, Instant::now());
}

fn cover(p: &Painter) {
    let a = rect(0.0, 0.0, 300.0, 300.0);
    p.fill_gradient(a, 0.0, &[(0.0, rgb(0x5b3b63)), (0.45, rgb(0xe27a58)), (0.7, rgb(0xffc27d))], false);
    p.circle(180.0, 150.0, 45.0, rgb(0xfff0cd));
    for (d, c) in [("M0 64C22 48 38 60 56 66s30-8 44-6v40H0z", 0xa8455b), ("M0 78c24-14 48 6 100-10v32H0z", 0x6b2c50), ("M0 90c30-8 60 4 100-4v14H0z", 0x37193a)] {
        p.fill_path(&Path::parse(d), (0.0, 0.0), 3.0, rgb(c));
    }
}

/// A model with a bit of everything, on an afternoon in December.
pub fn model(g: &Gfx, screens: usize) -> Model {
    let mut m = Model::new(Settings::default());
    m.settings.look.language = t(Language::Es, Language::En);
    m.now = Date::new(2026, 12, 28).at(15 * 60 + 7);
    m.utc = m.now + 5 * 3600;
    let app = |name: &str| App { id: name.into(), name: name.into(), target: format!("C:\\{name}.exe"), shared: false, place: String::new(), remove: Remove::No };
    for (name, c, i, _) in bar() {
        m.apps.installed.push(app(name));
        m.apps.shortcuts.push(Shortcut { id: name.into(), program: String::new(), file: String::new() });
        m.pictures.put(name.into(), Some(tile(g, c, i)));
    }
    for (name, c, i) in tiles() {
        m.apps.installed.push(app(name));
        m.start.used.push(name.into());
        m.pictures.put(name.into(), Some(tile(g, c, i)));
    }
    let titles = ["Smoothly", t("Islas de cristal", "Glass islands"), t("Radios anidados", "Nested corners"), "#general", t("Biblioteca", "Library")];
    let owners = bar().into_iter().flat_map(|b| std::iter::repeat_n(b.0, b.3));
    let windows = owners
        .zip(titles)
        .enumerate()
        .map(|(i, (app, title))| (Win { hwnd: i as isize + 1, title: title.into(), aumid: app.into(), exe: format!("C:\\{app}.exe"), pid: 0, minimized: false, monitor: 1 }, None));
    m.apps.see(windows.collect(), None, &[]);
    m.apps.active = 1;
    m.switcher.windows = vec![1, 2, 4, 5, 3];
    m.switcher.at = 1;

    m.media.hear(Some(Track {
        app: t("Música", "Music").into(),
        title: t("Luz de invierno", "Winter light").into(),
        artist: "Nara".into(),
        album: String::new(),
        film: false,
        cover: Some(Arc::new(picture(g, 300, 300, |p| cover(p)))),
        playing: true,
        position: 88.0,
        duration: 214.0,
        at: Instant::now(),
        rate: 1.0,
        steady: true,
        can_next: true,
        can_prev: true,
        can_seek: true,
        sources: 1,
    }));

    let gb = |v: f64| (v * (1u64 << 30) as f64) as u64;
    let threads = [22, 8, 14, 5, 68, 31, 9, 4, 18, 12, 7, 3, 26, 6, 10, 5].map(|v| v as f32 / 100.0).to_vec();
    let past = [6, 8, 6, 7, 6, 9, 8, 6, 12, 10, 8, 7, 9, 6, 6, 8, 6, 18, 34, 22, 9, 8, 12, 7, 6, 8, 9, 14, 9, 8];
    let top = [("Chrome", 1.9), ("T3 Code", 0.9), ("Discord", 0.8)].map(|(n, v)| Process { exe: format!("C:\\{n}.exe"), cpu: 0.0, memory: gb(v) });
    let stats = Stats { cpu: 0.13, threads, mem_used: gb(12.9), mem_total: gb(31.4), down: 2.4e6, up: 3.1e5, ..Default::default() };
    for v in past {
        m.performance.hear(stats.clone(), Some(Gpu { load: v as f32 / 100.0, heat: Some(47.0), memory: Some((gb(3.2), gb(12.0))) }), Some(top.to_vec()));
    }

    let plan = |id: &str, name: &str, used: f32, left: i64, week: f32, days: i64| {
        let w = |used, length, resets_at| Window { label: String::new(), used, length, resets_at };
        Plan { id: id.into(), name: name.into(), maker: id.into(), windows: vec![w(used, 5 * 3600, m.utc + left * 60), w(week, 7 * DAY, m.utc + days * DAY)], seen: m.utc, spare: 0 }
    };
    m.ai.plans = vec![plan("claude", "Claude", 32.0, 130, 19.0, 3), plan("codex", "Codex", 48.0, 225, 43.0, 6)];
    m.ai.agents = vec![Agent { id: "1".into(), title: t("Construir la barra", "Build the bar").into(), project: "smoothly".into(), run: "r".into(), phase: Phase::Working }];

    let c = &mut m.controls;
    let session = |n: &str, volume| Session { exe: format!("C:\\{n}.exe"), volume, muted: false, playing: true };
    let device = |id: &str, name: &str, headphones| Device { id: id.into(), name: name.into(), headphones };
    let quiet = |s: Session| Session { playing: false, ..s };
    c.sound = Sound {
        volume: 0.46,
        muted: false,
        quiet: Some(false),
        device: "Auriculares".into(),
        devices: vec![
            device("Auriculares", t("Auriculares (WH-1000XM5)", "Headphones (WH-1000XM5)"), true),
            device("Altavoces", t("Altavoces (Realtek(R) Audio)", "Speakers (Realtek(R) Audio)"), false),
            device("Monitor", "4 - CR270ZA (2- AMD High Definition Audio Device)", false),
        ],
        sessions: vec![
            session(t("Música", "Music"), 0.8),
            session("Discord", 0.64),
            quiet(session("Chrome", 1.0)),
            Session { muted: true, ..quiet(session("Steam", 0.4)) },
            Session { exe: String::new(), ..quiet(session("", 0.5)) },
        ],
        turned: Default::default(),
    };
    c.net.online = true;
    (c.net.wifi, c.net.bluetooth, c.net.airplane) = (Some(true), Some(true), Some(false));
    c.net.wired = vec![net::Wired { name: "Ethernet".into(), plugged: true, speed: 1_000_000_000, used: true }];
    c.net.networks =
        [(t("Casa", "Home"), 92, true, true), (t("Casa 5G", "Home 5G"), 74, true, false), (t("Vecinos", "Neighbours"), 48, true, false), (t("Cafetería", "Coffee shop"), 21, false, false)]
            .map(|(n, signal, secure, known)| net::Wifi { ssid: n.into(), signal, secure, known, connected: false, profile: n.into() })
            .to_vec();
    c.night = Some(false);
    let wall = |w: u32, h: u32| {
        let p = picture(g, w, h, |p| wallpaper(p, rect(0.0, 0.0, w as f32, h as f32)));
        Some(Bitmap::new(p.w, p.h, p.bgra))
    };
    let all = [
        (t("Principal", "Main"), rect(1920.0, 0.0, 2560.0, 1440.0), 0.72),
        (t("Izquierdo", "Left"), rect(0.0, 360.0, 1920.0, 1080.0), 0.45),
        (t("Derecho", "Right"), rect(4480.0, -300.0, 1080.0, 1920.0), 0.6),
        (t("Superior", "Upper"), rect(1920.0, -1080.0, 2560.0, 1080.0), 0.5),
    ];
    c.screens = all
        .into_iter()
        .take(screens)
        .enumerate()
        .map(|(i, (n, at, v))| Screen { device: n.into(), primary: i == 0, id: i as isize + 1, name: n.into(), at, light: Some(v), soft: false, wall: wall((at.w / 6.0) as u32, (at.h / 6.0) as u32) })
        .collect();
    c.screens.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
    for (i, (n, colour, sign)) in [
        (t("Ratón", "Mouse"), 0x50575b, Icon::Settings),
        ("Steam", 0x25506f, Icon::Game),
        (t("Seguridad", "Security"), 0x3c8a6a, Icon::Check),
        (t("Copia en la nube", "Cloud backup"), 0x3f78b8, Icon::Web),
    ]
    .into_iter()
    .enumerate()
    {
        let p = tile(g, colour, sign);
        c.tray_of.push(String::new());
        c.tray.push(tray::Icon::example(i as u32, n, p.clone()));
        c.tray_art.push(Some(Bitmap::new(p.w, p.h, p.bgra)));
    }

    for (n, letters, colour) in [("vm", "VM", 0xb3563f), ("nr", "NR", 0x3c8a6a)] {
        let p = picture(g, 96, 96, |p| {
            let a = rect(0.0, 0.0, 96.0, 96.0);
            p.fill(a, 0.0, rgb(colour));
            p.fill_gradient(a, 0.0, &[(0.0, Color::WHITE.alpha(0.25)), (0.8, Color::WHITE.alpha(0.0))], false);
            p.text(letters, a, TextStyle::new(33.0, 600, Color::WHITE).center());
        });
        m.pictures.put(format!("face:{n}"), Some(p));
    }
    let layout = |id, name: &str, short: &str| smoothly_core::keyboard::Layout { id, name: name.into(), short: short.into(), ..Default::default() };
    m.keyboard = smoothly_platform::keyboard::Now {
        layouts: vec![layout(1, t("español, Latinoamericano", "Spanish, Latin American"), "ES"), layout(2, t("inglés, Internacional", "English, International"), "EN")],
        id: 1,
        ..Default::default()
    };
    m.notes.all = vec![note(1, m.utc - 12 * 60), note(2, m.utc - 64 * 60)];
    m.notes.seen = false;
    m.calendar.place = Some((-12.05, -77.04));
    let file = |name: &str, dir: &str| Recent { name: name.into(), path: format!("{dir}\\{name}") };
    m.start.recent = vec![file("PLAN.md", r"D:\Projects"), file("islands.html", r"D:\Projects\design"), file("lake.png", r"D:\Pictures")];
    let doc = picture(g, 256, 170, |p| {
        p.fill(rect(0.0, 0.0, 256.0, 170.0), 0.0, rgb(0xe9ebea));
        p.fill(rect(26.0, 24.0, 92.0, 12.0), 3.0, rgb(0x26292b));
        for (i, w) in [190, 176, 200, 122, 188, 166, 76].into_iter().enumerate() {
            p.fill(rect(26.0, 52.0 + i as f32 * 14.0, w as f32, 5.0), 2.0, rgb(if i == 3 { 0xd3a90c } else { 0xa9afb0 }));
        }
    });
    m.pictures.put(r"preview:D:\Projects\PLAN.md".into(), Some(doc));
    m.pictures.put(r"preview:D:\Pictures\lake.png".into(), Some(picture(g, 256, 160, |p| wallpaper(p, rect(0.0, 0.0, 256.0, 160.0)))));
    m
}

/// Something of every kind that takes a while: a download, a copy, an agent, and one that went wrong.
pub fn jobs(m: &mut Model) {
    use smoothly_core::jobs::Said;
    use smoothly_core::settings::Work;
    let files = t("Explorador", "Files");
    m.media.now = 60_000;
    for (h, app, work, share) in [(2, "Chrome", Work::Downloads, 0.38), (4, "Steam", Work::Downloads, 0.72), (9, files, Work::Copies, 0.9)] {
        let who = || (app.to_string(), work, String::new());
        m.jobs.hear(h, Said::Share(share * 0.5), 30_000, who);
        m.jobs.hear(h, Said::Share(share), 60_000, who);
    }
    m.jobs.hear(4, Said::Failed, 59_000, || (String::new(), Work::Downloads, String::new()));
    m.jobs.agents("T3 Code", 10_000, &[("1".into(), t("Construir la barra", "Build the bar").into())], &[]);
}

/// Four that differ: from a person, with a code, from a site, and a plain one.
pub fn note(which: u32, at: i64) -> Item {
    let face = |f: &str| Some(Face { path: f.into(), round: true });
    let (app, title, body, source, face) = match which {
        1 => (
            "Chrome",
            t("Nico comentó tu propuesta", "Nico commented on your design"),
            t("Me gusta cómo quedó la barra, le subiría un poco el contraste.", "The bar turned out great, I would add a bit of contrast."),
            Some("github.com"),
            face("nr"),
        ),
        2 => ("Steam", t("Descarga completada", "Download complete"), t("Ya puedes jugar.", "Ready to play."), None, None),
        3 => ("Discord", "Vera Molina", t("¿Entras a la partida? Ya estamos todos conectados y falta uno.", "Joining the game? We are all online and one short."), None, face("vm")),
        _ => (t("Correo", "Mail"), t("Tu código de acceso", "Your sign-in code"), t("Tu código es 482913", "Your code is 482913"), None, None),
    };
    Item::new(Note { id: which, app: app.into(), aumid: app.into(), title: title.into(), body: body.into(), at, face, link: None, source: source.map(str::to_string), tray: None })
}

/// What is told of a film that has been made.
pub fn film(which: u32, at: i64) -> Item {
    let (title, body) = (t("Grabación guardada", "Film saved"), t("0:24 · 12,4 MB · Vídeos", "0:24 · 12.4 MB · Videos"));
    let face = Some(Face { path: "nr".into(), round: false });
    Item::new(Note {
        id: which,
        app: t("la grabación", "the film").into(),
        aumid: FILM.into(),
        title: title.into(),
        body: body.into(),
        at,
        face,
        link: Some("film.mp4".into()),
        source: None,
        tray: None,
    })
}

pub fn shared(b: Pixels) -> Rc<Bitmap> {
    Bitmap::new(b.w, b.h, b.bgra)
}
