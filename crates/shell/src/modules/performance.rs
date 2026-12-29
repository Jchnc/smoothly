//! Processor, graphics card and memory.
use super::{single, Cx};
use crate::act::{Act, Choice, Panel};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Live, Page};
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
fn short(s: Stat) -> &'static str {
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
fn column<'a>(page: &mut Page<'a>, x: f32, percent: u32) {
    let fill = (percent as f32 / 100.0 * 24.0).round();
    page.part(rect(x + 3.0, 12.0, 14.0, 24.0), (fill as i32, hot(percent)), move |ui| {
        ui.p.fill(ui.area(), ui.t.r.upto(4.0), ui.t.fill.alpha(0.16));
        let t = ui.t;
        let col = if hot(percent) { t.accent } else { t.light };
        ui.p.round_clip(rect(0.0, 0.0, 14.0, 24.0), t.r.upto(4.0), |p| p.fill(rect(0.0, 24.0 - fill, 14.0, fill), 1.0, col));
    });
}

pub fn island(cx: Cx) -> Page {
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
                    let col = if hot(gpu) { ui.t.accent } else { ui.t.light };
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
                page.part(rect(x, 12.0, 20.0, 24.0), (icon, alarm), move |ui| ui.icon(icon, ui.area(), 20.0, if alarm { ui.t.accent } else { ui.t.text }));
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
                        ui.text(sign, rect(0.0, y, 12.0, 16.0), TextStyle::new(12.0, 500, ui.t.dim));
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
/// What the island is to show: lit when it does.
fn choose<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    let mut y = super::heading(page, y, t("Mostrar en la isla", "Show on the island"));
    let mut x = 10.0;
    for s in Stat::ALL {
        let name = match s {
            Stat::Heat => t("Temperatura", "Temperature"),
            Stat::Disk => t("Disco", "Disk"),
            Stat::Network => t("Red", "Network"),
            s => short(s),
        };
        let on = cx.m.settings.bar.stats.contains(&s);
        let w = cx.wide(name, 13.0, 500) + 26.0;
        if x + w > page.w - 10.0 {
            (x, y) = (10.0, y + 38.0);
        }
        page.part(rect(x, y, w, 32.0), (name, on), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            let r = th.r.card.min(16.0);
            ui.p.fill(a, r, if on { th.light } else { th.fill });
            ui.text(name, a, TextStyle::new(13.0, 500, if on { th.on_light } else { th.text }).center());
            ui.zone(a, r, Act::Choose(Choice::Stat(s)), name);
        });
        x += w + 6.0;
    }
    y + 32.0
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

pub fn panel(cx: Cx) -> Page {
    let m = &cx.m.performance;
    let mut page = Page::new(348.0, 0.0);
    let n = m.stats.threads.len().max(1);
    let (cpu, gpu) = (m.cpu(), m.graphics());
    let big = |s: String, hot: bool| move |ui: &mut crate::ui::Ui| ui.text(&s, ui.area(), TextStyle::new(28.0, 500, if hot { ui.t.accent } else { ui.t.text }).right());

    page.part(rect(10.0, 10.0, 328.0, 154.0), n, move |ui| {
        ui.card(ui.area());
        ui.text(t("Procesador", "Processor"), rect(14.0, 12.0, 200.0, 18.0), TextStyle::new(13.0, 500, ui.t.text));
        ui.text(&format!("{n} {}", t("hilos, ahora mismo", "threads, right now")), rect(14.0, 30.0, 200.0, 18.0), TextStyle::new(13.0, 400, ui.t.dim));
    });
    page.part(rect(214.0, 22.0, 110.0, 36.0), cpu, big(format!("{cpu} %"), hot(cpu)));
    let bars = m.stats.threads.iter().map(|v| (*v, *v >= 0.85)).collect::<Vec<_>>();
    let gap = if n > 24 { 2.0 } else { 4.0 };
    page.live.push((rect(24.0, 73.0, 300.0, 78.0), Live::Columns { values: bars, gap, radius: cx.t().r.floor, least: 3.0 }));

    let past: Vec<f32> = m.last(PAST).into_iter().map(lift).collect();
    let heat = m.gpu.heat.map(|h| format!("{} °C", h.round()));
    let memory = m.gpu.memory.map(|(used, all)| format!("{:.1} {} {:.0} GB", gigabytes(used), t("de", "of"), gigabytes(all)));
    let below = heat.into_iter().chain(memory).collect::<Vec<_>>().join(" · ");
    let below = if below.is_empty() { t("ahora mismo", "right now").into() } else { below };
    page.part(rect(10.0, 172.0, 328.0, 96.0), (past.iter().map(|v| (v * 200.0) as i32).collect::<Vec<_>>(), below.clone(), hot(gpu)), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        ui.card(a);
        let past = &past;
        ui.p.round_clip(a.inset(1.0, 1.0), th.r.card - 1.0, |p| line(p, rect(1.0, 52.0, a.w - 2.0, 38.0), past, 1.6, if hot(gpu) { th.accent } else { th.light }, 0.18));
        ui.text(t("Gráfica", "Graphics"), rect(14.0, 12.0, 200.0, 18.0), TextStyle::new(13.0, 500, th.text));
        ui.text(&below, rect(14.0, 30.0, 200.0, 18.0), TextStyle::new(13.0, 400, th.dim));
    });
    page.part(rect(214.0, 184.0, 110.0, 36.0), gpu, big(format!("{gpu} %"), hot(gpu)));

    let y = page.rule(268.0);
    let y0 = super::heading(&mut page, y, t("Memoria", "Memory"));
    let used = format!("{:.1} {} {:.1} GB", gigabytes(m.stats.mem_used), t("de", "of"), gigabytes(m.stats.mem_total));
    page.part(rect(180.0, y, 152.0, 22.0), used.clone(), move |ui| ui.text(&used, ui.area(), TextStyle::new(13.0, 500, ui.t.text).right()));
    let all = shares(cx);
    let total = m.stats.mem_total.max(1) as f32;
    let seen: Vec<_> = all.iter().map(|s| (s.name.clone(), (s.bytes >> 26) as u32, s.color.hex())).collect();
    let parts = all.clone();
    page.part(rect(10.0, y0, 328.0, 28.0), seen.clone(), move |ui| {
        let (a, r) = (ui.area(), ui.t.r.inner);
        let room = a.w - 3.0 * (parts.len() as f32 - 1.0);
        ui.p.round_clip(a, r, |p| {
            let mut x = 0.0;
            for s in &parts {
                let w = s.bytes as f32 / total * room;
                p.fill(rect(x, 0.0, w, a.h), 3.0f32.min(r), s.color);
                x += w + 3.0;
            }
        });
    });
    for (i, s) in all.into_iter().enumerate() {
        let (c, r) = (i % 2, i / 2);
        page.part(rect(16.0 + c as f32 * 167.0, y0 + 39.0 + r as f32 * 25.0, 149.0, 18.0), &seen[i], move |ui| {
            ui.p.fill(rect(0.0, 4.5, 9.0, 9.0), ui.t.r.upto(3.0), s.color);
            let gb = format!("{:.1} GB", gigabytes(s.bytes));
            ui.text(&s.name, rect(17.0, 0.0, 149.0 - 17.0 - 52.0, 18.0), TextStyle::new(13.0, 400, ui.t.text));
            ui.text(&gb, rect(89.0, 0.0, 60.0, 18.0), TextStyle::new(13.0, 400, ui.t.dim).right());
        });
    }
    let y = page.rule(y0 + 39.0 + 3.0 * 25.0 - 7.0);
    page.h = choose(cx, &mut page, y) + 10.0;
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
        assert_eq!([0.0, 340_400.0, 999_600.0, 12_340_000.0, 118e6].map(rate), ["0 KB/s", "340 KB/s", "1.0 MB/s", "12.3 MB/s", "118 MB/s"]);
    }
    #[test]
    fn the_scale_ends_at_one() {
        assert!((lift(1.0) - 1.0).abs() < 0.01 && lift(0.0) == 0.0 && lift(0.1) > 0.12);
    }
}
