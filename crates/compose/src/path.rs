//! Outlines written the way SVG writes them, reduced to lines and cubic curves.
//!
//! Icons come in as text once and stay parsed. Whatever has the same commands in the same order can
//! also be morphed by the compositor, which is why arcs always become a fixed number of curves.
use smoothly_shapes::{rect, Edge, Rect};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::{ID2D1Factory1, ID2D1GeometrySink, ID2D1PathGeometry1};
use windows_numerics::Vector2;

type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Move(Point),
    Line(Point),
    Curve(Point, Point, Point),
    Close,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub steps: Vec<Step>,
}

/// Numbers of a path, where `4.5-3` and `.7.2` are two each.
struct Numbers<'a> {
    text: &'a [u8],
    at: usize,
}
impl Numbers<'_> {
    fn skip(&mut self) {
        while self.text.get(self.at).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            self.at += 1;
        }
    }
    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.text.get(self.at)?;
        c.is_ascii_alphabetic().then(|| {
            self.at += 1;
            c
        })
    }
    fn number(&mut self) -> Option<f32> {
        self.skip();
        let from = self.at;
        let mut dot = false;
        while let Some(c) = self.text.get(self.at) {
            match c {
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                b'-' | b'+' if self.at == from => {}
                _ => break,
            }
            self.at += 1;
        }
        std::str::from_utf8(&self.text[from..self.at]).ok()?.parse().ok()
    }
    /// The two switches of an arc are single digits and may stick to what follows.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.text.get(self.at)?;
        self.at += 1;
        Some(c == b'1')
    }
}

impl Path {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn move_to(mut self, x: f32, y: f32) -> Self {
        self.steps.push(Step::Move((x, y)));
        self
    }
    pub fn line_to(mut self, x: f32, y: f32) -> Self {
        self.steps.push(Step::Line((x, y)));
        self
    }
    pub fn curve_to(mut self, a: Point, b: Point, to: Point) -> Self {
        self.steps.push(Step::Curve(a, b, to));
        self
    }
    pub fn close(mut self) -> Self {
        self.steps.push(Step::Close);
        self
    }
    fn end(&self) -> Point {
        let mut start = (0.0, 0.0);
        let mut at = (0.0, 0.0);
        for s in &self.steps {
            match *s {
                Step::Move(p) => (start, at) = (p, p),
                Step::Line(p) | Step::Curve(_, _, p) => at = p,
                Step::Close => at = start,
            }
        }
        at
    }
    /// A quarter of a circle, always one curve. `clockwise` as seen on screen.
    pub fn quarter(self, x: f32, y: f32, clockwise: bool) -> Self {
        const K: f32 = 0.552_284_8;
        let (fx, fy) = self.end();
        let (dx, dy) = (x - fx, y - fy);
        // It leaves along one axis and arrives along the other; which comes first follows from the turn.
        let flat_first = (dx * dy > 0.0) == clockwise;
        let (a, b) = if flat_first { ((fx + dx * K, fy), (x, y - dy * K)) } else { ((fx, fy + dy * K), (x - dx * K, y)) };
        self.curve_to(a, b, (x, y))
    }
    /// What was drawn as if that edge of a screen of `size` were the lower one, where it belongs.
    pub fn stand(mut self, edge: Edge, size: (f32, f32)) -> Self {
        if edge != Edge::Bottom {
            for s in &mut self.steps {
                match s {
                    Step::Move(p) | Step::Line(p) => *p = edge.stand_point(*p, size),
                    Step::Curve(a, b, p) => [a, b, p].into_iter().for_each(|p| *p = edge.stand_point(*p, size)),
                    Step::Close => {}
                }
            }
        }
        self
    }
    /// The first `share` of such a quarter, clockwise.
    pub fn part_of_quarter(self, x: f32, y: f32, share: f32) -> Self {
        let from = self.end();
        let Some(Step::Curve(a, b, to)) = self.clone().quarter(x, y, true).steps.last().copied() else { return self };
        let mix = |p: Point, q: Point| (p.0 + (q.0 - p.0) * share, p.1 + (q.1 - p.1) * share);
        let (p, q, r) = (mix(from, a), mix(a, b), mix(b, to));
        let (s, t) = (mix(p, q), mix(q, r));
        self.curve_to(p, s, mix(s, t))
    }
    /// What `d` in an SVG holds: `M L H V C S Q T A Z`, large or small. Anything it cannot read ends it.
    pub fn parse(d: &str) -> Path {
        let mut n = Numbers { text: d.as_bytes(), at: 0 };
        let mut p = Path::new();
        let (mut at, mut start) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
        // The last control point, for the smooth variants.
        let mut lead: Option<Point> = None;
        let mut command = b'M';
        loop {
            match n.command() {
                Some(c) => command = c,
                None if n.at >= n.text.len() => return p,
                // More numbers go on with the command before; after a move they are lines.
                None => {
                    command = if command == b'M' {
                        b'L'
                    } else if command == b'm' {
                        b'l'
                    } else {
                        command
                    }
                }
            }
            let rel = command.is_ascii_lowercase();
            let base = if rel { at } else { (0.0, 0.0) };
            let point = |n: &mut Numbers| Some((n.number()? + base.0, n.number()? + base.1));
            let mirrored = lead.map_or(at, |l| (2.0 * at.0 - l.0, 2.0 * at.1 - l.1));
            let done = (|| {
                let mut next = None;
                match command.to_ascii_uppercase() {
                    b'M' => {
                        at = point(&mut n)?;
                        start = at;
                        p.steps.push(Step::Move(at));
                    }
                    b'L' => {
                        at = point(&mut n)?;
                        p.steps.push(Step::Line(at));
                    }
                    b'H' => {
                        at.0 = n.number()? + base.0;
                        p.steps.push(Step::Line(at));
                    }
                    b'V' => {
                        at.1 = n.number()? + base.1;
                        p.steps.push(Step::Line(at));
                    }
                    b'C' | b'S' => {
                        let a = if command.eq_ignore_ascii_case(&b'C') { point(&mut n)? } else { mirrored };
                        let (b, to) = (point(&mut n)?, point(&mut n)?);
                        p.steps.push(Step::Curve(a, b, to));
                        (next, at) = (Some(b), to);
                    }
                    b'Q' | b'T' => {
                        let q = if command.eq_ignore_ascii_case(&b'Q') { point(&mut n)? } else { mirrored };
                        let to = point(&mut n)?;
                        let two = |e: Point| (e.0 + (q.0 - e.0) * 2.0 / 3.0, e.1 + (q.1 - e.1) * 2.0 / 3.0);
                        p.steps.push(Step::Curve(two(at), two(to), to));
                        (next, at) = (Some(q), to);
                    }
                    b'A' => {
                        let (rx, ry, turn) = (n.number()?, n.number()?, n.number()?);
                        let (large, sweep) = (n.flag()?, n.flag()?);
                        let to = point(&mut n)?;
                        arc(&mut p.steps, at, (rx, ry), turn, large, sweep, to);
                        at = to;
                    }
                    b'Z' => {
                        p.steps.push(Step::Close);
                        at = start;
                    }
                    _ => return None,
                }
                lead = next;
                Some(())
            })();
            if done.is_none() {
                return p;
            }
        }
    }
    /// The smallest box around all points and controls.
    pub fn bounds(&self) -> Rect {
        let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut add = |p: Point| (l, t, r, b) = (l.min(p.0), t.min(p.1), r.max(p.0), b.max(p.1));
        for s in &self.steps {
            match *s {
                Step::Move(p) | Step::Line(p) => add(p),
                Step::Curve(a, b, c) => [a, b, c].into_iter().for_each(&mut add),
                Step::Close => {}
            }
        }
        if self.steps.is_empty() {
            return Rect::default();
        }
        rect(l, t, r - l, b - t)
    }
    /// Hand it to Direct2D, moved and scaled. `filled`: figures count as areas, not only as lines.
    pub fn draw(&self, sink: &ID2D1GeometrySink, (x, y): Point, k: f32, filled: bool) {
        let v = |p: Point| Vector2 { X: x + p.0 * k, Y: y + p.1 * k };
        let kind = if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW };
        let mut open = false;
        let mut first = Vector2::default();
        unsafe {
            for s in &self.steps {
                if !open && !matches!(s, Step::Move(_) | Step::Close) {
                    sink.BeginFigure(first, kind);
                    open = true;
                }
                match *s {
                    Step::Move(p) => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        }
                        first = v(p);
                        sink.BeginFigure(first, kind);
                        open = true;
                    }
                    Step::Line(p) => sink.AddLine(v(p)),
                    Step::Curve(a, b, c) => sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(a), point2: v(b), point3: v(c) }),
                    Step::Close => {
                        if open {
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        }
                        open = false;
                    }
                }
            }
            if open {
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
        }
    }
    pub fn geometry(&self, factory: &ID2D1Factory1, at: Point, k: f32, filled: bool) -> windows::core::Result<ID2D1PathGeometry1> {
        unsafe {
            let g = factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            self.draw(&sink, at, k, filled);
            sink.Close()?;
            Ok(g)
        }
    }
}

/// An elliptical arc between two points, as SVG defines it, in curves of at most a quarter turn.
fn arc(out: &mut Vec<Step>, from: Point, (rx, ry): Point, turn: f32, large: bool, sweep: bool, to: Point) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx < 1e-6 || ry < 1e-6 || from == to {
        out.push(Step::Line(to));
        return;
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, cos * dy - sin * dx);
    // Radii too small to reach are enlarged until they do.
    let need = (x1 / rx).powi(2) + (y1 / ry).powi(2);
    if need > 1.0 {
        (rx, ry) = (rx * need.sqrt(), ry * need.sqrt());
    }
    let den = (rx * y1).powi(2) + (ry * x1).powi(2);
    let k = (((rx * ry).powi(2) - den).max(0.0) / den).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx1, cy1) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let (cx, cy) = (cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0, sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0);
    let a0 = ((y1 - cy1) / ry).atan2((x1 - cx1) / rx);
    let mut sweep_by = ((-y1 - cy1) / ry).atan2((-x1 - cx1) / rx) - a0;
    if sweep && sweep_by < 0.0 {
        sweep_by += TAU;
    } else if !sweep && sweep_by > 0.0 {
        sweep_by -= TAU;
    }
    let parts = (sweep_by.abs() / FRAC_PI_2 - 1e-3).ceil().max(1.0) as usize;
    let step = sweep_by / parts as f32;
    let h = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |a: f32| (a.cos(), a.sin());
    let place = |(x, y): Point| (cx + cos * x * rx - sin * y * ry, cy + sin * x * rx + cos * y * ry);
    for i in 0..parts {
        let (a, b) = (a0 + step * i as f32, a0 + step * (i + 1) as f32);
        let ((ca, sa), (cb, sb)) = (at(a), at(b));
        let end = if i + 1 == parts { to } else { place((cb, sb)) };
        out.push(Step::Curve(place((ca - h * sa, sa + h * ca)), place((cb + h * sb, sb - h * cb)), end));
    }
    debug_assert!(sweep_by.abs() <= TAU + PI * 1e-3);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Point, b: Point) -> bool {
        (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02
    }

    #[test]
    fn numbers_may_stick_together() {
        let p = Path::parse("M4.5-3l.7.2-1-1");
        assert_eq!(p.steps.len(), 3);
        assert!(near(p.end(), (4.2, -3.8)));
    }
    #[test]
    fn a_circle_of_two_arcs_comes_back_to_its_start() {
        let p = Path::parse("M2 12a10 10 0 0120 0a10 10 0 01-20 0z");
        assert!(near(p.end(), (2.0, 12.0)));
        let b = p.bounds();
        assert!((b.w - 20.0).abs() < 0.1 && (b.h - 20.0).abs() < 0.1, "{b:?}");
    }
    #[test]
    fn a_smooth_curve_mirrors_the_one_before() {
        let p = Path::parse("M0 0Q5 10 10 0T20 0");
        let Step::Curve(a, ..) = p.steps[2] else { panic!() };
        assert!(near(a, (10.0 + 5.0 * 2.0 / 3.0, -10.0 * 2.0 / 3.0)));
    }
    #[test]
    fn a_quarter_bulges_to_the_right_side() {
        // The top right corner of a box, drawn clockwise.
        let Step::Curve(a, b, _) = Path::new().move_to(0.0, 0.0).quarter(10.0, 10.0, true).steps[1] else { panic!() };
        assert!(a.1 == 0.0 && b.0 == 10.0);
        // The same two points the other way round make a hollow.
        let Step::Curve(a, b, _) = Path::new().move_to(0.0, 0.0).quarter(10.0, 10.0, false).steps[1] else { panic!() };
        assert!(a.0 == 0.0 && b.1 == 10.0);
    }
    #[test]
    fn nonsense_ends_the_path_quietly() {
        for d in ["", "x", "M", "M1", "M1 1 L", "M1 1 A5 5", "Z", "M0 0 A0 0 0 0 0 1 1"] {
            Path::parse(d);
        }
    }
}
