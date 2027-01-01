//! What a page is made of, and the few shapes everything on it is drawn with. A page is a list of
//! parts; each says what it depends on, and is only painted again when that has changed.
use crate::act::Act;
use crate::icon::{self, Icon};
use smoothly_compose::{live, Bitmap, Painter, TextStyle};
use smoothly_core::color::Color;
use smoothly_core::theme::Theme;
use smoothly_core::{rect, Rect};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

/// A place that can be clicked or dragged, in the coordinates of its page.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub at: Rect,
    pub radius: f32,
    pub act: Act,
    /// The pointer sets a value from 0 at its left end to 1 at its right.
    pub drag: bool,
    /// How far in from its ends that value begins and ends.
    pub margin: f32,
    /// Whether it lights up under the pointer.
    pub glow: bool,
    /// What it is called, for those who cannot see it.
    pub name: String,
}

pub struct Part<'a> {
    pub at: Rect,
    pub key: u64,
    /// It lies in the part of the page that scrolls.
    pub scrolls: bool,
    /// It lies below the things that glide from one place to another.
    pub ground: bool,
    /// It grows a little with the music.
    pub beats: bool,
    /// Which of many that follow each other it shows. It comes in from the side where that one is.
    pub turn: i32,
    /// When the page changes its size or its order, it goes to its new place and size instead of being there at once. The
    /// name says which one it is.
    pub glides: Option<&'static str>,
    /// Which line of the page's `roll` it is.
    pub line: Option<usize>,
    pub draw: Box<dyn Fn(&mut Ui) + 'a>,
}

/// What colour something has, by what it says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Accent,
    Dim,
    /// Only a trace of the text's colour.
    Faint,
    Warn,
}
/// A short line: under an app that runs, or for how far something is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub w: f32,
    /// How much of it is full. Not there: it is a line and no measure.
    pub share: Option<f32>,
    /// Something goes on, but nobody knows how far it is.
    pub busy: bool,
    pub tone: Tone,
}

/// Things the compositor keeps moving.
#[derive(Clone, Debug, PartialEq)]
pub enum Live {
    Dance {
        on: bool,
    },
    Flow {
        share: f32,
        on: bool,
    },
    /// Columns with their height, and whether they are hot.
    Columns {
        values: Vec<(f32, bool)>,
        gap: f32,
        radius: f32,
        least: f32,
    },
    Caret,
    /// A ring that is full to some part, clockwise from the top. `radius` is that of its outer edge.
    Ring {
        share: f32,
        hot: bool,
        width: f32,
        radius: f32,
    },
    /// A flat bar.
    Meter {
        share: f32,
        hot: bool,
    },
    /// What marks the one of several that is chosen. It glides from one to the other below their words, but
    /// never out of the `well` they are in.
    Thumb {
        well: Rect,
        radius: f32,
        /// Only a little lighter than what is around it, instead of the accent.
        soft: bool,
    },
    /// In the middle of its place, which can stand on its end.
    Line(Line),
    /// How much there is that has not been read, at the corner of the icon of an app, which is `of`.
    Badge {
        of: u64,
        /// Not there: nothing. Without words it is a dot.
        says: Option<String>,
        wide: f32,
    },
    /// The knob of a switch, which is `well`.
    Knob {
        well: Rect,
        radius: f32,
        on: bool,
    },
}
impl Live {
    fn shifted(self, x: f32, y: f32) -> Live {
        match self {
            Live::Thumb { well, radius, soft } => Live::Thumb { well: well.offset(x, y), radius, soft },
            Live::Knob { well, radius, on } => Live::Knob { well: well.offset(x, y), radius, on },
            other => other,
        }
    }
    fn below(&self) -> bool {
        matches!(self, Live::Thumb { .. })
    }
}

/// A line that is too long for its place, and passes by there.
#[derive(Clone, Debug, PartialEq)]
pub struct Passing {
    pub at: Rect,
    pub text: String,
    pub style: TextStyle,
    pub scrolls: bool,
    /// How often. Not there: until it goes.
    pub laps: Option<i32>,
}

/// Lines that move on by themselves, so that the one that counts stands in the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll {
    /// Changes with the song.
    pub song: u64,
    /// The line that counts. Not there: none has been sung yet.
    pub now: Option<usize>,
    /// How far they are scrolled for that.
    pub to: f32,
    /// The one under the pointer.
    pub hot: Option<usize>,
    /// Changes when the user picks a line, and then they follow again at once.
    pub picks: u32,
    /// Only one is to be seen, in the middle, and maybe the next one small.
    pub strip: Option<Option<usize>>,
}
impl Roll {
    /// The lines are painted as large as the one that counts, and all others are shown smaller.
    pub const REST: f32 = 1.0 / 1.14;
    /// The one that comes next on a strip.
    pub const NEXT: f32 = 0.8;
    /// On a strip the sign for silence moves as long as it is there.
    pub fn breathes(&self, line: Option<usize>) -> bool {
        self.strip.is_some() && line.is_some() && line == self.now && line.is_some_and(crate::modules::verse::silent)
    }
    /// How bright a line is, and how large. `free`: the user looks around in them.
    pub fn look(&self, line: usize, free: bool) -> (f32, f32) {
        let now = self.now == Some(line);
        if let Some(next) = self.strip {
            let light = if now {
                1.0
            } else if next == Some(line) {
                0.62
            } else {
                0.0
            };
            return (light, if now { 1.0 } else { Self::NEXT });
        }
        let light = match self.now {
            _ if now || self.hot == Some(line) => 1.0,
            Some(n) if line < n && !free => 0.38,
            _ => 0.62,
        };
        (light, if now { 1.0 } else { Self::REST })
    }
}

pub struct Page<'a> {
    pub w: f32,
    pub h: f32,
    pub parts: Vec<Part<'a>>,
    pub live: Vec<(Rect, Live)>,
    pub passing: Vec<Passing>,
    /// The window through which scrolling parts are seen, and how high they are together.
    pub scroll: Option<(Rect, f32)>,
    /// The moving things from this one on lie in what scrolls.
    pub riding: usize,
    /// What it is about. When that changes, what scrolls starts at the top and comes in anew.
    pub topic: u64,
    /// How much of that window is soft at its upper and lower end.
    pub soft: f32,
    /// What scrolls are lines that follow a song.
    pub roll: Option<Roll>,
    /// Pictures of windows, drawn by Windows itself.
    pub thumbs: Vec<(isize, Rect)>,
}

pub fn key(of: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

impl<'a> Page<'a> {
    pub fn new(w: f32, h: f32) -> Self {
        Page { w, h, parts: vec![], live: vec![], passing: vec![], scroll: None, riding: usize::MAX, topic: 0, soft: 0.0, roll: None, thumbs: vec![] }
    }
    /// Something to paint, and all that its look depends on.
    pub fn part(&mut self, at: Rect, depends: impl Hash, draw: impl Fn(&mut Ui) + 'a) {
        self.parts.push(Part { at, key: key(&depends), scrolls: false, ground: false, beats: false, turn: 0, glides: None, line: None, draw: Box::new(draw) });
    }
    /// The same below what glides.
    pub fn ground(&mut self, at: Rect, depends: impl Hash, draw: impl Fn(&mut Ui) + 'a) {
        self.parts.push(Part { at, key: key(&depends), scrolls: false, ground: true, beats: false, turn: 0, glides: None, line: None, draw: Box::new(draw) });
    }
    /// The same in the scrolling window; `at` is where it would be without scrolling.
    pub fn scrolled(&mut self, at: Rect, depends: impl Hash, draw: impl Fn(&mut Ui) + 'a) {
        self.parts.push(Part { at, key: key(&depends), scrolls: true, ground: false, beats: false, turn: 0, glides: None, line: None, draw: Box::new(draw) });
    }
    /// Put another page into the window at `at`, where it scrolls when it is too high.
    pub fn hold(&mut self, inner: Page<'a>, at: Rect, topic: impl Hash) {
        (self.scroll, self.riding, self.topic) = (Some((at, inner.h)), self.live.len(), key(&topic));
        self.parts.extend(inner.parts.into_iter().map(|p| Part { at: p.at.offset(at.x, at.y), scrolls: true, ..p }));
        self.live.extend(inner.live.into_iter().map(|(r, l)| (r.offset(at.x, at.y), l.shifted(at.x, at.y))));
    }
    /// One of the lines of the page's `roll`.
    pub fn line(&mut self, at: Rect, line: usize, depends: impl Hash, draw: impl Fn(&mut Ui) + 'a) {
        self.scrolled(at, depends, draw);
        if let Some(p) = self.parts.last_mut() {
            p.line = Some(line);
        }
    }
    /// What was added last goes to its place under this name, wherever that will be.
    pub fn glide(&mut self, name: &'static str) {
        if let Some(p) = self.parts.last_mut() {
            p.glides = Some(name);
        }
    }
    /// A line across the panel, with its usual space around it. Returns where things go on.
    pub fn rule(&mut self, y: f32) -> f32 {
        self.part(rect(0.0, y + 12.0, self.w, 1.0), (), |ui| ui.p.fill(ui.area(), 0.0, ui.t.rule));
        y + 25.0
    }
    /// All of it at once, with moving things standing still. For pictures of the interface.
    pub fn paint(&self, p: &mut Painter, t: &Theme) {
        let mut zones = vec![];
        let window = self.scroll.map(|s| s.0);
        let within = |p: &mut Painter, scrolls: bool, draw: &mut dyn FnMut(&mut Painter)| match window.filter(|_| scrolls) {
            Some(w) => {
                p.clip(w);
                draw(p);
                p.unclip();
            }
            None => draw(p),
        };
        for part in self.parts.iter().filter(|p| p.ground) {
            within(p, part.scrolls, &mut |p| p.inner(part.at, |p| (part.draw)(&mut Ui::new(p, t, &mut zones, part.at))));
        }
        let lives = || self.live.iter().enumerate().map(|(i, l)| (i >= self.riding, l));
        lives().filter(|l| l.1 .1.below()).for_each(|(rides, (at, l))| within(p, rides, &mut |p| Self::still(p, t, *at, l)));
        for part in self.parts.iter().filter(|p| !p.ground) {
            if let (true, Some((view, _))) = (part.scrolls, self.scroll) {
                p.clip(view);
            }
            match (part.line, self.roll) {
                (Some(i), Some(roll)) => {
                    let (light, size) = roll.look(i, false);
                    let at = part.at.offset(0.0, -roll.to);
                    // Smaller around the middle of its left end, which here is near enough to the real thing.
                    let at = rect(at.x, at.y, at.w * size, at.h);
                    p.faint(at, light, |p| p.inner(at, |p| (part.draw)(&mut Ui { shrink: size, ..Ui::new(p, t, &mut zones, rect(0.0, 0.0, at.w, at.h)) })));
                }
                _ => p.inner(part.at, |p| (part.draw)(&mut Ui::new(p, t, &mut zones, part.at))),
            }
            if part.scrolls && self.scroll.is_some() {
                p.unclip();
            }
        }
        lives().filter(|l| !l.1 .1.below()).for_each(|(rides, (at, l))| within(p, rides, &mut |p| Self::still(p, t, *at, l)));
        for w in &self.passing {
            if let (true, Some((view, _))) = (w.scrolls, self.scroll) {
                p.clip(view);
                p.text(&w.text, w.at, w.style);
                p.unclip();
            } else {
                p.text(&w.text, w.at, w.style);
            }
        }
    }
    /// A moving thing, standing still.
    fn still(p: &mut Painter, t: &Theme, at: Rect, l: &Live) {
        {
            match l {
                Live::Dance { on } => {
                    let step = at.w / live::SWING.len() as f32;
                    for (i, v) in live::SWING.iter().enumerate() {
                        let h = at.h * if *on { *v } else { 0.2 };
                        p.fill(rect(at.x + i as f32 * step, at.cy() - h / 2.0, 2.5, h), 1.25, if *on { t.accent } else { t.dim });
                    }
                }
                Live::Flow { share, on } => {
                    p.clip(rect(at.x, at.y, at.w * share, at.h));
                    p.stroke_path(&live::sine((at.w / 24.0) as usize + 2, if *on { 5.0 } else { 0.0 }, 1.0, at.h / 2.0), (at.x, at.y), 1.0, 3.0, t.accent);
                    p.unclip();
                }
                Live::Columns { values, gap, radius, least } => {
                    for (i, (v, hot)) in values.iter().enumerate() {
                        let (x, w) = live::column(i, values.len(), at.w, *gap);
                        let h = (v * at.h).max(*least);
                        p.fill(rect(at.x + x, at.y, w, at.h), *radius, t.fill);
                        p.fill(rect(at.x + x, at.bottom() - h, w, h), *radius, if *hot { t.warn } else { t.accent });
                    }
                }
                Live::Caret => p.fill(at, 0.0, t.accent),
                Live::Ring { share, hot, width, radius } => {
                    let line = at.inset(width / 2.0, width / 2.0);
                    for (part, col) in [(1.0, t.text.alpha(TRACK)), (*share, if *hot { t.warn } else { t.accent })] {
                        p.stroke_path(&live::around(line, radius - width / 2.0, part), (0.0, 0.0), 1.0, *width, col);
                    }
                }
                Live::Meter { share, hot } => {
                    let r = t.r.upto(at.h / 2.0);
                    p.fill(at, r, t.fill);
                    if *share > 0.001 {
                        p.fill(rect(at.x, at.y, (at.w * share).max(at.h), at.h), r, if *hot { t.warn } else { t.accent });
                    }
                }
                Live::Line(l) => {
                    let upright = at.h > at.w;
                    let thick = at.w.min(at.h);
                    let along = |from: f32, w: f32| if upright { rect(at.x, at.cy() - l.w / 2.0 + from, thick, w) } else { rect(at.cx() - l.w / 2.0 + from, at.y, w, thick) };
                    let (r, col) = (t.r.upto(thick / 2.0), t.tone(l.tone));
                    if l.share.is_some() || l.busy {
                        p.fill(along(0.0, l.w), r, t.text.alpha(TRACK));
                    }
                    p.fill(along(0.0, (l.w * l.share.unwrap_or(if l.busy { 0.4 } else { 1.0 })).max(thick)), r, col);
                }
                Live::Badge { says: None, .. } => {}
                Live::Badge { says: Some(words), wide, .. } => {
                    draw_badge(p, t, at, words, *wide);
                }
                Live::Thumb { radius, soft, .. } => p.fill(at, *radius, if *soft { t.open } else { t.accent }),
                Live::Knob { radius, on, .. } => p.fill(at, *radius, if *on { t.on_accent } else { t.text }),
            }
        }
    }
}

/// The sign of what has not been read, in its place.
pub fn draw_badge(p: &Painter, t: &Theme, at: Rect, words: &str, wide: f32) {
    let b = live::badge(words, wide).offset(at.x, at.y);
    p.fill(b, b.h / 2.0, t.accent);
    p.text(words, b, TextStyle::new(live::BADGE_TEXT, 700, t.on_accent).center());
}

/// The colours of a theme by what they say.
pub trait Tones {
    fn tone(&self, t: Tone) -> Color;
}
impl Tones for Theme {
    fn tone(&self, t: Tone) -> Color {
        match t {
            Tone::Accent => self.accent,
            Tone::Dim => self.dim,
            Tone::Faint => self.text.alpha(TRACK),
            Tone::Warn => self.warn,
        }
    }
}

/// How much of the text's colour the empty part of a ring has.
pub const TRACK: f32 = 0.18;

/// The picture of an app: its own, or a sign on a coloured tile.
#[derive(Clone)]
pub enum Art {
    Image(Rc<Bitmap>),
    Tile(Icon, Color),
}
impl Art {
    /// Changes when the picture does.
    pub fn key(&self) -> usize {
        match self {
            Art::Image(b) => Rc::as_ptr(b) as usize,
            Art::Tile(i, c) => key(&(*i, c.hex())) as usize,
        }
    }
}

pub struct Ui<'u, 'a> {
    pub p: &'u mut Painter<'a>,
    pub t: &'u Theme,
    /// For pictures of lines that are shown smaller than they are painted.
    pub shrink: f32,
    zones: &'u mut Vec<Zone>,
    at: Rect,
}

impl<'u, 'a> Ui<'u, 'a> {
    pub fn new(p: &'u mut Painter<'a>, t: &'u Theme, zones: &'u mut Vec<Zone>, at: Rect) -> Self {
        Ui { p, t, shrink: 1.0, zones, at }
    }
    /// The whole part, from its own corner.
    pub fn area(&self) -> Rect {
        rect(0.0, 0.0, self.at.w, self.at.h)
    }
    pub fn text(&self, s: &str, a: Rect, style: TextStyle) {
        self.p.text(s, a, style);
    }
    pub fn tone(&self, tone: Tone) -> Color {
        self.t.tone(tone)
    }
    pub fn icon(&self, i: Icon, a: Rect, size: f32, col: Color) {
        icon::draw(self.p, i, a, size, col);
    }
    fn add(&mut self, at: Rect, radius: f32, act: Act, name: &str, drag: bool, glow: bool) {
        self.zones.push(Zone { at: at.offset(self.at.x, self.at.y), radius, act, drag, margin: 0.0, glow, name: name.into() });
    }
    pub fn zone(&mut self, at: Rect, radius: f32, act: Act, name: &str) {
        self.add(at, radius, act, name, false, true);
    }
    /// One that does not light up, for what already shows where the pointer is.
    pub fn quiet(&mut self, at: Rect, act: Act, name: &str) {
        self.add(at, 0.0, act, name, false, false);
    }
    pub fn drag(&mut self, at: Rect, act: Act, name: &str) {
        self.add(at, 0.0, act, name, true, false);
    }
    /// The same for a place that is larger than the bar in it.
    pub fn drag_within(&mut self, at: Rect, margin: f32, act: Act, name: &str) {
        self.drag(at, act, name);
        if let Some(z) = self.zones.last_mut() {
            z.margin = margin;
        }
    }
    pub fn card(&self, a: Rect) {
        self.p.fill(a, self.t.r.card, self.t.card);
        self.p.stroke(a, self.t.r.card, 1.0, self.t.card_line);
    }
    /// An icon that is a button, without a ground of its own.
    pub fn round(&mut self, i: Icon, a: Rect, size: f32, act: Act, name: &str) {
        self.icon(i, a, size, self.t.text);
        self.zone(a, self.t.r.card.min(a.h / 2.0), act, name);
    }
    pub fn button(&mut self, a: Rect, label: &str, primary: bool, act: Act) {
        let r = self.t.r.card.min(a.h / 2.0);
        self.p.fill(a, r, if primary { self.t.accent } else { self.t.fill });
        let (weight, col) = if primary { (600, self.t.on_accent) } else { (500, self.t.text) };
        self.text(label, a.inset(8.0, 0.0), TextStyle::new(13.0, weight, col).center());
        self.zone(a, r, act, label);
    }
    pub fn art(&self, a: &Art, at: Rect, radius: f32) {
        paint_art(self.p, a, at, radius);
    }
    /// A bar to drag that carries its own label. What the full part covers is written in the ink of the accent.
    pub fn slider(&mut self, a: Rect, s: Slider, act: Act) {
        let r = self.t.r.card.min(a.h / 2.0);
        let big = a.h > 44.0;
        self.p.fill(a, r, self.t.fill);
        let (pad, gap, size) = if big { (15.0, 13.0, 14.0) } else { (10.0, 9.0, 13.0) };
        let paint = |p: &Painter, t: &Theme, col: Color| {
            let mark = rect(a.x + pad, a.y, 18.0, a.h);
            match s.art {
                Some(art) => paint_art(p, art, mark.center(18.0, 18.0), t.r.upto(5.0)),
                None => icon::draw(p, s.icon, mark, 18.0, col),
            }
            let value = s.text.map_or_else(|| format!("{}", (s.value * 100.0).round() as i32), str::to_string);
            let end = p.measure(&value, size, 500).ceil();
            p.text(&value, rect(a.right() - pad - end, a.y, end + 1.0, a.h), TextStyle::new(size, 500, col).right());
            let x = mark.right() + gap;
            p.text(s.label, rect(x, a.y, a.right() - pad - end - 8.0 - x, a.h), TextStyle::new(size, 500, col));
        };
        paint(self.p, self.t, self.t.text);
        let full = rect(a.x, a.y, a.w * s.value.clamp(0.0, 1.0), a.h);
        if full.w >= 1.0 {
            let t = self.t;
            self.p.round_clip(full, r, |p| {
                p.fill(full, 0.0, t.accent);
                paint(p, t, t.on_accent);
            });
        }
        self.drag(a, act, s.label);
    }
    /// A line to drag along, with a knob where the value is. `lit`: whether the value counts at the moment.
    pub fn track(&mut self, a: Rect, share: f32, lit: bool, act: Act, name: &str) {
        const KNOB: f32 = 14.0;
        let (t, x) = (self.t, (a.w * share.clamp(0.0, 1.0)).clamp(KNOB / 2.0, a.w - KNOB / 2.0));
        let line = rect(a.x, a.cy() - 2.0, a.w, 4.0);
        let col = if lit { t.accent } else { t.faint };
        self.p.fill(line, t.r.upto(2.0), t.fill);
        self.p.fill(rect(line.x, line.y, x, 4.0), t.r.upto(2.0), col);
        self.p.fill(rect(a.x + x - KNOB / 2.0, a.cy() - KNOB / 2.0, KNOB, KNOB), t.r.pill(KNOB / 2.0), col);
        self.drag(a, act, name);
    }
}

pub struct Slider<'s> {
    pub icon: Icon,
    /// In place of the icon.
    pub art: Option<&'s Art>,
    pub label: &'s str,
    pub value: f32,
    /// What to write for the value. Not there: hundredths.
    pub text: Option<&'s str>,
}

pub fn paint_art(p: &Painter, art: &Art, a: Rect, radius: f32) {
    match art {
        Art::Image(b) => p.image_fit(b, a, 1.0),
        Art::Tile(i, c) => {
            let r = radius.min(a.w / 2.0);
            p.fill(a, r, *c);
            p.fill_gradient(a, r, &[(0.0, Color::WHITE.alpha(0.2)), (0.6, Color::WHITE.alpha(0.0))], false);
            icon::draw(p, *i, a, a.w * 0.6, Color::WHITE);
        }
    }
}
