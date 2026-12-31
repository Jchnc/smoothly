//! Which corners of the windows on a desktop are cut, and what is to be seen where something was cut away.
//! All of it in pixels of the desktop.
use smoothly_shapes::{rect, Rect};

/// The radius of each corner: left and right at the top, left and right at the bottom.
pub type Corners = [f32; 4];

/// How a window lies on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    Free,
    /// Beside another one, put there by Windows. There is no room around it.
    Tiled,
    /// From edge to edge. It hangs from the top, so only what is below is round.
    Full,
    /// Maximised, with room on all sides.
    Floating,
}

/// The shape a window is given: the corners it is cut to, and how much glass is around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub corners: Corners,
    pub ring: f32,
}
/// `radius` is that of the outer edge, and what is within has that much less as it is further in. Windows rounds
/// windows by itself, and by less than that nobody can.
pub fn shape(at: Rect, pose: Pose, radius: f32, ring: f32, least: f32) -> Shape {
    let ring = if matches!(pose, Pose::Free | Pose::Floating) { ring } else { 0.0 };
    let most = (at.w.min(at.h) / 4.0).max(0.0);
    let r = (radius - ring).max(least).min(most).round();
    let top = if pose == Pose::Full { 0.0 } else { r };
    Shape { corners: [top, top, r, r], ring }
}

/// A window, as far as others can see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pane {
    pub id: isize,
    pub at: Rect,
    /// Only those that are cut have one.
    pub shape: Option<Shape>,
}
impl Pane {
    fn corners(&self) -> Corners {
        self.shape.map_or([0.0; 4], |s| s.corners)
    }
    /// Whether nothing of this place can be seen past it.
    fn hides(&self, r: Rect) -> bool {
        contains(self.at, r) && (0..4).all(|i| overlap(square(self.at, i, self.corners()[i]), r).is_none())
    }
}

/// What is behind a corner, from the front to the back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Behind {
    pub id: isize,
    pub at: Rect,
    pub corners: Corners,
}
/// A corner to be painted.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub corner: usize,
    pub at: Rect,
    pub behind: Vec<Behind>,
    /// Between those there is still something of the desktop.
    pub desktop: bool,
}

/// No more than so many windows behind one corner. Further back there is rarely anything left to be seen.
const DEEP: usize = 4;

/// The corners of the window at `i` that can be seen. `all` goes from the front to the back.
pub fn patches(all: &[Pane], i: usize) -> Vec<Patch> {
    let Some(Pane { at, shape: Some(shape), .. }) = all.get(i).copied() else { return vec![] };
    let outer = grown(at, shape.ring);
    (0..4)
        .filter(|c| shape.corners[*c] > 0.0)
        .map(|c| (c, square(outer, c, shape.corners[c] + shape.ring)))
        // One in front covers all of its place: what is seen in its corners is painted there, on top of it.
        .filter(|(_, q)| !all[..i].iter().any(|w| contains(w.at, *q)))
        .map(|(corner, q)| {
            let (mut behind, mut desktop) = (vec![], true);
            for w in all[i + 1..].iter().filter(|w| overlap(w.at, q).is_some()).take(DEEP) {
                behind.push(Behind { id: w.id, at: w.at, corners: w.corners() });
                if w.hides(q) {
                    desktop = false;
                    break;
                }
            }
            Patch { corner, at: q, behind, desktop }
        })
        .collect()
}

pub fn grown(r: Rect, by: f32) -> Rect {
    rect(r.x - by, r.y - by, r.w + 2.0 * by, r.h + 2.0 * by)
}
/// The square in this corner.
fn square(r: Rect, corner: usize, side: f32) -> Rect {
    let x = if corner.is_multiple_of(2) { r.x } else { r.right() - side };
    let y = if corner < 2 { r.y } else { r.bottom() - side };
    rect(x, y, side, side)
}
fn contains(a: Rect, b: Rect) -> bool {
    a.x <= b.x && a.y <= b.y && a.right() >= b.right() && a.bottom() >= b.bottom()
}
fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let (l, t, r, z) = (a.x.max(b.x), a.y.max(b.y), a.right().min(b.right()), a.bottom().min(b.bottom()));
    (r > l && z > t).then(|| rect(l, t, r - l, z - t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(id: isize, at: Rect, pose: Pose) -> Pane {
        Pane { id, at, shape: Some(shape(at, pose, 24.0, 0.0, 8.0)) }
    }
    const SCREEN: Rect = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1000.0 };

    #[test]
    fn from_edge_to_edge_only_the_lower_corners_are_round() {
        let s = shape(SCREEN, Pose::Full, 24.0, 9.0, 8.0);
        assert_eq!(s, Shape { corners: [0.0, 0.0, 24.0, 24.0], ring: 0.0 });
        let p = patches(&[pane(1, SCREEN, Pose::Full)], 0);
        assert_eq!(p.iter().map(|p| p.corner).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(p[1].at, rect(1896.0, 976.0, 24.0, 24.0));
        assert!(p.iter().all(|p| p.desktop && p.behind.is_empty()));
    }
    #[test]
    fn the_inner_radius_is_the_outer_one_less_what_is_between() {
        let at = rect(100.0, 100.0, 800.0, 600.0);
        assert_eq!(shape(at, Pose::Free, 24.0, 9.0, 8.0).corners, [15.0; 4]);
        assert_eq!(shape(at, Pose::Floating, 24.0, 4.0, 8.0).corners, [20.0; 4]);
        // Never less than Windows cuts itself, nor more than fits.
        assert_eq!(shape(at, Pose::Free, 4.0, 0.0, 8.0).corners, [8.0; 4]);
        assert_eq!(shape(rect(0.0, 0.0, 300.0, 40.0), Pose::Free, 24.0, 0.0, 8.0).corners, [10.0; 4]);
        assert_eq!(shape(at, Pose::Tiled, 24.0, 9.0, 8.0).ring, 0.0);
    }
    #[test]
    fn one_exactly_behind_is_cut_as_well_and_lets_the_desktop_through() {
        let p = patches(&[pane(1, SCREEN, Pose::Full), pane(2, SCREEN, Pose::Full)], 0);
        assert!(p.iter().all(|p| p.desktop && p.behind.len() == 1 && p.behind[0].corners[2] == 24.0));
    }
    #[test]
    fn what_is_covered_is_not_painted() {
        let small = pane(2, rect(400.0, 300.0, 600.0, 400.0), Pose::Free);
        let all = [pane(1, SCREEN, Pose::Full), small];
        assert!(patches(&all, 1).is_empty());
        // In front of the large one nothing of the desktop is left.
        let p = patches(&[small, pane(1, SCREEN, Pose::Full)], 0);
        assert!(p.len() == 4 && p.iter().all(|p| !p.desktop && p.behind.len() == 1));
    }
    #[test]
    fn a_corner_just_behind_another_is_painted_by_the_one_in_front() {
        let all = [pane(1, SCREEN, Pose::Full), pane(2, SCREEN, Pose::Full)];
        assert!(patches(&all, 1).is_empty());
        assert!(patches(&[], 0).is_empty() && patches(&[Pane { id: 1, at: SCREEN, shape: None }], 0).is_empty());
    }
    #[test]
    fn glass_around_it_is_part_of_the_corner() {
        let at = rect(100.0, 100.0, 800.0, 600.0);
        let p = patches(&[Pane { id: 1, at, shape: Some(shape(at, Pose::Free, 24.0, 9.0, 8.0)) }], 0);
        assert_eq!(p[0].at, rect(91.0, 91.0, 24.0, 24.0));
    }
}
