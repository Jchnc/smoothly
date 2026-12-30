//! How much is left of each AI plan, in plain words, and what the agents are doing.
use super::{framed, Cx};
use crate::act::{Act, Panel, Tab};
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::ui::{Art, Live, Page};
use smoothly_compose::TextStyle;
use smoothly_core::agents::{Agent, Phase};
use smoothly_core::color::rgb;
use smoothly_core::date::{Date, DAY};
use smoothly_core::rect;
use smoothly_core::usage::{Number, Plan, Window};

#[derive(Default)]
pub struct Ai {
    pub plans: Vec<Plan>,
    pub agents: Vec<Agent>,
}

/// One service the way it is told.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub name: String,
    /// Per cent left right now.
    pub left: u32,
    /// Seconds until that starts over.
    pub renews: Option<i64>,
    /// Seconds until it is used up, if that comes first.
    pub runs_out: Option<i64>,
    /// What is left of the longer limit, and when that starts over (UTC).
    pub week: Option<(u32, i64)>,
}
impl Told {
    pub fn low(&self) -> bool {
        self.runs_out.is_some() || self.left <= 10
    }
}
fn left(w: &Window) -> u32 {
    (100.0 - w.used).clamp(0.0, 100.0).round() as u32
}
pub fn tell(p: &Plan, now: i64) -> Option<Told> {
    let short = p.main(Number::Session, now)?;
    let long = p.main(Number::Week, now).filter(|w| w.length > short.length && w.length >= 2 * DAY);
    let renews = (short.resets_at > now).then(|| short.resets_at - now);
    Some(Told { name: p.name.clone(), left: left(&short), renews, runs_out: short.runs_out(now), week: long.map(|w| (left(&w), w.resets_at)) })
}

impl Ai {
    pub fn told(&self, now: i64) -> Vec<Told> {
        self.plans.iter().filter_map(|p| tell(p, now)).collect()
    }
    /// The one that waits for the user.
    pub fn waiting(&self) -> Option<&Agent> {
        self.agents.iter().find(|a| a.phase.waits())
    }
}

fn sign(name: &str) -> Icon {
    let n = name.to_lowercase();
    if n.contains("claude") {
        Icon::Burst
    } else if n.contains("codex") || n.contains("gpt") || n.contains("openai") {
        Icon::Hexagon
    } else {
        Icon::Agent
    }
}
pub fn wants(p: Phase) -> &'static str {
    match p {
        Phase::Approval => t("Pide permiso", "Asks for permission"),
        Phase::Question => t("Tiene una pregunta", "Has a question"),
        Phase::Working => t("Trabajando", "Working"),
        Phase::Done => t("Terminó", "Done"),
        Phase::Failed => t("Se detuvo por un error", "Stopped by an error"),
        Phase::Idle => t("En pausa", "Idle"),
    }
}

/// On the bar at most.
const RINGS: usize = 3;

pub fn island(cx: Cx) -> Page {
    let all: Vec<_> = cx.m.ai.told(cx.m.utc).into_iter().take(RINGS).collect();
    // Nobody who has no such service needs an island for it.
    if all.is_empty() && cx.m.ai.agents.is_empty() {
        return Page::new(0.0, smoothly_core::theme::BAR);
    }
    let n = all.len().max(1);
    // As far from the ends as from the edges: one alone is a circle within a circle.
    let mut page = framed(cx, n as f32 * 28.0 + (n - 1) as f32 * 10.0 + 20.0, Panel::Ai, t("IA", "AI"));
    if all.is_empty() {
        page.part(rect(10.0, 10.0, 28.0, 28.0), "none", |ui| ui.icon(Icon::Burst, ui.area(), 18.0, ui.t.dim));
    }
    for (i, s) in all.into_iter().enumerate() {
        let far = 10.0 + i as f32 * 38.0;
        let at = if cx.upright() { rect(10.0, far, 28.0, 28.0) } else { rect(far, 10.0, 28.0, 28.0) };
        page.live.push((at, Live::Ring { share: s.left as f32 / 100.0, hot: s.low(), width: 2.5, radius: cx.t().r.pill(14.0) }));
        page.part(at, s.name.clone(), move |ui| ui.icon(sign(&s.name), ui.area(), 14.0, ui.t.text));
    }
    page
}

/// `hasta el jueves`, or the date when that is more than a week away.
fn until(at: i64, now: i64) -> String {
    let day = Date::of(at);
    if day.days() - Date::of(now).days() < 7 {
        let d = lang::day(day.weekday());
        t(format!("hasta el {d}"), format!("until {d}"))
    } else {
        let m = lang::month(day.m).to_lowercase();
        t(format!("hasta el {} de {m}", day.d), format!("until {} {}", lang::month(day.m), day.d))
    }
}

pub fn panel(cx: Cx) -> Page {
    const LIMITS: f32 = 175.0;
    let mut page = Page::new(348.0, 0.0);
    let mut y = super::title(&mut page, t("Asistentes de IA", "AI assistants").into(), Some(Tab::Islands));
    let away = cx.m.now - cx.m.utc;
    let all = cx.m.ai.told(cx.m.utc);
    let agents: Vec<&Agent> = cx.m.ai.agents.iter().filter(|a| a.phase != Phase::Idle).take(3).collect();
    // The bar takes some of the screen. On a low one there is no room for all of them, but always for one of each.
    let end = cx.tall - 82.0;
    let below = if agents.is_empty() { 0.0 } else { 96.0 };
    for (n, s) in all.iter().take(3).cloned().enumerate() {
        let h = if s.week.is_some() { LIMITS } else { LIMITS - 39.0 };
        if n > 0 && y + h > end - below {
            break;
        }
        let week = s.week.map(|(left, at)| (left, if at > 0 { until(at + away, cx.m.now) } else { String::new() }));
        let renews = s.renews.map(lang::span);
        let wide = renews.as_ref().map_or(0.0, |r| cx.wide(&format!("{} {r}", t("Se renueva en", "Starts over in")), 13.0, 400));
        let number = cx.wide(&format!("{} %", s.left), 28.0, 500);
        let empty = s.runs_out.map(lang::span);
        page.live.push((rect(24.0, y + 86.0, 300.0, 10.0), Live::Meter { share: s.left as f32 / 100.0, hot: s.low() }));
        page.part(rect(10.0, y, 328.0, h), (s.name.clone(), s.left, renews.clone(), empty.clone(), week.clone()), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            ui.card(a);
            ui.p.fill(rect(11.0, 11.0, 26.0, 26.0), th.r.pill(13.0), th.fill);
            ui.icon(sign(&s.name), rect(11.0, 11.0, 26.0, 26.0), 15.0, th.text);
            ui.text(&s.name, rect(46.0, 13.0, 268.0 - wide - 8.0, 22.0), TextStyle::new(15.0, 600, th.text));
            if let Some(r) = &renews {
                ui.text(&format!("{} {r}", t("Se renueva en", "Starts over in")), rect(a.w - 14.0 - wide - 2.0, 13.0, wide + 2.0, 22.0), TextStyle::new(13.0, 400, th.dim).right());
            }
            ui.text(&format!("{} %", s.left), rect(14.0, 45.0, number + 2.0, 34.0), TextStyle::new(28.0, 500, th.text));
            let left = if s.week.is_some() { t("libre en esta sesión", "left in this session") } else { t("libre", "left") };
            ui.text(left, rect(14.0 + number + 8.0, 54.0, 180.0, 20.0), TextStyle::new(13.0, 400, th.text));
            let (icon, text, ink) = match (&empty, s.left) {
                (_, 0) => (Icon::Clock, t("Agotado por ahora", "Used up for now").to_string(), th.warn),
                (Some(e), _) => (Icon::Clock, format!("{} {e}", t("A este ritmo se acaba en", "At this pace it is gone in")), th.warn),
                (None, l) if l <= 10 => (Icon::Clock, t("Queda poco", "Little is left").to_string(), th.warn),
                _ => (Icon::Check, t("A este ritmo te alcanza", "At this pace it is enough").to_string(), th.text),
            };
            ui.icon(icon, rect(14.0, 106.0, 16.0, 18.0), 16.0, ink);
            ui.text(&text, rect(37.0, 106.0, a.w - 51.0, 18.0), TextStyle::new(13.0, 400, ink));
            if let Some((left, until)) = &week {
                ui.p.fill(rect(0.0, 135.0, a.w, 1.0), 0.0, th.rule);
                let first = t("Semana", "Week");
                let w = ui.p.measure(first, 13.0, 400).ceil();
                ui.text(first, rect(14.0, 146.0, w + 1.0, 18.0), TextStyle::new(13.0, 400, th.text));
                ui.text(until, rect(14.0 + w + 5.0, 146.0, 170.0, 18.0), TextStyle::new(13.0, 400, th.dim));
                ui.text(&format!("{left} % {}", t("libre", "left")), rect(a.w - 114.0, 146.0, 100.0, 18.0), TextStyle::new(13.0, 400, th.text).right());
            }
        });
        y += h + 8.0;
    }
    if all.is_empty() {
        page.part(rect(10.0, y, 328.0, 78.0), "none", |ui| {
            ui.card(ui.area());
            ui.text(t("Aún no hay datos de uso", "No usage to show yet"), rect(14.0, 12.0, 300.0, 20.0), TextStyle::new(13.0, 500, ui.t.text));
            let how = t("Aparecen al usar Claude Code, Codex o T3 Code en este equipo.", "They come from using Claude Code, Codex or T3 Code on this PC.");
            ui.text(how, rect(14.0, 32.0, 300.0, 38.0), TextStyle::new(13.0, 400, ui.t.dim).wrap());
        });
        y += 86.0;
    }
    y -= 8.0;
    if !agents.is_empty() {
        y = page.rule(y);
        y = super::heading(&mut page, y, t("Agentes", "Agents"));
        for (n, a) in agents.into_iter().enumerate() {
            if n > 0 && y + 46.0 > end {
                break;
            }
            let (id, title, phase) = (a.id.clone(), if a.title.is_empty() { a.project.clone() } else { a.title.clone() }, a.phase);
            let below = if a.project.is_empty() || a.project == title { wants(phase).to_string() } else { format!("{}, {}", wants(phase), a.project) };
            let over = cx.over(&Act::Agent(id.clone()));
            let words = 328.0 - 52.0 - if phase.waits() { 70.0 } else { 10.0 };
            let long = [
                cx.pass(&mut page, rect(62.0, y + 5.0, words, 18.0), &title, TextStyle::new(13.0, 500, cx.t().text), over, None),
                cx.pass(&mut page, rect(62.0, y + 23.0, words, 18.0), &below, TextStyle::new(13.0, 400, cx.t().dim), over, None),
            ];
            page.part(rect(10.0, y, 328.0, 46.0), (id.clone(), title.clone(), below.clone(), long), move |ui| {
                let th = ui.t;
                ui.art(&Art::Tile(Icon::Agent, rgb(0x3a4044)), rect(6.0, 6.0, 34.0, 34.0), th.r.inner);
                let see = phase.waits();
                if !long[0] {
                    ui.text(&title, rect(52.0, 5.0, words, 18.0), TextStyle::new(13.0, 500, th.text));
                }
                if !long[1] {
                    ui.text(&below, rect(52.0, 23.0, words, 18.0), TextStyle::new(13.0, 400, if phase == Phase::Failed { th.warn } else { th.dim }));
                }
                if see {
                    let b = rect(328.0 - 6.0 - 52.0, 9.0, 52.0, 28.0);
                    let r = th.r.inner;
                    ui.p.fill(b, r, th.accent);
                    ui.text(t("Ver", "View"), b, TextStyle::new(13.0, 600, th.on_accent).center());
                }
                ui.zone(ui.area(), th.r.card, Act::Agent(id.clone()), &title);
            });
            y += 48.0;
        }
        y -= 2.0;
    }
    page.h = y + 10.0;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plan(used: f32, gone: i64) -> Plan {
        let w = |used, length, resets_at| Window { label: String::new(), used, length, resets_at };
        Plan { name: "Claude".into(), windows: vec![w(used, 18_000, 18_000 - gone + 1_000_000), w(19.0, 7 * DAY, 1_200_000)], ..Default::default() }
    }
    #[test]
    fn a_calm_plan_is_enough_and_a_hasty_one_is_not() {
        let calm = tell(&plan(32.0, 10_000), 1_000_000).unwrap();
        assert_eq!((calm.left, calm.renews, calm.runs_out, calm.low()), (68, Some(8000), None, false));
        assert_eq!(calm.week, Some((81, 1_200_000)));
        let hasty = tell(&plan(48.0, 4500), 1_000_000).unwrap();
        assert!(hasty.low() && hasty.runs_out.is_some_and(|s| (s - 4875).abs() < 5));
    }
    #[test]
    fn after_its_reset_all_is_there_again() {
        let p = tell(&plan(90.0, 0), 1_100_000).unwrap();
        assert_eq!((p.left, p.renews, p.runs_out), (100, None, None));
    }
    #[test]
    fn a_plan_with_one_limit_is_told_once() {
        let mut p = plan(10.0, 6000);
        p.windows.truncate(1);
        assert_eq!(tell(&p, 1_000_000).unwrap().week, None);
    }
}
