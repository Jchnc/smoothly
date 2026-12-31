//! Processor, graphics card and memory.
use super::{single, Cx};
use crate::act::{Act, Choice, Panel, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Live, Page, Ui};
use smoothly_compose::{Painter, Path, TextStyle};
use smoothly_core::color::{rgb, vivid, Color};
use smoothly_core::settings::Stat;
use smoothly_core::theme::hot;
use smoothly_core::{rect, Rect};
use smoothly_platform::gpu::Gpu;
use smoothly_platform::stats::{Process, Stats};
use std::collections::VecDeque;

/// How many readings the charts go back.
const PAST: usize = 30;

#[derive(Default)]
pub struct Performance {
    pub stats: Stats,
    pub gpu: Gpu,
    /// Load of the graphics card over time, 0–1.
    pub past: VecDeque<f32>,
    /// What takes the most memory.
    pub top: Vec<Process>,
}
impl Performance {
    pub fn hear(&mut self, stats: Stats, gpu: Option<Gpu>, top: Option<Vec<Process>>) {
        self.stats = stats;
        if let Some(g) = gpu {
            // The memory is only asked for while somebody looks.
            self.gpu = Gpu { memory: g.memory.or(self.gpu.memory), ..g };
            self.past.push_back(g.load);
            while self.past.len() > PAST {
                self.past.pop_front();
            }
        }
        if let Some(t) = top {
            self.top = t;
        }
    }
    pub fn cpu(&self) -> u32 {
        (self.stats.cpu * 100.0).round() as u32
    }
    pub fn graphics(&self) -> u32 {
        (self.gpu.load * 100.0).round() as u32
    }
    pub fn memory(&self) -> u32 {
        (self.stats.mem_used as f64 / self.stats.mem_total.max(1) as f64 * 100.0).round() as u32
    }
    /// The threads in so many groups, each as busy as its busiest.
    fn groups(&self, n: usize) -> Vec<f32> {
        let v = &self.stats.threads;
        if v.is_empty() {
            return vec![0.0; n];
        }
        let each = v.len().div_ceil(n);
        (0..n).map(|i| v.iter().skip(i * each).take(each).fold(0.0f32, |a, b| a.max(*b))).collect()
    }
    /// The last `n` readings, from the left; what is not known yet is nothing.
    fn last(&self, n: usize) -> Vec<f32> {
        let missing = n.saturating_sub(self.past.len());
        std::iter::repeat_n(0.0, missing).chain(self.past.iter().skip(self.past.len().saturating_sub(n)).copied()).collect()
    }
}

/// Small loads would be a flat line at the bottom, so the lower part of the scale is stretched.
fn lift(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    (v * 0.2 + v.min(0.4) * 0.22 / 0.4 * 0.4) / 0.288
}

/// A line through values, with straight pieces and a ground below.
fn line(p: &Painter, a: Rect, values: &[f32], width: f32, col: Color, ground: f32) {
    if values.len() < 2 {
        return;
    }
    let step = a.w / (values.len() - 1) as f32;
    let at = |i: usize| (a.x + i as f32 * step, a.bottom() - values[i].clamp(0.0, 1.0) * a.h);
    let start = at(0);
    let top = (1..values.len()).fold(Path::new().move_to(start.0, start.1), |p, i| {
        let (was, to) = (at(i - 1), at(i));
        let mid = (was.0 + to.0) / 2.0;
        p.curve_to((mid, was.1), (mid, to.1), to)
    });
    let below = top.clone().line_to(a.right(), a.bottom() + width).line_to(a.x, a.bottom() + width).close();
    p.fill_path_gradient(&below, (0.0, 0.0), 1.0, &[(0.0, col.alpha(ground)), (1.0, col.alpha(ground * 0.15))], (0.0, a.y), (0.0, a.bottom()));
    p.stroke_path(&top, (0.0, 0.0), 1.0, width, col);
}

/// Bytes in a second, in no more than three figures.
fn rate(bytes: f64) -> String {
    match bytes / 1000.0 {
        k if k < 999.5 => format!("{k:.0} KB/s"),
        k if k < 99_950.0 => format!("{:.1} MB/s", k / 1000.0),
        k => format!("{:.0} MB/s", k / 1000.0),
    }
}
pub fn short(s: Stat) -> &'static str {
    match s {
        Stat::Cpu => "CPU",
        Stat::Gpu => "GPU",
        Stat::Ram => "RAM",
        Stat::Vram => "VRAM",
        Stat::Heat => "TEMP",
        Stat::Disk => t("DISCO", "DISK"),
        Stat::Network => t("RED", "NET"),
    }
}
/// A column that is full to some per cent.
fn column(page: &mut Page, x: f32, percent: u32) {
    page.live.push((rect(x + 3.0, 12.0, 14.0, 24.0), Live::Columns { values: vec![(percent as f32 / 100.0, hot(percent))], gap: 0.0, radius: 4.0, least: 3.0 }));
}

/// The same in no more than four letters.
fn brief(bytes: f64) -> String {
    match bytes / 1000.0 {
        k if k < 999.5 => format!("{k:.0}K"),
        k if k < 9_950.0 => format!("{:.1}M", k / 1000.0),
        k => format!("{:.0}M", k / 1000.0),
    }
}
/// How high each number of a column is, and how far it is to the next one.
const EACH: f32 = 34.0;
const NEXT: f32 = 9.0;
/// Where the first one begins.
const TOP: f32 = 11.0;
/// How long the island is as a column.
fn high(cx: Cx) -> f32 {
    let n = cx.m.settings.bar.stats.len() as f32;
    2.0 * TOP + n * EACH + (n - 1.0).max(0.0) * NEXT
}
/// Each with its name above it and a line below that is as full as it is.
fn upright(cx: Cx) -> Page {
    let m = &cx.m.performance;
    let mut page = super::framed(cx, high(cx), Panel::Performance, t("Rendimiento", "Performance"));
    for (i, s) in cx.m.settings.bar.stats.iter().copied().enumerate() {
        let y = TOP + i as f32 * (EACH + NEXT);
        if s == Stat::Network {
            let all = [("↓", brief(m.stats.down)), ("↑", brief(m.stats.up))];
            page.part(rect(6.0, y, 36.0, EACH), all.clone(), move |ui| {
                for (i, (sign, v)) in all.iter().enumerate() {
                    let y = 1.0 + i as f32 * 16.0;
                    ui.text(sign, rect(0.0, y, 10.0, 16.0), TextStyle::new(11.0, 600, ui.t.accent));
                    ui.text(v, rect(9.0, y, 28.0, 16.0), TextStyle::new(11.0, 500, ui.t.text).right());
                }
            });
            continue;
        }
        let (value, share, warm) = match s {
            Stat::Cpu => (Some(m.cpu()), m.stats.cpu, hot(m.cpu())),
            Stat::Gpu => (Some(m.graphics()), m.gpu.load, hot(m.graphics())),
            Stat::Ram => (Some(m.memory()), m.memory() as f32 / 100.0, hot(m.memory())),
            Stat::Vram => {
                let v = m.gpu.memory.map(|(used, all)| used as f32 / all.max(1) as f32);
                (v.map(|v| (v * 100.0).round() as u32), v.unwrap_or(0.0), v.is_some_and(|v| hot((v * 100.0) as u32)))
            }
            Stat::Heat => (m.gpu.heat.map(|h| h.round() as u32), m.gpu.heat.unwrap_or(0.0) / 100.0, m.gpu.heat.is_some_and(|h| h >= 85.0)),
            Stat::Disk | Stat::Network => {
                let busy = m.stats.disks.iter().map(|d| d.busy).fold(0.0, f32::max);
                (Some((busy * 100.0).round() as u32), busy, busy >= 0.85)
            }
        };
        let words = value.map_or("—".into(), |v| if s == Stat::Heat { format!("{v}°") } else { v.to_string() });
        page.part(rect(3.0, y, 42.0, 28.0), (words.clone(), s), move |ui| {
            ui.text(short(s), rect(0.0, 0.0, 42.0, 13.0), TextStyle::new(11.0, 400, ui.t.dim).center());
            ui.text(&words, rect(0.0, 12.0, 42.0, 16.0), TextStyle::new(13.0, 600, ui.t.text).center());
        });
        page.live.push((rect(11.0, y + 30.0, 26.0, 4.0), Live::Meter { share: share.clamp(0.0, 1.0), hot: warm }));
    }
    page
}
/// What each number of the column is about.
pub fn tongue(cx: Cx) -> Page {
    const WIDE: f32 = 172.0;
    let m = &cx.m.performance;
    let (left, right) = super::beside(cx);
    let mut page = Page::new(WIDE, high(cx));
    let of = |used: u64, all: u64| format!("{:.1} {} {:.1} GB", gigabytes(used), t("de", "of"), gigabytes(all)).replace('.', t(",", "."));
    for (i, s) in cx.m.settings.bar.stats.iter().copied().enumerate() {
        let (name, detail) = match s {
            Stat::Cpu => (t("Procesador", "Processor"), format!("{} {}", m.stats.threads.len().max(1), t("hilos", "threads"))),
            Stat::Gpu => (t("Gráfica", "Graphics"), m.gpu.heat.map_or(t("En uso", "In use").into(), |h| format!("{} °C", h.round()))),
            Stat::Ram => (t("Memoria", "Memory"), of(m.stats.mem_used, m.stats.mem_total)),
            Stat::Vram => (t("Memoria gráfica", "Video memory"), m.gpu.memory.map_or("—".into(), |(used, all)| of(used, all))),
            Stat::Heat => (t("Temperatura", "Temperature"), t("De la gráfica", "Of the graphics card").into()),
            Stat::Disk => (t("Disco", "Disk"), t("El que más trabaja", "The busiest one").into()),
            Stat::Network => (t("Red", "Network"), format!("↓ {}  ↑ {}", rate(m.stats.down), rate(m.stats.up))),
        };
        page.part(rect(left, TOP + i as f32 * (EACH + NEXT), WIDE - left - right, EACH), (name, detail.clone()), move |ui| {
            let w = ui.area().w;
            ui.text(name, rect(0.0, 0.0, w, 17.0), TextStyle::new(13.0, 500, ui.t.text));
            ui.text(&detail, rect(0.0, 17.0, w, 16.0), TextStyle::new(12.0, 400, ui.t.dim));
        });
    }
    page
}

pub fn island(cx: Cx) -> Page {
    if cx.upright() {
        return upright(cx);
    }
    // Each: a picture of 20, a gap of 7, a number of 32. In between 12. The network has two lines of words instead.
    const EACH: f32 = 59.0;
    const BETWEEN: f32 = 12.0;
    const RATES: f32 = 70.0;
    let m = &cx.m.performance;
    let shown = &cx.m.settings.bar.stats;
    let wide = |s: &Stat| if *s == Stat::Network { RATES } else { EACH };
    let inner = shown.iter().map(wide).sum::<f32>() + BETWEEN * shown.len().saturating_sub(1) as f32;
    let mut page = single(cx, inner, Panel::Performance, t("Rendimiento", "Performance"));
    let mut x = 18.0;
    for s in shown.iter().copied() {
        let percent = |v: u32| format!("{v} %");
        let value = match s {
            Stat::Cpu => {
                let cpu = m.cpu();
                page.live.push((rect(x, 12.0, 20.0, 24.0), Live::Columns { values: m.groups(4).into_iter().map(|v| (v, hot(cpu))).collect(), gap: 1.4, radius: 1.5, least: 3.0 }));
                percent(cpu)
            }
            Stat::Gpu => {
                let gpu = m.graphics();
                let past: Vec<f32> = m.last(7).into_iter().map(lift).collect();
                page.part(rect(x, 12.0, 20.0, 24.0), past.iter().map(|v| (v * 24.0) as i32).collect::<Vec<_>>(), move |ui| {
                    let col = if hot(gpu) { ui.t.warn } else { ui.t.accent };
                    line(ui.p, rect(1.0, 2.0, 18.0, 20.0), &past, 1.8, col, 0.22);
                });
                percent(gpu)
            }
            Stat::Ram => {
                column(&mut page, x, m.memory());
                percent(m.memory())
            }
            Stat::Vram => {
                let v = m.gpu.memory.map(|(used, all)| (used as f64 / all.max(1) as f64 * 100.0).round() as u32);
                column(&mut page, x, v.unwrap_or(0));
                v.map_or("—".into(), percent)
            }
            Stat::Heat | Stat::Disk => {
                let icon = if s == Stat::Heat { Icon::Heat } else { Icon::Disk };
                let busy = m.stats.disks.iter().map(|d| d.busy).fold(0.0, f32::max);
                let alarm = if s == Stat::Heat { m.gpu.heat.is_some_and(|h| h >= 85.0) } else { busy >= 0.85 };
                page.part(rect(x, 12.0, 20.0, 24.0), (icon, alarm), move |ui| ui.icon(icon, ui.area(), 20.0, if alarm { ui.t.warn } else { ui.t.accent }));
                match s {
                    Stat::Heat => m.gpu.heat.map_or("—".into(), |h| format!("{} °C", h.round())),
                    _ => percent((busy * 100.0).round() as u32),
                }
            }
            Stat::Network => {
                let (down, up) = (rate(m.stats.down), rate(m.stats.up));
                page.part(rect(x, 8.0, RATES, 32.0), (down.clone(), up.clone()), move |ui| {
                    for (i, (sign, v)) in [("↓", &down), ("↑", &up)].into_iter().enumerate() {
                        let y = i as f32 * 16.0;
                        ui.text(sign, rect(0.0, y, 12.0, 16.0), TextStyle::new(12.0, 600, ui.t.accent));
                        ui.text(v, rect(12.0, y, RATES - 12.0, 16.0), TextStyle::new(12.0, 500, ui.t.text).right());
                    }
                });
                x += RATES + BETWEEN;
                continue;
            }
        };
        page.part(rect(x + 27.0, 9.0, 36.0, 30.0), value.clone(), move |ui| {
            ui.text(&value, rect(0.0, 0.0, 36.0, 16.0), TextStyle::new(13.0, 500, ui.t.text));
            ui.text(short(s), rect(0.0, 16.0, 36.0, 13.0), TextStyle::new(11.0, 400, ui.t.dim));
        });
        x += EACH + BETWEEN;
    }
    page
}
pub fn gigabytes(bytes: u64) -> f64 {
    bytes as f64 / (1u64 << 30) as f64
}

/// One piece of the memory strip.
#[derive(Clone)]
struct Share {
    name: String,
    bytes: u64,
    color: Color,
}

fn shares(cx: Cx) -> Vec<Share> {
    let m = &cx.m.performance;
    let spare = [rgb(0x5b93ea), rgb(0xb58ae0), rgb(0x5fbf97), rgb(0xe0975c)];
    let mut left = m.stats.mem_used;
    let mut out: Vec<Share> = vec![];
    for (i, p) in m.top.iter().take(spare.len()).enumerate() {
        let apps = &cx.m.apps;
        let id = apps.installed.iter().find(|a| a.target.eq_ignore_ascii_case(&p.exe)).map_or(p.exe.clone(), |a| a.id.clone());
        // Its own colour says more than any we could give it.
        let own = match cx.m.pictures.art(&id) {
            crate::ui::Art::Image(b) => smoothly_core::color::accent(&b.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect::<Vec<_>>()).map(vivid),
            crate::ui::Art::Tile(_, c) => (m.top.len() < spare.len()).then_some(c),
        };
        let far = |c: &Color| out.iter().all(|o: &Share| (o.color.r - c.r).abs() + (o.color.g - c.g).abs() + (o.color.b - c.b).abs() > 0.35);
        let color = own.filter(far).unwrap_or(spare[i]);
        let bytes = p.memory.min(left);
        left -= bytes;
        out.push(Share { name: apps.short(&id), bytes, color });
    }
    out.push(Share { name: t("Lo demás", "Everything else").into(), bytes: left, color: rgb(0x9aa3a4) });
    out.push(Share { name: t("Libre", "Free").into(), bytes: m.stats.mem_total.saturating_sub(m.stats.mem_used), color: Color::WHITE.alpha(0.14) });
    out
}

/// The corner of a card that says whether its number is on the bar too, and changes that.
fn pin(ui: &mut Ui, s: Stat, on: bool) {
    let th = ui.t;
    let a = rect(ui.area().w - 36.0, 8.0, 28.0, 28.0);
    let r = th.r.inner.min(14.0);
    if on {
        ui.p.fill(a, r, th.accent);
    }
    ui.icon(Icon::Pin, a, 16.0, if on { th.on_accent } else { th.dim });
    let name = if on { t("Quitar de la barra", "Take off the bar") } else { t("Mostrar en la barra", "Show on the bar") };
    ui.zone(a, r, Act::Choose(Choice::Stat(s)), name);
}

/// Each number has a card of its own, all made alike: its name, what it is about, its value, and its pin.
pub fn panel(cx: Cx) -> Page {
    const W: f32 = 328.0;
    const LEFT: f32 = 14.0;
    let m = &cx.m.performance;
    let mut page = Page::new(348.0, 0.0);
    let on = |s: Stat| cx.m.settings.bar.stats.contains(&s);
    let n = m.stats.threads.len().max(1);
    let percent = |v: u32| format!("{v} %");
    // Its name, what it is about, and the value in large at the other end.
    let head = move |ui: &mut Ui, s: Stat, on: bool, name: &str, about: &str, value: &str, warm: bool| {
        let th = ui.t;
        ui.card(ui.area());
        ui.text(name, rect(LEFT, 10.0, 180.0, 18.0), TextStyle::new(13.0, 600, th.text));
        ui.text(about, rect(LEFT, 28.0, 180.0, 18.0), TextStyle::new(13.0, 400, th.dim));
        ui.text(value, rect(W - 144.0, 8.0, 100.0, 34.0), TextStyle::new(26.0, 500, if warm { th.warn } else { th.text }).right());
        pin(ui, s, on);
    };
    let mut y = super::title(&mut page, t("Rendimiento", "Performance").into(), Some(Tab::Performance));
    // On a low screen all of it has to do with less.
    let low = cx.tall < 700.0;
    let less = if low { 26.0 } else { 0.0 };

    let (cpu, shown) = (m.cpu(), on(Stat::Cpu));
    page.part(rect(10.0, y, W, 130.0 - less), (n, cpu, shown), move |ui| head(ui, Stat::Cpu, shown, t("Procesador", "Processor"), &format!("{n} {}", t("hilos", "threads")), &percent(cpu), hot(cpu)));
    let bars = m.stats.threads.iter().map(|v| (*v, *v >= 0.85)).collect::<Vec<_>>();
    let gap = if n > 24 { 2.0 } else { 4.0 };
    page.live.push((rect(10.0 + LEFT, y + 58.0, W - 2.0 * LEFT, 58.0 - less), Live::Columns { values: bars, gap, radius: cx.t().r.floor, least: 3.0 }));
    y += 138.0 - less;

    let (gpu, shown) = (m.graphics(), on(Stat::Gpu));
    let past: Vec<f32> = m.last(PAST).into_iter().map(lift).collect();
    page.part(rect(10.0, y, W, if low { 50.0 } else { 94.0 }), (past.iter().map(|v| (v * 200.0) as i32).collect::<Vec<_>>(), gpu, shown), move |ui| {
        head(ui, Stat::Gpu, shown, t("Gráfica", "Graphics"), t("Último minuto", "Last minute"), &percent(gpu), hot(gpu));
        let (a, th, past) = (ui.area(), ui.t, &past);
        if low {
            return;
        }
        ui.p.round_clip(a.inset(1.0, 1.0), th.r.card - 1.0, |p| line(p, rect(1.0, 54.0, a.w - 2.0, 34.0), past, 1.6, if hot(gpu) { th.warn } else { th.accent }, 0.2));
    });
    y += if low { 58.0 } else { 102.0 };

    let heat = m.gpu.heat;
    let memory = m.gpu.memory.map(|(used, all)| format!("{:.1} {} {:.0} GB", gigabytes(used), t("de", "of"), gigabytes(all)));
    let busy = m.stats.disks.iter().map(|d| d.busy).fold(0.0, f32::max);
    let small = [
        (Stat::Heat, t("Temperatura", "Temperature"), heat.map_or("—".into(), |h| format!("{} °C", h.round())), heat.is_some_and(|h| h >= 85.0)),
        (Stat::Vram, t("Memoria gráfica", "Video memory"), memory.unwrap_or("—".into()), false),
        (Stat::Disk, t("Disco", "Disk"), percent((busy * 100.0).round() as u32), busy >= 0.85),
        (Stat::Network, t("Red", "Network"), format!("↓ {}   ↑ {}", rate(m.stats.down), rate(m.stats.up)), false),
    ];
    for (i, (s, name, value, warm)) in small.into_iter().enumerate() {
        const EACH: f32 = (W - 8.0) / 2.0;
        let at = rect(10.0 + (i % 2) as f32 * (EACH + 8.0), y + (i / 2) as f32 * 70.0, EACH, 62.0);
        let shown = on(s);
        page.part(at, (name, value.clone(), warm, shown), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            ui.card(a);
            ui.text(name, rect(LEFT, 12.0, a.w - LEFT - 38.0, 18.0), TextStyle::new(13.0, 600, th.text));
            let size = if s == Stat::Network { 12.0 } else { 13.0 };
            ui.text(&value, rect(LEFT, 35.0, a.w - LEFT - 6.0, 18.0), TextStyle::new(size, 400, if warm { th.warn } else { th.dim }));
            pin(ui, s, shown);
        });
    }
    y += 140.0;

    let (used, shown) = (m.memory(), on(Stat::Ram));
    let all = shares(cx);
    let total = m.stats.mem_total.max(1) as f32;
    let seen: Vec<_> = all.iter().map(|s| (s.name.clone(), (s.bytes >> 26) as u32, s.color.hex())).collect();
    let about = format!("{:.1} {} {:.1} GB", gigabytes(m.stats.mem_used), t("de", "of"), gigabytes(m.stats.mem_total));
    page.part(rect(10.0, y, W, 162.0), (seen, used, shown, about.clone()), move |ui| {
        head(ui, Stat::Ram, shown, t("Memoria", "Memory"), &about, &percent(used), hot(used));
        let r = ui.t.r.upto(6.0);
        let strip = rect(LEFT, 56.0, W - 2.0 * LEFT, 18.0);
        let room = strip.w - 2.0 * (all.len() as f32 - 1.0);
        ui.p.round_clip(strip, r, |p| {
            let mut x = strip.x;
            for s in &all {
                let w = s.bytes as f32 / total * room;
                p.fill(rect(x, strip.y, w, strip.h), 2.0f32.min(r), s.color);
                x += w + 2.0;
            }
        });
        const COLUMN: f32 = (W - 2.0 * LEFT - 18.0) / 2.0;
        for (i, s) in all.iter().enumerate() {
            let a = rect(LEFT + (i % 2) as f32 * (COLUMN + 18.0), 84.0 + (i / 2) as f32 * 23.0, COLUMN, 18.0);
            ui.p.fill(rect(a.x, a.y + 5.0, 8.0, 8.0), ui.t.r.upto(3.0), s.color);
            ui.text(&s.name, rect(a.x + 16.0, a.y, a.w - 16.0 - 52.0, 18.0), TextStyle::new(12.0, 400, ui.t.text));
            ui.text(&format!("{:.1} GB", gigabytes(s.bytes)), rect(a.right() - 50.0, a.y, 50.0, 18.0), TextStyle::new(12.0, 400, ui.t.dim).right());
        }
    });
    y += 170.0;
    if low {
        page.h = y + 2.0;
        return page;
    }
    let hint = t("El pin muestra ese dato en la barra", "The pin shows that number on the bar");
    page.part(rect(16.0, y, 316.0, 18.0), hint, move |ui| ui.text(hint, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).center()));
    page.h = y + 27.0;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threads_are_grouped_by_the_busiest() {
        let mut p = Performance::default();
        p.stats.threads = vec![0.1, 0.9, 0.2, 0.3, 0.0, 0.0, 0.5, 0.1];
        assert_eq!(p.groups(4), [0.9, 0.3, 0.0, 0.5]);
        p.stats.threads.clear();
        assert_eq!(p.groups(4), [0.0; 4]);
    }
    #[test]
    fn the_past_is_as_long_as_the_chart() {
        let mut p = Performance::default();
        for i in 0..100 {
            p.hear(Stats::default(), Some(Gpu { load: i as f32 / 100.0, heat: None, memory: None }), None);
        }
        assert_eq!((p.past.len(), p.last(2)), (PAST, vec![0.98, 0.99]));
        p.past.truncate(1);
        assert_eq!(p.last(3)[..2], [0.0, 0.0]);
    }
    #[test]
    fn rates_are_short() {
        assert_eq!([0.0, 340_400.0, 999_600.0, 9_960_000.0, 118e6].map(brief), ["0K", "340K", "1.0M", "10M", "118M"]);
        assert_eq!([0.0, 340_400.0, 999_600.0, 12_340_000.0, 118e6].map(rate), ["0 KB/s", "340 KB/s", "1.0 MB/s", "12.3 MB/s", "118 MB/s"]);
    }
    #[test]
    fn the_scale_ends_at_one() {
        assert!((lift(1.0) - 1.0).abs() < 0.01 && lift(0.0) == 0.0 && lift(0.1) > 0.12);
    }
}
