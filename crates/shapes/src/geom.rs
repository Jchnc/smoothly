use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn center_point(&self) -> (f32, f32) {
        (self.cx(), self.cy())
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, self.w, self.h)
    }
    pub fn scale(&self, k: f32) -> Rect {
        rect(self.x * k, self.y * k, self.w * k, self.h * k)
    }
    /// Take a strip off one side; `self` keeps the rest.
    pub fn cut_top(&mut self, h: f32) -> Rect {
        let h = h.min(self.h);
        let r = rect(self.x, self.y, self.w, h);
        self.y += h;
        self.h -= h;
        r
    }
    pub fn cut_bottom(&mut self, h: f32) -> Rect {
        let h = h.min(self.h);
        self.h -= h;
        rect(self.x, self.y + self.h, self.w, h)
    }
    pub fn cut_left(&mut self, w: f32) -> Rect {
        let w = w.min(self.w);
        let r = rect(self.x, self.y, w, self.h);
        self.x += w;
        self.w -= w;
        r
    }
    pub fn cut_right(&mut self, w: f32) -> Rect {
        let w = w.min(self.w);
        self.w -= w;
        rect(self.x + self.w, self.y, w, self.h)
    }
    /// `n` equal columns with `gap` between them.
    pub fn columns(&self, n: usize, gap: f32) -> Vec<Rect> {
        let w = (self.w - gap * (n as f32 - 1.0)) / n as f32;
        (0..n).map(|i| rect(self.x + i as f32 * (w + gap), self.y, w, self.h)).collect()
    }
    pub fn center(&self, w: f32, h: f32) -> Rect {
        rect(self.cx() - w / 2.0, self.cy() - h / 2.0, w, h)
    }
}

/// The edge of a screen that something stands on.
///
/// Where things go is worked out as if that were always the lower one: `flat` turns the screen so that it is, and
/// `stand` turns it back. Along the edge is then to the right, and away from it is up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}
impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right];
    /// Whether what stands along it is a column.
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
    /// A size as it is once the edge is the lower one, and back.
    pub fn turn(self, (w, h): (f32, f32)) -> (f32, f32) {
        if self.upright() {
            (h, w)
        } else {
            (w, h)
        }
    }
    /// A place on a screen of `size`, once this edge is the lower one.
    pub fn flat(self, r: Rect, (w, h): (f32, f32)) -> Rect {
        match self {
            Edge::Bottom => r,
            Edge::Top => rect(r.x, h - r.y - r.h, r.w, r.h),
            Edge::Left => rect(r.y, w - r.x - r.w, r.h, r.w),
            Edge::Right => rect(r.y, r.x, r.h, r.w),
        }
    }
    /// The way back. `size` is that of the screen as it is.
    pub fn stand(self, r: Rect, (w, h): (f32, f32)) -> Rect {
        match self {
            Edge::Left => rect(w - r.y - r.h, r.x, r.h, r.w),
            other => other.flat(r, (w, h)),
        }
    }
    pub fn flat_point(self, (x, y): (f32, f32), size: (f32, f32)) -> (f32, f32) {
        let r = self.flat(rect(x, y, 0.0, 0.0), size);
        (r.x, r.y)
    }
    pub fn stand_point(self, (x, y): (f32, f32), size: (f32, f32)) -> (f32, f32) {
        let r = self.stand(rect(x, y, 0.0, 0.0), size);
        (r.x, r.y)
    }
    /// One step from the middle of the screen towards it.
    pub fn out(self) -> (f32, f32) {
        match self {
            Edge::Bottom => (0.0, 1.0),
            Edge::Top => (0.0, -1.0),
            Edge::Left => (-1.0, 0.0),
            Edge::Right => (1.0, 0.0),
        }
    }
    /// Which point of its size stays put when something on this edge grows, from 0 to 1. `along`: the same along the edge.
    pub fn anchor(self, along: f32) -> (f32, f32) {
        match self {
            Edge::Bottom => (along, 1.0),
            Edge::Top => (along, 0.0),
            Edge::Left => (0.0, along),
            Edge::Right => (1.0, along),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_edge_can_be_the_lower_one() {
        let size = (1000.0, 600.0);
        let r = rect(100.0, 50.0, 300.0, 40.0);
        for e in Edge::ALL {
            let f = e.flat(r, size);
            assert_eq!(e.stand(f, size), r, "{e:?}: there and back");
            assert_eq!((f.w, f.h), e.turn((r.w, r.h)));
            // What touches the edge touches the lower one then.
            let (w, h) = e.turn(size);
            let on = e.stand(rect(10.0, h - 48.0, 200.0, 48.0), size);
            let touches = [on.bottom() == size.1, on.y == 0.0, on.x == 0.0, on.right() == size.0][e as usize];
            assert!(touches, "{e:?} {on:?}");
            // The way along it is to the right, or down.
            let next = e.stand(rect(20.0, h - 48.0, 200.0, 48.0), size);
            assert!((next.x - on.x) + (next.y - on.y) == 10.0 && w > 0.0);
            assert_eq!(e.stand_point(e.flat_point((3.0, 4.0), size), size), (3.0, 4.0));
        }
    }
}
