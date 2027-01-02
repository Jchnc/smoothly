//! What the mouse and the keyboard do.
use crate::act::{Act, Choice, Fold, Panel, PowerAct, Switch, Tab};
use crate::app::file_of_settings;
use crate::app::{App, Grip, Guest, Held, Tick};
use crate::drop;
use crate::icon::Icon;
use crate::install;
use crate::lang::t;
use crate::link::Msg;
use crate::modules::menu::{Menu, Of, Ties};
use crate::modules::switcher::Switcher;
use crate::modules::STRETCH;
use crate::modules::{controls::Password, jobs, pill, start, start::Goal};
use crate::place::{self, Aim, Load};
use crate::screen::Id;
use crate::win::{self, Button, Cursor, Ev, Ime};
use smoothly_core::commands::{Command, Step};
use smoothly_core::edit::{Move, TextBox};
use smoothly_core::jobs::{From, Jobs};
use smoothly_core::rect;
use smoothly_core::settings::{flip, Dock, Island, Look, Row, Turns};
use smoothly_core::tasks;
use smoothly_platform::keys::{self, Key};
use smoothly_platform::util::{self, session};
use smoothly_platform::who::{self, Playing, Way};
use smoothly_platform::{agents, apps, audio, clipboard, keyboard, media, net, night, notify, taskbar, tray, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// How long the pointer has to rest before something shows, and how long that stays without it. Milliseconds.
const PREVIEW: u64 = 320;
const NEXT_PREVIEW: u64 = 60;
const PREVIEW_OVER: u64 = 180;
/// How long files have to be held over an app before its window comes forward.
const REACH: u64 = 600;
/// How many units an island has to be moved before it comes along, so a click may tremble.
const TAKEN: f32 = 7.0;
/// The page of the settings about the island that this panel belongs to.
fn set_about(p: Panel) -> Option<Tab> {
    use crate::modules::options::about;
    match p {
        Panel::Music => about(Island::Pill),
        Panel::Performance => about(Island::Performance),
        Panel::Tools => about(Island::Tools),
        Panel::Calendar => about(Island::Clock),
        _ => None,
    }
}
/// These are nowhere in the settings, so they cannot be moved either.
pub fn comes_and_goes(i: Island) -> bool {
    matches!(i, Island::Bubble | Island::Rest)
}
/// How long it has to be over another one before the two are shown as one. Passing by does nothing.
const JOINS: u64 = 110;
/// Hundredths of volume for a notch of the wheel.
const NOTCH: i32 = 4;
const NEAR: u64 = 180;
const NEAR_OVER: u64 = 260;
/// The same for an island that comes out of a column.
const OUT: u64 = 120;
const OUT_OVER: u64 = 200;

impl App {
    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => {
                self.pointer = Some((h, x, y));
                if self.carry(x, y) {
                    return;
                }
                match self.held.clone() {
                    Some(held) if held.drag => self.drag(&held, x, false),
                    _ => self.point(),
                }
            }
            Ev::Leave(h) => {
                if self.pointer.is_some_and(|p| p.0 == h) && self.held.is_none() && self.grip.is_none() {
                    self.pointer = None;
                    self.point();
                }
            }
            Ev::Press(h, b, x, y) => {
                self.pointer = Some((h, x, y));
                self.point();
                self.press(h, b, x, y);
            }
            Ev::Release(h, b, x, y) => {
                self.pointer = Some((h, x, y));
                match b {
                    Button::Left => {
                        if !self.put_down() {
                            self.release(x, y);
                        }
                    }
                    Button::Right => self.context(x, y),
                    _ => {}
                }
            }
            Ev::Drag(h, at) => self.dragged(h, at),
            Ev::Drop(h, files, x, y) => self.dropped(h, files, x, y),
            Ev::Lost => {
                if let Some(held) = self.held.take() {
                    self.let_go(&held);
                }
                // It goes back to where it was.
                self.cancel(Tick::Join);
                self.dirty |= self.grip.take().is_some_and(|g| g.carried.is_some());
            }
            Ev::Wheel(h, w, x, y) => {
                self.pointer = Some((h, x, y));
                self.point();
                self.wheel(w, x, y);
            }
            Ev::Key(k) => {
                self.pressed_space = false;
                self.key(VIRTUAL_KEY(k));
            }
            Ev::Char(' ') if std::mem::take(&mut self.pressed_space) => {}
            Ev::Char(c) => {
                let on_button = self.focus.is_some();
                let typed = !c.is_control() && !(win::held(VK_CONTROL) && !win::held(VK_MENU));
                // With the keyboard on a button the space bar presses that.
                if let Some(f) = self.field().filter(|_| typed && !(c == ' ' && on_button)) {
                    f.insert(&c.to_string());
                    self.typed();
                }
            }
            Ev::Ime(i) => {
                let Some(f) = self.field() else { return };
                match i {
                    Ime::Preedit(s, at) => f.set_preedit(&s, at),
                    Ime::Commit(s) => f.commit_preedit(&s),
                    Ime::End => f.end_preedit(),
                }
                self.typed();
                self.place_ime();
            }
            _ => {}
        }
    }

    // The mouse.

    /// The pointer is somewhere, or nowhere on our glass.
    fn point(&mut self) {
        let at = self.pointer.and_then(|(h, x, y)| Some((self.screens.iter().find(|s| s.input == h)?, x, y)));
        let over = at.and_then(|(s, x, y)| Some((s.m.id, s.over(x, y)?)));
        let hit = at.and_then(|(s, x, y)| Some((s.m.id, s.hit(x, y)?)));
        let same = match (&self.hover, &hit) {
            (Some(a), Some(b)) => a.0 == b.0 && a.1.id == b.1.id && a.1.zone == b.1.zone,
            (None, None) => true,
            _ => false,
        };
        win::cursor(match &hit {
            Some((_, h)) if h.zone.act == Act::Field => Cursor::Text,
            Some((_, h)) if h.zone.drag => Cursor::Slide,
            Some((_, h)) if h.zone.act == Act::Days => Cursor::Arrow,
            Some(_) => Cursor::Hand,
            None => Cursor::Arrow,
        });
        if !same {
            // Notifications look different under the pointer.
            let note = |h: &Option<(isize, crate::screen::Hit)>| h.as_ref().is_some_and(|h| matches!(h.1.zone.act, Act::Note(_) | Act::Dismiss(_)));
            // What does not fit in a panel passes by under the pointer.
            let inside = |h: &Option<(isize, crate::screen::Hit)>| h.as_ref().is_some_and(|h| !matches!(h.1.id, Id::Island(_)));
            self.dirty |= note(&self.hover) || note(&hit) || inside(&self.hover) || inside(&hit);
            for s in &self.screens {
                let _ = s.light(hit.as_ref().filter(|h| h.0 == s.m.id).map(|h| &h.1), self.motion);
            }
            let said = hit.as_ref().filter(|h| start::is_told(&h.1.zone.act)).map(|h| h.1.zone.name.clone());
            if self.m.start.said != said {
                (self.m.start.said, self.dirty) = (said, true);
            }
            self.hover = hit;
            if self.hover.is_some() {
                self.focus = None;
            }
        }
        self.over = over;
        self.rest();
    }
    /// Files are held over the bar. Resting on an app shows its windows, as the pointer does, and brings one forward.
    fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        self.pointer = at.map(|(x, y)| (h, x, y));
        let was = self.hover.as_ref().map(|h| h.1.zone.act.clone());
        self.point();
        let on = self.hover.as_ref().map(|h| h.1.zone.act.clone());
        drop::welcome(self.opens_files(on.as_ref()).is_some());
        if on != was {
            self.later(Tick::Reach, REACH);
        }
        if on.is_none() {
            self.cancel(Tick::Reach);
        }
    }
    /// The program that would open what is dropped there.
    fn opens_files(&self, on: Option<&Act>) -> Option<String> {
        let id = match on? {
            Act::App(id) | Act::Launch(id) => id,
            Act::Window(h) => self.m.apps.owner.get(h)?,
            _ => return None,
        };
        let target = self.m.apps.installed.iter().find(|a| a.id == *id).map_or(id, |a| &a.target);
        // Windows does not tell the program of every app, but its windows do. Apps of the store cannot be started that way.
        let open = self.m.apps.windows_of(id).into_iter().map(|w| &w.exe).find(|e| !e.to_ascii_lowercase().contains(r"\windowsapps\"));
        [Some(target), open].into_iter().flatten().find(|t| t.to_ascii_lowercase().ends_with(".exe") && t.contains('\\')).cloned()
    }
    pub fn reach(&mut self) {
        let to = match self.hover.as_ref().map(|h| &h.1.zone.act) {
            Some(Act::Window(h)) => Some(*h),
            // With several, the pictures of them are there to choose from.
            Some(Act::App(id)) => match self.m.apps.windows_of(id)[..] {
                [w] => Some(w.hwnd),
                _ => None,
            },
            _ => None,
        };
        if let Some(h) = to {
            wins::activate(h);
        }
    }
    fn dropped(&mut self, h: isize, files: Vec<String>, x: i32, y: i32) {
        self.pointer = Some((h, x, y));
        self.point();
        self.cancel(Tick::Reach);
        if let Some(program) = self.opens_files(self.hover.as_ref().map(|h| &h.1.zone.act)).filter(|_| !files.is_empty()) {
            self.start(program, files.iter().map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" "));
        }
        self.shown.previews = None;
        self.dirty = true;
    }
    /// After a repaint something else may be under the pointer.
    pub fn look_again(&mut self) {
        if self.held.is_none() && self.grip.is_none() && (self.pointer.is_some() || self.hover.is_some()) {
            self.point();
        }
        match self.focus {
            Some(i) => self.show_focus(i),
            None if std::mem::take(&mut self.lit) => {
                for s in &self.screens {
                    let _ = s.light(self.hover.as_ref().filter(|h| h.0 == s.m.id).map(|h| &h.1), self.motion);
                }
            }
            None => {}
        }
    }
    /// What comes of the pointer staying where it is.
    fn rest(&mut self) {
        let app = self.hover.as_ref().and_then(|(s, h)| match &h.zone.act {
            Act::App(id) if h.id == Id::Island(Island::Apps) => Some((*s, id.clone())),
            Act::Jobs => Some((*s, jobs::ALL.to_string())),
            _ => None,
        });
        if self.clicked.is_some() && self.clicked.as_ref() != app.as_ref().map(|a| &a.1) {
            self.clicked = None;
        }
        let on_previews = self.over.is_some_and(|o| o.1 == Id::Previews);
        if let Some(app) = app.filter(|_| self.shown.panel.is_none() && self.shown.menu.is_none() && self.clicked.is_none()) {
            self.cancel(Tick::PreviewOver);
            if self.shown.previews.as_ref() == Some(&app) {
                self.cancel(Tick::Preview);
                self.wanted = None;
            } else if self.wanted.as_ref() != Some(&app) {
                // One without windows has nothing to show; what is open has to go nevertheless.
                if !self.shows(&app.1) {
                    self.wanted = None;
                    self.cancel(Tick::Preview);
                    if self.shown.previews.is_some() {
                        self.after(Tick::PreviewOver, NEXT_PREVIEW);
                    }
                } else {
                    self.wanted = Some(app);
                    self.later(Tick::Preview, if self.shown.previews.is_some() { NEXT_PREVIEW } else { PREVIEW });
                }
            }
        } else {
            self.wanted = None;
            self.cancel(Tick::Preview);
            if on_previews {
                self.cancel(Tick::PreviewOver);
            } else if self.shown.previews.is_some() {
                self.after(Tick::PreviewOver, PREVIEW_OVER);
            }
        }

        self.stretch();
        let on_pill = self.over.is_some_and(|o| matches!(o.1, Id::Card(Island::Pill) | Id::Island(Island::Pill)));
        let something = !self.m.notes.toasts.is_empty() || pill::agent(&self.m).is_some();
        if on_pill && something {
            self.cancel(Tick::NearOver);
            if !self.m.notes.near {
                self.after(Tick::Near, NEAR);
            }
        } else {
            self.cancel(Tick::Near);
            if self.m.notes.near {
                self.after(Tick::NearOver, NEAR_OVER);
            }
        }
    }
    /// In a column the island under the pointer comes out a little, to say what there is no room for in it.
    fn stretch(&mut self) {
        let free = self.shown.panel.is_none() && self.shown.menu.is_none() && self.shown.previews.is_none() && self.grip.as_ref().is_none_or(|g| g.carried.is_none());
        let on = self.over.filter(|_| free).and_then(|(screen, id)| match id {
            Id::Island(i) | Id::Card(i) if STRETCH.contains(&i) && self.screen(screen).is_some_and(|s| s.room.upright()) => Some((screen, i)),
            _ => None,
        });
        if on == self.m.out {
            self.cancel(Tick::Out);
        } else if on.is_some() {
            self.after(Tick::Out, if self.m.out.is_some() { NEXT_PREVIEW } else { OUT });
        } else {
            self.after(Tick::Out, OUT_OVER);
        }
        self.reaches = on;
    }
    /// The right button: what can be done with an app, or with the bar.
    fn context(&mut self, x: i32, y: i32) {
        let Some((screen, id)) = self.over.filter(|o| o.1 != Id::Menu) else { return };
        let zone = self.hover.as_ref().filter(|h| h.1.id == id).map(|h| h.1.zone.clone());
        let of = match zone.as_ref().map(|z| &z.act) {
            Some(Act::App(id) | Act::Launch(id)) => Of::App(id.clone()),
            Some(Act::Result(i)) => match self.m.start.hits.get(*i).map(|h| &h.goal) {
                Some(Goal::App(id)) => Of::App(id.clone()),
                _ => return,
            },
            Some(Act::Tray(i)) => return self.tray(*i, tray::Click::Right, (x, y)),
            _ if id == Id::Island(Island::Start) => Of::Start(self.ties(screen, Island::Start)),
            _ => match id {
                Id::Island(i) => Of::Bar(self.ties(screen, i)),
                _ => return,
            },
        };
        let Some((x, bottom)) = self.screen(screen).map(|s| s.menu_at(id, zone.as_ref().filter(|_| !matches!(of, Of::Bar(_))), x, y)) else { return };
        self.open_menu(screen, Menu { of, x, bottom });
    }
    /// What an island could share its glass with.
    fn ties(&self, screen: isize, island: Island) -> Ties {
        if comes_and_goes(island) {
            return Ties::default();
        }
        let Some((s, (own, _))) = self.screen(screen).and_then(|s| Some((s, s.plate(island)?))) else { return Ties::default() };
        let all = s.plan().islands;
        let at = |i: Option<&Island>| all.iter().position(|a| Some(&a.0) == i);
        let left = at(own.first()).and_then(|n| n.checked_sub(1));
        let right = at(own.last()).map(|n| n + 1);
        let spare = all.iter().filter(|a| !comes_and_goes(a.0)).count() > 1;
        let beside = [left, right].into_iter().flatten().filter_map(|n| all.get(n)).map(|a| a.0).filter(|i| !comes_and_goes(*i)).collect();
        Ties { screen, island: Some(island), beside, together: own.iter().filter(|i| **i != Island::Bubble).count(), spare }
    }
    fn press(&mut self, h: isize, b: Button, x: i32, y: i32) {
        // It closes the menu that a program shows over the panel, as a click beside any menu does.
        if self.guest.take().is_some_and(|g| g.shown) {
            return win::focus(h);
        }
        // A click beside a menu only closes it.
        if self.shown.menu.is_some() && self.over.is_none_or(|o| o.1 != Id::Menu) {
            return self.close_menu(true);
        }
        // Any island can be taken by any part of it.
        if let (Button::Left, Some((screen, Id::Island(island)))) = (b, self.over.filter(|o| !matches!(o.1, Id::Island(i) if comes_and_goes(i)))) {
            // One that shares its glass comes out alone. With Shift all of them come along.
            let taken = self.screen(screen).and_then(|s| {
                let (on, at) = s.plate(island)?;
                let whole = win::held(VK_SHIFT) || on.iter().filter(|i| **i != Island::Bubble).count() < 2;
                let own = if whole { s.room.flat(at) } else { s.plan().islands.iter().find(|i| i.0 == island)?.1 };
                Some((whole, s.flat_point(x, y).0 - own.x))
            });
            self.grip = taken.map(|(whole, inside)| Grip { screen, island, whole, plan: Default::default(), aim: Aim::Home, joined: false, from: (x, y), inside, carried: None });
            win::capture(Some(h));
        }
        let Some((screen, hit)) = self.hover.clone() else {
            return;
        };
        match b {
            Button::Left => {
                let held = Held { screen, id: hit.id, act: hit.zone.act.clone(), drag: hit.zone.drag };
                win::capture(Some(h));
                if held.drag {
                    self.drag(&held, x, false);
                } else if let Some(s) = self.screen(screen) {
                    let _ = s.press(hit.id, true, self.motion);
                }
                self.held = Some(held);
            }
            Button::Middle => match hit.zone.act {
                Act::App(id) => self.launch(id),
                Act::Window(w) => self.act(Act::CloseWindow(w), screen),
                Act::Tray(i) => self.tray(i, tray::Click::Middle, (x, y)),
                _ => {}
            },
            Button::Right => {}
        }
    }
    /// The island that is held comes along. Returns whether there is one.
    fn carry(&mut self, x: i32, y: i32) -> bool {
        let Some(g) = self.grip.clone() else { return false };
        let Some((s, name, primary)) = self.screen(g.screen).map(|s| (s, s.m.key.clone(), s.m.primary)) else { return false };
        let ((at, high), from) = (s.flat_point(x, y), s.flat_point(g.from.0, g.from.1));
        let by = (at - from.0, high - from.1);
        if g.carried.is_none() && by.0.abs() < TAKEN && (g.whole || by.1 > -TAKEN) {
            return false;
        }
        let plan = if g.carried.is_none() { s.plan() } else { g.plan };
        let aim = plan.aim(Load { island: g.island, whole: g.whole, by }, at);
        let before = g.carried.as_ref().map(|c| c.0.clone());
        let joined = g.joined && aim.joins();
        let row = match before {
            // The others stay as they are until it is clear that it is no passing by.
            Some(row) if aim.joins() && !joined => row,
            _ if aim.joins() && !joined => self.m.settings.row(&name, primary),
            _ => place::put_down(&self.m.settings.row(&name, primary), g.island, g.whole, aim),
        };
        let glass = plan.plates.iter().find(|p| p.0.contains(&g.island)).map_or(rect(at, 0.0, 0.0, 0.0), |p| p.1);
        // Where its glass begins along the edge.
        let left = if !g.whole && row.block(g.island).len() > 1 {
            // It still holds on to the others.
            place::give(glass.x, by.0)
        } else {
            let own = if g.whole { glass.w } else { plan.islands.iter().find(|i| i.0 == g.island).map_or(0.0, |i| i.1.w) };
            (at - g.inside).min(s.room.turned().0 - s.room.gap - own).max(s.room.gap)
        };
        if g.carried.is_none() {
            let _ = s.lift(g.island);
            // It is no click any more.
            if let Some(held) = self.held.take() {
                self.let_go(&held);
            }
            self.close(true);
            self.shown.previews = None;
            self.wanted = None;
            self.cancel(Tick::Preview);
            (self.m.out, self.reaches) = (None, None);
            self.cancel(Tick::Out);
            win::cursor(Cursor::Carry);
        }
        if !aim.joins() || joined {
            self.cancel(Tick::Join);
        } else {
            self.after(Tick::Join, JOINS);
        }
        self.grip = Some(Grip { carried: Some((row, left)), plan, aim, joined, ..g });
        self.dirty = true;
        true
    }
    /// The island that is held is over another one: show the two as one.
    pub fn fuse(&mut self) {
        let Some(g) = self.grip.clone().filter(|g| g.aim.joins()) else { return };
        let (Some((_, left)), Some(row)) = (g.carried, self.row_of(g.screen)) else { return };
        self.grip = Some(Grip { joined: true, carried: Some((place::put_down(&row, g.island, g.whole, g.aim), left)), ..g });
        self.dirty = true;
    }
    fn row_of(&self, screen: isize) -> Option<Row> {
        self.screen(screen).map(|s| self.m.settings.row(&s.m.key, s.m.primary))
    }
    /// Returns whether an island was being carried.
    fn put_down(&mut self) -> bool {
        self.cancel(Tick::Join);
        let Some(g) = self.grip.take() else { return false };
        win::capture(None);
        if g.carried.is_none() {
            return false;
        }
        // It counts what it is let go over, however short that was.
        self.arrange(g.screen, |r| *r = place::put_down(r, g.island, g.whole, g.aim));
        self.dirty = true;
        self.point();
        true
    }
    /// Change what is on the bar of a screen.
    fn arrange(&mut self, screen: isize, change: impl FnOnce(&mut Row)) {
        if let Some((name, primary)) = self.screen(screen).map(|s| (s.m.key.clone(), s.m.primary)) {
            self.set(|s| s.change_row(&name, primary, change));
        }
    }
    fn let_go(&mut self, held: &Held) {
        if let Some(s) = self.screen(held.screen) {
            let _ = s.press(held.id, false, self.motion);
        }
    }
    fn release(&mut self, x: i32, y: i32) {
        let Some(held) = self.held.take() else { return };
        win::capture(None);
        self.let_go(&held);
        if held.drag {
            self.drag(&held, x, true);
            return self.point();
        }
        // Moving away before letting go takes it back.
        let still = self.screen(held.screen).and_then(|s| s.hit(x, y)).is_some_and(|h| h.id == held.id && h.zone.act == held.act);
        if still {
            if let Act::Tray(i) = held.act {
                let double = self.tray_click.take().is_some_and(|(n, at)| n == i && at.elapsed() < tray::double_click_time());
                self.tray_click = (!double).then(|| (i, Instant::now()));
                return self.tray(i, if double { tray::Click::Double } else { tray::Click::Left }, (x, y));
            }
            self.act(held.act, held.screen);
        }
        self.point();
    }
    /// A value follows the pointer. `done`: it has been let go.
    fn drag(&mut self, held: &Held, x: i32, done: bool) {
        let Some(v) = self.screen(held.screen).and_then(|s| s.share(held.id, &held.act, x)) else { return };
        let round = (v * 100.0).round() / 100.0;
        let c = &mut self.m.controls;
        match &held.act {
            Act::Volume => {
                if c.sound.volume != round || c.sound.muted {
                    if c.sound.muted {
                        let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                    }
                    (c.sound.volume, c.sound.muted) = (round, false);
                    let _ = self.to.audio.send(audio::Cmd::Volume(round));
                }
            }
            Act::AppVolume(exe) => {
                if let Some(s) = c.sound.sessions.iter_mut().find(|s| s.exe == *exe && (s.volume != round || s.muted)) {
                    (s.volume, s.muted) = (round, false);
                    let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), round));
                }
            }
            Act::Brightness(id) => {
                for id in c.targets(*id) {
                    self.lighten(id, round, done);
                }
            }
            Act::Seek => {
                self.m.media.seeking = (!done).then_some(v);
                if let Some(t) = self.m.media.track.as_mut().filter(|_| done) {
                    (t.position, t.at) = (v as f64 * t.duration, Instant::now());
                    let _ = self.to.media.send(media::Cmd::Seek(t.position));
                }
            }
            Act::TimerMinutes => self.m.timer.slide(v),
            Act::Turn(k) => {
                let k = *k;
                self.turn(|s| *k.slot(s) = k.at(v), done);
                return;
            }
            _ => return,
        }
        self.dirty = true;
    }
    fn wheel(&mut self, w: win::Wheel, x: i32, y: i32) {
        let steps = if w.fine { w.delta.signum() } else { w.delta / 120 * NOTCH };
        let Some((screen, id)) = self.over else { return };
        let on = self.hover.as_ref().map(|h| h.1.zone.act.clone());
        if id == Id::Island(Island::Language) {
            let (n, front) = (self.notches(w.delta), wins::foreground());
            if n != 0 && !self.ours(front) {
                let _ = self.to.keyboard.send(keyboard::Ask::Next(front, -n));
            }
            return;
        }
        if matches!(on, Some(Act::Days | Act::Month(_) | Act::Today)) {
            let n = self.notches(w.delta);
            self.m.calendar.month -= n;
            self.dirty |= n != 0;
            return;
        }
        // Words of a song that are too many for their place.
        let motion = self.motion;
        if id == Id::Panel && self.shown.panel.is_some_and(|p| p.1 == Panel::Music) && self.screens.iter_mut().any(|s| s.m.id == screen && s.scroll(x, y, w, motion)) {
            return self.point();
        }
        // The panel of the music is as good a place for it as its island. The slider there is that of the whole PC.
        let music = id == Id::Island(Island::Pill) || id == Id::Panel && self.shown.panel.is_some_and(|p| p.1 == Panel::Music);
        let of_player = self.m.settings.volume.wheel == Turns::Playing && on != Some(Act::Volume);
        if music && of_player != util::down(VK_CONTROL) {
            return self.volume_of_player(steps);
        }
        if music || id == Id::Island(Island::Controls) || on == Some(Act::Volume) {
            return self.volume(steps);
        }
        if let Some(Act::Brightness(one)) = on {
            let c = &self.m.controls;
            let now = c.screens.iter().find(|s| s.id == one).and_then(|s| s.light).unwrap_or(1.0);
            let to = ((now * 100.0).round() + steps as f32).clamp(0.0, 100.0) / 100.0;
            for id in c.targets(one) {
                self.lighten(id, to, true);
            }
            self.dirty = true;
            return;
        }
        if let Some(s) = self.screens.iter_mut().find(|s| s.m.id == screen) {
            if s.scroll(x, y, w, motion) {
                self.point();
            }
        }
    }
    /// How many whole notches that makes, together with what was left over. Touchpads tell of the smallest parts of one.
    fn notches(&mut self, delta: i32) -> i32 {
        if self.turned.signum() == -delta.signum() {
            self.turned = 0;
        }
        self.turned += delta;
        let n = self.turned / 120;
        self.turned -= n * 120;
        n
    }
    /// Louder or softer by hundredths.
    fn volume(&mut self, by: i32) {
        let s = &mut self.m.controls.sound;
        if s.muted {
            s.muted = false;
            let _ = self.to.audio.send(audio::Cmd::ToggleMute);
        }
        s.volume = ((s.volume * 100.0).round() + by as f32).clamp(0.0, 100.0) / 100.0;
        let _ = self.to.audio.send(audio::Cmd::Step(by));
        self.show_volume();
    }
    /// The programs that may be behind a name in the media controls.
    pub fn programs_of(&self, app: &str) -> Vec<String> {
        let a = &self.m.apps;
        if app.is_empty() {
            return vec![];
        }
        let installed = a.installed.iter().filter(|i| i.id == app).map(|i| &i.target);
        let open = a.windows.iter().filter(|w| w.aumid == app || a.owner.get(&w.hwnd).is_some_and(|o| o == app)).map(|w| &w.exe);
        installed.chain(open).filter(|e| !e.is_empty()).cloned().collect()
    }
    /// Go to the window that plays, and to the tab in it if that is a browser.
    fn show_player(&mut self) {
        /// A program that was started anew may need so long to bring its window back.
        const BACK: Duration = Duration::from_millis(2500);
        let Some(track) = &self.m.media.track else { return };
        let (app, title, artist) = (track.app.clone(), track.title.clone(), track.artist.clone());
        let installed = self.m.apps.installed.iter().find(|i| i.id == app).map(|i| i.id.clone());
        let playing = Playing { exes: self.programs_of(&app), recent: self.m.apps.recent.clone(), app, title, artist, installed };
        self.close(false);
        wins::let_forward();
        self.link.job("player", move |link| {
            let mut way = who::way_to(&playing);
            if let Way::Start { what: Some(what), .. } = &way {
                apps::launch(what, false);
                let until = Instant::now() + BACK;
                while matches!(way, Way::Start { .. }) && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(150));
                    way = who::way_to(&playing);
                }
            }
            link.send(Msg::Player(way));
        });
    }
    /// Where a player was found.
    pub fn go_to_player(&mut self, way: Way) {
        let process = match way {
            Way::Window(h) => return wins::activate(h),
            Way::Start { process, .. } => process,
            Way::Nowhere => 0,
        };
        // It has an icon next to the clock, and that is how it would be opened by hand.
        let exe = util::process_path(process).unwrap_or_default();
        let its = |i: &&tray::Icon| i.answers() && (tray::owner_pid(i) == process || !exe.is_empty() && util::process_path(tray::owner_pid(i)).is_some_and(|e| e.eq_ignore_ascii_case(&exe)));
        match self.m.controls.tray.iter().filter(|_| process != 0).find(its) {
            Some(icon) => {
                let (x, y) = util::cursor();
                wins::let_forward();
                tray::click(icon, tray::Click::Left, x, y, RECT { left: x, top: y, right: x + 1, bottom: y + 1 });
            }
            None => self.say(Icon::Music, t("No tiene ninguna ventana", "It has no window")),
        }
    }
    /// Only what plays gets louder or softer. The answer says which program it was, see `Msg::Sound`.
    fn volume_of_player(&mut self, by: i32) {
        // Not everything that makes a sound tells Windows what it plays.
        let (app, only) = self.m.media.track.as_ref().map_or_else(Default::default, |t| (t.app.clone(), t.playing));
        let exes = self.programs_of(&app);
        let _ = self.to.audio.send(audio::Cmd::App { app, exes, by, only });
    }
    /// One program got louder or softer.
    pub fn show_volume_of(&mut self, exe: String, volume: f32) {
        self.m.pill.flash = Some(pill::Flash::App(exe, volume));
        self.later(Tick::Flash, 1800);
        self.dirty = true;
    }
    pub fn show_volume(&mut self) {
        // The panel shows it already.
        if !self.shown.panel.is_some_and(|p| matches!(p.1, Panel::Controls | Panel::Music)) {
            self.m.pill.flash = Some(pill::Flash::Volume);
            self.later(Tick::Flash, 1800);
        }
        self.dirty = true;
    }
    fn mute(&mut self) {
        let _ = self.to.audio.send(audio::Cmd::ToggleMute);
        self.m.controls.sound.muted ^= true;
        self.show_volume();
    }
    fn tray(&mut self, i: usize, c: tray::Click, (x, y): (i32, i32)) {
        let place = self.shown.panel.and_then(|(s, _)| {
            let s = self.screen(s)?;
            let z = s.zones(Id::Panel).into_iter().find(|z| z.act == Act::Tray(i))?;
            s.place(Id::Panel, &z)
        });
        let r = place.map_or(RECT { left: x, top: y, right: x + 1, bottom: y + 1 }, |r| RECT { left: r.x as i32, top: r.y as i32, right: r.right() as i32, bottom: r.bottom() as i32 });
        let Some(icon) = self.m.controls.tray.get(i).cloned() else { return };
        let Some((screen, _)) = self.shown.panel else { return };
        if !icon.answers() {
            // Nobody to ask: what we can do with the program ourselves.
            let program = self.m.controls.tray_of.get(i).cloned().unwrap_or_default();
            let id = self.m.apps.installed.iter().find(|a| a.target.eq_ignore_ascii_case(&program)).map_or(program, |a| a.id.clone());
            if c != tray::Click::Right {
                return self.act(Act::Launch(id), screen);
            }
            let Some((x, bottom)) = self.screen(screen).map(|s| s.menu_at(Id::Panel, None, x, y)) else { return };
            return self.open_menu(screen, Menu { of: Of::App(id), x, bottom });
        }
        // Only whoever is in front can let others come there.
        if let Some(s) = self.screen(screen).filter(|s| s.input != wins::foreground()) {
            win::focus(s.input);
        }
        let pid = tray::owner_pid(&icon);
        // Some leave the drawing to a process they have started. What Explorer has started is everything.
        let mut family = if wins::is_shell(pid) { vec![] } else { smoothly_platform::stats::children(pid) };
        family.push(pid);
        // Its menu takes the keyboard, and the panel is to stay until it is done.
        self.guest = Some(Guest { front: wins::foreground(), known: wins::popups(&family), family, raised: vec![], since: Instant::now(), shown: false, gone: 0 });
        self.later(Tick::Guest, 60);
        wins::let_forward();
        tray::click(&icon, c, x, y, r);
    }

    // What a click means.

    fn launch(&mut self, id: String) {
        let act = Act::App(id.clone());
        for s in &mut self.screens {
            let _ = s.hop(&act);
        }
        wins::let_forward();
        util::thread("launch", move || {
            apps::launch(&id, false);
        });
    }
    pub fn open_file(&mut self, target: String) {
        wins::let_forward();
        util::thread("open", move || {
            util::open(&target);
        });
    }
    /// Bring an app forward, take it back, or start it.
    fn app(&mut self, id: String) {
        let all: Vec<isize> = self.m.apps.windows_of(&id).iter().map(|w| w.hwnd).collect();
        self.shown.previews = None;
        self.wanted = None;
        self.clicked = Some(id.clone());
        self.cancel(Tick::Preview);
        self.dirty = true;
        let active = self.m.apps.active;
        match tasks::by_use(&all, &self.m.apps.recent).as_slice() {
            [] => self.launch(id),
            [one] if *one == active && !wins::minimized(*one) => wins::minimize(*one),
            // Again and again goes through all of them: the one that was not used for the longest is next.
            list if list.contains(&active) => wins::activate(list[list.len() - 1]),
            list => wins::activate(list[0]),
        }
    }
    pub fn act(&mut self, a: Act, screen: isize) {
        self.dirty = true;
        // What opens a panel keeps the keyboard.
        // One that goes from one way to the next is often clicked twice.
        if !matches!(a, Act::Badge(_)) {
            self.close_menu(!matches!(a, Act::Toggle(_) | Act::Settings(_)));
        }
        match a {
            Act::Field | Act::Days => {}
            // The mouse says where it was clicked. This is the keyboard.
            Act::Tray(i) => {
                let place = self.screen(screen).and_then(|s| s.zones(Id::Panel).into_iter().find(|z| z.act == Act::Tray(i)).and_then(|z| s.place(Id::Panel, &z)));
                if let Some(r) = place {
                    self.tray(i, tray::Click::Left, (r.cx() as i32, r.cy() as i32));
                }
            }
            // While something is being set, an island is asked for what can be set about it first.
            Act::Toggle(p) if self.shown.panel.is_some_and(|s| s.1 == Panel::Settings) && set_about(p).is_some_and(|t| t != self.m.options.tab) => {
                self.act(Act::Tab(set_about(p).unwrap_or_default()), screen);
            }
            Act::Toggle(p) => {
                self.m.options.from = None;
                self.toggle(p, screen);
            }
            Act::App(id) => {
                self.close(false);
                self.app(id);
            }
            Act::Window(h) => {
                self.shown.previews = None;
                self.end_switch();
                wins::activate(h);
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                self.after(Tick::Windows, 300);
            }
            Act::Launch(id) => {
                self.close(false);
                // Whoever looks for an app wants to see it, even if it is in front already.
                let all: Vec<isize> = self.m.apps.windows_of(&id).iter().map(|w| w.hwnd).collect();
                match tasks::by_use(&all, &self.m.apps.recent).first() {
                    Some(w) => wins::activate(*w),
                    None => self.launch(id),
                }
            }
            Act::Open(f) => {
                self.close(false);
                self.open_file(f);
            }
            Act::Pin(id) => {
                let mut pins = self.m.apps.pins(self.m.settings.bar.pins.as_ref());
                match pins.iter().position(|p| *p == id) {
                    Some(i) => drop(pins.remove(i)),
                    None => pins.push(id),
                }
                self.set(|s| s.bar.pins = Some(pins));
            }
            Act::Badge(app) => {
                let next = self.m.settings.notices.badge(&app).next();
                self.set(|s| s.notices.set_badge(&app, next));
            }
            Act::Another(id) => {
                self.close(false);
                self.launch(id);
            }
            Act::Admin(id) => {
                self.close(false);
                wins::let_forward();
                util::thread("launch", move || {
                    apps::launch(&id, true);
                });
            }
            Act::CloseApp(id) => {
                self.m.apps.windows_of(&id).iter().for_each(|w| wins::close(w.hwnd));
                self.after(Tick::Windows, 300);
            }
            Act::Jobs => {
                let from = Jobs::first(&jobs::seen(&self.m)).map(|j| j.from.clone());
                match from {
                    Some(From::Window(h)) => self.act(Act::Window(h), screen),
                    Some(From::Agent(id)) => self.act(Act::Agent(id), screen),
                    None => {}
                }
            }
            Act::TaskManager => {
                self.close(false);
                self.open_file(util::system("Taskmgr.exe"));
            }
            Act::Desktop => {
                self.close(false);
                util::thread("desktop", || {
                    taskbar::toggle_desktop();
                });
            }
            Act::Terminal(admin) => {
                self.close(false);
                wins::let_forward();
                util::thread("launch", move || {
                    util::terminal(admin);
                });
            }
            Act::AllApps => self.m.start.all ^= true,
            Act::Quit => self.quit = true,
            Act::Update => self.update(),
            Act::Result(i) => {
                self.m.start.at = i;
                self.choose();
            }

            Act::Play => {
                let _ = self.to.media.send(media::Cmd::Toggle);
            }
            Act::Source => self.show_player(),
            Act::Lyrics => {
                let l = self.m.settings.lyrics.clone();
                if self.m.lyrics.asks || !l.agreed {
                    self.m.lyrics.asks ^= true;
                } else {
                    self.turn(|s| s.lyrics.panel ^= true, true);
                }
            }
            Act::LyricsPin => self.turn(|s| s.lyrics.pinned ^= true, true),
            Act::LyricsAgree(yes) => {
                self.m.lyrics.asks = false;
                if yes {
                    self.turn(|s| (s.lyrics.agreed, s.lyrics.panel) = (true, true), true);
                }
            }
            Act::LyricsFind => self.m.lyrics.find(),
            Act::Line(i) => {
                if let (Some(to), Some(t)) = (crate::modules::lyrics::place_of(&self.m, i), self.m.media.track.as_mut()) {
                    (t.position, t.at) = (to, Instant::now());
                    let _ = self.to.media.send(media::Cmd::Seek(to));
                    self.m.lyrics.pick();
                    self.later(Tick::Second, 0);
                }
            }
            Act::Next => {
                let _ = self.to.media.send(media::Cmd::Next);
            }
            Act::Previous => {
                let _ = self.to.media.send(media::Cmd::Prev);
            }
            Act::TimerStart | Act::TimerPause | Act::TimerStop => {
                let now = self.clock();
                match a {
                    Act::TimerStart => self.m.timer.start(now),
                    Act::TimerPause => self.m.timer.pause(now),
                    _ => self.m.timer.run = None,
                }
                self.keep_timer();
                self.later(Tick::Second, 0);
            }
            // Dragged, not clicked. The keyboard gets here.
            Act::Seek | Act::TimerMinutes | Act::Volume | Act::AppVolume(_) | Act::Brightness(_) | Act::Turn(_) => {}

            Act::Mute => self.mute(),
            Act::Output(d) => {
                self.m.controls.sound.device = d.clone();
                let _ = self.to.audio.send(audio::Cmd::Device(d));
            }
            Act::Fold(f) => {
                let c = &mut self.m.controls;
                (c.fold, c.password) = ((c.fold != Some(f)).then_some(f), None);
                if c.fold == Some(Fold::Network) {
                    self.later(Tick::Networks, 0);
                }
            }
            Act::Wifi(ssid) => {
                let c = &mut self.m.controls;
                let Some(w) = c.net.networks.iter().find(|w| w.ssid == ssid) else { return };
                if w.secure && (!w.known || c.net.failed.as_ref() == Some(&ssid)) {
                    c.password = Some(Password { ssid, ..Default::default() });
                    self.focus = None;
                } else {
                    self.connect(ssid, None);
                }
            }
            Act::JoinWifi => {
                if self.m.controls.password.as_ref().is_some_and(|p| !p.field.is_empty()) {
                    if let Some(p) = self.m.controls.password.take() {
                        self.connect(p.ssid, Some(p.field.display_text()));
                    }
                    self.focus = None;
                }
            }
            Act::CancelWifi => (self.m.controls.password, self.focus) = (None, None),
            Act::Peek => self.m.controls.password.iter_mut().for_each(|p| p.plain ^= true),
            Act::LeaveWifi => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Layout(id) => {
                let front = wins::foreground();
                let to = if self.ours(front) { self.before } else { front };
                self.close(true);
                if to != 0 {
                    let _ = self.to.keyboard.send(keyboard::Ask::Choose(to, id));
                }
            }
            Act::AppMute(exe) => {
                if let Some(s) = self.m.controls.sound.sessions.iter_mut().find(|s| s.exe == exe) {
                    s.muted ^= true;
                    let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, s.muted));
                }
            }
            Act::Tab(t) => {
                self.m.options.tab = t;
                self.m.options.field = TextBox::new("");
                self.focus = None;
            }
            Act::Usual(tab) => {
                let on = self.screen(self.m.options.screen.unwrap_or(screen)).map(|s| (s.m.key.clone(), s.m.primary));
                self.set(|s| crate::modules::options::usual(tab, s, on));
            }
            Act::Settings(tab) => {
                self.m.options.tab = tab;
                self.m.options.field = TextBox::new("");
                let open = self.shown.panel.map(|p| p.1);
                if open != Some(Panel::Settings) {
                    self.m.options.from = open;
                    self.open(Panel::Settings, screen);
                }
            }
            Act::Join(screen, a, b) => self.arrange(screen, |r| if r.block(a).contains(&b) { r.cut(a, b) } else { r.connect(a, b) }),
            Act::Split(screen, i) => self.arrange(screen, |r| r.split(i)),
            Act::Scatter(screen, i) => self.arrange(screen, |r| r.scatter(i)),
            Act::TakeOff(screen, i) => {
                self.arrange(screen, |r| {
                    if r.islands.contains(&i) {
                        r.toggle(i);
                    }
                });
                self.say(Icon::Apps, t("Vuelve a ponerla en Ajustes, Islas", "Bring it back in Settings, Islands"));
            }
            Act::SettingsFor(s) => self.m.options.screen = Some(s),
            Act::Dock(s, edge) => {
                self.m.options.screen = Some(s);
                self.dock(s, |d| d.edge = edge);
            }
            Act::EditSettings => {
                self.close(false);
                // There may be none yet.
                self.keep_settings();
                util::thread("open", || {
                    util::edit(&file_of_settings());
                });
            }
            Act::PickScreen(id) => (self.m.controls.picked, self.m.controls.all) = (Some(id), false),
            Act::AllScreens => self.m.controls.all ^= true,
            Act::Switch(s) => self.switch(s),
            Act::Power(p) => self.power(p),

            Act::Tool(which) => self.tool(which, screen),
            Act::Shot(s) => self.m.tools.shot = s,
            Act::Awake(minutes) => self.stay_awake(minutes),
            Act::ReadCode => self.read_code(),
            Act::MakeCode => self.make_code(),
            Act::Recent(which) => self.again(which),
            Act::Draw => self.draw(),

            Act::Note(id) => self.open_note(id),
            Act::Reveal(id) => {
                let file = self.m.notes.find(id).and_then(|n| n.note.link.clone());
                self.dismiss(id);
                self.close(false);
                if let Some(f) = file {
                    wins::let_forward();
                    util::thread("open", move || util::reveal(&f));
                }
            }
            Act::Dismiss(id) => self.dismiss(id),
            Act::Copy(id) => {
                if let Some(code) = self.m.notes.find(id).and_then(|n| n.code.clone()) {
                    if clipboard::write(&code) {
                        self.m.notes.copied(id);
                        self.say(Icon::Check, t("Código copiado", "Code copied"));
                    }
                }
            }
            Act::ClearNotes => {
                self.m.notes.all.clear();
                self.count();
                self.m.notes.toasts.clear();
                let _ = self.to.notes.send(notify::Cmd::Clear);
            }
            Act::Choose(c) => self.choice(c, screen),
            Act::VolumeOf(output) => self.set(|s| s.volume.output = output),

            Act::Month(by) => self.m.calendar.month += by,
            Act::Today => self.m.calendar.month = 0,
            Act::Agent(id) => {
                self.close(false);
                self.m.notes.near = false;
                if let Some(l) = agents::root().and_then(|r| agents::link(&r, &id)) {
                    self.open_file(l);
                }
            }
        }
    }
    /// Stand the bar of a screen somewhere else.
    fn dock(&mut self, screen: isize, change: impl FnOnce(&mut Dock)) {
        if let Some((name, primary)) = self.screen(screen).map(|s| (s.m.key.clone(), s.m.primary)) {
            self.set(|s| {
                let mut to = s.dock(&name, primary);
                change(&mut to);
                s.put(&name, primary, to);
            });
        }
    }
    fn choice(&mut self, c: Choice, screen: isize) {
        if let Choice::Align(a) = c {
            return self.dock(self.m.options.screen.unwrap_or(screen), |d| d.align = a);
        }
        if c == Choice::Autostart {
            // It would start in full, beside the taskbar the trial is meant to leave alone.
            if self.run.trial {
                return self.say(Icon::Power, t("Solo en el modo completo", "Only in full mode"));
            }
            let on = !self.m.autostart;
            match install::set_autostart(on) {
                Ok(()) => self.m.autostart = on,
                Err(e) => {
                    eprintln!("{e}");
                    self.say(Icon::Power, t("Windows no lo permite", "Windows does not allow it"));
                }
            }
            return;
        }
        let on = self.screen(self.m.options.screen.unwrap_or(screen)).map(|s| (s.m.key.clone(), s.m.primary));
        let sings = match c {
            Choice::LyricsScreen(Some(id)) => self.screen(id).map(|s| s.m.key.clone()),
            _ => None,
        };
        self.set(|s| match c {
            Choice::Accent(v) => s.look.accent = format!("#{v:06x}"),
            Choice::Glass(g) => s.look.glass = g,
            Choice::Feel(f) => s.look.motion = f,
            Choice::Pace(p) => s.look.speed = p,
            Choice::AppName => s.bar.app_name ^= true,
            Choice::Marquee => s.look.marquee ^= true,
            Choice::Alerts(a) => s.notices.alerts = a,
            Choice::Badges(b) => {
                s.notices.badges = b;
                s.notices.badge_of.retain(|_, o| *o != b);
            }
            Choice::H24(on) => s.clock.h24 = on,
            Choice::Language(l) => s.look.language = l,
            Choice::WinKey => s.keys.win ^= true,
            Choice::AltTab => s.keys.alt_tab ^= true,
            Choice::VolumeKeys => s.keys.volume ^= true,
            Choice::Island(i) => {
                if let Some((name, primary)) = on {
                    s.toggle_island(&name, primary, i);
                }
            }
            Choice::Stat(x) => s.toggle_stat(x),
            Choice::Stay(n) => s.notices.seconds = n as f32,
            Choice::UsualLook => s.look = Look { language: s.look.language, font: s.look.font.clone(), ..Default::default() },
            Choice::TasksOn => s.tasks.on ^= true,
            Choice::TasksPlace(p) => s.tasks.place = p,
            Choice::TasksShow(w) => flip(&mut s.tasks.shows, w),
            Choice::TasksDone => s.tasks.done ^= true,
            Choice::RestOn => s.rest.on ^= true,
            Choice::RestShow(g) => flip(&mut s.rest.shows, g),
            Choice::RestScreens(w) => s.rest.screens = w,
            Choice::RestVideo => s.rest.waits_for_video ^= true,
            Choice::RestOled => s.rest.oled ^= true,
            Choice::CoverOn => s.cover.on ^= true,
            Choice::CoverGames => s.cover.rests_in_games ^= true,
            Choice::CoverBattery => s.cover.rests_on_battery ^= true,
            // What it takes is written right below them.
            Choice::LyricsPanel => (s.lyrics.panel, s.lyrics.agreed) = (!(s.lyrics.agreed && s.lyrics.panel), true),
            Choice::LyricsIsland => (s.lyrics.island, s.lyrics.agreed) = (!(s.lyrics.agreed && s.lyrics.island), true),
            Choice::LyricsPinned => (s.lyrics.pinned, s.lyrics.agreed) = (!(s.lyrics.agreed && s.lyrics.pinned), true),
            Choice::LyricsNext(on) => s.lyrics.next = on,
            Choice::LyricsPlace(p) => s.lyrics.place = p,
            Choice::LyricsScreen(_) => s.lyrics.screen = sings.unwrap_or_default(),
            Choice::HideOn => s.hide.on ^= true,
            Choice::HideScreens(w) => s.hide.screens = w,
            Choice::HideNotices => s.hide.notices ^= true,
            Choice::ToolsWide(w) => s.tools.wide = w,
            Choice::ToolPin(x) => s.tools.pin(x),
            Choice::ToolKeys => s.tools.keys ^= true,
            Choice::ToolSave => s.tools.save ^= true,
            Choice::WindowsOn => s.windows.on ^= true,
            Choice::WindowsFrame(f) => s.windows.frame = f,
            Choice::WindowsOutline(o) => s.windows.outline = o,
            Choice::WindowsFloat(on) => s.windows.float = on,
            Choice::Updates => s.updates.auto ^= true,
            Choice::Turns(t) => s.volume.wheel = t,
            Choice::Autostart | Choice::Align(_) => {}
        });
        if c == Choice::Updates && self.m.settings.updates.auto {
            self.later(Tick::Update, 0);
        }
        if matches!(c, Choice::Stat(_)) {
            self.later(Tick::Stats, 0);
        }
    }
    /// Do what a command of the user's says, one step after the other.
    fn command(&mut self, c: Command) {
        for step in c.parsed() {
            let m = &mut self.m;
            match step {
                Step::Open(what) => self.start(what, String::new()),
                Step::Run(program, args) => self.start(program, args),
                Step::Volume(v) => {
                    let s = &mut m.controls.sound;
                    if s.muted {
                        let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                    }
                    (s.volume, s.muted) = (v, false);
                    let _ = self.to.audio.send(audio::Cmd::Volume(v));
                }
                Step::Brightness(v) => {
                    for id in m.controls.screens.iter().map(|s| s.id).collect::<Vec<_>>() {
                        self.lighten(id, v, true);
                    }
                }
                Step::DoNotDisturb(on) => {
                    if m.settings.notices.do_not_disturb != on {
                        self.switch(Switch::DoNotDisturb);
                    }
                }
                Step::NightLight(on) => util::thread("night", move || night::switch(on)),
                Step::Microphone(on) => {
                    let _ = self.to.audio.send(audio::Cmd::MuteMicrophones(!on));
                }
            }
        }
        self.say(Icon::Scene, &c.name);
    }
    fn start(&self, what: String, args: String) {
        wins::let_forward();
        util::thread("open", move || {
            util::run(&what, &args, false);
        });
    }
    fn switch(&mut self, s: Switch) {
        let c = &mut self.m.controls;
        match s {
            Switch::Wifi => {
                if let Some(on) = c.net.wifi {
                    c.net.wifi = Some(!on);
                    c.switched += 1;
                    let _ = self.to.net.send(net::Cmd::WifiPower(!on));
                    if !on {
                        self.later(Tick::Networks, 2000);
                    }
                }
            }
            Switch::Airplane => {
                if c.net.airplane.is_some() {
                    let on = !c.net.flies();
                    (c.net.flight, c.net.airplane) = (on, Some(on));
                    c.switched += 1;
                    let _ = self.to.net.send(net::Cmd::Airplane(on));
                }
            }
            Switch::Bluetooth => {
                if let Some(on) = c.net.bluetooth {
                    c.switched += 1;
                    c.net.bluetooth = Some(!on);
                    let _ = self.to.net.send(net::Cmd::BluetoothPower(!on));
                }
            }
            Switch::DoNotDisturb => {
                self.set(|s| s.notices.do_not_disturb ^= true);
                if self.m.settings.notices.do_not_disturb {
                    self.m.notes.toasts.clear();
                    self.m.notes.near = false;
                }
            }
            Switch::NightLight => {
                if let Some(on) = c.night {
                    c.night = Some(!on);
                    util::thread("night", move || night::switch(!on));
                }
            }
            Switch::Microphone => {
                if let Some(quiet) = c.sound.quiet {
                    c.sound.quiet = Some(!quiet);
                    let _ = self.to.audio.send(audio::Cmd::MuteMicrophones(!quiet));
                }
            }
        }
    }
    fn power(&mut self, p: PowerAct) {
        match p {
            PowerAct::Ask => return self.m.start.asks = true,
            PowerAct::Cancel => return self.m.start.asks = false,
            _ => {}
        }
        self.close(true);
        self.keep_timer();
        util::thread("power", move || match p {
            PowerAct::Lock => session::lock(),
            PowerAct::Sleep => session::sleep(),
            PowerAct::Hibernate => session::hibernate(),
            PowerAct::SignOut => session::sign_out(),
            PowerAct::Restart => session::restart(false),
            PowerAct::ShutDown => session::shut_down(),
            PowerAct::Ask | PowerAct::Cancel => {}
        });
    }
    fn dismiss(&mut self, id: u32) {
        self.m.notes.drop(id);
        self.count();
        let _ = self.to.notes.send(notify::Cmd::Remove(id));
        if self.m.notes.toasts.is_empty() {
            self.m.notes.near = false;
        }
        self.dirty = true;
    }
    /// A click on a notification opens the program that sent it, and nothing in it. Only what comes from no program, such
    /// as the parts of Windows, leads to what it is about.
    fn open_note(&mut self, id: u32) {
        let Some(n) = self.m.notes.find(id).map(|n| n.note.clone()) else { return };
        self.dismiss(id);
        self.close(false);
        // Some programs send theirs under a name of their own.
        let app = self.m.apps.of_sender(&n.aumid, &n.app);
        let windows: Vec<isize> = self.m.apps.windows_of(&app).iter().map(|w| w.hwnd).collect();
        if let Some(l) = n.link.filter(|_| windows.is_empty() && !self.m.apps.installed.iter().any(|a| a.id == app)) {
            return self.open_file(l);
        }
        if n.tray.as_ref().is_some_and(tray::balloon_clicked) || n.aumid.is_empty() {
            return;
        }
        match tasks::to_show(&windows, self.m.apps.active) {
            Some(w) => wins::activate(w),
            None => self.launch(app),
        }
    }

    // The keyboard.

    /// The search is being typed into.
    fn typing(&self) -> bool {
        self.shown.menu.is_none() && self.shown.panel.is_some_and(|p| p.1 == Panel::Start)
    }
    /// The password of a network is.
    fn secret(&self) -> bool {
        self.shown.menu.is_none() && self.shown.panel.is_some_and(|p| p.1 == Panel::Controls) && self.m.controls.password.is_some()
    }
    /// A setting is being looked for.
    fn seeking(&self) -> bool {
        self.shown.menu.is_none() && self.shown.panel.is_some_and(|p| p.1 == Panel::Settings)
    }
    /// What is being typed into.
    fn field(&mut self) -> Option<&mut TextBox> {
        if self.typing() {
            Some(&mut self.m.start.field)
        } else if self.secret() {
            self.m.controls.password.as_mut().map(|p| &mut p.field)
        } else if self.seeking() {
            Some(&mut self.m.options.field)
        } else {
            None
        }
    }
    fn connect(&mut self, ssid: String, password: Option<String>) {
        let n = &mut self.m.controls.net;
        (n.joining, n.failed) = (Some(ssid.clone()), None);
        let _ = self.to.net.send(net::Cmd::Connect(ssid, password));
    }
    fn typed(&mut self) {
        if self.secret() || self.seeking() {
            (self.focus, self.dirty) = (None, true);
            return;
        }
        self.m.start.look(&self.m.apps, &self.m.settings);
        // Once typing pauses.
        self.later(Tick::Files, 90);
        self.focus = None;
        self.dirty = true;
    }
    /// Tell the input method where its window goes.
    fn place_ime(&self) {
        let small = self.seeking();
        if !self.typing() && !small {
            return;
        }
        let Some(s) = self.shown.panel.and_then(|p| self.screen(p.0)) else { return };
        let field = s.zones(Id::Panel).into_iter().find(|z| z.act == Act::Field).and_then(|z| s.place(Id::Panel, &z));
        if let Some(r) = field {
            let (f, high, at, size) = if small { (&self.m.options.field, 36.0, 34.0, 13.0) } else { (&self.m.start.field, 46.0, 43.0, 15.0) };
            let k = r.h / high;
            let left = self.gfx.shared.measure(&f.before(f.display_caret()), size, 400, None).0;
            let bounds = s.input_origin();
            win::caret(s.input, (r.x + (at + left) * k) as i32 - bounds.0, r.y as i32 - bounds.1, r.h as i32);
        }
    }
    /// Do what the best result, or the one that was chosen, stands for.
    fn choose(&mut self) {
        let s = &mut self.m.start;
        let Some(h) = s.hits.get(s.at).cloned() else { return };
        let typed = s.field.display_text();
        match h.goal {
            Goal::App(id) => {
                s.habits.learn(&typed, &id, util::now());
                self.keep_habits();
                self.act(Act::Launch(id), 0);
            }
            Goal::Open(f) => self.act(Act::Open(f), 0),
            // Nothing that closes programs happens from a word and Enter alone.
            Goal::Power(p) if start::asks_first(p) => {
                self.m.start.clear();
                self.typed();
                self.m.start.asks = true;
            }
            Goal::Power(p) => self.power(p),
            Goal::Command(c) => {
                // What it opens is to have the keyboard, not what was there before.
                self.close(!c.parsed().iter().any(|s| matches!(s, Step::Open(_) | Step::Run(..))));
                self.command(c);
            }
            Goal::Copy(v) => {
                self.close(true);
                if clipboard::write(&v) {
                    self.say(Icon::Check, t("Resultado copiado", "Result copied"));
                }
            }
        }
    }
    fn key(&mut self, k: VIRTUAL_KEY) {
        let (shift, ctrl) = (win::held(VK_SHIFT), win::held(VK_CONTROL));
        let Some((screen, id)) = self.keyed() else { return };
        match k {
            VK_ESCAPE if id == Id::Menu => return self.close_menu(true),
            VK_ESCAPE => {
                if self.secret() {
                    return self.act(Act::CancelWifi, screen);
                }
                if self.seeking() && !self.m.options.field.is_empty() {
                    self.m.options.field = TextBox::new("");
                    return self.typed();
                }
                // First what was typed goes, then what was opened in the panel, then the panel.
                if self.typing() {
                    let s = &mut self.m.start;
                    if !s.field.is_empty() {
                        s.clear();
                        return self.typed();
                    }
                    if s.asks || s.all {
                        // The question is the later of the two.
                        s.all &= s.asks;
                        s.asks = false;
                        (self.focus, self.dirty) = (None, true);
                        return;
                    }
                }
                return self.close(true);
            }
            VK_PRIOR | VK_NEXT => {
                let motion = self.motion;
                if let Some(s) = self.screens.iter_mut().find(|s| s.m.id == screen) {
                    s.page(id, k == VK_NEXT, motion);
                }
                self.focus = None;
                return self.point();
            }
            VK_TAB => return self.move_focus(if shift { -1 } else { 1 }),
            VK_RETURN | VK_SPACE if self.focus.is_some() => {
                let zone = self.screen(screen).and_then(|s| s.zones(id).into_iter().nth(self.focus.unwrap_or(0)));
                if let Some(z) = zone {
                    // The same key also types, by then maybe in a field that has just opened.
                    self.pressed_space = k == VK_SPACE;
                    self.act(z.act, screen);
                }
                return;
            }
            VK_LEFT | VK_RIGHT if self.focus.is_some() => return self.nudge(screen, if k == VK_LEFT { -0.05 } else { 0.05 }),
            _ => {}
        }
        let secret = self.secret();
        // Without a word in it the arrows go through the settings.
        let seeking = self.seeking() && !(self.m.options.field.is_empty() && matches!(k, VK_LEFT | VK_RIGHT));
        if seeking && matches!(k, VK_RETURN | VK_UP | VK_DOWN) {
            return self.move_focus(if k == VK_UP { -1 } else { 1 });
        }
        if !self.typing() && !secret && !seeking || id == Id::Menu {
            return match k {
                VK_DOWN | VK_RIGHT => self.move_focus(1),
                VK_UP | VK_LEFT => self.move_focus(-1),
                _ => {}
            };
        }
        if secret {
            match k {
                VK_RETURN => return self.act(Act::JoinWifi, screen),
                VK_UP | VK_DOWN => return self.move_focus(if k == VK_UP { -1 } else { 1 }),
                // It is not to be found anywhere else.
                VK_C | VK_X if ctrl => return,
                _ => {}
            }
        }
        let s = &mut self.m.start;
        let f = match &mut self.m.controls.password {
            Some(p) if secret => &mut p.field,
            _ if seeking => &mut self.m.options.field,
            _ => &mut s.field,
        };
        let near = |a, b| if ctrl { a } else { b };
        match k {
            VK_RETURN => return self.choose(),
            // With nothing to choose from, the arrows go through what is there.
            VK_UP | VK_DOWN if s.hits.is_empty() => return self.move_focus(if k == VK_UP { -1 } else { 1 }),
            // The best result is at the bottom, next to the field.
            VK_UP | VK_DOWN => {
                s.step(k == VK_UP);
                self.dirty = true;
                return;
            }
            VK_LEFT => f.go(near(Move::WordLeft, Move::Left), shift),
            VK_RIGHT => f.go(near(Move::WordRight, Move::Right), shift),
            VK_HOME => f.go(Move::Start, shift),
            VK_END => f.go(Move::End, shift),
            VK_BACK => f.delete(near(Move::WordLeft, Move::Left)),
            VK_DELETE => f.delete(near(Move::WordRight, Move::Right)),
            VK_A if ctrl => f.select_all(),
            VK_C | VK_X if ctrl => {
                let chosen = f.selected();
                if chosen.is_empty() || !clipboard::write(&chosen) || k == VK_C {
                    return;
                }
                f.insert("");
            }
            VK_V if ctrl => match clipboard::read() {
                Some(s) if secret => f.insert(s.lines().next().unwrap_or_default()),
                // One line is all there is room for.
                Some(s) => f.insert(&s.split_whitespace().collect::<Vec<_>>().join(" ")),
                None => return,
            },
            _ => return,
        }
        let moved = matches!(k, VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_A);
        if moved {
            self.dirty = true;
        } else {
            self.typed();
        }
    }
    /// What the keyboard is for: the menu, or else the panel.
    fn keyed(&self) -> Option<(isize, Id)> {
        let menu = self.shown.menu.as_ref().map(|m| (m.0, Id::Menu));
        menu.or(self.shown.panel.map(|p| (p.0, Id::Panel)))
    }
    fn move_focus(&mut self, by: isize) {
        let Some((s, id)) = self.keyed().and_then(|(s, id)| Some((self.screen(s)?, id))) else { return };
        let zones = s.zones(id);
        let stops: Vec<usize> = zones.iter().enumerate().filter(|(_, z)| !matches!(z.act, Act::Field | Act::Mute | Act::Days)).map(|z| z.0).collect();
        if stops.is_empty() {
            return;
        }
        let n = stops.len() as isize;
        let at = self.focus.and_then(|f| stops.iter().position(|s| *s == f)).map_or(if by > 0 { 0 } else { n - 1 }, |i| (i as isize + by).rem_euclid(n));
        self.focus = Some(stops[at as usize]);
        self.show_focus(stops[at as usize]);
    }
    fn show_focus(&mut self, i: usize) {
        self.lit = true;
        let Some((s, id)) = self.keyed().and_then(|(s, id)| Some((self.screen(s)?, id))) else { return };
        if let Some(mut zone) = s.zones(id).into_iter().nth(i) {
            // A value lights up too when it is the keyboard that is on it.
            if !zone.glow {
                (zone.glow, zone.radius) = (true, self.m.theme.r.card.min(zone.at.h / 2.0));
            }
            let _ = s.light(Some(&crate::screen::Hit { id, zone }), self.motion);
        }
    }
    /// Change the value the keyboard is on.
    fn nudge(&mut self, screen: isize, by: f32) {
        let zone = self.screen(screen).and_then(|s| Some((s.zones(Id::Panel).into_iter().nth(self.focus?)?, s))).filter(|(z, _)| z.drag);
        let Some((mut zone, s)) = zone else { return self.move_focus(if by < 0.0 { -1 } else { 1 }) };
        let c = &self.m.controls;
        let now = match &zone.act {
            Act::Volume => c.sound.volume,
            Act::AppVolume(e) => c.sound.sessions.iter().find(|s| s.exe == *e).map_or(0.0, |s| s.volume),
            Act::Brightness(id) => c.screens.iter().find(|s| s.id == *id).and_then(|s| s.light).unwrap_or(0.0),
            Act::Seek => self.m.media.share(),
            Act::Turn(k) => k.share(&self.m.settings),
            Act::TimerMinutes => self.m.timer.minutes as f32 / crate::modules::timer::MOST as f32,
            _ => return,
        };
        zone.at = zone.at.inset(zone.margin, 0.0);
        let Some(r) = s.place(Id::Panel, &zone) else { return };
        let x = r.x + r.w * (now + by).clamp(0.0, 1.0);
        self.drag(&Held { screen, id: Id::Panel, act: zone.act, drag: true }, x.round() as i32, true);
    }

    /// A key that Windows would have answered.
    pub fn key_of_windows(&mut self, k: Key) {
        let here = self.here();
        // An app that is only starting needs longer to come forward.
        self.later(Tick::HandBack, if matches!(k, Key::App(..)) { 2000 } else { 200 });
        match k {
            Key::Win | Key::Search => self.toggle(Panel::Start, here),
            Key::Tray if !self.m.controls.tray.is_empty() => self.toggle(Panel::Tray, here),
            Key::Quick | Key::Tray | Key::Sound => self.toggle(Panel::Controls, here),
            Key::Notifications => self.toggle(Panel::Calendar, here),
            Key::App(n, fresh) => {
                if let Some(id) = self.m.apps.tasks.get(n).map(|t| t.id.clone()) {
                    if fresh {
                        self.launch(id);
                    } else {
                        self.act(Act::App(id), here);
                    }
                }
            }
            Key::Tool(which) => self.tool(which, here),
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => self.mute(),
            Key::Switch(back) => {
                if self.m.switcher.windows.is_empty() {
                    self.close(false);
                    self.windows();
                    let stacked: Vec<isize> = self.m.apps.windows.iter().map(|w| w.hwnd).collect();
                    self.m.switcher = Switcher::new(tasks::by_use(&stacked, &self.m.apps.recent));
                    keys::SWITCHING.store(true, Relaxed);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.m.switcher.step(back);
                self.dirty = true;
            }
            Key::SwitchKey(k) => match VIRTUAL_KEY(k) {
                VK_ESCAPE => self.end_switch(),
                VK_LEFT | VK_UP => {
                    self.m.switcher.step(true);
                    self.dirty = true;
                }
                VK_RIGHT | VK_DOWN => {
                    self.m.switcher.step(false);
                    self.dirty = true;
                }
                _ => {
                    let apps = &self.m.apps;
                    let words = |h: isize| {
                        let title = apps.windows.iter().find(|w| w.hwnd == h).map(|w| w.title.clone()).unwrap_or_default();
                        format!("{} {title}", apps.owner.get(&h).map(|id| apps.name(id)).unwrap_or_default())
                    };
                    self.dirty |= self.m.switcher.typed(k, words);
                }
            },
            Key::SwitchDone => {
                let to = self.m.switcher.windows.get(self.m.switcher.at).copied();
                self.end_switch();
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
            Key::Native(k, shift) => self.native(VIRTUAL_KEY(k), shift),
            Key::Language => self.look_at_keyboard(),
            Key::Clips => {}
        }
    }
    /// What Windows does with Win and a letter. Only asked for when Windows did not get to see the keys.
    fn native(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let program = match k {
            VK_L => return session::lock(),
            VK_UP | VK_DOWN => return wins::resize(wins::foreground(), k == VK_UP),
            VK_S if shift => "ms-screenclip:".into(),
            VK_G => "ms-gamebar:".into(),
            VK_I => "ms-settings:".into(),
            VK_P => util::system("DisplaySwitch.exe"),
            VK_E => util::explorer(),
            VK_R => {
                self.close(false);
                return util::thread("run", || {
                    taskbar::run_dialog();
                });
            }
            VK_D | VK_M => {
                self.close(false);
                return util::thread("desktop", || {
                    taskbar::toggle_desktop();
                });
            }
            _ => return,
        };
        self.close(false);
        util::thread("open", move || {
            util::run(&program, "", false);
        });
    }
}
