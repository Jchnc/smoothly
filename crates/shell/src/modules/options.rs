//! The settings, as a panel. Everything takes effect while it is being changed.
use super::{heading, Cx};
use crate::act::{Act, Choice, Effect, Knob, Panel, Switch, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Live, Page, Ui};
use smoothly_compose::TextStyle;
use smoothly_core::color::{rgb, Color};
use smoothly_core::settings::{Alerts, Align, Badge, Dock, Edge, Feel, GlassKind, Glimpse, Island, Language, Pace, Row, Settings, Spot, Stat, Tool, Turns, Which, Work};
use smoothly_core::update::{State, Version};
use smoothly_core::{rect, theme::ACCENTS, Rect};

#[derive(Default)]
pub struct Options {
    pub tab: Tab,
    pub effect: Effect,
    /// Whose islands they are about. Not there: those of the screen the panel is on.
    pub screen: Option<isize>,
    /// The panel they were opened from. They come out of the same island.
    pub from: Option<Panel>,
}

impl Knob {
    /// From, to, and the step it moves in.
    fn range(self) -> (f32, f32, f32) {
        match self {
            Knob::Radius => (0.0, 32.0, 1.0),
            Knob::Gap => (0.0, 24.0, 1.0),
            Knob::Tint => (0.3, 0.95, 0.01),
            Knob::Size => (0.75, 1.5, 0.01),
            Knob::TaskAfter => (0.0, 30.0, 1.0),
            Knob::RestAfter => (1.0, 30.0, 1.0),
            Knob::RestDim => (0.0, 0.6, 0.01),
            Knob::CoverReach => (0.02, 0.14, 0.01),
            Knob::CoverLate => (0.0, 0.5, 0.01),
            Knob::LyricsLater => (-3.0, 3.0, 0.1),
            Knob::HideReach => (2.0, 80.0, 1.0),
            Knob::HideAfter => (0.2, 5.0, 0.1),
        }
    }
    /// The value so far along.
    pub fn at(self, share: f32) -> f32 {
        let (from, to, step) = self.range();
        let v = ((from + (to - from) * share.clamp(0.0, 1.0)) / step).round() * step;
        (v * 100.0).round() / 100.0
    }
    pub fn slot(self, s: &mut Settings) -> &mut f32 {
        match self {
            Knob::Radius => &mut s.look.radius,
            Knob::Gap => &mut s.bar.gap,
            Knob::Tint => &mut s.look.tint,
            Knob::Size => &mut s.look.size,
            Knob::TaskAfter => &mut s.tasks.after,
            Knob::RestAfter => &mut s.rest.minutes,
            Knob::RestDim => &mut s.rest.dim,
            Knob::CoverReach => &mut s.cover.reach,
            Knob::CoverLate => &mut s.cover.late,
            Knob::LyricsLater => &mut s.lyrics.later,
            Knob::HideReach => &mut s.hide.reach,
            Knob::HideAfter => &mut s.hide.after,
        }
    }
    fn value(self, s: &Settings) -> f32 {
        match self {
            Knob::Radius => s.look.radius,
            Knob::Gap => s.bar.gap,
            Knob::Tint => s.look.tint,
            Knob::Size => s.look.size,
            Knob::TaskAfter => s.tasks.after,
            Knob::RestAfter => s.rest.minutes,
            Knob::RestDim => s.rest.dim,
            Knob::CoverReach => s.cover.reach,
            Knob::CoverLate => s.cover.late,
            Knob::LyricsLater => s.lyrics.later,
            Knob::HideReach => s.hide.reach,
            Knob::HideAfter => s.hide.after,
        }
    }
    pub fn share(self, s: &Settings) -> f32 {
        let (from, to, _) = self.range();
        (self.value(s) - from) / (to - from)
    }
    /// Its sign, its name and what it does.
    fn label(self) -> (Icon, &'static str, &'static str) {
        match self {
            Knob::Radius => (Icon::Corner, t("Redondeo", "Rounding"), t("De todas las esquinas", "Of every corner")),
            Knob::Gap => (Icon::Spacing, t("Separación", "Spacing"), t("Entre las islas", "Between islands")),
            Knob::Tint => (Icon::Moon, t("Oscuridad", "Darkness"), t("Del cristal", "Of the glass")),
            Knob::Size => (Icon::Size, t("Tamaño", "Size"), t("De toda la barra", "Of the whole bar")),
            Knob::TaskAfter => (Icon::Timer, t("Mínimo", "At least"), t("Lo que tarda menos no sale", "Shorter ones stay hidden")),
            Knob::RestAfter => (Icon::Timer, t("Tiempo", "Time"), t("Sin tocar el PC", "Without anybody there")),
            Knob::RestDim => (Icon::Sun, t("Atenuar", "Dim"), t("Lo que se oscurece", "How much darker")),
            Knob::CoverReach => (Icon::Size, t("Cuánto crece", "How much it grows"), t("Como mucho", "At most")),
            Knob::CoverLate => (Icon::Timer, t("Retraso", "Delay"), t("Solo con Bluetooth", "Only on Bluetooth")),
            Knob::LyricsLater => (Icon::Timer, t("Antes o después", "Earlier or later"), t("Si no va a la par", "If it is not in step")),
            Knob::HideReach => (Icon::Size, t("Zona", "Zone"), t("Lo cerca que debe estar el ratón", "How near the pointer has to come")),
            Knob::HideAfter => (Icon::Timer, t("Espera", "Wait"), t("Antes de esconderse", "Before it hides")),
        }
    }
    fn text(self, s: &Settings) -> String {
        let v = self.value(s);
        match self {
            Knob::Radius | Knob::Gap => format!("{v:.0}"),
            Knob::TaskAfter => format!("{v:.0} s"),
            Knob::RestAfter => format!("{v:.0} min"),
            Knob::HideReach => format!("{v:.0} px"),
            Knob::CoverLate => format!("{:.0} ms", v * 1000.0),
            // Not a zero with a minus.
            Knob::LyricsLater if v.abs() < 0.05 => t("A la par", "In step").into(),
            Knob::LyricsLater => format!("{v:+.1} s").replace('.', t(",", ".")).replace('-', "−"),
            Knob::HideAfter => format!("{v:.1} s").replace('.', t(",", ".")),
            Knob::Tint | Knob::Size | Knob::RestDim | Knob::CoverReach => format!("{:.0} %", v * 100.0),
        }
    }
}

const WIDE: f32 = 480.0;
/// Every page is as high as the longest one, so the tabs stay under the pointer.
const TALL: f32 = 466.0;
const ROW: f32 = 52.0;
const STEP: f32 = ROW + 4.0;
/// The same for those that are half as wide.
const TILE: f32 = 46.0;
/// Where the words of a row begin.
const WORDS: f32 = 46.0;

/// The ground of a row, its sign and its words. `right` is how much of it belongs to what is set there.
fn words(ui: &mut Ui, icon: Icon, title: &str, detail: &str, right: f32) {
    let (a, th) = (ui.area(), ui.t);
    ui.card(a);
    ui.icon(icon, rect(14.0, 0.0, 20.0, a.h), 19.0, th.text);
    let w = a.w - WORDS - right - 12.0;
    if detail.is_empty() {
        ui.text(title, rect(WORDS, 0.0, w, a.h), TextStyle::new(13.0, 500, th.text));
    } else {
        ui.text(title, rect(WORDS, a.cy() - 17.0, w, 18.0), TextStyle::new(13.0, 500, th.text));
        ui.text(detail, rect(WORDS, a.cy() + 1.0, w, 16.0), TextStyle::new(12.0, 400, th.dim));
    }
}
fn row(y: f32) -> Rect {
    rect(10.0, y, WIDE - 20.0, ROW)
}
type Labels = (&'static str, &'static str);

/// Several side by side in a well, one of which is chosen. What marks it glides from one to the other.
struct Tabs {
    names: Vec<(Option<Icon>, String, bool, Act)>,
    widths: Vec<f32>,
}
impl Tabs {
    fn even(names: Vec<(Option<Icon>, String, bool, Act)>, w: f32) -> Tabs {
        let widths = vec![(w - 2.0 * Self::PAD) / names.len().max(1) as f32; names.len()];
        Tabs { names, widths }
    }
    /// As wide as their words ask for, with the rest shared out.
    fn fair(cx: Cx, names: Vec<(Option<Icon>, String, bool, Act)>, w: f32) -> Tabs {
        let mut widths: Vec<f32> = names.iter().map(|n| cx.wide(&n.1, 13.0, 500) + if n.0.is_some() { 21.0 } else { 0.0 }).collect();
        let spare = (w - 2.0 * Self::PAD - widths.iter().sum::<f32>()) / names.len().max(1) as f32;
        widths.iter_mut().for_each(|x| *x += spare);
        Tabs { names, widths }
    }
    /// Between the well and what is in it.
    const PAD: f32 = 3.0;
    /// `on_card`: the well itself is drawn by somebody else.
    fn lay<'a>(self, page: &mut Page<'a>, t: &smoothly_core::theme::Theme, at: Rect, drawn: bool) {
        let r = t.r.card.min(at.h / 2.0);
        let inner = (r - Self::PAD).max(t.r.floor.min(r));
        if !drawn {
            page.ground(at, "well", move |ui| ui.p.fill(ui.area(), r, ui.t.fill));
        }
        let mut x = at.x + Self::PAD;
        for ((icon, name, on, act), w) in self.names.into_iter().zip(self.widths) {
            let a = rect(x, at.y + Self::PAD, w, at.h - 2.0 * Self::PAD);
            if on {
                page.live.push((a, Live::Thumb { well: at, radius: inner, soft: false }));
            }
            page.part(a, (icon, name.clone(), on), move |ui| {
                let (a, th) = (ui.area(), ui.t);
                let ink = if on { th.on_accent } else { th.text };
                let sign = if icon.is_some() { 21.0 } else { 0.0 };
                let wide = ui.p.measure(&name, 13.0, 500).ceil().min(a.w - sign - 8.0);
                let x = (a.w - wide - sign) / 2.0;
                if let Some(i) = icon {
                    ui.icon(i, rect(x, 0.0, 16.0, a.h), 16.0, ink);
                }
                ui.text(&name, rect(x + sign, 0.0, wide + 1.0, a.h), TextStyle::new(13.0, 500, ink));
                if on {
                    ui.quiet(a, act.clone(), &name);
                } else {
                    ui.zone(a, inner, act.clone(), &name);
                }
            });
            x += w;
        }
    }
}

fn choice<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, icon: Icon, (title, detail): Labels, all: Vec<(&'static str, bool, Choice)>) -> f32 {
    let widths: Vec<f32> = all.iter().map(|o| cx.wide(o.0, 13.0, 500) + 24.0).collect();
    let w = widths.iter().sum::<f32>() + 2.0 * Tabs::PAD;
    let at = row(y);
    let well = rect(at.right() - w - 10.0, at.y + 9.0, w, 34.0);
    page.ground(at, (title, detail, w as i32), move |ui| {
        words(ui, icon, title, detail, w);
        ui.p.fill(well.offset(-at.x, -at.y), ui.t.r.card.min(well.h / 2.0), ui.t.fill);
    });
    let names = all.into_iter().map(|(l, on, c)| (None, l.to_string(), on, Act::Choose(c))).collect();
    Tabs { names, widths }.lay(page, cx.t(), well, true);
    y + STEP
}
/// Between chips that are side by side.
const CHIP: f32 = 4.0;
/// Any of these can be on, each for itself.
fn several<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, icon: Icon, (title, detail): Labels, all: Vec<(&'static str, bool, Choice)>) -> f32 {
    let widths: Vec<f32> = all.iter().map(|o| cx.wide(o.0, 13.0, 500) + 24.0).collect();
    let w = widths.iter().sum::<f32>() + CHIP * (all.len() as f32 - 1.0);
    let at = row(y);
    page.ground(at, (title, detail, w as i32), move |ui| words(ui, icon, title, detail, w));
    let mut x = at.right() - w - 10.0;
    for ((name, on, c), w) in all.into_iter().zip(widths) {
        chip(page, rect(x, at.y + 9.0, w, 34.0), None, name, on, Act::Choose(c));
        x += w + CHIP;
    }
    y + STEP
}
fn chip<'a>(page: &mut Page<'a>, at: Rect, icon: Option<Icon>, name: &'static str, on: bool, act: Act) {
    page.part(at, (name, on), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        let r = th.r.card.min(a.h / 2.0);
        ui.p.fill(a, r, if on { th.accent } else { th.fill });
        let ink = if on { th.on_accent } else { th.text };
        match icon {
            Some(i) => ui.icon(i, a, 18.0, ink),
            None => ui.text(name, a, TextStyle::new(13.0, 500, ink).center()),
        }
        ui.zone(a, r, act.clone(), name);
    });
}
/// A row that is switched on or off, wherever it is clicked.
fn switch<'a>(cx: Cx<'a>, page: &mut Page<'a>, at: Rect, icon: Icon, (title, detail): Labels, on: bool, act: Act) {
    page.part(at, (icon, title, detail, on), move |ui| switch_ground(ui, icon, title, detail, on, act.clone()));
    page.live.push(switch_knob(cx, at, on));
}
/// Where the switch itself is in a row like that.
fn track(at: Rect) -> Rect {
    rect(at.w - 48.0, at.h / 2.0 - 10.0, 36.0, 20.0)
}
fn switch_ground(ui: &mut Ui, icon: Icon, title: &str, detail: &str, on: bool, act: Act) {
    let a = ui.area();
    words(ui, icon, title, detail, 46.0);
    ui.p.fill(track(a), ui.t.r.pill(10.0), if on { ui.t.accent } else { ui.t.fill });
    ui.zone(a, ui.t.r.card, act, title);
}
fn switch_knob(cx: Cx, at: Rect, on: bool) -> (Rect, Live) {
    let r = cx.t().r;
    let well = track(at).offset(at.x, at.y);
    let knob = rect(if on { well.right() - 17.0 } else { well.x + 3.0 }, well.y + 3.0, 14.0, 14.0);
    (knob, Live::Knob { well, radius: r.within(r.pill(10.0), 3.0), on })
}
/// The sign of one of several that exclude each other.
fn mark(ui: &mut Ui, ring: Rect, on: bool) {
    let r = ui.t.r.pill(9.0);
    if on {
        ui.p.fill(ring, r, ui.t.accent);
        ui.p.fill(ring.inset(5.0, 5.0), (r - 5.0).max(0.0), ui.t.on_accent);
    } else {
        ui.p.stroke(ring, r, 1.6, ui.t.dim);
    }
}
/// Two of these side by side.
fn half(i: usize, y: f32) -> Rect {
    let w = (WIDE - 24.0) / 2.0;
    rect(10.0 + (i % 2) as f32 * (w + 4.0), y + (i / 2) as f32 * TILE, w, TILE - 4.0)
}
fn knob<'a>(page: &mut Page<'a>, y: f32, k: Knob, s: &Settings) -> f32 {
    let (share, text) = (k.share(s), k.text(s));
    let (icon, title, detail) = k.label();
    page.part(row(y), (title, text.clone()), move |ui| {
        let a = ui.area();
        words(ui, icon, title, detail, 224.0);
        ui.track(rect(a.w - 224.0, 10.0, 160.0, 32.0), share, true, Act::Turn(k), title);
        ui.text(&text, rect(a.w - 62.0, 0.0, 48.0, a.h), TextStyle::new(13.0, 500, ui.t.text).right());
    });
    y + STEP
}
/// A button in the corner of a heading.
fn aside<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, label: &'static str, act: Act) {
    let w = cx.wide(label, 13.0, 500) + 20.0;
    page.part(rect(WIDE - 10.0 - w, y - 2.0, w, 26.0), label, move |ui| {
        ui.text(label, ui.area(), TextStyle::new(13.0, 500, ui.t.text).center());
        ui.zone(ui.area(), ui.t.r.card.min(13.0), act.clone(), label);
    });
}

pub fn called(i: Island) -> (Icon, &'static str) {
    match i {
        Island::Start => (Icon::Search, t("Inicio", "Start")),
        Island::Apps => (Icon::Apps, "Apps"),
        Island::Pill => (Icon::Music, t("Música y avisos", "Music and notices")),
        Island::Performance => (Icon::Pulse, t("Rendimiento", "Performance")),
        Island::Ai => (Icon::Burst, t("Asistentes de IA", "AI assistants")),
        Island::Custom => (Icon::Scene, t("Tu propia isla", "Your own island")),
        Island::Tray => (Icon::Up, t("Segundo plano", "Background apps")),
        Island::Language => (Icon::Language, t("Idioma del teclado", "Keyboard language")),
        Island::Controls => (Icon::Volume, t("Controles", "Controls")),
        Island::Clock => (Icon::Clock, t("Reloj", "Clock")),
        Island::Tools => (Icon::Tools, t("Herramientas", "Tools")),
        Island::Bubble => (Icon::Download, t("En curso", "In progress")),
        Island::Rest => (Icon::Moon, t("Reposo", "Rest")),
        Island::Desktop => (Icon::Desktop, t("Ver escritorio", "Show desktop")),
    }
}

fn look<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let look = &s.look;
    let now = look.accent().hex();
    const EACH: f32 = 28.0;
    let in_a_row = ACCENTS.len() / 2;
    page.part(Rect { h: ROW + EACH, ..row(y) }, now.clone(), move |ui| {
        let a = ui.area();
        let w = in_a_row as f32 * EACH;
        words(ui, Icon::Drop, t("Acento", "Accent"), t("Lo que resalta", "What stands out"), w);
        for (i, c) in ACCENTS.into_iter().enumerate() {
            let b = rect(a.w - 9.0 - w + (i % in_a_row) as f32 * EACH, 12.0 + (i / in_a_row) as f32 * EACH, EACH, EACH);
            let r = ui.t.r.pill(EACH / 2.0);
            if rgb(c).hex() == now {
                ui.p.stroke(b.inset(1.0, 1.0), (r - 1.0).max(0.0), 2.0, ui.t.text);
            }
            let r5 = (r - 5.0).max(ui.t.r.floor.min(r));
            ui.p.fill(b.inset(5.0, 5.0), r5, rgb(c));
            ui.p.stroke(b.inset(5.0, 5.0), r5, 1.0, Color::WHITE.alpha(0.18));
            ui.zone(b, r, Act::Choose(Choice::Accent(c)), t("Color de acento", "Accent colour"));
        }
    });
    y += STEP + EACH;
    y = knob(page, y, Knob::Radius, s);
    let glass = |l, g| (l, look.glass == g, Choice::Glass(g));
    y = choice(
        cx,
        page,
        y,
        Icon::Glass,
        (t("Cristal", "Glass"), t("Si se ve lo de detrás", "Whether it shows what is behind")),
        vec![glass(t("Translúcido", "Clear"), GlassKind::Live), glass(t("Sólido", "Solid"), GlassKind::Solid)],
    );
    y = knob(page, y, Knob::Tint, s);
    let feel = |l, f| (l, look.motion == f, Choice::Feel(f));
    y = choice(
        cx,
        page,
        y,
        Icon::Motion,
        (t("Movimiento", "Motion"), t("Cómo se abren las cosas", "How things open")),
        vec![feel(t("Elástico", "Springy"), Feel::Springy), feel(t("Calmado", "Calm"), Feel::Calm)],
    );
    let pace = |l, p| (l, look.speed == p, Choice::Pace(p));
    choice(
        cx,
        page,
        y,
        Icon::Timer,
        (t("Velocidad", "Speed"), t("De las animaciones", "Of the animations")),
        vec![pace(t("Suave", "Gentle"), Pace::Relaxed), pace("Normal", Pace::Normal), pace(t("Rápida", "Quick"), Pace::Snappy)],
    );
}

/// The islands in their order, with a link between any two that says whether they share one piece of glass.
fn order<'a>(page: &mut Page<'a>, y: f32, row: Row, screen: isize) -> f32 {
    const H: f32 = 48.0;
    let n = row.islands.len();
    let w = WIDE - 20.0;
    // Between them there is room for a link that can be hit.
    let token = ((w - 14.0 - (n as f32 - 1.0) * 16.0) / n as f32).clamp(24.0, 34.0).floor();
    let between = ((w - 14.0 - n as f32 * token) / n.saturating_sub(1).max(1) as f32).min(26.0);
    let all = n as f32 * token + (n as f32 - 1.0) * between;
    let left = ((w - all) / 2.0).round();
    let key: Vec<_> = row.blocks(|_| true);
    page.part(rect(10.0, y, w, H), (key, screen), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        ui.card(a);
        let top = (H - token) / 2.0;
        let r = th.r.inner.max(th.r.upto(11.0));
        let mut x = left;
        let blocks = row.blocks(|_| true);
        for (i, b) in blocks.iter().enumerate() {
            // One ground for all that are one.
            let wide = b.len() as f32 * token + (b.len() as f32 - 1.0) * between;
            ui.p.fill(rect(x, top, wide, token), r, th.fill);
            if b.len() > 1 {
                ui.p.stroke(rect(x, top, wide, token), r, 1.2, th.accent);
            }
            for (n, island) in b.iter().enumerate() {
                ui.icon(called(*island).0, rect(x, top, token, token), (token * 0.55).min(17.0), th.text);
                x += token;
                let next = b.get(n + 1).or_else(|| blocks.get(i + 1).map(|b| &b[0]));
                let Some(next) = next else { break };
                let joined = n + 1 < b.len();
                let link = rect(x, top, between, token);
                ui.icon(if joined { Icon::Link } else { Icon::Plus }, link, if joined { 15.0 } else { 12.0 }, if joined { th.accent } else { th.dim });
                let (from, to) = (called(*island).1, called(*next).1);
                let name = if joined { t(format!("Separar {from} y {to}"), format!("Part {from} and {to}")) } else { t(format!("Unir {from} y {to}"), format!("Join {from} and {to}")) };
                ui.zone(link.inset(-7.0, 0.0), th.r.upto(8.0), Act::Join(screen, *island, *next), &name);
                x += between;
            }
        }
    });
    y + H
}

fn islands<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let m = &cx.m;
    let screens = &m.controls.screens;
    let which = m.options.screen.unwrap_or(cx.screen);
    if screens.len() > 1 {
        let all = screens.iter().map(|s| (None, s.name.clone(), s.id == which, Act::SettingsFor(s.id))).collect();
        let at = rect(10.0, y, WIDE - 20.0, 34.0);
        Tabs::even(all, at.w).lay(page, cx.t(), at, false);
        y += 44.0;
    }
    let Some(s) = screens.iter().find(|s| s.id == which) else { return };
    let row = m.settings.row(&s.device, s.primary);
    let here = row.islands.clone();
    aside(cx, page, y, t("Restablecer", "Reset"), Act::Choose(Choice::UsualBar));
    y = heading(page, y, t("Cuáles se ven", "Which ones there are"));
    let own = m.settings.custom.is_set().then_some(Island::Custom);
    let mut all: Vec<Island> = Island::ALL.into_iter().chain(own).collect();
    all.sort();
    let n = all.len();
    for (i, island) in all.into_iter().enumerate() {
        let (icon, name) = called(island);
        switch(cx, page, half(i, y), icon, (name, ""), here.contains(&island), Act::Choose(Choice::Island(island)));
    }
    page.h += (n.div_ceil(2) as f32 - 4.0) * TILE;
    y += n.div_ceil(2) as f32 * TILE + 4.0;
    // What was pointed at says what it does, in place of the hint.
    let hint = t("Arrastra una isla sobre otra para unirlas, o entre dos para moverla.", "Drag an island onto another to join them, or between two to move it.");
    y = heading(page, y, t("Orden y uniones", "Order and joints"));
    y = order(page, y, row, s.id);
    page.part(rect(16.0, y + 5.0, WIDE - 32.0, 18.0), hint, move |ui| ui.text(hint, ui.area(), TextStyle::new(12.0, 400, ui.t.dim)));
}

/// Where the bar is on a screen that is drawn so large.
fn strip(a: Rect, d: Dock) -> Rect {
    const THICK: f32 = 5.0;
    const IN: f32 = 4.0;
    let size = (a.w, a.h);
    let (long, deep) = d.edge.turn(size);
    let w = ((long - 2.0 * IN) * if d.align == Align::Spread { 1.0 } else { 0.58 }).round();
    let x = match d.align {
        Align::Start => IN,
        Align::Center | Align::Spread => (long - w) / 2.0,
        Align::End => long - IN - w,
    };
    d.edge.stand(rect(x, deep - IN - THICK, w, THICK), size).offset(a.x, a.y)
}
/// All screens as they are arranged. Each has its bar where it stands, and is pressed where it should be.
fn docks<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) -> f32 {
    const H: f32 = 92.0;
    let m = cx.m;
    let screens = &m.controls.screens;
    let which = m.options.screen.unwrap_or(cx.screen);
    y = heading(page, y, t("Pulsa un borde para poner ahí la barra", "Press an edge to put the bar there"));
    let card = rect(10.0, y, WIDE - 20.0, H);
    page.ground(card, "card", |ui| ui.card(ui.area()));
    let (x0, y0) = screens.iter().fold((f32::MAX, f32::MAX), |a, s| (a.0.min(s.at.x), a.1.min(s.at.y)));
    let (x1, y1) = screens.iter().fold((f32::MIN, f32::MIN), |a, s| (a.0.max(s.at.right()), a.1.max(s.at.bottom())));
    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let q = ((card.w - 20.0) / w).min((H - 16.0) / h);
    let (left, top) = (card.cx() - w * q / 2.0, card.cy() - h * q / 2.0);
    for one in screens.iter() {
        let r = rect(left + (one.at.x - x0) * q, top + (one.at.y - y0) * q, one.at.w * q, one.at.h * q).inset(2.0, 2.0);
        let r = rect(r.x.round(), r.y.round(), r.w.round(), r.h.round());
        let on = one.id == which;
        let dock = m.settings.dock(&one.device, one.primary);
        let radius = cx.t().r.within(cx.t().r.card, 8.0).min(8.0);
        let wall = one.wall.clone();
        page.ground(r, wall.as_ref().map(|w| std::rc::Rc::as_ptr(w) as usize), move |ui| {
            let a = ui.area();
            match &wall {
                Some(w) => ui.p.image(w, a, radius, 1.0),
                None => ui.p.fill(a, radius, ui.t.solid),
            }
            ui.p.fill(a, radius, Color::BLACK.alpha(0.34));
        });
        page.live.push((strip(r, dock), Live::Thumb { well: r, radius: cx.t().r.upto(2.5), soft: false }));
        let (id, name) = (one.id, one.name.clone());
        page.part(r, (on, name.clone(), dock), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            ui.p.stroke(a, radius, if on { 2.0 } else { 1.0 }, if on { th.accent } else { Color::WHITE.alpha(0.24) });
            ui.text(&name, a.inset(12.0, 0.0), TextStyle::new(12.0, 600, Color::WHITE).center());
            ui.quiet(a, Act::SettingsFor(id), &name);
            // The middle belongs to the screen itself.
            let deep = (a.w.min(a.h) * 0.3).round();
            for edge in Edge::ALL {
                let size = (a.w, a.h);
                let (w, h) = edge.turn(size);
                let side = edge.stand(rect(deep, h - deep, w - 2.0 * deep, deep), size);
                let whither = match edge {
                    Edge::Bottom => t("abajo", "at the bottom"),
                    Edge::Top => t("arriba", "at the top"),
                    Edge::Left => t("a la izquierda", "on the left"),
                    Edge::Right => t("a la derecha", "on the right"),
                };
                ui.zone(side.inset(2.0, 2.0), radius.min(deep / 2.0), Act::Dock(id, edge), &format!("{name}: {whither}"));
            }
        });
    }
    y += H + 6.0;
    let Some(one) = screens.iter().find(|s| s.id == which) else { return y };
    let now = m.settings.dock(&one.device, one.primary).align;
    let all = [(Align::Start, t("Inicio", "Start")), (Align::Center, t("Centro", "Centre")), (Align::End, t("Final", "End")), (Align::Spread, t("Repartidas", "Spread out"))];
    let names = all.into_iter().map(|(a, name)| (None, name.to_string(), a == now, Act::Choose(Choice::Align(a)))).collect();
    let at = rect(10.0, y, WIDE - 20.0, 34.0);
    Tabs::fair(cx, names, at.w).lay(page, cx.t(), at, false);
    y + 42.0
}

fn bar<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    y = docks(cx, page, y);
    y = knob(page, y, Knob::Size, s);
    y = knob(page, y, Knob::Gap, s);
    switch(cx, page, half(0, y), Icon::Label, (t("Nombre de la app", "Name of the app"), ""), s.bar.app_name, Act::Choose(Choice::AppName));
    switch(cx, page, half(1, y), Icon::Motion, (t("Texto animado", "Moving text"), ""), s.look.marquee, Act::Choose(Choice::Marquee));
    y = heading(page, y + TILE + 2.0, t("Datos en la isla de rendimiento", "Numbers on the performance island"));
    // All alike, so they are read as one row.
    let each = (WIDE - 20.0 - 6.0 * 4.0) / 7.0;
    for (i, stat) in Stat::ALL.into_iter().enumerate() {
        let on = s.bar.stats.contains(&stat);
        let name = super::performance::short(stat);
        page.part(rect(10.0 + i as f32 * (each + 4.0), y, each, 36.0), (name, on), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            let r = th.r.card.min(18.0);
            ui.p.fill(a, r, if on { th.accent } else { th.fill });
            ui.text(name, a, TextStyle::new(12.0, 600, if on { th.on_accent } else { th.text }).center());
            ui.zone(a, r, Act::Choose(Choice::Stat(stat)), name);
        });
    }
}

/// What a tool is called.
pub fn tool(t_: Tool) -> (Icon, &'static str) {
    match t_ {
        Tool::Capture => (Icon::Area, t("Capturar", "Capture")),
        Tool::Record => (Icon::Record, t("Grabar", "Record")),
        Tool::Text => (Icon::Text, t("Copiar texto", "Copy text")),
        Tool::Color => (Icon::Pick, "Color"),
        Tool::Measure => (Icon::Rule, t("Medir", "Measure")),
        Tool::Zoom => (Icon::Zoom, t("Lupa", "Magnifier")),
        Tool::Code => (Icon::Qr, t("Código QR", "QR code")),
        Tool::Awake => (Icon::Cup, t("Despierto", "Stay awake")),
    }
}

/// Everything on this page is off or on as a whole first, and then in its details.
fn effects<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let m = &cx.m;
    let all = [
        (Effect::Tasks, t("Tareas", "Tasks")),
        (Effect::Rest, t("Reposo", "Rest")),
        (Effect::Cover, t("Portada", "Cover")),
        (Effect::Lyrics, t("Letra", "Lyrics")),
        (Effect::Hide, t("Ocultar", "Hide")),
        (Effect::Sound, t("Volumen", "Volume")),
        (Effect::Tools, t("Herramientas", "Tools")),
    ];
    let names = all.into_iter().map(|(e, name)| (None, name.to_string(), e == m.options.effect, Act::Effect(e))).collect();
    let at = rect(10.0, y, WIDE - 20.0, 34.0);
    Tabs::fair(cx, names, at.w).lay(page, cx.t(), at, false);
    y += 44.0;
    match m.options.effect {
        Effect::Tasks => in_progress(cx, page, y),
        Effect::Rest => at_rest(cx, page, y),
        Effect::Cover => cover(cx, page, y),
        Effect::Lyrics => lyrics(cx, page, y),
        Effect::Hide => hide(cx, page, y),
        Effect::Sound => volume(cx, page, y),
        Effect::Tools => tools(cx, page, y),
    }
}
fn in_progress<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let k = &s.tasks;
    let on = (t("Tareas en curso", "Tasks in progress"), t("Hasta dónde ha llegado lo que tarda", "How far along things are"));
    switch(cx, page, row(y), Icon::Download, on, k.on, Act::Choose(Choice::TasksOn));
    y += STEP;
    let place = |l, p| (l, k.place == p, Choice::TasksPlace(p));
    let names = (t("Dónde", "Where"), t("En su app o aparte", "In its app or apart"));
    y = choice(cx, page, y, Icon::Apps, names, vec![place(t("En la app", "In the app"), Spot::App), place(t("En burbuja", "In a bubble"), Spot::Bubble)]);
    y = knob(page, y, Knob::TaskAfter, s);
    let done = (t("Avisar al terminar", "Say when it is done"), t("Un momento, y se va", "For a moment, then it goes"));
    switch(cx, page, row(y), Icon::Check, done, k.done, Act::Choose(Choice::TasksDone));
    y = heading(page, y + STEP + 6.0, t("Qué se muestra", "What is shown"));
    let each = (WIDE - 20.0 - 3.0 * CHIP) / 4.0;
    for (i, work) in Work::ALL.into_iter().enumerate() {
        let name = match work {
            Work::Downloads => t("Descargas", "Downloads"),
            Work::Copies => t("Copias", "Copies"),
            Work::Agents => t("Asistentes", "Assistants"),
            Work::Builds => t("Lo demás", "The rest"),
        };
        chip(page, rect(10.0 + i as f32 * (each + CHIP), y, each, 36.0), None, name, k.shows.contains(&work), Act::Choose(Choice::TasksShow(work)));
    }
}
fn at_rest<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let r = &s.rest;
    let on = (t("Modo reposo", "Rest"), t("Sin nadie, la barra se recoge en una pieza", "With nobody there the bar becomes one piece"));
    switch(cx, page, row(y), Icon::Moon, on, r.on, Act::Choose(Choice::RestOn));
    y = knob(page, y + STEP, Knob::RestAfter, s);
    let shows = Glimpse::ALL.map(|g| {
        let name = match g {
            Glimpse::Music => t("Música", "Music"),
            Glimpse::Date => t("Fecha", "Date"),
            Glimpse::Notices => t("Avisos", "Notices"),
        };
        (name, r.shows.contains(&g), Choice::RestShow(g))
    });
    y = several(cx, page, y, Icon::Clock, (t("Qué se ve", "What is there"), t("Además de la hora", "Besides the time")), shows.to_vec());
    y = choice(cx, page, y, Icon::Desktop, (t("Monitores", "Screens"), ""), screens(r.screens, Choice::RestScreens));
    y = knob(page, y, Knob::RestDim, s);
    switch(cx, page, half(0, y), Icon::Film, (t("Respetar vídeos", "Not during films"), ""), r.waits_for_video, Act::Choose(Choice::RestVideo));
    switch(cx, page, half(1, y), Icon::Desktop, (t("Cuidar OLED", "Spare OLED"), ""), r.oled, Act::Choose(Choice::RestOled));
}
fn cover<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let c = &s.cover;
    let on = (t("Portada viva", "Living cover"), t("Respira con lo que suena", "It breathes with what plays"));
    switch(cx, page, row(y), Icon::Music, on, c.on, Act::Choose(Choice::CoverOn));
    y = knob(page, y + STEP, Knob::CoverReach, s);
    y = knob(page, y, Knob::CoverLate, s);
    switch(cx, page, half(0, y), Icon::Game, (t("Parar en juegos", "Not in games"), ""), c.rests_in_games, Act::Choose(Choice::CoverGames));
    switch(cx, page, half(1, y), Icon::Power, (t("Parar con batería", "Not on battery"), ""), c.rests_on_battery, Act::Choose(Choice::CoverBattery));
}
fn lyrics<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let l = &s.lyrics;
    let panel = (t("Letra en el panel", "Lyrics in the panel"), t("En el de la música, línea a línea", "In that of the music, line by line"));
    switch(cx, page, row(y), Icon::Lyrics, panel, l.agreed && l.panel, Act::Choose(Choice::LyricsPanel));
    let island = (t("Letra en la isla", "Lyrics on the island"), t("Lo que se canta, en lugar del título", "What is sung, in place of the title"));
    switch(cx, page, row(y + STEP), Icon::Bar, island, l.agreed && l.island, Act::Choose(Choice::LyricsIsland));
    y = knob(page, y + 2.0 * STEP, Knob::LyricsLater, s);
    let what = t(
        "Para buscarla, Smoothly envía el título, el artista y la duración a LRCLIB, un servicio gratuito. Solo lo hace si se ve la letra, y no guarda nada en el disco.",
        "To find them, Smoothly sends the title, the artist and the length to LRCLIB, a free service. It only does so while they are to be seen, and keeps nothing on the disk.",
    );
    page.part(rect(16.0, y + 6.0, WIDE - 32.0, 40.0), what, move |ui| ui.text(what, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).wrap()));
}
fn hide<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let h = &s.hide;
    let on = (t("Ocultar la barra", "Hide the bar"), t("Vuelve al acercar el ratón al borde", "It comes back when the pointer nears the edge"));
    switch(cx, page, row(y), Icon::Eye, on, h.on, Act::Choose(Choice::HideOn));
    y = knob(page, y + STEP, Knob::HideReach, s);
    y = knob(page, y, Knob::HideAfter, s);
    y = choice(cx, page, y, Icon::Desktop, (t("Monitores", "Screens"), ""), screens(h.screens, Choice::HideScreens));
    let notices = (t("Salir con los avisos", "Come out for notices"), t("Notificaciones y cambios de volumen", "Notifications and changes of the volume"));
    switch(cx, page, row(y), Icon::Bell, notices, h.notices, Act::Choose(Choice::HideNotices));
}
/// More than these there is no room for; a file can name any.
const OUTPUTS: usize = 9;
fn volume<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let (v, sound) = (&cx.m.settings.volume, &cx.m.controls.sound);
    let turns = |l, w| (l, v.wheel == w, Choice::Turns(w));
    y = heading(page, y, t("Al girar la rueda sobre la música", "When the wheel is turned over the music"));
    let names = (t("Cambia", "It changes"), t("Con Ctrl, lo contrario", "With Ctrl, the opposite"));
    y = choice(cx, page, y, Icon::Music, names, vec![turns(t("Toda la PC", "The whole PC"), Turns::All), turns(t("Lo que está sonando", "What is playing"), Turns::Playing)]);
    y = heading(page, y + 8.0, t("El volumen controla", "The volume is that of"));
    // One that is not there now leaves it to us.
    let chosen = sound.devices.iter().find(|d| d.id == v.output).map_or("", |d| &d.id);
    let auto = (String::new(), t("Automático", "Automatic").to_string(), t("Lo que oyes, también con Sonar", "What you hear, with Sonar too").to_string());
    let outputs = sound.devices.iter().take(OUTPUTS).map(|d| {
        let (name, of) = super::controls::output_name(&d.name);
        (d.id.clone(), name, of)
    });
    for (i, (id, name, detail)) in std::iter::once(auto).chain(outputs).enumerate() {
        let on = id == chosen;
        page.part(half(i, y), (id.clone(), name.clone(), detail.clone(), on), move |ui| {
            let a = ui.area();
            ui.card(a);
            mark(ui, rect(15.0, a.cy() - 9.0, 18.0, 18.0), on);
            let (w, col) = (a.w - WORDS - 10.0, ui.t);
            let whole = detail.is_empty();
            ui.text(&name, if whole { rect(WORDS, 0.0, w, a.h) } else { rect(WORDS, 4.0, w, 17.0) }, TextStyle::new(13.0, 500, col.text));
            if !whole {
                ui.text(&detail, rect(WORDS, 21.0, w, 16.0), TextStyle::new(12.0, 400, col.dim));
            }
            ui.zone(a, ui.t.r.card, Act::VolumeOf(id.clone()), &name);
        });
    }
}
/// Which screens something is for.
fn screens(now: Which, act: fn(Which) -> Choice) -> Vec<(&'static str, bool, Choice)> {
    [(t("Todos", "All"), Which::All), (t("Principal", "Main"), Which::Main), (t("Los demás", "Others"), Which::Others)].map(|(l, w)| (l, now == w, act(w))).to_vec()
}
fn tools<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let m = &cx.m;
    let k = &m.settings.tools;
    let which = m.options.screen.unwrap_or(cx.screen);
    let here = m.controls.screens.iter().find(|s| s.id == which).is_some_and(|s| m.settings.islands(&s.device, s.primary).contains(&Island::Tools));
    let on = (t("Isla Herramientas", "Tools island"), t("Capturas, colores, medidas y más", "Captures, colours, measures and more"));
    switch(cx, page, row(y), Icon::Tools, on, here, Act::Choose(Choice::Island(Island::Tools)));
    y += STEP;
    let wide = |n, w| (n, k.wide == w, Choice::ToolsWide(w));
    y = choice(cx, page, y, Icon::Bar, (t("En la barra", "On the bar"), ""), vec![wide(t("Solo el icono", "Just the icon"), false), wide(t("Con fijadas", "With pinned ones"), true)]);
    let keys = (t("Atajos", "Shortcuts"), t("Win + Mayús + una letra", "Win + Shift + a letter"));
    switch(cx, page, row(y), Icon::Key, keys, k.keys, Act::Choose(Choice::ToolKeys));
    y += STEP;
    let save = (t("Guardar capturas", "Keep captures"), t("En Imágenes, además de copiarlas", "In Pictures, besides copying them"));
    switch(cx, page, row(y), Icon::Picture, save, k.save, Act::Choose(Choice::ToolSave));
    y = heading(page, y + STEP + 6.0, t("Fijadas, tres como mucho", "Pinned, three at most"));
    let each = (WIDE - 20.0 - 7.0 * CHIP) / 8.0;
    for (i, one) in Tool::ALL.into_iter().enumerate() {
        let (icon, name) = tool(one);
        chip(page, rect(10.0 + i as f32 * (each + CHIP), y, each, 40.0), Some(icon), name, k.pinned.contains(&one), Act::Choose(Choice::ToolPin(one)));
    }
}

fn notices<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let n = &cx.m.settings.notices;
    let quiet = n.do_not_disturb;
    switch(
        cx,
        page,
        row(y),
        if quiet { Icon::Moon } else { Icon::Bell },
        (t("No molestar", "Do not disturb"), t("Se guardan en el calendario sin avisar", "Kept in the calendar without a word")),
        quiet,
        Act::Switch(Switch::DoNotDisturb),
    );
    y = heading(page, y + STEP + 8.0, t("Cómo se muestran", "How they are shown"));
    for (a, title, detail) in [
        (Alerts::Discreet, t("Discretas", "Discreet"), t("Una línea en la isla de música; al acercarte se abre", "A line in the music island that opens when you come near")),
        (Alerts::Full, t("Completas", "Full"), t("Una tarjeta entera sobre la barra", "A whole card above the bar")),
        (Alerts::Dot, t("Solo un punto", "Just a dot"), t("Junto al reloj, sin texto", "Next to the clock, without words")),
    ] {
        let on = n.alerts == a;
        page.part(row(y), (title, on), move |ui| {
            let (a_, th) = (ui.area(), ui.t);
            ui.card(a_);
            mark(ui, rect(15.0, a_.cy() - 9.0, 18.0, 18.0), on);
            let w = a_.w - WORDS - 12.0;
            ui.text(title, rect(WORDS, 9.0, w, 18.0), TextStyle::new(13.0, 500, th.text));
            ui.text(detail, rect(WORDS, 27.0, w, 16.0), TextStyle::new(12.0, 400, th.dim));
            ui.zone(a_, th.r.card, Act::Choose(Choice::Alerts(a)), title);
        });
        y += STEP;
    }
    let stay = |l, s: u8| (l, n.seconds.round() as u8 == s, Choice::Stay(s));
    y = choice(cx, page, y + 4.0, Icon::Timer, (t("Duración", "Duration"), t("Antes de irse", "Before they go")), vec![stay("3 s", 3), stay("5 s", 5), stay("10 s", 10)]);
    let badge = |l, b| (l, n.badges == b, Choice::Badges(b));
    let names = (t("En los iconos", "On the icons"), t("Lo que no has leído", "What you have not read"));
    choice(cx, page, y, Icon::Apps, names, vec![badge(t("Número", "Number"), Badge::Number), badge(t("Punto", "Dot"), Badge::Dot), badge(t("Nada", "Nothing"), Badge::Off)]);
}

fn system<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let lang = |label, l| (label, s.look.language == l, Choice::Language(l));
    y = choice(cx, page, y, Icon::Language, (t("Idioma", "Language"), ""), vec![lang("Español", Language::Es), lang("English", Language::En)]);
    y = choice(cx, page, y, Icon::Clock, (t("Reloj", "Clock"), ""), vec![("12 h", !s.clock.h24, Choice::H24(false)), ("24 h", s.clock.h24, Choice::H24(true))]);
    y = heading(page, y + 8.0, t("Arranque y teclas", "Startup and keys"));
    let all = [
        (Icon::Power, t("Iniciar con el PC", "Start with the PC"), cx.m.autostart, Choice::Autostart),
        (Icon::Key, t("Tecla Windows", "Windows key"), s.keys.win, Choice::WinKey),
        (Icon::Key, "Alt + Tab", s.keys.alt_tab, Choice::AltTab),
        (Icon::Volume, t("Teclas volumen", "Volume keys"), s.keys.volume, Choice::VolumeKeys),
    ];
    for (i, (icon, name, on, c)) in all.into_iter().enumerate() {
        switch(cx, page, half(i, y), icon, (name, ""), on, Act::Choose(c));
    }
    y += 2.0 * TILE;
    let own = Version::own();
    let state = match cx.m.update {
        State::Unknown => t(format!("Versión {own}"), format!("Version {own}")),
        State::Looking => t(format!("Versión {own}, buscando una nueva"), format!("Version {own}, looking for a new one")),
        State::Newest => t(format!("Versión {own}, es la última"), format!("Version {own}, the latest one")),
        State::Fetching(v) => t(format!("Descargando la versión {v}"), format!("Downloading version {v}")),
        State::Ready(v) => t(format!("La versión {v} está lista"), format!("Version {v} is ready")),
        State::Failed => t(format!("Versión {own}, sin conexión con GitHub"), format!("Version {own}, GitHub cannot be reached")),
    };
    let auto = s.updates.auto;
    page.part(row(y), (state.clone(), auto), move |ui| {
        switch_ground(ui, Icon::Download, t("Actualizaciones automáticas", "Automatic updates"), &state, auto, Act::Choose(Choice::Updates));
    });
    page.live.push(switch_knob(cx, row(y), auto));
    y += STEP + 6.0;
    let update = match cx.m.update {
        State::Ready(v) => t(format!("Actualizar a {v}"), format!("Update to {v}")),
        _ => t("Buscar versión", "Check for updates").to_string(),
    };
    let new = matches!(cx.m.update, State::Ready(_));
    let w = (WIDE - 28.0) / 3.0;
    let all =
        [(update, new, Act::Update), (t("Aspecto original", "Reset the look").into(), false, Act::Choose(Choice::UsualLook)), (t("Editar archivo", "Edit the file").into(), false, Act::EditSettings)];
    for (i, (label, first, act)) in all.into_iter().enumerate() {
        page.part(rect(10.0 + i as f32 * (w + 4.0), y, w, 36.0), (label.clone(), first), move |ui| ui.button(ui.area(), &label, first, act.clone()));
    }
}

pub fn panel(cx: Cx) -> Page {
    let mut page = Page::new(WIDE, TALL);
    let tab = cx.m.options.tab;
    let all = [
        (Tab::Look, Icon::Drop, t("Aspecto", "Look")),
        (Tab::Islands, Icon::Apps, t("Islas", "Islands")),
        (Tab::Bar, Icon::Bar, t("Barra", "Bar")),
        (Tab::Effects, Icon::Scene, t("Efectos", "Effects")),
        (Tab::Notices, Icon::Bell, t("Avisos", "Notices")),
        (Tab::System, Icon::Gear, t("Sistema", "System")),
    ];
    let names = all.into_iter().map(|(which, icon, name)| (Some(icon), name.to_string(), which == tab, Act::Tab(which))).collect();
    let at = rect(10.0, 10.0, WIDE - 20.0, 40.0);
    Tabs::fair(cx, names, at.w).lay(&mut page, cx.t(), at, false);
    const TOP: f32 = 60.0;
    match tab {
        Tab::Look => look(cx, &mut page, TOP),
        Tab::Islands => islands(cx, &mut page, TOP),
        Tab::Bar => bar(cx, &mut page, TOP),
        Tab::Effects => effects(cx, &mut page, TOP),
        Tab::Notices => notices(cx, &mut page, TOP),
        Tab::System => system(cx, &mut page, TOP),
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_bar_in_the_drawing_stands_where_the_real_one_does() {
        let a = rect(10.0, 20.0, 160.0, 90.0);
        for edge in Edge::ALL {
            for align in Align::ALL {
                let r = strip(a, Dock { edge, align });
                assert!(r.x >= a.x + 4.0 && r.y >= a.y + 4.0 && r.right() <= a.right() - 4.0 && r.bottom() <= a.bottom() - 4.0);
                assert_eq!(edge.turn((r.w, r.h)).1, 5.0);
            }
        }
        assert_eq!(strip(a, Dock { edge: Edge::Left, align: Align::Spread }), rect(14.0, 24.0, 5.0, 82.0));
        assert_eq!(strip(a, Dock { edge: Edge::Top, align: Align::Start }), rect(14.0, 24.0, 88.0, 5.0));
    }
    #[test]
    fn a_knob_goes_from_one_end_to_the_other_in_steps() {
        assert_eq!((Knob::Radius.at(0.0), Knob::Radius.at(0.51), Knob::Radius.at(2.0)), (0.0, 16.0, 32.0));
        assert_eq!((Knob::Size.at(0.0), Knob::Size.at(0.34), Knob::Size.at(1.0)), (0.75, 1.01, 1.5));
        let mut s = Settings::default();
        *Knob::Tint.slot(&mut s) = Knob::Tint.at(1.0);
        assert_eq!((s.look.tint, Knob::Tint.share(&s)), (0.95, 1.0));
    }
    #[test]
    fn the_usual_accent_is_one_of_those_on_offer() {
        assert!(ACCENTS.iter().any(|c| rgb(*c).hex() == Settings::default().look.accent().hex()));
    }
}
