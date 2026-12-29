//! A page on screen: one picture for each part, painted again only when what it shows has changed.
use crate::act::Act;
use crate::ui::{Live, Page, Ui, Zone};
use smoothly_compose::glass::go;
use smoothly_compose::live::{Columns, Dance, Flow};
use smoothly_compose::parts::{Caret, Frame};
use smoothly_compose::{Gfx, Layer};
use smoothly_core::theme::Theme;
use smoothly_core::{rect, Rect};
use smoothly_motion::Motion;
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
    zones: Vec<Zone>,
}
enum Moving {
    Dance(Dance),
    Flow(Flow),
    Columns(Columns),
    Caret(Caret),
}
struct Mover {
    at: Rect,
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
        }
    }
}

pub struct Sheet {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    still: ContainerVisual,
    moving: ContainerVisual,
    view: ContainerVisual,
    scroller: ContainerVisual,
    slots: Vec<Slot>,
    movers: Vec<Mover>,
    glow: Frame,
    k: f32,
    size: (f32, f32),
    window: Option<(Rect, f32)>,
    scrolled: f32,
    look: Option<Theme>,
    /// Whether things that move by themselves may do so.
    pub lively: bool,
    /// How many parts were painted in all, for measuring.
    pub painted: u64,
}

impl Sheet {
    pub fn new(gfx: &Rc<Gfx>, t: &Theme, k: f32) -> Result<Sheet> {
        let c = &gfx.compositor;
        let make = || c.CreateContainerVisual();
        let (root, still, moving, view, scroller) = (make()?, make()?, make()?, make()?, make()?);
        let glow = Frame::new(gfx, (1.0, 1.0), 0.0, t.hover)?;
        view.SetClip(&c.CreateInsetClip()?)?;
        view.Children()?.InsertAtTop(&scroller)?;
        let kids = root.Children()?;
        kids.InsertAtTop(&still)?;
        kids.InsertAtTop(&view)?;
        kids.InsertAtTop(&moving)?;
        kids.InsertAtTop(&glow.visual)?;
        Ok(Sheet { gfx: gfx.clone(), root, still, moving, view, scroller, slots: vec![], movers: vec![], glow, k, size: (0.0, 0.0), window: None, scrolled: 0.0, look: None, lively: true, painted: 0 })
    }
    fn home(&self, scrolls: bool) -> &ContainerVisual {
        if scrolls {
            &self.scroller
        } else {
            &self.still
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
        let anew = self.k != k || self.look.as_ref() != Some(t);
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
            let old = self.slots.get(i).map(|s| s.scrolls);
            if old != Some(part.scrolls) {
                if let Some(s) = self.slots.get(i) {
                    self.home(s.scrolls).Children()?.Remove(&s.layer.visual)?;
                }
                let layer = self.gfx.layer()?;
                self.home(part.scrolls).Children()?.InsertAtTop(&layer.visual)?;
                let slot = Slot { layer, at: Rect::default(), key: 0, scrolls: part.scrolls, zones: vec![] };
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
            (s.at, s.key) = (part.at, part.key);
        }
        for s in self.slots.split_off(page.parts.len().min(self.slots.len())) {
            self.home(s.scrolls).Children()?.Remove(&s.layer.visual)?;
        }
        self.movers(page, t, anew)?;
        Ok(any)
    }
    fn movers(&mut self, page: &Page, t: &Theme, anew: bool) -> Result<()> {
        let k = self.k;
        for (i, (at, l)) in page.live.iter().enumerate() {
            let fits = |m: &Mover| {
                let same = std::mem::discriminant(&m.now) == std::mem::discriminant(l);
                let count = match (&m.now, l) {
                    (Live::Columns { values: a, .. }, Live::Columns { values: b, .. }) => a.len() == b.len(),
                    _ => true,
                };
                same && count && !anew && (m.at == *at || matches!(l, Live::Caret))
            };
            let mut fresh = false;
            if !self.movers.get(i).is_some_and(fits) {
                let p = px(*at, k);
                let thing = match l {
                    Live::Dance { .. } => Moving::Dance(Dance::new(&self.gfx, p, k)?),
                    Live::Flow { .. } => Moving::Flow(Flow::new(&self.gfx, p, k, t.light)?),
                    Live::Columns { values, gap, radius, .. } => Moving::Columns(Columns::new(&self.gfx, p, values.len(), gap * k, radius * k, t.fill)?),
                    Live::Caret => Moving::Caret(Caret::new(&self.gfx, t.accent)?),
                };
                self.moving.Children()?.InsertAtTop(&thing.visual()?)?;
                let m = Mover { at: *at, now: l.clone(), thing };
                if i < self.movers.len() {
                    let old = std::mem::replace(&mut self.movers[i], m);
                    self.moving.Children()?.Remove(&old.thing.visual()?)?;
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
                (Moving::Dance(d), Live::Dance { on }) => d.set(&self.gfx, *on, self.lively, if *on { t.accent } else { t.dim })?,
                (Moving::Flow(f), Live::Flow { share, on }) => {
                    f.reach(*share)?;
                    f.wave(&self.gfx, *on && self.lively)?;
                }
                (Moving::Columns(c), Live::Columns { values, least, .. }) => {
                    let v: Vec<_> = values.iter().map(|(v, hot)| (*v, if *hot { t.accent } else { t.light })).collect();
                    let time = if self.lively && !fresh { Duration::from_millis(600) } else { Duration::ZERO };
                    c.set(&self.gfx, &v, least * k, time)?;
                }
                (Moving::Caret(c), _) => c.place(px(*at, k))?,
                _ => {}
            }
        }
        for m in self.movers.split_off(page.live.len().min(self.movers.len())) {
            self.moving.Children()?.Remove(&m.thing.visual()?)?;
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
    /// Light up a place, or none.
    pub fn light(&self, z: Option<&Zone>, m: Motion) -> Result<()> {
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
    fn scroll_to(&mut self, to: f32, on: Option<smoothly_motion::Spring>) -> Result<()> {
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
    pub fn rewind(&mut self) {
        self.scrolled = 0.0;
    }
}
