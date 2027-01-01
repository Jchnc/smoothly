//! What is on one monitor: the islands, the pill with its card, and what springs out of them. It
//! turns the pages of the modules into glass and moves it; it decides nothing.
use crate::act::{Act, Panel};
use crate::input::comes_and_goes;
use crate::modules::menu::Menu;
use crate::modules::{self, apps, jobs, notes, pill, switcher, verse, Cx, Model, Tongue, STRETCH};
use crate::place::{self, Bar, Plan, Room};
use crate::sheet::{px, Sheet};
use crate::ui::{Page, Zone};
use crate::win;
use smoothly_compose::glass::{fade, fade_late, put, scale, steer, steer_with};
use smoothly_compose::{Backdrop, Blob, Form, Gfx, Glass, GlassStyle, Shape, Skin, Thumbs};
use smoothly_core::color::Color;
use smoothly_core::settings::{Dock, Edge, GlassKind, Island, Perch, Row};
use smoothly_core::theme::BAR;
use smoothly_core::{layout, rect, Rect};
use smoothly_motion::{Animated, Motion, Spring, Style, Way};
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
    /// Grown out of that island.
    Card(Island),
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
    /// The row there is meanwhile, the island by which it is being carried, and where its glass
    /// begins along the edge. Not there: it is about to become one with what is under it.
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
/// So much later than the one before it an island sets out for another edge.
const STAGGER: Duration = Duration::from_millis(22);
/// By then all of them are there.
const JOURNEY: Duration = Duration::from_millis(1600);
/// Pictures of windows wait until the glass under them has all but arrived.
const NEARLY: Duration = Duration::from_millis(30);
/// Then they come this fast.
const APPEAR: Duration = Duration::from_millis(80);
/// How closely they follow the glass when it moves.
const FRAME: Duration = Duration::from_millis(8);
/// The glass sets out only when all there is to do is done, and they never stick out of it.
const LATE: Duration = Duration::from_millis(20);

/// Pictures of windows on a glass, in pixels of the screen.
#[derive(Default)]
struct Pictures {
    list: Vec<(isize, Rect)>,
    /// The glass has just come.
    opens: bool,
    /// It is on its way to another place, with everything on it.
    glides: bool,
}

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
    /// It grows away from that edge.
    fn new(s: &Stage, parent: &ContainerVisual, m: &Model, edge: Edge) -> Result<Surface> {
        let glass = Glass::new(&s.gfx, s.overlay)?;
        let (ax, ay) = edge.anchor(0.5);
        glass.set_anchor(ax, ay)?;
        glass.style(&s.style, &s.skin)?;
        let mut sheet = Sheet::new(&s.gfx, &m.theme, s.k)?;
        sheet.edge = edge;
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
    fn unfold(&mut self, k: f32, at: Rect, radius: f32, way: Way) -> Result<()> {
        let to = px(at, k);
        if std::mem::take(&mut self.pinned) {
            self.sheet.root.StopAnimation(h!("Offset"))?;
        }
        put_at(&self.sheet.root, to)?;
        (self.at, self.k) = (at, k);
        self.glass.morph(Shape { rect: to, radius: radius * k }, way, self.sheet.edge.upright())
    }
    /// Go back to what it came out of, which is `seed` in units of `k` pixels.
    fn fold(&self, k: f32, seed: Rect, radius: f32, motion: Motion) -> Result<()> {
        self.glass.morph(Shape { rect: px(seed, k), radius: radius * k }, motion.fold(), self.sheet.edge.upright())?;
        self.glass.fold(motion.popover(), motion.folding())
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
    /// Where something can come out of it, it is glass of another kind: it changes its outline.
    Pill(Box<Pill>),
}
struct Pill {
    blob: Blob,
    card: Sheet,
    card_at: Rect,
    /// What the card belongs to, and whether it has a neck.
    of: (Island, bool),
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
fn cuts(old: &[Plate], bar: &Bar) -> Vec<Option<Rect>> {
    let gap = bar.room.gap;
    let was = |i: Island| old.iter().any(|p| p.on.contains(&i));
    let is = |i: Island| bar.plates.iter().any(|p| p.0.contains(&i));
    let wakes = was(Island::Rest) && !is(Island::Rest);
    let born = !old.is_empty() && !was(Island::Rest) && !was(Island::Bubble) && is(Island::Bubble);
    let torn = |a: &[Island], b: &[Island]| wakes || born && [(a, b), (b, a)].iter().any(|(a, b)| a.contains(&Island::Pill) && b.contains(&Island::Bubble));
    let side = |n: usize, other: Option<usize>| other.and_then(|o| bar.plates.get(o)).is_some_and(|o| torn(&bar.plates[n].0, &o.0));
    (0..bar.plates.len())
        .map(|n| {
            let (left, right) = (side(n, n.checked_sub(1)), side(n, Some(n + 1)));
            let at = bar.room.flat(bar.plates[n].1);
            let by = |on: bool| if on { gap / 2.0 } else { 0.0 };
            (left || right).then(|| bar.room.stand(rect(at.x - by(left), at.y, at.w + by(left) + by(right), at.h)))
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
    /// The line that is sung. What it is on gets faint when the pointer comes near.
    verse: Option<Surface>,
    words: ContainerVisual,
    shy: bool,
    /// How far from the edge of the bar the window has to reach for it, in units.
    verse_deep: f32,
    /// The island that lies above the others because it is being carried.
    carried: Option<Island>,
    /// What the glass was made with.
    dress: (Color, GlassKind),
    thumbs: Thumbs,
    thumbs_for: Vec<(isize, Rect)>,
    thumbs_radius: f32,
    /// They come only when the glass under them has all but arrived.
    thumbs_wait: bool,
    /// How much of the screen the window takes that draws: so many pixels from the edge of the bar, or all of it.
    shown: Option<i32>,
    boxes: Vec<(i32, i32, i32, i32, i32)>,
    bounds: (i32, i32, i32, i32),
    strip: Option<Strip>,
    /// Maximised windows keep away from the other edges too, and what reserves the room for that: a strip needs a window
    /// that stands for it.
    pub float: bool,
    pegs: Vec<(isize, Strip, Edge)>,
    /// What makes a screen darker that cannot do so itself.
    veil: Option<isize>,
    gone: bool,
    /// How far the bar is out of its place, in pixels, and whether it is hidden there.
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
    /// The bar has just been given another edge, and until when it is on its way there.
    turned: bool,
    travels: Option<Instant>,
    /// The bar has moved while a panel was open. That stays where it is.
    stays: bool,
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
        let (haunt, words) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        root.Children()?.InsertAtTop(&desk)?;
        let dock = model.settings.dock(&m.key, m.primary);
        hang(&desk, dock.edge, m)?;
        desk.Children()?.InsertAtTop(&bars)?;
        desk.Children()?.InsertAtTop(&haunt)?;
        desk.Children()?.InsertAtTop(&words)?;
        desk.Children()?.InsertAtTop(&panels)?;
        let style = Self::style(gfx, look.glass, k)?;
        crate::drop::accept(input);
        Ok(Screen {
            m: m.clone(),
            lift,
            room: Room { w: m.w as f32 / k, h: (m.h - lift) as f32 / k, gap: model.settings.bar.gap, dock },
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
            verse: None,
            words,
            shy: false,
            verse_deep: 0.0,
            carried: None,
            dress: (model.theme.glass, look.glass),
            thumbs: Thumbs::new(show),
            thumbs_for: vec![],
            thumbs_radius: 0.0,
            thumbs_wait: false,
            shown: None,
            boxes: vec![],
            bounds: (0, 0, 1, 1),
            strip: None,
            float: false,
            pegs: vec![],
            veil: None,
            gone: true,
            slide: Animated::new(0.0),
            tucked: false,
            sunk: None,
            alone: None,
            fresh: true,
            sizing: false,
            turned: false,
            travels: None,
            stays: false,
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
            // It is made to fit again once the bar has its new place.
            self.grow_window();
            self.reserve(self.strip.is_some());
        }
        Ok(())
    }

    /// Give all glass the style there is now.
    fn clothe(&self) -> Result<()> {
        let (style, skin) = (&self.stage.style, &self.stage.skin);
        let all = self.kept.iter().map(|s| &s.1).chain(&self.previews).chain(&self.switcher).chain(&self.menu).chain(&self.verse);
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
            self.grow_window();
            self.room = Room { w: self.m.w as f32 / k, h: (self.m.h - self.lift) as f32 / k, ..self.room };
            self.stage.style = Self::style(&self.stage.gfx, m.settings.look.glass, k)?;
            self.clothe()?;
            // All of it is somewhere else at once.
            self.fresh = true;
        }
        if done {
            self.reserve(self.strip.is_some());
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
        let all = self.kept.iter_mut().map(|s| &mut s.1).chain(&mut self.previews).chain(&mut self.switcher).chain(&mut self.menu).chain(&mut self.verse);
        all.for_each(|s| s.sheet.stale());
        self.fresh = true;
    }

    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, on: bool) {
        self.reserve_rest(on);
        if !on {
            self.strip = None;
            return;
        }
        let thick = self.thick();
        let strip = self.strip.get_or_insert_with(|| Strip::new(self.show, win::STRIP));
        strip.set(&self.m, self.room.dock.edge, thick);
    }
    /// The same room as the bar has around it, along every edge that has no bar.
    fn reserve_rest(&mut self, bar: bool) {
        let gap = self.gap();
        let wanted = |e: Edge| gap > 0 && !(bar && e == self.room.dock.edge);
        let (keep, go): (Vec<_>, Vec<_>) = self.pegs.drain(..).partition(|p| wanted(p.2));
        go.into_iter().for_each(unpeg);
        self.pegs = keep;
        for edge in Edge::ALL.into_iter().filter(|e| wanted(*e)) {
            if !self.pegs.iter().any(|p| p.2 == edge) {
                let Ok(h) = win::peg() else { continue };
                self.pegs.push((h, Strip::new(h, win::STRIP), edge));
            }
        }
        for (_, strip, edge) in &self.pegs {
            strip.set(&self.m, *edge, gap);
        }
    }
    fn gap(&self) -> i32 {
        if self.float {
            (self.room.gap * self.k).round() as i32
        } else {
            0
        }
    }
    /// Give all of them back. A new Explorer has to be asked for new ones.
    pub fn forget_strips(&mut self) {
        self.strip = None;
        self.pegs.drain(..).for_each(unpeg);
    }
    /// Explorer has worked out anew what windows may use. It forgets us at times.
    pub fn reserve_again(&mut self) {
        let Some(work) = taskbar::work_area(self.m.id) else { return };
        let open = |edge, thick| taskbar::strip_uncovered(work, &self.m, edge, thick);
        let bar = self.strip.is_some();
        if bar && open(self.room.dock.edge, self.thick()) || self.pegs.iter().any(|p| open(p.2, self.gap())) {
            self.reserve(bar);
        }
    }
    /// How much of the screen the bar takes with the space on both sides, in pixels.
    fn thick(&self) -> i32 {
        ((2.0 * self.room.gap + BAR) * self.k).round() as i32
    }
    /// How far the bar slides to be out of sight, and along which side that is.
    fn hidden(&self) -> ([f32; 2], usize) {
        let edge = self.room.dock.edge;
        let lift = if edge == Edge::Bottom { self.lift as f32 } else { 0.0 };
        let far = ((self.room.gap + BAR + SHADOW) * self.k).round() + lift;
        let (x, y) = edge.out();
        ([x * far, y * far], if edge.upright() { 0 } else { 1 })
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
        let (far, side) = self.hidden();
        let (to, spring, time) = if on { (far[side], motion.sink(), motion.sinking()) } else { (0.0, motion.emerge(0.0), motion.content_in()) };
        self.sunk = on.then(|| now + time);
        if !on {
            self.raise();
            self.bars.SetIsVisible(true)?;
        }
        steer(&self.bars, SIDES[side], &mut self.slide, to, spring, now, Duration::ZERO)?;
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
        let (room, at) = (&self.room, self.point(x, y));
        // Whoever is at what came out of it is still there.
        let at_card = || self.blobs().any(|p| p.card_at.w > 0.0 && p.card_at.inset(-24.0, -24.0).contains(at.0, at.1));
        here && (!self.tucked && at_card() || bar.is_some_and(|b| place::near(room.flat(b), self.tucked.then_some(room.turned().1 - reach), room.flat_point(at), far)))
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
        let dock = v.m.settings.dock(&self.m.key, self.m.primary);
        if dock != self.room.dock {
            self.turn(dock)?;
        }
        let still = v.panel.is_some() || v.previews.is_some() || v.switcher || v.menu.is_some();
        let cx = Cx { hot: v.hot, still, ..self.eyes(v.m, &gfx) };
        let own = v.m.settings.row(&self.m.key, self.m.primary);
        let mut bar = place::bar(cx, self.room, v.carried.map_or(&own, |c| c.0));
        if let Some((_, i, Some(x))) = v.carried {
            bar.carry(i, x);
        }
        self.carried = v.carried.map(|c| c.1);
        let motion = if self.fresh { Motion { reduced: true, ..v.motion } } else { v.motion };
        if still || STRETCH.into_iter().any(|i| bar.find(i).is_some() && modules::tongue(cx, i).is_some()) {
            self.grow_window();
        }
        self.bar(cx, &bar, motion, v.motion)?;
        self.panel(cx, &bar, v.panel, v.motion)?;
        // Told of both at once: pictures that are taken away and come back blink.
        let (previews, switcher) = (self.previews(cx, &bar, v.previews, v.motion)?, self.switcher(cx, v.switcher, v.motion)?);
        self.pictures(if v.switcher { switcher } else { previews }, cx, v.motion);
        self.menu(cx, &bar, v.menu, v.motion)?;
        self.verse(cx, &bar, v.motion)?;
        self.input_boxes(cx);
        self.fresh = false;
        Ok(())
    }
    /// What the pages of this screen get to see.
    fn eyes<'a>(&self, m: &'a Model, gfx: &'a Gfx) -> Cx<'a> {
        Cx { m, fonts: &gfx.shared, hot: None, screen: self.m.id, room: self.room.w, tall: self.room.h, edge: self.room.dock.edge, still: false }
    }
    /// The bar goes to another edge, or along the one it is on.
    fn turn(&mut self, to: Dock) -> Result<()> {
        let from = std::mem::replace(&mut self.room.dock, to).edge;
        self.stays = self.panel.is_some();
        if from == to.edge {
            return Ok(());
        }
        let now = Instant::now();
        // All of the window is needed for the way, and nobody sees what it hangs on while it is that large.
        self.grow_window();
        hang(&self.desk, to.edge, &self.m)?;
        (self.turned, self.travels) = (true, Some(now + JOURNEY));
        let side = if from.upright() { 1 } else { 0 };
        for p in &mut self.plates {
            match &mut p.body {
                Body::Plain(g) => {
                    let (ax, ay) = to.edge.anchor(0.0);
                    g.set_anchor(ax, ay)?;
                }
                Body::Pill(q) => {
                    let by = q.slide.value(now);
                    q.slide.set(0.0);
                    put(&q.blob.root, SIDES[side], 0.0)?;
                    let mut at = from.stand(q.blob.seen().bar, self.stage.overlay);
                    if side == 0 {
                        at.x += by;
                    } else {
                        at.y += by;
                    }
                    q.blob.turn(to.edge, at)?;
                    q.card.root.SetOpacity(0.0)?;
                    put(&q.card.root, h!("Opacity"), 0.0)?;
                    for i in self.isles.iter_mut().filter(|i| by != 0.0 && p.on.contains(&i.island)) {
                        let v = i.now[side].value(now);
                        i.now[side].set(v + by);
                    }
                }
            }
        }
        for s in self.kept.iter_mut().map(|s| &mut s.1).chain(&mut self.previews).chain(&mut self.switcher).chain(&mut self.menu).chain(&mut self.verse) {
            let (ax, ay) = to.edge.anchor(0.5);
            s.glass.set_anchor(ax, ay)?;
            s.sheet.edge = to.edge;
        }
        // One that is hidden is hidden behind the other edge from now on.
        put(&self.bars, SIDES[1 - side], 0.0)?;
        let (far, side) = self.hidden();
        self.slide.set(if self.tucked { far[side] } else { 0.0 });
        put(&self.bars, SIDES[side], self.slide.target())?;
        put(&self.bars, SIDES[1 - side], 0.0)?;
        self.reserve(self.strip.is_some());
        Ok(())
    }
    /// Paint a panel before anybody asks for it.
    pub fn prepare(&mut self, m: &Model, p: Panel) -> Result<()> {
        if self.kept.iter().any(|k| k.0 == p) {
            return Ok(());
        }
        let gfx = self.stage.gfx.clone();
        let page = modules::panel(self.eyes(m, &gfx), p);
        let mut s = Surface::new(&self.stage, &self.panels, m, self.room.dock.edge)?;
        s.sheet.update(&page, &m.theme, self.k)?;
        self.kept.push((p, s));
        Ok(())
    }

    /// `motion` is how the islands get to their places, `lively` how what is on them moves.
    fn bar(&mut self, cx: Cx, bar: &Bar, motion: Motion, lively: Motion) -> Result<()> {
        let (t, k, now) = (cx.t(), self.k, Instant::now());
        let edge = self.room.dock.edge;
        // The side along the edge, and the one towards it.
        let (along, across) = if edge.upright() { (1, 0) } else { (0, 1) };
        let turned = std::mem::take(&mut self.turned) && !motion.reduced;
        let kids = self.bars.Children()?;
        // Where everything can be seen right now, whatever glass it is on.
        let seen: Vec<(Island, Rect)> = self
            .isles
            .iter()
            .map(|i| {
                let slide = self.plates.iter().find(|p| p.on.contains(&i.island)).map_or(0.0, |p| p.slide(now));
                let mut at = [i.now[0].value(now), i.now[1].value(now)];
                at[along] += slide;
                (i.island, rect(at[0], at[1], i.at.w * k, i.at.h * k))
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
        let cuts = cuts(&old, bar);
        let burst = old.iter().any(|p| p.on.contains(&Island::Bubble)) && bar.find(Island::Bubble).is_none();
        for (nth, ((on, at), cut)) in bar.plates.iter().zip(cuts).enumerate() {
            let pill = on.contains(&Island::Pill);
            // Something can come out of this one.
            let grows = pill || edge.upright() && on.iter().any(|i| STRETCH.contains(i));
            let known = old.iter().position(|p| p.pill().is_some() == grows && p.on.iter().any(|i| on.contains(i)));
            let last = known.and_then(|n| old[n].pill()).map(|p| p.blob.form());
            let told = if grows { tongue(cx, bar, on) } else { None };
            let form = grows.then(|| shape((k, self.stage.overlay), bar, (on, *at), told.as_ref(), cx, last));
            let mut plate = match known {
                Some(n) => old.remove(n),
                None => {
                    let body = match form {
                        Some(form) => Body::Pill(Box::new(self.blob(form, cx)?)),
                        None => Body::Plain(Box::new(self.plain()?)),
                    };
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
            let pace = match (carried, turned) {
                (true, _) => motion.feedback(),
                (_, true) => motion.journey(),
                _ => motion.follow(),
            };
            let pace = pace.filter(|_| known.is_some() || from.is_some());
            // They set out for another edge one after the other.
            let after = if turned { STAGGER * nth as u32 } else { Duration::ZERO };
            let mut shift = 0.0;
            match &mut plate.body {
                Body::Plain(g) => {
                    let radius = t.r.island.min(at.w.min(at.h) / 2.0) * k;
                    if let Some(from) = from {
                        g.move_to(Shape { rect: from, radius }, None)?;
                    }
                    g.move_after(Shape { rect: px(*at, k), radius }, pace, after)?;
                    if known.is_none() {
                        // What was there before does not come into being, it only gets glass of its own.
                        if from.is_some() {
                            g.show()?;
                        } else {
                            g.fade_in(motion.popover())?;
                            g.sprout(motion.sprout())?;
                        }
                    }
                }
                Body::Pill(p) => {
                    let Some(form) = form else { continue };
                    // The outline is made for its new place, and all of it glides there like the islands around it.
                    // How far that is can be told by an island that was on it before.
                    let same = |i: &&Island| plate.on.contains(i) && bar.find(**i).is_some();
                    let mark = [Island::Pill].iter().filter(|_| pill).chain(on).find(same).and_then(|i| {
                        let was = self.isles.iter().find(|s| s.island == *i)?.at;
                        Some(p.blob.flat(px(was, k)).x - p.blob.flat(px(bar.find(*i)?, k)).x)
                    });
                    let by = mark.filter(|_| !turned).unwrap_or(0.0);
                    let slide = p.slide.value(now) + by;
                    shift = slide;
                    let start = match from.filter(|_| !(turned && known.is_some())) {
                        Some(f) => {
                            let f = p.blob.flat(f);
                            // On another edge it begins as thick as it is there.
                            let bar = if turned { f } else { rect(f.x - slide, form.bar.y, f.w, form.bar.h) };
                            Some(Form { bar, pill: if turned { bar } else { form.pill }, ..form })
                        }
                        None if by != 0.0 => {
                            let s = p.blob.seen();
                            let to = |r: Rect, y: f32| rect(r.x - by, y, r.w, r.h);
                            Some(Form { bar: to(s.bar, form.bar.y), pill: to(s.pill, form.pill.y), ..s })
                        }
                        None => None,
                    };
                    let up = told.as_ref().map(|t| tongue_at(bar, t));
                    let far = up.map_or(0.0, |(_, r)| (form.pill.y - p.blob.flat(px(r, k)).y).max(0.0));
                    // The outline is worked out for a lively pace; calm is a little slower.
                    let slower = match (motion.style, motion.speed) {
                        (Style::Calm, _) => 1.15,
                        (_, smoothly_motion::Speed::Snappy) => 0.85,
                        (_, smoothly_motion::Speed::Relaxed) => 1.3,
                        _ => 1.0,
                    };
                    p.blob.go(form, far, start, pace.map(|s| (s, slower)), k, after)?;
                    if by != 0.0 {
                        p.slide.set(slide);
                        steer(&p.blob.root, SIDES[along], &mut p.slide, 0.0, pace, now, Duration::ZERO)?;
                    }
                    match (told, up) {
                        (Some((i, told)), Some((_, r))) => {
                            p.card.motion = motion;
                            p.card.update(&told.page, t, k)?;
                            put_at(&p.card.root, px(r, k))?;
                            let open = p.card_at.w > 0.0;
                            if !open || p.of != (i, told.neck) {
                                fade(&p.card.root, open.then_some(0.0), 1.0, motion.content_in(), motion.content_out())?;
                            }
                            (p.card_at, p.of) = (r, (i, told.neck));
                        }
                        _ if p.card_at.w > 0.0 => {
                            fade(&p.card.root, None, 0.0, motion.content_out(), Duration::ZERO)?;
                            p.card_at = Rect::default();
                        }
                        _ => {}
                    }
                }
            }
            let content = plate.content().Children()?;
            let go = if grows && turned { steer_with } else { steer };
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
                let was = seen.iter().find(|s| s.0 == *island).map(|s| s.1);
                if let Some(was) = was.filter(|_| turned) {
                    // What it looked like goes along with it and fades, and what it looks like there appears in its middle.
                    let old = std::mem::replace(&mut isle.sheet, Sheet::new(&self.stage.gfx, t, k)?).root;
                    if let Ok(p) = old.Parent() {
                        p.Children()?.Remove(&old)?;
                    }
                    content.InsertAtTop(&old)?;
                    for (name, from, to) in [(SIDES[0], was.x, to.cx() - was.w / 2.0), (SIDES[1], was.y, to.cy() - was.h / 2.0)] {
                        go(&old, name, &mut Animated::new(from), to, pace, now, after)?;
                    }
                    let time = motion.content_in();
                    fade(&old, None, 0.0, time, after)?;
                    self.ghosts.push((old, now + after + time));
                    isle.now = [Animated::new((was.cx() - to.w / 2.0).round()), Animated::new((was.cy() - to.h / 2.0).round())];
                    fade(&isle.sheet.root, Some(0.0), 1.0, time, after + time.mul_f32(0.6))?;
                    fresh = true;
                }
                isle.sheet.motion = lively;
                isle.sheet.edge = edge;
                isle.sheet.reach = if cx.m.settings.cover.on { cx.m.settings.cover.reach } else { 0.0 };
                isle.sheet.settled = self.fresh || turned;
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
                    if (known.is_some() || cut.is_some()) && was.is_none() {
                        fade(&isle.sheet.root, Some(0.0), 1.0, motion.popover(), Duration::ZERO)?;
                    }
                }
                // In glass that slides as a whole it only has to go the rest of the way.
                let mut moved = false;
                if let Some(s) = was.filter(|_| (grows || others) && !turned) {
                    let far = [s.x, s.y][along] - shift;
                    if (far - isle.now[along].value(now)).abs() > 0.01 {
                        isle.now[along].set(far);
                        moved = true;
                    }
                }
                for (n, to) in [to.x, to.y].into_iter().enumerate() {
                    if others || turned || moved && n == along || isle.now[n].target() != to {
                        let pace = pace.filter(|_| !(grows && n == across) || turned);
                        go(&isle.sheet.root, SIDES[n], &mut isle.now[n], to, pace, now, after)?;
                    }
                }
                if *island == Island::Rest && self.told != cx.m.rest.notice {
                    self.told = cx.m.rest.notice;
                    isle.sheet.enter()?;
                }
                isle.at = *at;
            }
            (plate.on, plate.at) = (on.clone(), *at);
            if grown && was > 0 && !motion.reduced && !turned {
                plate.throb(motion)?;
            }
            self.plates.push(plate);
        }
        // Their islands have gone, or are on other glass by now.
        let calm = motion.reduced || turned || bar.find(Island::Rest).is_some();
        for p in old {
            kids.Remove(p.root())?;
            let taken = !p.on.iter().any(|i| comes_and_goes(*i) || bar.find(*i).is_some());
            if taken && !calm {
                let (root, r, time) = (p.root().clone(), px(p.at, k), motion.folding());
                self.haunt.Children()?.InsertAtBottom(&root)?;
                root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
                scale(&root, None, 0.6, motion.retreat(), Duration::ZERO)?;
                fade_late(&root, 0.0, time, Duration::ZERO)?;
                self.ghosts.push((root, now + time));
            }
        }
        Ok(())
    }
    /// The music beats.
    pub fn beat(&self, strong: f32) {
        if !self.gone {
            let _ = self.isles.iter().try_for_each(|i| i.sheet.beat(strong));
        }
    }
    fn plain(&self) -> Result<Glass> {
        let glass = Glass::new(&self.stage.gfx, self.stage.overlay)?;
        let (ax, ay) = self.room.dock.edge.anchor(0.0);
        glass.set_anchor(ax, ay)?;
        Ok(glass)
    }
    fn blob(&self, form: Form, cx: Cx) -> Result<Pill> {
        let blob = Blob::new(&self.stage.gfx, self.stage.overlay, self.room.dock.edge, form)?;
        let card = Sheet::new(&self.stage.gfx, cx.t(), self.k)?;
        blob.content.Children()?.InsertAtBottom(&card.root)?;
        card.root.SetOpacity(0.0)?;
        Ok(Pill { blob, card, card_at: Rect::default(), of: (Island::Pill, false), slide: Animated::new(0.0) })
    }
    /// The shape a panel comes out of and goes back into: that of its island, right beside it.
    fn seed(&self, bar: &Bar, home: Island, at: Rect) -> Rect {
        let room = &bar.room;
        let at = room.flat(at);
        let i = bar.find(home).map_or(rect(at.cx() - 60.0, 0.0, 120.0, 0.0), |i| room.flat(i));
        let (w, h) = (i.w.min(at.w), i.h.max(BAR).min(at.h));
        room.stand(rect((i.cx() - w / 2.0).clamp(at.x, at.right() - w), at.bottom() - h, w, h))
    }
    fn panel(&mut self, cx: Cx, bar: &Bar, to: Option<Panel>, motion: Motion) -> Result<()> {
        let (t, k) = (cx.t(), self.k);
        let mut from = None;
        if let Some(old) = self.panel.filter(|o| Some(*o) != to) {
            if let Some(n) = self.kept.iter().position(|s| s.0 == old) {
                let s = &self.kept[n].1;
                let seed = self.seed(bar, modules::home(cx.m, old), self.scaled(s));
                // Another one takes its place: the glass there is becomes the glass of that one.
                if to.is_some() && !motion.reduced {
                    from = Some((n, s.glass.shape(Instant::now())));
                } else {
                    s.fold(k, seed, t.r.island, motion)?;
                }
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
            let q = own / k;
            let was = rect(s.at.x * q, s.at.y * q, page.w * q, page.h * q);
            let f = self.room.flat(was);
            let at = self.room.stand(rect(f.x, self.room.top() - self.room.gap - f.h, f.w, f.h));
            return s.unfold(own, rect(at.x / q, at.y / q, page.w, page.h), t.r.panel, Way::even(None));
        }
        let there = self.kept.iter().find(|s| s.0 == p).map(|s| self.scaled(&s.1)).filter(|_| !opens);
        self.stays &= !opens;
        let at = match there {
            // It has moved, or is in the middle of the edge and would grow both ways: what is on it stays where it is.
            Some(was) if self.stays || self.room.upright() => place::stay(bar, was, (page.w, page.h)),
            _ => place::panel(bar, home, (page.w, page.h)),
        };
        let seed = self.seed(bar, home, at);
        let Some((_, s)) = self.kept.iter_mut().find(|s| s.0 == p) else { return Ok(()) };
        s.sheet.motion = motion;
        if opens {
            s.sheet.rewind();
            s.sheet.light(None, motion)?;
        }
        // What is on it goes to its new place from where it is on the screen, not on the page.
        s.sheet.came = there.filter(|_| !self.stays).map_or((0.0, 0.0), |was| (was.x - at.x, was.y - at.y));
        s.sheet.update(&page, t, k)?;
        if opens {
            s.sheet.enter()?;
            let kids = self.panels.Children()?;
            kids.Remove(&s.glass.root)?;
            kids.InsertAtTop(&s.glass.root)?;
            if let Some((_, from)) = from {
                s.glass.move_to(from, None)?;
                s.glass.show()?;
            } else {
                if !s.glass.leaving() {
                    s.glass.move_to(Shape { rect: px(seed, k), radius: t.r.island * k }, None)?;
                }
                s.glass.fade_in(motion.content_out())?;
            }
        }
        if self.stays && s.at != at {
            return s.go(k, at, t.r.panel, motion.panel());
        }
        s.unfold(k, at, t.r.panel, motion.unfold())?;
        let Some((n, _)) = from else { return Ok(()) };
        let (to, old) = (s.glass.target(), &self.kept[n].1.glass);
        let kids = self.panels.Children()?;
        kids.Remove(&old.root)?;
        kids.InsertAtTop(&old.root)?;
        old.hand_over(to, motion.unfold(), self.room.upright(), motion.popover())
    }

    /// Glass that comes for a moment, out of what it belongs to: that is the second place. `glides`: when it changes, what is
    /// on it goes along.
    #[allow(clippy::too_many_arguments)]
    fn floating(stage: &Stage, parent: &ContainerVisual, slot: &mut Option<Surface>, cx: Cx, made: Option<(Page, Rect, Rect)>, radius: f32, glides: bool, motion: Motion) -> Result<Pictures> {
        let small = cx.t().r.island;
        let Some((page, at, seed)) = made else {
            if let Some(s) = slot.as_ref().filter(|s| s.glass.visible()) {
                s.fold(s.k, s.seed, small, motion)?;
            }
            return Ok(Pictures::default());
        };
        if slot.is_none() {
            *slot = Some(Surface::new(stage, parent, cx.m, cx.edge)?);
        }
        let Some(s) = slot else { return Ok(Pictures::default()) };
        s.sheet.motion = motion;
        s.sheet.update(&page, cx.t(), stage.k)?;
        let there = s.glass.visible();
        s.seed = seed;
        if there && glides {
            s.go(stage.k, at, radius, motion.follow())?;
        } else if there {
            s.unfold(stage.k, at, radius, Way::even(motion.follow()))?;
        } else {
            s.sheet.light(None, motion)?;
            // Pictures of windows are there at once, and so is what belongs to them.
            if page.thumbs.is_empty() {
                s.sheet.enter()?;
            }
            if !s.glass.leaving() {
                s.glass.move_to(Shape { rect: px(seed, stage.k), radius: small * stage.k }, None)?;
            }
            s.glass.fade_in(motion.content_out())?;
            s.unfold(stage.k, at, radius, motion.unfold())?;
        }
        let list = page.thumbs.iter().map(|(h, r)| (*h, px(r.offset(at.x, at.y), stage.k))).collect();
        Ok(Pictures { list, opens: !there, glides: there && glides })
    }
    fn previews(&mut self, cx: Cx, bar: &Bar, app: Option<&str>, motion: Motion) -> Result<Pictures> {
        let room = &self.room;
        let all = app.filter(|a| *a == jobs::ALL).and_then(|_| bar.find(Island::Bubble)).map(|b| {
            let (page, b) = (jobs::card(cx), room.flat(b));
            let at = place::above(bar, b.cx(), (page.w, page.h));
            (page, at, place::bud(room, at, b.cx(), b.w))
        });
        let of = app.and_then(|a| Some((a, bar.find(Island::Apps)?, apps::places(cx).into_iter().find(|p| p.0.id == a)?.1)));
        let made = of.filter(|(a, ..)| !cx.m.apps.windows_of(a).is_empty()).map(|(a, island, button)| {
            let page = apps::previews(cx, a, room.turned().0 - 2.0 * room.gap);
            let b = room.flat(button.offset(island.x, island.y));
            let at = place::above(bar, b.cx(), (page.w, page.h));
            (page, at, place::bud(room, at, b.cx(), b.w))
        });
        Self::floating(&self.stage, &self.panels, &mut self.previews, cx, all.or(made), cx.t().r.panel, true, motion)
    }
    fn switcher(&mut self, cx: Cx, open: bool, motion: Motion) -> Result<Pictures> {
        let made = open.then(|| {
            let page = switcher::page(cx, self.room.w, self.room.h);
            let at = rect(((self.room.w - page.w) / 2.0).round(), ((self.room.h - page.h) / 2.0).round(), page.w, page.h);
            // It belongs to nothing on the screen, so it opens from its own middle.
            let seed = at.center(at.w * 0.6, at.h * 0.6);
            (page, at, seed)
        });
        Self::floating(&self.stage, &self.panels, &mut self.switcher, cx, made, cx.t().r.panel, false, motion)
    }
    fn menu(&mut self, cx: Cx, bar: &Bar, menu: Option<&Menu>, motion: Motion) -> Result<()> {
        if menu.is_some() && self.menu.is_none() {
            // It can lie on a panel, whose words must not shine through.
            let s = Surface::new(&self.stage, &self.panels, cx.m, self.room.dock.edge)?;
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
            let at = place::menu(bar, m, (page.w, page.h));
            (page, at, place::bud(&self.room, at, m.x, BAR))
        });
        Self::floating(&self.stage, &self.panels, &mut self.menu, cx, made, cx.t().r.island, true, motion)?;
        Ok(())
    }
    /// The line that is sung, unless something else is where it would be.
    fn verse(&mut self, cx: Cx, bar: &Bar, motion: Motion) -> Result<()> {
        let (k, room, small) = (self.k, bar.room, cx.t().r.island);
        let home = bar.find(Island::Pill).or(bar.find(Island::Rest)).map(|i| room.flat(i));
        let top = cx.m.settings.lyrics.place == Perch::Top;
        let made = verse::page(cx, k).map(|page| {
            let size = (page.w, page.h);
            // To the pixel, for the same reason its width is.
            let exact = |x: f32| (x * k).round() / k;
            let mut at = if top && room.dock.edge != Edge::Top {
                let h = if room.dock.edge == Edge::Bottom { self.room.gap.max(8.0) } else { room.gap.max(8.0) };
                rect(room.w / 2.0 - size.0 / 2.0, h, size.0, size.1)
            } else {
                let x = home.filter(|_| !top).map_or(room.turned().0 / 2.0, |h| h.cx());
                let mut at = room.flat(place::panel_at(bar, x, size));
                if self.tucked {
                    // The bar is not there, and neither is the room it takes.
                    at.y += room.gap + BAR;
                }
                room.stand(at)
            };
            at = rect(exact(at.cx()) - size.0 / 2.0, exact(at.y), size.0, size.1);
            (page, at)
        });
        let clear = |at: Rect| self.sheets().filter(|s| !matches!(s.0, Id::Island(_))).all(|(_, r, ..)| !meet(r, at));
        let made = made.filter(|m| clear(m.1));
        let Some((page, at)) = made else {
            if let Some(s) = self.verse.as_ref().filter(|s| s.glass.visible()) {
                let seed = scaled_by(s.seed, s.k / k);
                s.fold(k, seed, small, motion)?;
                // Once it is gone the window gets as thin as it was.
                self.grow_window();
            }
            return Ok(());
        };
        let seed = match home.filter(|_| !top && !self.tucked) {
            Some(h) => place::bud(&room, at, h.cx(), h.w),
            None => at.center(at.w * 0.7, at.h * 0.7),
        };
        let flat = room.flat(at);
        // It gets higher and lower all the time, and the window does not have to follow that.
        self.verse_deep = room.turned().1 - flat.y + verse::TWO + SHADOW;
        if self.verse.is_none() {
            let words = self.words.clone();
            self.verse = Some(Surface::new(&self.stage, &words, cx.m, cx.edge)?);
        }
        let there = self.verse.as_ref().is_some_and(|s| s.glass.visible());
        // It goes somewhere else.
        let moves = there && self.verse.as_ref().is_some_and(|s| !meet(self.scaled(s), at));
        if !there || moves {
            self.grow_window();
        }
        let Some(s) = &mut self.verse else { return Ok(()) };
        s.sheet.motion = motion;
        if !there {
            s.sheet.rewind();
        }
        s.sheet.update(&page, cx.t(), k)?;
        s.seed = seed;
        let radius = small.min(at.h / 2.0);
        if moves {
            return s.go(k, at, radius, motion.panel());
        }
        if there {
            return s.unfold(k, at, radius, Way::even(motion.panel()));
        }
        if !s.glass.leaving() {
            s.glass.move_to(Shape { rect: px(seed, k), radius: small * k }, None)?;
        }
        s.glass.fade_in(motion.content_out())?;
        s.unfold(k, at, radius, motion.unfold())
    }
    /// Let the strip with the words get faint while the pointer is there, so that it is in nobody's way. Returns after how
    /// many milliseconds to look again, if it is there at all.
    pub fn look_at_verse(&mut self, (x, y): (i32, i32), motion: Motion) -> Option<u64> {
        /// How near the pointer gets before it does, and from where on it is watched more closely.
        const NEAR: f32 = 10.0;
        const CLOSE: f32 = 260.0;
        let s = self.verse.as_ref().filter(|s| s.glass.visible() && !self.gone)?;
        let (at, p) = (self.scaled(s), self.point(x, y));
        let within = |by: f32| at.inset(-by, -by).contains(p.0, p.1);
        let shy = within(NEAR);
        if shy != self.shy {
            self.shy = shy;
            let (to, time, wait) = if shy { (0.1, motion.content_in(), Duration::ZERO) } else { (1.0, motion.content_in().mul_f32(1.6), Duration::from_millis(180)) };
            let _ = fade(&self.words, None, to, time, wait);
        }
        Some(if within(CLOSE) { 40 } else { 160 })
    }
    /// Pictures of windows are drawn by Windows, above the glass. They come, grow and go exactly as it does.
    fn pictures(&mut self, new: Pictures, cx: Cx, motion: Motion) {
        self.thumbs_radius = cx.t().r.inner * self.k;
        if self.thumbs_for == new.list {
            return;
        }
        let lively = self.thumbs.lively();
        let before = std::mem::replace(&mut self.thumbs_for, new.list);
        let gone = self.thumbs_for.is_empty();
        self.thumbs_wait = !gone && (new.glides || !lively);
        if self.thumbs_wait || !lively {
            // Those that go do so before the glass under them.
            if gone || !self.thumbs.any(&self.thumbs_for) {
                self.thumbs.clear();
            }
            return;
        }
        if new.opens && !before.is_empty() {
            self.thumbs.clear();
        }
        let under = [&self.switcher, &self.previews].into_iter().flatten().find(|s| if gone { s.glass.leaving() } else { s.glass.visible() });
        let Some(s) = under else { return self.thumbs.clear() };
        let path = s.glass.path(Instant::now(), FRAME, LATE);
        self.thumbs.within(&path, FRAME, cx.t().r.panel * self.k);
        if gone {
            self.thumbs.fade(0.0, motion.popover());
            return self.thumbs.commit();
        }
        if new.opens {
            self.thumbs.fade(1.0, motion.content_out());
        }
        self.thumbs.show(&self.thumbs_for, self.thumbs_radius);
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
        let mut v: Vec<_> = self.plates.iter().filter(|_| !self.tucked).map(|p| one(p.at, t.r.island.min(p.at.w.min(p.at.h) / 2.0))).collect();
        let open = self.plates.iter().filter_map(|p| p.pill()).filter(|p| p.card_at.w > 0.0 && !self.tucked);
        for p in open {
            v.push(one(p.card_at, if p.of.1 { t.r.panel } else { t.r.island }));
            // The way from one to the other belongs to it too.
            if let Some(i) = self.isles.iter().find(|i| i.island == p.of.0) {
                let (i, c) = (self.room.flat(i.at), self.room.flat(p.card_at));
                let from = c.x.max(i.x);
                let way = rect(from, c.bottom() - 8.0, i.right().min(c.right()) - from, i.y - c.bottom() + 16.0);
                v.push(one(self.room.stand(way), 0.0));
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

    /// The glass that something can come out of.
    fn blobs(&self) -> impl Iterator<Item = &Pill> {
        self.plates.iter().filter_map(|p| p.pill())
    }
    /// Everything there is to click: where it is in units of the screen, and how many of those its own units are.
    fn sheets(&self) -> impl Iterator<Item = (Id, Rect, &Sheet, f32)> {
        let top = [(Id::Menu, &self.menu), (Id::Switcher, &self.switcher), (Id::Previews, &self.previews)]
            .into_iter()
            .filter_map(|(i, s)| s.as_ref().filter(|s| s.glass.visible()).map(|s| (i, self.scaled(s), &s.sheet, s.k / self.k)));
        let panel = self.panel.and_then(|p| self.kept.iter().find(|s| s.0 == p)).map(|(_, s)| (Id::Panel, self.scaled(s), &s.sheet, s.k / self.k));
        let card = self.blobs().filter(|p| p.card_at.w > 0.0).map(|p| (Id::Card(p.of.0), p.card_at, &p.card, 1.0));
        top.chain(panel).chain(card).chain(self.isles.iter().map(|i| (Id::Island(i.island), i.at, &i.sheet, 1.0)))
    }
    fn sheet_mut(&mut self, id: Id) -> Option<&mut Sheet> {
        match id {
            Id::Menu => self.menu.as_mut().map(|s| &mut s.sheet),
            Id::Switcher => self.switcher.as_mut().map(|s| &mut s.sheet),
            Id::Previews => self.previews.as_mut().map(|s| &mut s.sheet),
            Id::Panel => self.panel.and_then(|p| self.kept.iter_mut().find(|s| s.0 == p)).map(|s| &mut s.1.sheet),
            Id::Card(i) => self.plates.iter_mut().find_map(|p| match &mut p.body {
                Body::Pill(p) if p.of.0 == i => Some(&mut p.card),
                _ => None,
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
    /// Everything on the bar along its edge, flat.
    pub fn plan(&self) -> Plan {
        let mut p = Plan { islands: self.isles.iter().map(|i| (i.island, self.room.flat(i.at))).collect(), plates: self.plates.iter().map(|p| (p.on.clone(), self.room.flat(p.at))).collect() };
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
    /// The same as it is when the edge of the bar is the lower one.
    pub fn flat_point(&self, x: i32, y: i32) -> (f32, f32) {
        self.room.flat_point(self.point(x, y))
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
    /// Where a menu for that place goes, flat: its middle and its lower edge.
    pub fn menu_at(&self, id: Id, z: Option<&Zone>, x: i32, y: i32) -> (f32, f32) {
        let (x, y) = self.flat_point(x, y);
        let above = self.room.top() - self.room.gap;
        match (id, z) {
            (Id::Island(_), Some(z)) => (self.at(id).map_or(x, |a| place::along(&self.room, z.at.offset(a.x, a.y))), above),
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

    /// All of the screen, before something opens.
    fn grow_window(&mut self) {
        self.fit_window(None);
    }
    /// So many pixels from the edge of the bar, or all of the screen.
    fn fit_window(&mut self, thick: Option<i32>) {
        if self.shown == thick {
            return;
        }
        self.shown = thick;
        let m = &self.m;
        let (x, y, w, h) = match (thick, self.room.dock.edge) {
            (None, _) => (0, 0, m.w, m.h),
            (Some(n), Edge::Bottom) => (0, m.h - n, m.w, n),
            (Some(n), Edge::Top) => (0, 0, m.w, n),
            (Some(n), Edge::Left) => (0, 0, n, m.h),
            (Some(n), Edge::Right) => (m.w - n, 0, n, m.h),
        };
        win::place(self.show, m.x + x, m.y + y, w, h);
    }
    /// Finish what was on its way. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Instant| next = Some(next.map_or(t, |n| n.min(t)));
        for (root, _) in self.ghosts.extract_if(.., |g| g.1 <= now) {
            let _ = root.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(&root));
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
        match self.travels {
            Some(t) if t <= now => {
                self.travels = None;
                self.blobs().for_each(|p| drop(p.blob.arrive()));
            }
            Some(t) => soon(t),
            None => {}
        }
        let all = self.kept.iter().map(|s| &s.1).chain(&self.previews).chain(&self.switcher).chain(&self.menu).chain(&self.verse);
        for s in all {
            if let Ok(Some(t)) = s.glass.tick(now) {
                soon(t);
            }
        }
        if self.thumbs_for.is_empty() {
            // They fade together with the glass.
            if ![&self.previews, &self.switcher].into_iter().flatten().any(|s| s.glass.leaving()) {
                self.thumbs.clear();
            }
        } else if !self.thumbs_wait {
            // Nothing to do, unless the graphics were reset.
            if !self.thumbs.shows(&self.thumbs_for) {
                self.thumbs.show(&self.thumbs_for, self.thumbs_radius);
            }
        } else if !self.thumbs.shows(&self.thumbs_for) {
            let left = [&self.previews, &self.switcher].into_iter().flatten().filter(|s| s.glass.visible()).map(|s| s.glass.left(now)).max().unwrap_or_default();
            if left <= NEARLY {
                self.thumbs.within(&[], FRAME, 0.0);
                self.thumbs.fade(1.0, APPEAR);
                self.thumbs.show(&self.thumbs_for, self.thumbs_radius);
            } else {
                soon(now + left - NEARLY);
            }
        }
        // At rest the window is only as thick as the bar and its shadow. A large one costs the compositor something
        // whenever anything behind it changes.
        let open = self.panel.is_some() || [&self.previews, &self.switcher, &self.menu].into_iter().flatten().any(|s| s.glass.visible());
        let moving = self.kept.iter().map(|s| &s.1).chain(&self.previews).chain(&self.switcher).chain(&self.menu).chain(&self.verse).any(|s| s.glass.leaving());
        let blob = self.blobs().any(|p| p.blob.open());
        let sinking = self.blobs().any(|p| !p.blob.settled());
        let sings = self.verse.as_ref().filter(|s| s.glass.visible());
        let moving = moving || sings.is_some_and(|s| !s.glass.settled(now));
        if !open && !blob && self.shown.is_none() && self.travels.is_none() {
            if moving || sinking {
                soon(now + Duration::from_millis(60));
            } else {
                let far = self.hidden();
                let bar = far.0[far.1].abs().ceil() as i32;
                let lift = if self.room.dock.edge == Edge::Bottom { self.lift } else { 0 };
                let deep = sings.map_or(0, |_| (self.verse_deep * self.k).ceil() as i32 + lift);
                let all = if self.room.dock.edge.upright() { self.m.w } else { self.m.h };
                self.fit_window(Some(bar.max(deep)).filter(|d| *d < all));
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
        self.forget_strips();
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

/// Whether two places have anything in common.
fn meet(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}
fn scaled_by(r: Rect, q: f32) -> Rect {
    rect(r.x * q, r.y * q, r.w * q, r.h * q)
}

/// The strip first: it is known by its window.
fn unpeg((h, strip, _): (isize, Strip, Edge)) {
    drop(strip);
    win::destroy(h);
}

/// The sides of a place, by their number.
const SIDES: [&HSTRING; 2] = [h!("Offset.X"), h!("Offset.Y")];

/// What is on a screen hangs on that edge of its window, which is no thicker than it has to be.
fn hang(desk: &ContainerVisual, edge: Edge, m: &Monitor) -> Result<()> {
    let (x, y) = match edge {
        Edge::Bottom => (0.0, 1.0),
        Edge::Right => (1.0, 0.0),
        Edge::Top | Edge::Left => (0.0, 0.0),
    };
    desk.SetRelativeOffsetAdjustment(Vector3 { X: x, Y: y, Z: 0.0 })?;
    desk.SetOffset(Vector3 { X: -x * m.w as f32, Y: -y * m.h as f32, Z: 0.0 })
}
/// The shape of the glass with these islands, in pixels, with what comes out of one of them. `last` is what it was.
///
/// `window`: the size of a pixel, and how large the window is. That goes on below the room when the bar stands on something.
pub fn shape(window: (f32, (f32, f32)), bar: &Bar, (on, plate): (&[Island], Rect), told: Option<&(Island, Tongue)>, cx: Cx, last: Option<Form>) -> Form {
    let (room, upright, (k, size)) = (&bar.room, bar.room.upright(), window);
    let flat = |r: Rect| room.dock.edge.flat(px(r, k), size);
    let whole = flat(plate);
    let from = told.map(|t| t.0).or_else(|| on.iter().copied().find(|i| *i == Island::Pill && bar.find(*i).is_some()));
    // While it rests nothing grows out of it. It is remembered where that was, so nothing has to move for it.
    let stood = || {
        let w = if upright { BAR * k } else { (pill::WIDTH * k).round() }.min(whole.w);
        let x = last.map_or(whole.cx() - w / 2.0, |l| l.pill.x);
        rect(x.clamp(whole.x, whole.right() - w), whole.y, w, whole.h)
    };
    let pill = from.and_then(|i| root(bar, i)).map_or_else(stood, flat);
    let card = match told {
        Some((_, t)) => Some(room.dock.edge.turn((t.page.w * k, t.page.h * k)).0),
        None if upright => None,
        None => Some(notes::CARD * k),
    };
    let f = place::form(pill, whole, card.map(f32::round), (room.gap * k).round(), cx.t());
    let wide = if card.is_none() { last.map_or(0.0, |l| l.wide) } else { f.wide.round() };
    let lean = match card {
        Some(w) => (place::lean(room, room.flat(from.and_then(|i| root(bar, i)).unwrap_or(plate)), w / k) * k).round().clamp(-wide, wide),
        None => last.map_or(0.0, |l| l.lean),
    };
    // More of the island has the corners of the island, and a card those of a card.
    let card_radius = if told.is_some_and(|t| !t.1.neck) { f.pill_radius } else { f.card_radius };
    Form { wide, lean, pill_radius: f.pill_radius * k, card_radius: card_radius * k, ..f }
}
/// What comes out of the glass with these islands. The music goes first, because it has the more urgent things to say.
pub fn tongue<'a>(cx: Cx<'a>, bar: &Bar, on: &[Island]) -> Option<(Island, Tongue<'a>)> {
    let all = STRETCH.into_iter().filter(|i| on.contains(i) && bar.find(*i).is_some());
    all.into_iter().find_map(|i| Some((i, modules::tongue(cx, i)?)))
}
/// The part of an island that something comes out of. At rest that is its beginning, where the cover is.
fn root(bar: &Bar, i: Island) -> Option<Rect> {
    let at = bar.find(i)?;
    Some(if i == Island::Rest { rect(at.x, at.y, BAR, BAR) } else { at })
}
pub fn tongue_at(bar: &Bar, (i, t): &(Island, Tongue)) -> (f32, Rect) {
    place::tongue(&bar.room, root(bar, *i).unwrap_or_default(), (t.page.w, t.page.h), t.neck)
}
fn put_at(v: &ContainerVisual, r: Rect) -> Result<()> {
    v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })
}
