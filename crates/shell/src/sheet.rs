//! A page on screen: one picture for each part, painted again only when what it shows has changed.
use crate::act::Act;
use crate::ui::{Live, Page, Passing, Tones, Ui, Zone, TRACK};
use smoothly_compose::glass::{fade, go, put, scale};
use smoothly_compose::live::{Columns, Dance, Flow, Line, LineLook, Meter, Ring};
use smoothly_compose::parts::{Caret, Frame, Marquee};
use smoothly_compose::play;
use smoothly_compose::{Gfx, Layer};
use smoothly_core::theme::Theme;
use smoothly_core::{rect, Edge, Rect};
use smoothly_motion::{Motion, Spring};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// Parts reach a clear pixel beyond their box. Windows sometimes leaves out a picture whose edges are exactly
/// those of the pictures next to it, for as long as it stays there.
const EDGE: f32 = 1.0;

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
    /// A thumb or a knob.
    Slab(Frame),
}
struct Mover {
    at: Rect,
    now: Live,
    thing: Moving,
}
const SWELL: Spring = Spring::new(45.0, 1.0);
const SETTLE: Spring = Spring::new(16.0, 1.0);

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
    scroller: ContainerVisual,
    slots: Vec<Slot>,
    movers: Vec<Mover>,
    passing: Vec<(Passing, Marquee)>,
    /// The part that has come closer to the pointer.
    near: Cell<Option<usize>>,
    glow: Frame,
    k: f32,
    size: (f32, f32),
    window: Option<(Rect, f32)>,
    scrolled: f32,
    look: Option<Theme>,
    /// By how much of its size a part grows that beats with the music, at most.
    pub reach: f32,
    beat: Cell<f32>,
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
            slots: vec![],
            movers: vec![],
            passing: vec![],
            near: Cell::new(None),
            glow,
            k,
            size: (0.0, 0.0),
            window: None,
            scrolled: 0.0,
            look: None,
            reach: 0.0,
            beat: Cell::new(0.0),
            settled: false,
            motion: Motion::default(),
            edge: Edge::Bottom,
            painted: 0,
        })
    }
    fn home(&self, scrolls: bool, ground: bool) -> &ContainerVisual {
        match (scrolls, ground) {
            (true, _) => &self.scroller,
            (_, true) => &self.ground,
            _ => &self.still,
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
        self.view.SetIsVisible(page.scroll.is_some())?;
        self.scroll_to(self.scrolled, None)?;
        let mut any = false;
        for (i, part) in page.parts.iter().enumerate() {
            let old = self.slots.get(i).map(|s| (s.scrolls, s.ground));
            if old != Some((part.scrolls, part.ground)) {
                if let Some(s) = self.slots.get(i) {
                    self.home(s.scrolls, s.ground).Children()?.Remove(&s.layer.visual)?;
                }
                let layer = self.gfx.layer()?;
                self.home(part.scrolls, part.ground).Children()?.InsertAtTop(&layer.visual)?;
                let slot = Slot { layer, at: Rect::default(), key: 0, scrolls: part.scrolls, ground: part.ground, flown: false, beats: 0.0, turn: part.turn, zones: vec![] };
                if i < self.slots.len() {
                    self.slots[i] = slot;
                } else {
                    self.slots.push(slot);
                }
            }
            let to = self.place(part.at, part.scrolls);
            let s = &mut self.slots[i];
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
            self.home(s.scrolls, s.ground).Children()?.Remove(&s.layer.visual)?;
        }
        self.movers(page, t, anew)?;
        self.passers(page, k, resized)?;
        Ok(any)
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
            &self.scroller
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
                    _ => m.at == *at,
                };
                same && count && !anew && home
            };
            let mut fresh = false;
            if !self.movers.get(i).is_some_and(fits) {
                let p = px(*at, k);
                let thing = match l {
                    Live::Dance { .. } => Moving::Dance(Dance::new(&self.gfx, p, k)?),
                    Live::Flow { .. } => Moving::Flow(Flow::new(&self.gfx, p, k, t.accent)?),
                    Live::Columns { values, gap, radius, .. } => Moving::Columns(Columns::new(&self.gfx, p, values.len(), gap * k, radius * k, t.fill)?),
                    Live::Caret => Moving::Caret(Caret::new(&self.gfx, t.accent)?),
                    Live::Ring { width, radius, .. } => Moving::Ring(Ring::new(&self.gfx, p, width * k, radius * k, t.text.alpha(TRACK))?),
                    Live::Meter { .. } => Moving::Meter(Meter::new(&self.gfx, p, t.r.upto(at.h / 2.0) * k, t.fill)?),
                    Live::Line(_) => Moving::Line(Line::new(&self.gfx, p)?),
                    Live::Thumb { .. } | Live::Knob { .. } => Moving::Slab(Frame::new(&self.gfx, (self.size.0 * k, self.size.1 * k), 0.0, t.accent)?),
                };
                let below = |l: &Live| if matches!(l, Live::Thumb { .. }) { &self.under } else { &self.moving };
                below(l).Children()?.InsertAtTop(&thing.visual()?)?;
                let m = Mover { at: *at, now: l.clone(), thing };
                if i < self.movers.len() {
                    let old = std::mem::replace(&mut self.movers[i], m);
                    below(&old.now).Children()?.Remove(&old.thing.visual()?)?;
                } else {
                    self.movers.push(m);
                }
                fresh = true;
            }
            let m = &mut self.movers[i];
            if !fresh && m.now == *l && m.at == *at {
                continue;
            }
            (m.at, m.now) = (*at, l.clone());
            match (&m.thing, l) {
                (Moving::Line(v), Live::Line(l)) => {
                    v.place(px(*at, k))?;
                    let look = LineLook { wide: l.w * k, radius: t.r.upto(at.w.min(at.h) / 2.0) * k, share: l.share, busy: l.busy, color: t.tone(l.tone), track: t.text.alpha(TRACK) };
                    v.set(&self.gfx, look, self.motion.follow().filter(|_| lively), time(fresh, 160))?;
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
                (Moving::Caret(c), _) => c.place(px(*at, k))?,
                (Moving::Ring(r), Live::Ring { share, hot, .. }) => r.set(&self.gfx, *share, if *hot { t.warn } else { t.accent }, time(fresh, 700))?,
                (Moving::Meter(b), Live::Meter { share, hot }) => {
                    b.set(&self.gfx, *share, if *hot { t.warn } else { t.accent }, time(fresh, if fresh { 700 } else { 220 }))?;
                }
                (Moving::Slab(f), Live::Thumb { radius, .. } | Live::Knob { radius, .. }) => {
                    f.resize((self.size.0 * k, self.size.1 * k))?;
                    let col = match l {
                        Live::Knob { on: false, .. } => t.text,
                        Live::Knob { .. } => t.on_accent,
                        Live::Thumb { soft: true, .. } => t.open,
                        _ => t.accent,
                    };
                    f.color(&self.gfx, col)?;
                    f.go(px(*at, k), radius * k, self.motion.follow(), Duration::ZERO)?;
                }
                _ => {}
            }
        }
        for m in self.movers.split_off(page.live.len().min(self.movers.len())) {
            let home = if matches!(m.now, Live::Thumb { .. }) { &self.under } else { &self.moving };
            home.Children()?.Remove(&m.thing.visual()?)?;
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
        for (s, to) in self.slots.iter_mut().zip(places) {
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
        for v in [&self.under, &self.moving] {
            fade(v, Some(0.0), 1.0, time.mul_f32(1.6), after(0.5))?;
        }
        Ok(())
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
    /// How strong the deep part of the music is, 0 to 1. What beats grows with it around its middle.
    pub fn beat(&self, deep: f32) -> Result<()> {
        let was = self.beat.replace(deep);
        if was == deep {
            return Ok(());
        }
        // It swells with a beat, and takes its time to settle again. That way it breathes instead of trembling.
        let pace = if deep > was { SWELL } else { SETTLE };
        self.slots.iter().filter(|s| s.beats > 0.0).try_for_each(|s| scale(&s.layer.visual, None, 1.0 + deep * s.beats, Some(pace), Duration::ZERO))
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
        self.glow.squeeze(if down { 1.5 * self.k } else { 0.0 }, m.feedback())
    }
    /// Scroll by a distance. Returns whether there was anywhere to go.
    pub fn scroll(&mut self, by: f32, m: Motion) -> Result<bool> {
        let before = self.scrolled;
        self.scroll_to(before + by, m.follow())?;
        Ok(self.scrolled != before)
    }
    pub fn scrolls_at(&self, x: f32, y: f32) -> bool {
        self.window.is_some_and(|(w, total)| total > w.h && w.contains(x, y))
    }
    fn scroll_to(&mut self, to: f32, on: Option<Spring>) -> Result<()> {
        let most = self.window.map_or(0.0, |(w, total)| (total - w.h).max(0.0));
        let to = to.clamp(0.0, most);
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
        self.scrolled = 0.0;
    }
}
