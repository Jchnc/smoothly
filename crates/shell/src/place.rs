//! Where things go on a screen, in its own units.
use crate::modules::{self, pill, Cx};
use crate::ui::Page;
use smoothly_compose::Form;
use smoothly_core::settings::{Island, Row};
use smoothly_core::theme::BAR;
use smoothly_core::{rect, Rect};

/// The islands with what is on them, side by side in the middle of the lower edge.
pub struct Bar<'a> {
    pub islands: Vec<(Island, Rect, Page<'a>)>,
    /// The pieces of glass they are on.
    pub plates: Vec<(Vec<Island>, Rect)>,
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

pub fn bar<'a>(cx: Cx<'a>, room: Room, row: &Row) -> Bar<'a> {
    let mut pages: Vec<(Island, Page)> = row.islands.iter().map(|i| (*i, modules::island(cx, *i))).filter(|p| p.1.w > 0.0).collect();
    let blocks = |v: &[(Island, Page)]| row.blocks(|i| v.iter().any(|p| p.0 == i));
    let long = |v: &[(Island, Page)]| v.iter().map(|p| p.1.w).sum::<f32>() + room.gap * blocks(v).len().saturating_sub(1) as f32;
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
    let blocks = blocks(&pages);
    let mut plates = vec![];
    let mut islands = vec![];
    let mut pages = pages.into_iter();
    for b in blocks {
        let from = x;
        for (n, (i, mut p)) in pages.by_ref().take(b.len()).enumerate() {
            if n > 0 {
                p.part(rect(0.0, 15.0, 1.0, BAR - 30.0), "between", |ui| ui.p.fill(ui.area(), 0.0, ui.t.text.alpha(0.16)));
            }
            islands.push((i, rect(x, y, p.w, BAR), p));
            x += islands[islands.len() - 1].1.w;
        }
        plates.push((b, rect(from, y, x - from, BAR)));
        x += room.gap;
    }
    Bar { islands, plates, y }
}

impl Bar<'_> {
    pub fn find(&self, i: Island) -> Option<Rect> {
        self.islands.iter().find(|p| p.0 == i).map(|p| p.1)
    }
    /// Take the glass with this one out of the row: it is where the pointer carries it, a little higher than the others.
    pub fn carry(&mut self, i: Island, x: f32) {
        let Some((all, at)) = self.plates.iter_mut().find(|p| p.0.contains(&i)) else { return };
        let by = x - at.x;
        *at = at.offset(by, -LIFT);
        self.islands.iter_mut().filter(|p| all.contains(&p.0)).for_each(|p| p.1 = p.1.offset(by, -LIFT));
    }
    fn ends(&self) -> Option<(f32, f32)> {
        Some((self.plates.first()?.1.x, self.plates.last()?.1.right()))
    }
}
/// How much higher an island is while it is carried.
const LIFT: f32 = 5.0;

/// The row once the glass with `carried` is put down with its left end at `x`: in the gap that is nearest.
/// `wide` is how wide each island is on the screen; those that are not to be seen keep their neighbours.
pub fn put_down(row: &Row, wide: impl Fn(Island) -> Option<f32>, room: Room, carried: Island, x: f32) -> Row {
    let own = row.block(carried);
    let whole = |b: &[Island]| Some(b.iter().filter_map(|i| wide(*i)).sum::<f32>()).filter(|w| *w > 0.0);
    let mut rest: Vec<Vec<Island>> = row.blocks(|_| true).into_iter().filter(|b| *b != own).collect();
    let seen: Vec<(Vec<Island>, f32)> = rest.iter().filter_map(|b| Some((b.clone(), whole(b)?))).collect();
    let all = seen.iter().map(|s| s.1 + room.gap).sum::<f32>() + whole(&own).unwrap_or(0.0);
    let mut left = (room.w - all) / 2.0;
    let mut best = (f32::MAX, None);
    for n in 0..=seen.len() {
        if (left - x).abs() < best.0 {
            best = ((left - x).abs(), seen.get(n).map(|s| &s.0));
        }
        left += seen.get(n).map_or(0.0, |s| s.1 + room.gap);
    }
    let at = best.1.and_then(|b| rest.iter().position(|i| i == b)).unwrap_or(rest.len());
    rest.insert(at, own);
    Row { islands: rest.concat(), joined: row.joined.clone() }
}
/// The island that the carried glass lies on: the one it covers the most, if that is not just its edge.
pub fn beneath(bar: impl Iterator<Item = (Island, Rect)>, own: &[Island], at: Rect) -> Option<Island> {
    let covers = |r: Rect| r.right().min(at.right()) - r.x.max(at.x);
    let all = bar.filter(|(i, _)| !own.contains(i)).map(|(i, r)| (i, covers(r)));
    all.filter(|(_, c)| *c >= OVERLAP).max_by(|a, b| a.1.total_cmp(&b.1)).map(|a| a.0)
}
/// This much of an island has to lie on another for the two to be made one.
const OVERLAP: f32 = 12.0;

/// Something so large above `x`, within the ends of the bar as long as it fits there, and within the screen in any case.
pub fn above(bar: &Bar, room: Room, x: f32, size: (f32, f32)) -> Rect {
    let (l, r) = bar.ends().filter(|(l, r)| r - l >= size.0).unwrap_or((room.gap, room.w - room.gap));
    let left = (x - size.0 / 2.0).min(r - size.0).max(l).max(room.gap);
    rect(left.round(), bar.y - room.gap - size.1, size.0, size.1)
}
pub fn panel(bar: &Bar, room: Room, home: Island, size: (f32, f32)) -> Rect {
    let x = bar.find(home).map_or(room.w / 2.0, |r| r.cx());
    above(bar, room, x, size)
}

pub fn menu(bar: &Bar, room: Room, m: &modules::menu::Menu, size: (f32, f32)) -> Rect {
    let x = (m.x - size.0 / 2.0).min(room.w - room.gap - size.0).max(room.gap);
    let bottom = m.bottom.min(bar.y - room.gap).max(size.1 + room.gap);
    rect(x.round(), (bottom - size.1).round(), size.0, size.1)
}

/// The shape of the glass with the pill, as wide as its card is when it grows.
pub fn form(pill: Rect, bar: Rect, gap: f32, t: &smoothly_core::theme::Theme) -> Form {
    Form { pill, bar, wide: (modules::notes::CARD - pill::WIDTH) / 2.0, gap, pill_radius: t.r.island, card_radius: t.r.panel }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ROOM: Room = Room { w: 1000.0, h: 600.0, gap: 8.0 };
    fn two() -> Bar<'static> {
        let y = 544.0;
        let make = |i, x: f32, w: f32| (i, rect(x, y, w, BAR), Page::new(w, BAR));
        let islands = vec![make(Island::Start, 200.0, 48.0), make(Island::Clock, 700.0, 100.0)];
        Bar { plates: islands.iter().map(|i| (vec![i.0], i.1)).collect(), islands, y }
    }
    #[test]
    fn panels_stay_within_the_bar() {
        let b = two();
        assert_eq!(panel(&b, ROOM, Island::Start, (300.0, 100.0)), rect(200.0, 436.0, 300.0, 100.0));
        assert_eq!(panel(&b, ROOM, Island::Clock, (300.0, 100.0)).right(), 800.0);
    }
    #[test]
    fn an_island_goes_into_the_nearest_gap() {
        use Island::*;
        let row = |v: &[Island]| Row { islands: v.to_vec(), joined: vec![] };
        let order = row(&[Start, Apps, Custom, Clock]);
        // The one of one's own is not on this screen.
        let wide = |i| (i != Custom).then_some(100.0);
        let to = |x| put_down(&order, wide, ROOM, Start, x);
        // They stand at 342, 450 and 558.
        assert_eq!(to(0.0), order);
        assert_eq!(to(390.0), order);
        assert_eq!(to(400.0), row(&[Apps, Custom, Start, Clock]));
        assert_eq!(to(900.0), row(&[Apps, Custom, Clock, Start]));
        assert_eq!(put_down(&order, wide, ROOM, Clock, 0.0), row(&[Clock, Start, Apps, Custom]));
    }
    #[test]
    fn islands_that_share_glass_travel_together() {
        use Island::*;
        let row = Row { islands: vec![Start, Apps, Tray, Clock], joined: vec![vec![Apps, Tray]] };
        assert_eq!(put_down(&row, |_| Some(100.0), ROOM, Tray, 900.0).islands, [Start, Clock, Apps, Tray]);
        // Nobody gets between the two.
        for x in 0..100 {
            let to = put_down(&row, |_| Some(100.0), ROOM, Clock, x as f32 * 10.0);
            assert_eq!(to.block(Apps), [Apps, Tray]);
        }
    }
    #[test]
    fn what_lies_on_an_island_can_become_one_with_it() {
        let b = two();
        let on = |x: f32| beneath(b.islands.iter().map(|i| (i.0, i.1)), &[Island::Pill], rect(x, 539.0, 100.0, BAR));
        assert!([95.0, 110.0, 240.0, 400.0, 790.0].into_iter().all(|x| on(x).is_none()));
        assert_eq!([115.0, 230.0, 620.0, 780.0].map(on), [Some(Island::Start), Some(Island::Start), Some(Island::Clock), Some(Island::Clock)]);
    }
    #[test]
    fn one_that_is_wider_than_the_bar_stays_on_the_screen() {
        let r = above(&two(), ROOM, 220.0, (900.0, 50.0));
        assert!(r.x >= 8.0 && r.right() <= 992.0);
    }
}
