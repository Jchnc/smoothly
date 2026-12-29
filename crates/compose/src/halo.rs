//! Glass that breathes: light around it and within it, as strong as what can be heard. Its shape stays as it is, so
//! nothing on it ever moves.
use crate::gfx::Gfx;
use crate::glass::{span, ui_color, GlassStyle};
use smoothly_shapes::color::Color;
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

const BANDS: [&HSTRING; 5] = [h!("a"), h!("b"), h!("c"), h!("d"), h!("e")];

/// How loud each part of the sound is, from the deep to the high. All light follows these five numbers by itself.
pub struct Pulse {
    props: CompositionPropertySet,
}
impl Pulse {
    pub fn new(gfx: &Gfx) -> Result<Pulse> {
        let props = gfx.compositor.CreatePropertySet()?;
        BANDS.iter().try_for_each(|n| props.InsertScalar(n, 0.0))?;
        Ok(Pulse { props })
    }
    /// They get there in `time`.
    pub fn set(&self, levels: &[f32; 5], time: Duration) -> Result<()> {
        let c = self.props.Compositor()?;
        let linear = c.CreateLinearEasingFunction()?;
        for (n, v) in BANDS.iter().zip(levels) {
            let a = c.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrameWithEasingFunction(1.0, v.clamp(0.0, 1.0), &linear)?;
            a.SetDuration(span(time))?;
            self.props.StartAnimation(n, &a)?;
        }
        Ok(())
    }
}

/// The light around glass with corners of one size.
pub struct Glow {
    brush: CompositionNineGridBrush,
    reach: f32,
}
impl Glow {
    /// `corner` is that of the glass, in pixels, and `k` how many of them are one unit.
    pub fn new(gfx: &Rc<Gfx>, corner: f32, k: f32) -> Result<Glow> {
        let (spread, blur) = (3.0 * k, 13.0 * k);
        let reach = (spread + blur).ceil();
        // The middle of it is behind the glass, so only the corners have to be right.
        let inset = reach + corner.max(blur).ceil();
        let n = inset as u32 * 2 + 2;
        let half = n as f32 / 2.0;
        let mut px = Vec::with_capacity((n * n * 4) as usize);
        for y in 0..n {
            for x in 0..n {
                let (qx, qy) = ((x as f32 + 0.5 - half).abs() - (half - reach) + corner, (y as f32 + 0.5 - half).abs() - (half - reach) + corner);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner - spread;
                // As soft as a blurred edge: half of it there, nothing where the blur ends.
                let t = ((d + blur) / (2.0 * blur)).clamp(0.0, 1.0);
                let a = ((1.0 - t * t * (3.0 - 2.0 * t)) * 255.0).round() as u8;
                px.extend_from_slice(&[a, a, a, a]);
            }
        }
        let layer = gfx.layer()?;
        layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &px))?;
        layer.stretch()?;
        let brush = gfx.compositor.CreateNineGridBrush()?;
        brush.SetInsets(inset)?;
        brush.SetSource(layer.brush())?;
        Ok(Glow { brush, reach })
    }
}

/// The light of one piece of glass.
pub struct Halo {
    around: SpriteVisual,
    within: SpriteVisual,
    ink: CompositionColorBrush,
    stops: [CompositionColorGradientStop; 2],
    mask: CompositionMaskBrush,
    now: Cell<Option<Color>>,
}
impl Halo {
    /// `shadow` is what the glass throws: the light goes wherever that goes.
    pub(crate) fn new(gfx: &Gfx, shadow: &SpriteVisual, content: &ContainerVisual) -> Result<Halo> {
        let c = &gfx.compositor;
        let clear = ui_color(Color::WHITE.alpha(0.0));
        let (around, within) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        let ink = c.CreateColorBrushWithColor(clear)?;
        let mask = c.CreateMaskBrush()?;
        mask.SetSource(&ink)?;
        around.SetBrush(&mask)?;
        let slope = c.CreateLinearGradientBrush()?;
        slope.SetStartPoint(Vector2 { X: 0.0, Y: 0.1 })?;
        slope.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        let stops = [c.CreateColorGradientStopWithOffsetAndColor(0.0, clear)?, c.CreateColorGradientStopWithOffsetAndColor(1.0, clear)?];
        stops.iter().try_for_each(|s| slope.ColorStops()?.Append(s))?;
        within.SetBrush(&slope)?;
        for v in [&around, &within] {
            v.SetOpacity(0.0)?;
        }
        shadow.Parent()?.Children()?.InsertAbove(&around, shadow)?;
        content.Children()?.InsertAtBottom(&within)?;
        Ok(Halo { around, within, ink, stops, mask, now: Cell::new(None) })
    }
    /// Follow this part of the sound, 0 to 4, with so much light.
    pub(crate) fn follow(&self, shadow: &SpriteVisual, style: &GlassStyle, glow: &Glow, pulse: &Pulse, band: usize, strength: f32) -> Result<()> {
        let c = pulse.props.Compositor()?;
        self.mask.SetMask(&glow.brush)?;
        let (far, drop) = style.reach();
        let n = ["a", "b", "c", "d", "e"][band.min(4)];
        let expr = |e: String| -> Result<ExpressionAnimation> {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            e.SetReferenceParameter(h!("s"), shadow)?;
            e.SetReferenceParameter(h!("p"), &pulse.props)?;
            Ok(e)
        };
        for (v, reach, share) in [(&self.around, glow.reach, 0.8), (&self.within, 0.0, 0.6)] {
            let by = far - reach;
            v.StartAnimation(h!("Offset"), &expr(format!("Vector3(s.Offset.X + {by}, s.Offset.Y + {}, 0)", by - drop))?)?;
            v.StartAnimation(h!("Size"), &expr(format!("Vector2(Max(s.Size.X - {0}, 0), Max(s.Size.Y - {0}, 0))", by * 2.0))?)?;
            v.StartAnimation(h!("Opacity"), &expr(format!("Clamp(p.{n} * {}, 0, 1)", share * strength))?)?;
        }
        Ok(())
    }
    /// Take on another colour, gently: another song has begun.
    pub fn color(&self, col: Color) -> Result<()> {
        let was = self.now.replace(Some(col));
        if was == Some(col) {
            return Ok(());
        }
        let c = self.ink.Compositor()?;
        let time = if was.is_some() { 700 } else { 1 };
        for (o, to) in [(self.ink.cast::<CompositionObject>()?, col), (self.stops[0].cast()?, col.alpha(0.0)), (self.stops[1].cast()?, col)] {
            let a = c.CreateColorKeyFrameAnimation()?;
            a.InsertKeyFrame(1.0, ui_color(to))?;
            a.SetDuration(span(Duration::from_millis(time)))?;
            o.StartAnimation(h!("Color"), &a)?;
        }
        Ok(())
    }
    /// Take it away again.
    pub fn remove(self) -> Result<()> {
        for v in [&self.around, &self.within] {
            if let Ok(p) = v.Parent() {
                p.Children()?.Remove(v)?;
            }
        }
        Ok(())
    }
}
