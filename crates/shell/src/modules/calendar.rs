//! The clock, and behind it the light of the day, the notifications and the month.
use super::{notes, single, timer, Cx};
use crate::act::{Act, Fold, Panel, Tab};
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::ui::{Page, Ui};
use smoothly_compose::{Path, TextStyle};
use smoothly_core::color::rgb;
use smoothly_core::date::{self, Date};
use smoothly_core::theme::BAR;
use smoothly_core::{rect, sun};
use std::f32::consts::PI;

#[derive(Default)]
pub struct Calendar {
    /// Months away from this one.
    pub month: i32,
    /// Where the PC is, roughly: latitude and longitude.
    pub place: Option<(f64, f64)>,
}

fn dot(cx: Cx) -> bool {
    !cx.m.notes.seen && !cx.m.settings.notices.do_not_disturb && !cx.m.notes.all.is_empty()
}

/// The hour above the minutes, and the day below both.
fn column<'a>(cx: Cx<'a>, day: String, time: &str) -> Page<'a> {
    let (hour, rest) = time.split_once(':').unwrap_or((time, ""));
    let (hour, minutes) = (hour.to_string(), rest.chars().take(2).collect::<String>());
    let mut page = super::framed(cx, 78.0, Panel::Calendar, t("Notificaciones y calendario", "Notifications and calendar"));
    let line = |y: f32, h: f32| rect(3.0, y, BAR - 6.0, h);
    page.part(line(11.0, 20.0), hour.clone(), move |ui| ui.text(&hour, ui.area(), TextStyle::new(16.0, 600, ui.t.text).center()));
    page.part(line(30.0, 20.0), minutes.clone(), move |ui| ui.text(&minutes, ui.area(), TextStyle::new(16.0, 600, ui.t.accent).center()));
    // It is two or three letters and a number, which is all there is room for.
    let day = day.to_lowercase();
    page.part(line(50.0, 16.0), day.clone(), move |ui| ui.text(&day, ui.area(), TextStyle::new(11.0, 400, ui.t.dim).center()));
    let on = dot(cx);
    page.part(rect(33.0, 9.0, 8.0, 8.0), on, move |ui| {
        if on {
            ui.p.circle(4.0, 4.0, 3.0, ui.t.accent);
        }
    });
    page
}

pub fn island(cx: Cx) -> Page {
    let today = cx.m.today();
    let day = format!("{} {}", lang::day_short(today.weekday(), 3), today.d);
    let time = lang::time(date::minutes(cx.m.now), cx.m.settings.clock.h24);
    if cx.upright() {
        return column(cx, day, &time);
    }
    let (a, b) = (cx.wide(&day, 13.0, 400) + 1.0, cx.wide(&time, 13.0, 500) + 1.0);
    // A little more on the left, where the dot is.
    let mut page = single(cx, 6.0 + a + 9.0 + b, Panel::Calendar, t("Notificaciones y calendario", "Notifications and calendar"));
    let on = dot(cx);
    page.part(rect(24.0, 6.0, a, 36.0), day.clone(), move |ui| ui.text(&day, ui.area(), TextStyle::new(13.0, 400, ui.t.dim)));
    page.part(rect(24.0 + a + 9.0, 6.0, b, 36.0), time.clone(), move |ui| ui.text(&time, ui.area(), TextStyle::new(13.0, 500, ui.t.text)));
    page.part(rect(12.0, 20.0, 8.0, 8.0), on, move |ui| {
        if on {
            ui.p.circle(4.0, 4.0, 3.0, ui.t.accent);
        }
    });
    page
}

/// The way of the sun, or of the moon, across the card.
fn way(p: f32) -> (f32, f32) {
    (28.0 + 272.0 * p, 76.0 - 60.0 * (PI * p).sin())
}
fn arc(from: f32, to: f32) -> Path {
    (0..=40).fold(Path::new(), |p, i| {
        let (x, y) = way(from + (to - from) * i as f32 / 40.0);
        if i == 0 {
            p.move_to(x, y)
        } else {
            p.line_to(x, y)
        }
    })
}
fn sky(ui: &mut Ui, day: bool, p: f32, left: &str, right: &str) {
    let a = ui.area();
    ui.p.round_clip(a, ui.t.r.card, |q| {
        let (top, bottom) = if day { (rgb(0x2f6f8c), rgb(0xe9b98a)) } else { (rgb(0x101a33), rgb(0x355071)) };
        q.fill_gradient(a, 0.0, &[(0.0, top), (1.0, bottom)], false);
        let white = smoothly_core::color::Color::WHITE;
        if !day {
            for (i, (x, y)) in [(40.0, 20.0), (78.0, 42.0), (120.0, 14.0), (188.0, 30.0), (238.0, 16.0), (284.0, 40.0), (306.0, 18.0), (150.0, 48.0)].into_iter().enumerate() {
                q.circle(x, y, if i % 3 == 0 { 1.3 } else { 0.8 }, white.alpha(0.7));
            }
        }
        for i in 0..=52 {
            let (x, y) = way(i as f32 / 52.0);
            q.circle(x, y, 0.8, white.alpha(0.4));
        }
        let light = if day { rgb(0xffe9b0) } else { rgb(0xdfe8ff) };
        if p > 0.01 {
            q.stroke_path(&arc(0.0, p), (0.0, 0.0), 1.0, 2.0, light);
        }
        let (x, y) = way(p);
        let disc = if day { rgb(0xfff0cf) } else { rgb(0xeef2ff) };
        q.circle(x, y, 15.0, disc.alpha(0.22));
        q.circle(x, y, 8.0, disc);
        let hill = Path::parse("M0 76c50-9 90 5 150 0s120-8 178 1v41H0z");
        q.fill_path(&hill, (0.0, 0.0), 1.0, if day { rgb(0x1f4a55) } else { rgb(0x111c2c) });
    });
    ui.p.stroke(a, ui.t.r.card, 1.0, ui.t.card_line);
    ui.text(left, rect(14.0, 91.0, 170.0, 18.0), TextStyle::new(13.0, 400, ui.t.text));
    ui.text(right, rect(a.w - 184.0, 91.0, 170.0, 18.0), TextStyle::new(13.0, 400, ui.t.text).right());
}

pub fn panel(cx: Cx) -> Page {
    let m = cx.m;
    let mut page = Page::new(348.0, 0.0);
    let (today, minute) = (m.today(), date::minutes(m.now));
    let away = (m.now - m.utc) as f64 / 60.0;
    let place = m.settings.clock.place.or(m.calendar.place);
    let known = place.and_then(|(lat, lon)| sun::rise_and_set(today, lat, lon)).map(|(r, s)| ((r + away).rem_euclid(1440.0), (s + away).rem_euclid(1440.0)));
    let (rise, set) = known.unwrap_or((360.0, 1080.0));
    let (day, p) = sun::progress(minute as f64, rise, set);
    let (left, right) = match known {
        Some(_) => {
            let clock = |v: f64| lang::time(v.round() as i64, m.settings.clock.h24);
            let (up, down) = (clock(rise), clock(set));
            if day {
                (format!("{} {up}", t("Amaneció", "Sunrise")), format!("{} {down}", t("Anochece", "Sunset")))
            } else {
                (format!("{} {down}", t("Anocheció", "Sunset")), format!("{} {up}", t("Amanece", "Sunrise")))
            }
        }
        None => (String::new(), String::new()),
    };
    let named = lang::day(today.weekday());
    let mut name = t(format!("{named}, {} de {}", today.d, lang::month(today.m).to_lowercase()), format!("{named}, {} {}", lang::month(today.m), today.d));
    if let Some(c) = name.get(..1).map(str::to_uppercase) {
        name.replace_range(..1, &c);
    }
    let mut y = super::title(&mut page, name, Some(Tab::Notices));
    let timing = m.controls.fold == Some(Fold::Timer);
    // A low screen has no room for all of it at once.
    if cx.tall >= if timing { 900.0 } else { 830.0 } {
        page.part(rect(10.0, y, 328.0, 118.0), (day, (p * 300.0) as i32, left.clone(), right.clone()), move |ui| sky(ui, day, p as f32, &left, &right));
        y += 130.0;
    }

    let top = y;
    let y = super::heading(&mut page, y, t("Notificaciones", "Notifications"));
    if !m.notes.all.is_empty() {
        let label = t("Borrar todo", "Clear all");
        let w = cx.wide(label, 13.0, 500) + 16.0;
        page.part(rect(340.0 - w, top - 2.0, w, 26.0), label, move |ui| {
            ui.text(label, ui.area(), TextStyle::new(13.0, 500, ui.t.dim).center());
            ui.zone(ui.area(), ui.t.r.inner, Act::ClearNotes, label);
        });
    }
    // What is below takes this much, and the bar.
    let below = 25.0 + 41.0 + 220.0 + 8.0 + if timing { 110.0 } else { 52.0 } + 10.0 + 72.0;
    let y = notes::list(cx, &mut page, y, (cx.tall - y - below).clamp(if timing { 48.0 } else { 110.0 }, 200.0));
    let y = page.rule(y);

    let shown = Date::new(today.y, today.m, 1).add_months(m.calendar.month);
    let title = format!("{} {}", lang::month(shown.m), shown.y);
    page.part(rect(10.0, y, 248.0, 36.0), title.clone(), move |ui| {
        ui.text(&title, rect(6.0, 0.0, 236.0, 36.0), TextStyle::new(15.0, 500, ui.t.text));
        ui.quiet(ui.area(), Act::Today, t("Volver a hoy", "Back to today"));
    });
    page.part(rect(266.0, y, 72.0, 36.0), (), |ui| {
        ui.round(Icon::Left, rect(0.0, 0.0, 36.0, 36.0), 18.0, Act::Month(-1), t("Mes anterior", "Previous month"));
        ui.round(Icon::Right, rect(36.0, 0.0, 36.0, 36.0), 18.0, Act::Month(1), t("Mes siguiente", "Next month"));
    });
    let y = y + 41.0;
    let monday = m.settings.clock.monday;
    let first = shown.week_start(monday);
    let week = today.week_start(monday);
    page.part(rect(10.0, y, 328.0, 23.0 + 6.0 * 33.0 - 1.0), (shown.key(), today.key(), monday), move |ui| {
        let (w, th) = (328.0 / 7.0, ui.t);
        for i in 0..7 {
            let d = first.add(i);
            ui.text(lang::day_short(d.weekday(), 2), rect(i as f32 * w, 0.0, w, 18.0), TextStyle::new(12.0, 400, th.dim).center());
        }
        for i in 0..42 {
            let d = first.add(i);
            let (c, r) = ((i % 7) as f32, (i / 7) as f32);
            let a = rect(c * w, 23.0 + r * 33.0, w, 32.0);
            // The row of this week lies on a band. Another month has none, even where it shows these days.
            if i % 7 == 0 && d == week && (shown.y, shown.m) == (today.y, today.m) {
                ui.p.fill(rect(0.0, a.y, 328.0, 32.0), th.r.card, th.text.alpha(0.07));
            }
            let is_today = d == today;
            if is_today {
                ui.p.fill(a, th.r.card, th.accent);
            }
            let col = if is_today {
                th.on_accent
            } else if d.m != shown.m {
                th.faint
            } else {
                th.text
            };
            ui.text(&d.d.to_string(), a, TextStyle::new(13.0, if is_today { 600 } else { 400 }, col).center());
        }
        ui.quiet(ui.area(), Act::Days, "");
    });
    if let Some(days) = page.parts.last_mut() {
        days.turn = m.calendar.month;
    }
    let y = y + 23.0 + 6.0 * 33.0 - 1.0 + 8.0;
    page.h = timer::section(cx, &mut page, y, m.media.now, timing) + 10.0;
    page
}
