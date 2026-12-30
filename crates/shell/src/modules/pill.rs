//! The piece in the middle. It says one thing at a time, the most urgent first.
use super::{notes::Face, Cx, Model};
use crate::act::{Act, Panel};
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::ui::{Live, Page};
use smoothly_compose::TextStyle;
use smoothly_core::agents::Agent;
use smoothly_core::rect;
use smoothly_core::settings::{Alerts, Edge};
use smoothly_core::theme::BAR;
use std::rc::Rc;

pub const WIDTH: f32 = 272.0;
/// How far words stay from the round end, beyond the edge of what lights up.
const END: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Flash {
    Volume,
    /// Of one program, and how loud it is now.
    App(String, f32),
    Message(Icon, String),
    /// A picture was taken, so large. It can be drawn on.
    Shot(u32, u32),
}

#[derive(Default)]
pub struct Pill {
    /// Something to say for a moment.
    pub flash: Option<Flash>,
    /// Something else is where the card would be.
    pub covered: bool,
}

/// What it shows now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    Volume,
    App,
    Message,
    Shot,
    Agent,
    Note,
    /// The card says the rest; this leads to it.
    Details,
    Timer,
    Music,
}

/// The agent that waits for the user, unless nobody is to be disturbed or it is already in sight.
pub fn agent(m: &Model) -> Option<&Agent> {
    m.ai.waiting().filter(|_| !m.settings.notices.do_not_disturb && m.panel != Some(Panel::Ai))
}
pub fn shows(m: &Model) -> Shows {
    match &m.pill.flash {
        Some(Flash::Volume) => return Shows::Volume,
        Some(Flash::App(..)) => return Shows::App,
        Some(Flash::Message(..)) => return Shows::Message,
        Some(Flash::Shot(..)) => return Shows::Shot,
        None => {}
    }
    let something = agent(m).is_some() || !m.notes.toasts.is_empty();
    let full = !m.pill.covered && (m.settings.notices.alerts == Alerts::Full || m.notes.near);
    match (something, full) {
        // Shown in full by itself there is nothing to lead to.
        (true, true) if m.notes.near => Shows::Details,
        (true, false) if agent(m).is_some() => Shows::Agent,
        (true, false) => Shows::Note,
        _ if m.timer.run.is_some() => Shows::Timer,
        _ => Shows::Music,
    }
}

fn act(m: &Model, s: Shows) -> Act {
    let newest = || {
        m.notes.newest().map_or(Act::Toggle(Panel::Calendar), |n| match n.code {
            Some(_) => Act::Copy(n.note.id),
            None => Act::Note(n.note.id),
        })
    };
    match s {
        // The panel of the music has the volume too. A click leads there as ever, whatever the wheel has just shown.
        Shows::Volume if m.media.track.is_none() => Act::Toggle(Panel::Controls),
        Shows::Shot => Act::Draw,
        Shows::Agent => Act::Toggle(Panel::Ai),
        Shows::Details => agent(m).map_or_else(newest, |a| Act::Agent(a.id.clone())),
        Shows::Note => newest(),
        Shows::Timer => Act::Toggle(Panel::Calendar),
        _ => Act::Toggle(Panel::Music),
    }
}

const LEFT: f32 = 47.0;
/// Around the cover, and around the sign of the timer.
const RING: smoothly_core::Rect = rect(6.2, 6.2, 35.6, 35.6);

/// The line that is sung. It comes from below, in two rows if it is long, and passes by if even that is not enough.
fn sung<'a>(cx: Cx<'a>, page: &mut Page<'a>, at: smoothly_core::Rect, i: usize, line: &'a str) {
    let one = TextStyle::new(13.0, 500, cx.t().text);
    let two = TextStyle::new(12.0, 500, cx.t().text).wrap();
    let h = cx.fonts.measure(line, two.size, two.weight, Some(at.w)).1;
    let short = cx.wide(line, one.size, one.weight) <= at.w;
    let passes = !short && h > at.h && cx.pass(page, at, line, one, true, None);
    page.part(at, (line, passes), move |ui| match (short, h > at.h) {
        (true, _) => ui.text(line, ui.area(), one),
        (_, false) => ui.text(line, rect(0.0, (at.h - h) / 2.0, at.w, h + 1.0), two),
        _ if !passes => ui.text(line, ui.area(), one),
        _ => {}
    });
    page.parts.iter_mut().last().into_iter().for_each(|p| p.turn = i as i32 + 1);
}

/// Whether it says something of its own accord right now.
fn talks(s: Shows) -> bool {
    matches!(s, Shows::Volume | Shows::App | Shows::Message | Shows::Shot | Shows::Agent | Shows::Note)
}
/// What is on it. In a column that is only its sign; the words come out of it, see `tongue`.
/// `w` is all the room there is: less than usual when there is something beside it.
pub fn page<'a>(cx: Cx<'a>, w: f32) -> Page<'a> {
    if !cx.upright() {
        return whole(cx, w);
    }
    let mut page = whole(cx, WIDTH);
    page.w = BAR;
    page.live.retain(|l| l.0.x < SIGN);
    page.passing.clear();
    page.parts.retain(|p| p.at.x < SIGN);
    for p in &mut page.parts {
        // The face of a note stands in the middle here.
        p.at.x = if p.at.x > 6.0 { 9.0 } else { p.at.x };
        p.at.w = p.at.w.min(BAR - p.at.x - 1.0).min(if p.at.x > 6.0 { 38.0 } else { 36.0 });
    }
    page
}
/// What begins further to the left is its sign, and the rest are words.
const SIGN: f32 = 50.0;
/// The words of a column: when there is something to tell, or because it is `asked`.
pub fn tongue<'a>(cx: Cx<'a>, asked: bool) -> Option<Page<'a>> {
    let s = shows(cx.m);
    if !talks(s) && !(asked && matches!(s, Shows::Timer | Shows::Music)) {
        return None;
    }
    let mut page = whole(cx, WIDTH);
    let act = act(cx.m, s);
    // The words are as far from the round end, whichever that is.
    let by = BAR - if cx.edge == Edge::Right { 11.0 } else { 0.0 };
    page.w = WIDTH - BAR;
    page.live.retain(|l| l.0.x >= SIGN);
    page.live.iter_mut().for_each(|l| l.0.x -= by);
    page.passing.iter_mut().for_each(|l| l.at.x -= by);
    page.parts.retain(|p| p.at.x >= SIGN);
    page.parts.iter_mut().for_each(|p| p.at.x -= by);
    if let (Shows::Music, Some(track)) = (s, &cx.m.media.track) {
        // Here there is room for who plays, too.
        page.passing.clear();
        page.parts.clear();
        let (left, _) = super::beside(cx);
        let w = page.live.first().map_or(page.w, |l| l.0.x) - 10.0 - left;
        let title = super::lyrics::sung(cx.m).map_or(track.title.as_str(), |s| s.1);
        for (y, s, style) in [(7.0, title, TextStyle::new(13.0, 500, cx.t().text)), (24.0, track.artist.as_str(), TextStyle::new(12.0, 400, cx.t().dim))] {
            let at = rect(left, y, w, 17.0);
            if !cx.pass(&mut page, at, s, style, true, None) {
                page.part(at, (s, y as i32), move |ui| ui.text(s, ui.area(), style));
            }
        }
    }
    let all = rect(0.0, 0.0, page.w, BAR);
    page.part(all, act.clone(), move |ui| ui.quiet(ui.area(), act.clone(), t("Abrir", "Open")));
    Some(page)
}
fn whole<'a>(cx: Cx<'a>, w: f32) -> Page<'a> {
    let m = cx.m;
    let s = shows(m);
    let (outer, r) = (cx.t().r.pill(RING.w / 2.0), cx.t().r);
    // As far within the ring as its edges are from it.
    let within = r.within(outer, 4.0);
    let mut page = Page::new(w, BAR);
    let act = act(m, s);
    let open = cx.open(Panel::Music);
    let inner = w - 12.0;
    let name = match s {
        Shows::Volume | Shows::App => t("Volumen", "Volume"),
        Shows::Shot => t("Dibujar encima", "Draw on it"),
        Shows::Agent => t("Un agente te espera", "An agent waits for you"),
        Shows::Note | Shows::Details => t("Notificación", "Notification"),
        Shows::Timer => t("Temporizador", "Timer"),
        _ => t("Música", "Music"),
    };
    page.part(rect(6.0, 6.0, inner, 36.0), (open, act.clone()), move |ui| {
        let a = ui.area();
        if open {
            ui.p.fill(a, ui.t.r.button, ui.t.open);
        }
        ui.zone(a, ui.t.r.button, act.clone(), name);
    });
    // An icon on a ground, and words.
    let sign = |page: &mut Page<'_>, icon: Icon| {
        page.part(rect(6.0, 6.0, 36.0, 36.0), icon, move |ui| {
            ui.p.fill(ui.area(), ui.t.r.button, ui.t.fill);
            ui.icon(icon, ui.area(), 18.0, ui.t.text);
        });
    };
    let words = |page: &mut Page<'_>, s: String, right: f32| {
        let (at, style) = (rect(6.0 + LEFT, 6.0, inner - LEFT - right, 36.0), TextStyle::new(13.0, 500, cx.t().text));
        if !cx.pass(page, at, &s, style, true, None) {
            page.part(at, s.clone(), move |ui| ui.text(&s, ui.area(), style));
        }
    };
    // A label that asks to be pressed.
    let tag = |page: &mut Page<'_>, label: &'static str| -> f32 {
        let w = cx.wide(label, 13.0, 600) + 22.0;
        page.part(rect(6.0 + inner - 6.0 - w, 12.0, w, 24.0), label, move |ui| {
            ui.p.fill(ui.area(), ui.t.r.upto(12.0), ui.t.accent);
            ui.text(label, ui.area(), TextStyle::new(13.0, 600, ui.t.on_accent).center());
        });
        w + 14.0
    };
    match s {
        Shows::Volume => {
            let v = m.controls.volume();
            sign(&mut page, super::controls::volume_icon(v));
            let n = (v * 100.0).round() as i32;
            page.live.push((rect(6.0 + LEFT, 20.0, inner - LEFT - END - 36.0, 8.0), Live::Meter { share: v, hot: false }));
            page.part(rect(6.0 + LEFT, 6.0, inner - LEFT - END, 36.0), n, move |ui| {
                let a = ui.area();
                ui.text(&n.to_string(), rect(a.w - 28.0, 0.0, 28.0, a.h), TextStyle::new(13.0, 500, ui.t.text).right());
            });
        }
        Shows::App => {
            if let Some(Flash::App(exe, v)) = &m.pill.flash {
                let ((art, name), v) = (super::controls::program(cx, exe), *v);
                let n = (v * 100.0).round() as i32;
                page.part(rect(6.0, 6.0, 36.0, 36.0), (art.key(), n == 0), move |ui| {
                    ui.p.fill(ui.area(), ui.t.r.button, ui.t.fill);
                    match n {
                        0 => ui.icon(Icon::Muted, ui.area(), 18.0, ui.t.text),
                        _ => ui.art(&art, ui.area().center(22.0, 22.0), ui.t.r.upto(6.0)),
                    }
                });
                let w = inner - LEFT - END - 36.0;
                page.live.push((rect(6.0 + LEFT, 29.0, w, 6.0), Live::Meter { share: v, hot: false }));
                page.part(rect(6.0 + LEFT, 6.0, inner - LEFT - END, 36.0), (name.clone(), n), move |ui| {
                    let a = ui.area();
                    ui.text(&name, rect(0.0, 2.0, w, 17.0), TextStyle::new(13.0, 500, ui.t.text));
                    ui.text(&n.to_string(), rect(a.w - 28.0, 0.0, 28.0, a.h), TextStyle::new(13.0, 500, ui.t.text).right());
                });
            }
        }
        Shows::Message => {
            if let Some(Flash::Message(icon, text)) = &m.pill.flash {
                sign(&mut page, *icon);
                words(&mut page, text.clone(), END);
            }
        }
        Shows::Shot => {
            sign(&mut page, Icon::Picture);
            let w = tag(&mut page, t("Dibujar", "Draw"));
            if let Some(Flash::Shot(a, b)) = m.pill.flash {
                let size = format!("{a} × {b}");
                page.part(rect(6.0 + LEFT, 6.0, inner - LEFT - w, 36.0), size.clone(), move |ui| {
                    let w = ui.area().w;
                    ui.text(t("Copiada", "Copied"), rect(0.0, 1.0, w, 17.0), TextStyle::new(13.0, 500, ui.t.text));
                    ui.text(&size, rect(0.0, 18.0, w, 17.0), TextStyle::new(12.0, 400, ui.t.dim));
                });
            }
        }
        Shows::Agent => {
            sign(&mut page, Icon::Agent);
            let w = tag(&mut page, t("Ver", "View"));
            words(&mut page, agent(m).map_or("", |a| super::ai::wants(a.phase)).into(), w);
        }
        Shows::Details => match (agent(m), m.notes.newest()) {
            (Some(_), _) => {
                sign(&mut page, Icon::Agent);
                words(&mut page, t("Abrir la conversación", "Open the conversation").into(), END);
            }
            (_, Some(n)) if n.code.is_some() => {
                sign(&mut page, Icon::Check);
                words(&mut page, if n.copied { t("Copiado", "Copied") } else { t("Copiar el código", "Copy the code") }.into(), END);
            }
            (_, n) => {
                sign(&mut page, Icon::Right);
                words(&mut page, format!("{} {}", t("Abrir", "Open"), n.map_or("", |n| &n.note.app)), END);
            }
        },
        Shows::Note => {
            if let Some(n) = m.notes.newest() {
                let face = Face::of(cx, &n.note);
                // It is square, so it stands further in than what is round, or its corners would touch the end.
                page.part(rect(14.0, 9.0, 38.0, 36.0), face.key(), move |ui| face.draw(ui, rect(0.0, 0.0, 30.0, 30.0)));
                let more = m.notes.toasts.len() - 1;
                let right = match &n.code {
                    Some(_) => tag(&mut page, if n.copied { t("Copiado", "Copied") } else { t("Copiar", "Copy") }),
                    None if n.film() => tag(&mut page, t("Ver", "Watch")),
                    None if more > 0 => {
                        page.part(rect(6.0 + inner - END - 24.0, 6.0, 24.0, 36.0), more, move |ui| ui.text(&format!("+{more}"), ui.area(), TextStyle::new(12.0, 400, ui.t.dim).right()));
                        END + 32.0
                    }
                    None => END,
                };
                let title = if n.note.title.is_empty() { n.note.app.clone() } else { n.note.title.clone() };
                let (body, strong) = match &n.code {
                    Some(c) => (super::notes::spaced(c), true),
                    None => (n.note.body.replace('\n', " "), false),
                };
                let w = inner - 50.0 - right;
                let col = cx.t();
                let long = !body.is_empty() && cx.pass(&mut page, rect(56.0, 7.0, w, 17.0), &title, TextStyle::new(13.0, 500, col.text), true, None);
                let below = if strong { TextStyle::new(13.0, 500, col.text) } else { TextStyle::new(12.0, 400, col.dim) };
                let passes = cx.pass(&mut page, rect(56.0, 24.0, w, 17.0), &body, below, true, None);
                page.part(rect(6.0 + 50.0, 6.0, w, 36.0), (title.clone(), body.clone(), long, passes), move |ui| {
                    let w = ui.area().w;
                    if body.is_empty() {
                        return ui.text(&title, ui.area(), TextStyle::new(13.0, 500, ui.t.text));
                    }
                    if !long {
                        ui.text(&title, rect(0.0, 1.0, w, 17.0), TextStyle::new(13.0, 500, ui.t.text));
                    }
                    if !passes {
                        ui.text(&body, rect(0.0, 18.0, w, 17.0), below);
                    }
                });
            }
        }
        Shows::Timer => {
            let (run, secs) = (m.timer.run, m.timer.seconds(m.media.now));
            let share = run.map_or(0.0, |r| r.left(m.media.now) as f32 / r.total.max(1) as f32);
            page.live.push((RING, Live::Ring { share, hot: false, width: 1.8, radius: outer }));
            page.part(rect(6.0, 6.0, 36.0, 36.0), "timer", move |ui| ui.icon(Icon::Timer, ui.area(), 18.0, ui.t.text));
            words(&mut page, lang::clock(secs), END + 84.0);
            if run.is_some_and(|r| r.since.is_none()) {
                page.part(rect(6.0 + inner - 80.0 - END, 6.0, 80.0, 36.0), (), |ui| ui.text(t("en pausa", "paused"), ui.area(), TextStyle::new(13.0, 400, ui.t.dim).right()));
            }
        }
        Shows::Music => {
            let (cover, share, there) = (m.media.cover(), m.media.share(), m.media.track.is_some());
            let which = cover.as_ref().map(|c| Rc::as_ptr(c) as usize);
            if there {
                page.live.push((RING, Live::Ring { share, hot: false, width: 1.8, radius: outer }));
            }
            page.part(rect(6.0, 6.0, 36.0, 36.0), (which, there), move |ui| match &cover {
                Some(c) => ui.p.image(c, rect(4.0, 4.0, 28.0, 28.0), within, 1.0),
                None if there => super::media::no_cover(ui.p, ui.t, rect(4.0, 4.0, 28.0, 28.0), within),
                None => {
                    ui.p.fill(ui.area(), ui.t.r.button, ui.t.fill);
                    ui.icon(Icon::Music, ui.area(), 18.0, ui.t.dim);
                }
            });
            page.parts.iter_mut().last().into_iter().for_each(|p| p.beats = there);
            match &m.media.track {
                Some(track) => {
                    match super::lyrics::sung(m) {
                        Some((i, line)) => sung(cx, &mut page, rect(6.0 + LEFT, 6.0, inner - LEFT - END - 40.0, 36.0), i, line),
                        None => words(&mut page, track.title.clone(), END + 40.0),
                    }
                    page.live.push((rect(6.0 + inner - END - 32.5, 15.0, 35.0, 18.0), Live::Dance { on: track.playing }));
                }
                None => {
                    let s = t("Nada suena ahora", "Nothing is playing");
                    page.part(rect(6.0 + LEFT, 6.0, inner - LEFT - END, 36.0), s, move |ui| ui.text(s, ui.area(), TextStyle::new(13.0, 400, ui.t.dim)));
                }
            }
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::notes::Toast;
    use smoothly_core::agents::Phase;
    use smoothly_core::settings::Settings;
    fn waits() -> Agent {
        Agent { id: "1".into(), title: "x".into(), project: "y".into(), run: "r".into(), phase: Phase::Approval }
    }
    #[test]
    fn the_most_urgent_comes_first() {
        let mut m = Model::new(Settings::default());
        assert_eq!(shows(&m), Shows::Music);
        m.timer.start(0);
        assert_eq!(shows(&m), Shows::Timer);
        m.notes.toasts.push(Toast { id: 1, left: 1 });
        assert_eq!(shows(&m), Shows::Note);
        m.ai.agents.push(waits());
        assert_eq!(shows(&m), Shows::Agent);
        m.notes.near = true;
        assert_eq!(shows(&m), Shows::Details);
        m.pill.covered = true;
        assert_eq!(shows(&m), Shows::Agent);
        m.pill.flash = Some(Flash::Volume);
        assert_eq!(shows(&m), Shows::Volume);
    }
    #[test]
    fn a_volume_does_not_change_where_a_click_leads() {
        let mut m = Model::new(Settings::default());
        m.pill.flash = Some(Flash::App("a.exe".into(), 0.5));
        assert_eq!(act(&m, shows(&m)), Act::Toggle(Panel::Music));
        m.pill.flash = Some(Flash::Volume);
        assert_eq!(act(&m, shows(&m)), Act::Toggle(Panel::Controls), "nothing plays, so it is about the PC");
    }
    #[test]
    fn agents_wait_quietly_when_nobody_is_to_be_disturbed() {
        let mut m = Model::new(Settings::default());
        m.ai.agents.push(waits());
        m.settings.notices.do_not_disturb = true;
        assert_eq!(shows(&m), Shows::Music);
    }
}
