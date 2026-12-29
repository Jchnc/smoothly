//! Where things go on a screen, in its own units.
use crate::modules::{self, jobs, rest, Cx};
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

/// Whether a point is near the bar. While that is hidden, only what is below `edge` counts. `far`: so much more of everything.
pub fn near(bar: Rect, edge: Option<f32>, (x, y): (f32, f32), far: f32) -> bool {
    const AROUND: f32 = 24.0;
    let out = AROUND + far;
    y >= edge.map_or(bar.y - out, |e| e - far) && x >= bar.x - out && x <= bar.right() + out
}

/// What a narrow screen, or one with many apps open, does without: the first one first.
const SPARE: [Island; 7] = [Island::Custom, Island::Ai, Island::Performance, Island::Pill, Island::Language, Island::Tray, Island::Controls];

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
    let mut blocks = blocks(&pages);
    if jobs::bubbles(cx.m) {
        blow(cx, room.gap, &mut pages, &mut blocks);
    }
    let mut plates = vec![];
    let mut islands = vec![];
    let mut pages = pages.into_iter();
    for b in blocks {
        let from = x;
        for (n, (i, mut p)) in pages.by_ref().take(b.len()).enumerate() {
            // The strip for the desktop is a line itself.
            if n > 0 && i != Island::Desktop {
                p.part(rect(0.0, 15.0, 1.0, BAR - 30.0), "between", |ui| ui.p.fill(ui.area(), 0.0, ui.t.text.alpha(0.16)));
            }
            islands.push((i, rect(x, y, p.w, BAR), p));
            x += islands[islands.len() - 1].1.w;
        }
        plates.push((b, rect(from, y, x - from, BAR)));
        x += room.gap;
    }
    let bar = Bar { islands, plates, y };
    if cx.m.rest.screens.contains(&cx.screen) {
        return bar.asleep(cx);
    }
    bar
}
/// Let the pill give a part of itself to a bubble beside it. All the others stay where they are.
fn blow<'a>(cx: Cx<'a>, gap: f32, pages: &mut Vec<(Island, Page<'a>)>, blocks: &mut Vec<Vec<Island>>) {
    let Some(n) = blocks.iter().position(|b| b.contains(&Island::Pill)) else { return };
    let Some(at) = pages.iter().position(|p| p.0 == Island::Pill) else { return };
    let alone = [blocks[n].last(), blocks[n].first()].map(|i| i == Some(&Island::Pill));
    let whole = jobs::BUBBLE + gap;
    pages[at].1.w -= whole;
    let mut bubble = |w: f32, at: usize| pages.insert(at, (Island::Bubble, jobs::bubble(cx, w)));
    match alone {
        [true, _] => {
            bubble(jobs::BUBBLE, at + 1);
            blocks.insert(n + 1, vec![Island::Bubble]);
        }
        [_, true] => {
            bubble(jobs::BUBBLE, at);
            blocks.insert(n, vec![Island::Bubble]);
        }
        // Between two others it has no end where something could come loose.
        _ => {
            bubble(whole, at + 1);
            let i = blocks[n].iter().position(|i| *i == Island::Pill).unwrap_or(0);
            blocks[n].insert(i + 1, Island::Bubble);
        }
    }
}

impl<'a> Bar<'a> {
    /// All of it as one piece, as wide as before.
    fn asleep(self, cx: Cx<'a>) -> Bar<'a> {
        let Some((l, r)) = self.ends() else { return self };
        let at = rect(l + cx.m.rest.shift, self.y, r - l, BAR);
        let on = self.islands.iter().map(|i| i.0).chain([Island::Rest]).collect();
        Bar { islands: vec![(Island::Rest, at, rest::page(cx, at.w))], plates: vec![(on, at)], y: self.y }
    }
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

/// What letting go of an island comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// It goes back to where it was taken from.
    Home,
    Before(Island),
    After(Island),
    /// It becomes one with this one, on its left or on its right.
    Left(Island),
    Right(Island),
}
impl Aim {
    pub fn joins(self) -> bool {
        matches!(self, Aim::Left(_) | Aim::Right(_))
    }
}
/// How the bar was when an island was taken. What the pointer aims at is read from that, so nothing gives way under it.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub islands: Vec<(Island, Rect)>,
    pub plates: Vec<(Vec<Island>, Rect)>,
}
/// This share of a piece of glass at either end is for going past it, and no more than so many units.
const EDGE: (f32, f32) = (0.2, 26.0);
/// So far an island has to be pulled away from those it shares its glass with, before it comes off.
const TUG: f32 = 22.0;
/// How much of that the glass gives way until then.
const GIVES: f32 = 0.3;

/// What is being carried.
#[derive(Clone, Copy, Debug)]
pub struct Load {
    pub island: Island,
    /// All of its glass, and not only the island itself.
    pub whole: bool,
    /// How far the pointer has come since, to the right and down.
    pub by: (f32, f32),
}
/// Where the glass is while one of its islands is pulled at, but not hard enough yet.
pub fn give(x: f32, by: f32) -> f32 {
    x + by.clamp(-TUG, TUG) * GIVES
}
impl Plan {
    /// What it does to an island to be pulled at while it still is above its own glass.
    fn pulled(&self, l: Load, x: f32, (on, at): (&[Island], Rect), rest: &[Island]) -> Aim {
        let (first, last) = (rest[0], rest[rest.len() - 1]);
        let (leads, ends) = (on[0] == l.island, on[on.len() - 1] == l.island);
        // Away from the others, or up and out of the row.
        let (left, right, up) = (leads && l.by.0 < -TUG, ends && l.by.0 > TUG, l.by.1 < -TUG);
        if left || up && !ends && (leads || x < at.cx()) {
            return Aim::Before(first);
        }
        if right || up {
            return Aim::After(last);
        }
        let mut on = self.islands.iter().filter(|i| on.contains(&i.0) && i.0 != Island::Bubble);
        let Some((i, r)) = on.find(|i| x <= i.1.right()).copied() else { return Aim::Home };
        if i == l.island {
            return Aim::Home;
        }
        let edge = (at.w * EDGE.0).min(EDGE.1);
        if x < at.x + edge {
            return Aim::Before(first);
        }
        if x > at.right() - edge {
            return Aim::After(last);
        }
        // Among its own it only changes places.
        let own = self.islands.iter().find(|i| i.0 == l.island).map_or(x, |i| i.1.cx());
        match x < r.cx() {
            true if own < x && rest.iter().find(|b| self.right_of(**b, own)) == Some(&i) => Aim::Home,
            false if own > x && rest.iter().rfind(|b| !self.right_of(**b, own)) == Some(&i) => Aim::Home,
            true => Aim::Left(i),
            false => Aim::Right(i),
        }
    }
    fn right_of(&self, i: Island, x: f32) -> bool {
        self.islands.iter().any(|a| a.0 == i && a.1.x > x)
    }
    /// What an island that is carried is meant for, with the pointer at `x`: the glass under it, or a gap.
    pub fn aim(&self, l: Load, x: f32) -> Aim {
        let carried = l.island;
        let mut last = None;
        for (on, at) in &self.plates {
            let rest: Vec<Island> = on.iter().copied().filter(|i| on.contains(&carried) && !l.whole && *i != carried && *i != Island::Bubble).collect();
            // Those it was taken from are like any other glass, but for what is above itself.
            let (own, first, end) = match rest[..] {
                [] => (on.contains(&carried), on[0], on[on.len() - 1]),
                [first, ..] => (false, first, rest[rest.len() - 1]),
            };
            if x < at.x {
                // In the gap before it, or before them all.
                return match last {
                    _ if own => Aim::Home,
                    Some(Aim::Home) => Aim::Home,
                    _ => Aim::Before(first),
                };
            }
            if x <= at.right() {
                if !rest.is_empty() {
                    return self.pulled(l, x, (on, *at), &rest);
                }
                let edge = (at.w * EDGE.0).min(EDGE.1);
                return if own {
                    Aim::Home
                } else if x < at.x + edge {
                    Aim::Before(first)
                } else if x > at.right() - edge {
                    Aim::After(end)
                } else {
                    let under = self.islands.iter().filter(|i| on.contains(&i.0)).find(|i| x <= i.1.right());
                    let (i, r) = under.copied().unwrap_or((end, *at));
                    if x < r.cx() {
                        Aim::Left(i)
                    } else {
                        Aim::Right(i)
                    }
                };
            }
            last = Some(if own { Aim::Home } else { Aim::After(end) });
        }
        last.unwrap_or(Aim::Home)
    }
}
/// The row once `carried`, or the `whole` glass with it, has been let go there.
pub fn put_down(row: &Row, carried: Island, whole: bool, aim: Aim) -> Row {
    let own = if whole { row.block(carried) } else { vec![carried] };
    let (i, after) = match aim {
        Aim::Home => return row.clone(),
        Aim::Before(i) | Aim::Left(i) => (i, false),
        Aim::After(i) | Aim::Right(i) => (i, true),
    };
    let mut out = row.clone();
    if !whole {
        out.free(carried);
    }
    let other = out.block(i);
    out.islands.retain(|x| !own.contains(x));
    let Some(at) = out.islands.iter().position(|x| *x == i) else { return row.clone() };
    let at = at + after as usize;
    out.islands.splice(at..at, own.iter().copied());
    if aim.joins() {
        let all: Vec<Island> = out.islands.iter().copied().filter(|x| own.contains(x) || other.contains(x)).collect();
        out.connect(all[0], all[all.len() - 1]);
    }
    out
}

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

/// What small glass opens from: as wide as what it belongs to and right above it, within the place it will have.
pub fn bud(at: Rect, x: f32, w: f32) -> Rect {
    let (w, h) = (w.max(BAR).min(at.w), BAR.min(at.h));
    rect((x - w / 2.0).clamp(at.x, at.right() - w), at.bottom() - h, w, h)
}

/// The shape of the glass with the pill, as wide as its card is when it grows.
pub fn form(pill: Rect, bar: Rect, gap: f32, t: &smoothly_core::theme::Theme) -> Form {
    Form { pill, bar, wide: (modules::notes::CARD - pill.w) / 2.0, gap, pill_radius: t.r.island, card_radius: t.r.panel }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_hidden_bar_comes_back_from_the_edge_alone() {
        let bar = rect(400.0, 952.0, 800.0, 48.0);
        // In sight it stays while the pointer is around it, also below.
        assert!(near(bar, None, (600.0, 940.0), 0.0) && near(bar, None, (600.0, 1007.0), 0.0));
        assert!(!near(bar, None, (600.0, 900.0), 0.0) && !near(bar, None, (300.0, 970.0), 0.0));
        let edge = Some(996.0);
        assert!(near(bar, edge, (600.0, 1007.0), 0.0) && near(bar, edge, (390.0, 996.0), 0.0));
        assert!(!near(bar, edge, (600.0, 970.0), 0.0) && !near(bar, edge, (200.0, 1007.0), 0.0));
        assert!(near(bar, edge, (600.0, 800.0), 220.0));
    }
    const ROOM: Room = Room { w: 1000.0, h: 600.0, gap: 8.0 };
    fn two() -> Bar<'static> {
        let y = 544.0;
        let make = |i, x: f32, w: f32| (i, rect(x, y, w, BAR), Page::new(w, BAR));
        let islands = vec![make(Island::Start, 200.0, 48.0), make(Island::Clock, 700.0, 100.0)];
        Bar { plates: islands.iter().map(|i| (vec![i.0], i.1)).collect(), islands, y }
    }
    #[test]
    fn small_glass_opens_within_its_own_place() {
        let at = rect(100.0, 300.0, 272.0, 200.0);
        assert_eq!(bud(at, 236.0, 40.0), rect(212.0, 452.0, 48.0, 48.0));
        // Pushed aside by the edge of the screen it still opens on the side it belongs to.
        assert_eq!(bud(at, 90.0, 60.0), rect(100.0, 452.0, 60.0, 48.0));
    }
    #[test]
    fn panels_stay_within_the_bar() {
        let b = two();
        assert_eq!(panel(&b, ROOM, Island::Start, (300.0, 100.0)), rect(200.0, 436.0, 300.0, 100.0));
        assert_eq!(panel(&b, ROOM, Island::Clock, (300.0, 100.0)).right(), 800.0);
    }
    fn plan(row: &Row) -> Plan {
        let (mut x, mut p) = (0.0, Plan::default());
        for b in row.blocks(|_| true) {
            let from = x;
            for i in &b {
                p.islands.push((*i, rect(x, 0.0, 100.0, BAR)));
                x += 100.0;
            }
            p.plates.push((b, rect(from, 0.0, x - from, BAR)));
            x += 10.0;
        }
        p
    }
    fn all(island: Island) -> Load {
        Load { island, whole: true, by: (0.0, 0.0) }
    }
    /// Pull `i` out of its glass by so much, starting from its middle.
    fn pull(row: &Row, i: Island, by: (f32, f32)) -> Row {
        let p = plan(row);
        let x = p.islands.iter().find(|a| a.0 == i).unwrap().1.cx() + by.0;
        put_down(row, i, false, p.aim(Load { island: i, whole: false, by }, x))
    }
    #[test]
    fn an_island_comes_off_its_glass_with_a_little_pull() {
        use Island::*;
        let row = Row { islands: vec![Start, Tray, Controls, Clock, Desktop], joined: vec![vec![Tray, Controls, Clock]] };
        // They stand at 0, 110, 210, 310 and 420. A tremble changes nothing.
        for i in [Tray, Controls, Clock] {
            assert!([(9.0, 0.0), (-9.0, 0.0), (0.0, -9.0), (0.0, 60.0)].into_iter().all(|by| pull(&row, i, by) == row));
            // Up and out it always comes off, and the others stay together.
            let up = pull(&row, i, (0.0, -30.0));
            assert_eq!((up.block(i), up.joined.len(), up.joined[0].len()), (vec![i], 1, 2));
        }
        // Away from the others it comes off right where it is.
        let (l, r) = (pull(&row, Tray, (-30.0, 0.0)), pull(&row, Clock, (30.0, 0.0)));
        assert!(l.islands == row.islands && r.islands == row.islands);
        assert_eq!((l.joined, r.joined), (vec![vec![Controls, Clock]], vec![vec![Tray, Controls]]));
        // And it goes to any other place from there, alone.
        let far = pull(&row, Clock, (999.0, 0.0));
        assert_eq!((far.islands, far.joined), (vec![Start, Tray, Controls, Desktop, Clock], vec![vec![Tray, Controls]]));
        assert_eq!(pull(&row, Tray, (-110.0 + 10.0, 0.0)).block(Tray), [Start, Tray]);
    }
    #[test]
    fn islands_change_places_on_the_glass_they_share() {
        use Island::*;
        let row = Row { islands: vec![Tray, Controls, Clock], joined: vec![vec![Tray, Controls, Clock]] };
        let to = |i, x| pull(&row, i, (x, 0.0));
        assert_eq!(to(Tray, 80.0), row, "still before the middle of the next one");
        assert_eq!(to(Tray, 120.0).block(Tray), [Controls, Tray, Clock]);
        assert_eq!(to(Clock, -120.0).block(Tray), [Tray, Clock, Controls]);
        // Past the end it is on its own.
        assert_eq!((to(Tray, 240.0).islands, to(Tray, 240.0).joined), (vec![Controls, Clock, Tray], vec![vec![Controls, Clock]]));
    }
    #[test]
    fn an_island_goes_past_others_or_becomes_one_with_them() {
        use Island::*;
        let row = Row { islands: vec![Start, Apps, Tray, Clock], joined: vec![] };
        // They stand at 0, 110, 220 and 330.
        let to = |x: f32| put_down(&row, Start, true, plan(&row).aim(all(Start), x));
        assert!([-50.0, 50.0, 105.0].into_iter().all(|x| to(x) == row));
        assert_eq!(to(115.0).islands, row.islands);
        assert_eq!(to(205.0).islands, [Apps, Start, Tray, Clock]);
        assert_eq!(to(215.0).islands, [Apps, Start, Tray, Clock]);
        assert_eq!(to(999.0).islands, [Apps, Tray, Clock, Start]);
        assert!([115.0, 205.0, 215.0, 999.0].into_iter().all(|x| to(x).joined.is_empty()));
        assert_eq!(to(150.0).block(Start), [Start, Apps]);
        assert_eq!(to(170.0).block(Start), [Apps, Start]);
        assert_eq!(to(350.0 + 20.0).block(Start), [Start, Clock]);
        assert_eq!(plan(&row).aim(all(Clock), 215.0), Aim::Before(Tray));
    }
    #[test]
    fn islands_that_share_glass_travel_together() {
        use Island::*;
        let row = Row { islands: vec![Start, Apps, Tray, Clock], joined: vec![vec![Apps, Tray]] };
        assert_eq!(put_down(&row, Tray, true, plan(&row).aim(all(Tray), 999.0)).islands, [Start, Clock, Apps, Tray]);
        for x in 0..45 {
            let to = put_down(&row, Clock, true, plan(&row).aim(all(Clock), x as f32 * 10.0));
            // Nobody gets between the two without becoming one of them.
            assert!(to.block(Apps) == [Apps, Tray] || to.block(Apps).contains(&Clock) && to.block(Apps).contains(&Tray));
            assert_eq!(to.islands.len(), 4);
        }
        assert_eq!(put_down(&row, Clock, true, Aim::Right(Apps)).block(Apps), [Apps, Clock, Tray]);
    }
    #[test]
    fn one_that_is_wider_than_the_bar_stays_on_the_screen() {
        let r = above(&two(), ROOM, 220.0, (900.0, 50.0));
        assert!(r.x >= 8.0 && r.right() <= 992.0);
    }
}
