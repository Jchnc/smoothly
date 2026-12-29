//! One timer, below the calendar, set on a ruler from one minute to an hour.
use super::Cx;
use crate::act::{Act, Fold};
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::ui::Page;
use smoothly_compose::TextStyle;
use smoothly_core::rect;
use smoothly_core::store::KeptTimer;

pub const MOST: i64 = 60;

pub struct Timer {
    /// What the ruler says, for the next one.
    pub minutes: i64,
    pub run: Option<Run>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub total: i64,
    /// Milliseconds.
    pub left: i64,
    /// When that was, in milliseconds of any clock; not there while it is paused.
    pub since: Option<i64>,
}
impl Default for Timer {
    fn default() -> Self {
        Timer { minutes: 25, run: None }
    }
}
impl Run {
    pub fn left(&self, now: i64) -> i64 {
        (self.left - self.since.map_or(0, |s| now - s)).max(0)
    }
}
impl Timer {
    pub fn slide(&mut self, share: f32) {
        self.minutes = ((share * MOST as f32).round() as i64).clamp(1, MOST);
    }
    pub fn start(&mut self, now: i64) {
        self.run = Some(Run { total: self.minutes * 60_000, left: self.minutes * 60_000, since: Some(now) });
    }
    pub fn pause(&mut self, now: i64) {
        if let Some(r) = &mut self.run {
            r.left = r.left(now);
            r.since = if r.since.is_some() { None } else { Some(now) };
        }
    }
    /// Whether it has just run out.
    pub fn over(&mut self, now: i64) -> bool {
        let done = self.run.is_some_and(|r| r.since.is_some() && r.left(now) == 0);
        if done {
            self.run = None;
        }
        done
    }
    /// Seconds to show: the last one counts until it is gone.
    pub fn seconds(&self, now: i64) -> i64 {
        self.run.map_or(self.minutes * 60, |r| (r.left(now) + 999) / 1000)
    }
    pub fn keep(&self, now: i64, utc: i64) -> KeptTimer {
        self.run.map_or_else(KeptTimer::default, |r| KeptTimer { total: r.total / 1000, left: r.left(now), at: utc, paused: r.since.is_none(), focus: false })
    }
    pub fn wake(&mut self, k: &KeptTimer, now: i64, utc: i64) {
        self.run = k.now(utc).map(|left| Run { total: k.total * 1000, left, since: (!k.paused).then_some(now) });
    }
}

/// A row with the time and its buttons. The ruler unfolds below it.
pub fn section<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, now: i64, open: bool) -> f32 {
    const HEAD: f32 = 52.0;
    let timer = &cx.m.timer;
    let secs = timer.seconds(now);
    let run = timer.run;
    let paused = run.is_some_and(|r| r.since.is_none());
    let h = if open { HEAD + 58.0 } else { HEAD };
    page.part(rect(10.0, y, 328.0, h), "card", |ui| ui.card(ui.area()));
    let (go, stop, hold) = (t("Empezar", "Start"), t("Cancelar", "Cancel"), if paused { t("Seguir", "Resume") } else { t("Pausar", "Pause") });
    let wide = |s: &str, w: u16| cx.wide(s, 13.0, w) + 26.0;
    let (a, b, c) = (wide(hold, 500), wide(stop, 500), wide(go, 600));
    let buttons = if run.is_some() { a + 6.0 + b } else { c };
    page.part(rect(10.0, y, 328.0 - buttons - 14.0, HEAD), (secs, open), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        ui.icon(Icon::Timer, rect(14.0, 0.0, 20.0, a.h), 20.0, th.text);
        ui.text(t("Temporizador", "Timer"), rect(47.0, 9.0, 110.0, 16.0), TextStyle::new(12.0, 400, th.dim));
        ui.text(&lang::clock(secs), rect(47.0, 25.0, 60.0, 18.0), TextStyle::new(13.0, 600, th.text));
        ui.icon(if open { Icon::Up } else { Icon::Down }, rect(a.w - 26.0, 0.0, 18.0, a.h), 18.0, th.dim);
        ui.zone(a, th.r.card, Act::Fold(Fold::Timer), t("Temporizador", "Timer"));
    });
    page.part(rect(330.0 - buttons, y + 9.0, buttons, 34.0), (run.is_some(), hold), move |ui| {
        if run.is_some() {
            ui.button(rect(0.0, 0.0, a, 34.0), hold, false, Act::TimerPause);
            ui.button(rect(a + 6.0, 0.0, b, 34.0), stop, false, Act::TimerStop);
        } else {
            ui.button(ui.area(), go, true, Act::TimerStart);
        }
    });
    if !open {
        return y + h;
    }
    let share = secs as f32 / (MOST * 60) as f32;
    let still = run.is_none();
    page.part(rect(20.0, y + HEAD + 2.0, 308.0, 46.0), ((share * 2000.0) as i32, still), move |ui| {
        let (x0, w) = (4.0, 300.0);
        for i in 0..=MOST {
            let x = x0 + w * i as f32 / MOST as f32;
            let h = if i % 15 == 0 {
                24.0
            } else if i % 5 == 0 {
                17.0
            } else {
                11.0
            };
            let past = i as f32 / MOST as f32 <= share + 1e-4;
            ui.p.fill(rect((x - 1.0).round(), 28.0 - h, 2.0, h), 1.0, if past { ui.t.accent } else { ui.t.fill.alpha(0.24) });
            if i % 15 == 0 {
                let at = rect(x - 12.0, 32.0, 24.0, 13.0);
                let style = TextStyle::new(11.0, 400, ui.t.dim);
                let (at, style) = match i {
                    0 => (rect(x0 - 1.0, 32.0, 24.0, 13.0), style),
                    MOST => (rect(x0 + w - 23.0, 32.0, 24.0, 13.0), style.right()),
                    _ => (at, style.center()),
                };
                ui.text(&i.to_string(), at, style);
            }
        }
        ui.p.fill(rect(x0 + w * share.min(1.0) - 2.0, 0.0, 4.0, 28.0), 2.0, ui.t.accent);
        if still {
            ui.drag(rect(x0, 0.0, w, 46.0), Act::TimerMinutes, t("Minutos", "Minutes"));
        }
    });
    y + h
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_runs_pauses_and_runs_out_once() {
        let mut t = Timer::default();
        t.slide(0.0);
        assert_eq!(t.minutes, 1);
        t.start(1000);
        assert_eq!(t.seconds(1000), 60);
        assert_eq!(t.seconds(1001), 60);
        t.pause(31_000);
        assert_eq!(t.seconds(500_000), 30);
        t.pause(500_000);
        assert!(!t.over(529_000));
        assert!(t.over(530_000) && !t.over(530_001));
    }
    #[test]
    fn it_survives_a_restart() {
        let mut t = Timer::default();
        t.start(0);
        let kept = t.keep(60_000, 100);
        let mut u = Timer::default();
        u.wake(&kept, 5, 160);
        assert_eq!(u.seconds(5), 23 * 60);
    }
}
