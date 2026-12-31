//! The apps: those that are pinned and those that run.
use super::Cx;
use crate::act::Act;
use crate::ui::{paint_art, Art, Line, Live, Page, Tone};
use smoothly_compose::TextStyle;
use smoothly_core::settings::Edge;
use smoothly_core::tasks::{self, Shortcut, Task};
use smoothly_core::theme::{BAR, BUTTON, ISLAND_PAD};
use smoothly_core::{rect, Rect};
use smoothly_platform::apps::App;
use smoothly_platform::util::file_stem;
use smoothly_platform::wins::Win;
use std::collections::HashMap;

/// The most room for the name of the app in front, beside its icon.
const NAME: f32 = 92.0;
const GAP: f32 = 2.0;

#[derive(Default)]
pub struct Apps {
    pub installed: Vec<App>,
    pub shortcuts: Vec<Shortcut>,
    pub windows: Vec<Win>,
    pub tasks: Vec<Task>,
    /// Which app each window belongs to.
    pub owner: HashMap<isize, String>,
    /// Names of programs that are in no list of apps.
    pub names: HashMap<String, String>,
    pub order: Vec<String>,
    /// The window in front.
    pub active: isize,
    /// Windows by when they were used, the last one first.
    pub recent: Vec<isize>,
}

impl Apps {
    pub fn name(&self, id: &str) -> String {
        let known = self.installed.iter().find(|a| a.id == id).map(|a| a.name.clone());
        known.or_else(|| self.names.get(id).cloned()).unwrap_or_else(|| file_stem(id))
    }
    /// The name without what only tells editions apart, such as "(64-bit)", for where there is little room.
    pub fn short(&self, id: &str) -> String {
        let name = self.name(id);
        match name.split_once(" (") {
            Some((short, _)) if !short.trim().is_empty() => short.into(),
            _ => name,
        }
    }
    pub fn pins(&self, chosen: Option<&Vec<String>>) -> Vec<String> {
        let own: Vec<String> = self.shortcuts.iter().map(|s| s.id.clone()).collect();
        let list: Vec<(&str, &str)> = self.installed.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        tasks::mend(chosen.unwrap_or(&own), &self.shortcuts, &list, &self.shared())
    }
    fn shared(&self) -> Vec<&str> {
        self.installed.iter().map(|a| if a.shared { a.name.as_str() } else { "" }).collect()
    }
    /// Take in what is open now. Returns programs nobody has a name for yet.
    pub fn see(&mut self, all: Vec<(Win, Option<tasks::Aside>)>, chosen: Option<&Vec<String>>, hidden: &[String]) -> Vec<String> {
        let list: Vec<(&str, &str)> = self.installed.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let shared = self.shared();
        let pins = self.pins(chosen);
        let mut owner = HashMap::new();
        for (w, _) in all.iter().filter(|w| w.1.is_none()) {
            let was = self.owner.get(&w.hwnd).map_or("", |o| o);
            let id = tasks::own_shortcut(&w.aumid, &self.shortcuts, &list).map(str::to_string).unwrap_or_else(|| {
                let app = match tasks::match_window(&w.aumid, &w.exe, &w.title, was, &list, &shared) {
                    Some(i) => list[i].0,
                    None if !w.exe.is_empty() => &w.exe,
                    None => &w.aumid,
                };
                tasks::pinned_as(app, &pins, &self.shortcuts).to_string()
            });
            owner.insert(w.hwnd, id);
        }
        let windows: Vec<Win> = all.into_iter().filter(|w| w.1.is_none()).map(|w| w.0).collect();
        let pairs: Vec<_> = windows.iter().map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
        let mut unknown: Vec<String> = owner.values().filter(|id| id.contains(":\\") && !self.names.contains_key(*id) && !self.installed.iter().any(|a| a.id == **id)).cloned().collect();
        unknown.sort();
        unknown.dedup();
        self.tasks = tasks::arrange(&mut self.order, &pins, &pairs, hidden);
        (self.windows, self.owner) = (windows, owner);
        unknown
    }
    /// The app that a program is, by one of its windows or by its file.
    pub fn of_program(&self, window: isize, exe: &str) -> String {
        if let Some(o) = self.owner.get(&window) {
            return o.clone();
        }
        self.known_as("", exe)
    }
    /// The app that a notification is from. Some programs send theirs under a name of their own.
    pub fn of_sender(&self, aumid: &str, name: &str) -> String {
        let same = |a: &str| a.eq_ignore_ascii_case(aumid);
        if let Some(o) = self.windows.iter().find(|w| !aumid.is_empty() && same(&w.aumid)).and_then(|w| self.owner.get(&w.hwnd)) {
            return o.clone();
        }
        if self.installed.iter().any(|a| same(&a.id) || same(&a.target)) {
            return self.known_as(aumid, aumid);
        }
        let named = self.installed.iter().find(|a| !name.is_empty() && a.name.eq_ignore_ascii_case(name));
        named.map_or_else(|| self.known_as(aumid, aumid), |a| self.known_as(&a.id, ""))
    }
    fn known_as(&self, aumid: &str, exe: &str) -> String {
        let list: Vec<(&str, &str)> = self.installed.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let id = tasks::match_app(aumid, exe, &list).map_or(if aumid.is_empty() { exe } else { aumid }, |i| list[i].0);
        // Pinned by a shortcut of its own, it has the name of that one.
        let pins: Vec<String> = self.tasks.iter().map(|t| t.id.clone()).collect();
        tasks::pinned_as(id, &pins, &self.shortcuts).to_string()
    }
    pub fn is_active(&self, t: &Task) -> bool {
        t.windows.contains(&self.active)
    }
    pub fn windows_of(&self, id: &str) -> Vec<&Win> {
        self.windows.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect()
    }
}

/// Where each app has its button on the island.
pub fn places(cx: Cx) -> Vec<(Task, Rect)> {
    let apps = &cx.m.apps;
    let named = names(cx);
    let wide = |t: &Task| if named && apps.is_active(t) { 50.0 + cx.fonts.measure(&apps.short(&t.id), 13.0, 500, None).0.ceil().min(NAME) } else { BUTTON };
    let mut all: Vec<(&Task, f32)> = apps.tasks.iter().map(|t| (t, wide(t))).collect();
    fit(&mut all, if cx.upright() { cx.tall } else { cx.room } - SIDES, |t| (apps.is_active(t), !t.windows.is_empty()));
    let mut x = ISLAND_PAD;
    all.into_iter()
        .map(|(t, w)| {
            let r = if cx.upright() { rect(ISLAND_PAD, x, BUTTON, BUTTON) } else { rect(x, ISLAND_PAD, w, BUTTON) };
            x += w + GAP;
            (t.clone(), r)
        })
        .collect()
}
/// Whether the app in front has its name beside it. In a column there is no room for that.
fn names(cx: Cx) -> bool {
    cx.m.settings.bar.app_name && !cx.upright()
}
/// The place of the line that says something about an app: on the side of the edge that the bar stands on.
fn mark(edge: Edge, at: Rect) -> Rect {
    match edge {
        Edge::Bottom => rect(at.x + 7.0, at.bottom() - 3.0, 22.0, 3.0),
        Edge::Top => rect(at.x + 7.0, at.y, 22.0, 3.0),
        Edge::Left => rect(at.x, at.y + 7.0, 3.0, 22.0),
        Edge::Right => rect(at.right() - 3.0, at.y + 7.0, 3.0, 22.0),
    }
}
/// So that the island gets no longer than that.
pub fn within(cx: Cx, long: f32) -> Cx {
    let room = (long - 2.0 * ISLAND_PAD + GAP + SIDES).max(0.0);
    if cx.upright() {
        Cx { tall: room, ..cx }
    } else {
        Cx { room, ..cx }
    }
}
/// What Start, the clock and the space around them need beside the apps.
const SIDES: f32 = 270.0;
/// Leave out what there is no room for: from the right, first apps that are not running, never the active one.
/// `state`: is it active, is it running?
fn fit<T>(all: &mut Vec<(T, f32)>, room: f32, state: impl Fn(&T) -> (bool, bool)) {
    while all.iter().map(|a| a.1 + GAP).sum::<f32>() > room {
        let last = all.iter().rposition(|a| state(&a.0) == (false, false)).or_else(|| all.iter().rposition(|a| !state(&a.0).0));
        let Some(i) = last else { return };
        all.remove(i);
    }
}

pub fn island(cx: Cx) -> Page {
    let places = places(cx);
    let mut page = match places.last() {
        Some(p) => Page::new(p.1.right() + ISLAND_PAD, p.1.bottom() + ISLAND_PAD),
        None => Page::new(0.0, BAR),
    };
    // After all the lines, so that those stay in their order when an app starts.
    let mut badges = vec![];
    for (task, at) in places {
        let art = cx.m.pictures.art(&task.id);
        let name = cx.m.apps.short(&task.id);
        let says = super::badges::says(cx.m, &task.id).map(|s| (super::badges::wide(cx, &s), s));
        badges.push((task.id.clone(), (at.x + 18.0, at.y + 18.0), says.as_ref().map(|s| s.1.clone())));
        let (active, running) = (cx.m.apps.is_active(&task), !task.windows.is_empty());
        let several = task.windows.len() > 1;
        let named = active && names(cx);
        let words = rect(at.x + 38.0, at.y, at.w - 48.0, at.h);
        // Twice is enough to read it. Something that never rests at the edge of one's sight is tiring.
        let passes = cx.pass(&mut page, words, &name, TextStyle::new(13.0, 500, cx.t().text), named, Some(2));
        // The line under it says that it runs, and how far it is with what it does.
        let rests = running.then(|| Line { w: if active { 14.0 } else { [4.0, 9.0][several as usize] }, share: None, busy: false, tone: if active { Tone::Accent } else { Tone::Dim } });
        if let Some(l) = super::jobs::of_app(cx.m, &task.id).or(rests) {
            page.live.push((mark(cx.edge, at), Live::Line(l)));
        }
        page.part(at, (task.id.clone(), art.key(), name.clone(), active, (named, passes), says.as_ref().map(|s| s.1.clone())), move |ui| {
            let (a, t) = (ui.area(), ui.t);
            if active {
                ui.p.fill(a, t.r.button, t.fill);
            }
            let mark = rect(7.0, 7.0, 22.0, 22.0);
            super::badges::beside(ui.p, (18.0, 18.0), says.as_ref().map(|s| (s.1.as_str(), s.0)), |p| paint_art(p, &art, mark, t.r.icon));
            if named && !passes {
                ui.text(&name, rect(38.0, 0.0, a.w - 48.0, a.h), TextStyle::new(13.0, 500, t.text));
            }
            ui.zone(a, t.r.button, Act::App(task.id.clone()), &name);
        });
    }
    for (id, middle, says) in badges {
        super::badges::put(cx, &mut page, &id, middle, says);
    }
    page
}

/// A window in a row of previews: its picture, its icon and title.
pub const PREVIEW: (f32, f32) = (196.0, 6.0 + 103.0 + 33.0);
/// Where the picture goes within such a card.
pub fn picture(card: Rect) -> Rect {
    rect(card.x + 6.0, card.y + 6.0, card.w - 12.0, 103.0)
}
pub fn window_card<'a>(cx: Cx<'a>, page: &mut Page<'a>, at: Rect, hwnd: isize, closable: bool, chosen: bool) {
    let apps = &cx.m.apps;
    let Some(w) = apps.windows.iter().find(|w| w.hwnd == hwnd) else { return };
    let id = apps.owner.get(&hwnd).cloned().unwrap_or_default();
    let art: Art = cx.m.pictures.art(&id);
    let title = if w.title.is_empty() { apps.name(&id) } else { w.title.clone() };
    let minimized = w.minimized;
    page.thumbs.push((hwnd, picture(at)));
    let words = rect(35.0, 114.0, at.w - 35.0 - if closable { 38.0 } else { 9.0 }, 24.0);
    let passes = cx.pass(page, words.offset(at.x, at.y), &title, TextStyle::new(13.0, 400, cx.t().text), chosen || cx.over(&Act::Window(hwnd)), None);
    page.part(at, (title.clone(), art.key(), closable, chosen, minimized, passes), move |ui| {
        let (a, t) = (ui.area(), ui.t);
        if chosen {
            ui.p.fill(a, t.r.card, t.fill);
            ui.p.stroke(a, t.r.card, 2.0, t.accent);
        }
        let pic = picture(a);
        ui.p.fill(pic, t.r.inner, t.card);
        // Only where there may be no picture. Elsewhere it would shine through while that comes and goes.
        if minimized {
            ui.art(&art, pic.center(32.0, 32.0), t.r.inner);
        }
        ui.art(&art, rect(9.0, 117.0, 18.0, 18.0), t.r.upto(5.0));
        if !passes {
            ui.text(&title, words, TextStyle::new(13.0, 400, t.text));
        }
        ui.zone(a, t.r.card, Act::Window(hwnd), &title);
        if closable {
            let x = rect(a.w - 34.0, 112.0, 28.0, 28.0);
            ui.icon(crate::icon::Icon::Close, x, 15.0, t.dim);
            ui.zone(x, t.r.inner, Act::CloseWindow(hwnd), crate::lang::t("Cerrar", "Close"));
        }
    });
}
/// The windows of an app side by side along the bar, for pointing at its button.
pub fn previews<'a>(cx: Cx<'a>, id: &str, most: f32) -> Page<'a> {
    let all: Vec<isize> = cx.m.apps.windows_of(id).iter().map(|w| w.hwnd).collect();
    let (w, h) = PREVIEW;
    // How far it is from one to the next.
    let (dx, dy) = if cx.upright() { (0.0, h + 8.0) } else { (w + 8.0, 0.0) };
    let fit = (((most - 20.0 + 8.0) / (dx + dy)) as usize).max(1);
    let n = all.len().min(fit);
    let more = n.max(1) as f32 - 1.0;
    let mut page = Page::new(20.0 + w + more * dx, 20.0 + h + more * dy);
    for (i, window) in all.into_iter().take(n).enumerate() {
        window_card(cx, &mut page, rect(10.0 + i as f32 * dx, 10.0 + i as f32 * dy, w, h), window, true, false);
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn apps_without_room_are_left_out_from_the_right() {
        let make = || vec![('p', 40.0), ('r', 40.0), ('p', 40.0), ('a', 90.0), ('r', 40.0)];
        let left = |room: f32| {
            let mut v = make();
            fit(&mut v, room, |c| (*c == 'a', *c != 'p'));
            v.into_iter().map(|a| a.0).collect::<String>()
        };
        assert_eq!([900.0, 250.0, 215.0, 100.0, 1.0].map(left), ["prpar", "prar", "rar", "a", "a"]);
    }
}
