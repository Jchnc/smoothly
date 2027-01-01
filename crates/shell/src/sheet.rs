//! A page on screen: one picture for each part, painted again only when what it shows has changed.
use crate::act::Act;
use crate::ui::{Live, Page, Passing, Roll, Tones, Ui, Zone, TRACK};
use smoothly_compose::glass::{fade, fade_late, go, put, scale};
use smoothly_compose::live::{Badge, BadgeLook, Columns, Dance, Flow, Line, LineLook, Meter, Ring};
use smoothly_compose::parts::{Caret, Frame, Marquee, Soft};
use smoothly_compose::play;
use smoothly_compose::{Gfx, Layer};
use smoothly_core::theme::Theme;
use smoothly_core::{rect, Edge, Rect};
use smoothly_motion::{Motion, Spring};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// Parts reach a clear pixel beyond their box. Windows sometimes leaves out a picture whose edges are exactly
/// those of the pictures next to it, for as long as it stays there.
const EDGE: f32 = 1.0;
/// Lines that have been scrolled by hand follow the song again after so long.
const FREE: Duration = Duration::from_millis(4000);
/// How long a line takes to light up.
const LIT: Duration = Duration::from_millis(320);

/// A box on whole pixels.
pub fn px(r: Rect, k: f32) -> Rect {
    let (x, y) = ((r.x * k).round(), (r.y * k).round());
    rect(x, y, (r.right() * k).round() - x, (r.bottom() * k).round() - y)
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

struct Slot {
    layer: Layer,
    at: Rect,
    key: u64,
    scrolls: bool,
    ground: bool,
    /// It has come in on a spring, and a spring only gives way to another animation.
    flown: bool,
    /// How much it grows with the music.
    beats: f32,
    turn: i32,
    glides: Option<&'static str>,
    line: Option<usize>,
    /// How bright and how large it is, as a line of a roll.
    look: Option<(f32, f32)>,
    zones: Vec<Zone>,
}
enum Moving {
    Dance(Dance),
    Flow(Flow),
    Columns(Columns),
    Caret(Caret),
    Ring(Ring),
    Meter(Meter),
    Line(Line),
    Badge(Badge),
    /// A thumb or a knob.
    Slab(Frame),
}
struct Mover {
    at: Rect,
    /// It lies in what scrolls.
    rides: bool,
    now: Live,
    thing: Moving,
}

impl Moving {
    fn visual(&self) -> Result<Visual> {
        match self {
            Moving::Dance(d) => d.visual.cast(),
            Moving::Flow(f) => f.visual.cast(),
            Moving::Columns(c) => c.visual.cast(),
            Moving::Caret(c) => c.visual.cast(),
            Moving::Ring(r) => r.visual.cast(),
            Moving::Meter(m) => m.visual.cast(),
            Moving::Line(l) => l.visual.cast(),
            Moving::Badge(b) => b.visual.cast(),
            Moving::Slab(f) => f.visual.cast(),
        }
    }
}

pub struct Sheet {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    ground: ContainerVisual,
    under: ContainerVisual,
    still: ContainerVisual,
    moving: ContainerVisual,
    view: ContainerVisual,
    /// What scrolls, and its layers from below: grounds, thumbs, parts, and what moves above them.
    scroller: ContainerVisual,
    floors: [ContainerVisual; 4],
    topic: u64,
    /// Rows that are gone, until they can no longer be seen: since when, what each lies in, and itself.
    ghosts: Vec<(Instant, ContainerVisual, Visual)>,
    /// Rows are on their way out at the end of what scrolls.
    leaving: bool,
    slots: Vec<Slot>,
    movers: Vec<Mover>,
    passing: Vec<(Passing, Marquee)>,
    /// The part that has come closer to the pointer.
    near: Cell<Option<usize>>,
    glow: Frame,
    k: f32,
    size: (f32, f32),
    window: Option<(Rect, f32)>,
    /// The window has soft edges, and what scrolls is behind them.
    lens: Option<Soft>,
    roll: Option<Roll>,
    /// When the user last scrolled the lines of a song.
    freed: Option<Instant>,
    /// By how much its corner has moved on the screen, in units, for what glides.
    pub came: (f32, f32),
    scrolled: f32,
    rewound: bool,
    look: Option<Theme>,
    /// By how much of its size a part grows that beats with the music, at most.
    pub reach: f32,
    /// What is made anew stands where it belongs at once: it was there before, only in another size.
    pub settled: bool,
    pub motion: Motion,
    /// The edge of the screen that its glass opens from.
    pub edge: Edge,
    /// How many parts were painted in all, for measuring.
    pub painted: u64,
}

impl Sheet {
    pub fn new(gfx: &Rc<Gfx>, t: &Theme, k: f32) -> Result<Sheet> {
        let c = &gfx.compositor;
        let make = || c.CreateContainerVisual();
        let (root, still, moving, view, scroller) = (make()?, make()?, make()?, make()?, make()?);
        let (ground, under) = (make()?, make()?);
        let glow = Frame::new(gfx, (1.0, 1.0), 0.0, t.hover)?;
        view.SetClip(&c.CreateInsetClip()?)?;
        view.Children()?.InsertAtTop(&scroller)?;
        let floors = [make()?, make()?, make()?, make()?];
        floors.iter().try_for_each(|f| scroller.Children()?.InsertAtTop(f))?;
        let kids = root.Children()?;
        kids.InsertAtTop(&ground)?;
        kids.InsertAtTop(&under)?;
        kids.InsertAtTop(&still)?;
        kids.InsertAtTop(&view)?;
        kids.InsertAtTop(&moving)?;
        kids.InsertAtTop(&glow.visual)?;
        Ok(Sheet {
            gfx: gfx.clone(),
            root,
            ground,
            under,
            still,
            moving,
            view,
            scroller,
            floors,
            topic: 0,
            ghosts: vec![],
            leaving: false,
            slots: vec![],
            movers: vec![],
            passing: vec![],
            near: Cell::new(None),
            glow,
            k,
            size: (0.0, 0.0),
            window: None,
            lens: None,
            roll: None,
            freed: None,
            came: (0.0, 0.0),
            scrolled: 0.0,
            rewound: true,
            look: None,
            reach: 0.0,
            settled: false,
            motion: Motion::default(),
            edge: Edge::Bottom,
            painted: 0,
        })
    }
    fn home(&self, scrolls: bool, ground: bool) -> &ContainerVisual {
        match (scrolls, ground) {
            (true, true) => &self.floors[0],
            (true, false) => &self.floors[2],
            (_, true) => &self.ground,
            _ => &self.still,
        }
    }
    fn home_of(&self, l: &Live, rides: bool) -> &ContainerVisual {
        match (rides, matches!(l, Live::Thumb { .. })) {
            (true, true) => &self.floors[1],
            (true, false) => &self.floors[3],
            (_, true) => &self.under,
            _ => &self.moving,
        }
    }
    /// Where a part goes within its container, in pixels.
    fn place(&self, at: Rect, scrolls: bool) -> Rect {
        let p = px(at, self.k);
        match self.window.filter(|_| scrolls) {
            Some((w, _)) => {
                let w = px(w, self.k);
                p.offset(-w.x, -w.y)
            }
            None => p,
        }
    }
    /// Show this page. Returns whether anything was painted.
    pub fn update(&mut self, page: &Page, t: &Theme, k: f32) -> Result<bool> {
        let resized = self.k != k || self.look.is_none();
        let anew = resized || self.look.as_ref() != Some(t);
        if self.look.as_ref().is_some_and(|l| l.hover != t.hover) {
            self.glow.color(&self.gfx, t.hover)?;
        }
        self.k = k;
        self.look = Some(*t);
        let moved = self.window.map(|w| w.0) != page.scroll.map(|w| w.0);
        let out = self.motion.content_in();
        let (gone, there): (Vec<_>, Vec<_>) = std::mem::take(&mut self.ghosts).into_iter().partition(|g| g.0.elapsed() > out);
        self.ghosts = there;
        for (_, home, v) in gone {
            home.Children()?.Remove(&v)?;
        }
        // Rows of the same page come and go. The first of them, and how much longer it all is for that.
        let grown = match (self.window, page.scroll) {
            (Some(a), Some(b)) if page.topic != 0 && page.topic == self.topic && !anew && !moved && !self.motion.reduced => b.1 - a.1,
            _ => 0.0,
        };
        let before: Vec<Rect> = if grown == 0.0 { vec![] } else { self.slots.iter().filter(|s| s.scrolls).map(|s| s.at).collect() };
        let first = page.parts.iter().filter(|p| p.scrolls && grown != 0.0 && !before.contains(&p.at)).map(|p| p.at.y).reduce(f32::min);
        self.leaving = grown < 0.0 && first.is_none();
        self.window = page.scroll;
        if self.size != (page.w, page.h) || anew {
            self.size = (page.w, page.h);
            let s = Vector2 { X: page.w * k, Y: page.h * k };
            self.root.SetSize(s)?;
            self.glow.visual.SetSize(s)?;
        }
        if let Some((w, _)) = page.scroll {
            let w = px(w, k);
            self.view.SetOffset(v3(w.x, w.y))?;
            self.view.SetSize(Vector2 { X: w.w, Y: w.h })?;
        }
        let turned = std::mem::replace(&mut self.topic, page.topic) != page.topic;
        if turned {
            (self.scrolled, self.rewound) = (0.0, true);
        }
        self.view.SetIsVisible(page.scroll.is_some())?;
        self.soften(page.soft * k)?;
        // Only when it has to: that would end a movement that is on its way.
        if anew || moved || std::mem::take(&mut self.rewound) || page.roll.is_none() && self.scrolled > self.most() {
            self.scroll_to(self.scrolled, None)?;
        }
        let came = std::mem::take(&mut self.came);
        let (mut any, mut glided) = (false, false);
        for (i, part) in page.parts.iter().enumerate() {
            let old = self.slots.get(i).map(|s| (s.scrolls, s.ground));
            if old != Some((part.scrolls, part.ground)) {
                if let Some(s) = self.slots.get(i) {
                    self.home(s.scrolls, s.ground).Children()?.Remove(&s.layer.visual)?;
                }
                let layer = self.gfx.layer()?;
                self.home(part.scrolls, part.ground).Children()?.InsertAtTop(&layer.visual)?;
                let slot = Slot {
                    layer,
                    at: Rect::default(),
                    key: 0,
                    scrolls: part.scrolls,
                    ground: part.ground,
                    flown: false,
                    beats: 0.0,
                    turn: part.turn,
                    glides: None,
                    line: None,
                    look: None,
                    zones: vec![],
                };
                if i < self.slots.len() {
                    self.slots[i] = slot;
                } else {
                    self.slots.push(slot);
                }
            }
            let to = self.place(part.at, part.scrolls);
            // Where it is now, if it is the same thing.
            let from = self.slots[i].glides.filter(|g| part.glides == Some(*g) && !anew && !self.motion.reduced).map(|_| px(self.slots[i].at.offset(came.0, came.1), k));
            let s = &mut self.slots[i];
            s.glides = part.glides;
            let resized = (s.at.w, s.at.h) != (part.at.w, part.at.h);
            if s.at != part.at || anew || moved {
                s.layer.visual.SetOffset(v3(to.x - EDGE, to.y - EDGE))?;
                if std::mem::take(&mut s.flown) {
                    put(&s.layer.visual, h!("Offset.X"), to.x - EDGE)?;
                    put(&s.layer.visual, h!("Offset.Y"), to.y - EDGE)?;
                }
            }
            if s.key != part.key || resized || anew || s.layer.stale() {
                s.zones.clear();
                let zones = &mut s.zones;
                let (e, w, h) = (EDGE / k, to.w / k, to.h / k);
                s.layer.paint(w + 2.0 * e, h + 2.0 * e, k, |p| p.inner(rect(e, e, w, h), |p| (part.draw)(&mut Ui::new(p, t, zones, part.at))))?;
                self.painted += 1;
                any = true;
            } else if s.at != part.at {
                let (dx, dy) = (part.at.x - s.at.x, part.at.y - s.at.y);
                s.zones.iter_mut().for_each(|z| z.at = z.at.offset(dx, dy));
            }
            if let Some(from) = from.filter(|f| f.w > 0.0 && f.h > 0.0 && *f != to) {
                let on = self.motion.panel();
                s.layer.visual.SetCenterPoint(v3(EDGE, EDGE))?;
                go(&s.layer.visual, h!("Offset.X"), Some(from.x - EDGE), to.x - EDGE, on, Duration::ZERO)?;
                go(&s.layer.visual, h!("Offset.Y"), Some(from.y - EDGE), to.y - EDGE, on, Duration::ZERO)?;
                go(&s.layer.visual, h!("Scale.X"), Some(from.w / to.w), 1.0, on, Duration::ZERO)?;
                go(&s.layer.visual, h!("Scale.Y"), Some(from.h / to.h), 1.0, on, Duration::ZERO)?;
                (s.flown, glided) = (true, true);
            }
            if s.line != part.line {
                (s.line, s.look) = (part.line, None);
                if part.line.is_none() {
                    fade(&s.layer.visual, None, 1.0, Duration::ZERO, Duration::ZERO)?;
                    scale(&s.layer.visual, None, 1.0, None, Duration::ZERO)?;
                }
            }
            if part.line.is_some() && (resized || s.look.is_none()) {
                let middle = if page.roll.is_some_and(|r| r.strip.is_some()) { to.w / 2.0 } else { 0.0 };
                s.layer.visual.SetCenterPoint(v3(middle + EDGE, to.h / 2.0 + EDGE))?;
            }
            let turned = part.turn - std::mem::replace(&mut s.turn, part.turn);
            if turned != 0 && !self.motion.reduced {
                let (y, far) = (to.y - EDGE, (12.0 * k).round() * turned.signum() as f32);
                fade(&s.layer.visual, Some(0.0), 1.0, self.motion.content_in(), Duration::ZERO)?;
                go(&s.layer.visual, h!("Offset.Y"), Some(y + far), y, self.motion.follow(), Duration::ZERO)?;
                s.flown = true;
            }
            let reach = if part.beats && !self.motion.reduced { self.reach } else { 0.0 };
            if s.beats != reach || resized && reach > 0.0 {
                s.layer.visual.SetCenterPoint(v3(to.w / 2.0 + EDGE, to.h / 2.0 + EDGE))?;
                if reach == 0.0 {
                    scale(&s.layer.visual, None, 1.0, None, Duration::ZERO)?;
                }
                s.beats = reach;
            }
            (s.at, s.key) = (part.at, part.key);
        }
        for s in self.slots.split_off(page.parts.len().min(self.slots.len())) {
            let home = self.home(s.scrolls, s.ground).clone();
            self.let_go(home, s.layer.visual.cast()?, s.scrolls)?;
        }
        let other = self.roll.map(|r| r.song) != page.roll.map(|r| r.song);
        self.follow(page.roll, anew)?;
        if page.scroll.is_some() && (page.roll.is_some() && other || glided && moved) && !self.motion.reduced {
            // What scrolls lies above the rest, and waits until that is out of its way.
            let wait = if glided { Duration::from_millis(150) } else { Duration::ZERO };
            fade(&self.view, Some(0.0), 1.0, self.motion.content_in().mul_f32(1.4), wait)?;
        }
        self.movers(page, t, anew)?;
        self.passers(page, k, resized)?;
        if glided {
            // These are where they belong at once, and come to be seen when the rest has all but arrived.
            fade(&self.moving, Some(0.0), 1.0, self.motion.content_in().mul_f32(1.6), Duration::from_millis(60))?;
        }
        if turned && !resized {
            self.come_in(true)?;
        }
        if let Some(first) = first {
            self.unfold(first, grown)?;
        }
        Ok(any)
    }
    /// Take away what is no longer on the page, at once or little by little.
    fn let_go(&mut self, home: ContainerVisual, v: Visual, scrolls: bool) -> Result<()> {
        if !(self.leaving && scrolls) {
            return home.Children()?.Remove(&v);
        }
        fade_late(&v, 0.0, self.motion.content_in(), Duration::ZERO)?;
        self.ghosts.push((Instant::now(), home, v));
        Ok(())
    }
    /// Rows have come between the others, or have gone. Those below it make room, and the new ones come in one after the
    /// other.
    fn unfold(&mut self, first: f32, grown: f32) -> Result<()> {
        let (k, on, time) = (self.k, self.motion.panel(), self.motion.content_in());
        // Where one comes from, whether it is new, and how long it waits.
        let way = |at: Rect| {
            let new = grown > 0.0 && at.y < first + grown;
            let from = if new { -10.0 } else { -grown };
            (at.y >= first).then(|| ((from * k).round(), new, if new { time.mul_f32(0.9 * (at.y - first) / grown) } else { Duration::ZERO }))
        };
        let places: Vec<Rect> = self.slots.iter().map(|s| self.place(s.at, s.scrolls)).collect();
        for (s, to) in self.slots.iter_mut().zip(places).filter(|(s, _)| s.scrolls) {
            let Some((from, new, wait)) = way(s.at) else { continue };
            if new {
                fade(&s.layer.visual, Some(0.0), 1.0, time, wait)?;
            }
            let y = to.y - EDGE;
            go(&s.layer.visual, h!("Offset.Y"), Some(y + from), y, on, wait)?;
            s.flown = true;
        }
        for m in self.movers.iter().filter(|m| m.rides) {
            let Moving::Slab(f) = &m.thing else { continue };
            let row = self.slots.iter().rev().filter(|s| s.scrolls).map(|s| s.at).find(|r| r.contains(m.at.cx(), m.at.cy())).unwrap_or(m.at);
            let Some((from, new, wait)) = way(row) else { continue };
            if new {
                fade(&f.visual, Some(0.0), 1.0, time, wait)?;
            }
            go(&f.visual, h!("Offset.Y"), Some(from), 0.0, on, wait)?;
        }
        Ok(())
    }
    /// Give the window soft edges, or hard ones.
    fn soften(&mut self, soft: f32) -> Result<()> {
        if soft > 0.0 && self.window.is_some() {
            if self.lens.is_none() {
                let lens = Soft::new(&self.gfx)?;
                self.view.Children()?.Remove(&self.scroller)?;
                lens.content.Children()?.InsertAtTop(&self.scroller)?;
                self.view.Children()?.InsertAtTop(&lens.visual)?;
                self.lens = Some(lens);
            }
            if let (Some(l), Some((w, _))) = (&self.lens, self.window) {
                let w = px(w, self.k);
                l.size(w.w, w.h, soft)?;
            }
        } else if let Some(l) = self.lens.take() {
            l.content.Children()?.Remove(&self.scroller)?;
            self.view.Children()?.Remove(&l.visual)?;
            self.view.Children()?.InsertAtTop(&self.scroller)?;
        }
        Ok(())
    }
    /// Move the lines of a song on to the one that is sung.
    fn follow(&mut self, roll: Option<Roll>, anew: bool) -> Result<()> {
        let old = std::mem::replace(&mut self.roll, roll);
        let Some(r) = roll else {
            self.freed = None;
            return Ok(());
        };
        let fresh = anew || old.is_none_or(|o| o.song != r.song);
        if fresh || old.is_some_and(|o| o.picks != r.picks) || self.freed.is_some_and(|f| f.elapsed() > FREE) {
            self.freed = None;
        }
        let lively = !fresh && !self.motion.reduced;
        if self.freed.is_none() && (fresh || r.to != self.scrolled) {
            self.scroll_to(r.to, self.motion.panel().filter(|_| lively))?;
        }
        let (free, spring) = (self.freed.is_some(), self.motion.panel());
        for s in self.slots.iter_mut() {
            let Some((light, size)) = s.line.map(|l| r.look(l, free)) else { continue };
            let had = s.look.replace((light, size)).filter(|_| !fresh);
            if had.is_none_or(|h| h.0 != light) && r.breathes(s.line) && !self.motion.reduced {
                play::breathe(&s.layer.visual.cast()?)?;
            } else if had.is_none_or(|h| h.0 != light) {
                fade(&s.layer.visual, None, light, if had.is_some() && lively { LIT } else { Duration::ZERO }, Duration::ZERO)?;
            }
            if had.is_none_or(|h| h.1 != size) {
                scale(&s.layer.visual, None, size, spring.filter(|_| had.is_some() && lively), Duration::ZERO)?;
            }
        }
        Ok(())
    }
    /// Lines that pass by. Each goes on as long as nothing about it changes.
    fn passers(&mut self, page: &Page, k: f32, resized: bool) -> Result<()> {
        let mut old = std::mem::take(&mut self.passing);
        for w in &page.passing {
            // Without movement it is a line like any other, only that its end fades.
            let laps = if self.motion.reduced { Some(0) } else { w.laps };
            let known = old.iter().position(|o| o.0 == *w && !resized);
            if let Some(n) = known {
                self.passing.push(old.remove(n));
                continue;
            }
            let at = self.place(w.at, w.scrolls);
            let m = Marquee::new(&self.gfx, at, k, &w.text, w.style, laps)?;
            self.passing_home(w).Children()?.InsertAtTop(&m.visual)?;
            self.passing.push((w.clone(), m));
        }
        for (w, m) in old {
            self.passing_home(&w).Children()?.Remove(&m.visual)?;
        }
        Ok(())
    }
    fn passing_home(&self, w: &Passing) -> &ContainerVisual {
        if w.scrolls {
            &self.floors[2]
        } else {
            &self.moving
        }
    }
    fn movers(&mut self, page: &Page, t: &Theme, anew: bool) -> Result<()> {
        let k = self.k;
        let lively = !self.motion.reduced;
        // How long it takes a value to get to where it is now.
        let time = |fresh: bool, ms: u64| Duration::from_millis(if lively && !(fresh && self.settled) { ms } else { 0 });
        for (i, (at, l)) in page.live.iter().enumerate() {
            let rides = i >= page.riding;
            let fits = |m: &Mover| {
                let same = std::mem::discriminant(&m.now) == std::mem::discriminant(l);
                let count = match (&m.now, l) {
                    (Live::Columns { values: a, .. }, Live::Columns { values: b, .. }) => a.len() == b.len(),
                    _ => true,
                };
                // It only glides among the ones it belongs to.
                let home = match (&m.now, l) {
                    (Live::Thumb { well: a, radius: q, .. }, Live::Thumb { well: b, radius: r, .. }) | (Live::Knob { well: a, radius: q, .. }, Live::Knob { well: b, radius: r, .. }) => {
                        a == b && q == r
                    }
                    (_, Live::Caret) => true,
                    // It stays with what it belongs to, wherever that goes.
                    (_, Live::Line(_)) => (m.at.w, m.at.h) == (at.w, at.h),
                    (Live::Badge { of: a, .. }, Live::Badge { of: b, .. }) => a == b && !matches!(&m.thing, Moving::Badge(b) if b.stale()),
                    _ => m.at == *at,
                };
                same && count && !anew && home && m.rides == rides
            };
            let mut fresh = false;
            if !self.movers.get(i).is_some_and(fits) {
                let p = self.place(*at, rides);
                let thing = match l {
                    Live::Dance { .. } => Moving::Dance(Dance::new(&self.gfx, p, k)?),
                    Live::Flow { .. } => Moving::Flow(Flow::new(&self.gfx, p, k, t.accent)?),
                    Live::Columns { values, gap, radius, .. } => Moving::Columns(Columns::new(&self.gfx, p, values.len(), gap * k, radius * k, t.fill)?),
                    Live::Caret => Moving::Caret(Caret::new(&self.gfx, t.accent)?),
                    Live::Ring { width, radius, .. } => Moving::Ring(Ring::new(&self.gfx, p, width * k, radius * k, t.text.alpha(TRACK))?),
                    Live::Meter { .. } => Moving::Meter(Meter::new(&self.gfx, p, t.r.upto(at.h / 2.0) * k, t.fill)?),
                    Live::Line(_) => Moving::Line(Line::new(&self.gfx, p)?),
                    Live::Badge { .. } => Moving::Badge(Badge::new(&self.gfx, k)?),
                    Live::Thumb { .. } | Live::Knob { .. } => Moving::Slab(Frame::new(&self.gfx, (self.size.0 * k, self.size.1 * k), 0.0, t.accent)?),
                };
                self.home_of(l, rides).Children()?.InsertAtTop(&thing.visual()?)?;
                let m = Mover { at: *at, now: l.clone(), rides, thing };
                if i < self.movers.len() {
                    let old = std::mem::replace(&mut self.movers[i], m);
                    self.home_of(&old.now, old.rides).Children()?.Remove(&old.thing.visual()?)?;
                } else {
                    self.movers.push(m);
                }
                fresh = true;
            }
            let p = self.place(*at, rides);
            // A frame can only be seen within its own size.
            let whole = (self.size.0 * k, self.window.map_or(self.size.1, |w| w.1.max(self.size.1)) * k);
            let m = &mut self.movers[i];
            if !fresh && m.now == *l && m.at == *at {
                continue;
            }
            (m.at, m.now) = (*at, l.clone());
            match (&m.thing, l) {
                (Moving::Line(v), Live::Line(l)) => {
                    v.place(p)?;
                    let look = LineLook { wide: l.w * k, radius: t.r.upto(at.w.min(at.h) / 2.0) * k, share: l.share, busy: l.busy, color: t.tone(l.tone), track: t.text.alpha(TRACK) };
                    v.set(&self.gfx, look, self.motion.follow().filter(|_| lively), time(fresh, 160))?;
                }
                (Moving::Badge(b), Live::Badge { says, wide, .. }) => {
                    b.place(p)?;
                    let look = says.as_ref().map(|s| BadgeLook { words: s, wide: *wide, k, color: t.accent, on: t.on_accent });
                    b.set(&self.gfx, look, self.motion.follow().filter(|_| lively), time(fresh, 160))?;
                }
                (Moving::Dance(d), Live::Dance { on }) => d.set(&self.gfx, *on, lively, if *on { t.accent } else { t.dim })?,
                (Moving::Flow(f), Live::Flow { share, on }) => {
                    f.reach(*share)?;
                    f.wave(&self.gfx, *on && lively)?;
                }
                (Moving::Columns(c), Live::Columns { values, least, .. }) => {
                    let v: Vec<_> = values.iter().map(|(v, hot)| (*v, if *hot { t.warn } else { t.accent })).collect();
                    // New ones rise from the ground.
                    c.set(&self.gfx, &v, least * k, time(fresh, 600))?;
                }
                (Moving::Caret(c), _) => c.place(p)?,
                (Moving::Ring(r), Live::Ring { share, hot, .. }) => r.set(&self.gfx, *share, if *hot { t.warn } else { t.accent }, time(fresh, 700))?,
                (Moving::Meter(b), Live::Meter { share, hot }) => {
                    b.set(&self.gfx, *share, if *hot { t.warn } else { t.accent }, time(fresh, if fresh { 700 } else { 220 }))?;
                }
                (Moving::Slab(f), Live::Thumb { radius, .. } | Live::Knob { radius, .. }) => {
                    f.resize(whole)?;
                    let col = match l {
                        Live::Knob { on: false, .. } => t.text,
                        Live::Knob { .. } => t.on_accent,
                        Live::Thumb { soft: true, .. } => t.open,
                        _ => t.accent,
                    };
                    f.color(&self.gfx, col)?;
                    f.go(p, radius * k, self.motion.follow(), Duration::ZERO)?;
                }
                _ => {}
            }
        }
        for m in self.movers.split_off(page.live.len().min(self.movers.len())) {
            let home = self.home_of(&m.now, m.rides).clone();
            self.let_go(home, m.thing.visual()?, m.rides)?;
        }
        Ok(())
    }
    /// The topmost place at a point of the page.
    pub fn hit(&self, x: f32, y: f32) -> Option<Zone> {
        self.slots.iter().rev().flat_map(|s| s.zones.iter().rev().map(move |z| (s, z))).find_map(|(s, z)| self.seen(s, z).filter(|z| z.at.contains(x, y)))
    }
    /// A zone where it is on the page right now, cut off where scrolling hides it.
    fn seen(&self, s: &Slot, z: &Zone) -> Option<Zone> {
        let mut z = z.clone();
        if let (true, Some((w, _))) = (s.scrolls, self.window) {
            let a = z.at.offset(0.0, -self.scrolled);
            let (top, bottom) = (a.y.max(w.y), a.bottom().min(w.bottom()));
            if bottom <= top {
                return None;
            }
            z.at = rect(a.x, top, a.w, bottom - top);
        }
        Some(z)
    }
    pub fn find(&self, act: &Act) -> Option<Zone> {
        self.slots.iter().flat_map(|s| s.zones.iter().map(move |z| (s, z))).find(|(_, z)| z.act == *act).and_then(|(s, z)| self.seen(s, z))
    }
    /// All places in reading order, for the keyboard.
    pub fn zones(&self) -> Vec<Zone> {
        self.slots.iter().flat_map(|s| s.zones.iter().map(move |z| (s, z))).filter_map(|(s, z)| self.seen(s, z)).collect()
    }
    /// Come in one after the other, those next to the bar first.
    pub fn enter(&mut self) -> Result<()> {
        self.come_in(false)
    }
    /// `part`: only what scrolls.
    fn come_in(&mut self, part: bool) -> Result<()> {
        let m = self.motion;
        if m.reduced {
            return Ok(());
        }
        let k = self.k;
        let (far, time) = ((14.0 * k).round(), m.content_in());
        let (edge, size) = (self.edge, self.size);
        // From how close to the bar it is, where 1 is right beside it.
        let after = |near: f32| m.content_in().mul_f32(1.1 * (1.0 - near.clamp(0.0, 1.0)));
        let near = |r: Rect| edge.flat(r, size).bottom() / edge.turn(size).1.max(1.0);
        let (dx, dy) = edge.out();
        let (name, by) = if edge.upright() { (h!("Offset.X"), dx * far) } else { (h!("Offset.Y"), dy * far) };
        let (window, scrolled) = (self.window, self.scrolled);
        let places: Vec<Rect> = self.slots.iter().map(|s| self.place(s.at, s.scrolls)).collect();
        if self.roll.is_some() {
            fade(&self.view, Some(0.0), 1.0, time.mul_f32(1.6), after(0.5))?;
        }
        // Lines of a song have a brightness of their own.
        for (s, to) in self.slots.iter_mut().zip(places).filter(|(s, _)| s.line.is_none() && (s.scrolls || !part)) {
            let at = match window.filter(|_| s.scrolls) {
                // What cannot be seen need not come in.
                Some((w, _)) if s.at.y - scrolled > w.bottom() => continue,
                Some(_) => s.at.offset(0.0, -scrolled),
                None => s.at,
            };
            let (there, wait) = (if edge.upright() { to.x } else { to.y } - EDGE, after(near(at)));
            fade(&s.layer.visual, Some(0.0), 1.0, time, wait)?;
            go(&s.layer.visual, name, Some(there + by), there, m.panel(), wait)?;
            s.flown = true;
        }
        // Thumbs and knobs come in with the row they are in, or they would hang above it for a moment.
        for m in self.movers.iter().filter(|m| m.rides || !part) {
            let Moving::Slab(f) = &m.thing else { continue };
            let row = self.slots.iter().rev().map(|s| s.at).find(|r| r.contains(m.at.cx(), m.at.cy())).unwrap_or(m.at);
            let wait = after(near(row));
            fade(&f.visual, Some(0.0), 1.0, time, wait)?;
            go(&f.visual, name, Some(by), 0.0, self.motion.panel(), wait)?;
        }
        if part {
            return Ok(());
        }
        fade(&self.moving, Some(0.0), 1.0, time.mul_f32(1.6), after(0.5))
    }
    /// Let the icon with that act hop, because something comes of it.
    pub fn hop(&mut self, act: &Act) -> Result<()> {
        let time = self.motion.hop();
        let Some(n) = self.slots.iter().position(|s| s.zones.iter().any(|z| z.act == *act)) else { return Ok(()) };
        if time.is_zero() || self.motion.reduced {
            return Ok(());
        }
        let (at, k) = (self.place(self.slots[n].at, self.slots[n].scrolls), self.k);
        let s = &mut self.slots[n];
        s.flown = true;
        s.layer.visual.SetCenterPoint(v3(at.w / 2.0 + EDGE, at.h + EDGE))?;
        play::hop(&s.layer.visual.cast()?, at.y - EDGE, 5.0 * k, time)
    }
    /// The music beats, that strongly. What beats along grows around its middle, and settles by itself.
    pub fn beat(&self, strong: f32) -> Result<()> {
        self.slots.iter().filter(|s| s.beats > 0.0).try_for_each(|s| play::beat(&s.layer.visual.cast()?, 1.0 + strong * s.beats))
    }
    /// Icons come a little closer to the pointer.
    fn approach(&self, z: Option<&Zone>, m: Motion) -> Result<()> {
        let icon = z.filter(|z| matches!(z.act, Act::App(_) | Act::Tray(_) | Act::Launch(_)) && z.at.w < 140.0);
        let to = icon.and_then(|z| self.slots.iter().position(|s| s.zones.contains(z)));
        if self.near.get() == to {
            return Ok(());
        }
        if let Some(s) = self.near.replace(to).and_then(|n| self.slots.get(n)) {
            scale(&s.layer.visual, None, 1.0, m.follow(), Duration::ZERO)?;
        }
        if let Some(s) = to.and_then(|n| self.slots.get(n)).filter(|_| !m.reduced) {
            let p = px(s.at, self.k);
            s.layer.visual.SetCenterPoint(v3(p.w / 2.0 + EDGE, p.h / 2.0 + EDGE))?;
            scale(&s.layer.visual, None, 1.0 + 5.0 / s.at.w, m.bounce(), Duration::ZERO)?;
        }
        Ok(())
    }
    /// Light up a place, or none.
    pub fn light(&self, z: Option<&Zone>, m: Motion) -> Result<()> {
        self.approach(z, m)?;
        match z.filter(|z| z.glow) {
            Some(z) => self.glow.go(px(z.at, self.k), z.radius * self.k, m.feedback(), Duration::from_millis(90)),
            None => self.glow.hide(Duration::from_millis(120)),
        }
    }
    pub fn press(&self, down: bool, m: Motion) -> Result<()> {
        // The icon under the pointer gives way more than what is around it.
        if let Some(s) = self.near.get().and_then(|n| self.slots.get(n)).filter(|_| !m.reduced) {
            let (to, on) = if down { (0.9, m.feedback()) } else { (1.0 + 5.0 / s.at.w, m.bounce()) };
            scale(&s.layer.visual, None, to, on, Duration::ZERO)?;
        }
        self.glow.squeeze(if down { 1.5 * self.k } else { 0.0 }, m.feedback())
    }
    /// Scroll by a distance. Returns whether there was anywhere to go.
    pub fn scroll(&mut self, by: f32, m: Motion) -> Result<bool> {
        let before = self.scrolled;
        self.scroll_to(before + by, m.follow())?;
        if let Some(r) = self.roll {
            self.freed = Some(Instant::now());
            self.follow(Some(r), false)?;
        }
        Ok(self.scrolled != before)
    }
    pub fn scrolls_at(&self, x: f32, y: f32) -> bool {
        self.window.is_some_and(|(w, total)| total > w.h && w.contains(x, y))
    }
    /// How far it can be scrolled.
    fn most(&self) -> f32 {
        self.window.map_or(0.0, |(w, total)| (total - w.h).max(0.0))
    }
    fn scroll_to(&mut self, to: f32, on: Option<Spring>) -> Result<()> {
        let to = to.clamp(0.0, self.most());
        if to != self.scrolled || on.is_none() {
            self.scrolled = to;
            go(&self.scroller, h!("Offset.Y"), None, -(to * self.k).round(), on, Duration::ZERO)?;
        }
        Ok(())
    }
    /// How high the window is that a list is seen through.
    pub fn window_height(&self) -> f32 {
        self.window.map_or(0.0, |w| w.0.h)
    }
    /// Everything on it is painted again, although nothing it depends on has changed: it is written in another way.
    pub fn stale(&mut self) {
        self.look = None;
    }
    pub fn rewind(&mut self) {
        (self.scrolled, self.rewound, self.freed) = (0.0, true, None);
        // Where a song is, it is at once.
        self.roll = None;
    }
}
