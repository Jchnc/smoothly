//! What the tools do: from the click on one of them to what is copied and kept in the end.
use crate::act::{Panel, Shot};
use crate::app::{App, Tick};
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::link::{Link, Msg};
use crate::modules::notes;
use crate::modules::pill::Flash;
use crate::modules::tools::Last;
use crate::snip::{self, Aim, Edge, Got, Snip, Use};
use crate::win::Ev;
use smoothly_compose::Bitmap;
use smoothly_core::date::Date;
use smoothly_core::settings::{Island, Tool};
use smoothly_core::toast::Face;
use smoothly_platform::image::{self, Pixels};
use smoothly_platform::notify::Note;
use smoothly_platform::screen::{self, Area};
use smoothly_platform::util::{self, Monitor};
use smoothly_platform::{clipboard, film, power, read, wins};
use std::path::PathBuf;

/// How long a panel takes to fold. It is not to be in the picture.
const FOLDS: u64 = 280;
/// A capture is said for longer than other things: something can be done with it.
const SAYS: u64 = 4500;

/// A capture that has been copied.
pub struct Taken {
    size: (u32, u32),
    file: Option<PathBuf>,
    small: Pixels,
}
/// Something of the tools that lies over the screens.
#[derive(Default)]
pub struct Overlay {
    pub snip: Option<Snip>,
    /// Chosen, but what is open has to go first.
    wanted: Option<Wanted>,
    /// It fades away.
    gone: Option<Snip>,
    film: Option<(film::Film, Option<Edge>)>,
    /// The number of the last film.
    films: u32,
}
#[derive(Clone, Copy)]
enum Wanted {
    Aim(Aim),
    /// A whole screen.
    Whole(Use, isize),
    Code,
}

/// Where the next capture or film goes, by the time it was made.
fn file(films: bool, now: i64) -> Option<PathBuf> {
    let (d, s) = (Date::of(now), now.rem_euclid(86_400));
    let name = format!("Smoothly {}-{:02}-{:02} {:02}.{:02}.{:02}", d.y, d.m, d.d, s / 3600, s / 60 % 60, s % 60);
    let (dir, end) = (screen::folder(films)?, if films { "mp4" } else { "png" });
    // Two within a second are two files.
    (1..100).map(|i| dir.join(if i == 1 { format!("{name}.{end}") } else { format!("{name} ({i}).{end}") })).find(|p| !p.exists())
}
/// Copy it, and write it down. `keep`: among the pictures and not only for drawing on it.
fn take(link: &Link, p: Pixels, keep: bool, now: i64) {
    link.job("capture", move |link| {
        let Ok(png) = image::png(&p) else { return link.send(Msg::Shot(None)) };
        if !clipboard::write_picture(&p, &png) {
            return link.send(Msg::Shot(None));
        }
        let to = if keep { file(false, now) } else { Some(std::env::temp_dir().join("smoothly-capture.png")) };
        let file = to.filter(|f| std::fs::write(f, &png).is_ok());
        let k = (320.0 / p.w.max(p.h) as f32).min(1.0);
        let small = p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32);
        link.send(Msg::Shot(Some(Taken { size: (p.w, p.h), file, small })));
    });
}

impl App {
    /// `here`: the panel is open, and some of them unfold in it.
    pub fn tool(&mut self, which: Tool, screen: isize) {
        let inside = self.shown.panel.is_some_and(|p| p.1 == Panel::Tools);
        match which {
            Tool::Record if self.overlay.film.is_some() => {
                // It says so itself once it is written.
                self.overlay.film = None;
                self.m.tools.film = None;
            }
            Tool::Capture | Tool::Record => {
                let what = if which == Tool::Capture { Use::Capture } else { Use::Film };
                self.want(match self.m.tools.shot {
                    Shot::Area => Wanted::Aim(Aim::Area(what)),
                    Shot::Window => Wanted::Aim(Aim::Window(what)),
                    Shot::Screen => Wanted::Whole(what, screen),
                });
            }
            Tool::Text => self.want(Wanted::Aim(Aim::Area(Use::Text))),
            Tool::Color => self.want(Wanted::Aim(Aim::Color)),
            Tool::Measure => self.want(Wanted::Aim(Aim::Measure)),
            Tool::Zoom => self.want(Wanted::Aim(Aim::Zoom)),
            Tool::Code | Tool::Awake if inside => {
                let open = &mut self.m.tools.open;
                *open = (*open != Some(which)).then_some(which);
            }
            Tool::Code => self.want(Wanted::Code),
            Tool::Awake => {
                // From the bar it is on or off, however long it was to last.
                let minutes = self.m.tools.awake.and_then(|a| a.minutes);
                self.stay_awake(minutes);
                let on = self.m.tools.awake.is_some();
                self.say(Icon::Cup, if on { t("Seguirá despierto", "It stays awake") } else { t("Ya puede dormir", "It may sleep again") });
            }
        }
    }
    pub fn read_code(&mut self) {
        self.want(Wanted::Code);
    }
    pub fn stay_awake(&mut self, minutes: Option<u32>) {
        let now = self.clock();
        self.m.tools.wake(minutes, now);
        power::awake(self.m.tools.awake.is_some());
        self.later(Tick::Second, 0);
    }
    fn want(&mut self, w: Wanted) {
        if self.overlay.snip.is_some() {
            return;
        }
        let open = self.shown != Default::default();
        self.close(true);
        self.shown.previews = None;
        self.overlay.wanted = Some(w);
        self.later(Tick::Snip, if open { FOLDS } else { 0 });
    }
    /// What is open has gone: begin.
    pub fn begin(&mut self) {
        self.overlay.gone = None;
        let Some(w) = self.overlay.wanted.take() else { return };
        let monitors: Vec<Monitor> = self.screens.iter().map(|s| s.m.clone()).collect();
        match w {
            Wanted::Aim(aim) => {
                self.remember();
                match Snip::new(&self.gfx, self.m.theme, self.motion, self.m.settings.look.size, &monitors, aim, util::cursor()) {
                    Ok(s) => {
                        s.focus();
                        self.overlay.snip = Some(s);
                    }
                    Err(e) => eprintln!("snip: {e}"),
                }
            }
            Wanted::Whole(what, screen) => {
                let Some(m) = monitors.iter().find(|m| m.id == screen) else { return };
                let a = Area::new(m.x, m.y, m.w, m.h);
                if let Some(p) = screen::grab(a) {
                    self.got(Got::Area(what, a, p));
                }
            }
            Wanted::Code => {
                let all: Vec<Pixels> = monitors.iter().filter_map(|m| screen::grab(Area::new(m.x, m.y, m.w, m.h))).collect();
                self.link.job("code", move |link| link.send(Msg::Code(all.iter().find_map(read::code))));
            }
        }
    }
    /// Whether this was meant for what lies over the screens, and is done with.
    pub fn overlaid(&mut self, e: &Ev) -> bool {
        let Some(s) = &mut self.overlay.snip else { return false };
        let got = match e {
            // The keyboard has gone somewhere else, so Esc would not end it any more.
            Ev::Active(_, false) if !s.ours(wins::foreground()) => Got::Over,
            Ev::Move(h, ..) | Ev::Press(h, ..) | Ev::Release(h, ..) | Ev::Wheel(h, ..) | Ev::Active(h, _) if !s.ours(*h) => return false,
            Ev::Move(..) | Ev::Press(..) | Ev::Release(..) | Ev::Wheel(..) | Ev::Leave(_) | Ev::Active(..) | Ev::Key(_) | Ev::Char(_) | Ev::Ime(_) | Ev::Lost => s.input(e),
            Ev::Display | Ev::Visible(false) => {
                self.got(Got::Over);
                return false;
            }
            _ => return false,
        };
        self.got(got);
        true
    }
    fn got(&mut self, g: Got) {
        if g == Got::Nothing {
            return;
        }
        let whole = self.overlay.snip.is_none();
        if let Some(s) = self.overlay.snip.take() {
            self.give_back(true);
            s.leave();
            self.overlay.gone = Some(s);
            self.later(Tick::Snip, Snip::LEAVES);
        }
        self.dirty = true;
        match g {
            Got::Area(Use::Capture, _, p) => take(&self.link, p, self.m.settings.tools.save, util::local_now()),
            Got::Area(Use::Text, _, p) => self.link.job("words", move |link| {
                let words = read::words(&p).inspect_err(|e| eprintln!("words: {e}")).ok();
                link.send(Msg::Words(words.filter(|w| !w.trim().is_empty())));
            }),
            Got::Area(Use::Film, a, _) => self.film(a, whole),
            Got::Color(c) => {
                self.m.tools.color = Some(c);
                self.copy(&snip::hex(c), &t(format!("{} copiado", snip::hex(c)), format!("{} copied", snip::hex(c))));
            }
            Got::Size(w, h) => self.copy(&format!("{w} × {h}"), &t(format!("{w} × {h} copiado"), format!("{w} × {h} copied"))),
            Got::Over | Got::Nothing => {}
        }
    }
    fn copy(&mut self, what: &str, says: &str) {
        if clipboard::write(what) {
            self.say(Icon::Check, says);
        }
    }
    fn film(&mut self, a: Area, whole: bool) {
        // Smaller than this no film can be.
        let Some(to) = file(true, util::local_now()).filter(|_| a.w >= 64 && a.h >= 64) else {
            return self.say(Icon::Offline, t("No se pudo grabar", "It could not be filmed"));
        };
        let monitors: Vec<Monitor> = self.screens.iter().map(|s| s.m.clone()).collect();
        // Around a whole screen there is nothing to be told apart.
        let edge = if whole { None } else { Edge::new(&self.gfx, self.m.settings.look.size, &monitors, a).ok() };
        self.overlay.films += 1;
        let (n, link) = (self.overlay.films, std::sync::Mutex::new(self.link.clone()));
        let done = std::sync::Arc::new(move |f| link.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Filmed(n, f)));
        self.overlay.film = Some((film::start(a, to, done), edge));
        self.m.tools.film = Some(self.clock());
        self.later(Tick::Second, 0);
    }
    /// Whether a tool has the screens to itself.
    pub fn busy_with_tool(&self) -> bool {
        self.overlay.snip.is_some() || self.overlay.film.is_some()
    }
    /// The bar has come forward. What the tools show lies above it.
    pub fn raise_tools(&self) {
        self.overlay.snip.iter().for_each(|s| s.raise());
        self.overlay.film.iter().filter_map(|f| f.1.as_ref()).for_each(|e| e.raise());
    }

    pub fn taken(&mut self, s: Option<Taken>) {
        let Some(s) = s else { return self.say(Icon::Offline, t("No se pudo capturar", "It could not be captured")) };
        let small = Bitmap::new(s.small.w, s.small.h, s.small.bgra);
        self.m.tools.last = Some(Last { file: s.file, small: Some(small) });
        self.m.pill.flash = Some(Flash::Shot(s.size.0, s.size.1));
        self.later(Tick::Flash, SAYS);
    }
    pub fn words(&mut self, s: Option<String>) {
        let Some(s) = s else { return self.say(Icon::Text, t("No hay texto ahí", "There is no text there")) };
        self.copy(&s, t("Texto copiado", "Text copied"));
        self.m.tools.text = Some(s);
    }
    pub fn code(&mut self, s: Option<String>) {
        let Some(s) = s else { return self.say(Icon::Qr, t("No hay ningún código a la vista", "There is no code in sight")) };
        self.m.tools.code = read::encode(&s).map(|c| (c, s));
        self.show_code();
    }
    /// What it says is there to be read before anybody opens it.
    fn show_code(&mut self) {
        self.m.tools.open = Some(Tool::Code);
        let here = self.here();
        let there = self.screen(here).is_some_and(|s| s.plate(Island::Tools).is_some());
        match there {
            true => self.open(Panel::Tools, here),
            // It has been taken off the bar meanwhile.
            false => {
                if let Some((_, s)) = self.m.tools.code.clone() {
                    self.copy(&s, t("Código copiado", "Code copied"));
                }
            }
        }
    }
    pub fn make_code(&mut self) {
        let copied = clipboard::read().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        match copied.and_then(|s| Some((read::encode(&s)?, s))) {
            Some(c) => self.m.tools.code = Some(c),
            None => self.say(Icon::Qr, t("Copia antes un texto corto", "Copy a short text first")),
        }
    }
    pub fn filmed(&mut self, n: u32, made: Option<film::Made>) {
        // The next one may have begun already.
        if n == self.overlay.films {
            (self.overlay.film, self.m.tools.film) = (None, None);
        }
        let Some(f) = made else {
            self.say(Icon::Offline, t("No se pudo grabar", "It could not be filmed"));
            return self.later(Tick::Flash, SAYS);
        };
        self.m.tools.last = Some(Last { file: Some(f.file.clone()), small: None });
        let face = f.small.map(|p| {
            let path = f.file.to_string_lossy().into_owned();
            self.m.pictures.put(format!("face:{path}"), Some(p));
            Face { path, round: false }
        });
        let folder = f.file.parent().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        self.notify(Note {
            id: 0,
            app: t("la grabación", "the film").into(),
            aumid: notes::FILM.into(),
            title: t("Grabación guardada", "Film saved").into(),
            body: format!("{} · {} · {folder}", lang::clock(f.seconds), lang::size(f.bytes)),
            at: util::now(),
            face,
            link: Some(f.file.to_string_lossy().into()),
            source: None,
            tray: None,
        });
        // Whoever is not to be disturbed still wants to know that it went well.
        if self.m.notes.toasts.is_empty() && self.shown.panel.is_none_or(|p| p.1 != Panel::Calendar) {
            self.say(Icon::Film, t("Grabación guardada", "Film saved"));
            self.later(Tick::Flash, SAYS);
        }
    }
    pub fn again(&mut self, which: Tool) {
        let tools = &self.m.tools;
        match which {
            Tool::Color => {
                if let Some(c) = tools.color {
                    self.got(Got::Color(c));
                }
            }
            Tool::Text => self.words(tools.text.clone()),
            Tool::Code => {
                if let Some((_, s)) = tools.code.clone() {
                    self.copy(&s, t("Copiado", "Copied"));
                }
            }
            _ => {
                if let Some(f) = tools.last.as_ref().and_then(|l| l.file.clone()) {
                    self.close(false);
                    self.open_file(f.to_string_lossy().into());
                }
            }
        }
    }
    pub fn draw(&mut self) {
        let file = self.m.tools.last.as_ref().filter(|l| l.small.is_some()).and_then(|l| l.file.clone());
        if let Some(f) = file {
            self.close(false);
            self.m.pill.flash = None;
            wins::let_forward();
            util::thread("draw", move || {
                util::run("mspaint.exe", &format!("\"{}\"", f.display()), false);
            });
        }
    }
    /// End whatever goes on, as when the program itself ends.
    pub fn put_away(&mut self) {
        self.overlay = Overlay::default();
    }
}
