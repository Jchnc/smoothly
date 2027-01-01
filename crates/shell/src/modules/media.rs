//! What is playing.
use super::{controls, lyrics, Cx};
use crate::act::Act;
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::ui::{Live, Page, Slider};
use smoothly_compose::{Bitmap, TextStyle};
use smoothly_core::color::Color;
use smoothly_core::{rect, Rect};
use smoothly_platform::image::Pixels;
use smoothly_platform::media::Track;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Default)]
pub struct Media {
    pub track: Option<Track>,
    cover: Option<(Arc<Pixels>, Rc<Bitmap>, Rc<Bitmap>)>,
    /// While the position is dragged: where to, 0–1.
    pub seeking: Option<f32>,
    /// The clock of the timer, in milliseconds.
    pub now: i64,
}
impl Media {
    pub fn hear(&mut self, t: Option<Track>) {
        match t.as_ref().and_then(|t| t.cover.as_ref()) {
            Some(p) if self.cover.as_ref().is_some_and(|c| Arc::ptr_eq(&c.0, p)) => {}
            Some(p) => {
                // A tiny blurred copy is enough for the ground behind it.
                let mut small = p.shrink(48, (48 * p.h / p.w.max(1)).max(1));
                small.blur(5);
                self.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), Bitmap::new(small.w, small.h, small.bgra)));
            }
            None => self.cover = None,
        }
        self.track = t;
    }
    pub fn cover(&self) -> Option<Rc<Bitmap>> {
        self.cover.as_ref().map(|c| c.1.clone())
    }
    pub fn ground(&self) -> Option<Rc<Bitmap>> {
        self.cover.as_ref().map(|c| c.2.clone())
    }
    pub fn playing(&self) -> bool {
        self.track.as_ref().is_some_and(|t| t.playing)
    }
    /// Seconds from the start.
    pub fn position(&self) -> f64 {
        let Some(t) = &self.track else { return 0.0 };
        match self.seeking {
            Some(s) => s as f64 * t.duration,
            None => t.now().clamp(0.0, t.duration.max(0.0)),
        }
    }
    pub fn share(&self) -> f32 {
        self.track.as_ref().filter(|t| t.duration > 0.0).map_or(0.0, |t| (self.position() / t.duration) as f32)
    }
}

/// What stands for a song without a picture.
pub fn no_cover(p: &smoothly_compose::Painter, th: &smoothly_core::theme::Theme, a: Rect, radius: f32) {
    p.fill(a, radius, th.fill);
    crate::icon::draw(p, Icon::Music, a, a.w * 0.4, th.dim);
}

pub fn panel(cx: Cx) -> Page {
    let m = &cx.m.media;
    let mut page = Page::new(348.0, 0.0);
    let (cover, ground) = (m.cover(), m.ground());
    let track = m.track.as_ref();
    let title = track.map_or(t("Nada suena ahora", "Nothing is playing").to_string(), |t| t.title.clone());
    let artist = track.map_or(t("Lo próximo aparecerá aquí", "What comes next shows up here").to_string(), |t| t.artist.clone());
    let (can_prev, can_next, playing, there) = (track.is_some_and(|t| t.can_prev), track.is_some_and(|t| t.can_next), m.playing(), track.is_some());
    let which = cover.as_ref().map(|c| Rc::as_ptr(c) as usize);
    let y = super::title(&mut page, if playing { t("Reproduciendo", "Now playing") } else { t("Música", "Music") }.into(), None);
    page.glide("title");
    let sings = lyrics::shown(cx.m);
    if there {
        page.part(rect(page.w - 42.0, 10.0, 32.0, 32.0), "source", |ui| ui.round(Icon::Go, ui.area(), 18.0, Act::Source, t("Ir a donde suena", "Go to where it plays")));
        page.glide("source");
        page.part(rect(page.w - 78.0, 10.0, 32.0, 32.0), ("lyrics", sings), move |ui| {
            let (a, r) = (ui.area(), ui.t.r.card.min(16.0));
            if sings {
                ui.p.fill(a, r, ui.t.accent);
            }
            ui.icon(Icon::Lyrics, a, 18.0, if sings { ui.t.on_accent } else { ui.t.text });
            ui.zone(a, r, Act::Lyrics, if sings { t("Ocultar la letra", "Hide the lyrics") } else { t("Mostrar la letra", "Show the lyrics") });
        });
        page.glide("lyrics");
    }
    if let Some(pinned) = (there && sings && cx.m.settings.lyrics.agreed).then_some(cx.m.settings.lyrics.pinned) {
        page.part(rect(page.w - 114.0, 10.0, 32.0, 32.0), ("pin", pinned), move |ui| {
            let (a, r) = (ui.area(), ui.t.r.card.min(16.0));
            if pinned {
                ui.p.fill(a, r, ui.t.accent);
            }
            ui.icon(Icon::Pin, a, 18.0, if pinned { ui.t.on_accent } else { ui.t.text });
            ui.zone(a, r, Act::LyricsPin, if pinned { t("Soltar la letra", "Unpin the lyrics") } else { t("Fijar la letra", "Pin the lyrics") });
        });
        page.glide("pin");
    }
    // The words of the song need the room more than its cover.
    let (side, play) = if sings { (88.0, 36.0) } else { (128.0, 44.0) };
    let card = rect(10.0, y, 328.0, side + 12.0);
    let (x, down) = (side + if sings { 18.0 } else { 20.0 }, if sings { 7.0 } else { 13.0 });
    let words = [rect(x, down, card.w - x - 12.0, 24.0), rect(x, down + 23.0, card.w - x - 12.0, 19.0)];
    let styles = [TextStyle::new(17.0, 600, cx.t().text), TextStyle::new(13.0, 400, cx.t().text.alpha(0.8))];
    let long = [cx.pass(&mut page, words[0].offset(card.x, card.y), &title, styles[0], true, None), cx.pass(&mut page, words[1].offset(card.x, card.y), &artist, styles[1], true, None)];
    page.part(card, which, move |ui| {
        let (a, r) = (ui.area(), ui.t.r);
        match &ground {
            Some(g) => {
                ui.p.image(g, a, r.card, 1.0);
                ui.p.fill(a, r.card, Color::BLACK.alpha(0.46));
                ui.p.stroke(a, r.card, 1.0, ui.t.card_line);
            }
            None => ui.card(a),
        }
    });
    page.glide("card");
    page.part(rect(card.x + 6.0, card.y + 6.0, side, side), which, move |ui| match &cover {
        Some(c) => ui.p.image(c, ui.area(), ui.t.r.inner, 1.0),
        None => no_cover(ui.p, ui.t, ui.area(), ui.t.r.inner),
    });
    page.glide("cover");
    for (i, (text, name)) in [(title, "song"), (artist, "artist")].into_iter().enumerate() {
        let depends = (text.clone(), long[i]);
        page.part(words[i].offset(card.x, card.y), depends, move |ui| {
            if !long[i] {
                ui.text(&text, ui.area(), styles[i]);
            }
        });
        page.glide(name);
    }
    page.part(rect(card.x + x - 6.0, card.bottom() - 8.0 - play, 96.0 + play, play), (playing, can_prev, can_next, there), move |ui| {
        let off = ui.t.text.alpha(0.35);
        let side = |on: bool| if on { ui.t.text } else { off };
        let top = (play - 36.0) / 2.0;
        let (before, after) = (rect(0.0, top, 36.0, 36.0), rect(48.0 + play, top, 36.0, 36.0));
        ui.icon(Icon::Previous, before, 18.0, side(can_prev));
        ui.icon(Icon::Next, after, 18.0, side(can_next));
        let play = rect(42.0, 0.0, play, play);
        // Round when it waits to be pressed, squarer while it plays.
        let q = if playing { ui.t.r.card } else { ui.t.r.round };
        ui.p.fill(play, q, if there { ui.t.accent } else { ui.t.fill });
        ui.icon(if playing { Icon::Pause } else { Icon::Play }, play, 18.0, if there { ui.t.on_accent } else { off });
        if can_prev {
            ui.zone(before, ui.t.r.card, Act::Previous, t("Anterior", "Previous"));
        }
        if there {
            ui.zone(play, q, Act::Play, t("Reproducir o pausar", "Play or pause"));
        }
        if can_next {
            ui.zone(after, ui.t.r.card, Act::Next, t("Siguiente", "Next"));
        }
    });
    page.glide("controls");
    // It has as many parts as the song has lines, so it is added last.
    let room = card.bottom() + 10.0;
    let mut y = if sings { lyrics::room(cx, &mut Page::new(page.w, 0.0), room) } else { card.bottom() };
    if let Some(track) = track.filter(|t| t.duration > 0.0) {
        let (at, len) = (lang::clock(m.position() as i64), lang::clock(track.duration as i64));
        let side = cx.wide(&len, 12.0, 400).max(28.0);
        let line = rect(16.0 + side + 8.0, y + 8.0, 316.0 - 2.0 * (side + 8.0), 24.0);
        let share = m.share();
        let x = (share * line.w).round();
        page.part(rect(16.0, line.y, side, 24.0), at.clone(), move |ui| ui.text(&at, ui.area(), TextStyle::new(12.0, 400, ui.t.dim)));
        page.glide("at");
        page.part(rect(line.right() + 8.0, line.y, side, 24.0), len.clone(), move |ui| ui.text(&len, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).right()));
        page.glide("length");
        let can = track.can_seek;
        page.part(line, (x as i32, can), move |ui| {
            let a = ui.area();
            if x + 7.0 < a.w {
                ui.p.fill(rect(x + 7.0, 10.5, a.w - x - 7.0, 3.0), 1.5, ui.t.text.alpha(0.22));
            }
            ui.p.fill(rect((x - 1.0).clamp(0.0, a.w - 4.0), 3.0, 4.0, 18.0), 2.0, ui.t.accent);
            if can {
                ui.drag(a, Act::Seek, t("Posición", "Position"));
            }
        });
        page.glide("line");
        page.live.push((line, Live::Flow { share: ((x - 2.0) / line.w).max(0.0), on: playing }));
        y = line.bottom();
    }
    let v = cx.m.controls.volume();
    // The way it sounds belongs to what is playing.
    page.part(rect(10.0, y + 10.0, 328.0, 40.0), (v * 100.0).round() as i32, move |ui| {
        ui.slider(ui.area(), Slider { icon: controls::volume_icon(v), art: None, label: t("Volumen", "Volume"), value: v, text: None }, Act::Volume);
        ui.quiet(rect(0.0, 0.0, 38.0, 40.0), Act::Mute, t("Silenciar", "Mute"));
    });
    page.glide("volume");
    if sings {
        lyrics::room(cx, &mut page, room);
    }
    page.h = y + 60.0;
    page
}
