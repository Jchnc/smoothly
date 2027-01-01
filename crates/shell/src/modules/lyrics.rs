//! The words of what plays: what is known of them, when they are asked for, and what they look like in the panel.
use super::{Cx, Model};
use crate::act::Act;
use crate::icon::Icon;
use crate::lang::t;
use crate::ui;
use crate::ui::{key, Live, Page, Roll, Tone, Ui};
use smoothly_compose::TextStyle;
use smoothly_core::lyrics::{self as core, Line, Song, Words};
use smoothly_core::{rect, Rect};
use smoothly_platform::media::Track;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// What came of asking.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Found(Words),
    /// It does not look like a song, so nobody was asked.
    NoSong,
    /// It did not work, and the server may want so many seconds of peace.
    Failed(Option<u64>),
}

#[derive(Clone, Debug, Default)]
enum State {
    /// Not asked yet.
    #[default]
    New,
    Asked,
    Here(Rc<Words>),
    NoSong,
    Failed,
}

/// A song has to play for so long before anybody is asked: many are only passed by.
const SETTLED: Duration = Duration::from_millis(2000);
/// What comes sooner needs no sign that something is going on.
const SOON: Duration = Duration::from_millis(500);
/// Lines begin to move a little before they are sung, and have arrived then.
const LEAD: f64 = 0.15;
/// So many songs are remembered.
const MANY: usize = 300;

pub struct Lyrics {
    /// The song all of this is about.
    song: Option<u64>,
    state: State,
    /// Not to be asked before.
    due: Instant,
    /// Since when something is to be seen and is not there.
    since: Instant,
    /// How long the song was when it was asked for, and how often that was.
    length: f64,
    asked: u32,
    /// Vain tries.
    tries: u32,
    /// The user wants it, whatever it looks like.
    forced: bool,
    /// Before that the server wants to be left alone, whichever song it is.
    peace: Option<Instant>,
    /// What was found, or that nothing was, and for how long a song.
    known: HashMap<u64, (Rc<Words>, f64)>,
    /// The user is told what it takes.
    pub asks: bool,
    picks: u32,
}
impl Default for Lyrics {
    fn default() -> Self {
        let now = Instant::now();
        Lyrics { song: None, state: State::New, due: now, since: now, length: 0.0, asked: 0, tries: 0, forced: false, peace: None, known: HashMap::new(), asks: false, picks: 0 }
    }
}

/// What is to be asked.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub id: u64,
    pub song: Song,
    pub app: String,
    pub forced: bool,
}

fn id(t: &Track) -> u64 {
    key(&(&t.app, &t.title, &t.artist, &t.album))
}
/// As far apart they are still the same recording.
fn as_long(a: f64, b: f64) -> bool {
    (a - b).abs() <= 3.0
}

impl Lyrics {
    /// This plays now.
    pub fn hear(&mut self, track: Option<&Track>, now: Instant) {
        let Some(track) = track else {
            (self.song, self.state) = (None, State::New);
            return;
        };
        let id = id(track);
        if self.song != Some(id) {
            *self = Lyrics { song: Some(id), due: now + SETTLED, since: now, peace: self.peace, known: std::mem::take(&mut self.known), asks: self.asks, picks: self.picks, ..Default::default() };
        } else if self.asked == 0 || as_long(self.length, track.duration) || self.asked > 2 {
            // As it was. Some streams get longer all the time, which is no reason to ask for ever.
            if self.asked > 0 || !matches!(self.state, State::New) {
                return;
            }
        } else {
            // The title was there before the length.
            (self.state, self.due, self.since) = (State::New, now + SETTLED, now);
        }
        if let Some((w, _)) = self.known.get(&id).filter(|k| as_long(k.1, track.duration)) {
            self.state = State::Here(w.clone());
        }
    }
    /// When to ask, if that is still to be done.
    pub fn due(&self) -> Option<Instant> {
        self.song?;
        matches!(self.state, State::New | State::Failed).then(|| self.peace.map_or(self.due, |p| p.max(self.due)))
    }
    /// It is asked for now.
    pub fn ask(&mut self, track: &Track) -> Ask {
        if !matches!(self.state, State::Failed) {
            self.since = Instant::now();
        }
        (self.state, self.length) = (State::Asked, track.duration);
        self.asked += 1;
        let song = Song { title: track.title.clone(), artist: track.artist.clone(), album: track.album.clone(), seconds: track.duration, film: track.film, web: false };
        Ask { id: id(track), song, app: track.app.clone(), forced: self.forced }
    }
    /// An answer, maybe about a song that is over. `luck` is from 0 to 1.
    pub fn learn(&mut self, about: u64, length: f64, said: Said, luck: f64, now: Instant) {
        let current = self.song == Some(about) && as_long(length, self.length);
        let state = match said {
            Said::Found(w) => {
                if self.known.len() >= MANY {
                    self.known.clear();
                }
                let w = Rc::new(w);
                self.known.insert(about, (w.clone(), length));
                State::Here(w)
            }
            Said::NoSong => State::NoSong,
            Said::Failed(wish) => {
                let wait = Duration::from_secs_f64(core::wait(self.tries, wish, luck));
                if wish.is_some() {
                    self.peace = Some(now + wait);
                }
                if current {
                    self.tries += 1;
                    self.due = now + wait;
                }
                State::Failed
            }
        };
        if current && matches!(self.state, State::Asked) {
            self.state = state;
        }
    }
    /// The user does not want to wait, or knows better.
    pub fn find(&mut self) {
        let now = Instant::now();
        (self.state, self.due, self.since, self.forced) = (State::New, now, now, true);
    }
    /// The user has picked a line.
    pub fn pick(&mut self) {
        self.picks = self.picks.wrapping_add(1);
    }
    /// When a sign is due that something is going on.
    pub fn sign(&self, now: Instant) -> Option<Duration> {
        (matches!(self.state, State::New | State::Asked) && self.song.is_some()).then(|| (self.since + SOON).saturating_duration_since(now)).filter(|d| !d.is_zero())
    }
    fn words(&self) -> Option<&Rc<Words>> {
        match &self.state {
            State::Here(w) => Some(w),
            _ => None,
        }
    }
    /// The lines with their times, if the times are worth something.
    pub fn lines(&self, m: &Model) -> Option<&[Line]> {
        match &**self.words()? {
            Words::Timed(l) if m.media.track.as_ref().is_some_and(|t| t.steady) => Some(l),
            _ => None,
        }
    }
}

/// Where the song is for its lines.
fn moment(m: &Model) -> f64 {
    m.media.position() + LEAD - m.settings.lyrics.later as f64
}
/// Where to go in the song to hear this line.
pub fn place_of(m: &Model, line: usize) -> Option<f64> {
    m.lyrics.lines(m)?.get(line).map(|l| (l.at + m.settings.lyrics.later as f64).max(0.0))
}
/// After how long something else is to be seen.
pub fn next(m: &Model) -> Option<Duration> {
    let (now, track) = (moment(m), m.media.track.as_ref().filter(|t| t.playing && m.media.seeking.is_none())?);
    let next = core::change_after(m.lyrics.lines(m)?, now)?;
    Some(Duration::from_secs_f64(((next - now) / track.rate).clamp(0.0, 3600.0)))
}
/// What is sung at the moment, for the island: which line it is, and its first words if there are several rows.
pub fn sung(m: &Model) -> Option<(usize, &str)> {
    if !(m.settings.lyrics.agreed && m.settings.lyrics.island && m.media.playing()) {
        return None;
    }
    let lines = m.lyrics.lines(m)?;
    let i = core::sung(lines, moment(m))?;
    lines[i].text.lines().next().map(|t| (i, t))
}
/// Where the song is among its lines: the line, and whether it is sung. Otherwise nobody sings before it.
pub fn stand(lines: &[Line], t: f64) -> (usize, bool) {
    if let Some(i) = core::sung(lines, t) {
        return (i, true);
    }
    // Several silences in a row are one.
    let next = core::line_at(lines, t).map_or(0, |i| i + 1);
    (next + lines[next..].iter().take_while(|l| l.text.is_empty()).count(), false)
}
/// That, and the lines, while something plays.
pub fn standing(m: &Model) -> Option<(&[Line], usize, bool)> {
    let lines = m.lyrics.lines(m).filter(|_| m.media.playing())?;
    let (i, sung) = stand(lines, moment(m));
    Some((lines, i, sung))
}
/// Which song it is.
pub fn song(m: &Model) -> u64 {
    m.lyrics.song.unwrap_or(0)
}
/// Whether there is a place for them in the panel.
pub fn shown(m: &Model) -> bool {
    m.media.track.is_some() && (m.lyrics.asks || m.settings.lyrics.agreed && m.settings.lyrics.panel)
}

const X: f32 = 10.0;
const W: f32 = 328.0;
/// How high the window with the lines is, and how much of it is soft at each end.
const TALL: f32 = 182.0;
const SOFT: f32 = 40.0;
const ROW: f32 = 56.0;
/// Where the words begin.
const PAD: f32 = 14.0;
const SUNG: f32 = 17.0;
/// Between one line and the next.
const APART: f32 = 16.0;

/// Their place in the panel, from `y` on. Returns where things go on.
pub fn room<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    let (m, l) = (cx.m, &cx.m.lyrics);
    if l.asks {
        return ask(cx, page, y);
    }
    let row = |page: &mut Page<'a>, icon, title, detail, button: Option<&'static str>| {
        let at = rect(X, y, W, ROW);
        page.part(at, (title, detail), move |ui| said(ui, icon, title, detail, button));
        page.glide("room");
        at.bottom()
    };
    let Some(words) = l.words() else {
        return match l.state {
            State::NoSong => {
                row(page, Icon::Lyrics, t("Esto no parece una canción", "This does not look like a song"), t("No se ha buscado su letra", "Its lyrics were not looked for"), Some(t("Buscar", "Look")))
            }
            State::Failed => row(
                page,
                Icon::Unreached,
                t("No se pudo cargar la letra", "The lyrics could not be loaded"),
                t("Probamos otra vez enseguida", "Another try is on its way"),
                Some(t("Reintentar", "Try again")),
            ),
            _ => waiting(page, y, l.sign(Instant::now()).is_none()),
        };
    };
    match &**words {
        Words::Unknown => row(page, Icon::Lyrics, t("No encontramos la letra", "No lyrics found"), t("Nadie la ha subido todavía", "Nobody has added them yet"), None),
        Words::Instrumental => row(page, Icon::Music, "Instrumental", t("Esta canción no tiene letra", "This song has no lyrics"), None),
        Words::Timed(lines) => match l.lines(m) {
            Some(lines) => rolling(cx, page, y, lines),
            None => still(cx, page, y, lines.iter().map(|l| l.text.as_str())),
        },
        Words::Plain(lines) => still(cx, page, y, lines.iter().map(String::as_str)),
    }
}
/// The ground they are all on.
fn ground(page: &mut Page, y: f32, tall: f32) -> Rect {
    let at = rect(X, y, W, tall);
    page.ground(at, "ground", |ui| ui.card(ui.area()));
    page.glide("room");
    at
}
fn said(ui: &mut Ui, icon: Icon, title: &str, detail: &str, button: Option<&str>) {
    let a = ui.area();
    ui.card(a);
    ui.icon(icon, rect(PAD, 0.0, 18.0, a.h), 18.0, ui.t.dim);
    let end = button.map_or(PAD, |b| {
        let w = ui.p.measure(b, 13.0, 500).ceil() + 24.0;
        ui.button(rect(a.w - w - 8.0, a.cy() - 17.0, w, 34.0), b, false, Act::LyricsFind);
        w + 16.0
    });
    let (x, w) = (PAD + 30.0, a.w - PAD - 30.0 - end);
    ui.text(title, rect(x, a.cy() - 18.0, w, 18.0), TextStyle::new(13.0, 600, ui.t.text));
    ui.text(detail, rect(x, a.cy() + 1.0, w, 16.0), TextStyle::new(12.0, 400, ui.t.dim));
}
/// Before the first time.
fn ask<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    let title = t("Ver la letra mientras suena", "See the lyrics while it plays");
    let what = t(
        "Para buscarla, Smoothly envía el título, el artista y la duración a LRCLIB, un servicio gratuito.",
        "To find them, Smoothly sends the title, the artist and the length to LRCLIB, a free service.",
    );
    let style = TextStyle::new(12.5, 400, cx.t().dim).wrap();
    let h = cx.fonts.measure(what, style.size, style.weight, Some(W - 2.0 * PAD)).1.ceil();
    let at = rect(X, y, W, 34.0 + h + 12.0 + 34.0 + PAD);
    page.part(at, title, move |ui| {
        let a = ui.area();
        ui.card(a);
        ui.text(title, rect(PAD, 10.0, a.w - 2.0 * PAD, 20.0), TextStyle::new(14.0, 600, ui.t.text));
        ui.text(what, rect(PAD, 34.0, a.w - 2.0 * PAD, h + 2.0), style);
        let mut x = PAD;
        for (label, yes) in [(t("Activar", "Turn on"), true), (t("Ahora no", "Not now"), false)] {
            let w = ui.p.measure(label, 13.0, 600).ceil() + 26.0;
            ui.button(rect(x, 34.0 + h + 12.0, w, 34.0), label, yes, Act::LyricsAgree(yes));
            x += w + 6.0;
        }
    });
    page.glide("room");
    at.bottom()
}
/// While they are looked for.
fn waiting(page: &mut Page, y: f32, sign: bool) -> f32 {
    let at = ground(page, y, TALL);
    for (i, share) in [0.62, 0.82, 0.48, 0.7].into_iter().enumerate().filter(|_| sign) {
        let w = (W - 2.0 * PAD) * share;
        page.live.push((rect(at.x + PAD, at.y + 31.0 + i as f32 * 36.0, w, 12.0), Live::Line(ui::Line { w, share: None, busy: true, tone: Tone::Faint })));
    }
    at.bottom()
}
/// Lines without times, to be read and scrolled by hand.
fn still<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, lines: impl Iterator<Item = &'a str>) -> f32 {
    let at = ground(page, y, TALL);
    let style = TextStyle::new(14.0, 400, cx.t().text).wrap();
    let mut down = 14.0;
    for line in lines {
        let h = if line.is_empty() { 12.0 } else { cx.fonts.measure(line, style.size, style.weight, Some(W - 2.0 * PAD)).1.ceil() };
        page.scrolled(rect(X + PAD, y + down, W - 2.0 * PAD, h), line, move |ui| ui.text(line, ui.area(), style));
        down += h + 6.0;
    }
    (page.scroll, page.soft) = (Some((at.inset(0.0, 1.0), down + 8.0)), 12.0);
    at.bottom()
}
/// Lines that follow the song.
fn rolling<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, lines: &'a [Line]) -> f32 {
    let (m, l) = (cx.m, &cx.m.lyrics);
    let at = ground(page, y, TALL);
    let (now, seeks) = (core::line_at(lines, moment(m)), m.media.track.as_ref().is_some_and(|t| t.can_seek));
    let w = W - 2.0 * PAD;
    let style = TextStyle::new(SUNG, 600, cx.t().text).wrap();
    // The first and the last one can stand in the middle, too.
    let (mut down, mut to) = (TALL / 2.0, 0.0);
    for (i, line) in lines.iter().enumerate() {
        let text = if line.text.is_empty() { "· · ·" } else { &line.text };
        let h = cx.fonts.measure(text, SUNG, 600, Some(w)).1.ceil();
        // As much room as it takes while it is small.
        let step = h * Roll::REST + APART;
        if i == 0 {
            down -= step / 2.0;
        }
        let place = rect(X + PAD, y + down + (step - h) / 2.0, w, h);
        if i == now.unwrap_or(0) {
            to = down + step / 2.0 - TALL / 2.0;
        }
        page.line(place, i, (text, seeks), move |ui| {
            ui.text(text, ui.area(), TextStyle { size: style.size * ui.shrink, ..style });
            if seeks {
                // They touch, so that no press falls between two of them.
                ui.quiet(ui.area().inset(0.0, (h - step) / 2.0), Act::Line(i), text);
            }
        });
        down += step;
        if i + 1 == lines.len() {
            down += TALL / 2.0 - step / 2.0;
        }
    }
    (page.scroll, page.soft) = (Some((at, down)), SOFT);
    let hot = match cx.hot {
        Some(Act::Line(i)) => Some(*i),
        _ => None,
    };
    page.roll = Some(Roll { song: l.song.unwrap_or(0), now, to, hot, picks: l.picks, strip: None });
    at.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;
    use smoothly_core::settings::Settings;
    fn track(title: &str, duration: f64) -> Track {
        Track {
            app: "a".into(),
            title: title.into(),
            artist: "b".into(),
            album: String::new(),
            film: false,
            cover: None,
            playing: true,
            position: 11.0,
            duration,
            at: Instant::now(),
            rate: 1.0,
            steady: true,
            can_next: true,
            can_prev: true,
            can_seek: true,
            sources: 1,
        }
    }
    fn found() -> Said {
        Said::Found(Words::Timed(vec![Line { at: 10.0, text: "uno".into() }, Line { at: 20.0, text: "dos".into() }]))
    }
    #[test]
    fn a_song_is_asked_for_once_and_remembered() {
        let (mut l, now, a, b) = (Lyrics::default(), Instant::now(), track("a", 100.0), track("b", 100.0));
        assert_eq!(l.due(), None, "nothing plays");
        l.hear(Some(&a), now);
        assert_eq!(l.due(), Some(now + SETTLED));
        let ask = l.ask(&a);
        assert_eq!((ask.song.title.as_str(), ask.forced, l.due()), ("a", false, None));
        l.learn(ask.id, 100.0, found(), 0.0, now);
        l.hear(Some(&a), now);
        assert!(l.words().is_some() && l.due().is_none());
        l.hear(Some(&b), now);
        assert!(l.words().is_none());
        l.hear(Some(&a), now);
        assert!(l.words().is_some() && l.due().is_none(), "without asking again");
    }
    #[test]
    fn an_answer_about_another_song_changes_nothing() {
        let (mut l, now, a, b) = (Lyrics::default(), Instant::now(), track("a", 100.0), track("b", 100.0));
        l.hear(Some(&a), now);
        let ask = l.ask(&a);
        l.hear(Some(&b), now);
        l.ask(&b);
        l.learn(ask.id, 100.0, found(), 0.0, now);
        assert!(l.words().is_none());
        l.hear(Some(&a), now);
        assert!(l.words().is_some(), "but it was not in vain");
    }
    #[test]
    fn the_length_may_come_after_the_title() {
        let (mut l, now) = (Lyrics::default(), Instant::now());
        l.hear(Some(&track("a", 0.0)), now);
        l.ask(&track("a", 0.0));
        l.hear(Some(&track("a", 180.0)), now);
        assert!(l.due().is_some());
        // A stream gets longer for ever.
        for i in 0..50 {
            let t = track("a", 200.0 + 10.0 * i as f64);
            l.hear(Some(&t), now);
            if l.due().is_some() {
                l.ask(&t);
            }
        }
        assert!(l.asked <= 3);
    }
    #[test]
    fn after_a_failure_it_waits_and_the_server_can_ask_for_peace() {
        let (mut l, now, a) = (Lyrics::default(), Instant::now(), track("a", 100.0));
        l.hear(Some(&a), now);
        let ask = l.ask(&a);
        l.learn(ask.id, 100.0, Said::Failed(None), 0.0, now);
        assert_eq!(l.due(), Some(now + Duration::from_secs(5)));
        l.ask(&a);
        l.learn(ask.id, 100.0, Said::Failed(Some(60)), 0.0, now);
        assert_eq!(l.due(), Some(now + Duration::from_secs(60)));
        l.find();
        assert_eq!(l.due(), Some(now + Duration::from_secs(60)), "not even if the user wants it now");
        l.hear(Some(&track("b", 100.0)), now);
        assert_eq!(l.due(), Some(now + Duration::from_secs(60)), "nor for another song");
    }
    #[test]
    fn what_is_no_song_is_only_looked_for_if_the_user_wants_it() {
        let (mut l, now, a) = (Lyrics::default(), Instant::now(), track("a", 100.0));
        l.hear(Some(&a), now);
        let ask = l.ask(&a);
        l.learn(ask.id, 100.0, Said::NoSong, 0.0, now);
        l.hear(Some(&a), now);
        assert_eq!(l.due(), None);
        l.find();
        assert!(l.due().is_some() && l.ask(&a).forced);
    }
    #[test]
    fn the_island_only_says_what_is_sung() {
        let mut m = Model::new(Settings::default());
        let a = track("a", 100.0);
        m.lyrics.hear(Some(&a), Instant::now());
        let ask = m.lyrics.ask(&a);
        m.lyrics.learn(ask.id, 100.0, found(), 0.0, Instant::now());
        m.media.hear(Some(a.clone()));
        assert_eq!(sung(&m), None, "off at first");
        assert!(!shown(&m));
        (m.settings.lyrics.agreed, m.settings.lyrics.island) = (true, true);
        assert_eq!(sung(&m), Some((0, "uno")));
        assert!(next(&m).is_some_and(|d| (8.0..9.0).contains(&d.as_secs_f64())));
        m.settings.lyrics.later = 3.0;
        assert_eq!(sung(&m), None);
        m.settings.lyrics.later = 0.0;
        m.media.hear(Some(Track { steady: false, ..a.clone() }));
        assert_eq!(sung(&m), None, "nobody knows where the song is");
        m.media.hear(Some(Track { playing: false, ..a }));
        assert_eq!((sung(&m), next(&m)), (None, None));
    }
}
