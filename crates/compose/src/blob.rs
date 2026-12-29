//! Glass that grows out of itself: a pill, and above it a wider card, joined into one silhouette by
//! two hollow curves. The outline is worked out here for every step of the way and handed over as
//! key frames, so it goes on moving when the program is busy.
use crate::gfx::Gfx;
use crate::glass::{put, scale, span, Backdrop, GlassStyle, Skin};
use crate::halo::{Glow, Halo, Pulse};
use crate::path::Path;
use smoothly_motion::Spring;
use smoothly_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1Geometry};
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// The measures that do not change while it moves. Pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    /// Where the card grows out of the glass.
    pub pill: Rect,
    /// All of the glass at rest: the pill, and what shares the glass with it on either side.
    pub bar: Rect,
    /// How far the open card reaches past the pill on each side.
    pub wide: f32,
    /// Between the pill and the card.
    pub gap: f32,
    pub pill_radius: f32,
    pub card_radius: f32,
}

/// How far it has opened: `up` above the pill, `out` to each side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub up: f32,
    pub out: f32,
}

impl Form {
    /// The outline for a pose, always the same commands. `inset` draws it that far inside.
    pub fn outline(&self, p: Pose, inset: f32) -> Path {
        let up = p.up.max(0.0);
        // With nothing above it the pill is no different from the rest of the glass, and nothing sticks out.
        let (neck, out) = if up > 0.0 { (self.pill, p.out.clamp(0.0, self.wide * 1.2)) } else { (self.bar, 0.0) };
        let (left, right, bottom) = (neck.x + inset, neck.right() - inset, self.pill.bottom() - inset);
        // The ends of the glass. Where it goes on beside the pill, it has a corner of its own there.
        let (start, end) = (self.bar.x + inset, self.bar.right() - inset);
        let shelf = self.pill.y + inset;
        let top = self.pill.y - up + inset;
        let r0 = (self.pill_radius - inset).max(0.0);
        let share = if self.wide > 0.0 { (out / self.wide).min(1.0) } else { 0.0 };
        let rt = (r0 + (self.card_radius - self.pill_radius) * share).max(0.0);
        // Where the card ends. While there is none, right below the upper corners.
        let sill = (self.pill.y - self.gap - inset).max(top + rt);
        let fillet = (self.gap + inset * 2.0).min(out / 2.0).min(bottom - r0 - sill).max(0.0);
        let rb = rt.min(out - fillet).min(sill - top - rt).max(0.0);
        let (l, r) = (left - out, right + out);
        // Next to more glass the card has nothing to stand on until it is there: it starts out flat.
        let (more_left, more_right) = (start < left, end > right);
        let least = |more: bool, q: f32| if more { q.min(up / 2.0) } else { q };
        let (tl, tr) = (least(more_left, rt), least(more_right, rt));
        // One side of the way down, from the card to the bottom: where the neck ends, its hollow foot, and the corner of the shelf.
        let foot = |more: bool| if more { (self.gap + inset * 2.0).min((shelf - sill).max(0.0)) } else { 0.0 };
        // Both hollows of the neck share the gap.
        let (fl, fr) = (foot(more_left) / 2.0, foot(more_right) / 2.0);
        let (hl, hr) = (if more_left { fillet.min(fl) } else { fillet }, if more_right { fillet.min(fr) } else { fillet });
        let down = |p: Path| {
            let p = p.line_to(right + hr, sill).quarter(right, sill + hr, false);
            if more_right {
                p.line_to(right, shelf - fr).quarter(right + fr, shelf, false).line_to(end - r0, shelf).quarter(end, shelf + r0, true)
            } else {
                let y = sill + hr;
                p.line_to(right, y).quarter(right, y, false).line_to(right, y).quarter(right, y, true)
            }
        };
        let up_again = |p: Path| {
            let p = if more_left {
                p.line_to(start, shelf + r0).quarter(start + r0, shelf, true).line_to(left - fl, shelf).quarter(left, shelf - fl, false)
            } else {
                let y = sill + hl;
                p.line_to(left, y).quarter(left, y, true).line_to(left, y).quarter(left, y, false)
            };
            p.line_to(left, sill + hl).quarter(left - hl, sill, false)
        };
        let p = Path::new().move_to(l + tl, top).line_to(r - tr, top).quarter(r, top + tr, true).line_to(r, sill - rb).quarter(r - rb, sill, true);
        let p = down(p).line_to(end, bottom - r0).quarter(end - r0, bottom, true).line_to(start + r0, bottom).quarter(start, bottom - r0, true);
        up_again(p).line_to(l + rb, sill).quarter(l, sill - rb, true).line_to(l, top + tl).quarter(l + tl, top, true).close()
    }
    fn shadow_boxes(&self, p: Pose) -> [(Rect, f32); 2] {
        let card = self.card(p);
        [(self.bar, 1.0), (if card.h > 1.0 { card } else { self.bar }, (card.h / (self.pill.h * 1.2)).min(1.0))]
    }
    /// So far on the way to another one.
    fn toward(&self, to: &Form, t: f32) -> Form {
        let mix = |a: Rect, b: Rect| rect(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.w + (b.w - a.w) * t, a.h + (b.h - a.h) * t);
        // The ends never get closer than the pill between them.
        let (pill, bar) = (mix(self.pill, to.pill), mix(self.bar, to.bar));
        let (x, right) = (bar.x.min(pill.x), bar.right().max(pill.right()));
        Form { pill, bar: rect(x, bar.y, right - x, bar.h), ..*to }
    }
    fn card(&self, p: Pose) -> Rect {
        let h = (p.up - self.gap).max(0.0);
        rect(self.pill.x - p.out, self.pill.y - self.gap - h, self.pill.w + 2.0 * p.out, h)
    }
}

/// One moment of the way: the pose and how fast it changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Moment {
    up: f32,
    out: f32,
    up_speed: f32,
    out_speed: f32,
}
impl Moment {
    fn pose(&self) -> Pose {
        Pose { up: self.up, out: self.out }
    }
}

const FRAME: f32 = 1.0 / 60.0;

/// From one pose to another: it rises first and spreads once there is something to spread, and on
/// the way back it draws in before it sinks. `k` is how large a pixel is.
fn travel(from: Moment, height: f32, wide: f32, k: f32) -> Vec<Moment> {
    const STEPS: usize = 8;
    let dt = FRAME / STEPS as f32;
    let open = height > 0.0;
    let mut m = from;
    let mut way = vec![m];
    while way.len() < 90 {
        for _ in 0..STEPS {
            let up_to = if open {
                height
            } else if m.out > wide * 0.16 {
                m.up.min(60.0 * k)
            } else {
                0.0
            };
            let out_to = if open && m.up > 18.0 * k { wide } else { 0.0 };
            m.up_speed += ((up_to - m.up) * 420.0 - m.up_speed * 32.0) * dt;
            m.up += m.up_speed * dt;
            m.out_speed += ((out_to - m.out) * 420.0 - m.out_speed * 32.0) * dt;
            m.out = (m.out + m.out_speed * dt).max(0.0);
        }
        way.push(m);
        let there = Pose { up: height, out: if open { wide } else { 0.0 } };
        let still = m.up_speed.abs() + m.out_speed.abs() < 4.0 * k;
        if still && (m.up - there.up).abs() < 0.3 * k && (m.out - there.out).abs() < 0.3 * k {
            way.push(Moment { up: there.up, out: there.out, ..Default::default() });
            break;
        }
    }
    way
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Outline(ID2D1Geometry);
impl IGeometrySource2D_Impl for Outline_Impl {}
impl IGeometrySource2DInterop_Impl for Outline_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(windows::Win32::Foundation::E_NOTIMPL.into())
    }
}
pub(crate) fn composed(gfx: &Gfx, p: &Path) -> Result<CompositionPath> {
    let g = p.geometry(&gfx.factory, (0.0, 0.0), 1.0, true)?;
    CompositionPath::Create(&IGeometrySource2D::from(Outline(g.cast()?)))
}

pub struct Blob {
    gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    body: ContainerVisual,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
    rim: ShapeVisual,
    shadows: [SpriteVisual; 2],
    /// Clipped to the silhouette; its origin is that of the window.
    pub content: ContainerVisual,
    pub above: ContainerVisual,
    outline: CompositionPathGeometry,
    edge: CompositionPathGeometry,
    form: Cell<Form>,
    way: RefCell<(Vec<Moment>, Instant, f32)>,
    height: Cell<f32>,
    /// The backdrop is a picture of the whole window.
    whole: Cell<bool>,
    shadow: Cell<(f32, f32)>,
}

impl Blob {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32), form: Form) -> Result<Blob> {
        let c = &gfx.compositor;
        let size = Vector2 { X: overlay.0, Y: overlay.1 };
        let (outline, edge) = (c.CreatePathGeometry()?, c.CreatePathGeometry()?);
        let root = c.CreateContainerVisual()?;
        let shadows = [c.CreateSpriteVisual()?, c.CreateSpriteVisual()?];
        let body = c.CreateContainerVisual()?;
        body.SetSize(size)?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&outline)?)?;
        let (backdrop, tint, content) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateContainerVisual()?);
        body.Children()?.InsertAtTop(&backdrop)?;
        body.Children()?.InsertAtTop(&tint)?;
        body.Children()?.InsertAtTop(&content)?;
        let rim = c.CreateShapeVisual()?;
        rim.SetSize(size)?;
        let line = c.CreateSpriteShapeWithGeometry(&edge)?;
        line.SetStrokeThickness(1.0)?;
        rim.Shapes()?.Append(&line)?;
        let above = c.CreateContainerVisual()?;
        let kids = root.Children()?;
        for s in &shadows {
            kids.InsertAtTop(s)?;
        }
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&rim)?;
        kids.InsertAtTop(&above)?;
        let b = Blob {
            gfx: gfx.clone(),
            root,
            body,
            backdrop,
            tint,
            rim,
            shadows,
            content,
            above,
            outline,
            edge,
            form: Cell::new(form),
            way: RefCell::new((vec![Moment::default()], Instant::now(), 1.0)),
            height: Cell::new(0.0),
            whole: Cell::new(false),
            shadow: Cell::new((0.0, 0.0)),
        };
        b.jump(Moment::default())?;
        Ok(b)
    }
    pub fn form(&self) -> Form {
        self.form.get()
    }
    /// Take on other measures. With a spring the outline flows there from `from`, which has them as they are seen now.
    pub fn reform(&self, form: Form, from: Option<(Form, Spring)>) -> Result<()> {
        if self.form.replace(form) == form {
            return Ok(());
        }
        let h = self.height.get();
        let m = Moment { up: h, out: if h > 0.0 { form.wide } else { 0.0 }, ..Default::default() };
        self.place_ground()?;
        self.jump(m)?;
        let Some((from, spring)) = from.filter(|(f, _)| *f != form) else { return Ok(()) };
        let time = spring.settle(0.004);
        let n = (time / FRAME).ceil().max(2.0) as usize;
        let c = &self.gfx.compositor;
        let linear = c.CreateLinearEasingFunction()?;
        let way: Vec<(f32, Form)> = (0..=n).map(|i| (i as f32 / n as f32, from.toward(&form, if i == n { 1.0 } else { spring.sample(0.0, 0.0, 1.0, i as f32 * FRAME).0 }))).collect();
        for (g, inset) in [(&self.outline, 0.0), (&self.edge, 0.5)] {
            let a = c.CreatePathKeyFrameAnimation()?;
            for (t, f) in &way {
                a.InsertKeyFrameWithEasingFunction(*t, &composed(&self.gfx, &f.outline(m.pose(), inset))?, &linear)?;
            }
            a.SetDuration(span(Duration::from_secs_f32(n as f32 * FRAME)))?;
            g.StartAnimation(h!("Path"), &a)?;
        }
        let (reach, drop) = self.shadow.get();
        for (i, v) in self.shadows.iter().enumerate() {
            let (at, size) = (c.CreateVector3KeyFrameAnimation()?, c.CreateVector2KeyFrameAnimation()?);
            for (t, f) in &way {
                let r = f.shadow_boxes(m.pose())[i].0;
                at.InsertKeyFrameWithEasingFunction(*t, Vector3 { X: r.x - reach, Y: r.y - reach + drop, Z: 0.0 }, &linear)?;
                size.InsertKeyFrameWithEasingFunction(*t, Vector2 { X: r.w + reach * 2.0, Y: r.h + reach * 2.0 }, &linear)?;
            }
            for a in [&at.cast::<KeyFrameAnimation>()?, &size.cast()?] {
                a.SetDuration(span(Duration::from_secs_f32(n as f32 * FRAME)))?;
            }
            v.StartAnimation(h!("Offset"), &at)?;
            v.StartAnimation(h!("Size"), &size)?;
        }
        Ok(())
    }
    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.rim.SetSize(s)?;
        self.body.SetSize(s)
    }
    pub fn style(&self, s: &GlassStyle, skin: &Skin) -> Result<()> {
        self.backdrop.SetBrush(&s.backdrop.brush(&self.gfx, skin)?)?;
        self.tint.SetBrush(&skin.tint_brush(&self.gfx)?)?;
        self.rim.Shapes()?.GetAt(0)?.cast::<CompositionSpriteShape>()?.SetStrokeBrush(&skin.rim_brush(&self.gfx)?)?;
        for v in &self.shadows {
            v.SetBrush(s.shadow())?;
        }
        self.shadow.set(s.reach());
        self.whole.set(matches!(s.backdrop, Backdrop::Wallpaper(_)));
        self.place_ground()?;
        self.jump(self.now())
    }
    /// The blur and the tint fill all the room there may ever be.
    fn place_ground(&self) -> Result<()> {
        let all = self.room();
        let (at, size) = if self.whole.get() {
            // It is drawn as if the sprite were the whole window.
            (Vector3::default(), self.rim.Size()?)
        } else {
            (Vector3 { X: all.x, Y: all.y, Z: 0.0 }, Vector2 { X: all.w, Y: all.h })
        };
        self.backdrop.SetOffset(at)?;
        self.backdrop.SetSize(size)?;
        self.tint.SetOffset(Vector3 { X: all.x, Y: all.y, Z: 0.0 })?;
        self.tint.SetSize(Vector2 { X: all.w, Y: all.h })
    }
    /// Light of its own, which goes wherever the lower part goes.
    pub fn halo(&self) -> Result<Halo> {
        Halo::new(&self.gfx, &self.shadows[0], &self.content)
    }
    pub fn shine(&self, h: &Halo, s: &GlassStyle, glow: &Glow, pulse: &Pulse, band: usize, strength: f32) -> Result<()> {
        h.follow(&self.shadows[0], s, glow, pulse, band, strength)
    }
    /// Swell and settle again, because something has become part of it.
    pub fn throb(&self, on: Option<Spring>) -> Result<()> {
        let r = self.form.get().bar;
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, Some(1.03), 1.0, on, Duration::ZERO)
    }
    /// Give way a little under the finger.
    pub fn press(&self, down: bool, on: Option<Spring>) -> Result<()> {
        let r = self.form.get().bar;
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, None, if down { 0.965 } else { 1.0 }, on, Duration::ZERO)
    }
    /// All the room it may ever take.
    fn room(&self) -> Rect {
        let f = self.form.get();
        let up = f.pill.w * 2.6;
        // A spring goes a little too far, and other islands come and go.
        let spare = f.pill.h;
        let left = (f.pill.x - f.wide * 1.2).min(f.bar.x - spare);
        let right = (f.pill.right() + f.wide * 1.2).max(f.bar.right() + spare);
        rect(left, f.pill.y - up, right - left, f.pill.h + up)
    }
    fn now(&self) -> Moment {
        let way = self.way.borrow();
        let at = way.1.elapsed().as_secs_f32() / (FRAME * way.2);
        let i = (at as usize).min(way.0.len() - 1);
        let (a, b, t) = (way.0[i], way.0[(i + 1).min(way.0.len() - 1)], (at - i as f32).clamp(0.0, 1.0));
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Moment { up: mix(a.up, b.up), out: mix(a.out, b.out), up_speed: mix(a.up_speed, b.up_speed), out_speed: mix(a.out_speed, b.out_speed) }
    }
    pub fn settled(&self) -> bool {
        let way = self.way.borrow();
        way.1.elapsed().as_secs_f32() >= way.0.len() as f32 * FRAME * way.2
    }
    /// Where the card ends up.
    pub fn card(&self) -> Rect {
        let f = self.form.get();
        f.card(Pose { up: self.height.get(), out: f.wide })
    }
    pub fn open(&self) -> bool {
        self.height.get() > 0.0
    }
    fn jump(&self, m: Moment) -> Result<()> {
        *self.way.borrow_mut() = (vec![m], Instant::now(), 1.0);
        let f = self.form.get();
        let c = &self.gfx.compositor;
        // A value set after an animation can get lost, see `put`. One that stands still does not.
        let moment = span(Duration::from_millis(1));
        for (g, inset) in [(&self.outline, 0.0), (&self.edge, 0.5)] {
            let to = composed(&self.gfx, &f.outline(m.pose(), inset))?;
            g.SetPath(&to)?;
            let a = c.CreatePathKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, &to)?;
            a.InsertKeyFrame(1.0, &to)?;
            a.SetDuration(moment)?;
            g.StartAnimation(h!("Path"), &a)?;
        }
        let (reach, drop) = self.shadow.get();
        for (v, (r, a)) in self.shadows.iter().zip(f.shadow_boxes(m.pose())) {
            let (at, size) = (c.CreateVector3KeyFrameAnimation()?, c.CreateVector2KeyFrameAnimation()?);
            for t in [0.0, 1.0] {
                at.InsertKeyFrame(t, Vector3 { X: r.x - reach, Y: r.y - reach + drop, Z: 0.0 })?;
                size.InsertKeyFrame(t, Vector2 { X: r.w + reach * 2.0, Y: r.h + reach * 2.0 })?;
            }
            at.SetDuration(moment)?;
            size.SetDuration(moment)?;
            v.StartAnimation(h!("Offset"), &at)?;
            v.StartAnimation(h!("Size"), &size)?;
            put(v, h!("Opacity"), a)?;
        }
        Ok(())
    }
    /// Open to a card so high, or close with 0. `pace` stretches time; `None` jumps there. `k`: the size of a pixel.
    pub fn grow(&self, height: f32, pace: Option<f32>, k: f32) -> Result<Duration> {
        let f = self.form.get();
        let up = if height > 0.0 { height + f.gap } else { 0.0 };
        if self.height.replace(up) == up {
            return Ok(Duration::ZERO);
        }
        let Some(pace) = pace else {
            self.jump(Moment { up, out: if up > 0.0 { f.wide } else { 0.0 }, ..Default::default() })?;
            return Ok(Duration::ZERO);
        };
        let way = travel(self.now(), up, f.wide, k);
        let c = &self.gfx.compositor;
        let time = Duration::from_secs_f32((way.len() - 1) as f32 * FRAME * pace);
        let last = (way.len() - 1) as f32;
        let linear = c.CreateLinearEasingFunction()?;
        for (g, inset) in [(&self.outline, 0.0), (&self.edge, 0.5)] {
            let a = c.CreatePathKeyFrameAnimation()?;
            for (i, m) in way.iter().enumerate() {
                a.InsertKeyFrameWithEasingFunction(i as f32 / last, &composed(&self.gfx, &f.outline(m.pose(), inset))?, &linear)?;
            }
            a.SetDuration(span(time))?;
            g.StartAnimation(h!("Path"), &a)?;
        }
        let (reach, drop) = self.shadow.get();
        for (n, v) in self.shadows.iter().enumerate() {
            let (at, size, fade) = (c.CreateVector3KeyFrameAnimation()?, c.CreateVector2KeyFrameAnimation()?, c.CreateScalarKeyFrameAnimation()?);
            for (i, m) in way.iter().enumerate() {
                let (r, a) = f.shadow_boxes(m.pose())[n];
                let t = i as f32 / last;
                at.InsertKeyFrameWithEasingFunction(t, Vector3 { X: r.x - reach, Y: r.y - reach + drop, Z: 0.0 }, &linear)?;
                size.InsertKeyFrameWithEasingFunction(t, Vector2 { X: r.w + reach * 2.0, Y: r.h + reach * 2.0 }, &linear)?;
                fade.InsertKeyFrameWithEasingFunction(t, a, &linear)?;
            }
            at.SetDuration(span(time))?;
            size.SetDuration(span(time))?;
            fade.SetDuration(span(time))?;
            v.StartAnimation(h!("Offset"), &at)?;
            v.StartAnimation(h!("Size"), &size)?;
            v.StartAnimation(h!("Opacity"), &fade)?;
        }
        *self.way.borrow_mut() = (way, Instant::now(), pace);
        Ok(time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::Step;

    const FORM: Form = Form { pill: rect(76.0, 256.0, 248.0, 48.0), bar: rect(76.0, 256.0, 248.0, 48.0), wide: 76.0, gap: 8.0, pill_radius: 24.0, card_radius: 24.0 };

    fn shape(p: &Path) -> Vec<std::mem::Discriminant<Step>> {
        p.steps.iter().map(std::mem::discriminant).collect()
    }
    #[test]
    fn every_pose_has_the_same_commands_and_stays_in_its_box() {
        let rest = shape(&FORM.outline(Pose::default(), 0.0));
        for radius in [0.0, 6.0, 24.0, 32.0] {
            let f = Form { pill_radius: f32::min(radius, 24.0), card_radius: radius, ..FORM };
            for up in 0..40 {
                for out in 0..20 {
                    let p = Pose { up: up as f32 * 6.0, out: out as f32 * 4.0 };
                    let o = f.outline(p, 0.0);
                    assert_eq!(shape(&o), rest);
                    let b = o.bounds();
                    let beyond = if up > 0 { p.out } else { 0.0 };
                    let want = rect(f.pill.x - beyond, f.pill.y - p.up, f.pill.w + 2.0 * beyond, f.pill.h + p.up);
                    assert!((b.x - want.x).abs() < 0.01 && (b.y - want.y).abs() < 0.01 && (b.w - want.w).abs() < 0.01 && (b.h - want.h).abs() < 0.01, "{p:?} {b:?} {want:?}");
                }
            }
        }
    }
    #[test]
    fn with_more_glass_beside_it_the_ends_stay_where_they_are() {
        let rest = shape(&FORM.outline(Pose::default(), 0.0));
        for bar in [rect(76.0, 256.0, 448.0, 48.0), rect(20.0, 256.0, 304.0, 48.0), rect(20.0, 256.0, 504.0, 48.0)] {
            let f = Form { bar, ..FORM };
            assert_eq!(f.outline(Pose::default(), 0.0).bounds(), bar);
            for up in 0..40 {
                for out in 0..20 {
                    let p = Pose { up: up as f32 * 6.0, out: out as f32 * 4.0 };
                    let o = f.outline(p, 0.0);
                    assert_eq!(shape(&o), rest);
                    let beyond = if up > 0 { p.out } else { 0.0 };
                    let (b, c) = (o.bounds(), rect(f.pill.x - beyond, f.pill.y - p.up, f.pill.w + 2.0 * beyond, 1.0));
                    let (x, right) = (bar.x.min(c.x), bar.right().max(c.right()));
                    assert!((b.x - x).abs() < 0.01 && (b.right() - right).abs() < 0.01 && (b.y - c.y).abs() < 0.01 && (b.bottom() - bar.bottom()).abs() < 0.01, "{p:?} {b:?}");
                }
            }
        }
    }
    #[test]
    fn at_rest_it_is_the_pill_and_open_it_has_the_full_card() {
        assert_eq!(FORM.outline(Pose::default(), 0.0).bounds(), FORM.pill);
        let open = Pose { up: 100.0, out: 76.0 };
        assert_eq!(FORM.card(open), rect(0.0, 156.0, 400.0, 92.0));
    }
    #[test]
    fn the_way_there_and_back_is_short_and_ends_exactly() {
        let there = travel(Moment::default(), 150.0, 76.0, 1.0);
        let end = *there.last().unwrap();
        assert_eq!(end.pose(), Pose { up: 150.0, out: 76.0 });
        assert!(there.len() < 45, "{} frames", there.len());
        let back = travel(end, 0.0, 76.0, 1.0);
        assert_eq!(back.last().unwrap().pose(), Pose::default());
        assert!(back.len() < 60, "{} frames", back.len());
        // Turning around halfway starts from where it is.
        let half = there[8];
        assert_eq!(travel(half, 0.0, 76.0, 1.0)[0], half);
    }
}
