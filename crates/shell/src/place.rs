//! Where things go on a screen, in its own units.
use crate::modules::{self, jobs, rest, Cx};
use crate::ui::Page;
use smoothly_compose::Form;
use smoothly_core::settings::{Align, Dock, Edge, Island, Row};
use smoothly_core::theme::BAR;
use smoothly_core::{rect, Rect};

/// The islands with what is on them, side by side along the edge they stand on.
pub struct Bar<'a> {
    pub room: Room,
    pub islands: Vec<(Island, Rect, Page<'a>)>,
    /// The pieces of glass they are on.
    pub plates: Vec<(Vec<Island>, Rect)>,
}
/// A screen, as large as it is in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub w: f32,
    pub h: f32,
    pub gap: f32,
    pub dock: Dock,
}
impl Room {
    fn size(&self) -> (f32, f32) {
        (self.w, self.h)
    }
    /// How long the edge is that the bar stands on, and how far it is from there to the other one.
    pub fn turned(&self) -> (f32, f32) {
        self.dock.edge.turn(self.size())
    }
    /// A place as it is when the edge of the bar is the lower one. Everything here is worked out that way.
    pub fn flat(&self, r: Rect) -> Rect {
        self.dock.edge.flat(r, self.size())
    }
    /// And where that is on the screen.
    pub fn stand(&self, r: Rect) -> Rect {
        self.dock.edge.stand(r, self.size())
    }
    pub fn flat_point(&self, p: (f32, f32)) -> (f32, f32) {
        self.dock.edge.flat_point(p, self.size())
    }
    pub fn upright(&self) -> bool {
        self.dock.edge.upright()
    }
    /// Where the bar begins, seen from the middle of the screen.
    pub fn top(&self) -> f32 {
        self.turned().1 - self.gap - BAR
    }
}

/// Whether a point is near the bar, all of it flat. While that is hidden, only what is below `edge` counts. `far`: so much more of everything.
pub fn near(bar: Rect, edge: Option<f32>, (x, y): (f32, f32), far: f32) -> bool {
    const AROUND: f32 = 24.0;
    let out = AROUND + far;
    y >= edge.map_or(bar.y - out, |e| e - far) && x >= bar.x - out && x <= bar.right() + out
}

/// What a narrow screen, or one with many apps open, does without: the first one first.
const SPARE: [Island; 8] = [Island::Custom, Island::Tools, Island::Ai, Island::Performance, Island::Pill, Island::Language, Island::Tray, Island::Controls];

/// How much of the edge a page takes.
fn long(room: &Room, p: &Page) -> f32 {
    if p.w <= 0.0 || p.h <= 0.0 {
        0.0
    } else if room.upright() {
        p.h
    } else {
        p.w
    }
}
/// Where each piece of glass begins, all of them so long: in one row, or a part of them at either end.
fn begin(room: &Room, blocks: &[Vec<Island>], long: &[f32]) -> Vec<f32> {
    let (edge, gap) = (room.turned().0, room.gap);
    // With the gaps behind them.
    let sum = |v: &[f32]| v.iter().map(|w| w + gap).sum::<f32>();
    let row = |x: f32, v: &[f32]| -> Vec<f32> { (0..v.len()).map(|n| x + sum(&v[..n])).collect() };
    // Whole units, so nothing between them is blurred at common scales.
    let middle = |w: f32| ((edge - w + gap) / 2.0).round();
    let all = sum(long);
    match room.dock.align {
        Align::Start => row(gap, long),
        Align::Center => row(middle(all), long),
        Align::End => row((edge - all).round(), long),
        Align::Spread => {
            // The music stands in the middle, with its bubble. Without it everything from the apps on is at one end.
            let at = |i: Island| blocks.iter().position(|b| b.contains(&i));
            let (from, to) = match (at(Island::Pill), at(Island::Bubble)) {
                (Some(p), Some(b)) => (p.min(b), p.max(b) + 1),
                (Some(p), None) => (p, p + 1),
                _ => at(Island::Apps).map_or((0, 0), |n| (n + 1, n + 1)),
            };
            let [a, b, c] = [&long[..from], &long[from..to], &long[to..]];
            let (first, last) = (gap + sum(a), edge - sum(c));
            let mid = middle(sum(b)).min(last - sum(b)).max(first);
            [row(gap, a), row(mid, b), row(last.max(mid + sum(b)).round(), c)].concat()
        }
    }
}

pub fn bar<'a>(cx: Cx<'a>, room: Room, row: &Row) -> Bar<'a> {
    let mut pages: Vec<(Island, Page)> = row.islands.iter().map(|i| (*i, modules::island(cx, *i))).filter(|p| long(&room, &p.1) > 0.0).collect();
    let blocks = |v: &[(Island, Page)]| row.blocks(|i| v.iter().any(|p| p.0 == i));
    let all = |v: &[(Island, Page)]| v.iter().map(|p| long(&room, &p.1)).sum::<f32>() + room.gap * blocks(v).len().saturating_sub(1) as f32;
    let bubbles = jobs::bubbles(cx.m);
    // In a column the pill is too small to give anything away.
    let spare = if bubbles && room.upright() { BAR + room.gap } else { 0.0 };
    for i in SPARE {
        if all(&pages) + spare <= room.turned().0 - 2.0 * room.gap {
            break;
        }
        pages.retain(|p| p.0 != i);
    }
    // What is left has to fit, so there are as many apps as there is room for.
    let over = all(&pages) + spare - (room.turned().0 - 2.0 * room.gap);
    if let Some(p) = pages.iter_mut().find(|p| p.0 == Island::Apps).filter(|_| over > 0.0) {
        p.1 = modules::apps::island(modules::apps::within(cx, long(&room, &p.1) - over));
    }
    let mut blocks = blocks(&pages);
    if bubbles {
        blow(cx, &room, &mut pages, &mut blocks);
    }
    let mut left = pages.iter().map(|p| long(&room, &p.1));
    let longs: Vec<f32> = blocks.iter().map(|b| left.by_ref().take(b.len()).sum()).collect();
    let y = room.top();
    let mut plates = vec![];
    let mut islands = vec![];
    let mut pages = pages.into_iter();
    for ((from, b), w) in begin(&room, &blocks, &longs).into_iter().zip(blocks).zip(longs) {
        let mut x = from;
        for (n, (i, mut p)) in pages.by_ref().take(b.len()).enumerate() {
            // The strip for the desktop is a line itself.
            if n > 0 && i != Island::Desktop {
                let line = if room.upright() { rect(15.0, 0.0, BAR - 30.0, 1.0) } else { rect(0.0, 15.0, 1.0, BAR - 30.0) };
                p.part(line, "between", |ui| ui.p.fill(ui.area(), 0.0, ui.t.text.alpha(0.16)));
            }
            let w = long(&room, &p);
            islands.push((i, room.stand(rect(x, y, w, BAR)), p));
            x += w;
        }
        plates.push((b, room.stand(rect(from, y, w, BAR))));
    }
    let bar = Bar { room, islands, plates };
    if cx.m.rest.screens.contains(&cx.screen) {
        return bar.asleep(cx);
    }
    bar
}
/// Let the pill give a part of itself to a bubble beside it. All the others stay where they are.
fn blow<'a>(cx: Cx<'a>, room: &Room, pages: &mut Vec<(Island, Page<'a>)>, blocks: &mut Vec<Vec<Island>>) {
    let Some(n) = blocks.iter().position(|b| b.contains(&Island::Pill)) else { return };
    let Some(at) = pages.iter().position(|p| p.0 == Island::Pill) else { return };
    let alone = [blocks[n].last(), blocks[n].first()].map(|i| i == Some(&Island::Pill));
    let whole = jobs::BUBBLE + room.gap;
    if !room.upright() {
        pages[at].1.w -= whole;
    }
    let mut bubble = |w: f32, at: usize| pages.insert(at, (Island::Bubble, jobs::bubble(cx, if room.upright() { BAR } else { w })));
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
        let at = self.room.stand(rect(l + cx.m.rest.shift, self.room.top(), r - l, BAR));
        let on = self.islands.iter().map(|i| i.0).chain([Island::Rest]).collect();
        Bar { room: self.room, islands: vec![(Island::Rest, at, rest::page(cx, r - l))], plates: vec![(on, at)] }
    }
    pub fn find(&self, i: Island) -> Option<Rect> {
        self.islands.iter().find(|p| p.0 == i).map(|p| p.1)
    }
    /// Take the glass with this one out of the row: it begins where the pointer carries it, a little higher than the others.
    pub fn carry(&mut self, i: Island, x: f32) {
        let room = self.room;
        let Some((all, at)) = self.plates.iter_mut().find(|p| p.0.contains(&i)) else { return };
        let by = x - room.flat(*at).x;
        let moved = |r: Rect| room.stand(room.flat(r).offset(by, -LIFT));
        *at = moved(*at);
        self.islands.iter_mut().filter(|p| all.contains(&p.0)).for_each(|p| p.1 = moved(p.1));
    }
    /// Where it begins and ends along its edge.
    fn ends(&self) -> Option<(f32, f32)> {
        Some((self.room.flat(self.plates.first()?.1).x, self.room.flat(self.plates.last()?.1).right()))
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
/// How the bar was when an island was taken, flat. What the pointer aims at is read from that, so nothing gives way under it.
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
    /// How far the pointer has come since, along the edge and towards it.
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

/// Something so large beside the bar, with its middle at `x` along the edge: within the ends of the bar as long as it
/// fits there, and within the screen in any case.
pub fn above(bar: &Bar, x: f32, size: (f32, f32)) -> Rect {
    let (room, (w, h)) = (&bar.room, bar.room.dock.edge.turn(size));
    let screen = (room.gap, room.turned().0 - room.gap);
    let (l, r) = bar.ends().filter(|(l, r)| r - l >= w).unwrap_or(screen);
    let left = (x - w / 2.0).min(r - w).min(screen.1 - w).max(l).max(room.gap);
    room.stand(rect(left.round(), room.top() - room.gap - h, w, h))
}
/// The same for what stands so near to that place by itself, without regard to where the bar ends.
pub fn panel_at(bar: &Bar, x: f32, size: (f32, f32)) -> Rect {
    let (room, (w, h)) = (&bar.room, bar.room.dock.edge.turn(size));
    let left = (x - w / 2.0).min(room.turned().0 - room.gap - w).max(room.gap);
    room.stand(rect(left, room.top() - room.gap - h, w, h))
}
/// The middle of something along the edge.
pub fn along(room: &Room, r: Rect) -> f32 {
    room.flat(r).cx()
}
pub fn panel(bar: &Bar, home: Island, size: (f32, f32)) -> Rect {
    let x = bar.find(home).map_or(bar.room.turned().0 / 2.0, |r| along(&bar.room, r));
    above(bar, x, size)
}
/// A panel that is open while the bar goes somewhere else, or while it gets another size: it stays where the pointer
/// is, as far as the bar and the screen let it. `was` is where it is now.
pub fn stay(bar: &Bar, was: Rect, size: (f32, f32)) -> Rect {
    let (room, was) = (&bar.room, bar.room.flat(was));
    let (w, h) = room.dock.edge.turn(size);
    // Its upper left corner stays, so what is on it does too.
    let y = if matches!(room.dock.edge, Edge::Top | Edge::Left) { was.bottom() - h } else { was.y };
    let (x, y) = (was.x.min(room.turned().0 - room.gap - w).max(room.gap), y.min(room.top() - room.gap - h).max(room.gap));
    room.stand(rect(x.round(), y.round(), w, h))
}

pub fn menu(bar: &Bar, m: &modules::menu::Menu, size: (f32, f32)) -> Rect {
    let (room, (w, h)) = (&bar.room, bar.room.dock.edge.turn(size));
    let x = (m.x - w / 2.0).min(room.turned().0 - room.gap - w).max(room.gap);
    let bottom = m.bottom.min(room.top() - room.gap).max(h + room.gap);
    room.stand(rect(x.round(), (bottom - h).round(), w, h))
}

/// What small glass opens from: as long as what it belongs to and right beside it, within the place it will have.
pub fn bud(room: &Room, at: Rect, x: f32, w: f32) -> Rect {
    let at = room.flat(at);
    let (w, h) = (w.max(BAR).min(at.w), BAR.min(at.h));
    room.stand(rect((x - w / 2.0).clamp(at.x, at.right() - w), at.bottom() - h, w, h))
}

/// The shape of the glass that `pill` is on, flat, as wide as `card` is when that grows out of it.
pub fn form(pill: Rect, bar: Rect, card: Option<f32>, gap: f32, t: &smoothly_core::theme::Theme) -> Form {
    Form { pill, bar, wide: ((card.unwrap_or(pill.w) - pill.w) / 2.0).max(0.0), lean: 0.0, gap, pill_radius: t.r.island, card_radius: t.r.panel }
}
/// How far something of that depth reaches out of the bar, and where it is. `neck`: with a gap to it, like a card.
/// Without that it is a part of the island.
pub fn tongue(room: &Room, from: Rect, size: (f32, f32), neck: bool) -> (f32, Rect) {
    let (from, (w, h)) = (room.flat(from), room.dock.edge.turn(size));
    let up = h + if neck { room.gap } else { 0.0 };
    (up, room.stand(rect(from.cx() - w / 2.0 + lean(room, from, w), from.y - up, w, h)))
}
/// How far something so long that comes out of `from`, flat, has to make way for an end of the screen. It stays above all of `from`.
pub fn lean(room: &Room, from: Rect, w: f32) -> f32 {
    if w <= from.w {
        return 0.0;
    }
    let usual = from.cx() - w / 2.0;
    usual.min(room.turned().0 - room.gap - w).max(room.gap).clamp(from.right() - w, from.x) - usual
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_card_stays_on_the_screen_and_above_what_it_comes_from() {
        let at = |x: f32, w: f32| tongue(&ROOM, rect(x, 544.0, 272.0, BAR), (w, 100.0), true).1;
        assert_eq!(at(400.0, 400.0).x, 336.0, "in the middle");
        assert_eq!(at(8.0, 400.0).x, 8.0);
        assert_eq!(at(720.0, 400.0).right(), 992.0);
        assert_eq!(at(8.0, 200.0).x, 44.0, "a small one is over it anyway");
        let low = Room { w: 600.0, h: 1000.0, dock: Dock { edge: Edge::Left, align: Align::Start }, ..ROOM };
        assert_eq!(tongue(&low, rect(8.0, 20.0, BAR, BAR), (300.0, 270.0), true).1.y, 8.0);
    }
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
    const ROOM: Room = Room { w: 1000.0, h: 600.0, gap: 8.0, dock: Dock { edge: Edge::Bottom, align: Align::Center } };
    fn two() -> Bar<'static> {
        let y = 544.0;
        let make = |i, x: f32, w: f32| (i, rect(x, y, w, BAR), Page::new(w, BAR));
        let islands = vec![make(Island::Start, 200.0, 48.0), make(Island::Clock, 700.0, 100.0)];
        Bar { room: ROOM, plates: islands.iter().map(|i| (vec![i.0], i.1)).collect(), islands }
    }
    /// The same bar on every edge of a screen that is as long there.
    fn on(edge: Edge, align: Align) -> Bar<'static> {
        let (w, h) = edge.turn((1000.0, 600.0));
        let room = Room { w, h, gap: 8.0, dock: Dock { edge, align } };
        let flat = two();
        let turn = |r: Rect| room.stand(r);
        Bar { room, islands: vec![], plates: flat.plates.iter().map(|p| (p.0.clone(), turn(p.1))).collect() }
    }
    #[test]
    fn panels_open_towards_the_middle_from_every_edge() {
        for edge in Edge::ALL {
            let b = on(edge, Align::Center);
            for x in [0.0, 220.0, 500.0, 990.0] {
                let r = above(&b, x, (300.0, 100.0));
                assert_eq!((r.w, r.h), (300.0, 100.0), "{edge:?}: it is not turned itself");
                assert!(r.x >= 8.0 && r.y >= 8.0 && r.right() <= b.room.w - 8.0 && r.bottom() <= b.room.h - 8.0);
                // As far from the bar as from everything else, and what it opens from lies in it.
                assert_eq!(b.room.flat(r).bottom(), 536.0);
                let seed = b.room.flat(bud(&b.room, r, x, 40.0));
                assert!(seed.bottom() == 536.0 && seed.x >= b.room.flat(r).x && seed.right() <= b.room.flat(r).right());
            }
        }
    }
    #[test]
    fn a_panel_stays_where_it_is_while_the_bar_moves() {
        let was = rect(400.0, 100.0, 300.0, 200.0);
        for edge in Edge::ALL {
            assert_eq!(
                stay(&on(edge, Align::Center), was, (300.0, 200.0)),
                if edge.upright() { rect(292.0 - 56.0 * (edge == Edge::Right) as u8 as f32, 100.0, 300.0, 200.0) } else { was },
                "{edge:?}"
            );
        }
        // It makes way for a bar that comes to where it is.
        let r = stay(&on(Edge::Top, Align::Center), rect(400.0, 8.0, 300.0, 200.0), (300.0, 200.0));
        assert_eq!(r, rect(400.0, 64.0, 300.0, 200.0));
        // A larger one grows away from what it hangs on.
        assert_eq!(stay(&on(Edge::Left, Align::Center), rect(64.0, 300.0, 300.0, 200.0), (300.0, 500.0)).y, 300.0);
    }
    #[test]
    fn the_islands_stand_where_they_are_wanted() {
        use Island::*;
        let blocks = vec![vec![Start], vec![Apps], vec![Pill], vec![Clock]];
        let long = [48.0, 152.0, 200.0, 100.0];
        for edge in Edge::ALL {
            let at = |align| begin(&on(edge, align).room, &blocks, &long);
            assert_eq!(at(Align::Start), [8.0, 64.0, 224.0, 432.0]);
            assert_eq!(at(Align::Center), [238.0, 294.0, 454.0, 662.0]);
            assert_eq!(at(Align::End), [468.0, 524.0, 684.0, 892.0]);
            assert_eq!(at(Align::Spread), [8.0, 64.0, 400.0, 892.0]);
        }
        let room = on(Edge::Left, Align::Spread).room;
        // The music makes way for those before it, and for those after it.
        assert_eq!(begin(&room, &blocks, &[48.0, 500.0, 200.0, 100.0]), [8.0, 64.0, 572.0, 892.0]);
        assert_eq!(begin(&room, &blocks, &[48.0, 100.0, 200.0, 450.0]), [8.0, 64.0, 334.0, 542.0]);
        // Without it the others are at the ends all the same.
        assert_eq!(begin(&room, &[vec![Apps], vec![Clock], vec![Desktop]], &[300.0, 100.0, 20.0]), [8.0, 864.0, 972.0]);
        assert_eq!(begin(&room, &[vec![Clock]], &[100.0]), [892.0]);
    }
    #[test]
    fn small_glass_opens_within_its_own_place() {
        let at = rect(100.0, 300.0, 272.0, 200.0);
        assert_eq!(bud(&ROOM, at, 236.0, 40.0), rect(212.0, 452.0, 48.0, 48.0));
        // Pushed aside by the edge of the screen it still opens on the side it belongs to.
        assert_eq!(bud(&ROOM, at, 90.0, 60.0), rect(100.0, 452.0, 60.0, 48.0));
    }
    #[test]
    fn panels_stay_within_the_bar() {
        let b = two();
        assert_eq!(panel(&b, Island::Start, (300.0, 100.0)), rect(200.0, 436.0, 300.0, 100.0));
        assert_eq!(panel(&b, Island::Clock, (300.0, 100.0)).right(), 800.0);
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
        let r = above(&two(), 220.0, (900.0, 50.0));
        assert!(r.x >= 8.0 && r.right() <= 992.0);
    }
}
