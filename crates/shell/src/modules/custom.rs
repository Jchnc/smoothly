//! The island that shows what the user's own file or program says. Without that there is none.
use super::Cx;
use crate::act::Act;
use crate::ui::{Live, Page};
use smoothly_compose::TextStyle;
use smoothly_core::custom::Custom;
use smoothly_core::rect;
use smoothly_core::theme::{BAR, BUTTON, ISLAND_PAD};

/// What it says, as far as there is room for that, above its line. The rest comes out when it is pointed at.
fn column<'a>(cx: Cx<'a>, c: &'a Custom) -> Page<'a> {
    let h = if c.value.is_some() { 56.0 } else { BAR };
    let mut page = Page::new(BAR, h);
    let ink = if c.hot { cx.t().warn } else { cx.t().text };
    let style = TextStyle::new(12.0, 600, ink);
    let words = rect(ISLAND_PAD, 14.0, BUTTON, 20.0);
    let passes = cx.pass(&mut page, words, &c.text, style, true, Some(2));
    page.part(rect(ISLAND_PAD, ISLAND_PAD, BUTTON, h - 2.0 * ISLAND_PAD), (&c.text, passes, c.hot), move |ui| {
        if !passes {
            ui.text(&c.text, words.offset(-ISLAND_PAD, -ISLAND_PAD), style.center());
        }
        if !c.open.is_empty() {
            ui.zone(ui.area(), ui.t.r.button, Act::Open(c.open.clone()), &c.text);
        }
    });
    if let Some(v) = c.value {
        page.live.push((rect(11.0, 36.0, 26.0, 4.0), Live::Meter { share: v, hot: c.hot }));
    }
    page
}
/// All of what it says.
pub fn tongue(cx: Cx) -> Option<Page> {
    let c = cx.m.custom.as_ref()?;
    let (left, right) = super::beside(cx);
    let two = !c.detail.is_empty();
    let words = cx.wide(&c.text, 13.0, 500).max(if two { cx.wide(&c.detail, 12.0, 400) } else { 0.0 }) + 1.0;
    let h = if c.value.is_some() { 56.0 } else { BAR };
    let mut page = Page::new(left + words.min(300.0) + right, h);
    page.part(rect(left, 0.0, page.w - left - right, h), (&c.text, &c.detail, c.hot), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        let ink = if c.hot { th.warn } else { th.text };
        if two {
            ui.text(&c.text, rect(0.0, a.cy() - 17.0, a.w, 18.0), TextStyle::new(13.0, 500, ink));
            ui.text(&c.detail, rect(0.0, a.cy() + 1.0, a.w, 16.0), TextStyle::new(12.0, 400, th.dim));
        } else {
            ui.text(&c.text, a, TextStyle::new(13.0, 500, ink));
        }
    });
    Some(page)
}

pub fn island(cx: Cx) -> Page {
    let Some(c) = &cx.m.custom else { return Page::new(0.0, BAR) };
    if cx.upright() {
        return column(cx, c);
    }
    let two = !c.detail.is_empty();
    let left = if c.value.is_some() { 35.0 } else { 14.0 };
    let words = cx.wide(&c.text, 13.0, 500).max(if two { cx.wide(&c.detail, 11.0, 400) } else { 0.0 });
    let w = left + words + 14.0 + 2.0 * ISLAND_PAD;
    let mut page = Page::new(w, BAR);
    let key = (&c.text, &c.detail, c.value.map(|v| (v * 24.0).round() as i32), c.hot);
    page.part(rect(ISLAND_PAD, ISLAND_PAD, w - 2.0 * ISLAND_PAD, BUTTON), key, move |ui| {
        let (a, t) = (ui.area(), ui.t);
        let col = if c.hot { t.warn } else { t.accent };
        if let Some(v) = c.value {
            let well = rect(14.0, 6.0, 12.0, 24.0);
            let full = (v * 24.0).round();
            ui.p.fill(well, t.r.upto(4.0), t.fill);
            ui.p.round_clip(well, t.r.upto(4.0), |p| p.fill(rect(well.x, well.bottom() - full, well.w, full), 0.0, col));
        }
        let ink = if c.hot { t.warn } else { t.text };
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
