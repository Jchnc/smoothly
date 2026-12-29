//! What is done with the screen: pictures and films of it, its words, colours and sizes. And keeping it on.
use super::{framed, heading, title, Cx, Model};
use crate::act::{Act, Panel, Shot, Tab};
use crate::icon::Icon;
use crate::lang::{self, t};
use crate::snip::{self, RED};
use crate::ui::{Live, Page, Ui};
use smoothly_compose::{Bitmap, TextStyle};
use smoothly_core::color::{rgb, Color};
use smoothly_core::settings::Tool;
use smoothly_core::theme::{BAR, BUTTON, ISLAND_PAD, PANEL};
use smoothly_core::{rect, Rect};
use smoothly_platform::read::Code;
use std::path::PathBuf;
use std::rc::Rc;

/// Kept from going to sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Awake {
    /// For how long it was asked. Not there: until it is let.
    pub minutes: Option<u32>,
    /// On the clock of the timer.
    pub until: Option<i64>,
}
/// The last picture or film.
pub struct Last {
    pub file: Option<PathBuf>,
    /// Not there: it is a film.
    pub small: Option<Rc<Bitmap>>,
}
#[derive(Default)]
pub struct Tools {
    pub awake: Option<Awake>,
    /// Of what a picture is taken.
    pub shot: Shot,
    /// The one that has unfolded.
    pub open: Option<Tool>,
    pub last: Option<Last>,
    pub color: Option<u32>,
    pub text: Option<String>,
    /// The code that was read or made, and what it says.
    pub code: Option<(Code, String)>,
    /// Since when a film is being made.
    pub film: Option<i64>,
}
impl Tools {
    /// Whether it stays awake for that long.
    pub fn lasts(&self, minutes: Option<u32>) -> bool {
        self.awake.is_some_and(|a| a.minutes == minutes)
    }
    pub fn wake(&mut self, minutes: Option<u32>, now: i64) {
        self.awake = (!self.lasts(minutes)).then_some(Awake { minutes, until: minutes.map(|m| now + m as i64 * 60_000) });
    }
    /// Whether the time for that is over. Said once.
    pub fn over(&mut self, now: i64) -> bool {
        let over = self.awake.and_then(|a| a.until).is_some_and(|u| now >= u);
        if over {
            self.awake = None;
        }
        over
    }
}
fn filmed(m: &Model) -> Option<String> {
    m.tools.film.map(|since| lang::clock((m.media.now - since) / 1000))
}
/// How much longer it stays awake.
fn left(m: &Model) -> Option<String> {
    let ms = m.tools.awake?.until? - m.media.now;
    Some(lang::span(((ms + 59_999) / 60_000).max(1) * 60))
}
/// The letter that calls it, together with Win and Shift.
pub fn letter(of: Tool) -> char {
    match of {
        Tool::Capture => 'S',
        Tool::Record => 'R',
        Tool::Text => 'T',
        Tool::Color => 'C',
        Tool::Measure => 'D',
        Tool::Zoom => 'Z',
        Tool::Code => 'Q',
        Tool::Awake => 'A',
    }
}

fn dot(ui: &Ui, x: f32) {
    let a = ui.area();
    ui.p.fill(rect(x, a.cy() - 4.5, 9.0, 9.0), ui.t.r.pill(4.5), RED);
}

/// The same from top to bottom, with what they say below the signs.
fn upright(cx: Cx) -> Page {
    let m = cx.m;
    let name = t("Herramientas", "Tools");
    let small = |y: f32| rect(3.0, y, BAR - 6.0, 15.0);
    if let Some(time) = filmed(m) {
        let mut page = Page::new(BAR, 2.0 * ISLAND_PAD + 2.0 * BUTTON);
        let open = cx.open(Panel::Tools);
        page.part(rect(ISLAND_PAD, ISLAND_PAD, BUTTON, BUTTON), (open, "film"), move |ui| {
            let a = ui.area();
            if open {
                ui.p.fill(a, ui.t.r.button, ui.t.open);
            }
            ui.p.fill(rect(a.cx() - 4.5, 6.0, 9.0, 9.0), ui.t.r.pill(4.5), RED);
            ui.zone(a, ui.t.r.button, Act::Toggle(Panel::Tools), name);
        });
        page.part(small(ISLAND_PAD + 17.0), time.clone(), move |ui| ui.text(&time, ui.area(), TextStyle::new(11.0, 600, ui.t.text).center()));
        page.part(rect(ISLAND_PAD, ISLAND_PAD + BUTTON, BUTTON, BUTTON), "stop", |ui| {
            let a = ui.area();
            ui.p.fill(a.center(11.0, 11.0), ui.t.r.upto(3.0), ui.t.text);
            ui.zone(a, ui.t.r.button, Act::Tool(Tool::Record), t("Detener", "Stop"));
        });
        return page;
    }
    let time = left(m);
    let more = if time.is_some() { 15.0 } else { 0.0 };
    let pins = if m.settings.tools.wide { m.settings.tools.pinned.clone() } else { vec![] };
    let mut page = framed(cx, BAR + more, Panel::Tools, name);
    page.h += pins.len() as f32 * BUTTON;
    let awake = m.tools.awake.is_some();
    let icon = if awake { Icon::Cup } else { Icon::Tools };
    page.part(rect(ISLAND_PAD, ISLAND_PAD, BUTTON, BUTTON), (icon, awake), move |ui| ui.icon(icon, ui.area(), 20.0, if awake { ui.t.accent } else { ui.t.text }));
    if let Some(s) = time {
        page.part(small(ISLAND_PAD + 31.0), s.clone(), move |ui| ui.text(&s, ui.area(), TextStyle::new(11.0, 500, ui.t.text).center()));
    }
    for (i, pin) in pins.into_iter().enumerate() {
        let (icon, name) = super::options::tool(pin);
        let lit = pin == Tool::Awake && awake;
        page.part(rect(ISLAND_PAD, ISLAND_PAD + more + (i + 1) as f32 * BUTTON, BUTTON, BUTTON), (icon, lit), move |ui| {
            ui.icon(icon, ui.area(), 19.0, if lit { ui.t.accent } else { ui.t.text });
            ui.zone(ui.area(), ui.t.r.button, Act::Tool(pin), name);
        });
    }
    page
}

pub fn island(cx: Cx) -> Page {
    let m = cx.m;
    let open = cx.open(Panel::Tools);
    let name = t("Herramientas", "Tools");
    if cx.upright() {
        return upright(cx);
    }
    if let Some(time) = filmed(m) {
        // As wide as the time will be, so it does not tremble.
        let words = cx.wide(&time.replace(|c: char| c.is_ascii_digit(), "0"), 13.0, 600) + 2.0;
        let first = 11.0 + 9.0 + 8.0 + words + 10.0;
        let mut page = Page::new(2.0 * ISLAND_PAD + first + BUTTON, BAR);
        page.part(rect(ISLAND_PAD, ISLAND_PAD, first, BUTTON), (open, "film"), move |ui| {
            let a = ui.area();
            if open {
                ui.p.fill(a, ui.t.r.button, ui.t.open);
            }
            dot(ui, 11.0);
            ui.zone(a, ui.t.r.button, Act::Toggle(Panel::Tools), name);
        });
        page.part(rect(ISLAND_PAD + 28.0, ISLAND_PAD, words, BUTTON), time.clone(), move |ui| ui.text(&time, ui.area(), TextStyle::new(13.0, 600, ui.t.text)));
        page.part(rect(ISLAND_PAD + first, ISLAND_PAD, BUTTON, BUTTON), "stop", |ui| {
            let a = ui.area();
            ui.p.fill(a.center(11.0, 11.0), ui.t.r.upto(3.0), ui.t.text);
            ui.zone(a, ui.t.r.button, Act::Tool(Tool::Record), t("Detener", "Stop"));
        });
        return page;
    }
    let first = Rect { w: BUTTON, ..super::button(BAR) };
    let time = left(m);
    let words = time.as_ref().map_or(0.0, |s| cx.wide(s, 13.0, 500) + 11.0);
    let pins = if m.settings.tools.wide { m.settings.tools.pinned.clone() } else { vec![] };
    // The first button is as wide as what it says.
    let mut page = framed(cx, BAR + words, Panel::Tools, name);
    page.w += pins.len() as f32 * BUTTON;
    let awake = m.tools.awake.is_some();
    let icon = if awake { Icon::Cup } else { Icon::Tools };
    page.part(first, (icon, awake), move |ui| {
        let col = if awake { ui.t.accent } else { ui.t.text };
        ui.icon(icon, ui.area(), 20.0, col);
    });
    if let Some(s) = time {
        page.part(rect(first.right() - 2.0, first.y, words, BUTTON), s.clone(), move |ui| ui.text(&s, ui.area(), TextStyle::new(13.0, 500, ui.t.text)));
    }
    for (i, pin) in pins.into_iter().enumerate() {
        let (icon, name) = super::options::tool(pin);
        let lit = pin == Tool::Awake && awake;
        page.part(rect(first.right() + words + i as f32 * BUTTON, first.y, BUTTON, BUTTON), (icon, lit), move |ui| {
            let col = if lit { ui.t.accent } else { ui.t.text };
            ui.icon(icon, ui.area(), 19.0, col);
            ui.zone(ui.area(), ui.t.r.button, Act::Tool(pin), name);
        });
    }
    page
}

/// Within the edge of a card, and between what lies in it.
const PAD: f32 = 6.0;
const WIDE: f32 = PANEL - 20.0;
/// One of `n` side by side in so much room.
fn column(i: usize, n: usize, x: f32, w: f32) -> (f32, f32) {
    let each = (w - PAD * (n as f32 - 1.0)) / n as f32;
    (x + i as f32 * (each + PAD), each)
}
/// A button in a card.
fn button<'a>(page: &mut Page<'a>, at: Rect, label: String, lit: bool, red: bool, act: Act) {
    page.part(at, (label.clone(), lit, red), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        let r = th.r.inner.min(a.h / 2.0);
        ui.p.fill(a, r, if lit { th.accent } else { th.fill });
        let style = if lit { TextStyle::new(13.0, 600, th.on_accent) } else { TextStyle::new(13.0, 500, th.text) };
        if red {
            let w = ui.p.measure(&label, 13.0, 500).ceil() + 1.0;
            let x = (a.w - w - 17.0) / 2.0;
            dot(ui, x);
            ui.text(&label, rect(x + 17.0, 0.0, w, a.h), style);
        } else {
            ui.text(&label, a.inset(6.0, 0.0), style.center());
        }
        ui.zone(a, r, act.clone(), &label);
    });
}

pub fn panel(cx: Cx) -> Page {
    let m = cx.m;
    let tools = &m.tools;
    let mut page = Page::new(PANEL, 0.0);
    let mut y = title(&mut page, t("Herramientas", "Tools").into(), Some(Tab::Effects));

    // Pictures and films.
    page.ground(rect(10.0, y, WIDE, 112.0), "shots", |ui| ui.card(ui.area()));
    let (x, w) = (10.0 + PAD, WIDE - 2.0 * PAD);
    let well = rect(x, y + PAD, w, 58.0);
    for (i, shot) in [Shot::Area, Shot::Window, Shot::Screen].into_iter().enumerate() {
        let (icon, name) = match shot {
            Shot::Area => (Icon::Area, t("Zona", "Area")),
            Shot::Window => (Icon::Window, t("Ventana", "Window")),
            Shot::Screen => (Icon::Desktop, t("Pantalla", "Screen")),
        };
        let on = tools.shot == shot;
        let (x, w) = column(i, 3, x, w);
        let at = rect(x, well.y, w, well.h);
        if on {
            page.live.push((at, Live::Thumb { well, radius: cx.t().r.inner, soft: true }));
        }
        page.part(at, (icon, on), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            let col = if on { th.accent } else { th.text };
            ui.icon(icon, rect(0.0, 9.0, a.w, 22.0), 20.0, col);
            ui.text(name, rect(0.0, 34.0, a.w, 17.0), TextStyle::new(12.0, 500, th.text).center());
            ui.zone(a, th.r.inner, Act::Shot(shot), name);
        });
    }
    let (left_, each) = column(0, 2, x, w);
    let row = y + 2.0 * PAD + 58.0;
    button(&mut page, rect(left_, row, each, BUTTON), t("Capturar", "Capture").into(), true, false, Act::Tool(Tool::Capture));
    let film = filmed(m).map_or_else(|| t("Grabar", "Record").to_string(), |time| t(format!("Detener {time}"), format!("Stop {time}")));
    button(&mut page, rect(column(1, 2, x, w).0, row, each, BUTTON), film, false, true, Act::Tool(Tool::Record));
    y += 112.0 + PAD;

    let keys = m.settings.tools.keys;
    for (i, which) in [Tool::Text, Tool::Color, Tool::Measure, Tool::Zoom, Tool::Code, Tool::Awake].into_iter().enumerate() {
        let (icon, name) = super::options::tool(which);
        let (x, w) = column(i % 3, 3, 10.0, WIDE);
        let at = rect(x, y + (i / 3) as f32 * (70.0 + PAD), w, 70.0);
        let (lit, open) = (which == Tool::Awake && tools.awake.is_some(), tools.open == Some(which));
        page.part(at, (which, lit, open, keys), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            let ink = if lit { th.on_accent } else { th.text };
            match lit {
                true => ui.p.fill(a, th.r.card, th.accent),
                false => ui.card(a),
            }
            if open && !lit {
                ui.p.fill(a, th.r.card, th.open);
            }
            ui.icon(icon, rect(0.0, 13.0, a.w, 24.0), 21.0, ink);
            ui.text(name, rect(4.0, 43.0, a.w - 8.0, 17.0), TextStyle::new(12.0, 500, ink).center());
            if keys {
                ui.text(&letter(which).to_string(), rect(a.w - 24.0, 7.0, 14.0, 14.0), TextStyle::new(11.0, 500, if lit { ink.alpha(0.6) } else { th.faint }).right());
            }
            ui.zone(a, th.r.card, Act::Tool(which), name);
        });
    }
    y += 2.0 * 70.0 + PAD;
    match tools.open {
        Some(Tool::Awake) => {
            y += PAD;
            page.ground(rect(10.0, y, WIDE, BUTTON + 2.0 * PAD), "spans", |ui| ui.card(ui.area()));
            let all = [(t("30 min", "30 min"), Some(30)), (t("1 hora", "1 hour"), Some(60)), (t("Sin límite", "No limit"), None)];
            for (i, (name, minutes)) in all.into_iter().enumerate() {
                let (x, w) = column(i, 3, x, w);
                button(&mut page, rect(x, y + PAD, w, BUTTON), name.into(), tools.lasts(minutes), false, Act::Awake(minutes));
            }
            y += BUTTON + 2.0 * PAD;
        }
        Some(Tool::Code) => y = codes(cx, &mut page, y + PAD),
        _ => {}
    }
    y = recent(cx, &mut page, y);
    page.h = y + 10.0;
    page
}

/// Reading a code, making one, and the one there is.
fn codes<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    const CODE: f32 = 116.0;
    let code = &cx.m.tools.code;
    let h = BUTTON + 2.0 * PAD + if code.is_some() { CODE + PAD } else { 0.0 };
    page.ground(rect(10.0, y, WIDE, h), h as i32, |ui| ui.card(ui.area()));
    let (x, w) = (10.0 + PAD, WIDE - 2.0 * PAD);
    let (a, each) = column(0, 2, x, w);
    button(page, rect(a, y + PAD, each, BUTTON), t("Leer en pantalla", "Read on screen").into(), false, false, Act::ReadCode);
    button(page, rect(column(1, 2, x, w).0, y + PAD, each, BUTTON), t("Crear con lo copiado", "Make from copied").into(), false, false, Act::MakeCode);
    if let Some((code, says)) = code {
        let top = y + 2.0 * PAD + BUTTON;
        let made = code.clone();
        page.part(rect(x, top, CODE, CODE), code, move |ui| {
            let a = ui.area();
            ui.p.fill(a, ui.t.r.inner, Color::WHITE);
            // The white around it belongs to it.
            let (cell, n) = ((CODE - 16.0) / made.size as f32, made.size);
            let from = |i: usize| ((8.0 + i as f32 * cell) * 4.0).round() / 4.0;
            for (i, _) in made.dark.iter().enumerate().filter(|c| *c.1) {
                let (cx, cy) = (i % n, i / n);
                ui.p.fill(rect(from(cx), from(cy), from(cx + 1) - from(cx), from(cy + 1) - from(cy)), 0.0, Color::BLACK);
            }
        });
        let rest = rect(x + CODE + 12.0, top, w - CODE - 12.0, CODE);
        let link = is_link(says);
        let text = says.clone();
        page.part(Rect { h: CODE - BUTTON - PAD, ..rest }, says, move |ui| ui.text(&text, rect(0.0, 4.0, ui.area().w - 4.0, 66.0), TextStyle::new(12.0, 400, ui.t.dim).wrap()));
        let (name, act) = if link { (t("Abrir enlace", "Open the link"), Act::Open(says.clone())) } else { (t("Copiar", "Copy"), Act::Recent(Tool::Code)) };
        button(page, rect(rest.x, rest.bottom() - BUTTON, rest.w, BUTTON), name.into(), link, false, act);
    }
    y + h
}
/// Only what a browser opens. A code can say anything, and nobody sees what before.
pub fn is_link(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    (l.starts_with("https://") || l.starts_with("http://")) && !s.contains(char::is_whitespace)
}

/// What was done last, to have it again.
fn recent<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    const H: f32 = 58.0;
    let tools = &cx.m.tools;
    let n = [tools.last.is_some(), tools.color.is_some(), tools.text.is_some()].into_iter().filter(|x| *x).count();
    if n == 0 {
        return y;
    }
    let y = heading(page, y + 10.0, t("Recientes", "Recent"));
    let mut at = (0..n).map(|i| {
        let (x, w) = column(i, n.max(3), 10.0, WIDE);
        rect(x, y, w, H)
    });
    if let (Some(last), true) = (&tools.last, true) {
        let small = last.small.clone();
        let there = last.file.is_some();
        let key = small.as_ref().map(|s| Rc::as_ptr(s) as usize);
        page.part(at.next().unwrap_or_default(), (key, there), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            let Some(p) = &small else {
                ui.card(a);
                ui.icon(Icon::Film, a, 22.0, th.text);
                return ui.zone(a, th.r.card, Act::Recent(Tool::Record), t("Abrir la grabación", "Open the film"));
            };
            ui.p.image(p, a, th.r.card, 1.0);
            ui.p.stroke(a, th.r.card, 1.0, Color::WHITE.alpha(0.12));
            ui.zone(a, th.r.card, Act::Recent(Tool::Capture), t("Abrir la captura", "Open the capture"));
            let b = rect(a.w - 34.0, a.h - 34.0, 28.0, 28.0);
            let r = th.r.within(th.r.card, 6.0).min(14.0);
            ui.p.fill(b, r, th.solid.alpha(0.86));
            ui.icon(Icon::Brush, b, 16.0, th.text);
            ui.zone(b, r, Act::Draw, t("Dibujar encima", "Draw on it"));
        });
    }
    if let Some(c) = tools.color {
        page.part(at.next().unwrap_or_default(), c, move |ui| {
            let (a, col) = (ui.area(), rgb(c));
            let dark = rgb(0x14110a);
            let ink = if col.contrast(dark) >= col.contrast(Color::WHITE) { dark } else { Color::WHITE };
            ui.p.fill(a, ui.t.r.card, col);
            ui.p.stroke(a, ui.t.r.card, 1.0, Color::WHITE.alpha(0.12));
            ui.text(&snip::hex(c), a, TextStyle::new(13.0, 600, ink).center());
            ui.zone(a, ui.t.r.card, Act::Recent(Tool::Color), t("Copiar el color", "Copy the colour"));
        });
    }
    if let Some(s) = &tools.text {
        let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
        page.part(at.next().unwrap_or_default(), line.clone(), move |ui| {
            let a = ui.area();
            ui.card(a);
            ui.text(&line, rect(10.0, 11.0, a.w - 20.0, 36.0), TextStyle::new(12.0, 400, ui.t.dim).wrap());
            ui.zone(a, ui.t.r.card, Act::Recent(Tool::Text), t("Copiar el texto", "Copy the text"));
        });
    }
    y + H
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staying_awake_ends_by_itself_or_by_asking_again() {
        let mut t = Tools::default();
        t.wake(Some(30), 0);
        assert!(t.lasts(Some(30)) && !t.over(30 * 60_000 - 1));
        assert!(t.over(30 * 60_000) && !t.over(30 * 60_000));
        t.wake(None, 0);
        assert!(t.lasts(None) && !t.over(i64::MAX));
        t.wake(Some(60), 0);
        t.wake(Some(60), 5);
        assert_eq!(t.awake, None);
    }
    #[test]
    fn only_addresses_of_the_web_are_opened() {
        assert!(is_link("https://example.com/a") && is_link("HTTP://example.com"));
        assert!(!is_link("file:///c:/x.exe") && !is_link("https://a b") && !is_link("calc.exe"));
    }
    #[test]
    fn every_tool_has_a_letter_of_its_own() {
        let mut all: Vec<char> = Tool::ALL.map(letter).to_vec();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), Tool::ALL.len());
    }
}
