//! Programs that work in the background: a sign on the bar, and all of them behind it.
use super::{badges, framed, title, Cx};
use crate::act::{Act, Panel, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{draw_badge, paint_art, Art, Page};
use smoothly_compose::TextStyle;
use smoothly_core::theme::{BAR, PANEL};
use smoothly_core::{rect, search};
use smoothly_platform::util;
use std::rc::Rc;

const COLUMNS: usize = 4;
const TILE: (f32, f32) = (82.0, 86.0);
/// Rows that are seen at once; the others are scrolled to.
const ROWS: f32 = 5.0;
/// What an icon says about itself is taken for a name up to this many letters.
const TIP: usize = 20;

pub fn island(cx: Cx) -> Page {
    if cx.m.controls.tray.is_empty() {
        return Page::new(0.0, BAR);
    }
    let mut page = framed(cx, BAR, Panel::Tray, t("En segundo plano", "In the background"));
    let icon = match (cx.away(), cx.open(Panel::Tray)) {
        (Icon::Up, true) => Icon::Down,
        (Icon::Down, true) => Icon::Up,
        (Icon::Left, true) => Icon::Right,
        (Icon::Right, true) => Icon::Left,
        (away, _) => away,
    };
    page.part(rect(14.0, 14.0, 20.0, 20.0), icon, move |ui| ui.icon(icon, ui.area(), 20.0, ui.t.text));
    // Just a dot: how much it is, is said behind it.
    badges::put(cx, &mut page, "", (24.0, 24.0), badges::behind(cx.m).then(String::new));
    page
}

/// "RazerAppEngine" is a file, "Razer App Engine" a name, and one that can be broken into lines.
fn spelled(file: &str) -> String {
    // What fits into a line stays as its makers write it.
    if file.chars().count() <= 12 {
        return file.into();
    }
    let mut out = String::new();
    let mut small = false;
    for c in file.chars() {
        if small && c.is_uppercase() {
            out.push(' ');
        }
        small = c.is_lowercase();
        out.push(c);
    }
    out
}
/// The name of the program. What an icon says about itself is often a whole sentence, so that is only for those without.
fn called(cx: Cx, i: usize) -> String {
    let (c, apps) = (&cx.m.controls, &cx.m.apps);
    // Explorer has several, and none of them is about files.
    let own = |p: &&String| !p.is_empty() && !p.to_lowercase().ends_with(r"\explorer.exe");
    let tip = c.tray[i].tip.lines().next().unwrap_or_default().trim();
    let Some(exe) = c.tray_of.get(i).filter(own) else { return tip.into() };
    let name = apps.short(apps.installed.iter().find(|a| a.target.eq_ignore_ascii_case(exe)).map_or(exe, |a| &a.id));
    let words = spelled(&name);
    // A name with a number in it is one of a file, whatever its length.
    let of_file = name.contains(|c: char| c.is_ascii_digit());
    if words == name && !of_file || !name.eq_ignore_ascii_case(&util::file_stem(exe)) {
        return name;
    }
    // Nobody has given it a name but the one of its file.
    if (1..=TIP).contains(&tip.chars().count()) {
        tip.into()
    } else {
        words
    }
}

pub fn panel(cx: Cx) -> Page {
    let c = &cx.m.controls;
    let mut page = Page::new(PANEL, 0.0);
    let y = title(&mut page, t("Segundo plano", "Background apps").into(), Some(Tab::Islands));
    if c.tray.is_empty() {
        let says = t("Ningún programa ha dejado un icono.", "No program has left an icon.");
        page.part(rect(16.0, y, PANEL - 32.0, 24.0), says, move |ui| ui.text(says, ui.area(), TextStyle::new(13.0, 400, ui.t.dim)));
        page.h = y + 38.0;
        return page;
    }
    let inner = c.tray.len().div_ceil(COLUMNS) as f32 * TILE.1;
    let seen = inner.min(ROWS * TILE.1);
    // By name, so each is where it was the last time.
    let mut all: Vec<(usize, String)> = (0..c.tray.len()).map(|i| (i, called(cx, i))).collect();
    all.sort_by_cached_key(|a| search::plain(&a.1));
    for (n, (i, name)) in all.into_iter().enumerate() {
        let news = badges::hidden(cx.m, i).and_then(|app| Some((badges::says(cx.m, app)?, cx.m.pictures.get(app))));
        // Some draw a number of their own into that icon. Then the plain one of the app is there instead.
        let art = news.as_ref().and_then(|n| n.1.clone()).or_else(|| c.tray_art.get(i).cloned().flatten());
        let at = rect(10.0 + (n % COLUMNS) as f32 * TILE.0, y + (n / COLUMNS) as f32 * TILE.1, TILE.0, TILE.1);
        // Two lines are enough for most. The others pass by when they are pointed at.
        let words = rect(4.0, 45.0, at.w - 8.0, 33.0);
        let two = cx.fonts.measure(&name, 12.0, 400, Some(words.w)).1 > cx.fonts.measure("X", 12.0, 400, None).1 * 2.0 + 0.5;
        let line = rect(at.x + words.x, at.y + words.y, words.w, 17.0);
        let passes = cx.pass_scrolled(&mut page, line, &name, TextStyle::new(12.0, 400, cx.t().text), two && cx.over(&Act::Tray(i)));
        let says = news.map(|n| (badges::wide(cx, &n.0), n.0));
        page.scrolled(at, (i, says.as_ref().map(|s| s.1.clone()), art.as_ref().map(|b| Rc::as_ptr(b) as usize), name.clone(), passes), move |ui| {
            let a = ui.area();
            let mark = rect(0.0, 14.0, a.w, 24.0);
            let middle = (mark.cx() + 1.0, mark.cy() - 1.0);
            match &art {
                Some(b) => {
                    let icon = Art::Image(b.clone());
                    badges::beside(ui.p, middle, says.as_ref().map(|s| (s.1.as_str(), s.0)), |p| paint_art(p, &icon, mark.center(24.0, 24.0), 0.0));
                }
                None => ui.icon(Icon::Apps, mark, 20.0, ui.t.dim),
            }
            if let Some((wide, words)) = &says {
                draw_badge(ui.p, ui.t, badges::corner(middle.0, middle.1), words, *wide);
            }
            if !passes {
                ui.text(&name, words, TextStyle::new(12.0, 400, ui.t.text).center().wrap());
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_files_are_spelled_out() {
        assert_eq!(["RazerAppEngine", "steam", "CurseForge", "PhoneExperienceHost"].map(spelled), ["Razer App Engine", "steam", "CurseForge", "Phone Experience Host"]);
    }
}
