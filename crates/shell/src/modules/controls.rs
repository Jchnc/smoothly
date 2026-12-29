//! Sound, screens, switches and what runs in the background.
use super::{single, Cx};
use crate::act::{Act, Panel, PowerAct, Switch};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Art, Page, Slider};
use smoothly_compose::{Bitmap, TextStyle};
use smoothly_core::color::Color;
use smoothly_core::{rect, Rect};
use smoothly_platform::audio::Sound;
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
    /// Asking what kind of off.
    pub power: bool,
}

/// Programs with a sound of their own, those that play first; at most two have a place.
pub fn sessions(s: &Sound) -> Vec<&smoothly_platform::audio::Session> {
    let mut v: Vec<_> = s.sessions.iter().filter(|s| !s.exe.is_empty()).collect();
    v.sort_by_key(|s| !s.playing);
    v.truncate(2);
    v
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
    /// The output after the one in use.
    pub fn next_output(&self) -> Option<String> {
        let v = &self.sound.devices;
        let at = v.iter().position(|d| d.id == self.sound.device)?;
        (v.len() > 1).then(|| v[(at + 1) % v.len()].id.clone())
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
                        ui.drag(a, Act::Brightness(one.id), &one.name);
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
            let title = t("Pantallas", "Screens");
            let top = super::heading(page, y, title);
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

/// Icons of programs that work in the background, in one row.
const TRAY: usize = 8;

pub fn panel(cx: Cx) -> Page {
    let m = &cx.m.controls;
    let mut page = Page::new(348.0, 0.0);
    let v = m.volume();
    page.part(rect(10.0, 10.0, 328.0, 52.0), percent(v), move |ui| {
        ui.slider(ui.area(), Slider { icon: volume_icon(v), art: None, label: t("Volumen", "Volume"), value: v, text: None }, Act::Volume);
        ui.quiet(rect(0.0, 0.0, 46.0, 52.0), Act::Mute, t("Silenciar", "Mute"));
    });
    let mut y = 62.0;
    let list = sessions(&m.sound);
    if !list.is_empty() {
        let n = list.len() as f32;
        let w = (328.0 - 8.0 * (n - 1.0)) / n;
        for (i, s) in list.into_iter().enumerate() {
            let apps = &cx.m.apps;
            let id = apps.installed.iter().find(|a| a.target.eq_ignore_ascii_case(&s.exe)).map_or(s.exe.clone(), |a| a.id.clone());
            let (art, name, exe) = (cx.m.pictures.art(&id), apps.short(&id), s.exe.clone());
            let v = if s.muted { 0.0 } else { s.volume };
            page.part(rect(10.0 + i as f32 * (w + 8.0), 70.0, w, 36.0), (art.key(), name.clone(), percent(v)), move |ui| {
                ui.slider(ui.area(), Slider { icon: Icon::Music, art: Some(&art), label: &name, value: v, text: None }, Act::AppVolume(exe.clone()));
            });
        }
        y = 106.0;
    }
    if let Some(d) = m.output() {
        let (name, phones, more) = (d.name.clone(), d.headphones, m.sound.devices.len() > 1);
        page.part(rect(10.0, y + 4.0, 328.0, 32.0), (name.clone(), phones, more), move |ui| {
            let a = ui.area();
            ui.icon(if phones { Icon::Headphones } else { Icon::Speaker }, rect(10.0, 7.0, 18.0, 18.0), 18.0, ui.t.text);
            ui.text(&format!("{} {name}", t("Suena en", "Plays on")), rect(37.0, 0.0, a.w - 37.0 - 34.0, a.h), TextStyle::new(13.0, 400, ui.t.text));
            if more {
                ui.icon(Icon::Right, rect(a.w - 28.0, 7.0, 18.0, 18.0), 16.0, ui.t.dim);
                ui.zone(a, ui.t.r.card, Act::Output, t("Cambiar la salida", "Change the output"));
            }
        });
        y += 30.0;
    }
    if !m.screens.is_empty() {
        y = page.rule(y);
        y = screens(cx, &mut page, y);
    }
    y = page.rule(y);
    let quiet = cx.m.settings.notices.do_not_disturb;
    let all = [
        (Switch::Bluetooth, Icon::Bluetooth, "Bluetooth", m.net.bluetooth),
        (Switch::DoNotDisturb, if quiet { Icon::Moon } else { Icon::Bell }, t("No molestar", "Do not disturb"), Some(quiet)),
        (Switch::NightLight, Icon::Warm, t("Luz cálida", "Night light"), m.night),
        (Switch::Microphone, if m.sound.quiet == Some(true) { Icon::MicrophoneOff } else { Icon::Microphone }, t("Micrófono", "Microphone"), m.sound.quiet.map(|q| !q)),
    ];
    for (i, (which, icon, name, on)) in all.into_iter().enumerate() {
        page.part(rect(10.0 + i as f32 * 82.0, y, 82.0, 70.0), (icon, name, on), move |ui| {
            let th = ui.t;
            let a = rect(15.0, 2.0, 52.0, 44.0);
            let lit = on == Some(true);
            let r = if lit { th.r.card } else { th.r.round };
            ui.p.fill(a, r, if lit { th.accent } else { th.fill });
            ui.icon(
                icon,
                a,
                18.0,
                if lit {
                    th.on_accent
                } else if on.is_some() {
                    th.text
                } else {
                    th.text.alpha(0.35)
                },
            );
            ui.text(name, rect(0.0, 53.0, 82.0, 16.0), TextStyle::new(12.0, 400, if lit { th.text } else { th.dim }).center());
            if on.is_some() {
                ui.zone(a, r, Act::Switch(which), name);
            }
        });
    }
    y = page.rule(y + 70.0);
    let shown: Vec<_> = m.tray.iter().enumerate().filter(|(_, i)| i.available() && !i.of_windows()).take(TRAY).collect();
    if !shown.is_empty() {
        let label = t("En segundo plano", "In the background");
        let n = shown.len() as f32;
        // A few leave room for the label; many get a line of their own.
        let (x, line) = if n <= 5.0 { (338.0 - n * 38.0, y) } else { (338.0 - n * 40.0, y + 24.0) };
        page.part(rect(16.0, if n <= 5.0 { y + 9.0 } else { y }, 130.0, 18.0), label, move |ui| ui.text(label, ui.area(), TextStyle::new(13.0, 400, ui.t.dim)));
        let step = if n <= 5.0 { 38.0 } else { 40.0 };
        for (i, (at, icon)) in shown.into_iter().enumerate() {
            let art = m.tray_art.get(at).cloned().flatten();
            let tip = icon.tip.lines().next().unwrap_or_default().to_string();
            page.part(rect(x + i as f32 * step, line, 36.0, 36.0), (art.as_ref().map(|b| Rc::as_ptr(b) as usize), tip.clone()), move |ui| {
                let a = ui.area();
                match &art {
                    Some(b) => ui.art(&Art::Image(b.clone()), a.center(18.0, 18.0), 0.0),
                    None => ui.icon(Icon::More, a, 18.0, ui.t.dim),
                }
                ui.zone(a, ui.t.r.card, Act::Tray(at), &tip);
            });
        }
        y = line + 40.0;
    }
    if m.power {
        let w = (328.0 - 36.0 - 3.0 * 6.0) / 3.0;
        for (i, (act, name)) in [(PowerAct::Sleep, t("Suspender", "Sleep")), (PowerAct::Restart, t("Reiniciar", "Restart")), (PowerAct::ShutDown, t("Apagar", "Shut down"))].into_iter().enumerate() {
            page.part(rect(10.0 + i as f32 * (w + 6.0), y, w, 36.0), name, move |ui| ui.button(ui.area(), name, false, Act::Power(act)));
        }
        page.part(rect(302.0, y, 36.0, 36.0), "x", |ui| ui.round(Icon::Close, ui.area(), 18.0, Act::Power(PowerAct::Cancel), t("Cancelar", "Cancel")));
    } else {
        let (icon, online, wireless, name) = (net_icon(&m.net), m.net.online, m.net.wireless, m.net.name.clone());
        page.part(rect(10.0, y, 204.0, 36.0), (icon, name.clone()), move |ui| {
            let text = match (online, wireless) {
                (false, _) => t("Sin conexión", "Not connected").to_string(),
                (_, true) => name.clone(),
                _ => t("Ethernet conectada", "Ethernet connected").to_string(),
            };
            ui.icon(icon, rect(6.0, 9.0, 18.0, 18.0), 18.0, ui.t.text);
            ui.text(&text, rect(34.0, 0.0, 168.0, 36.0), TextStyle::new(13.0, 400, ui.t.text));
        });
        page.part(rect(222.0, y, 36.0, 36.0), "settings", |ui| ui.round(Icon::Settings, ui.area(), 18.0, Act::Toggle(Panel::Settings), t("Ajustes", "Settings")));
        page.part(rect(262.0, y, 36.0, 36.0), "lock", |ui| ui.round(Icon::Lock, ui.area(), 18.0, Act::Power(PowerAct::Lock), t("Bloquear", "Lock")));
        page.part(rect(302.0, y, 36.0, 36.0), "power", |ui| ui.round(Icon::Power, ui.area(), 18.0, Act::Power(PowerAct::Ask), t("Apagar", "Power")));
    }
    page.h = y + 46.0;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use smoothly_platform::audio::{Device, Session};
    #[test]
    fn those_that_play_come_first() {
        let s = |exe: &str, playing| Session { exe: exe.into(), volume: 1.0, muted: false, playing };
        let sound = Sound { sessions: vec![s("a", false), s("", true), s("b", true), s("c", true)], ..Default::default() };
        assert_eq!(sessions(&sound).iter().map(|s| s.exe.as_str()).collect::<Vec<_>>(), ["b", "c"]);
    }
    #[test]
    fn outputs_go_round_and_one_alone_stays() {
        let d = |id: &str| Device { id: id.into(), name: id.into(), headphones: false };
        let mut c = Controls::default();
        c.sound.devices = vec![d("a"), d("b")];
        c.sound.device = "b".into();
        assert_eq!(c.next_output().as_deref(), Some("a"));
        c.sound.devices.pop();
        c.sound.device = "a".into();
        assert_eq!(c.next_output(), None);
    }
}
