//! Small things that keep moving on their own: bars that dance, a wave that flows, columns that
//! rise. The compositor runs them; the program only says when something changes. Physical pixels.
use crate::blob::composed;
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, put, scale, span, ui_color};
use crate::painter::TextStyle;
use crate::parts::Frame;
use crate::path::Path;
use smoothly_motion::Spring;
use smoothly_shapes::color::Color;
use smoothly_shapes::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}
fn brush(gfx: &Gfx, c: Color) -> Result<CompositionColorBrush> {
    gfx.compositor.CreateColorBrushWithColor(ui_color(c))
}

/// A short line that grows, fills up, or goes to and fro while nobody knows how far it is.
pub struct Line {
    pub visual: ContainerVisual,
    track: Frame,
    full: Frame,
    size: (f32, f32),
}
/// What it is to look like. Sizes are pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineLook {
    pub wide: f32,
    pub radius: f32,
    /// How much of it is full. Not there: all of it.
    pub share: Option<f32>,
    pub busy: bool,
    pub color: Color,
    pub track: Color,
}
impl Line {
    pub fn new(gfx: &Gfx, r: Rect) -> Result<Line> {
        let visual = gfx.compositor.CreateContainerVisual()?;
        let clear = Color::WHITE.alpha(0.0);
        let size = (r.w.max(r.h), r.w.min(r.h));
        let (track, full) = (Frame::new(gfx, size, 0.0, clear)?, Frame::new(gfx, size, 0.0, clear)?);
        visual.Children()?.InsertAtTop(&track.visual)?;
        visual.Children()?.InsertAtTop(&full.visual)?;
        let line = Line { visual, track, full, size };
        line.place(r)?;
        Ok(line)
    }
    /// Where it goes. A place that is higher than wide has it stand on its end, beginning at the top.
    pub fn place(&self, r: Rect) -> Result<()> {
        let upright = r.h > r.w;
        self.visual.SetRotationAngleInDegrees(if upright { 90.0 } else { 0.0 })?;
        self.visual.SetOffset(if upright { v3(r.right(), r.y) } else { v3(r.x, r.y) })
    }
    pub fn set(&self, gfx: &Gfx, l: LineLook, on: Option<Spring>, time: Duration) -> Result<()> {
        let (w, h) = self.size;
        let all = rect(((w - l.wide) / 2.0).round(), 0.0, l.wide.round(), h);
        self.track.color(gfx, l.track)?;
        self.full.color(gfx, l.color)?;
        if l.share.is_some() || l.busy {
            // It comes out of the line that was there.
            if let (None, Some(r)) = (self.track.at(), self.full.at().filter(|r| r.w > 0.0)) {
                self.track.go(r, l.radius, None, time)?;
            }
            self.track.go(all, l.radius, on, time)?;
        } else {
            self.track.hide(time)?;
        }
        if l.busy && on.is_some() {
            let part = rect(all.x, 0.0, (all.w * 0.4).round(), h);
            return self.full.sway(part, all.right() - part.w, l.radius, Duration::from_millis(1700));
        }
        let share = l.share.unwrap_or(if l.busy { 0.4 } else { 1.0 });
        self.full.go(rect(all.x, 0.0, (all.w * share).clamp(h, all.w.max(h)), h), l.radius, on, time)
    }
}

/// A little sign at the corner of an icon: a dot, or a number that makes it wider. It grows out of its own middle, and
/// everything it can become is one shape that changes.
pub struct Badge {
    pub visual: ContainerVisual,
    full: Frame,
    words: Layer,
    says: RefCell<String>,
    there: Cell<bool>,
}
/// Sizes are units, `k` pixels each.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BadgeLook<'a> {
    /// Nothing in it: a dot.
    pub words: &'a str,
    pub wide: f32,
    pub k: f32,
    pub color: Color,
    pub on: Color,
}
/// How large the place for one is.
pub const BADGE: (f32, f32) = (24.0, 18.0);
const BADGE_TALL: f32 = 14.0;
const BADGE_DOT: f32 = 8.0;
const BADGE_EDGE: f32 = 2.0;
pub const BADGE_TEXT: f32 = 9.5;
/// Where it lies within its place. A number grows to the left, away from what is beside the icon.
pub fn badge(words: &str, wide: f32) -> Rect {
    let (right, middle) = (BADGE.0 - BADGE_EDGE, BADGE.1 / 2.0);
    if words.is_empty() {
        let (x, half) = (right - BADGE_TALL / 2.0, BADGE_DOT / 2.0);
        return rect(x - half, middle - half, BADGE_DOT, BADGE_DOT);
    }
    let w = (wide + 7.0).clamp(BADGE_TALL, right - BADGE_EDGE);
    rect(right - w, middle - BADGE_TALL / 2.0, w, BADGE_TALL)
}
/// What it takes out of the icon below it, so that the two are apart on any ground.
pub fn badge_edge(r: Rect) -> Rect {
    r.inset(-BADGE_EDGE, -BADGE_EDGE)
}
impl Badge {
    pub fn new(gfx: &Rc<Gfx>, k: f32) -> Result<Badge> {
        let visual = gfx.compositor.CreateContainerVisual()?;
        let size = ((BADGE.0 * k).ceil(), (BADGE.1 * k).ceil());
        visual.SetSize(v2(size.0, size.1))?;
        visual.SetCenterPoint(v3((BADGE.0 - BADGE_EDGE - BADGE_TALL / 2.0) * k, BADGE.1 / 2.0 * k))?;
        visual.SetOpacity(0.0)?;
        let clear = Color::WHITE.alpha(0.0);
        let (full, words) = (Frame::new(gfx, size, 0.0, clear)?, gfx.layer()?);
        for v in [full.visual.cast::<Visual>()?, words.visual.cast()?] {
            visual.Children()?.InsertAtTop(&v)?;
        }
        Ok(Badge { visual, full, words, says: RefCell::default(), there: Cell::new(false) })
    }
    pub fn place(&self, r: Rect) -> Result<()> {
        self.visual.SetOffset(v3(r.x, r.y))
    }
    /// The picture of the words was lost with the graphics card.
    pub fn stale(&self) -> bool {
        self.there.get() && self.words.stale()
    }
    /// `time` is zero for one that has always been there.
    pub fn set(&self, gfx: &Gfx, look: Option<BadgeLook>, on: Option<Spring>, time: Duration) -> Result<()> {
        let on = on.filter(|_| !time.is_zero());
        let Some(l) = look else {
            if self.there.replace(false) {
                scale(&self.visual, None, if on.is_some() { 0.2 } else { 1.0 }, on, Duration::ZERO)?;
                fade(&self.visual, None, 0.0, time, Duration::ZERO)?;
            }
            return Ok(());
        };
        let was = self.there.replace(true);
        let at = badge(l.words, l.wide);
        // Round at any size: nothing of it is on a whole unit when the screen is at 125 %.
        let px = |r: Rect| rect(r.x * l.k, r.y * l.k, r.w * l.k, r.h * l.k);
        self.full.color(gfx, l.color)?;
        self.full.go(px(at), at.h / 2.0 * l.k, on.filter(|_| was), Duration::ZERO)?;
        let other = self.says.replace(l.words.to_string()) != l.words;
        if other || !was || self.words.stale() {
            self.words.paint(BADGE.0, BADGE.1, l.k, |p| p.text(l.words, at, TextStyle::new(BADGE_TEXT, 700, l.on).center()))?;
            fade(&self.words.visual, (was && other).then_some(0.0), 1.0, time, Duration::ZERO)?;
        }
        if !was {
            scale(&self.visual, on.map(|_| 0.2), 1.0, on, Duration::ZERO)?;
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        } else if other && on.is_some() {
            // One more: it jumps a little, so it is noticed.
            scale(&self.visual, Some(1.22), 1.0, on, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// How high each bar of the wave stands at one end of its swing.
pub const SWING: [f32; 7] = [0.5, 0.9, 0.6, 1.0, 0.45, 0.8, 0.55];

/// Bars that dance while something plays, and lie flat while it does not.
pub struct Dance {
    pub visual: ContainerVisual,
    bars: Vec<(ShapeVisual, CompositionSpriteShape)>,
}
impl Dance {
    pub fn new(gfx: &Gfx, r: Rect, k: f32) -> Result<Dance> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        let (w, step) = ((2.5 * k).round().max(2.0), (r.w / SWING.len() as f32).max(1.0));
        let mut bars = vec![];
        for i in 0..SWING.len() {
            let v = c.CreateShapeVisual()?;
            v.SetSize(v2(w, r.h))?;
            v.SetOffset(v3((i as f32 * step).round(), 0.0))?;
            v.SetCenterPoint(v3(0.0, r.h / 2.0))?;
            let g = c.CreateRoundedRectangleGeometry()?;
            g.SetSize(v2(w, r.h))?;
            g.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
            let s = c.CreateSpriteShapeWithGeometry(&g)?;
            v.Shapes()?.Append(&s)?;
            visual.Children()?.InsertAtTop(&v)?;
            bars.push((v, s));
        }
        Ok(Dance { visual, bars })
    }
    pub fn set(&self, gfx: &Gfx, on: bool, moving: bool, col: Color) -> Result<()> {
        let c = &gfx.compositor;
        for (i, (v, s)) in self.bars.iter().enumerate() {
            s.SetFillBrush(&brush(gfx, col)?)?;
            if !on || !moving {
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertKeyFrame(1.0, if on { SWING[i] } else { 0.2 })?;
                a.SetDuration(span(Duration::from_millis(220)))?;
                v.StartAnimation(h!("Scale.Y"), &a)?;
                continue;
            }
            let swing = c.CreateCubicBezierEasingFunction(v2(0.42, 0.0), v2(0.58, 1.0))?;
            let a = c.CreateScalarKeyFrameAnimation()?;
            // Each begins somewhere else in its swing, so they never move as one.
            let (high, low, at) = (SWING[i], 0.4, (i as f32 * 0.23).fract());
            let mid = high + (low - high) * at;
            a.InsertKeyFrame(0.0, mid)?;
            a.InsertKeyFrameWithEasingFunction((1.0 - at) / 2.0, low, &swing)?;
            a.InsertKeyFrameWithEasingFunction(1.0 - at / 2.0, high, &swing)?;
            a.InsertKeyFrameWithEasingFunction(1.0, mid, &swing)?;
            a.SetDuration(span(Duration::from_millis(2000)))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            v.StartAnimation(h!("Scale.Y"), &a)?;
        }
        Ok(())
    }
}

/// The played part of a song: a wave that flows, and is a straight line while paused.
pub struct Flow {
    pub visual: ContainerVisual,
    line: ShapeVisual,
    geometry: CompositionPathGeometry,
    clip: InsetClip,
    width: f32,
    k: f32,
    height: f32,
    waving: std::cell::Cell<Option<bool>>,
}
/// How long one wave is.
const WAVE: f32 = 24.0;

/// `waves` waves from the left, as high as `lift` each way.
pub fn sine(waves: usize, lift: f32, k: f32, y: f32) -> Path {
    let mut p = Path::new().move_to(0.0, y);
    let half = WAVE * k / 2.0;
    for i in 0..waves * 2 {
        let (x, up) = (i as f32 * half, if i % 2 == 0 { -lift } else { lift });
        p = p.curve_to((x + half * 0.364, y + up), (x + half * 0.636, y + up), (x + half, y));
    }
    p
}

impl Flow {
    pub fn new(gfx: &Gfx, r: Rect, k: f32, col: Color) -> Result<Flow> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        let clip = c.CreateInsetClip()?;
        visual.SetClip(&clip)?;
        let line = c.CreateShapeVisual()?;
        let waves = (r.w / (WAVE * k)).ceil() as usize + 2;
        line.SetSize(v2(waves as f32 * WAVE * k, r.h))?;
        let geometry = c.CreatePathGeometryWithPath(&composed(gfx, &sine(waves, 0.0, k, r.h / 2.0))?)?;
        let s = c.CreateSpriteShapeWithGeometry(&geometry)?;
        s.SetStrokeThickness(3.0 * k)?;
        s.SetStrokeBrush(&brush(gfx, col)?)?;
        line.Shapes()?.Append(&s)?;
        visual.Children()?.InsertAtTop(&line)?;
        Ok(Flow { visual, line, geometry, clip, width: r.w, k, height: r.h, waving: Default::default() })
    }
    /// How much of it is there, 0–1.
    pub fn reach(&self, share: f32) -> Result<()> {
        self.clip.SetRightInset(self.width * (1.0 - share.clamp(0.0, 1.0)))
    }
    pub fn wave(&self, gfx: &Gfx, on: bool) -> Result<()> {
        if self.waving.replace(Some(on)) == Some(on) {
            return Ok(());
        }
        let c = &gfx.compositor;
        let waves = (self.width / (WAVE * self.k)).ceil() as usize + 2;
        let a = c.CreatePathKeyFrameAnimation()?;
        let lift = if on { 5.0 * self.k } else { 0.0 };
        a.InsertKeyFrame(1.0, &composed(gfx, &sine(waves, lift, self.k, self.height / 2.0))?)?;
        a.SetDuration(span(Duration::from_millis(400)))?;
        self.geometry.StartAnimation(h!("Path"), &a)?;
        if on {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(0.0, 0.0)?;
            a.InsertKeyFrameWithEasingFunction(1.0, -WAVE * self.k, &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(span(Duration::from_millis(1300)))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            self.line.StartAnimation(h!("Offset.X"), &a)
        } else {
            put(&self.line, h!("Offset.X"), 0.0)
        }
    }
}

/// Columns side by side that glide to their heights.
pub struct Columns {
    pub visual: ShapeVisual,
    bars: Vec<(CompositionRoundedRectangleGeometry, CompositionSpriteShape)>,
    size: (f32, f32),
}
/// One column: its place within `w`, and how wide it is.
pub fn column(i: usize, n: usize, w: f32, gap: f32) -> (f32, f32) {
    let each = (w - gap * (n as f32 - 1.0)) / n as f32;
    let x = (i as f32 * (each + gap)).round();
    (x, ((i as f32 * (each + gap)) + each).round() - x)
}
impl Columns {
    pub fn new(gfx: &Gfx, r: Rect, n: usize, gap: f32, radius: f32, track: Color) -> Result<Columns> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        let mut bars = vec![];
        for i in 0..n {
            let (x, w) = column(i, n, r.w, gap);
            let q = radius.min(w / 2.0);
            let make = |y: f32, h: f32| -> Result<_> {
                let g = c.CreateRoundedRectangleGeometry()?;
                g.SetCornerRadius(v2(q, q))?;
                g.SetOffset(v2(x, y))?;
                g.SetSize(v2(w, h))?;
                let s = c.CreateSpriteShapeWithGeometry(&g)?;
                visual.Shapes()?.Append(&s)?;
                Ok((g, s))
            };
            make(0.0, r.h)?.1.SetFillBrush(&brush(gfx, track)?)?;
            bars.push(make(r.h, 0.0)?);
        }
        Ok(Columns { visual, bars, size: (r.w, r.h) })
    }
    /// `values` 0–1, each with its colour. None is lower than `least` pixels.
    pub fn set(&self, gfx: &Gfx, values: &[(f32, Color)], least: f32, time: Duration) -> Result<()> {
        let c = &gfx.compositor;
        let ease = c.CreateCubicBezierEasingFunction(v2(0.3, 0.8), v2(0.3, 1.0))?;
        for ((g, s), (v, col)) in self.bars.iter().zip(values) {
            s.SetFillBrush(&brush(gfx, *col)?)?;
            let h = (v.clamp(0.0, 1.0) * self.size.1).max(least);
            for (name, to) in [(h!("Size.Y"), h), (h!("Offset.Y"), self.size.1 - h)] {
                if time.is_zero() {
                    put(g, name, to)?;
                    continue;
                }
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertKeyFrameWithEasingFunction(1.0, to, &ease)?;
                a.SetDuration(span(time))?;
                g.StartAnimation(name, &a)?;
            }
        }
        Ok(())
    }
}

/// Move one number of a shape there in some time, or at once.
fn glide(o: &impl Interface, name: &HSTRING, to: f32, time: Duration) -> Result<()> {
    if time.is_zero() {
        return put(o, name, to);
    }
    let o: CompositionObject = o.cast()?;
    let c = o.Compositor()?;
    let a = c.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &c.CreateCubicBezierEasingFunction(v2(0.3, 0.8), v2(0.3, 1.0))?)?;
    a.SetDuration(span(time))?;
    o.StartAnimation(name, &a)
}

/// The way around a box with round corners, clockwise from the middle of its upper edge, and `share` of all of it.
/// With corners of half its width it is a circle.
pub fn around(r: Rect, radius: f32, share: f32) -> Path {
    let q = radius.clamp(0.0, r.w.min(r.h) / 2.0);
    let (cx, l, t, right, b) = (r.cx(), r.x, r.y, r.right(), r.bottom());
    // Where each piece ends, and whether it is a corner.
    let ends = [
        ((right - q, t), false),
        ((right, t + q), true),
        ((right, b - q), false),
        ((right - q, b), true),
        ((l + q, b), false),
        ((l, b - q), true),
        ((l, t + q), false),
        ((l + q, t), true),
        ((cx, t), false),
    ];
    let long = |from: (f32, f32), to: (f32, f32), corner: bool| if corner { q * std::f32::consts::FRAC_PI_2 } else { (to.0 - from.0).abs() + (to.1 - from.1).abs() };
    let mut at = (cx, t);
    let all: f32 = ends.iter().map(|(to, corner)| long(std::mem::replace(&mut at, *to), *to, *corner)).sum();
    let mut left = all * share.clamp(0.0, 1.0);
    let mut p = Path::new().move_to(cx, t);
    at = (cx, t);
    for (to, corner) in ends {
        let piece = long(at, to, corner);
        // A little more than all of it is the end too.
        let part = if piece <= left + 0.001 { 1.0 } else { left / piece };
        p = match (corner, part >= 1.0) {
            (false, _) => p.line_to(at.0 + (to.0 - at.0) * part, at.1 + (to.1 - at.1) * part),
            (true, true) => p.quarter(to.0, to.1, true),
            (true, false) => p.part_of_quarter(to.0, to.1, part),
        };
        if part < 1.0 {
            break;
        }
        left -= piece;
        at = to;
    }
    p
}

/// A ring that is full to some part, and turns to another one. Its corners are as round as everything else.
pub struct Ring {
    pub visual: ShapeVisual,
    arc: CompositionPathGeometry,
    line: CompositionSpriteShape,
}
impl Ring {
    pub fn new(gfx: &Gfx, r: Rect, width: f32, radius: f32, track: Color) -> Result<Ring> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        let line = Rect { x: 0.0, y: 0.0, w: r.w, h: r.h }.inset(width / 2.0, width / 2.0);
        let way = composed(gfx, &around(line, radius - width / 2.0, 1.0))?;
        let make = |col: Option<Color>| -> Result<_> {
            let g = c.CreatePathGeometryWithPath(&way)?;
            let s = c.CreateSpriteShapeWithGeometry(&g)?;
            s.SetStrokeThickness(width)?;
            if let Some(col) = col {
                s.SetStrokeBrush(&brush(gfx, col)?)?;
            }
            visual.Shapes()?.Append(&s)?;
            Ok((g, s))
        };
        make(Some(track))?;
        let (arc, line) = make(None)?;
        line.SetStrokeStartCap(CompositionStrokeCap::Round)?;
        line.SetStrokeEndCap(CompositionStrokeCap::Round)?;
        arc.SetTrimEnd(0.0)?;
        Ok(Ring { visual, arc, line })
    }
    pub fn set(&self, gfx: &Gfx, share: f32, col: Color, time: Duration) -> Result<()> {
        // Round ends would show a dot even for nothing.
        self.line.SetStrokeBrush(&brush(gfx, if share <= 0.001 { col.alpha(0.0) } else { col })?)?;
        glide(&self.arc, h!("TrimEnd"), share.clamp(0.0, 1.0), time)
    }
}

/// A flat bar that fills up.
pub struct Meter {
    pub visual: ShapeVisual,
    full: CompositionRoundedRectangleGeometry,
    shape: CompositionSpriteShape,
    size: (f32, f32),
}
impl Meter {
    pub fn new(gfx: &Gfx, r: Rect, radius: f32, track: Color) -> Result<Meter> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetSize(v2(r.w, r.h))?;
        let make = |w: f32| -> Result<_> {
            let g = c.CreateRoundedRectangleGeometry()?;
            g.SetCornerRadius(v2(radius, radius))?;
            g.SetSize(v2(w, r.h))?;
            let s = c.CreateSpriteShapeWithGeometry(&g)?;
            visual.Shapes()?.Append(&s)?;
            Ok((g, s))
        };
        make(r.w)?.1.SetFillBrush(&brush(gfx, track)?)?;
        let (full, shape) = make(r.h)?;
        Ok(Meter { visual, full, shape, size: (r.w, r.h) })
    }
    pub fn set(&self, gfx: &Gfx, share: f32, col: Color, time: Duration) -> Result<()> {
        self.shape.SetFillBrush(&brush(gfx, if share <= 0.001 { col.alpha(0.0) } else { col })?)?;
        glide(&self.full, h!("Size.X"), (self.size.0 * share.clamp(0.0, 1.0)).max(self.size.1), time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn columns_fill_the_width_on_whole_pixels() {
        for (n, w) in [(16, 302.0), (4, 20.0), (12, 477.0)] {
            let all: Vec<_> = (0..n).map(|i| column(i, n, w, 4.0f32.min(w / 20.0))).collect();
            let (x, last) = *all.last().unwrap();
            assert!((x + last - w).abs() < 0.51, "{x} {last} {w}");
            assert!(all.iter().all(|(x, w)| x.fract() == 0.0 && w.fract() == 0.0 && *w >= 1.0));
        }
    }
    #[test]
    fn a_ring_goes_all_the_way_round_and_stops_where_it_should() {
        use crate::path::Step;
        let end = |p: Path| match p.steps.last() {
            Some(Step::Line(e) | Step::Curve(_, _, e)) => *e,
            _ => (-1.0, -1.0),
        };
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05;
        let r = Rect { x: 0.0, y: 0.0, w: 40.0, h: 40.0 };
        for q in [0.0, 6.0, 20.0, 99.0] {
            assert!(near(end(around(r, q, 1.0)), (20.0, 0.0)), "{q}");
            assert!(near(end(around(r, q, 0.25)), (40.0, 20.0)), "{q}");
            assert!(near(end(around(r, q, 0.5)), (20.0, 40.0)), "{q}");
            assert!(near(end(around(r, q, 0.0)), (20.0, 0.0)), "{q}");
        }
        // An eighth of a circle.
        let (x, y) = end(around(r, 20.0, 0.125));
        assert!((x - 34.14).abs() < 0.1 && (y - 5.86).abs() < 0.1, "{x} {y}");
    }
    #[test]
    fn a_wave_and_a_line_have_the_same_commands() {
        assert_eq!(sine(5, 4.0, 1.0, 8.0).steps.len(), sine(5, 0.0, 1.0, 8.0).steps.len());
        assert_eq!(sine(2, 4.0, 1.0, 8.0).bounds(), smoothly_shapes::rect(0.0, 4.0, 48.0, 8.0));
    }
}
