//! Programs that work in the background: a sign on the bar, and all of them behind it.
use super::{framed, heading, Cx};
use crate::act::{Act, Panel};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Art, Page};
use smoothly_compose::TextStyle;
use smoothly_core::rect;
use smoothly_core::theme::{BAR, PANEL};
use std::rc::Rc;

const COLUMNS: usize = 4;
const TILE: (f32, f32) = (82.0, 86.0);
/// Rows that are seen at once; the others are scrolled to.
const ROWS: f32 = 5.0;

pub fn island(cx: Cx) -> Page {
    if cx.m.controls.tray.is_empty() {
        return Page::new(0.0, BAR);
    }
    let mut page = framed(cx, BAR, Panel::Tray, t("En segundo plano", "In the background"));
    let icon = if cx.open(Panel::Tray) { Icon::Down } else { Icon::Up };
    page.part(rect(14.0, 14.0, 20.0, 20.0), icon, move |ui| ui.icon(icon, ui.area(), 20.0, ui.t.text));
    page
}

/// The name of the program. What an icon says about itself is often a whole sentence, so that is only for those without.
fn called(cx: Cx, i: usize) -> String {
    let (c, apps) = (&cx.m.controls, &cx.m.apps);
    match c.tray_of.get(i).filter(|p| !p.is_empty()) {
        Some(exe) => apps.short(apps.installed.iter().find(|a| a.target.eq_ignore_ascii_case(exe)).map_or(exe, |a| &a.id)),
        None => c.tray[i].tip.lines().next().unwrap_or_default().trim().to_string(),
    }
}

pub fn panel(cx: Cx) -> Page {
    let c = &cx.m.controls;
    let mut page = Page::new(PANEL, 0.0);
    let y = heading(&mut page, 10.0, t("En segundo plano", "In the background"));
    if c.tray.is_empty() {
        let says = t("Ningún programa ha dejado un icono.", "No program has left an icon.");
        page.part(rect(16.0, y, PANEL - 32.0, 24.0), says, move |ui| ui.text(says, ui.area(), TextStyle::new(13.0, 400, ui.t.dim)));
        page.h = y + 38.0;
        return page;
    }
    let inner = c.tray.len().div_ceil(COLUMNS) as f32 * TILE.1;
    let seen = inner.min(ROWS * TILE.1);
    for i in 0..c.tray.len() {
        let art = c.tray_art.get(i).cloned().flatten();
        let name = called(cx, i);
        let at = rect(10.0 + (i % COLUMNS) as f32 * TILE.0, y + (i / COLUMNS) as f32 * TILE.1, TILE.0, TILE.1);
        page.scrolled(at, (art.as_ref().map(|b| Rc::as_ptr(b) as usize), name.clone()), move |ui| {
            let a = ui.area();
            let mark = rect(0.0, 14.0, a.w, 24.0);
            match &art {
                Some(b) => ui.art(&Art::Image(b.clone()), mark.center(24.0, 24.0), 0.0),
                None => ui.icon(Icon::Apps, mark, 20.0, ui.t.dim),
            }
            ui.text(&name, rect(4.0, 45.0, a.w - 8.0, 33.0), TextStyle::new(12.0, 400, ui.t.text).center().wrap());
            ui.zone(a.inset(1.0, 1.0), ui.t.r.card, Act::Tray(i), &name);
        });
    }
    page.scroll = Some((rect(10.0, y, PANEL - 20.0, seen), inner));
    let y = page.rule(y + seen - 4.0);
    let hint = t("Clic para abrir, clic derecho para su menú", "Click to open, right-click for its menu");
    page.part(rect(16.0, y - 3.0, PANEL - 32.0, 18.0), hint, move |ui| ui.text(hint, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).center()));
    page.h = y + 26.0;
    page
}
