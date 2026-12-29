//! The settings, as a panel. Everything takes effect while it is being changed.
use super::{heading, Cx};
use crate::act::{Act, Choice, Knob, Switch, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Page, Ui};
use smoothly_compose::TextStyle;
use smoothly_core::color::{rgb, Color};
use smoothly_core::settings::{Alerts, Feel, GlassKind, Island, Language, Settings};
use smoothly_core::{rect, Rect};

#[derive(Default)]
pub struct Options {
    pub tab: Tab,
    /// Whose islands they are about. Not there: those of the screen the panel is on.
    pub screen: Option<isize>,
}

/// Accents that are easy to tell apart and can be read on dark glass.
pub const ACCENTS: [u32; 9] = [0xfacc15, 0xfb923c, 0xf87171, 0xf472b6, 0xc084fc, 0x818cf8, 0x38bdf8, 0x34d399, 0xf3f2ef];

impl Knob {
    /// From, to, and the step it moves in.
    fn range(self) -> (f32, f32, f32) {
        match self {
            Knob::Radius => (0.0, 32.0, 1.0),
            Knob::Gap => (0.0, 24.0, 1.0),
            Knob::Tint => (0.3, 0.95, 0.01),
            Knob::Size => (0.75, 1.5, 0.05),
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
        }
    }
    fn value(self, s: &Settings) -> f32 {
        match self {
            Knob::Radius => s.look.radius,
            Knob::Gap => s.bar.gap,
            Knob::Tint => s.look.tint,
            Knob::Size => s.look.size,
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
        }
    }
    fn text(self, s: &Settings) -> String {
        let v = self.value(s);
        match self {
            Knob::Radius | Knob::Gap => format!("{v:.0}"),
            Knob::Tint | Knob::Size => format!("{:.0} %", v * 100.0),
        }
    }
}

const WIDE: f32 = 440.0;
/// Every page is as high as the longest one, so the tabs stay under the pointer.
const TALL: f32 = 402.0;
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

/// One of a few, side by side in a well. The one that is chosen is light, like the full part of a slider.
fn well(ui: &mut Ui, at: Rect, all: &[(&'static str, bool, Act)], widths: &[f32]) {
    let r = ui.t.r.card.min(at.h / 2.0);
    ui.p.fill(at, r, ui.t.fill);
    let mut x = at.x + 2.0;
    for ((label, on, act), w) in all.iter().zip(widths) {
        let a = rect(x, at.y + 2.0, *w, at.h - 4.0);
        let r = (r - 2.0).max(ui.t.r.floor.min(r));
        if *on {
            ui.p.fill(a, r, ui.t.light);
        }
        ui.text(label, a, TextStyle::new(13.0, 500, if *on { ui.t.on_light } else { ui.t.text }).center());
        if *on {
            ui.quiet(a, act.clone(), label);
        } else {
            ui.zone(a, r, act.clone(), label);
        }
        x += w;
    }
}
fn choice<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, icon: Icon, (title, detail): Labels, all: Vec<(&'static str, bool, Choice)>) -> f32 {
    let all: Vec<_> = all.into_iter().map(|(l, on, c)| (l, on, Act::Choose(c))).collect();
    let widths: Vec<f32> = all.iter().map(|o| cx.wide(o.0, 13.0, 500) + 24.0).collect();
    let w = widths.iter().sum::<f32>() + 4.0;
    page.part(row(y), (title, detail, all.iter().map(|o| (o.0, o.1)).collect::<Vec<_>>()), move |ui| {
        words(ui, icon, title, detail, w);
        well(ui, rect(ui.area().w - w - 10.0, 10.0, w, 32.0), &all, &widths);
    });
    y + STEP
}
/// On or off.
fn toggle(ui: &Ui, right: f32, cy: f32, on: bool) {
    let th = ui.t;
    let track = rect(right - 36.0, cy - 10.0, 36.0, 20.0);
    let r = th.r.pill(10.0);
    ui.p.fill(track, r, if on { th.accent } else { th.fill });
    let knob = rect(if on { track.right() - 17.0 } else { track.x + 3.0 }, track.y + 3.0, 14.0, 14.0);
    ui.p.fill(knob, (r - 3.0).max(0.0), if on { th.on_accent } else { th.text });
}
/// A row that is switched on or off, wherever it is clicked.
fn switch(page: &mut Page, at: Rect, icon: Icon, (title, detail): Labels, on: bool, act: Act) {
    page.part(at, (icon, title, detail, on), move |ui| {
        let a = ui.area();
        words(ui, icon, title, detail, 46.0);
        toggle(ui, a.w - 12.0, a.cy(), on);
        ui.zone(a, ui.t.r.card, act.clone(), title);
    });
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

fn called(i: Island) -> (Icon, &'static str) {
    match i {
        Island::Start => (Icon::Search, t("Inicio", "Start")),
        Island::Apps => (Icon::Apps, "Apps"),
        Island::Pill => (Icon::Music, t("Música y avisos", "Music and notices")),
        Island::Performance => (Icon::Pulse, t("Rendimiento", "Performance")),
        Island::Ai => (Icon::Burst, t("Asistentes de IA", "AI assistants")),
        Island::Custom => (Icon::Scene, t("Tu propia isla", "Your own island")),
        Island::Tray => (Icon::Up, t("Segundo plano", "Background apps")),
        Island::Controls => (Icon::Volume, t("Controles", "Controls")),
        Island::Clock => (Icon::Clock, t("Reloj", "Clock")),
    }
}

fn look<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let s = &cx.m.settings;
    let look = &s.look;
    let now = look.accent().hex();
    page.part(row(y), now.clone(), move |ui| {
        const EACH: f32 = 28.0;
        let a = ui.area();
        let w = ACCENTS.len() as f32 * EACH;
        words(ui, Icon::Drop, t("Acento", "Accent"), t("Lo que resalta", "What stands out"), w);
        for (i, c) in ACCENTS.into_iter().enumerate() {
            let b = rect(a.w - 9.0 - w + i as f32 * EACH, 12.0, EACH, EACH);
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
    y += STEP;
    y = knob(page, y, Knob::Radius, s);
    y = knob(page, y, Knob::Size, s);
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
    choice(
        cx,
        page,
        y,
        Icon::Motion,
        (t("Movimiento", "Motion"), t("Cómo se abren las cosas", "How things open")),
        vec![feel(t("Elástico", "Springy"), Feel::Springy), feel(t("Calmado", "Calm"), Feel::Calm)],
    );
}

fn bar<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let m = &cx.m;
    let screens = &m.controls.screens;
    let which = m.options.screen.unwrap_or(cx.screen);
    if screens.len() > 1 {
        let all: Vec<_> = screens.iter().map(|s| (s.name.clone(), s.id == which, s.id)).collect();
        page.part(rect(10.0, y, WIDE - 20.0, 32.0), &all, {
            let all = all.clone();
            move |ui| {
                let (a, th) = (ui.area(), ui.t);
                let r = th.r.card.min(16.0);
                ui.p.fill(a, r, th.fill);
                let w = (a.w - 4.0) / all.len() as f32;
                for (i, (name, on, id)) in all.iter().enumerate() {
                    let b = rect(2.0 + i as f32 * w, 2.0, w, 28.0);
                    if *on {
                        ui.p.fill(b, (r - 2.0).max(0.0), th.light);
                    }
                    ui.text(name, b.inset(6.0, 0.0), TextStyle::new(13.0, 500, if *on { th.on_light } else { th.text }).center());
                    ui.zone(b, (r - 2.0).max(0.0), Act::SettingsFor(*id), name);
                }
            }
        });
        y += 42.0;
    }
    let Some(s) = screens.iter().find(|s| s.id == which) else { return };
    let here = m.settings.islands(&s.device, s.primary);
    aside(cx, page, y, t("Restablecer", "Reset"), Act::Choose(Choice::UsualBar));
    y = heading(page, y, t("Islas", "Islands"));
    let own = m.settings.custom.is_set().then_some(Island::Custom);
    let mut all: Vec<Island> = Island::ALL.into_iter().chain(own).collect();
    all.sort();
    let n = all.len();
    for (i, island) in all.into_iter().enumerate() {
        let (icon, name) = called(island);
        switch(page, half(i, y), icon, (name, ""), here.contains(&island), Act::Choose(Choice::Island(island)));
    }
    page.h += (n.div_ceil(2) as f32 - 4.0) * TILE;
    y += n.div_ceil(2) as f32 * TILE;
    let hint = t("Para cambiar su orden, arrástralas en la propia barra.", "To change their order, drag them on the bar itself.");
    page.part(rect(16.0, y, WIDE - 32.0, 18.0), hint, move |ui| ui.text(hint, ui.area(), TextStyle::new(12.0, 400, ui.t.dim)));
    knob(page, y + 24.0, Knob::Gap, &m.settings);
}

fn notices<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32) {
    let n = &cx.m.settings.notices;
    let quiet = n.do_not_disturb;
    switch(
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
            let ring = rect(15.0, a_.cy() - 9.0, 18.0, 18.0);
            let r = th.r.pill(9.0);
            if on {
                ui.p.fill(ring, r, th.accent);
                ui.p.fill(ring.inset(5.0, 5.0), (r - 5.0).max(0.0), th.on_accent);
            } else {
                ui.p.stroke(ring, r, 1.6, th.dim);
            }
            let w = a_.w - WORDS - 12.0;
            ui.text(title, rect(WORDS, 9.0, w, 18.0), TextStyle::new(13.0, 500, th.text));
            ui.text(detail, rect(WORDS, 27.0, w, 16.0), TextStyle::new(12.0, 400, th.dim));
            ui.zone(a_, th.r.card, Act::Choose(Choice::Alerts(a)), title);
        });
        y += STEP;
    }
    let stay = |l, s: u8| (l, n.seconds.round() as u8 == s, Choice::Stay(s));
    choice(cx, page, y + 4.0, Icon::Timer, (t("Duración", "Duration"), t("Antes de irse", "Before they go")), vec![stay("3 s", 3), stay("5 s", 5), stay("10 s", 10)]);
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
        (Icon::Volume, t("Teclas de volumen", "Volume keys"), s.keys.volume, Choice::VolumeKeys),
    ];
    for (i, (icon, name, on, c)) in all.into_iter().enumerate() {
        switch(page, half(i, y), icon, (name, ""), on, Act::Choose(c));
    }
    y += 2.0 * TILE + 10.0;
    let w = (WIDE - 24.0) / 2.0;
    for (i, (label, act)) in
        [(t("Restablecer aspecto", "Reset the look"), Act::Choose(Choice::UsualLook)), (t("Abrir archivo de ajustes", "Open the settings file"), Act::EditSettings)].into_iter().enumerate()
    {
        page.part(rect(10.0 + i as f32 * (w + 4.0), y, w, 36.0), label, move |ui| ui.button(ui.area(), label, false, act.clone()));
    }
}

pub fn panel(cx: Cx) -> Page {
    let mut page = Page::new(WIDE, TALL);
    let tab = cx.m.options.tab;
    page.part(rect(10.0, 10.0, WIDE - 20.0, 40.0), tab, move |ui| {
        let (a, th) = (ui.area(), ui.t);
        ui.p.fill(a, th.r.card, th.fill);
        let all = [
            (Tab::Look, Icon::Drop, t("Aspecto", "Look")),
            (Tab::Bar, Icon::Bar, t("Barra", "Bar")),
            (Tab::Notices, Icon::Bell, t("Avisos", "Notices")),
            (Tab::System, Icon::Settings, t("Sistema", "System")),
        ];
        let w = (a.w - 6.0) / all.len() as f32;
        let r = (th.r.card - 3.0).max(th.r.floor);
        for (i, (which, icon, name)) in all.into_iter().enumerate() {
            let b = rect(3.0 + i as f32 * w, 3.0, w, 34.0);
            let on = which == tab;
            let ink = if on { th.on_light } else { th.text };
            if on {
                ui.p.fill(b, r, th.light);
            }
            let wide = ui.p.measure(name, 13.0, 500).ceil();
            let x = b.x + (b.w - wide - 24.0) / 2.0;
            ui.icon(icon, rect(x, b.y, 17.0, b.h), 17.0, ink);
            ui.text(name, rect(x + 24.0, b.y, wide + 1.0, b.h), TextStyle::new(13.0, 500, ink));
            if on {
                ui.quiet(b, Act::Tab(which), name);
            } else {
                ui.zone(b, r, Act::Tab(which), name);
            }
        }
    });
    const TOP: f32 = 60.0;
    match tab {
        Tab::Look => look(cx, &mut page, TOP),
        Tab::Bar => bar(cx, &mut page, TOP),
        Tab::Notices => notices(cx, &mut page, TOP),
        Tab::System => system(cx, &mut page, TOP),
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_knob_goes_from_one_end_to_the_other_in_steps() {
        assert_eq!((Knob::Radius.at(0.0), Knob::Radius.at(0.51), Knob::Radius.at(2.0)), (0.0, 16.0, 32.0));
        assert_eq!((Knob::Size.at(0.0), Knob::Size.at(0.34), Knob::Size.at(1.0)), (0.75, 1.0, 1.5));
        let mut s = Settings::default();
        *Knob::Tint.slot(&mut s) = Knob::Tint.at(1.0);
        assert_eq!((s.look.tint, Knob::Tint.share(&s)), (0.95, 1.0));
    }
    #[test]
    fn the_usual_accent_is_one_of_those_on_offer() {
        assert!(ACCENTS.iter().any(|c| rgb(*c).hex() == Settings::default().look.accent().hex()));
    }
}
