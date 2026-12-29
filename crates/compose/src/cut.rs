//! What lies over a still picture of the screen while a part of it is chosen. All of it is made of plain rectangles and
//! of the picture itself, moved and enlarged by the compositor. Shapes with an outline as large as the screen would be
//! drawn anew for every movement of the pointer.
use crate::gfx::{Gfx, Layer};
use crate::glass::{fade, go, put, ui_color};
use smoothly_motion::Spring;
use smoothly_shapes::color::Color;
use smoothly_shapes::{rect, Rect};
use std::cell::Cell;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

const SIDES: [&HSTRING; 4] = [h!("l"), h!("t"), h!("r"), h!("b")];

/// The outline of what is chosen, and the dark around it.
pub struct Cut {
    pub visual: ContainerVisual,
    outline: ContainerVisual,
    /// Above, below, left and right: those of the dark and those of the outline.
    shade: Option<[SpriteVisual; 4]>,
    lines: [SpriteVisual; 4],
    area: (f32, f32),
    line: f32,
    /// Where the sides are, if they can glide. Everything else follows from that by itself.
    props: Option<CompositionPropertySet>,
    at: Cell<Option<Rect>>,
    lined: Cell<bool>,
}

/// Where the eight pieces are when this is chosen.
fn pieces(a: Rect, line: f32, (w, h): (f32, f32)) -> ([Rect; 4], [Rect; 4]) {
    let (r, b, long) = (a.right(), a.bottom(), a.w + 2.0 * line);
    let shade = [rect(0.0, 0.0, w, a.y), rect(0.0, b, w, h - b), rect(0.0, a.y, a.x, a.h), rect(r, a.y, w - r, a.h)];
    let lines = [rect(a.x - line, a.y - line, long, line), rect(a.x - line, b, long, line), rect(a.x - line, a.y, line, a.h), rect(r, a.y, line, a.h)];
    let there = |v: [Rect; 4]| v.map(|r| rect(r.x, r.y, r.w.max(0.0), r.h.max(0.0)));
    (there(shade), there(lines))
}

impl Cut {
    /// `area` is the size of the screen, `shade` how dark it is around what is chosen. `glides`: it may move by itself.
    pub fn new(gfx: &Gfx, area: (f32, f32), line: f32, col: Color, shade: Option<Color>, glides: bool) -> Result<Cut> {
        let c = &gfx.compositor;
        let (visual, outline) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let four = |to: &ContainerVisual, col: Color| -> Result<[SpriteVisual; 4]> {
            let (brush, kids) = (c.CreateColorBrushWithColor(ui_color(col))?, to.Children()?);
            let one = || -> Result<SpriteVisual> {
                let v = c.CreateSpriteVisual()?;
                v.SetBrush(&brush)?;
                kids.InsertAtTop(&v)?;
                Ok(v)
            };
            Ok([one()?, one()?, one()?, one()?])
        };
        let shade = shade.map(|s| four(&visual, s)).transpose()?;
        let lines = four(&outline, col)?;
        visual.Children()?.InsertAtTop(&outline)?;
        visual.SetOpacity(0.0)?;
        outline.SetOpacity(0.0)?;
        let props = glides.then(|| c.CreatePropertySet()).transpose()?;
        let cut = Cut { visual, outline, shade, lines, area, line, props, at: Cell::new(None), lined: Cell::new(false) };
        if let Some(p) = &cut.props {
            SIDES.iter().try_for_each(|n| p.InsertScalar(n, 0.0))?;
            cut.bind(p)?;
        }
        Ok(cut)
    }
    /// Let the pieces follow the four sides, always on whole pixels so there is no gap between them.
    fn bind(&self, p: &CompositionPropertySet) -> Result<()> {
        let c = p.Compositor()?;
        let ((w, h), n) = (self.area, self.line);
        let (l, t, r, b) = ("Round(p.l)", "Round(p.t)", "Round(p.r)", "Round(p.b)");
        let (wide, high) = (format!("Max({r} - {l}, 0)"), format!("Max({b} - {t}, 0)"));
        let shade = [
            ["0".into(), "0".into(), format!("{w}"), format!("Max({t}, 0)")],
            ["0".into(), b.into(), format!("{w}"), format!("Max({h} - {b}, 0)")],
            ["0".into(), t.into(), format!("Max({l}, 0)"), high.clone()],
            [r.into(), t.into(), format!("Max({w} - {r}, 0)"), high.clone()],
        ];
        let long = format!("{wide} + {}", 2.0 * n);
        let lines = [
            [format!("{l} - {n}"), format!("{t} - {n}"), long.clone(), format!("{n}")],
            [format!("{l} - {n}"), b.into(), long, format!("{n}")],
            [format!("{l} - {n}"), t.into(), format!("{n}"), high.clone()],
            [r.into(), t.into(), format!("{n}"), high],
        ];
        let all = self.shade.iter().flatten().zip(&shade).chain(self.lines.iter().zip(&lines));
        for (v, [x, y, w, h]) in all {
            for (name, e) in [(h!("Offset"), format!("Vector3({x}, {y}, 0)")), (h!("Size"), format!("Vector2({w}, {h})"))] {
                let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
                e.SetReferenceParameter(h!("p"), p)?;
                v.StartAnimation(name, &e)?;
            }
        }
        Ok(())
    }
    pub fn at(&self) -> Option<Rect> {
        self.at.get()
    }
    /// Choose this. `outlined`: or else it is only the middle of the dark.
    pub fn go(&self, a: Rect, outlined: bool, on: Option<Spring>, time: Duration) -> Result<()> {
        let was = self.at.replace(Some(a));
        if was != Some(a) {
            match &self.props {
                Some(p) => {
                    let on = on.filter(|_| was.is_some());
                    SIDES.iter().zip([a.x, a.y, a.right(), a.bottom()]).try_for_each(|(n, v)| if on.is_some() { go(p, n, None, v, on, Duration::ZERO) } else { put(p, n, v) })?;
                }
                None => {
                    let (shade, lines) = pieces(a, self.line, self.area);
                    for (v, r) in self.shade.iter().flatten().zip(shade).chain(self.lines.iter().zip(lines)) {
                        v.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
                        v.SetSize(Vector2 { X: r.w, Y: r.h })?;
                    }
                }
            }
        }
        if self.lined.replace(outlined) != outlined {
            fade(&self.outline, None, if outlined { 1.0 } else { 0.0 }, if outlined { Duration::ZERO } else { time }, Duration::ZERO)?;
        }
        if was.is_none() {
            fade(&self.visual, None, 1.0, time, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// A part of a painted picture, larger. The compositor enlarges it, nothing is painted for that.
pub struct Closer {
    pub visual: ContainerVisual,
    props: CompositionPropertySet,
    power: Cell<f32>,
}
impl Closer {
    /// `size` and `radius` are those of the glass, in pixels.
    pub fn new(gfx: &Gfx, of: &Layer, size: (f32, f32), radius: f32) -> Result<Closer> {
        let c = &gfx.compositor;
        let size = Vector2 { X: size.0, Y: size.1 };
        let visual = c.CreateContainerVisual()?;
        visual.SetSize(size)?;
        let r = Vector2 { X: radius, Y: radius };
        visual.SetClip(&c.CreateRectangleClipWithSidesAndRadius(0.0, 0.0, size.X, size.Y, r, r, r, r)?)?;
        let brush = of.again()?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        let props = c.CreatePropertySet()?;
        [h!("x"), h!("y"), h!("k")].iter().try_for_each(|n| props.InsertScalar(n, 1.0))?;
        let (x, y) = (size.X / 2.0, size.Y / 2.0);
        for (name, e) in [(h!("Scale"), "Vector2(p.k, p.k)".to_string()), (h!("Offset"), format!("Vector2({x} - p.x * p.k, {y} - p.y * p.k)"))] {
            let e = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            e.SetReferenceParameter(h!("p"), &props)?;
            brush.StartAnimation(name, &e)?;
        }
        // Beyond the edge of the screen there is nothing.
        for b in [c.CreateColorBrushWithColor(ui_color(Color::BLACK))?.cast::<CompositionBrush>()?, brush.cast()?] {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(size)?;
            v.SetBrush(&b)?;
            visual.Children()?.InsertAtTop(&v)?;
        }
        Ok(Closer { visual, props, power: Cell::new(0.0) })
    }
    /// This pixel is in the middle, and `power` times as large.
    pub fn look(&self, x: i32, y: i32, power: f32, on: Option<Spring>) -> Result<()> {
        self.props.InsertScalar(h!("x"), x as f32 + 0.5)?;
        self.props.InsertScalar(h!("y"), y as f32 + 0.5)?;
        let was = self.power.replace(power);
        if was == power {
            return Ok(());
        }
        go(&self.props, h!("k"), None, power, on.filter(|_| was > 0.0), Duration::ZERO)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn covers(v: &[Rect], x: f32, y: f32) -> usize {
        v.iter().filter(|r| x > r.x && x < r.right() && y > r.y && y < r.bottom()).count()
    }
    #[test]
    fn the_dark_is_everywhere_once_but_not_on_what_is_chosen() {
        for a in [rect(30.0, 20.0, 40.0, 10.0), rect(0.0, 0.0, 100.0, 60.0), rect(50.0, 30.0, 0.0, 0.0)] {
            let (shade, _) = pieces(a, 2.0, (100.0, 60.0));
            for (x, y) in (0..100).flat_map(|x| (0..60).map(move |y| (x as f32 + 0.5, y as f32 + 0.5))) {
                assert_eq!(covers(&shade, x, y), 1 - covers(&[a], x, y), "{x} {y}");
            }
        }
    }
    #[test]
    fn the_outline_lies_around_and_never_twice() {
        let a = rect(30.0, 20.0, 40.0, 1.0);
        let (_, lines) = pieces(a, 2.0, (100.0, 60.0));
        let all: usize = (0..100).flat_map(|x| (0..60).map(move |y| (x, y))).map(|(x, y)| covers(&lines, x as f32 + 0.5, y as f32 + 0.5)).inspect(|n| assert!(*n < 2)).sum();
        assert_eq!((all, covers(&lines, 40.5, 20.5)), (44 * 5 - 40, 0));
    }
}
