//! The one piece there is while nobody is at the computer: what plays, the time, and what the day has brought.
use super::notes::Face;
use super::{media, Cx};
use crate::icon::Icon;
use crate::lang;
use crate::ui::Page;
use smoothly_compose::TextStyle;
use smoothly_core::color::Color;
use smoothly_core::settings::Glimpse;
use smoothly_core::theme::BAR;
use smoothly_core::{date, rect};
use std::rc::Rc;

#[derive(Default)]
pub struct Rest {
    /// The screens that rest.
    pub screens: Vec<isize>,
    /// Something has just come in, and is told for a moment.
    pub notice: Option<u32>,
    /// How far it stands from its place, so that no pixel shows the same thing for hours.
    pub shift: f32,
}
impl Rest {
    /// Where it stands in that minute.
    pub fn wander(minute: i64) -> f32 {
        const WAY: [f32; 8] = [0.0, 2.0, 4.0, 2.0, 0.0, -2.0, -4.0, -2.0];
        WAY[minute.rem_euclid(WAY.len() as i64) as usize]
    }
}

/// `Mar, 29 dic`.
fn day(cx: Cx) -> String {
    let d = cx.m.today();
    let first = |s: &str| s.chars().take(3).collect::<String>();
    let (w, m) = (first(lang::day(d.weekday())), first(lang::month(d.m)));
    let mut c = w.chars();
    let w: String = c.next().into_iter().flat_map(char::to_uppercase).chain(c).collect();
    lang::t(format!("{w}, {} {}", d.d, m.to_lowercase()), format!("{w}, {m} {}", d.d))
}

/// The same from top to bottom, `h` long.
fn column<'a>(cx: Cx<'a>, h: f32) -> Page<'a> {
    let (m, s) = (cx.m, &cx.m.settings.rest);
    let mut page = Page::new(BAR, h);
    let dim = s.dim;
    if dim > 0.0 {
        page.ground(rect(0.0, 0.0, BAR, h), (dim * 100.0) as i32, move |ui| ui.p.fill(ui.area(), 0.0, Color::BLACK.alpha(dim)));
    }
    let ink = |c: Color| c.alpha(c.a * (1.0 - dim * 0.6));
    let (text, soft, accent) = (ink(cx.t().text), ink(cx.t().dim), ink(cx.t().accent));
    let line = |y: f32, h: f32| rect(3.0, y.round(), BAR - 6.0, h);
    let time = lang::time(date::minutes(m.now), m.settings.clock.h24);
    let (hour, rest) = time.split_once(':').unwrap_or((&time, ""));
    let (hour, minutes) = (hour.to_string(), rest.chars().take(2).collect::<String>());
    // The time, and the day below it, in the middle.
    let dated = s.shows.contains(&Glimpse::Date);
    let tall = if dated { 58.0 } else { 40.0 };
    let top = (h - tall) / 2.0;
    page.part(line(top, 20.0), hour.clone(), move |ui| ui.text(&hour, ui.area(), TextStyle::new(17.0, 600, text).center()));
    page.part(line(top + 20.0, 20.0), minutes.clone(), move |ui| ui.text(&minutes, ui.area(), TextStyle::new(17.0, 600, accent).center()));
    if dated {
        let d = m.today();
        let day = format!("{} {}", lang::day_short(d.weekday(), 3), d.d).to_lowercase();
        page.part(line(top + 42.0, 16.0), day.clone(), move |ui| ui.text(&day, ui.area(), TextStyle::new(11.0, 400, soft).center()));
    }
    let new = m.notes.all.len();
    if s.shows.contains(&Glimpse::Notices) && new > 0 && top > 50.0 {
        page.part(line(h - 44.0, 34.0), new, move |ui| {
            let w = ui.area().w;
            ui.icon(Icon::Bell, rect(0.0, 0.0, w, 18.0), 16.0, soft);
            ui.text(&new.to_string(), rect(0.0, 18.0, w, 15.0), TextStyle::new(11.0, 500, text).center());
        });
    }
    // What has just come in shows its face where the cover is, and its words beside it.
    let within = cx.t().r.button;
    if let Some(n) = m.rest.notice.and_then(|id| m.notes.find(id)) {
        let face = Face::of(cx, &n.note);
        page.part(rect(9.0, 9.0, 38.0, 36.0), face.key(), move |ui| face.draw(ui, rect(0.0, 0.0, 30.0, 30.0)));
    } else if m.media.track.is_some() && s.shows.contains(&Glimpse::Music) && m.media.playing() && top > 50.0 {
        let cover = m.media.cover();
        page.part(rect(6.0, 6.0, 36.0, 36.0), cover.as_ref().map(|c| Rc::as_ptr(c) as usize), move |ui| match &cover {
            Some(c) => ui.p.image(c, ui.area(), within, 1.0 - dim * 0.6),
            None => media::no_cover(ui.p, ui.t, ui.area(), within),
        });
    }
    page
}
/// The words of what has just come in.
pub fn tongue(cx: Cx) -> Option<Page> {
    let n = cx.m.rest.notice.and_then(|id| cx.m.notes.find(id))?;
    let (left, right) = super::beside(cx);
    let title = if n.note.title.is_empty() { n.note.app.clone() } else { n.note.title.clone() };
    let body = n.note.body.replace('\n', " ");
    let words = cx.wide(&title, 13.0, 600).max(cx.wide(&body, 12.0, 400)).clamp(80.0, 260.0) + 1.0;
    let mut page = Page::new(left + words + right, BAR);
    page.part(rect(left, 6.0, words, 36.0), (title.clone(), body.clone()), move |ui| {
        let a = ui.area();
        if body.is_empty() {
            return ui.text(&title, a, TextStyle::new(13.0, 600, ui.t.text));
        }
        ui.text(&title, rect(0.0, 1.0, a.w, 17.0), TextStyle::new(13.0, 600, ui.t.text));
        ui.text(&body, rect(0.0, 18.0, a.w, 17.0), TextStyle::new(12.0, 400, ui.t.dim));
    });
    Some(page)
}

/// `long`: how long the bar is.
pub fn page<'a>(cx: Cx<'a>, long: f32) -> Page<'a> {
    if cx.upright() {
        return column(cx, long);
    }
    let w = long;
    let (m, s) = (cx.m, &cx.m.settings.rest);
    let r = cx.t().r;
    let mut page = Page::new(w, BAR);
    let dim = s.dim;
    if dim > 0.0 {
        page.ground(rect(0.0, 0.0, w, BAR), (dim * 100.0) as i32, move |ui| ui.p.fill(ui.area(), 0.0, Color::BLACK.alpha(dim)));
    }
    let ink = |c: Color| c.alpha(c.a * (1.0 - dim * 0.6));
    let (text, soft) = (ink(cx.t().text), ink(cx.t().dim));
    if let Some(n) = m.rest.notice.and_then(|id| m.notes.find(id)) {
        let face = Face::of(cx, &n.note);
        page.part(rect(9.0, 9.0, 38.0, 36.0), face.key(), move |ui| face.draw(ui, rect(0.0, 0.0, 30.0, 30.0)));
        let title = if n.note.title.is_empty() { n.note.app.clone() } else { n.note.title.clone() };
        let body = n.note.body.replace('\n', " ");
        let name = cx.wide(&title, 14.0, 600).min(w * 0.35);
        page.part(rect(51.0, 6.0, name + 1.0, 36.0), title.clone(), move |ui| ui.text(&title, ui.area(), TextStyle::new(14.0, 600, text)));
        page.part(rect(51.0 + name + 12.0, 6.0, (w - 51.0 - name - 24.0).max(0.0), 36.0), body.clone(), move |ui| ui.text(&body, ui.area(), TextStyle::new(13.0, 400, text)));
        return page;
    }
    let time = lang::time(date::minutes(m.now), m.settings.clock.h24);
    let wide = cx.wide(&time, 16.0, 600) + 1.0;
    let middle = rect(((w - wide) / 2.0).round(), 6.0, wide, 36.0);
    page.part(middle, (time.clone(), (dim * 100.0) as i32), move |ui| ui.text(&time, ui.area(), TextStyle::new(16.0, 600, text).center()));
    // What there is no room for beside the time is left out.
    let mut right = w - 16.0;
    if s.shows.contains(&Glimpse::Date) {
        let day = day(cx);
        let wide = cx.wide(&day, 13.0, 400) + 1.0;
        if right - wide > middle.right() + 14.0 {
            right -= wide;
            page.part(rect(right, 6.0, wide, 36.0), day.clone(), move |ui| ui.text(&day, ui.area(), TextStyle::new(13.0, 400, soft)));
            right -= 14.0;
        }
    }
    let new = m.notes.all.len();
    if s.shows.contains(&Glimpse::Notices) && new > 0 {
        let n = new.to_string();
        let wide = cx.wide(&n, 13.0, 500) + 1.0;
        if right - wide - 21.0 > middle.right() + 14.0 {
            page.part(rect(right - wide - 21.0, 6.0, wide + 21.0, 36.0), n.clone(), move |ui| {
                let a = ui.area();
                ui.icon(Icon::Bell, rect(0.0, 0.0, 16.0, a.h), 16.0, soft);
                ui.text(&n, rect(21.0, 0.0, a.w - 21.0, a.h), TextStyle::new(13.0, 500, text));
            });
        }
    }
    let Some(track) = m.media.track.as_ref().filter(|_| s.shows.contains(&Glimpse::Music) && m.media.playing()) else { return page };
    let room = middle.x - 14.0 - 52.0;
    if room < 60.0 {
        return page;
    }
    let cover = m.media.cover();
    let within = r.button;
    page.part(rect(6.0, 6.0, 36.0, 36.0), cover.as_ref().map(|c| Rc::as_ptr(c) as usize), move |ui| match &cover {
        Some(c) => ui.p.image(c, ui.area(), within, 1.0 - dim * 0.6),
        None => media::no_cover(ui.p, ui.t, ui.area(), within),
    });
    let title = cx.wide(&track.title, 13.0, 500).min(room);
    let (name, artist) = (track.title.clone(), track.artist.clone());
    page.part(rect(52.0, 6.0, title + 1.0, 36.0), name.clone(), move |ui| ui.text(&name, ui.area(), TextStyle::new(13.0, 500, text)));
    let left = room - title - 10.0;
    if left > 40.0 {
        page.part(rect(52.0 + title + 10.0, 6.0, left, 36.0), artist.clone(), move |ui| ui.text(&artist, ui.area(), TextStyle::new(13.0, 400, soft)));
    }
    page
}
