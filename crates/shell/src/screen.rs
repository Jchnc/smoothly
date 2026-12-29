//! What is on one monitor: the islands, the pill with its card, and what springs out of them. It
//! turns the pages of the modules into glass and moves it; it decides nothing.
use crate::act::{Act, Panel};
use crate::modules::menu::Menu;
use crate::modules::{self, apps, notes, switcher, Cx, Model};
use crate::place::{self, Bar, Room};
use crate::sheet::{px, Sheet};
use crate::ui::{Page, Zone};
use crate::win;
use smoothly_compose::glass::{fade, go};
use smoothly_compose::{Backdrop, Blob, Form, Gfx, Glass, GlassStyle, Shape, Skin, Thumbs};
use smoothly_core::color::Color;
use smoothly_core::settings::{GlassKind, Island};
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
    /// The order the islands have meanwhile, the one that is being carried, and where its left end is.
    pub carried: Option<(&'v [Island], Island, f32)>,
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
    at: Rect,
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
        Ok(Surface { glass, sheet, at: Rect::default() })
    }
    /// Glide there, with everything on it.
    fn go(&mut self, k: f32, at: Rect, radius: f32, on: Option<Spring>) -> Result<()> {
        let to = px(at, k);
        if (self.at.w, self.at.h) != (at.w, at.h) {
            self.glass.pin(&self.sheet.root, to.w, to.h)?;
        }
        self.at = at;
        self.glass.move_to(Shape { rect: to, radius: radius * k }, on)
    }
    /// Take that shape. What is on it stands still in its place and is only uncovered.
    fn unfold(&mut self, k: f32, at: Rect, radius: f32, on: Option<Spring>) -> Result<()> {
        let to = px(at, k);
        put_at(&self.sheet.root, to)?;
        self.at = at;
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

/// The pill is glass of another kind: it changes its outline.
struct Pill {
    blob: Blob,
    pill: Sheet,
    card: Sheet,
    at: Rect,
    card_at: Rect,
    /// How far it still is from where it belongs, after the islands have moved.
    slide: Animated,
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
    islands: Vec<(Island, Surface)>,
    pill: Option<Pill>,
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
    fresh: bool,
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
        root.Children()?.InsertAtTop(&desk)?;
        // It hangs on the lower edge of the window, which is no higher than it has to be.
        desk.SetRelativeOffsetAdjustment(Vector3 { X: 0.0, Y: 1.0, Z: 0.0 })?;
        desk.SetOffset(Vector3 { X: 0.0, Y: -(m.h as f32), Z: 0.0 })?;
        desk.Children()?.InsertAtTop(&bars)?;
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
            islands: vec![],
            pill: None,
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
            fresh: true,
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
            let (style, skin) = (&self.stage.style, &self.stage.skin);
            let all = self.islands.iter().map(|s| &s.1).chain(self.kept.iter().map(|s| &s.1)).chain(&self.previews).chain(&self.switcher).chain(&self.menu);
            for s in all {
                s.glass.style(style, skin)?;
            }
            if let Some(p) = &self.pill {
                p.blob.style(style, skin)?;
            }
        }
        if self.room.gap != m.settings.bar.gap {
            self.room.gap = m.settings.bar.gap;
            if self.strip.is_some() {
                self.reserve(true);
            }
        }
        Ok(())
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
        let own = v.m.settings.islands(&self.m.name, self.m.primary);
        let mut bar = place::bar(cx, self.room, v.carried.map_or(&own, |c| c.0));
        if let Some((_, i, x)) = v.carried {
            bar.carry(i, x);
        }
        self.carried = v.carried.map(|c| c.1);
        let motion = if self.fresh { Motion { reduced: true, ..v.motion } } else { v.motion };
        if v.panel.is_some() || v.previews.is_some() || v.switcher || v.menu.is_some() || notes::card(cx).is_some() {
            self.grow_window();
        }
        self.bar(cx, &bar, motion)?;
        self.pill(cx, &bar, motion)?;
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

    fn bar(&mut self, cx: Cx, bar: &Bar, motion: Motion) -> Result<()> {
        let (t, k) = (cx.t(), self.k);
        let here = |i: Island| bar.islands.iter().any(|b| b.0 == i);
        for (_, s) in self.islands.extract_if(.., |i| !here(i.0)) {
            self.bars.Children()?.Remove(&s.glass.root)?;
        }
        for (i, at, page) in bar.islands.iter().filter(|b| b.0 != Island::Pill) {
            let known = self.islands.iter().position(|s| s.0 == *i);
            let n = match known {
                Some(n) => n,
                None => {
                    self.islands.push((*i, Surface::new(&self.stage, &self.bars, cx.m, 0.0)?));
                    self.islands.len() - 1
                }
            };
            let s = &mut self.islands[n].1;
            s.sheet.lively = !motion.reduced;
            s.sheet.update(page, t, k)?;
            let pace = if self.carried == Some(*i) { motion.feedback() } else { motion.follow() };
            s.go(k, *at, t.r.island, pace.filter(|_| known.is_some()))?;
            if known.is_none() {
                s.glass.fade_in(motion.popover())?;
            }
        }
        Ok(())
    }

    fn form(&self, at: Rect, cx: Cx) -> Form {
        let k = self.k;
        let f = place::form(at, self.room.gap, cx.t());
        Form { pill: px(f.pill, k), wide: (f.wide * k).round(), gap: (f.gap * k).round(), pill_radius: f.pill_radius * k, card_radius: f.card_radius * k }
    }
    fn pill(&mut self, cx: Cx, bar: &Bar, motion: Motion) -> Result<()> {
        let (t, k) = (cx.t(), self.k);
        let Some(at) = bar.find(Island::Pill) else {
            if let Some(p) = self.pill.take() {
                self.bars.Children()?.Remove(&p.blob.root)?;
            }
            return Ok(());
        };
        let form = self.form(at, cx);
        if self.pill.is_none() {
            let blob = Blob::new(&self.stage.gfx, self.stage.overlay, form)?;
            blob.style(&self.stage.style, &self.stage.skin)?;
            let (pill, card) = (Sheet::new(&self.stage.gfx, t, k)?, Sheet::new(&self.stage.gfx, t, k)?);
            blob.content.Children()?.InsertAtTop(&card.root)?;
            blob.content.Children()?.InsertAtTop(&pill.root)?;
            card.root.SetOpacity(0.0)?;
            self.bars.Children()?.InsertAtTop(&blob.root)?;
            self.pill = Some(Pill { blob, pill, card, at, card_at: Rect::default(), slide: Animated::new(0.0) });
        }
        let Some(p) = &mut self.pill else { return Ok(()) };
        // The outline jumps to its new place, and all of it glides there like the islands around it.
        let was = p.blob.form().pill.x;
        let pace_x = if self.carried == Some(Island::Pill) { motion.feedback() } else { motion.follow() };
        p.blob.reform(form)?;
        if was != form.pill.x {
            let now = Instant::now();
            let from = p.slide.value(now) + was - form.pill.x;
            p.slide.set(from);
            p.slide.go(now, 0.0, pace_x);
            go(&p.blob.root, h!("Offset.X"), Some(from), 0.0, pace_x, Duration::ZERO)?;
        }
        p.at = at;
        p.pill.lively = !motion.reduced;
        p.pill.update(&modules::pill::page(cx), t, k)?;
        put_at(&p.pill.root, px(at, k))?;

        let page = notes::card(cx);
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
                p.card.update(&page, t, k)?;
                let r = rect(at.cx() - page.w / 2.0, at.y - self.room.gap - page.h, page.w, page.h);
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
    fn seed(&self, bar: &Bar, p: Panel, at: Rect) -> Rect {
        let i = bar.find(modules::home(p)).unwrap_or(rect(at.cx() - 60.0, 0.0, 120.0, 0.0));
        let w = i.w.min(at.w);
        rect((i.cx() - w / 2.0).clamp(at.x, at.right() - w), at.bottom() - i.h.max(48.0), w, i.h.max(48.0))
    }
    fn panel(&mut self, cx: Cx, bar: &Bar, to: Option<Panel>, motion: Motion) -> Result<()> {
        let (t, k) = (cx.t(), self.k);
        if let Some(old) = self.panel.filter(|o| Some(*o) != to) {
            if let Some(n) = self.kept.iter().position(|s| s.0 == old) {
                let seed = self.seed(bar, old, self.kept[n].1.at);
                let s = &self.kept[n].1;
                s.glass.move_to(Shape { rect: px(seed, k), radius: t.r.island * k }, motion.retreat())?;
                s.glass.fade_out(motion.popover())?;
            }
        }
        let opens = self.panel != to;
        self.panel = to;
        let Some(p) = to else { return Ok(()) };
        self.prepare(cx.m, p)?;
        let page = modules::panel(cx, p);
        let at = place::panel(bar, self.room, p, (page.w, page.h));
        let seed = self.seed(bar, p, at);
        let Some((_, s)) = self.kept.iter_mut().find(|s| s.0 == p) else { return Ok(()) };
        s.sheet.lively = !motion.reduced;
        if opens {
            s.sheet.rewind();
            s.sheet.light(None, motion)?;
        }
        s.sheet.update(&page, t, k)?;
        if opens {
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

    /// Glass that appears where it is and not out of something.
    fn floating(stage: &Stage, parent: &ContainerVisual, slot: &mut Option<Surface>, cx: Cx, made: Option<(Page, Rect)>, radius: f32, motion: Motion) -> Result<Vec<(isize, Rect)>> {
        let Some((page, at)) = made else {
            if let Some(s) = slot.as_ref().filter(|s| s.glass.visible()) {
                s.glass.pop_out(motion.content_out())?;
            }
            return Ok(vec![]);
        };
        if slot.is_none() {
            *slot = Some(Surface::new(stage, parent, cx.m, 0.5)?);
        }
        let Some(s) = slot else { return Ok(vec![]) };
        s.sheet.update(&page, cx.t(), stage.k)?;
        let there = s.glass.visible();
        if !there {
            s.sheet.light(None, motion)?;
        }
        s.go(stage.k, at, radius, if there { motion.follow() } else { None })?;
        if !there {
            let r = px(at, stage.k);
            s.glass.pop_in((r.cx(), r.bottom()), motion.popover())?;
        }
        Ok(page.thumbs.iter().map(|(h, r)| (*h, px(r.offset(at.x, at.y), stage.k))).collect())
    }
    fn previews(&mut self, cx: Cx, bar: &Bar, app: Option<&str>, motion: Motion) -> Result<()> {
        let of = app.and_then(|a| Some((a, bar.find(Island::Apps)?, apps::places(cx).into_iter().find(|p| p.0.id == a)?.1)));
        let made = of.filter(|(a, ..)| !cx.m.apps.windows_of(a).is_empty()).map(|(a, island, button)| {
            let page = apps::previews(cx, a, self.room.w - 2.0 * self.room.gap);
            let at = place::above(bar, self.room, island.x + button.cx(), (page.w, page.h));
            (page, at)
        });
        let list = Self::floating(&self.stage, &self.panels, &mut self.previews, cx, made, cx.t().r.panel, motion)?;
        self.pictures(list, cx);
        Ok(())
    }
    fn switcher(&mut self, cx: Cx, open: bool, motion: Motion) -> Result<()> {
        let made = open.then(|| {
            let page = switcher::page(cx, self.room.w, self.room.h);
            let at = rect(((self.room.w - page.w) / 2.0).round(), ((self.room.h - page.h) / 2.0).round(), page.w, page.h);
            (page, at)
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
            (page, at)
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

    /// Where it takes clicks.
    fn input_boxes(&mut self, cx: Cx) {
        let (t, k) = (cx.t(), self.k);
        let one = |r: Rect, q: f32| {
            let r = px(r, k);
            (r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (q * k) as i32)
        };
        let mut v: Vec<_> = self.islands.iter().map(|(_, s)| one(s.at, t.r.island)).collect();
        if let Some(p) = &self.pill {
            v.push(one(p.at, t.r.island));
            if p.blob.open() {
                v.push(one(p.card_at, t.r.panel));
                // The way from one to the other belongs to it too.
                v.push(one(rect(p.at.x, p.card_at.bottom() - 1.0, p.at.w, self.room.gap + 2.0), 0.0));
            }
        }
        if let Some((_, s)) = self.panel.and_then(|p| self.kept.iter().find(|s| s.0 == p)) {
            v.push(one(s.at, t.r.panel));
        }
        for s in [&self.previews, &self.switcher].into_iter().flatten().filter(|s| s.glass.visible()) {
            v.push(one(s.at, t.r.panel));
        }
        if let Some(s) = self.menu.as_ref().filter(|s| s.glass.visible()) {
            v.push(one(s.at, t.r.island));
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

    fn sheets(&self) -> impl Iterator<Item = (Id, Rect, &Sheet)> {
        let top = [(Id::Menu, &self.menu), (Id::Switcher, &self.switcher), (Id::Previews, &self.previews)]
            .into_iter()
            .filter_map(|(i, s)| s.as_ref().filter(|s| s.glass.visible()).map(|s| (i, s.at, &s.sheet)));
        let panel = self.panel.and_then(|p| self.kept.iter().find(|s| s.0 == p)).map(|s| (Id::Panel, s.1.at, &s.1.sheet));
        let card = self.pill.as_ref().filter(|p| p.blob.open()).map(|p| (Id::Card, p.card_at, &p.card));
        let pill = self.pill.as_ref().map(|p| (Id::Island(Island::Pill), p.at, &p.pill));
        top.chain(panel).chain(card).chain(pill).chain(self.islands.iter().map(|(i, s)| (Id::Island(*i), s.at, &s.sheet)))
    }
    fn sheet_mut(&mut self, id: Id) -> Option<&mut Sheet> {
        match id {
            Id::Menu => self.menu.as_mut().map(|s| &mut s.sheet),
            Id::Switcher => self.switcher.as_mut().map(|s| &mut s.sheet),
            Id::Previews => self.previews.as_mut().map(|s| &mut s.sheet),
            Id::Panel => self.panel.and_then(|p| self.kept.iter_mut().find(|s| s.0 == p)).map(|s| &mut s.1.sheet),
            Id::Card => self.pill.as_mut().map(|p| &mut p.card),
            Id::Island(Island::Pill) => self.pill.as_mut().map(|p| &mut p.pill),
            Id::Island(i) => self.islands.iter_mut().find(|s| s.0 == i).map(|s| &mut s.1.sheet),
        }
    }
    /// Lay an island above the others.
    pub fn lift(&self, i: Island) -> Result<()> {
        let glass = match i {
            Island::Pill => self.pill.as_ref().map(|p| &p.blob.root),
            _ => self.islands.iter().find(|s| s.0 == i).map(|s| &s.1.glass.root),
        };
        if let Some(g) = glass {
            let kids = self.bars.Children()?;
            kids.Remove(g)?;
            kids.InsertAtTop(g)?;
        }
        Ok(())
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
        let (id, at, s) = self.sheets().find(|s| s.1.contains(x, y))?;
        s.hit(x - at.x, y - at.y).map(|zone| Hit { id, zone })
    }
    /// How far along a place a point is, from 0 at its left end to 1 at its right.
    pub fn share(&self, id: Id, act: &Act, x: i32) -> Option<f32> {
        let (_, at, s) = self.sheets().find(|s| s.0 == id)?;
        let z = s.find(act)?;
        let bar = z.at.inset(z.margin, 0.0);
        Some(((self.point(x, 0).0 - at.x - bar.x) / bar.w.max(1.0)).clamp(0.0, 1.0))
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
        let at = self.sheets().find(|s| s.0 == id)?.1;
        Some(px(z.at.offset(at.x, at.y), self.k).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Light up the place under the pointer, and nothing else.
    pub fn light(&self, on: Option<&Hit>, motion: Motion) -> Result<()> {
        self.sheets().try_for_each(|(id, _, s)| s.light(on.filter(|h| h.id == id).map(|h| &h.zone), motion))
    }
    pub fn press(&self, id: Id, down: bool, motion: Motion) -> Result<()> {
        self.sheets().find(|s| s.0 == id).map_or(Ok(()), |s| s.2.press(down, motion))
    }
    /// Turn the wheel at a point. Returns whether something scrolls there.
    pub fn scroll(&mut self, x: i32, y: i32, wheel: win::Wheel, motion: Motion) -> bool {
        let (x, y) = self.point(x, y);
        let Some((id, at)) = self.sheets().find(|s| s.1.contains(x, y)).filter(|s| s.2.scrolls_at(x - s.1.x, y - s.1.y)).map(|s| (s.0, s.1)) else { return false };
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
        let blob = self.pill.as_ref().is_some_and(|p| p.blob.open());
        let sinking = self.pill.as_ref().is_some_and(|p| !p.blob.settled());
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
