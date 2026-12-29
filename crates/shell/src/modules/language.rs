//! What the keyboard types: two letters on the bar, and all there are to choose from behind them.
use super::parts::{Mark, Row};
use super::{framed, single, title, Cx};
use crate::act::{Act, Panel, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::Page;
use smoothly_compose::TextStyle;
use smoothly_core::rect;
use smoothly_core::theme::{BAR, PANEL};
use std::borrow::Cow;

const ROW: f32 = 46.0;

pub fn island(cx: Cx) -> Page {
    let k = &cx.m.keyboard;
    // As wide as the widest of them, so nothing moves when it changes.
    let all = k.layouts.iter().map(|l| l.short.as_str()).chain(k.sign).chain(["ES"]);
    let w = all.map(|s| cx.wide(s, 13.0, 600)).fold(0.0, f32::max) + 1.0;
    let name = t("Idioma del teclado", "Keyboard language");
    let mut page = if cx.upright() { framed(cx, BAR, Panel::Language, name) } else { single(cx, w, Panel::Language, name) };
    let says: Cow<str> = match (k.sign, k.layout()) {
        (Some(s), _) => s.into(),
        (None, Some(l)) => l.short.clone().into(),
        // Not known yet.
        (None, None) => "–".into(),
    };
    page.part(rect((page.w - w) / 2.0, 6.0, w, 36.0), says.to_string(), move |ui| ui.text(&says, ui.area(), TextStyle::new(13.0, 600, ui.t.text).center()));
    page
}

pub fn panel(cx: Cx) -> Page {
    let k = &cx.m.keyboard;
    let mut page = Page::new(PANEL, 0.0);
    let mut y = title(&mut page, t("Idioma del teclado", "Keyboard language").into(), Some(Tab::Islands));
    if k.refused {
        let says = t("Esa ventana no deja que nadie lo cambie", "That window lets nobody change it");
        page.part(rect(16.0, y - 4.0, PANEL - 32.0, 18.0), says, move |ui| ui.text(says, ui.area(), TextStyle::new(12.0, 400, ui.t.warn)));
        y += 22.0;
    }
    for l in &k.layouts {
        // The keys of a layout are named after its language.
        let mut name = l.name.clone();
        let detail = name.find(", ").map_or(String::new(), |n| name.split_off(n)[2..].to_string());
        if let Some(c) = name.chars().next().filter(|c| c.is_lowercase()) {
            name.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
        }
        let row = Row { mark: Mark::Word(l.short.clone()), name, detail, on: l.id == k.id, act: Some(Act::Layout(l.id)), aside: None };
        row.lay(cx, &mut page, rect(10.0, y, PANEL - 20.0, ROW - 2.0), false);
        y += ROW;
    }
    y = page.rule(y - 6.0) - 6.0;
    let more = Row {
        mark: Mark::Icon(Icon::Gear),
        name: t("Idiomas y teclados de Windows", "Languages and keyboards of Windows").into(),
        detail: String::new(),
        on: false,
        act: Some(Act::Open("ms-settings:regionlanguage".into())),
        aside: None,
    };
    more.lay(cx, &mut page, rect(10.0, y, PANEL - 20.0, 40.0), false);
    page.h = y + 50.0;
    page
}
