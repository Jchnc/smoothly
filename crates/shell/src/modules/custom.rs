//! The island that shows what the user's own file or program says. Without that there is none.
use super::Cx;
use crate::act::Act;
use crate::ui::Page;
use smoothly_compose::TextStyle;
use smoothly_core::rect;
use smoothly_core::theme::{BAR, BUTTON, ISLAND_PAD};

pub fn island(cx: Cx) -> Page {
    let Some(c) = &cx.m.custom else { return Page::new(0.0, BAR) };
    let two = !c.detail.is_empty();
    let left = if c.value.is_some() { 35.0 } else { 14.0 };
    let words = cx.wide(&c.text, 13.0, 500).max(if two { cx.wide(&c.detail, 11.0, 400) } else { 0.0 });
    let w = left + words + 14.0 + 2.0 * ISLAND_PAD;
    let mut page = Page::new(w, BAR);
    let key = (&c.text, &c.detail, c.value.map(|v| (v * 24.0).round() as i32), c.hot);
    page.part(rect(ISLAND_PAD, ISLAND_PAD, w - 2.0 * ISLAND_PAD, BUTTON), key, move |ui| {
        let (a, t) = (ui.area(), ui.t);
        let col = if c.hot { t.accent } else { t.light };
        if let Some(v) = c.value {
            let well = rect(14.0, 6.0, 12.0, 24.0);
            let full = (v * 24.0).round();
            ui.p.fill(well, t.r.upto(4.0), t.fill);
            ui.p.round_clip(well, t.r.upto(4.0), |p| p.fill(rect(well.x, well.bottom() - full, well.w, full), 0.0, col));
        }
        let ink = if c.hot { t.accent } else { t.text };
        if two {
            ui.text(&c.text, rect(left, 3.0, words + 1.0, 16.0), TextStyle::new(13.0, 500, ink));
            ui.text(&c.detail, rect(left, 19.0, words + 1.0, 13.0), TextStyle::new(11.0, 400, t.dim));
        } else {
            ui.text(&c.text, rect(left, 0.0, words + 1.0, a.h), TextStyle::new(13.0, 500, ink));
        }
        if !c.open.is_empty() {
            ui.zone(a, t.r.button, Act::Open(c.open.clone()), &c.text);
        }
    });
    page
}
