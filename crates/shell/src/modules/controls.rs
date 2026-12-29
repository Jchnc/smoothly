//! Sound, screens, switches and what runs in the background.
use super::{single, Cx};
use crate::act::{Act, Fold, Panel, Switch, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Art, Page, Slider};
use smoothly_compose::{Bitmap, TextStyle};
use smoothly_core::color::Color;
use smoothly_core::theme::PANEL;
use smoothly_core::{rect, Rect};
use smoothly_platform::audio::{Session, Sound};
use smoothly_platform::net::Net;
use smoothly_platform::tray;
use std::rc::Rc;

/// One screen, as Windows has them arranged.
#[derive(Clone)]
pub struct Screen {
    /// What Windows calls it.
    pub device: String,
    pub primary: bool,
    pub id: isize,
    pub name: String,
    pub at: Rect,
    /// 0–1; not there when it cannot be asked.
    pub light: Option<f32>,
    /// It cannot be changed by itself, so we darken what is on it.
    pub soft: bool,
    pub wall: Option<Rc<Bitmap>>,
}

#[derive(Default)]
pub struct Controls {
    pub sound: Sound,
    pub net: Net,
    pub screens: Vec<Screen>,
    /// The one that is adjusted where there are many.
    pub picked: Option<isize>,
    pub all: bool,
    pub night: Option<bool>,
    pub tray: Vec<tray::Icon>,
    pub tray_art: Vec<Option<Rc<Bitmap>>>,
    /// The program of each.
    pub tray_of: Vec<String>,
    /// What is unfolded under the volume.
    pub fold: Option<Fold>,
}

/// Programs with a sound of their own by name, so that none moves away under the pointer, and the sounds of Windows last.
pub fn sessions(s: &Sound) -> Vec<&Session> {
    let mut v: Vec<_> = s.sessions.iter().collect();
    v.sort_by_key(|s| (s.exe.is_empty(), smoothly_platform::util::file_stem(&s.exe).to_lowercase()));
    v
}
/// Windows names an output `Speakers (2- Name of the card)`, and a monitor `4 - Name (…)`. What it is, and what it
/// belongs to; the numbers only tell cards of the same kind apart.
pub fn output_name(name: &str) -> (String, String) {
    let plain = |s: &str| match s.split_once('-') {
        Some((n, rest)) if n.trim().parse::<u32>().is_ok() && !rest.trim().is_empty() => rest.trim().to_string(),
        _ => s.trim().to_string(),
    };
    match name.split_once(" (") {
        Some((what, of)) if !what.trim().is_empty() => (plain(what), plain(of.strip_suffix(')').unwrap_or(of))),
        _ => (plain(name), String::new()),
    }
}

impl Controls {
    pub fn volume(&self) -> f32 {
        if self.sound.muted {
            0.0
        } else {
            self.sound.volume
        }
    }
    pub fn output(&self) -> Option<&smoothly_platform::audio::Device> {
        self.sound.devices.iter().find(|d| d.id == self.sound.device)
    }
    pub fn chosen(&self) -> Option<isize> {
        self.picked.filter(|p| self.screens.iter().any(|s| s.id == *p)).or(self.screens.first().map(|s| s.id))
    }
    /// Which screens a new brightness is for.
    pub fn targets(&self, id: isize) -> Vec<isize> {
        if self.all {
            self.screens.iter().filter(|s| s.light.is_some()).map(|s| s.id).collect()
        } else {
            vec![id]
        }
    }
}

pub fn volume_icon(v: f32) -> Icon {
    if v < 0.005 {
        Icon::Muted
    } else {
        Icon::Volume
    }
}
fn net_icon(n: &Net) -> Icon {
    match (n.online, n.wireless) {
        (false, _) => Icon::Offline,
        (_, true) => Icon::Wifi,
        _ => Icon::Network,
    }
}

pub fn island(cx: Cx) -> Page {
    let m = &cx.m.controls;
    let mut page = single(cx, 46.0, Panel::Controls, t("Controles", "Controls"));
    let (net, vol) = (net_icon(&m.net), volume_icon(m.volume()));
    page.part(rect(18.0, 15.0, 18.0, 18.0), net, move |ui| ui.icon(net, ui.area(), 18.0, ui.t.text));
    page.part(rect(46.0, 15.0, 18.0, 18.0), vol, move |ui| ui.icon(vol, ui.area(), 18.0, ui.t.text));
    page
}

fn percent(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

/// A screen drawn as itself: its wallpaper, darker the less light it gives.
fn screen(ui: &mut crate::ui::Ui, a: Rect, s: &Screen, radius: f32) {
    match &s.wall {
        Some(w) => ui.p.image(w, a, radius, 1.0),
        None => ui.p.fill(a, radius, ui.t.solid),
    }
    let dark = 0.62 * (1.0 - s.light.unwrap_or(0.6));
    ui.p.fill(a, radius, Color::BLACK.alpha(dark + 0.08));
}

/// 1: a bar. 2: each is drawn, and dragged on. More: a map to choose from, and a bar.
fn screens<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    let m = &cx.m.controls;
    let s = &m.screens;
    let sun = |light: Option<f32>| light.map_or(0, percent);
    match s.len() {
        0 => y,
        1 => {
            let one = s[0].clone();
            page.part(rect(10.0, y, 328.0, 36.0), one.light.map(percent), move |ui| match one.light {
                Some(v) => ui.slider(ui.area(), Slider { icon: Icon::Sun, art: None, label: t("Brillo", "Brightness"), value: v, text: None }, Act::Brightness(one.id)),
                None => ui.text(t("Esta pantalla no deja ajustar el brillo", "This screen has no brightness control"), rect(6.0, 0.0, 316.0, 36.0), TextStyle::new(13.0, 400, ui.t.dim)),
            });
            y + 36.0
        }
        2 => {
            // The widths say which is larger; both stand on one line.
            let area = |s: &Screen| s.at.w.max(s.at.h);
            let (a, b) = (area(&s[0]), area(&s[1]));
            let share = (a / (a + b)).clamp(0.4, 0.6);
            let widths = [(318.0 * share).round(), 318.0 - (318.0 * share).round()];
            let heights = [0, 1].map(|i| (widths[i] * (s[i].at.h / s[i].at.w).min(0.72)).round());
            let base = y + heights[0].max(heights[1]);
            let mut x = 10.0;
            for (i, one) in s.iter().cloned().enumerate() {
                let (w, h) = (widths[i], heights[i]);
                let wall = one.wall.as_ref().map(|w| Rc::as_ptr(w) as usize);
                page.part(rect(x, base - h, w, h + 32.0), (sun(one.light), one.light.is_some(), wall, one.name.clone()), move |ui| {
                    let (a, th) = (rect(0.0, 0.0, w, h), ui.t);
                    screen(ui, a, &one, th.r.card);
                    ui.p.stroke(a, th.r.card, 1.0, Color::WHITE.alpha(0.2));
                    if let Some(v) = one.light {
                        ui.text(&format!("{} %", percent(v)), rect(11.0, 8.0, w - 20.0, 18.0), TextStyle::new(13.0, 600, Color::WHITE));
                        let bar = rect(10.0, h - 14.0, w - 20.0, 4.0);
                        ui.p.fill(bar, 2.0, Color::WHITE.alpha(0.3));
                        ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, Color::WHITE);
                        ui.drag_within(a, bar.x, Act::Brightness(one.id), &one.name);
                    }
                    let foot = smoothly_compose::Path::new().move_to(w * 0.434, h).line_to(w * 0.566, h).line_to(w * 0.65, h + 6.0).line_to(w * 0.35, h + 6.0).close();
                    ui.p.fill_path(&foot, (0.0, 0.0), 1.0, Color::WHITE.alpha(0.2));
                    ui.text(&one.name, rect(0.0, h + 11.0, w, 18.0), TextStyle::new(13.0, 400, th.dim).center());
                });
                x += w + 10.0;
            }
            base + 29.0
        }
        _ => {
            // Beside the heading of this part.
            let (top, y) = (y, y - 29.0);
            let all = m.all;
            let label = t("Ajustar todas", "Adjust all");
            let w = cx.wide(label, 13.0, 500) + 20.0;
            page.part(rect(338.0 - w, y - 2.0, w, 26.0), all, move |ui| {
                let col = if all { ui.t.accent } else { ui.t.dim };
                ui.text(label, ui.area(), TextStyle::new(13.0, 500, col).center());
                ui.zone(ui.area(), ui.t.r.inner, Act::AllScreens, label);
            });
            let (x0, y0) = s.iter().fold((f32::MAX, f32::MAX), |a, s| (a.0.min(s.at.x), a.1.min(s.at.y)));
            let (x1, y1) = s.iter().fold((f32::MIN, f32::MIN), |a, s| (a.0.max(s.at.right()), a.1.max(s.at.bottom())));
            let q = (324.0 / (x1 - x0)).min(138.0 / (y1 - y0));
            let left = 10.0 + (328.0 - (x1 - x0) * q) / 2.0;
            for one in s.iter().cloned() {
                let r = rect(left + (one.at.x - x0) * q, top + (one.at.y - y0) * q, one.at.w * q, one.at.h * q).inset(2.0, 2.0);
                let on = all || m.chosen() == Some(one.id);
                let wall = one.wall.as_ref().map(|w| Rc::as_ptr(w) as usize);
                page.part(r, (sun(one.light), on, wall), move |ui| {
                    let (a, th) = (ui.area(), ui.t);
                    let radius = th.r.card.min(a.w.min(a.h) * 0.16);
                    screen(ui, a, &one, radius);
                    ui.p.stroke(a, radius, if on { 2.0 } else { 1.0 }, if on { th.accent } else { Color::WHITE.alpha(0.2) });
                    let label = one.light.map_or("—".to_string(), |v| percent(v).to_string());
                    ui.text(&label, a, TextStyle::new(13.0, 600, Color::WHITE).center());
                    ui.zone(a, radius, Act::PickScreen(one.id), &one.name);
                });
            }
            let y = top + (y1 - y0) * q + 10.0;
            if let Some(one) = s.iter().find(|s| Some(s.id) == m.chosen()).cloned() {
                page.part(rect(10.0, y, 328.0, 36.0), (sun(one.light), all, one.name.clone()), move |ui| {
                    let label = if all { t("Todas", "All") } else { one.name.as_str() };
                    ui.slider(ui.area(), Slider { icon: Icon::Sun, art: None, label, value: one.light.unwrap_or(0.0), text: None }, Act::Brightness(one.id));
                });
            }
            y + 36.0
        }
    }
}

/// The picture and the name of a program that plays something.
fn player(cx: Cx, s: &Session) -> (Art, String) {
    if s.exe.is_empty() {
        return (Art::Tile(Icon::Bell, smoothly_core::color::rgb(0x43474a)), t("Sonidos de Windows", "Windows sounds").into());
    }
    let apps = &cx.m.apps;
    let id = apps.installed.iter().find(|a| a.target.eq_ignore_ascii_case(&s.exe)).map_or(s.exe.clone(), |a| a.id.clone());
    (cx.m.pictures.art(&id), apps.short(&id))
}
const HEAD: f32 = 52.0;
/// A card with a head that unfolds it, and its rows, which scroll when there are too many. Returns where it ends.
fn unfolds<'a>(page: &mut Page<'a>, y: f32, open: bool, rows: f32, inner: f32) -> f32 {
    let h = if open { HEAD + rows + 6.0 } else { HEAD };
    page.part(rect(10.0, y, PANEL - 20.0, h), "card", |ui| ui.card(ui.area()));
    if open {
        page.scroll = Some((rect(10.0, y + HEAD, PANEL - 20.0, rows), inner));
    }
    y + h
}
/// The head of such a card.
fn head<'a>(page: &mut Page<'a>, y: f32, fold: Fold, open: bool, icon: Icon, words: (String, String), side: Vec<Art>) {
    let key = (open, icon, words.clone(), side.iter().map(Art::key).collect::<Vec<_>>());
    page.part(rect(10.0, y, PANEL - 20.0, HEAD), key, move |ui| {
        let (a, th) = (ui.area(), ui.t);
        ui.icon(icon, rect(14.0, 0.0, 20.0, a.h), 20.0, th.text);
        let mut right = a.w - 38.0;
        for art in side.iter().rev() {
            right -= 20.0;
            ui.art(art, rect(right, 16.0, 20.0, 20.0), th.r.upto(5.0));
            right -= 6.0;
        }
        ui.text(&words.0, rect(47.0, 9.0, right - 53.0, 16.0), TextStyle::new(12.0, 400, th.dim));
        ui.text(&words.1, rect(47.0, 25.0, right - 53.0, 18.0), TextStyle::new(13.0, 500, th.text));
        ui.icon(if open { Icon::Up } else { Icon::Down }, rect(a.w - 32.0, 0.0, 18.0, a.h), 18.0, th.dim);
        ui.zone(a, th.r.card, Act::Fold(fold), &words.0);
    });
}
/// Where the sound comes out, and who makes how much of it.
fn sound<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) -> f32 {
    const OUTPUT: f32 = 46.0;
    const PLAYER: f32 = 52.0;
    let m = &cx.m.controls;
    // As many rows as the screen has room for beside everything else. Half a row says that there are more.
    let seen = |inner: f32, row: f32| inner.min((((cx.tall - 600.0) / row).floor().clamp(2.0, 7.0) + 0.5) * row);
    if let Some(d) = m.output() {
        let open = m.fold == Some(Fold::Outputs);
        let sign = |phones| if phones { Icon::Headphones } else { Icon::Speaker };
        let inner = m.sound.devices.len() as f32 * OUTPUT;
        let end = unfolds(page, y, open, seen(inner, OUTPUT), inner);
        head(page, y, Fold::Outputs, open, sign(d.headphones), (t("Suena en", "Plays on").into(), output_name(&d.name).0), vec![]);
        for (i, o) in m.sound.devices.iter().enumerate().filter(|_| open) {
            let on = o.id == m.sound.device;
            let (name, of) = output_name(&o.name);
            let (phones, id) = (o.headphones, o.id.clone());
            let at = rect(16.0, y + HEAD + i as f32 * OUTPUT, PANEL - 32.0, OUTPUT - 2.0);
            let words = if of.is_empty() { rect(41.0, 0.0, at.w - 77.0, at.h) } else { rect(41.0, 6.0, at.w - 77.0, 17.0) };
            let col = if on { cx.t().on_accent } else { cx.t().text };
            let passes = cx.pass_scrolled(page, words.offset(at.x, at.y), &name, TextStyle::new(13.0, 500, col), on || cx.over(&Act::Output(id.clone())));
            page.scrolled(at, (on, &o.name, phones, passes), move |ui| {
                let (a, th) = (ui.area(), ui.t);
                let (ink, second) = if on { (th.on_accent, th.on_accent.alpha(0.78)) } else { (th.text, th.dim) };
                if on {
                    ui.p.fill(a, th.r.inner, th.accent);
                }
                ui.icon(sign(phones), rect(8.0, 0.0, 20.0, a.h), 18.0, ink);
                let w = a.w - 41.0 - 36.0;
                if !passes {
                    ui.text(&name, words, TextStyle::new(13.0, 500, ink));
                }
                if !of.is_empty() {
                    ui.text(&of, rect(41.0, 23.0, w, 15.0), TextStyle::new(12.0, 400, second));
                }
                if on {
                    ui.icon(Icon::Check, rect(a.w - 30.0, 0.0, 18.0, a.h), 18.0, ink);
                    ui.quiet(a, Act::Output(id.clone()), &name);
                } else {
                    ui.zone(a, th.r.inner, Act::Output(id.clone()), &name);
                }
            });
        }
        y = end + 8.0;
    }
    let all = sessions(&m.sound);
    if !all.is_empty() {
        let open = m.fold == Some(Fold::Mixer);
        let inner = all.len() as f32 * PLAYER;
        let end = unfolds(page, y, open, seen(inner, PLAYER), inner);
        let playing: Vec<&&Session> = all.iter().filter(|s| s.playing && !s.exe.is_empty()).collect();
        let says = match playing.len() {
            0 => t("Nada suena ahora", "Nothing is playing").to_string(),
            1 => player(cx, playing[0]).1,
            n => t(format!("{n} apps suenan"), format!("{n} apps are playing")),
        };
        let side = playing.iter().take(4).map(|s| player(cx, s).0).collect();
        head(page, y, Fold::Mixer, open, Icon::Mixer, (t("Mezclador", "Mixer").into(), says), side);
        for (i, s) in all.into_iter().enumerate().filter(|_| open) {
            let ((art, name), exe) = (player(cx, s), s.exe.clone());
            let (v, muted) = (s.volume, s.muted);
            let at = rect(16.0, y + HEAD + i as f32 * PLAYER, PANEL - 32.0, PLAYER);
            let over = cx.over(&Act::AppVolume(exe.clone())) || cx.over(&Act::AppMute(exe.clone()));
            let ink = if muted { cx.t().dim } else { cx.t().text };
            let passes = cx.pass_scrolled(page, rect(at.x + 45.0, at.y + 6.0, at.w - 95.0, 18.0), &name, TextStyle::new(13.0, 500, ink), over);
            page.scrolled(at, (art.key(), name.clone(), percent(v), muted, passes), move |ui| {
                let (a, th) = (ui.area(), ui.t);
                let mark = rect(0.0, 8.0, 36.0, 36.0);
                ui.art(&art, mark.center(22.0, 22.0), th.r.upto(6.0));
                ui.zone(mark, th.r.inner, Act::AppMute(exe.clone()), if muted { t("Dejar sonar", "Unmute") } else { t("Silenciar", "Mute") });
                if !passes {
                    ui.text(&name, rect(45.0, 6.0, a.w - 45.0 - 50.0, 18.0), TextStyle::new(13.0, 500, ink));
                }
                if muted {
                    ui.icon(Icon::Muted, rect(a.w - 28.0, 6.0, 18.0, 18.0), 18.0, th.dim);
                } else {
                    ui.text(&percent(v).to_string(), rect(a.w - 50.0, 6.0, 40.0, 18.0), TextStyle::new(13.0, 500, th.text).right());
                }
                ui.track(rect(45.0, 24.0, a.w - 45.0 - 10.0, 22.0), v, !muted, Act::AppVolume(exe.clone()), &name);
            });
        }
        y = end + 8.0;
    }
    y - 8.0
}

/// Lights that go on and off with a click.
fn switches<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    let m = &cx.m.controls;
    let quiet = cx.m.settings.notices.do_not_disturb;
    let all = [
        (Switch::Bluetooth, Icon::Bluetooth, "Bluetooth", m.net.bluetooth),
        (Switch::DoNotDisturb, if quiet { Icon::Moon } else { Icon::Bell }, t("No molestar", "Do not disturb"), Some(quiet)),
        (Switch::NightLight, Icon::Warm, t("Luz nocturna", "Night light"), m.night),
        (Switch::Microphone, if m.sound.quiet == Some(true) { Icon::MicrophoneOff } else { Icon::Microphone }, t("Micrófono", "Microphone"), m.sound.quiet.map(|q| !q)),
    ];
    for (i, (which, icon, name, on)) in all.into_iter().enumerate() {
        page.part(rect(10.0 + i as f32 * 84.0, y, 76.0, 70.0), (icon, name, on), move |ui| {
            let th = ui.t;
            // As wide as the cards below, so all edges line up.
            let a = rect(0.0, 0.0, 76.0, 46.0);
            let lit = on == Some(true);
            let r = if lit { th.r.card } else { th.r.round };
            ui.p.fill(a, r, if lit { th.accent } else { th.fill });
            let ink = match on {
                Some(true) => th.on_accent,
                Some(false) => th.text,
                None => th.text.alpha(0.35),
            };
            ui.icon(icon, a, 19.0, ink);
            ui.text(name, rect(-4.0, 53.0, 84.0, 16.0), TextStyle::new(12.0, 400, if lit { th.text } else { th.dim }).center());
            if on.is_some() {
                ui.zone(a, r, Act::Switch(which), name);
            }
        });
    }
    y + 70.0
}

/// First what goes on and off, then what can be heard, then what can be seen.
pub fn panel(cx: Cx) -> Page {
    let m = &cx.m.controls;
    let mut page = Page::new(PANEL, 0.0);
    let y = super::title(&mut page, t("Controles", "Controls").into(), Some(Tab::Look));
    let (icon, online, wireless, name) = (net_icon(&m.net), m.net.online, m.net.wireless, m.net.name.clone());
    page.part(rect(110.0, 10.0, PANEL - 110.0 - 50.0, 32.0), (icon, name.clone()), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        let text = match (online, wireless) {
            (false, _) => t("Sin conexión", "Not connected"),
            (_, true) => name.as_str(),
            _ => "Ethernet",
        };
        let w = ui.p.measure(text, 13.0, 400).ceil().min(a.w - 26.0) + 1.0;
        ui.icon(icon, rect(a.w - w - 24.0, 0.0, 18.0, a.h), 17.0, if online { th.dim } else { th.warn });
        ui.text(text, rect(a.w - w, 0.0, w, a.h), TextStyle::new(13.0, 400, th.dim));
    });
    let y = switches(cx, &mut page, y + 2.0);
    let y = page.rule(y);
    let y = super::heading(&mut page, y, t("Sonido", "Sound"));
    let v = m.volume();
    page.part(rect(10.0, y, PANEL - 20.0, 46.0), percent(v), move |ui| {
        ui.slider(ui.area(), Slider { icon: volume_icon(v), art: None, label: t("Volumen", "Volume"), value: v, text: None }, Act::Volume);
        ui.quiet(rect(0.0, 0.0, 46.0, 46.0), Act::Mute, t("Silenciar", "Mute"));
    });
    let mut y = sound(cx, &mut page, y + 54.0);
    if !m.screens.is_empty() {
        y = page.rule(y);
        y = super::heading(&mut page, y, t("Brillo", "Brightness"));
        y = screens(cx, &mut page, y);
    }
    page.h = y + 10.0;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn players_keep_their_places() {
        let s = |exe: &str, playing| Session { exe: exe.into(), volume: 1.0, muted: false, playing };
        let sound = Sound { sessions: vec![s("", true), s(r"C:\z\b.exe", true), s(r"D:\A.exe", false)], ..Default::default() };
        assert_eq!(sessions(&sound).iter().map(|s| s.exe.as_str()).collect::<Vec<_>>(), [r"D:\A.exe", r"C:\z\b.exe", ""]);
    }
    #[test]
    fn outputs_have_names_one_can_read() {
        let two = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(output_name("4 - CR270ZA (2- AMD High Definition Audio Device)"), two("CR270ZA", "AMD High Definition Audio Device"));
        assert_eq!(output_name("Altavoces (Realtek(R) Audio)"), two("Altavoces", "Realtek(R) Audio"));
        assert_eq!(output_name("WH-1000XM5"), two("WH-1000XM5", ""));
        assert_eq!(output_name("7 - "), two("7 -", ""));
    }
}
