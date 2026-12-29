//! The settings, as a panel. Everything takes effect while it is being changed.
use super::{heading, Cx};
use crate::act::{Act, Choice, Knob};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Page, Slider, Ui};
use smoothly_compose::TextStyle;
use smoothly_core::color::{rgb, Color};
use smoothly_core::settings::{Alerts, Feel, GlassKind, Island, Language, Settings};
use smoothly_core::theme::PANEL;
use smoothly_core::{rect, Rect};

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
    fn label(self) -> (Icon, &'static str) {
        match self {
            Knob::Radius => (Icon::Corner, t("Redondeo", "Rounding")),
            Knob::Gap => (Icon::Spacing, t("Separación", "Spacing")),
            Knob::Tint => (Icon::Moon, t("Oscuridad", "Darkness")),
            Knob::Size => (Icon::Size, t("Tamaño", "Size")),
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

/// One of a few, side by side in a well. The one that is chosen is light, like the full part of a slider.
fn choice<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, name: &'static str, all: Vec<(&'static str, bool, Choice)>) -> f32 {
    page.part(rect(16.0, y, 120.0, 32.0), name, move |ui| ui.text(name, ui.area(), TextStyle::new(13.0, 400, ui.t.text)));
    let widths: Vec<f32> = all.iter().map(|o| cx.wide(o.0, 13.0, 500) + 22.0).collect();
    let w = widths.iter().sum::<f32>() + 4.0;
    let key: Vec<_> = all.iter().map(|o| (o.0, o.1)).collect();
    page.part(rect(PANEL - 10.0 - w, y, w, 32.0), key, move |ui| {
        let r = ui.t.r.card.min(16.0);
        ui.p.fill(ui.area(), r, ui.t.fill);
        let mut x = 2.0;
        for ((label, on, c), w) in all.iter().zip(&widths) {
            let a = rect(x, 2.0, *w, 28.0);
            let r = (r - 2.0).max(ui.t.r.floor.min(r));
            if *on {
                ui.p.fill(a, r, ui.t.light);
            }
            ui.text(label, a, TextStyle::new(13.0, 500, if *on { ui.t.on_light } else { ui.t.text }).center());
            if *on {
                ui.quiet(a, Act::Choose(*c), label);
            } else {
                ui.zone(a, r, Act::Choose(*c), label);
            }
            x += w;
        }
    });
    y + 38.0
}

/// On or off, with its name to the left.
fn switch<'a>(page: &mut Page<'a>, at: Rect, name: &'static str, on: bool, c: Choice) {
    page.part(at, (name, on), move |ui: &mut Ui| {
        let (a, th) = (ui.area(), ui.t);
        ui.text(name, rect(6.0, 0.0, a.w - 50.0, a.h), TextStyle::new(13.0, 400, th.text));
        let track = rect(a.w - 42.0, a.cy() - 10.0, 36.0, 20.0);
        let r = th.r.pill(10.0);
        ui.p.fill(track, r, if on { th.accent } else { th.fill });
        let knob = rect(if on { track.right() - 17.0 } else { track.x + 3.0 }, track.y + 3.0, 14.0, 14.0);
        ui.p.fill(knob, (r - 3.0).max(0.0), if on { th.on_accent } else { th.text });
        ui.zone(a, th.r.card, Act::Choose(c), name);
    });
}

fn called(i: Island) -> &'static str {
    match i {
        Island::Start => t("Inicio", "Start"),
        Island::Apps => "Apps",
        Island::Pill => t("Música y avisos", "Music and notices"),
        Island::Performance => t("Rendimiento", "Performance"),
        Island::Ai => t("IA", "AI"),
        Island::Custom => t("Propia", "Custom"),
        Island::Controls => t("Controles", "Controls"),
        Island::Clock => t("Reloj", "Clock"),
    }
}
/// The islands of this screen: lit when they are there.
fn islands<'a>(cx: Cx<'a>, page: &mut Page<'a>, mut y: f32, here: &[Island]) -> f32 {
    let own = cx.m.settings.custom.is_set().then_some(Island::Custom);
    let mut all: Vec<Island> = Island::ALL.into_iter().chain(own).collect();
    all.sort();
    let mut x = 16.0;
    for i in all {
        let (name, on) = (called(i), here.contains(&i));
        let w = cx.wide(name, 13.0, 500) + 24.0;
        if x + w > PANEL - 10.0 {
            (x, y) = (16.0, y + 38.0);
        }
        page.part(rect(x, y, w, 32.0), (name, on), move |ui| {
            let a = ui.area();
            let r = ui.t.r.card.min(16.0);
            ui.p.fill(a, r, if on { ui.t.light } else { ui.t.fill });
            ui.text(name, a, TextStyle::new(13.0, 500, if on { ui.t.on_light } else { ui.t.text }).center());
            ui.zone(a, r, Act::Choose(Choice::Island(i)), name);
        });
        x += w + 6.0;
    }
    y + 38.0
}

pub fn panel(cx: Cx) -> Page {
    let s = &cx.m.settings;
    let mut page = Page::new(PANEL, 0.0);
    let half = (PANEL - 28.0) / 2.0;
    let mut y = heading(&mut page, 10.0, t("Aspecto", "Appearance"));
    for (i, k) in [Knob::Radius, Knob::Gap, Knob::Tint, Knob::Size].into_iter().enumerate() {
        let at = rect(10.0 + (i % 2) as f32 * (half + 8.0), y + (i / 2) as f32 * 44.0, half, 36.0);
        let (share, text) = (k.share(s), k.text(s));
        page.part(at, (text.clone(), i), move |ui| {
            let (icon, label) = k.label();
            ui.slider(ui.area(), Slider { icon, art: None, label, value: share, text: Some(&text) }, Act::Turn(k));
        });
    }
    y += 90.0;
    let each = (PANEL - 20.0) / ACCENTS.len() as f32;
    let now = s.look.accent().hex();
    for (i, c) in ACCENTS.into_iter().enumerate() {
        let on = rgb(c).hex() == now;
        page.part(rect(10.0 + i as f32 * each, y, each, 36.0), (c, on), move |ui| {
            let a = ui.area().center(30.0, 30.0);
            let r = ui.t.r.pill(15.0);
            if on {
                ui.p.stroke(a, r, 2.0, ui.t.text);
            }
            ui.p.fill(a.inset(5.0, 5.0), (r - 5.0).max(ui.t.r.floor.min(r)), rgb(c));
            ui.p.stroke(a.inset(5.0, 5.0), (r - 5.0).max(ui.t.r.floor.min(r)), 1.0, Color::WHITE.alpha(0.18));
            ui.zone(a, r, Act::Choose(Choice::Accent(c)), t("Color de acento", "Accent colour"));
        });
    }
    y += 44.0;
    let look = &s.look;
    let glass = |g| (look.glass == g, Choice::Glass(g));
    let one = |label, (on, c): (bool, Choice)| (label, on, c);
    y = choice(cx, &mut page, y, t("Cristal", "Glass"), vec![one(t("Translúcido", "Clear"), glass(GlassKind::Live)), one(t("Sólido", "Solid"), glass(GlassKind::Solid))]);
    let feel = |f| (look.motion == f, Choice::Feel(f));
    y = choice(cx, &mut page, y, t("Movimiento", "Motion"), vec![one(t("Elástico", "Springy"), feel(Feel::Springy)), one(t("Calmado", "Calm"), feel(Feel::Calm))]);
    let alerts = |a| (s.notices.alerts == a, Choice::Alerts(a));
    y = choice(
        cx,
        &mut page,
        y,
        t("Avisos", "Notices"),
        vec![one(t("Discretos", "Discreet"), alerts(Alerts::Discreet)), one(t("Completos", "Full"), alerts(Alerts::Full)), one(t("Punto", "Dot"), alerts(Alerts::Dot))],
    );
    y = choice(cx, &mut page, y, t("Reloj", "Clock"), vec![one("12 h", (!s.clock.h24, Choice::H24(false))), one("24 h", (s.clock.h24, Choice::H24(true)))]);
    let lang = |l| (look.language == l, Choice::Language(l));
    y = choice(cx, &mut page, y, t("Idioma", "Language"), vec![one("Español", lang(Language::Es)), one("English", lang(Language::En))]);
    if let Some(s) = cx.m.controls.screens.iter().find(|s| s.id == cx.screen) {
        y = page.rule(y - 6.0);
        let name = if cx.m.controls.screens.len() > 1 { t("Islas de esta pantalla", "Islands on this screen") } else { t("Islas", "Islands") };
        y = heading(&mut page, y, name);
        y = islands(cx, &mut page, y - 2.0, &cx.m.settings.islands(&s.device, s.primary));
    }
    y = page.rule(y - 6.0);
    y = heading(&mut page, y, t("Teclas y arranque", "Keys and startup"));
    let all = [
        (t("Tecla Windows", "Windows key"), s.keys.win, Choice::WinKey),
        ("Alt + Tab", s.keys.alt_tab, Choice::AltTab),
        (t("Volumen", "Volume"), s.keys.volume, Choice::VolumeKeys),
        (t("Iniciar con el PC", "Start with the PC"), cx.m.autostart, Choice::Autostart),
    ];
    for (i, (name, on, c)) in all.into_iter().enumerate() {
        switch(&mut page, rect(10.0 + (i % 2) as f32 * (half + 8.0), y - 4.0 + (i / 2) as f32 * 38.0, half, 36.0), name, on, c);
    }
    y += 80.0;
    page.h = y;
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
