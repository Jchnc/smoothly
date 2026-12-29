//! What can be heard, as a number the compositor follows by itself.
use crate::gfx::Gfx;
use crate::glass::{put, span};
use std::cell::Cell;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;

/// It swells with a beat, and takes its time to settle again. That way it breathes instead of trembling.
const UP: Duration = Duration::from_millis(110);
const DOWN: Duration = Duration::from_millis(420);

/// How strong the deep part of the music is, 0 to 1.
pub struct Pulse {
    props: CompositionPropertySet,
    now: Cell<f32>,
}
impl Pulse {
    pub fn new(gfx: &Gfx) -> Result<Pulse> {
        let props = gfx.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("deep"), 0.0)?;
        Ok(Pulse { props, now: Cell::new(0.0) })
    }
    pub fn set(&self, deep: f32) -> Result<()> {
        let to = deep.clamp(0.0, 1.0);
        let was = self.now.replace(to);
        if was == to {
            return Ok(());
        }
        let c = self.props.Compositor()?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &crate::glass::ease(&c)?)?;
        a.SetDuration(span(if to > was { UP } else { DOWN }))?;
        self.props.StartAnimation(h!("deep"), &a)
    }
    /// Let this grow with it around its middle, by so much at most. With 0 it stays as large as it is.
    pub fn lead(&self, v: &Visual, middle: (f32, f32), reach: f32) -> Result<()> {
        if reach <= 0.0 {
            return [h!("Scale.X"), h!("Scale.Y")].iter().try_for_each(|n| put(v, n, 1.0));
        }
        v.SetCenterPoint(windows_numerics::Vector3 { X: middle.0, Y: middle.1, Z: 0.0 })?;
        for n in [h!("Scale.X"), h!("Scale.Y")] {
            let e = self.props.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("1 + p.deep * {reach}")))?;
            e.SetReferenceParameter(h!("p"), &self.props)?;
            v.StartAnimation(n, &e)?;
        }
        Ok(())
    }
}
