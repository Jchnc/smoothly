//! What is playing.
use super::{controls, Cx};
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
    /// The colour of the cover, as light.
    pub tone: Option<Color>,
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
                self.tone = tone(&small);
                small.blur(5);
                self.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), Bitmap::new(small.w, small.h, small.bgra)));
            }
            None => (self.cover, self.tone) = (None, None),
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

/// The colour that a picture is remembered by, bright enough to be light. Not there: it has none.
fn tone(p: &Pixels) -> Option<Color> {
    // By hue, so two colours do not make a brown one.
    let mut hues = [(0.0f32, [0.0f32; 3]); 12];
    for c in p.bgra.as_chunks::<4>().0 {
        let [b, g, r] = [c[0], c[1], c[2]].map(|v| v as f32 / 255.0);
        let (h, s, l) = Color { r, g, b, a: 1.0 }.hsl();
        let weight = s * (1.0 - (2.0 * l - 1.0).abs());
        let at = &mut hues[(h / 30.0) as usize % 12];
        at.0 += weight;
        [r, g, b].into_iter().zip(&mut at.1).for_each(|(v, sum)| *sum += v * weight);
    }
    let (weight, sum) = hues.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    if weight < p.bgra.len() as f32 / 4.0 * 0.02 {
        return None;
    }
    let [r, g, b] = sum.map(|v| v / weight);
    let (h, s, l) = Color { r, g, b, a: 1.0 }.hsl();
    Some(Color::from_hsl(h, s.max(0.55), l.clamp(0.55, 0.72)))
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
    let card = rect(10.0, y, 328.0, 140.0);
    let words = [rect(148.0, 13.0, 168.0, 24.0), rect(148.0, 37.0, 168.0, 19.0)];
    let styles = [TextStyle::new(17.0, 600, cx.t().text), TextStyle::new(13.0, 400, cx.t().text.alpha(0.8))];
    let long = [cx.pass(&mut page, words[0].offset(card.x, card.y), &title, styles[0], true, None), cx.pass(&mut page, words[1].offset(card.x, card.y), &artist, styles[1], true, None)];
    page.part(card, (which, title.clone(), artist.clone(), long), move |ui| {
        let (a, r) = (ui.area(), ui.t.r);
        match &ground {
            Some(g) => {
                ui.p.image(g, a, r.card, 1.0);
                ui.p.fill(a, r.card, Color::BLACK.alpha(0.46));
                ui.p.stroke(a, r.card, 1.0, ui.t.card_line);
            }
            None => ui.card(a),
        }
        let pic = rect(6.0, 6.0, 128.0, 128.0);
        match &cover {
            Some(c) => ui.p.image(c, pic, r.inner, 1.0),
            None => no_cover(ui.p, ui.t, pic, r.inner),
        }
        for (i, text) in [&title, &artist].into_iter().enumerate().filter(|(i, _)| !long[*i]) {
            ui.text(text, words[i], styles[i]);
        }
    });
    page.part(rect(card.x + 142.0, card.y + 88.0, 140.0, 44.0), (playing, can_prev, can_next, there), move |ui| {
        let off = ui.t.text.alpha(0.35);
        let side = |on: bool| if on { ui.t.text } else { off };
        ui.icon(Icon::Previous, rect(0.0, 4.0, 36.0, 36.0), 18.0, side(can_prev));
        ui.icon(Icon::Next, rect(92.0, 4.0, 36.0, 36.0), 18.0, side(can_next));
        let play = rect(42.0, 0.0, 44.0, 44.0);
        // Round when it waits to be pressed, squarer while it plays.
        let q = if playing { ui.t.r.card } else { ui.t.r.round };
        ui.p.fill(play, q, if there { ui.t.accent } else { ui.t.fill });
        ui.icon(if playing { Icon::Pause } else { Icon::Play }, play, 18.0, if there { ui.t.on_accent } else { off });
        if can_prev {
            ui.zone(rect(0.0, 4.0, 36.0, 36.0), ui.t.r.card, Act::Previous, t("Anterior", "Previous"));
        }
        if there {
            ui.zone(play, q, Act::Play, t("Reproducir o pausar", "Play or pause"));
        }
        if can_next {
            ui.zone(rect(92.0, 4.0, 36.0, 36.0), ui.t.r.card, Act::Next, t("Siguiente", "Next"));
        }
    });
    let mut y = card.bottom();
    if let Some(track) = track.filter(|t| t.duration > 0.0) {
        let (at, len) = (lang::clock(m.position() as i64), lang::clock(track.duration as i64));
        let side = cx.wide(&len, 12.0, 400).max(28.0);
        let line = rect(16.0 + side + 8.0, y + 8.0, 316.0 - 2.0 * (side + 8.0), 24.0);
        let share = m.share();
        let x = (share * line.w).round();
        page.part(rect(16.0, line.y, side, 24.0), at.clone(), move |ui| ui.text(&at, ui.area(), TextStyle::new(12.0, 400, ui.t.dim)));
        page.part(rect(line.right() + 8.0, line.y, side, 24.0), len.clone(), move |ui| ui.text(&len, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).right()));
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
        page.live.push((line, Live::Flow { share: ((x - 2.0) / line.w).max(0.0), on: playing }));
        y = line.bottom();
    }
    let v = cx.m.controls.volume();
    // The way it sounds belongs to what is playing.
    page.part(rect(10.0, y + 10.0, 328.0, 40.0), (v * 100.0).round() as i32, move |ui| {
        ui.slider(ui.area(), Slider { icon: controls::volume_icon(v), art: None, label: t("Volumen", "Volume"), value: v, text: None }, Act::Volume);
        ui.quiet(rect(0.0, 0.0, 38.0, 40.0), Act::Mute, t("Silenciar", "Mute"));
    });
    page.h = y + 60.0;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_cover_is_remembered_by_its_strongest_colour() {
        let paint = |all: &[[u8; 4]]| Pixels { w: all.len() as u32, h: 1, bgra: all.concat() };
        // Much grey, some red, a little blue.
        let t = tone(&paint(&[[90, 90, 90, 255], [90, 90, 90, 255], [20, 20, 200, 255], [20, 20, 200, 255], [200, 20, 20, 255]])).unwrap();
        assert!(t.r > 0.7 && t.b < 0.6 && t.g < 0.6);
        assert_eq!(tone(&paint(&[[128, 128, 128, 255], [10, 10, 10, 255]])), None);
    }
}
