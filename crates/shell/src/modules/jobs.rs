//! What takes a while: the line under the app that is at it, or a bubble beside the music.
use super::{Cx, Model};
use crate::act::Act;
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::ui::{Art, Line, Live, Page, Tone};
use smoothly_compose::TextStyle;
use smoothly_core::jobs::{From, Job, Jobs, State};
use smoothly_core::settings::{Spot, Work};
use smoothly_core::theme::BAR;
use smoothly_core::{rect, Rect};

/// How wide the bubble is.
pub const BUBBLE: f32 = 86.0;
/// In place of an app, for the list of all of them.
pub const ALL: &str = ":jobs";
/// The list shows so many.
const MOST: usize = 5;

pub fn seen(m: &Model) -> Vec<&Job> {
    m.jobs.seen(&m.settings.tasks, m.media.now)
}
/// Whether there is a bubble now.
pub fn bubbles(m: &Model) -> bool {
    m.settings.tasks.place == Spot::Bubble && !seen(m).is_empty()
}
pub fn tone(s: State) -> Tone {
    match s {
        State::Failed => Tone::Warn,
        State::Paused => Tone::Dim,
        State::Running | State::Done => Tone::Accent,
    }
}
/// How far something is, as a line so wide.
pub fn line(w: f32, share: Option<f32>, state: State) -> Line {
    Line { w, share: if state == State::Failed { Some(share.unwrap_or(1.0)) } else { share }, busy: share.is_none() && state == State::Running, tone: tone(state) }
}
/// The line under an app that is at something.
pub fn of_app(m: &Model, id: &str) -> Option<Line> {
    let s = &m.settings.tasks;
    let (share, state) = m.jobs.of_app(s, id, m.media.now).filter(|_| s.place == Spot::App)?;
    Some(line(22.0, share, state))
}

pub fn icon(w: Work) -> Icon {
    match w {
        Work::Downloads => Icon::Download,
        Work::Copies => Icon::Document,
        Work::Agents => Icon::Agent,
        Work::Builds => Icon::Code,
    }
}
fn percent(share: f32) -> String {
    format!("{} %", (share * 100.0).floor().clamp(0.0, 100.0))
}
/// In a word, how it stands.
fn brief(j: &Job) -> Option<String> {
    match j.state {
        State::Done => Some(t("Listo", "Done").into()),
        State::Failed => Some(t("Falla", "Failed").into()),
        _ => j.share.map(percent),
    }
}

/// The bubble, `w` wide: where the glass goes on it is a little wider.
pub fn bubble<'a>(cx: Cx<'a>, w: f32) -> Page<'a> {
    let mut page = Page::new(w, BAR);
    let all = seen(cx.m);
    let Some(j) = Jobs::first(&all) else { return page };
    let (state, words) = (j.state, brief(j));
    let upright = cx.upright();
    let sign = match state {
        State::Done => Icon::Check,
        State::Failed => Icon::Offline,
        _ => icon(j.work),
    };
    let open = cx.m.peek.as_deref() == Some(ALL);
    let at = if upright { rect(6.0, 6.0, 36.0, 36.0) } else { rect((w - BUBBLE) / 2.0 + 6.0, 6.0, BUBBLE - 12.0, 36.0) };
    page.part(at, open, move |ui| {
        let a = ui.area();
        if open {
            ui.p.fill(a, ui.t.r.button, ui.t.open);
        }
        ui.zone(a, ui.t.r.button, Act::Jobs, t("En curso", "In progress"));
    });
    if upright {
        // The sign above the words.
        page.part(rect(16.0, 9.0, 16.0, 16.0), (sign, state), move |ui| ui.icon(sign, ui.area(), 16.0, ui.tone(tone(state))));
        let below = rect(3.0, 25.0, 42.0, 14.0);
        match words {
            Some(s) => page.part(below, (s.clone(), state), move |ui| {
                let col = if state == State::Failed { ui.t.warn } else { ui.t.text };
                ui.text(&s, ui.area(), TextStyle::new(11.0, 500, col).center());
            }),
            None => page.live.push((rect(12.0, 30.0, 24.0, 3.0), Live::Line(line(24.0, None, state)))),
        }
        return page;
    }
    let wide = words.as_ref().map_or(28.0, |s| cx.wide(s, 13.0, 500) + 1.0);
    let x = (at.cx() - (16.0 + 7.0 + wide) / 2.0).round();
    page.part(rect(x, 16.0, 16.0, 16.0), (sign, state), move |ui| {
        let col = ui.tone(tone(state));
        ui.icon(sign, ui.area(), 16.0, col);
    });
    match words {
        Some(s) => page.part(rect(x + 23.0, 6.0, wide, 36.0), (s.clone(), state), move |ui| {
            let col = if state == State::Failed { ui.t.warn } else { ui.t.text };
            ui.text(&s, ui.area(), TextStyle::new(13.0, 500, col));
        }),
        None => page.live.push((rect(x + 23.0, 22.5, wide, 3.0), Live::Line(line(wide, None, state)))),
    }
    page
}

/// All of them, for pointing at the bubble.
pub fn card<'a>(cx: Cx<'a>) -> Page<'a> {
    const WIDE: f32 = 304.0;
    const ROW: f32 = 58.0;
    let all = seen(cx.m);
    let mut page = Page::new(WIDE, 0.0);
    let n = all.len();
    let count = if n == 1 { t("1 tarea", "1 task").to_string() } else { t(format!("{n} tareas"), format!("{n} tasks")) };
    page.part(rect(16.0, 10.0, 140.0, 28.0), "title", |ui| ui.text(t("En curso", "In progress"), ui.area(), TextStyle::new(15.0, 600, ui.t.text)));
    page.part(rect(160.0, 10.0, WIDE - 176.0, 28.0), count.clone(), move |ui| ui.text(&count, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).right()));
    let mut y = 46.0;
    for j in all.into_iter().take(MOST) {
        row(cx, &mut page, rect(10.0, y, WIDE - 20.0, ROW), j);
        y += ROW + 4.0;
    }
    page.h = y + 6.0;
    page
}
fn row<'a>(cx: Cx<'a>, page: &mut Page<'a>, at: Rect, j: &Job) {
    let art: Art = cx.m.pictures.art(&j.app);
    let (name, act) = match &j.from {
        From::Window(h) => (cx.m.apps.short(&j.app), Act::Window(*h)),
        From::Agent(id) => (j.title.clone(), Act::Agent(id.clone())),
    };
    let what = match j.work {
        Work::Downloads => t("Descarga", "Download"),
        Work::Copies => t("Copia de archivos", "Copying files"),
        Work::Agents => t("Agente trabajando", "Agent at work"),
        Work::Builds => t("Compilación", "Build"),
    };
    let left = j.left(cx.m.media.now).map(|s| if s < 60 { t(format!("Quedan {s} s"), format!("{s} s left")) } else { t(format!("Quedan {}", lang::span(s)), format!("{} left", lang::span(s))) });
    let (state, words) = (j.state, brief(j).unwrap_or_default());
    let detail = match state {
        State::Paused => t("En pausa", "Paused").to_string(),
        State::Failed => t("No se pudo terminar", "It could not finish").into(),
        _ => left.unwrap_or_else(|| what.into()),
    };
    page.part(at, (name.clone(), words.clone(), detail.clone(), state, art.key()), move |ui| {
        let a = ui.area();
        ui.card(a);
        ui.art(&art, rect(12.0, 12.0, 34.0, 34.0), ui.t.r.inner);
        let end = ui.p.measure(&words, 13.0, 500).ceil() + 1.0;
        let w = a.w - 58.0 - 12.0;
        let col = if state == State::Failed { ui.t.warn } else { ui.t.text };
        ui.text(&name, rect(58.0, 7.0, w - end - 8.0, 18.0), TextStyle::new(13.0, 500, ui.t.text));
        ui.text(&words, rect(a.w - 12.0 - end, 7.0, end, 18.0), TextStyle::new(13.0, 500, col).right());
        ui.text(&detail, rect(58.0, 24.0, w, 16.0), TextStyle::new(12.0, 400, ui.t.dim));
        ui.zone(a, ui.t.r.card, act.clone(), &name);
    });
    let w = at.w - 70.0;
    let share = if state == State::Done { Some(1.0) } else { j.share };
    page.live.push((rect(at.x + 58.0, at.y + 45.0, w, 4.0), Live::Line(line(w, share, state))));
}
