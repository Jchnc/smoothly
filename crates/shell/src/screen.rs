//! What is on one monitor: the islands, the pill with its card, and what springs out of them. It
//! turns the pages of the modules into glass and moves it; it decides nothing.
use crate::act::{Act, Panel};
use crate::modules::menu::Menu;
use crate::modules::{self, apps, jobs, notes, pill, switcher, Cx, Model};
use crate::place::{self, Bar, Plan, Room};
use crate::sheet::{px, Sheet};
use crate::ui::{Page, Zone};
use crate::win;
use smoothly_compose::glass::{fade, put, steer};
use smoothly_compose::{Backdrop, Blob, Form, Gfx, Glass, GlassStyle, Shape, Skin, Thumbs};
use smoothly_core::color::Color;
use smoothly_core::settings::{GlassKind, Island, Row};
use smoothly_core::{layout, rect, Rect};
use smoothly_motion::{Animated, Motion, Spring, Style};
use smoothly_platform::taskbar::{self, Strip};
use smoothly_platform::util::{hwnd, Monitor};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The pieces of glass on a screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Island(Island),
    /// Grown out of the pill.
    Card,
    Panel,
    Previews,
    Switcher,
    Menu,
}

/// What is to be seen besides the islands.
#[derive(Clone, Copy)]
pub struct View<'v> {
    pub m: &'v Model,
    pub motion: Motion,
    pub hot: Option<&'v Act>,
    pub panel: Option<Panel>,
    /// The app whose windows are shown.
    pub previews: Option<&'v str>,
    pub switcher: bool,
    pub menu: Option<&'v Menu>,
    /// The row there is meanwhile, the island by which it is being carried, and where the left end of its glass
    /// is. Not there: it is about to become one with what is under it.
    pub carried: Option<(&'v Row, Island, Option<f32>)>,
}

/// Something under the pointer, and where within its page that is.
#[derive(Clone, Debug)]
pub struct Hit {
    pub id: Id,
    pub zone: Zone,
}

/// How far the shadow of the glass reaches.
const SHADOW: f32 = 34.0;
/// Pictures of windows wait until the glass under them has all but arrived.
const NEARLY: Duration = Duration::from_millis(30);

struct Surface {
    glass: Glass,
    sheet: Sheet,
    /// In units of its own, which are `k` pixels.
    at: Rect,
    k: f32,
    /// What is on it goes along with it, instead of standing still.
    pinned: bool,
    /// What it came out of, and folds back into.
    seed: Rect,
}
impl Surface {
    /// `ax`: which point of its width stays put while it grows, from 0 at the left end to 1 at the right.
    fn new(s: &Stage, parent: &ContainerVisual, m: &Model, ax: f32) -> Result<Surface> {
        let glass = Glass::new(&s.gfx, s.overlay)?;
        glass.set_anchor(ax, 1.0)?;
        glass.style(&s.style, &s.skin)?;
        let sheet = Sheet::new(&s.gfx, &m.theme, s.k)?;
        glass.content.Children()?.InsertAtTop(&sheet.root)?;
        parent.Children()?.InsertAtTop(&glass.root)?;
        Ok(Surface { glass, sheet, at: Rect::default(), k: s.k, pinned: false, seed: Rect::default() })
    }
    /// Glide there, with everything on it.
    fn go(&mut self, k: f32, at: Rect, radius: f32, on: Option<Spring>) -> Result<()> {
        let to = px(at, k);
        if !self.pinned || (self.at.w, self.at.h, self.k) != (at.w, at.h, k) {
            self.glass.pin(&self.sheet.root, to.w, to.h)?;
            self.pinned = true;
        }
        (self.at, self.k) = (at, k);
        self.glass.move_to(Shape { rect: to, radius: radius * k }, on)
    }
    /// Take that shape. What is on it stands still in its place and is only uncovered.
    fn unfold(&mut self, k: f32, at: Rect, radius: f32, on: Option<Spring>) -> Result<()> {
        let to = px(at, k);
        if std::mem::take(&mut self.pinned) {
            self.sheet.root.StopAnimation(h!("Offset"))?;
        }
        put_at(&self.sheet.root, to)?;
        (self.at, self.k) = (at, k);
        self.glass.move_to(Shape { rect: to, radius: radius * k }, on)
    }
}

/// What all glass on a screen has in common.
struct Stage {
    gfx: Rc<Gfx>,
    k: f32,
    overlay: (f32, f32),
    style: GlassStyle,
    skin: Skin,
}

/// One island: what is painted on it, and where that is within its glass.
struct Isle {
    island: Island,
    sheet: Sheet,
    at: Rect,
    /// Its corner in pixels, on the way there.
    now: [Animated; 2],
}
/// The glass of one island or of several.
struct Plate {
    on: Vec<Island>,
    at: Rect,
    body: Body,
}
enum Body {
    Plain(Box<Glass>),
    /// With the pill it is glass of another kind: it changes its outline.
    Pill(Box<Pill>),
}
struct Pill {
    blob: Blob,
    card: Sheet,
    card_at: Rect,
    /// How far it still is from where it belongs, after the islands have moved.
    slide: Animated,
}
impl Plate {
    fn root(&self) -> &ContainerVisual {
        match &self.body {
            Body::Plain(g) => &g.root,
            Body::Pill(p) => &p.blob.root,
        }
    }
    fn content(&self) -> &ContainerVisual {
        match &self.body {
            Body::Plain(g) => &g.content,
            Body::Pill(p) => &p.blob.content,
        }
    }
    fn pill(&self) -> Option<&Pill> {
        match &self.body {
            Body::Pill(p) => Some(p),
            Body::Plain(_) => None,
        }
    }
    /// How far all of it is from where its parts believe to be.
    fn slide(&self, now: Instant) -> f32 {
        self.pill().map_or(0.0, |p| p.slide.value(now))
    }
    fn style(&self, style: &GlassStyle, skin: &Skin) -> Result<()> {
        match &self.body {
            Body::Plain(g) => g.style(style, skin),
            Body::Pill(p) => p.blob.style(style, skin),
        }
    }
    fn press(&self, down: bool, motion: Motion) -> Result<()> {
        let on = if down { motion.feedback() } else { motion.bounce() };
        match &self.body {
            Body::Plain(g) => g.press(down, on),
            Body::Pill(p) => p.blob.press(down, on),
        }
    }
    fn throb(&self, motion: Motion) -> Result<()> {
        match &self.body {
            Body::Plain(g) => g.throb(motion.bounce()),
            Body::Pill(p) => p.blob.throb(motion.bounce()),
        }
    }
}
/// Where glass begins that was part of other glass until now: with half of the gap that opens between them. Not there: it
/// was glass of its own before, or there was none.
fn cuts(old: &[Plate], bar: &Bar, gap: f32) -> Vec<Option<Rect>> {
    let was = |i: Island| old.iter().any(|p| p.on.contains(&i));
    let is = |i: Island| bar.plates.iter().any(|p| p.0.contains(&i));
    let wakes = was(Island::Rest) && !is(Island::Rest);
    let born = !old.is_empty() && !was(Island::Rest) && !was(Island::Bubble) && is(Island::Bubble);
    let torn = |a: &[Island], b: &[Island]| wakes || born && [(a, b), (b, a)].iter().any(|(a, b)| a.contains(&Island::Pill) && b.contains(&Island::Bubble));
    let side = |n: usize, other: Option<usize>| other.and_then(|o| bar.plates.get(o)).is_some_and(|o| torn(&bar.plates[n].0, &o.0));
    (0..bar.plates.len())
        .map(|n| {
            let (left, right) = (side(n, n.checked_sub(1)), side(n, Some(n + 1)));
            let at = bar.plates[n].1;
            let by = |on: bool| if on { gap / 2.0 } else { 0.0 };
            (left || right).then(|| rect(at.x - by(left), at.y, at.w + by(left) + by(right), at.h))
        })
        .collect()
}
/// The smallest box around all of these.
fn around(all: impl Iterator<Item = Rect>) -> Option<Rect> {
    all.reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        rect(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
    })
}

pub struct Screen {
    pub m: Monitor,
    /// How many pixels at the lower edge belong to somebody else.
    pub lift: i32,
    pub room: Room,
    k: f32,
    show: isize,
    pub input: isize,
    _target: DesktopWindowTarget,
    desk: ContainerVisual,
    bars: ContainerVisual,
    panels: ContainerVisual,
    stage: Stage,
    isles: Vec<Isle>,
    plates: Vec<Plate>,
    /// What was on islands that are gone, for as long as it takes to fade.
    ghosts: Vec<(ContainerVisual, Instant)>,
    haunt: ContainerVisual,
    /// What the bar told last while it rested.
    told: Option<u32>,
    /// Kept when they close, so the next time only what has changed is painted.
    kept: Vec<(Panel, Surface)>,
    panel: Option<Panel>,
    previews: Option<Surface>,
    switcher: Option<Surface>,
    menu: Option<Surface>,
    /// The island that lies above the others because it is being carried.
    carried: Option<Island>,
    /// What the glass was made with.
    dress: (Color, GlassKind),
    thumbs: Thumbs,
    thumbs_for: Vec<(isize, Rect)>,
    thumbs_radius: f32,
    show_h: i32,
    boxes: Vec<(i32, i32, i32, i32, i32)>,
    bounds: (i32, i32, i32, i32),
    strip: Option<Strip>,
    /// What makes a screen darker that cannot do so itself.
    veil: Option<isize>,
    gone: bool,
    /// How far the bar is below its place, in pixels, and whether it is hidden there.
    slide: Animated,
    tucked: bool,
    /// When nothing of it can be seen any more.
    sunk: Option<Instant>,
    /// Since when nobody has been near it.
    pub alone: Option<Instant>,
    fresh: bool,
    /// It is being made larger or smaller by a panel that keeps its own size meanwhile, or it would move away
    /// under the pointer.
    sizing: bool,
}

impl Screen {
    /// `lift` is how many pixels at the lower edge belong to somebody else.
    pub fn new(gfx: &Rc<Gfx>, model: &Model, m: &Monitor, lift: i32) -> Result<Screen> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, model, m, lift, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, model: &Model, m: &Monitor, lift: i32, show: isize, input: isize) -> Result<Screen> {
        let look = &model.settings.look;
        let k = m.scale * look.size;
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        target.SetRoot(&root)?;
        let (desk, bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let haunt = c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&desk)?;
        // It hangs on the lower edge of the window, which is no higher than it has to be.
        desk.SetRelativeOffsetAdjustment(Vector3 { X: 0.0, Y: 1.0, Z: 0.0 })?;
        desk.SetOffset(Vector3 { X: 0.0, Y: -(m.h as f32), Z: 0.0 })?;
        desk.Children()?.InsertAtTop(&bars)?;
        desk.Children()?.InsertAtTop(&haunt)?;
        desk.Children()?.InsertAtTop(&panels)?;
        let style = Self::style(gfx, look.glass, k)?;
        crate::drop::accept(input);
        Ok(Screen {
            m: m.clone(),
            lift,
            room: Room { w: m.w as f32 / k, h: (m.h - lift) as f32 / k, gap: model.settings.bar.gap },
            k,
            show,
            input,
            _target: target,
            desk,
            bars,
            panels,
            stage: Stage { gfx: gfx.clone(), k, overlay: (m.w as f32, m.h as f32), style, skin: crate::look::skin(&model.theme) },
            isles: vec![],
            plates: vec![],
            ghosts: vec![],
            haunt,
            told: None,
            kept: vec![],
            panel: None,
            previews: None,
            switcher: None,
            menu: None,
            carried: None,
            dress: (model.theme.glass, look.glass),
            thumbs: Thumbs::new(show),
            thumbs_for: vec![],
            thumbs_radius: 0.0,
            show_h: m.h,
            boxes: vec![],
            bounds: (0, 0, 1, 1),
            strip: None,
            veil: None,
            gone: true,
            slide: Animated::new(0.0),
            tucked: false,
            sunk: None,
            alone: None,
            fresh: true,
            sizing: false,
        })
    }

    fn style(gfx: &Rc<Gfx>, kind: GlassKind, k: f32) -> Result<GlassStyle> {
        let backdrop = if kind == GlassKind::Live { Backdrop::Live } else { Backdrop::Solid };
        GlassStyle::new(gfx, backdrop, k, 0.55, false)
    }
    /// Take on another look without starting over. Radius, accent and texts follow with the next update by themselves.
    pub fn restyle(&mut self, m: &Model) -> Result<()> {
        let dress = (m.theme.glass, m.settings.look.glass);
        if self.dress != dress {
            if self.dress.1 != dress.1 {
                self.stage.style = Self::style(&self.stage.gfx, dress.1, self.k)?;
            }
            self.dress = dress;
            self.stage.skin = crate::look::skin(&m.theme);
            self.clothe()?;
        }
        if self.room.gap != m.settings.bar.gap {
            self.room.gap = m.settings.bar.gap;
            if self.strip.is_some() {
                self.reserve(true);
            }
        }
        Ok(())
    }

    /// Give all glass the style there is now.
    fn clothe(&self) -> Result<()> {
        let (style, skin) = (&self.stage.style, &self.stage.skin);
        let all = self.kept.iter().map(|s| &s.1).chain(&self.previews).chain(&self.switcher).chain(&self.menu);
        all.into_iter().try_for_each(|s| s.glass.style(style, skin))?;
        self.plates.iter().try_for_each(|p| p.style(style, skin))
    }
    /// Make everything on it so large. It follows with the next update. `done`: it stays that way.
    pub fn resize(&mut self, m: &Model, done: bool) -> Result<()> {
        let k = self.m.scale * m.settings.look.size;
        self.sizing = !done;
        if self.k != k {
            self.k = k;
            self.stage.k = k;
            self.room = Room { w: self.m.w as f32 / k, h: (self.m.h - self.lift) as f32 / k, gap: self.room.gap };
            self.stage.style = Self::style(&self.stage.gfx, m.settings.look.glass, k)?;
            self.clothe()?;
            // All of it is somewhere else at once.
            self.fresh = true;
        }
        if done && self.strip.is_some() {
            self.reserve(true);
        }
        Ok(())
    }
    /// Paint all of it again with the next update: other words, or another font.
    pub fn stale(&mut self) {
        self.isles.iter_mut().for_each(|i| i.sheet.stale());
        self.plates.iter_mut().for_each(|p| {
            if let Body::Pill(p) = &mut p.body {
                p.card.stale();
            }
        });
        let all = self.kept.iter_mut().map(|s| &mut s.1).chain(&mut self.previews).chain(&mut self.switcher).chain(&mut self.menu);
        all.for_each(|s| s.sheet.stale());
        self.fresh = true;
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, on: bool) {
        if !on {
            self.strip = None;
            return;
        }
        let height = (self.room.h - self.bar_top() + self.room.gap) * self.k;
        let strip = self.strip.get_or_insert_with(|| Strip::new(self.show, win::STRIP));
        strip.set(&self.m, false, height.round() as i32);
    }
    /// Explorer has worked out anew what windows may use. It forgets us at times.
    pub fn reserve_again(&mut self) {
        let height = ((self.room.h - self.bar_top() + self.room.gap) * self.k).round() as i32;
        if self.strip.is_some() && taskbar::work_area(self.m.id).is_some_and(|w| taskbar::strip_uncovered(w, &self.m, false, height)) {
            self.reserve(true);
        }
    }
    fn bar_top(&self) -> f32 {
        self.room.h - self.room.gap - smoothly_core::theme::BAR
    }

    /// Step aside for something in full screen, or come back.
    pub fn vanish(&mut self, on: bool) {
        if self.gone == on {
            return;
        }
        self.gone = on;
        for h in [self.show, self.input] {
            win::visible(h, !on);
            if !on {
                win::raise(h);
            }
        }
        self.veil.iter().for_each(|v| win::raise(*v));
    }
    /// Slide the bar over the edge of the screen, or back to its place. What is open stays.
    pub fn tuck(&mut self, on: bool, motion: Motion) -> Result<()> {
        if self.tucked == on {
            return Ok(());
        }
        let now = Instant::now();
        (self.tucked, self.alone) = (on, None);
        let down = ((self.room.h - self.bar_top() + SHADOW) * self.k).round() + self.lift as f32;
        let (to, spring, time) = if on { (down, motion.sink(), motion.sinking()) } else { (0.0, motion.emerge(0.0), motion.content_in()) };
        self.sunk = on.then(|| now + time);
        if !on {
            self.raise();
            self.bars.SetIsVisible(true)?;
        }
        steer(&self.bars, h!("Offset.Y"), &mut self.slide, to, spring, now)?;
        fade(&self.bars, None, if on { 0.0 } else { 1.0 }, time, Duration::ZERO)?;
        // Clicks go to what is behind it now.
        self.boxes.clear();
        self.boxes.push((0, 0, 0, 0, -1));
        Ok(())
    }
    pub fn tucked(&self) -> bool {
        self.tucked
    }
    /// Whether a point of the desktop is near the bar, or would be if it were `far` units closer.
    pub fn near(&self, (x, y): (i32, i32), reach: f32, far: f32) -> bool {
        let m = &self.m;
        let here = x >= m.x && y >= m.y && x < m.x + m.w && y < m.y + m.h;
        let bar = around(self.plates.iter().map(|p| p.at));
        here && bar.is_some_and(|b| place::near(b, self.tucked.then_some(self.room.h - reach), self.point(x, y), far))
    }
    /// Let only so much light through, from 0 to 1.
    pub fn veil(&mut self, light: f32) {
        if light > 0.995 {
            self.veil.take().into_iter().for_each(win::destroy);
            return;
        }
        if self.veil.is_none() {
            self.veil = win::veil(self.m.x, self.m.y, self.m.w, self.m.h).ok();
            self.veil.iter().for_each(|v| {
                win::thin(*v, light);
                win::visible(*v, true);
                win::raise(*v);
            });
        }
        self.veil.iter().for_each(|v| win::thin(*v, light));
    }
    pub fn gone(&self) -> bool {
        self.gone
    }
    pub fn raise(&self) {
        if !self.gone {
            win::raise(self.show);
            win::raise(self.input);
            self.veil.iter().for_each(|v| win::raise(*v));
        }
    }

    /// Show what there is to see now.
    pub fn update(&mut self, v: View) -> Result<()> {
        let gfx = self.stage.gfx.clone();
        let cx = Cx { m: v.m, fonts: &gfx.shared, hot: v.hot, screen: self.m.id, room: self.room.w, tall: self.room.h };
        let own = v.m.settings.row(&self.m.name, self.m.primary);
        let mut bar = place::bar(cx, self.room, v.carried.map_or(&own, |c| c.0));
        if let Some((_, i, Some(x))) = v.carried {
            bar.carry(i, x);
        }
        self.carried = v.carried.map(|c| c.1);
        let motion = if self.fresh { Motion { reduced: true, ..v.motion } } else { v.motion };
        if v.panel.is_some() || v.previews.is_some() || v.switcher || v.menu.is_some() || notes::card(cx).is_some() {
            self.grow_window();
        }
        self.bar(cx, &bar, motion, v.motion)?;
        self.card(cx, motion)?;
        self.panel(cx, &bar, v.panel, v.motion)?;
        self.previews(cx, &bar, v.previews, v.motion)?;
        self.switcher(cx, v.switcher, v.motion)?;
        self.menu(cx, &bar, v.menu, v.motion)?;
        self.input_boxes(cx);
        self.fresh = false;
        Ok(())
    }
    /// Paint a panel before anybody asks for it.
    pub fn prepare(&mut self, m: &Model, p: Panel) -> Result<()> {
        if self.kept.iter().any(|k| k.0 == p) {
            return Ok(());
        }
        let gfx = self.stage.gfx.clone();
        let page = modules::panel(Cx { m, fonts: &gfx.shared, hot: None, screen: self.m.id, room: self.room.w, tall: self.room.h }, p);
        let mut s = Surface::new(&self.stage, &self.panels, m, 0.5)?;
        s.sheet.update(&page, &m.theme, self.k)?;
        self.kept.push((p, s));
        Ok(())
    }

    /// `motion` is how the islands get to their places, `lively` how what is on them moves.
    fn bar(&mut self, cx: Cx, bar: &Bar, motion: Motion, lively: Motion) -> Result<()> {
        let (t, k, now) = (cx.t(), self.k, Instant::now());
        let kids = self.bars.Children()?;
        // Where everything can be seen right now, whatever glass it is on.
        let seen: Vec<(Island, Rect)> = self
            .isles
            .iter()
            .map(|i| {
                let slide = self.plates.iter().find(|p| p.on.contains(&i.island)).map_or(0.0, |p| p.slide(now));
                (i.island, rect(i.now[0].value(now) + slide, i.now[1].value(now), i.at.w * k, i.at.h * k))
            })
            .collect();
        for i in self.isles.extract_if(.., |i| bar.find(i.island).is_none()) {
            let root = i.sheet.root;
            root.Parent()?.Children()?.Remove(&root)?;
            let time = motion.content_out();
            // It fades where it was, whatever becomes of the glass under it.
            if let Some((_, at)) = seen.iter().find(|s| s.0 == i.island).filter(|_| !time.is_zero() && !motion.reduced) {
                self.haunt.Children()?.InsertAtTop(&root)?;
                put(&root, h!("Offset.X"), at.x)?;
                put(&root, h!("Offset.Y"), at.y)?;
                fade(&root, None, 0.0, time, Duration::ZERO)?;
                self.ghosts.push((root, now + time));
            }
        }
        let mut old = std::mem::take(&mut self.plates);
        let cuts = cuts(&old, bar, self.room.gap);
        let burst = old.iter().any(|p| p.on.contains(&Island::Bubble)) && bar.find(Island::Bubble).is_none();
        for ((on, at), cut) in bar.plates.iter().zip(cuts) {
            let pill = on.contains(&Island::Pill);
            let known = old.iter().position(|p| p.pill().is_some() == pill && p.on.iter().any(|i| on.contains(i)));
            let last = known.and_then(|n| old[n].pill()).map(|p| p.blob.form().pill);
            let mut plate = match known {
                Some(n) => old.remove(n),
                None => {
                    let body = if pill { Body::Pill(Box::new(self.blob(on, *at, bar, cx)?)) } else { Body::Plain(Box::new(self.plain()?)) };
                    let p = Plate { on: vec![], at: *at, body };
                    p.style(&self.stage.style, &self.stage.skin)?;
                    kids.InsertAtTop(p.root())?;
                    p
                }
            };
            let others = plate.on != *on;
            let grown = known.is_some() && on.len() > plate.on.len();
            let was = plate.on.len();
            // Glass that has just been divided, or made one of two, begins as large as what is on it.
            let burst = burst && pill;
            let all = seen.iter().filter(|s| on.contains(&s.0) || burst && s.0 == Island::Bubble);
            let cut = cut.map(|c| px(c, k)).filter(|_| !motion.reduced);
            let from = cut.or(around(all.map(|s| s.1)).filter(|_| others || burst));
            let grown = grown || burst;
            let carried = self.carried.is_some_and(|c| on.contains(&c));
            let pace = (if carried { motion.feedback() } else { motion.follow() }).filter(|_| known.is_some() || from.is_some());
            let form = pill.then(|| self.form(bar, *at, cx, last));
            let mut shift = 0.0;
            match &mut plate.body {
                Body::Plain(g) => {
                    let radius = t.r.island.min(at.w / 2.0) * k;
                    if let Some(from) = from {
                        g.move_to(Shape { rect: from, radius }, None)?;
                    }
                    g.move_to(Shape { rect: px(*at, k), radius }, pace)?;
                    if known.is_none() {
                        // What was there before does not come into being, it only gets glass of its own.
                        if from.is_some() {
                            g.show()?;
                        } else {
                            g.fade_in(motion.popover())?;
                        }
                    }
                }
                Body::Pill(p) => {
                    let Some(form) = form else { continue };
                    // The outline is made for its new place, and all of it glides there like the islands around it.
                    let last = p.blob.form();
                    let slide = p.slide.value(now) + last.pill.x - form.pill.x;
                    shift = slide;
                    let start = match from {
                        Some(f) => rect(f.x - slide, form.bar.y, f.w, form.bar.h),
                        None => last.bar.offset(form.pill.x - last.pill.x, form.bar.y - last.bar.y),
                    };
                    p.blob.reform(form, pace.map(|s| (Form { bar: start, ..form }, s)))?;
                    if last.pill.x != form.pill.x {
                        p.slide.set(slide);
                        steer(&p.blob.root, h!("Offset.X"), &mut p.slide, 0.0, pace, now)?;
                    }
                }
            }
            let content = plate.content().Children()?;
            for (island, at, page) in bar.islands.iter().filter(|b| on.contains(&b.0)) {
                let to = px(*at, k);
                let mut fresh = false;
                let n = match self.isles.iter().position(|i| i.island == *island) {
                    Some(n) => n,
                    None => {
                        let sheet = Sheet::new(&self.stage.gfx, t, k)?;
                        let now = [Animated::new(to.x), Animated::new(to.y)];
                        put_at(&sheet.root, to)?;
                        self.isles.push(Isle { island: *island, sheet, at: *at, now });
                        fresh = true;
                        self.isles.len() - 1
                    }
                };
                let isle = &mut self.isles[n];
                isle.sheet.motion = lively;
                isle.sheet.reach = if cx.m.settings.cover.on { cx.m.settings.cover.reach } else { 0.0 };
                isle.sheet.settled = self.fresh;
                if *island == Island::Pill {
                    isle.sheet.update(&pill::page(cx, at.w), t, k)?;
                } else {
                    isle.sheet.update(page, t, k)?;
                }
                if fresh || !plate.on.contains(island) {
                    // It comes from other glass, or from nowhere.
                    if let Ok(p) = isle.sheet.root.Parent() {
                        p.Children()?.Remove(&isle.sheet.root)?;
                    }
                    content.InsertAtTop(&isle.sheet.root)?;
                    if (known.is_some() || cut.is_some()) && !seen.iter().any(|s| s.0 == *island) {
                        fade(&isle.sheet.root, Some(0.0), 1.0, motion.popover(), Duration::ZERO)?;
                    }
                }
                // In glass that slides as a whole it only has to go the rest of the way.
                if let Some((_, s)) = seen.iter().find(|s| s.0 == *island).filter(|_| pill || others) {
                    let x = s.x - shift;
                    if (x - isle.now[0].value(now)).abs() > 0.01 {
                        isle.now[0].set(x);
                    }
                }
                for (n, (name, to)) in [(h!("Offset.X"), to.x), (h!("Offset.Y"), to.y)].into_iter().enumerate() {
                    if others || isle.now[n].target() != to || pill {
                        let pace = pace.filter(|_| !(pill && n == 1));
                        steer(&isle.sheet.root, name, &mut isle.now[n], to, pace, now)?;
                    }
                }
                if *island == Island::Rest && self.told != cx.m.rest.notice {
                    self.told = cx.m.rest.notice;
                    isle.sheet.enter()?;
                }
                isle.at = *at;
            }
            (plate.on, plate.at) = (on.clone(), *at);
            if grown && was > 0 && !motion.reduced {
                plate.throb(motion)?;
            }
            self.plates.push(plate);
        }
        // Their islands have gone, or are on other glass by now.
        for p in old {
            kids.Remove(p.root())?;
        }
        Ok(())
    }
    /// What can be heard now, from the deep to the high.
    pub fn beat(&self, deep: f32) {
        if !self.gone {
            let _ = self.isles.iter().try_for_each(|i| i.sheet.beat(deep));
        }
    }
    fn plain(&self) -> Result<Glass> {
        let glass = Glass::new(&self.stage.gfx, self.stage.overlay)?;
        glass.set_anchor(0.0, 1.0)?;
        Ok(glass)
    }
    fn blob(&self, on: &[Island], at: Rect, bar: &Bar, cx: Cx) -> Result<Pill> {
        debug_assert!(on.contains(&Island::Pill));
        let blob = Blob::new(&self.stage.gfx, self.stage.overlay, self.form(bar, at, cx, None))?;
        let card = Sheet::new(&self.stage.gfx, cx.t(), self.k)?;
        blob.content.Children()?.InsertAtBottom(&card.root)?;
        card.root.SetOpacity(0.0)?;
        Ok(Pill { blob, card, card_at: Rect::default(), slide: Animated::new(0.0) })
    }
    /// The shape of the glass with the pill.
    /// `last` is where the pill was, in pixels.
    fn form(&self, bar: &Bar, plate: Rect, cx: Cx, last: Option<Rect>) -> Form {
        let k = self.k;
        // While it rests nothing grows out of it. It is remembered where that was, so nothing has to move for it.
        let pill = bar.find(Island::Pill).unwrap_or_else(|| {
            let w = plate.w.min(pill::WIDTH);
            let x = last.map_or(plate.cx() - w / 2.0, |l| l.x / k);
            rect(x.clamp(plate.x, plate.right() - w), plate.y, w, plate.h)
        });
        let f = place::form(pill, plate, self.room.gap, cx.t());
        Form { pill: px(f.pill, k), bar: px(f.bar, k), wide: (f.wide * k).round(), gap: (f.gap * k).round(), pill_radius: f.pill_radius * k, card_radius: f.card_radius * k }
    }
    /// The notifications that grow out of the pill.
    fn card(&mut self, cx: Cx, motion: Motion) -> Result<()> {
        let (t, k) = (cx.t(), self.k);
        let at = self.at(Id::Island(Island::Pill));
        let gap = self.room.gap;
        let Some(p) = self.plates.iter_mut().find_map(|p| match &mut p.body {
            Body::Pill(p) => Some(p),
            Body::Plain(_) => None,
        }) else {
            return Ok(());
        };
        let page = notes::card(cx).filter(|_| at.is_some());
        let at = at.unwrap_or_default();
        let open = p.blob.open();
        // The outline is worked out for a lively pace; calm is a little slower.
        let pace = (!motion.reduced).then_some(match (motion.style, motion.speed) {
            (Style::Calm, _) => 1.15,
            (_, smoothly_motion::Speed::Snappy) => 0.85,
            (_, smoothly_motion::Speed::Relaxed) => 1.3,
            _ => 1.0,
        });
        match page {
            Some(page) => {
                p.card.motion = motion;
                p.card.update(&page, t, k)?;
                let r = rect(at.cx() - page.w / 2.0, at.y - gap - page.h, page.w, page.h);
                p.card_at = r;
                put_at(&p.card.root, px(r, k))?;
                p.blob.grow((page.h * k).round(), pace, k)?;
                if !open {
                    fade(&p.card.root, None, 1.0, motion.content_in(), motion.content_out())?;
                }
            }
            None if open => {
                fade(&p.card.root, None, 0.0, motion.content_out(), Duration::ZERO)?;
                p.blob.grow(0.0, pace, k)?;
            }
            None => {}
        }
        Ok(())
    }

    /// The shape a panel comes out of and goes back into: that of its island, right above it.
    fn seed(&self, bar: &Bar, home: Island, at: Rect) -> Rect {
        let i = bar.find(home).unwrap_or(rect(at.cx() - 60.0, 0.0, 120.0, 0.0));
        let w = i.w.min(at.w);
        rect((i.cx() - w / 2.0).clamp(at.x, at.right() - w), at.bottom() - i.h.max(48.0), w, i.h.max(48.0))
    }
    fn panel(&mut self, cx: Cx, bar: &Bar, to: Option<Panel>, motion: Motion) -> Result<()> {
        let (t, k) = (cx.t(), self.k);
        if let Some(old) = self.panel.filter(|o| Some(*o) != to) {
            if let Some(n) = self.kept.iter().position(|s| s.0 == old) {
                let s = &self.kept[n].1;
                let seed = self.seed(bar, modules::home(cx.m, old), self.scaled(s));
                s.glass.move_to(Shape { rect: px(seed, k), radius: t.r.island * k }, motion.retreat())?;
                s.glass.fade_out(motion.popover())?;
            }
        }
        let opens = self.panel != to;
        self.panel = to;
        let Some(p) = to else { return Ok(()) };
        self.prepare(cx.m, p)?;
        let page = modules::panel(cx, p);
        let home = modules::home(cx.m, p);
        if let (true, false, Some((_, s))) = (self.sizing, opens, self.kept.iter_mut().find(|s| s.0 == p)) {
            // The bar grows or shrinks, and it only makes way for that.
            let own = s.k;
            s.sheet.motion = motion;
            s.sheet.update(&page, t, own)?;
            let bottom = (bar.y - self.room.gap) * k / own;
            return s.unfold(own, rect(s.at.x, bottom - page.h, page.w, page.h), t.r.panel, None);
        }
        let at = place::panel(bar, self.room, home, (page.w, page.h));
        let seed = self.seed(bar, home, at);
        let Some((_, s)) = self.kept.iter_mut().find(|s| s.0 == p) else { return Ok(()) };
        s.sheet.motion = motion;
        if opens {
            s.sheet.rewind();
            s.sheet.light(None, motion)?;
        }
        s.sheet.update(&page, t, k)?;
        if opens {
            s.sheet.enter()?;
            let kids = self.panels.Children()?;
            kids.Remove(&s.glass.root)?;
            kids.InsertAtTop(&s.glass.root)?;
            if !s.glass.leaving() {
                s.glass.move_to(Shape { rect: px(seed, k), radius: t.r.island * k }, None)?;
            }
            s.glass.fade_in(motion.content_out())?;
        }
        s.unfold(k, at, t.r.panel, motion.panel())
    }

    /// Glass that comes for a moment, out of what it belongs to: that is the second place.
    fn floating(stage: &Stage, parent: &ContainerVisual, slot: &mut Option<Surface>, cx: Cx, made: Option<(Page, Rect, Rect)>, radius: f32, motion: Motion) -> Result<Vec<(isize, Rect)>> {
        let small = cx.t().r.island;
        let Some((page, at, seed)) = made else {
            if let Some(s) = slot.as_ref().filter(|s| s.glass.visible()) {
                s.glass.move_to(Shape { rect: px(s.seed, s.k), radius: small * s.k }, motion.retreat())?;
                s.glass.fade_out(motion.popover())?;
            }
            return Ok(vec![]);
        };
        if slot.is_none() {
            *slot = Some(Surface::new(stage, parent, cx.m, 0.5)?);
        }
        let Some(s) = slot else { return Ok(vec![]) };
        s.sheet.motion = motion;
        s.sheet.update(&page, cx.t(), stage.k)?;
        let there = s.glass.visible();
        s.seed = seed;
        if there {
            s.go(stage.k, at, radius, motion.follow())?;
        } else {
            s.sheet.light(None, motion)?;
            s.sheet.enter()?;
            if !s.glass.leaving() {
                s.glass.move_to(Shape { rect: px(seed, stage.k), radius: small * stage.k }, None)?;
            }
            s.glass.fade_in(motion.content_out())?;
            s.unfold(stage.k, at, radius, motion.panel())?;
        }
        Ok(page.thumbs.iter().map(|(h, r)| (*h, px(r.offset(at.x, at.y), stage.k))).collect())
    }
    fn previews(&mut self, cx: Cx, bar: &Bar, app: Option<&str>, motion: Motion) -> Result<()> {
        let all = app.filter(|a| *a == jobs::ALL).and_then(|_| bar.find(Island::Bubble)).map(|b| {
            let page = jobs::card(cx);
            let at = place::above(bar, self.room, b.cx(), (page.w, page.h));
            (page, at, place::bud(at, b.cx(), b.w))
        });
        let of = app.and_then(|a| Some((a, bar.find(Island::Apps)?, apps::places(cx).into_iter().find(|p| p.0.id == a)?.1)));
        let made = of.filter(|(a, ..)| !cx.m.apps.windows_of(a).is_empty()).map(|(a, island, button)| {
            let page = apps::previews(cx, a, self.room.w - 2.0 * self.room.gap);
            let x = island.x + button.cx();
            let at = place::above(bar, self.room, x, (page.w, page.h));
            (page, at, place::bud(at, x, button.w))
        });
        let list = Self::floating(&self.stage, &self.panels, &mut self.previews, cx, all.or(made), cx.t().r.panel, motion)?;
        self.pictures(list, cx);
        Ok(())
    }
    fn switcher(&mut self, cx: Cx, open: bool, motion: Motion) -> Result<()> {
        let made = open.then(|| {
            let page = switcher::page(cx, self.room.w, self.room.h);
            let at = rect(((self.room.w - page.w) / 2.0).round(), ((self.room.h - page.h) / 2.0).round(), page.w, page.h);
            // It belongs to nothing on the screen, so it opens from its own middle.
            let seed = at.center(at.w * 0.6, at.h * 0.6);
            (page, at, seed)
        });
        let list = Self::floating(&self.stage, &self.panels, &mut self.switcher, cx, made, cx.t().r.panel, motion)?;
        if open {
            self.pictures(list, cx);
        }
        Ok(())
    }
    fn menu(&mut self, cx: Cx, bar: &Bar, menu: Option<&Menu>, motion: Motion) -> Result<()> {
        if menu.is_some() && self.menu.is_none() {
            // It can lie on a panel, whose words must not shine through.
            let s = Surface::new(&self.stage, &self.panels, cx.m, 0.5)?;
            s.glass.over()?;
            s.glass.style(&self.stage.style, &self.stage.skin)?;
            self.menu = Some(s);
        }
        if let Some(s) = self.menu.as_ref().filter(|s| menu.is_some() && !s.glass.visible()) {
            let kids = self.panels.Children()?;
            kids.Remove(&s.glass.root)?;
            kids.InsertAtTop(&s.glass.root)?;
        }
        let made = menu.map(|m| {
            let page = modules::menu::page(cx, &m.of);
            let at = place::menu(bar, self.room, m, (page.w, page.h));
            (page, at, place::bud(at, m.x, smoothly_core::theme::BAR))
        });
        Self::floating(&self.stage, &self.panels, &mut self.menu, cx, made, cx.t().r.island, motion)?;
        Ok(())
    }
    fn pictures(&mut self, list: Vec<(isize, Rect)>, cx: Cx) {
        self.thumbs_radius = cx.t().r.inner * self.k;
        if self.thumbs_for != list {
            // Those that go do so before the glass under them.
            if list.is_empty() || !self.thumbs.any(&list) {
                self.thumbs.clear();
            }
            self.thumbs_for = list;
        }
    }

    /// Where that glass is in the units of the screen.
    fn scaled(&self, s: &Surface) -> Rect {
        let q = s.k / self.k;
        rect(s.at.x * q, s.at.y * q, s.at.w * q, s.at.h * q)
    }
    /// Where it takes clicks.
    fn input_boxes(&mut self, cx: Cx) {
        let (t, k) = (cx.t(), self.k);
        let sized = |r: Rect, q: f32, k: f32| {
            let r = px(r, k);
            (r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (q * k) as i32)
        };
        let one = |r: Rect, q: f32| sized(r, q, k);
        let mut v: Vec<_> = self.plates.iter().filter(|_| !self.tucked).map(|p| one(p.at, t.r.island.min(p.at.w / 2.0))).collect();
        if let (Some(p), Some(at), false) = (self.the_pill(), self.at(Id::Island(Island::Pill)), self.tucked) {
            if p.blob.open() {
                v.push(one(p.card_at, t.r.panel));
                // The way from one to the other belongs to it too.
                v.push(one(rect(at.x, p.card_at.bottom() - 1.0, at.w, self.room.gap + 2.0), 0.0));
            }
        }
        if let Some((_, s)) = self.panel.and_then(|p| self.kept.iter().find(|s| s.0 == p)) {
            v.push(sized(s.at, t.r.panel, s.k));
        }
        for s in [&self.previews, &self.switcher].into_iter().flatten().filter(|s| s.glass.visible()) {
            v.push(sized(s.at, t.r.panel, s.k));
        }
        if let Some(s) = self.menu.as_ref().filter(|s| s.glass.visible()) {
            v.push(sized(s.at, t.r.island, s.k));
        }
        if v == self.boxes {
            return;
        }
        let b = layout::input_bounds(&v, self.m.w, self.m.h);
        if b != self.bounds {
            self.bounds = b;
            win::place(self.input, self.m.x + b.0, self.m.y + b.1, b.2, b.3);
        }
        win::region(self.input, (b.0, b.1), &v);
        self.boxes = v;
    }

    fn the_pill(&self) -> Option<&Pill> {
        self.plates.iter().find_map(|p| p.pill())
    }
    /// Everything there is to click: where it is in units of the screen, and how many of those its own units are.
    fn sheets(&self) -> impl Iterator<Item = (Id, Rect, &Sheet, f32)> {
        let top = [(Id::Menu, &self.menu), (Id::Switcher, &self.switcher), (Id::Previews, &self.previews)]
            .into_iter()
            .filter_map(|(i, s)| s.as_ref().filter(|s| s.glass.visible()).map(|s| (i, self.scaled(s), &s.sheet, s.k / self.k)));
        let panel = self.panel.and_then(|p| self.kept.iter().find(|s| s.0 == p)).map(|(_, s)| (Id::Panel, self.scaled(s), &s.sheet, s.k / self.k));
        let card = self.the_pill().filter(|p| p.blob.open()).map(|p| (Id::Card, p.card_at, &p.card, 1.0));
        top.chain(panel).chain(card).chain(self.isles.iter().map(|i| (Id::Island(i.island), i.at, &i.sheet, 1.0)))
    }
    fn sheet_mut(&mut self, id: Id) -> Option<&mut Sheet> {
        match id {
            Id::Menu => self.menu.as_mut().map(|s| &mut s.sheet),
            Id::Switcher => self.switcher.as_mut().map(|s| &mut s.sheet),
            Id::Previews => self.previews.as_mut().map(|s| &mut s.sheet),
            Id::Panel => self.panel.and_then(|p| self.kept.iter_mut().find(|s| s.0 == p)).map(|s| &mut s.1.sheet),
            Id::Card => self.plates.iter_mut().find_map(|p| match &mut p.body {
                Body::Pill(p) => Some(&mut p.card),
                Body::Plain(_) => None,
            }),
            Id::Island(i) => self.isles.iter_mut().find(|s| s.island == i).map(|s| &mut s.sheet),
        }
    }
    /// Lay the glass with an island above the others.
    pub fn lift(&self, i: Island) -> Result<()> {
        if let Some(p) = self.plates.iter().find(|p| p.on.contains(&i)) {
            let kids = self.bars.Children()?;
            kids.Remove(p.root())?;
            kids.InsertAtTop(p.root())?;
        }
        Ok(())
    }
    /// Where the glass with an island is, and all that is on it.
    pub fn plate(&self, i: Island) -> Option<(&[Island], Rect)> {
        self.plates.iter().find(|p| p.on.contains(&i)).map(|p| (p.on.as_slice(), p.at))
    }
    /// Everything on the bar, from left to right.
    pub fn plan(&self) -> Plan {
        let mut p = Plan { islands: self.isles.iter().map(|i| (i.island, i.at)).collect(), plates: self.plates.iter().map(|p| (p.on.clone(), p.at)).collect() };
        p.islands.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        p.plates.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        p
    }
    /// Let the icon of an app hop on the bar.
    pub fn hop(&mut self, act: &Act) -> Result<()> {
        self.isles.iter_mut().try_for_each(|i| i.sheet.hop(act))
    }
    /// A point of the desktop in units of this screen.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        ((x - self.m.x) as f32 / self.k, (y - self.m.y) as f32 / self.k)
    }
    /// The glass at a point of the desktop.
    pub fn over(&self, x: i32, y: i32) -> Option<Id> {
        let (x, y) = self.point(x, y);
        self.sheets().find(|s| s.1.contains(x, y)).map(|s| s.0)
    }
    /// What can be clicked at a point of the desktop.
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let (x, y) = self.point(x, y);
        let (id, at, s, q) = self.sheets().find(|s| s.1.contains(x, y))?;
        s.hit((x - at.x) / q, (y - at.y) / q).map(|zone| Hit { id, zone })
    }
    /// How far along a place a point is, from 0 at its left end to 1 at its right.
    pub fn share(&self, id: Id, act: &Act, x: i32) -> Option<f32> {
        let (_, at, s, q) = self.sheets().find(|s| s.0 == id)?;
        let z = s.find(act)?;
        let bar = z.at.inset(z.margin, 0.0);
        Some((((self.point(x, 0).0 - at.x) / q - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0))
    }
    /// All places of what is open, for the keyboard.
    pub fn zones(&self, id: Id) -> Vec<Zone> {
        self.sheets().find(|s| s.0 == id).map(|s| s.2.zones()).unwrap_or_default()
    }
    /// Where a menu for that place goes: its middle and its lower edge.
    pub fn menu_at(&self, id: Id, z: Option<&Zone>, x: i32, y: i32) -> (f32, f32) {
        let (x, y) = self.point(x, y);
        let above = self.bar_top() - self.room.gap;
        match (id, z) {
            (Id::Island(_), Some(z)) => (self.at(id).map_or(x, |a| a.x + z.at.cx()), above),
            (Id::Island(_), None) => (x, above),
            _ => (x, y.min(above)),
        }
    }
    /// Where something is on the desktop, in pixels.
    pub fn place(&self, id: Id, z: &Zone) -> Option<Rect> {
        let (_, at, _, q) = self.sheets().find(|s| s.0 == id)?;
        let k = self.k * q;
        Some(px(z.at.offset(at.x / q, at.y / q), k).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Light up the place under the pointer, and nothing else.
    pub fn light(&self, on: Option<&Hit>, motion: Motion) -> Result<()> {
        self.sheets().try_for_each(|(id, _, s, _)| s.light(on.filter(|h| h.id == id).map(|h| &h.zone), motion))
    }
    pub fn press(&self, id: Id, down: bool, motion: Motion) -> Result<()> {
        if let Id::Island(i) = id {
            if let Some(p) = self.plates.iter().find(|p| p.on.contains(&i)) {
                p.press(down, motion)?;
            }
        }
        self.sheets().find(|s| s.0 == id).map_or(Ok(()), |s| s.2.press(down, motion))
    }
    /// Turn the wheel at a point. Returns whether something scrolls there.
    pub fn scroll(&mut self, x: i32, y: i32, wheel: win::Wheel, motion: Motion) -> bool {
        let (x, y) = self.point(x, y);
        let Some((id, at)) = self.sheets().find(|s| s.1.contains(x, y)).filter(|s| s.2.scrolls_at((x - s.1.x) / s.3, (y - s.1.y) / s.3)).map(|s| (s.0, s.1)) else { return false };
        let by = wheel.distance(win::wheel_lines(), at.h * 0.8);
        self.sheet_mut(id).is_some_and(|s| s.scroll(by, motion).is_ok())
    }
    /// Move the list in it by nearly all that is seen of it.
    pub fn page(&mut self, id: Id, down: bool, motion: Motion) {
        if let Some(s) = self.sheet_mut(id) {
            let by = s.window_height() * 0.9;
            let _ = s.scroll(if down { by } else { -by }, motion);
        }
    }

    /// All of its height, before something opens.
    fn grow_window(&mut self) {
        self.set_height(self.m.h);
    }
    fn set_height(&mut self, h: i32) {
        if self.show_h != h {
            self.show_h = h;
            win::place(self.show, self.m.x, self.m.y + self.m.h - h, self.m.w, h);
        }
    }
    /// Finish what was on its way. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Instant| next = Some(next.map_or(t, |n| n.min(t)));
        for (root, _) in self.ghosts.extract_if(.., |g| g.1 <= now) {
            let _ = self.haunt.Children().and_then(|c| c.Remove(&root));
        }
        self.ghosts.iter().for_each(|g| soon(g.1));
        match self.sunk {
            Some(t) if t <= now => {
                self.sunk = None;
                let _ = self.bars.SetIsVisible(false);
            }
            Some(t) => soon(t),
            None => {}
        }
        let all = self.kept.iter().map(|s| &s.1).chain(&self.previews).chain(&self.switcher).chain(&self.menu);
        for s in all {
            if let Ok(Some(t)) = s.glass.tick(now) {
                soon(t);
            }
        }
        if self.thumbs_for.is_empty() {
            self.thumbs.clear();
        } else if !self.thumbs.shows(&self.thumbs_for) {
            let left = [&self.previews, &self.switcher].into_iter().flatten().filter(|s| s.glass.visible()).map(|s| s.glass.left(now)).max().unwrap_or_default();
            if left <= NEARLY {
                self.thumbs.show(&self.thumbs_for, self.thumbs_radius);
            } else {
                soon(now + left - NEARLY);
            }
        }
        // At rest the window is only as high as the bar and its shadow. A large one costs the compositor something
        // whenever anything behind it changes.
        let open = self.panel.is_some() || [&self.previews, &self.switcher, &self.menu].into_iter().flatten().any(|s| s.glass.visible());
        let moving = self.kept.iter().map(|s| &s.1).chain(&self.previews).chain(&self.switcher).chain(&self.menu).any(|s| s.glass.leaving());
        let blob = self.the_pill().is_some_and(|p| p.blob.open());
        let sinking = self.the_pill().is_some_and(|p| !p.blob.settled());
        if !open && !blob && self.show_h == self.m.h {
            if moving || sinking {
                soon(now + Duration::from_millis(60));
            } else {
                self.set_height((self.m.h as f32 - (self.bar_top() - SHADOW) * self.k).ceil() as i32);
            }
        }
        next
    }
    /// Where the window that takes clicks begins on the desktop.
    pub fn input_origin(&self) -> (i32, i32) {
        (self.m.x + self.bounds.0, self.m.y + self.bounds.1)
    }
    /// How many parts were painted in all, for measuring.
    pub fn painted(&self) -> u64 {
        self.sheets().map(|s| s.2.painted).sum()
    }
    /// The windows Windows itself draws have to be asked for anew after the graphics were reset.
    pub fn recover(&mut self) {
        self.thumbs.recover();
    }
    pub fn at(&self, id: Id) -> Option<Rect> {
        self.sheets().find(|s| s.0 == id).map(|s| s.1)
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        self.thumbs.clear();
        let _ = self.desk.SetIsVisible(false);
        crate::drop::refuse(self.input);
        self.veil.take().into_iter().for_each(win::destroy);
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

fn put_at(v: &ContainerVisual, r: Rect) -> Result<()> {
    v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })
}
