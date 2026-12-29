//! Where things go on a screen, in its own units.
use crate::act::Panel;
use crate::modules::{self, pill, Cx};
use crate::ui::Page;
use smoothly_compose::Form;
use smoothly_core::settings::Island;
use smoothly_core::theme::BAR;
use smoothly_core::{rect, Rect};

/// The islands with what is on them, side by side in the middle of the lower edge.
pub struct Bar<'a> {
    pub islands: Vec<(Island, Rect, Page<'a>)>,
    pub y: f32,
}
/// A screen, as large as it is in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub w: f32,
    pub h: f32,
    pub gap: f32,
}

/// What a narrow screen, or one with many apps open, does without: the first one first.
const SPARE: [Island; 6] = [Island::Custom, Island::Ai, Island::Performance, Island::Pill, Island::Tray, Island::Controls];

pub fn bar<'a>(cx: Cx<'a>, room: Room, islands: &[Island]) -> Bar<'a> {
    let mut pages: Vec<(Island, Page)> = islands.iter().map(|i| (*i, modules::island(cx, *i))).filter(|p| p.1.w > 0.0).collect();
    let long = |v: &[(Island, Page)]| v.iter().map(|p| p.1.w).sum::<f32>() + room.gap * v.len().saturating_sub(1) as f32;
    for i in SPARE {
        if long(&pages) <= room.w - 2.0 * room.gap {
            break;
        }
        pages.retain(|p| p.0 != i);
    }
    let total = long(&pages);
    let y = room.h - room.gap - BAR;
    // Whole units, so nothing between them is blurred at common scales.
    let mut x = ((room.w - total) / 2.0).round();
    let islands = pages
        .into_iter()
        .map(|(i, p)| {
            let r = rect(x, y, p.w, BAR);
            x += p.w + room.gap;
            (i, r, p)
        })
        .collect();
    Bar { islands, y }
}

impl Bar<'_> {
    pub fn find(&self, i: Island) -> Option<Rect> {
        self.islands.iter().find(|p| p.0 == i).map(|p| p.1)
    }
    /// Take one out of the row: it is where the pointer carries it, a little higher than the others.
    pub fn carry(&mut self, i: Island, x: f32) {
        if let Some(p) = self.islands.iter_mut().find(|p| p.0 == i) {
            (p.1.x, p.1.y) = (x, p.1.y - LIFT);
        }
    }
    fn ends(&self) -> Option<(f32, f32)> {
        Some((self.islands.first()?.1.x, self.islands.last()?.1.right()))
    }
}
/// How much higher an island is while it is carried.
const LIFT: f32 = 5.0;

/// The order of the islands once `carried` is put down with its left end at `x`: in the gap that is nearest.
/// `wide` is how wide each one is on the screen; those that are not to be seen keep their neighbours.
pub fn put_down(order: &[Island], wide: impl Fn(Island) -> Option<f32>, room: Room, carried: Island, x: f32) -> Vec<Island> {
    let mut rest: Vec<Island> = order.iter().copied().filter(|i| *i != carried).collect();
    let seen: Vec<(Island, f32)> = rest.iter().filter_map(|i| Some((*i, wide(*i)?))).collect();
    let all = seen.iter().map(|s| s.1 + room.gap).sum::<f32>() + wide(carried).unwrap_or(0.0);
    let mut left = (room.w - all) / 2.0;
    let mut best = (f32::MAX, None);
    for n in 0..=seen.len() {
        if (left - x).abs() < best.0 {
            best = ((left - x).abs(), seen.get(n).map(|s| s.0));
        }
        left += seen.get(n).map_or(0.0, |s| s.1 + room.gap);
    }
    let at = best.1.and_then(|b| rest.iter().position(|i| *i == b)).unwrap_or(rest.len());
    rest.insert(at, carried);
    rest
}

/// Something so large above `x`, within the ends of the bar as long as it fits there, and within the screen in any case.
pub fn above(bar: &Bar, room: Room, x: f32, size: (f32, f32)) -> Rect {
    let (l, r) = bar.ends().filter(|(l, r)| r - l >= size.0).unwrap_or((room.gap, room.w - room.gap));
    let left = (x - size.0 / 2.0).min(r - size.0).max(l).max(room.gap);
    rect(left.round(), bar.y - room.gap - size.1, size.0, size.1)
}
pub fn panel(bar: &Bar, room: Room, p: Panel, size: (f32, f32)) -> Rect {
    let x = bar.find(modules::home(p)).map_or(room.w / 2.0, |r| r.cx());
    above(bar, room, x, size)
}

pub fn menu(bar: &Bar, room: Room, m: &modules::menu::Menu, size: (f32, f32)) -> Rect {
    let x = (m.x - size.0 / 2.0).min(room.w - room.gap - size.0).max(room.gap);
    let bottom = m.bottom.min(bar.y - room.gap).max(size.1 + room.gap);
    rect(x.round(), (bottom - size.1).round(), size.0, size.1)
}

/// The shape of the pill, as wide as its card is when it grows.
pub fn form(pill: Rect, gap: f32, t: &smoothly_core::theme::Theme) -> Form {
    Form { pill, wide: (modules::notes::CARD - pill::WIDTH) / 2.0, gap, pill_radius: t.r.island, card_radius: t.r.panel }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOM: Room = Room { w: 1000.0, h: 600.0, gap: 8.0 };
    fn two() -> Bar<'static> {
        let y = 544.0;
        let make = |i, x: f32, w: f32| (i, rect(x, y, w, BAR), Page::new(w, BAR));
        Bar { islands: vec![make(Island::Start, 200.0, 48.0), make(Island::Clock, 700.0, 100.0)], y }
    }
    #[test]
    fn panels_stay_within_the_bar() {
        let b = two();
        assert_eq!(panel(&b, ROOM, Panel::Start, (300.0, 100.0)), rect(200.0, 436.0, 300.0, 100.0));
        assert_eq!(panel(&b, ROOM, Panel::Calendar, (300.0, 100.0)).right(), 800.0);
    }
    #[test]
    fn an_island_goes_into_the_nearest_gap() {
        use Island::*;
        let order = [Start, Apps, Custom, Clock];
        // The one of one's own is not on this screen.
        let wide = |i| (i != Custom).then_some(100.0);
        let to = |x| put_down(&order, wide, ROOM, Start, x);
        // They stand at 342, 450 and 558.
        assert_eq!(to(0.0), order);
        assert_eq!(to(390.0), order);
        assert_eq!(to(400.0), [Apps, Custom, Start, Clock]);
        assert_eq!(to(900.0), [Apps, Custom, Clock, Start]);
        assert_eq!(put_down(&order, wide, ROOM, Clock, 0.0), [Clock, Start, Apps, Custom]);
    }
    #[test]
    fn one_that_is_wider_than_the_bar_stays_on_the_screen() {
        let r = above(&two(), ROOM, 220.0, (900.0, 50.0));
        assert!(r.x >= 8.0 && r.right() <= 992.0);
    }
}
