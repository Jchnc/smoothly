//! Glass that grows out of itself: a pill, and above it a wider card, joined into one silhouette by
//! two hollow curves. It is told as if it stood on the lower edge of the screen, and is turned to the one it stands
//! on where it is drawn. The outline is worked out here for every step of the way and handed over as
//! key frames, so it goes on moving when the program is busy.
use crate::gfx::Gfx;
use crate::glass::{scale, span, Backdrop, GlassStyle, Skin};
use crate::path::Path;
use smoothly_motion::Spring;
use smoothly_shapes::{rect, Edge, Rect};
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
    /// How far the open card is moved to the right of the middle of the pill, or to the left. It never leaves the pill.
    pub lean: f32,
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
        let (ol, or) = self.sides(out);
        let fillet = |out: f32| (self.gap + inset * 2.0).min(out / 2.0).min(bottom - r0 - sill).max(0.0);
        let corner = |out: f32| rt.min(out - fillet(out)).min(sill - top - rt).max(0.0);
        let (rl, rr) = (corner(ol), corner(or));
        let (l, r) = (left - ol, right + or);
        // Next to more glass the card has nothing to stand on until it is there: it starts out flat.
        let (more_left, more_right) = (start < left, end > right);
        let least = |more: bool, q: f32| if more { q.min(up / 2.0) } else { q };
        let (tl, tr) = (least(more_left, rt), least(more_right, rt));
        // One side of the way down, from the card to the bottom: where the neck ends, its hollow foot, and the corner of the shelf.
        let foot = |more: bool| if more { (self.gap + inset * 2.0).min((shelf - sill).max(0.0)) } else { 0.0 };
        // Both hollows of the neck share the gap.
        let (fl, fr) = (foot(more_left) / 2.0, foot(more_right) / 2.0);
        let (hl, hr) = (if more_left { fillet(ol).min(fl) } else { fillet(ol) }, if more_right { fillet(or).min(fr) } else { fillet(or) });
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
        let p = Path::new().move_to(l + tl, top).line_to(r - tr, top).quarter(r, top + tr, true).line_to(r, sill - rr).quarter(r - rr, sill, true);
        let p = down(p).line_to(end, bottom - r0).quarter(end - r0, bottom, true).line_to(start + r0, bottom).quarter(start, bottom - r0, true);
        up_again(p).line_to(l + rl, sill).quarter(l, sill - rl, true).line_to(l, top + tl).quarter(l + tl, top, true).close()
    }
    /// How far the card reaches past the pill on either side, when it has opened so far.
    fn sides(&self, out: f32) -> (f32, f32) {
        let lean = if self.wide > 0.0 { (self.lean / self.wide).clamp(-1.0, 1.0) * out } else { 0.0 };
        (out - lean, out + lean)
    }
    fn shadow_boxes(&self, p: Pose) -> [(Rect, f32); 2] {
        let card = self.card(p);
        [(self.bar, 1.0), (if card.h > 1.0 { card } else { self.bar }, (card.h / (self.pill.h * 1.2)).min(1.0))]
    }
    /// Without anything beside it or grown out of it.
    fn plain(self, bar: Rect) -> Form {
        Form { pill: bar, bar, ..self }
    }
    /// So far on the way to another one.
    fn toward(&self, to: &Form, t: f32) -> Form {
        let mix = |a: Rect, b: Rect| rect(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.w + (b.w - a.w) * t, a.h + (b.h - a.h) * t);
        // The ends never get closer than the pill between them.
        let (pill, bar) = (mix(self.pill, to.pill), mix(self.bar, to.bar));
        let (x, right) = (bar.x.min(pill.x), bar.right().max(pill.right()));
        let one = |a: f32, b: f32| (a + (b - a) * t).max(0.0);
        Form {
            pill,
            bar: rect(x, bar.y, right - x, bar.h),
            wide: one(self.wide, to.wide),
            lean: self.lean + (to.lean - self.lean) * t,
            gap: one(self.gap, to.gap),
            pill_radius: one(self.pill_radius, to.pill_radius),
            card_radius: one(self.card_radius, to.card_radius),
        }
    }
    fn card(&self, p: Pose) -> Rect {
        let h = (p.up - self.gap).max(0.0);
        rect(self.pill.x - self.sides(p.out).0, self.pill.y - self.gap - h, self.pill.w + 2.0 * p.out, h)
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

pub(crate) const FRAME: f32 = 1.0 / 60.0;

/// How many steps a spring takes until nobody sees it move any more.
pub(crate) fn frames(s: &Spring) -> usize {
    // One without any bounce creeps up on its target.
    let creeps = if s.zeta < 1.0 { 1.0 } else { 1.35 };
    (s.settle(0.001) * creeps / FRAME).ceil().max(2.0) as usize
}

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

type Way = (Vec<(Moment, Form)>, Instant, f32);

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
    edge_line: CompositionPathGeometry,
    /// The edge it stands on, and how large the screen is.
    edge: Cell<Edge>,
    size: Cell<(f32, f32)>,
    form: Cell<Form>,
    /// What it goes through, from when on, and how much longer a step takes than usual.
    way: RefCell<Way>,
    height: Cell<f32>,
    /// It is on its way across the screen.
    roams: Cell<bool>,
    /// The backdrop is a picture of the whole window.
    whole: Cell<bool>,
    shadow: Cell<(f32, f32)>,
}

impl Blob {
    pub fn new(gfx: &Rc<Gfx>, overlay: (f32, f32), edge: Edge, form: Form) -> Result<Blob> {
        let c = &gfx.compositor;
        let size = Vector2 { X: overlay.0, Y: overlay.1 };
        let (outline, edge_line) = (c.CreatePathGeometry()?, c.CreatePathGeometry()?);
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
        let line = c.CreateSpriteShapeWithGeometry(&edge_line)?;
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
            edge_line,
            edge: Cell::new(edge),
            size: Cell::new(overlay),
            form: Cell::new(form),
            way: RefCell::new((vec![(Moment::default(), form)], Instant::now(), 1.0)),
            height: Cell::new(0.0),
            roams: Cell::new(false),
            whole: Cell::new(false),
            shadow: Cell::new((0.0, 0.0)),
        };
        b.jump(Moment::default(), form)?;
        Ok(b)
    }
    pub fn form(&self) -> Form {
        self.form.get()
    }
    /// A place on the screen as the measures have it.
    pub fn flat(&self, r: Rect) -> Rect {
        self.edge.get().flat(r, self.size.get())
    }
    /// Where something is on the screen as it is.
    fn real(&self, r: Rect) -> Rect {
        self.edge.get().stand(r, self.size.get())
    }
    /// Stand on another edge from now on, without the card. Nothing moves: `at` is where the glass is seen on the screen.
    pub fn turn(&self, edge: Edge, at: Rect) -> Result<()> {
        self.edge.set(edge);
        let form = self.form.get();
        let form = form.plain(edge.flat(at, self.size.get()));
        self.form.set(form);
        self.height.set(0.0);
        self.roams.set(true);
        self.place_ground()?;
        self.jump(Moment::default(), form)
    }
    /// It has got to its new edge.
    pub fn arrive(&self) -> Result<()> {
        if self.roams.replace(false) {
            self.place_ground()?;
        }
        Ok(())
    }
    /// The glass as it is seen right now.
    pub fn seen(&self) -> Form {
        self.now().1
    }
    pub fn resize_overlay(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.size.set((w, h));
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
        let (m, f) = self.now();
        self.jump(m, f)
    }
    /// The blur and the tint fill all the room there may ever be.
    fn place_ground(&self) -> Result<()> {
        let (w, h) = self.size.get();
        let all = if self.roams.get() { rect(0.0, 0.0, w, h) } else { self.real(self.room()) };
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
    /// Swell and settle again, because something has become part of it.
    pub fn throb(&self, on: Option<Spring>) -> Result<()> {
        let r = self.real(self.form.get().bar);
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, Some(1.03), 1.0, on, Duration::ZERO)
    }
    /// Give way a little under the finger.
    pub fn press(&self, down: bool, on: Option<Spring>) -> Result<()> {
        let r = self.real(self.form.get().bar);
        self.root.SetCenterPoint(Vector3 { X: r.cx(), Y: r.cy(), Z: 0.0 })?;
        scale(&self.root, None, if down { 0.965 } else { 1.0 }, on, Duration::ZERO)
    }
    /// All the room it may ever take.
    fn room(&self) -> Rect {
        let f = self.form.get();
        let up = f.pill.h * 15.0;
        // A spring goes a little too far, and other islands come and go.
        let spare = f.pill.h;
        let most = f.wide * 1.2 + f.lean.abs() * 1.2;
        let left = (f.pill.x - most).min(f.bar.x - spare);
        let right = (f.pill.right() + most).max(f.bar.right() + spare);
        rect(left, f.pill.y - up, right - left, f.pill.h + up)
    }
    fn now(&self) -> (Moment, Form) {
        let way = self.way.borrow();
        let at = Instant::now().saturating_duration_since(way.1).as_secs_f32() / (FRAME * way.2);
        let i = (at as usize).min(way.0.len() - 1);
        let (a, b, t) = (way.0[i], way.0[(i + 1).min(way.0.len() - 1)], (at - i as f32).clamp(0.0, 1.0));
        let mix = |x: f32, y: f32| x + (y - x) * t;
        let (p, q) = (a.0, b.0);
        (Moment { up: mix(p.up, q.up), out: mix(p.out, q.out), up_speed: mix(p.up_speed, q.up_speed), out_speed: mix(p.out_speed, q.out_speed) }, a.1.toward(&b.1, t))
    }
    pub fn settled(&self) -> bool {
        let way = self.way.borrow();
        Instant::now().saturating_duration_since(way.1).as_secs_f32() >= way.0.len() as f32 * FRAME * way.2
    }
    /// Where the card ends up.
    pub fn card(&self) -> Rect {
        let f = self.form.get();
        f.card(Pose { up: self.height.get(), out: f.wide })
    }
    pub fn open(&self) -> bool {
        self.height.get() > 0.0
    }
    fn jump(&self, m: Moment, f: Form) -> Result<()> {
        // A value set after an animation can get lost, see `put`. One that stands still does not.
        for (g, inset) in [(&self.outline, 0.0), (&self.edge_line, 0.5)] {
            g.SetPath(&composed(&self.gfx, &self.drawn(f, m, inset))?)?;
        }
        self.play(vec![(m, f), (m, f)], 0.06, Duration::ZERO)
    }
    fn drawn(&self, f: Form, m: Moment, inset: f32) -> Path {
        f.outline(m.pose(), inset).stand(self.edge.get(), self.size.get())
    }
    /// Go through all of these, one after the other.
    fn play(&self, way: Vec<(Moment, Form)>, pace: f32, after: Duration) -> Result<()> {
        let c = &self.gfx.compositor;
        let last = (way.len() - 1) as f32;
        let time = span(Duration::from_secs_f32(last * FRAME * pace));
        let linear = c.CreateLinearEasingFunction()?;
        // Whatever moves waits where it is until it sets out.
        let run = |o: &CompositionObject, name: &HSTRING, a: KeyFrameAnimation| -> Result<()> {
            a.SetDuration(time)?;
            if !after.is_zero() {
                a.SetDelayTime(span(after))?;
                a.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            }
            o.StartAnimation(name, &a)
        };
        for (g, inset) in [(&self.outline, 0.0), (&self.edge_line, 0.5)] {
            let a = c.CreatePathKeyFrameAnimation()?;
            for (i, (m, f)) in way.iter().enumerate() {
                a.InsertKeyFrameWithEasingFunction(i as f32 / last, &composed(&self.gfx, &self.drawn(*f, *m, inset))?, &linear)?;
            }
            run(&g.cast()?, h!("Path"), a.cast()?)?;
        }
        let (reach, drop) = self.shadow.get();
        for (n, v) in self.shadows.iter().enumerate() {
            let (at, size, fade) = (c.CreateVector3KeyFrameAnimation()?, c.CreateVector2KeyFrameAnimation()?, c.CreateScalarKeyFrameAnimation()?);
            for (i, (m, f)) in way.iter().enumerate() {
                let (r, a) = f.shadow_boxes(m.pose())[n];
                let (r, t) = (self.real(r), i as f32 / last);
                at.InsertKeyFrameWithEasingFunction(t, Vector3 { X: r.x - reach, Y: r.y - reach + drop, Z: 0.0 }, &linear)?;
                size.InsertKeyFrameWithEasingFunction(t, Vector2 { X: r.w + reach * 2.0, Y: r.h + reach * 2.0 }, &linear)?;
                fade.InsertKeyFrameWithEasingFunction(t, a, &linear)?;
            }
            let v = v.cast()?;
            run(&v, h!("Offset"), at.cast()?)?;
            run(&v, h!("Size"), size.cast()?)?;
            run(&v, h!("Opacity"), fade.cast()?)?;
        }
        *self.way.borrow_mut() = (way, Instant::now() + after, pace);
        Ok(())
    }
    /// Take on these measures and open so far above the pill, both at once and from what is seen now, or from other
    /// measures. With 0 it closes. `on`: the spring of the measures, and how much longer
    /// than usual opening takes; without it all of it is there at once. `k`: the size of a pixel.
    pub fn go(&self, form: Form, up: f32, from: Option<Form>, on: Option<(Spring, f32)>, k: f32, after: Duration) -> Result<()> {
        if self.height.get() == up && self.form.get() == form && from.is_none_or(|f| f == form) {
            return Ok(());
        }
        let (m, seen) = self.now();
        let from = from.unwrap_or(seen);
        self.form.set(form);
        self.height.set(up);
        self.place_ground()?;
        let end = Moment { up, out: if up > 0.0 { form.wide } else { 0.0 }, ..Default::default() };
        let Some((spring, pace)) = on.filter(|_| from != form || m != end) else { return self.jump(end, form) };
        let opens = if m == end { vec![end] } else { travel(m, up, form.wide, k) };
        let glides = if from == form { 0 } else { (frames(&spring) as f32 / pace).ceil() as usize };
        let n = glides.max(opens.len() - 1).max(1);
        let way = (0..=n).map(|i| {
            let share = if i >= glides { 1.0 } else { spring.sample(0.0, 0.0, 1.0, i as f32 * FRAME * pace).0 };
            (opens[i.min(opens.len() - 1)], from.toward(&form, share))
        });
        self.play(way.collect(), pace, after)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::Step;

    const FORM: Form = Form { pill: rect(76.0, 256.0, 248.0, 48.0), bar: rect(76.0, 256.0, 248.0, 48.0), wide: 76.0, lean: 0.0, gap: 8.0, pill_radius: 24.0, card_radius: 24.0 };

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
    fn a_card_at_the_end_of_the_screen_leans_the_other_way() {
        let rest = shape(&FORM.outline(Pose::default(), 0.0));
        for lean in [-76.0, -30.0, 30.0, 76.0] {
            let f = Form { lean, ..FORM };
            for up in 1..40 {
                for out in 0..20 {
                    let p = Pose { up: up as f32 * 6.0, out: out as f32 * 4.0 };
                    let (o, by) = (f.outline(p, 0.0), lean / 76.0 * p.out);
                    let (b, x, w) = (o.bounds(), 76.0 - p.out + by, 248.0 + 2.0 * p.out);
                    assert!(shape(&o) == rest && (b.x - x).abs() < 0.01 && (b.w - w).abs() < 0.01, "{p:?} {b:?}");
                }
            }
            assert_eq!(f.card(Pose { up: 100.0, out: 76.0 }).x, lean);
        }
    }
    #[test]
    fn a_spring_is_followed_until_it_is_there() {
        for zeta in [0.78, 0.82, 1.0] {
            let s = Spring::new(18.0, zeta);
            assert!((1.0 - s.sample(0.0, 0.0, 1.0, frames(&s) as f32 * FRAME).0).abs() < 0.0015);
        }
    }
    #[test]
    fn a_tongue_is_as_wide_as_what_it_comes_out_of() {
        let bar = rect(20.0, 256.0, 504.0, 48.0);
        let f = Form { bar, wide: 0.0, ..FORM };
        let rest = shape(&f.outline(Pose::default(), 0.0));
        for up in 1..200 {
            let o = f.outline(Pose { up: up as f32, out: 0.0 }, 0.0);
            assert_eq!((shape(&o), o.bounds()), (rest.clone(), rect(20.0, 256.0 - up as f32, 504.0, 48.0 + up as f32)));
        }
        let half = FORM.toward(&f, 0.5);
        assert_eq!((half.wide, half.bar), (38.0, rect(48.0, 256.0, 376.0, 48.0)));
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
