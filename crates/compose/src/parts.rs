//! Small things that move on top of painted content. The compositor runs all of them; once
//! started they cost the program nothing. Sizes are physical pixels.
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, go, put, span, ui_color};
use crate::painter::TextStyle;
use smoothly_motion::Spring;
use smoothly_shapes::color::Color;
use smoothly_shapes::{rect, Rect};
use std::cell::Cell;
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

/// Move a visual to a place, on a spring or at once.
pub fn glide(v: &impl Interface, x: f32, y: f32, on: Option<Spring>) -> Result<()> {
    let v: Visual = v.cast()?;
    match on {
        Some(s) => {
            go(&v, h!("Offset.X"), None, x, Some(s), Duration::ZERO)?;
            go(&v, h!("Offset.Y"), None, y, Some(s), Duration::ZERO)
        }
        None => {
            v.SetOffset(v3(x, y))?;
            put(&v, h!("Offset.X"), x)?;
            put(&v, h!("Offset.Y"), y)
        }
    }
}

/// Left, top, right and bottom.
const SIDES: [&HSTRING; 4] = [h!("l"), h!("t"), h!("r"), h!("b")];

/// A rounded outline or highlight that glides from place to place.
pub struct Frame {
    pub visual: ShapeVisual,
    /// Its four sides. Each moves on its own, so it stretches on its way.
    sides: CompositionPropertySet,
    geo: CompositionRoundedRectangleGeometry,
    shape: CompositionSpriteShape,
    line: f32,
    at: Cell<Option<Rect>>,
}

impl Frame {
    /// `line`: thickness of the outline; 0 for a filled highlight.
    pub fn new(gfx: &Gfx, area: (f32, f32), line: f32, col: Color) -> Result<Frame> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(area.0, area.1))?;
        visual.SetOpacity(0.0)?;
        let geo = c.CreateRoundedRectangleGeometry()?;
        let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
        if line > 0.0 {
            shape.SetStrokeThickness(line)?;
        }
        visual.Shapes()?.Append(&shape)?;
        let sides = c.CreatePropertySet()?;
        SIDES.iter().try_for_each(|n| sides.InsertScalar(n, 0.0))?;
        for (name, e) in [(h!("Offset"), h!("Vector2(s.l, s.t)")), (h!("Size"), h!("Vector2(Max(s.r - s.l, 0), Max(s.b - s.t, 0))"))] {
            let e = c.CreateExpressionAnimationWithExpression(e)?;
            e.SetReferenceParameter(h!("s"), &sides)?;
            geo.StartAnimation(name, &e)?;
        }
        let f = Frame { visual, sides, geo, shape, line, at: Cell::new(None) };
        f.color(gfx, col)?;
        Ok(f)
    }
    pub fn resize(&self, area: (f32, f32)) -> Result<()> {
        self.visual.SetSize(v2(area.0, area.1))
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        if self.line > 0.0 {
            self.shape.SetStrokeBrush(&b)
        } else {
            self.shape.SetFillBrush(&b)
        }
    }
    pub fn at(&self) -> Option<Rect> {
        self.at.get()
    }
    /// Glides when it is already showing, otherwise appears in place.
    pub fn go(&self, r: Rect, radius: f32, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.at.replace(Some(r));
        if was == Some(r) {
            return Ok(());
        }
        let i = self.line / 2.0;
        let a = r.inset(i, i);
        let q = (radius - i).max(0.0).min(a.w / 2.0).min(a.h / 2.0);
        self.geo.SetCornerRadius(v2(q, q))?;
        match on.filter(|_| was.is_some()) {
            Some(k) => self.flow(was.unwrap_or(r), r, a, k)?,
            None => self.stand(a)?,
        }
        if was.is_none() {
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
    /// The side that leads is quick and the one behind it takes its time, like a drop that is drawn along.
    fn flow(&self, was: Rect, to: Rect, a: Rect, on: Spring) -> Result<()> {
        let quick = Spring { omega: on.omega * 1.2, ..on };
        // The one behind must not overshoot into the one in front.
        let slow = Spring { omega: on.omega * 0.78, zeta: on.zeta.max(0.92) };
        let of = |by: f32| {
            if by > 0.5 {
                [slow, quick]
            } else if by < -0.5 {
                [quick, slow]
            } else {
                [on; 2]
            }
        };
        let ([l, r], [t, b]) = (of(to.cx() - was.cx()), of(to.cy() - was.cy()));
        Self::places(a).into_iter().zip(SIDES).zip([l, t, r, b]).try_for_each(|((v, n), s)| go(&self.sides, n, None, v, Some(s), Duration::ZERO))
    }
    fn shape_to(&self, a: Rect, on: Spring) -> Result<()> {
        Self::places(a).into_iter().zip(SIDES).try_for_each(|(v, n)| go(&self.sides, n, None, v, Some(on), Duration::ZERO))
    }
    fn stand(&self, a: Rect) -> Result<()> {
        Self::places(a).into_iter().zip(SIDES).try_for_each(|(v, n)| put(&self.sides, n, v))
    }
    fn places(a: Rect) -> [f32; 4] {
        [a.x, a.y, a.right(), a.bottom()]
    }
    /// Go to and fro between two places that differ only in `x`, for as long as it is there. The next `go` takes it on from
    /// where it is.
    pub fn sway(&self, from: Rect, to: f32, radius: f32, time: Duration) -> Result<()> {
        let was = self.at.replace(Some(rect(from.x, from.y, -1.0, 0.0)));
        if was == self.at.get() {
            return Ok(());
        }
        self.geo.SetCornerRadius(v2(radius, radius))?;
        self.stand(from)?;
        let c = self.visual.Compositor()?;
        let soft = c.CreateCubicBezierEasingFunction(v2(0.45, 0.0), v2(0.55, 1.0))?;
        for (side, by) in [(SIDES[0], 0.0), (SIDES[2], from.w)] {
            let a = c.CreateScalarKeyFrameAnimation()?;
            for (t, x) in [(0.0, from.x), (0.5, to), (1.0, from.x)] {
                a.InsertKeyFrameWithEasingFunction(t, x + by, &soft)?;
            }
            a.SetDuration(span(time))?;
            a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            self.sides.StartAnimation(side, &a)?;
        }
        fade(&self.visual, None, 1.0, Duration::from_millis(120), Duration::ZERO)
    }
    /// Draw in by `by` under a finger, and out again with 0.
    pub fn squeeze(&self, by: f32, on: Option<Spring>) -> Result<()> {
        let i = self.line / 2.0 + by;
        match (self.at.get(), on) {
            (Some(r), Some(s)) => self.shape_to(r.inset(i, i), s),
            _ => Ok(()),
        }
    }
    pub fn hide(&self, time: Duration) -> Result<()> {
        if self.at.take().is_some() {
            fade(&self.visual, None, 0.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// Bars that dance to the music.
pub struct Wave {
    pub visual: ShapeVisual,
    props: CompositionPropertySet,
    shapes: Vec<CompositionSpriteShape>,
}
const BAR: [&HSTRING; 5] = [h!("a"), h!("b"), h!("c"), h!("d"), h!("e")];

impl Wave {
    pub fn new(gfx: &Gfx, r: Rect, col: Color) -> Result<Wave> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        let props = c.CreatePropertySet()?;
        let step = r.w / BAR.len() as f32;
        let w = (step * 0.62).round().max(2.0);
        let mut shapes = vec![];
        for (i, n) in BAR.iter().enumerate() {
            props.InsertScalar(n, 0.0)?;
            let geo = c.CreateRoundedRectangleGeometry()?;
            geo.SetCornerRadius(v2(w / 2.0, w / 2.0))?;
            let x = (i as f32 * step + (step - w) / 2.0).round();
            let tall = format!("({w} + ({} - {w}) * p.{n})", r.h);
            for (name, e) in [(h!("Size"), format!("Vector2({w}, {tall})")), (h!("Offset"), format!("Vector2({x}, ({} - {tall}) / 2)", r.h))] {
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
                e.SetReferenceParameter(h!("p"), &props)?;
                geo.StartAnimation(name, &e)?;
            }
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            visual.Shapes()?.Append(&s)?;
            shapes.push(s);
        }
        let w = Wave { visual, props, shapes };
        w.color(gfx, col)?;
        Ok(w)
    }
    pub fn color(&self, gfx: &Gfx, col: Color) -> Result<()> {
        let b = gfx.compositor.CreateColorBrushWithColor(ui_color(col))?;
        self.shapes.iter().try_for_each(|s| s.SetFillBrush(&b))
    }
    /// Loudness of each bar, 0–1; it is reached in `time`.
    pub fn set(&self, levels: &[f32; 5], time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        for (n, v) in BAR.iter().zip(levels) {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, v.clamp(0.0, 1.0), &c.CreateLinearEasingFunction()?)?;
            a.SetDuration(span(time))?;
            self.props.StartAnimation(n, &a)?;
        }
        Ok(())
    }
}

/// A line of text too long for its place, passing by with soft edges.
pub struct Marquee {
    pub visual: SpriteVisual,
    text: Layer,
}
/// More than this nobody waits for, and a surface cannot be of any width.
const LETTERS: usize = 180;
/// Between the end of a line and its next beginning, how fast it goes, and how wide the soft edges are.
const BREAK: f32 = 40.0;
const PACE: f32 = 34.0;
const FADE: f32 = 14.0;
impl Marquee {
    /// `laps`: how often it passes before it comes to rest, 0 for not at all. Not there: for as long as it can be seen.
    pub fn new(gfx: &Rc<Gfx>, r: Rect, scale: f32, text: &str, style: TextStyle, laps: Option<i32>) -> Result<Marquee> {
        let c = &gfx.compositor;
        let text = &line_of(text);
        let one = gfx.shared.measure(text, style.size, style.weight, None).0.ceil() + BREAK;
        let (w, h) = (r.w / scale, r.h / scale);
        let line = gfx.layer()?;
        line.paint(one + w, h, scale, |p| {
            p.text(text, rect(0.0, 0.0, one, h), style);
            p.text(text, rect(one, 0.0, one, h), style);
        })?;
        // Rest, pass by, rest again.
        let (rest, go) = (1.6, one / PACE);
        let time = rest + go;
        let linear = c.CreateLinearEasingFunction()?;
        let repeat = |a: &KeyFrameAnimation| -> Result<()> {
            a.SetDuration(span(Duration::from_secs_f32(time)))?;
            match laps {
                // The last lap ends where the first one begins.
                Some(n) => a.SetIterationCount(n),
                None => a.SetIterationBehavior(AnimationIterationBehavior::Forever),
            }
        };
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, 0.0)?;
        a.InsertKeyFrameWithEasingFunction(rest / time, 0.0, &linear)?;
        a.InsertKeyFrameWithEasingFunction(1.0, -(one * scale).round(), &linear)?;
        repeat(&a.cast()?)?;

        // At rest the first letter is whole. The edge before it softens only while the line passes under it.
        let mask = c.CreateLinearGradientBrush()?;
        mask.SetStartPoint(v2(0.0, 0.0))?;
        mask.SetEndPoint(v2(1.0, 0.0))?;
        let fade = (FADE / w).min(0.4);
        let (seen, gone) = (ui_color(Color::WHITE), ui_color(Color::WHITE.alpha(0.0)));
        let first = c.CreateColorGradientStopWithOffsetAndColor(0.0, seen)?;
        mask.ColorStops()?.Append(&first)?;
        for (at, col) in [(fade, seen), (1.0 - fade, seen), (1.0, gone)] {
            mask.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, col)?)?;
        }
        let soft = c.CreateColorKeyFrameAnimation()?;
        // As long as the first letter takes to get there.
        let little = (FADE / PACE).min(go / 3.0);
        for (at, col) in [(0.0, seen), (rest / time, seen), ((rest + little) / time, gone), ((time - little) / time, gone), (1.0, seen)] {
            soft.InsertKeyFrameWithEasingFunction(at, col, &linear)?;
        }
        repeat(&soft.cast()?)?;

        let b = c.CreateMaskBrush()?;
        b.SetSource(line.brush())?;
        b.SetMask(&mask)?;
        let visual = c.CreateSpriteVisual()?;
        visual.SetSize(v2(r.w, r.h))?;
        visual.SetOffset(v3(r.x, r.y))?;
        visual.SetBrush(&b)?;
        let m = Marquee { visual, text: line };
        if laps != Some(0) {
            m.text.brush().StartAnimation(h!("Offset.X"), &a)?;
            first.StartAnimation(h!("Color"), &soft)?;
        }
        Ok(m)
    }
}
/// It as one line of a length that can be painted.
fn line_of(text: &str) -> String {
    let mut s: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((at, _)) = s.char_indices().nth(LETTERS) {
        s.truncate(at);
        s.push('…');
    }
    s
}

/// Content seen through a window whose upper and lower edges are soft. All of it is one picture to the compositor, so it
/// costs the same however much there is.
pub struct Soft {
    pub visual: SpriteVisual,
    /// What is seen through it goes in here.
    pub content: ContainerVisual,
    surface: CompositionVisualSurface,
    stops: [CompositionColorGradientStop; 2],
}
impl Soft {
    pub fn new(gfx: &Gfx) -> Result<Soft> {
        let c = &gfx.compositor;
        let (visual, content, surface) = (c.CreateSpriteVisual()?, c.CreateContainerVisual()?, c.CreateVisualSurface()?);
        surface.SetSourceVisual(&content)?;
        let picture = c.CreateSurfaceBrushWithSurface(&surface)?;
        picture.SetStretch(CompositionStretch::None)?;
        picture.SetHorizontalAlignmentRatio(0.0)?;
        picture.SetVerticalAlignmentRatio(0.0)?;
        let g = c.CreateLinearGradientBrush()?;
        g.SetStartPoint(v2(0.0, 0.0))?;
        g.SetEndPoint(v2(0.0, 1.0))?;
        let stop = |at: f32, a: f32| c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(Color::WHITE.alpha(a)));
        let stops = [stop(0.0, 1.0)?, stop(1.0, 1.0)?];
        for s in [&stop(0.0, 0.0)?, &stops[0], &stops[1], &stop(1.0, 0.0)?] {
            g.ColorStops()?.Append(s)?;
        }
        let b = c.CreateMaskBrush()?;
        b.SetSource(&picture)?;
        b.SetMask(&g)?;
        visual.SetBrush(&b)?;
        Ok(Soft { visual, content, surface, stops })
    }
    /// So large, and so much of its height soft at each end.
    pub fn size(&self, w: f32, h: f32, soft: f32) -> Result<()> {
        let s = v2(w, h);
        self.visual.SetSize(s)?;
        self.content.SetSize(s)?;
        self.surface.SetSourceSize(s)?;
        let soft = (soft / h.max(1.0)).clamp(0.0, 0.5);
        self.stops[0].SetOffset(soft)?;
        self.stops[1].SetOffset(1.0 - soft)
    }
}

/// The blinking line in a text field.
pub struct Caret {
    pub visual: SpriteVisual,
}
impl Caret {
    pub fn new(gfx: &Gfx, col: Color) -> Result<Caret> {
        let visual = gfx.compositor.CreateSpriteVisual()?;
        visual.SetBrush(&gfx.compositor.CreateColorBrushWithColor(ui_color(col))?)?;
        Ok(Caret { visual })
    }
    /// Every move starts the blink over, so it is always visible while typing.
    pub fn place(&self, r: Rect) -> Result<()> {
        self.visual.SetOffset(v3(r.x.round(), r.y.round()))?;
        self.visual.SetSize(v2(r.w.max(1.0).round(), r.h.round()))?;
        let c = self.visual.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let step = c.CreateStepEasingFunctionWithStepCount(1)?;
        a.InsertKeyFrame(0.0, 1.0)?;
        a.InsertKeyFrameWithEasingFunction(0.5, 0.0, &step)?;
        a.InsertKeyFrameWithEasingFunction(1.0, 1.0, &step)?;
        a.SetDuration(span(Duration::from_millis(1060)))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.visual.StartAnimation(h!("Opacity"), &a)
    }
}

/// How far the pointer reaches: icons near it grow. One per bar.
pub struct Lens {
    pub props: CompositionPropertySet,
}
impl Lens {
    pub fn new(gfx: &Gfx) -> Result<Lens> {
        let props = gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("x"), 0.0)?;
        props.InsertScalar(h!("k"), 0.0)?;
        Ok(Lens { props })
    }
    /// Let a visual centred at `x` (in the lens' coordinates) grow up to `max` times.
    pub fn attach(&self, v: &Visual, reach: f32, max: f32) -> Result<()> {
        let c = v.Compositor()?;
        let near = "Max(0, 1 - Abs(this.Target.Offset.X + this.Target.Size.X / 2 - l.x) / r)";
        let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("Vector3(1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1 + l.k * m * {near} * {near} * (3 - 2 * {near}), 1)")))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        e.SetScalarParameter(h!("r"), reach)?;
        e.SetScalarParameter(h!("m"), max - 1.0)?;
        v.StartAnimation(h!("Scale"), &e)
    }
    pub fn follow(&self, x: f32) -> Result<()> {
        self.props.InsertScalar(h!("x"), x)
    }
    /// 1 while the pointer is over the bar, 0 otherwise.
    pub fn strength(&self, k: f32, time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(1.0, k)?;
        a.SetDuration(span(time.max(Duration::from_millis(1))))?;
        self.props.StartAnimation(h!("k"), &a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_passing_line_is_one_line_and_not_endless() {
        assert_eq!(line_of("one\n two\r\n\tthree "), "one two three");
        let long = line_of(&"ñ".repeat(5000));
        assert_eq!((long.chars().count(), long.ends_with('…')), (LETTERS + 1, true));
    }
}
