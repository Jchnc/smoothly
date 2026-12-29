//! Start: what to go on with, the apps, and one field that searches, calculates and opens.
use super::{apps::Apps, pages, Cx};
use crate::act::{Act, Panel, PowerAct};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Art, Live, Page};
use smoothly_compose::TextStyle;
use smoothly_core::color::rgb;
use smoothly_core::commands::{Command, Step};
use smoothly_core::edit::TextBox;
use smoothly_core::habits::Habits;
use smoothly_core::settings::Settings;
use smoothly_core::theme::{BAR, BUTTON, ISLAND_PAD, START};
use smoothly_core::{calc, rect, search, Rect};
use smoothly_platform::files;

/// Tiles in the grid, and how many stand in a row.
pub const TILES: usize = 12;
const ROW: usize = 6;
/// Results besides the search on the web.
const RESULTS: usize = 6;

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Recent {
    pub name: String,
    pub path: String,
}
impl Recent {
    /// The last two folders it is in say enough.
    fn place(&self) -> String {
        let dir = self.path.rsplit_once('\\').map_or("", |p| p.0);
        let parts: Vec<&str> = dir.split('\\').collect();
        parts[parts.len().saturating_sub(2)..].join("\\")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    App(String),
    /// A file or an address.
    Open(String),
    /// The result of a calculation, to be copied.
    Copy(String),
    Command(Command),
    Power(PowerAct),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub below: String,
    pub goal: Goal,
    pub icon: Option<Icon>,
}

/// What the computer can do with itself, in Spanish and in English. Both are understood.
const POWER: [(PowerAct, Icon, &str, &str); 6] = [
    (PowerAct::Lock, Icon::Lock, "Bloquear", "Lock"),
    (PowerAct::Sleep, Icon::Moon, "Suspender", "Sleep"),
    (PowerAct::Hibernate, Icon::Moon, "Hibernar", "Hibernate"),
    (PowerAct::SignOut, Icon::Power, "Cerrar sesión", "Sign out"),
    (PowerAct::Restart, Icon::Power, "Reiniciar", "Restart"),
    (PowerAct::ShutDown, Icon::Power, "Apagar", "Shut down"),
];
/// Whether it closes what is open.
pub fn asks_first(p: PowerAct) -> bool {
    matches!(p, PowerAct::SignOut | PowerAct::Restart | PowerAct::ShutDown)
}
const THIS_PC: &str = "shell:MyComputerFolder";
const SETTINGS: &str = "ms-settings:";
/// Whether the foot says what it is while the pointer is on it.
pub fn is_told(a: &Act) -> bool {
    match a {
        Act::Open(what) => what == THIS_PC || what == SETTINGS,
        Act::TaskManager | Act::Power(PowerAct::Lock | PowerAct::Ask) => true,
        _ => false,
    }
}

/// What a command does, in words.
fn told(c: &Command) -> String {
    let switched = |on: bool, (es, end): (&str, char), en: &str| t(format!("{es} {}activad{end}", if on { "" } else { "des" }), format!("{en} {}", if on { "on" } else { "off" }));
    let share = |v: f32| (v * 100.0).round();
    let one = |s: &Step| match s {
        Step::Open(what) | Step::Run(what, _) => format!("{} {}", t("abrir", "open"), what.rsplit(['\\', '/']).find(|p| !p.is_empty()).unwrap_or(what)),
        Step::Volume(v) => format!("{} {} %", t("volumen", "volume"), share(*v)),
        Step::Brightness(v) => format!("{} {} %", t("brillo", "brightness"), share(*v)),
        Step::DoNotDisturb(v) => switched(*v, ("no molestar", 'o'), "do not disturb"),
        Step::NightLight(v) => switched(*v, ("luz nocturna", 'a'), "night light"),
        Step::Microphone(v) => switched(*v, ("micrófono", 'o'), "microphone"),
    };
    let all = c.parsed().iter().map(one).collect::<Vec<_>>().join(" · ");
    let mut letters = all.chars();
    letters.next().map(|f| f.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

pub struct Start {
    pub field: TextBox,
    /// The best first.
    pub hits: Vec<Hit>,
    pub at: usize,
    pub recent: Vec<Recent>,
    /// What the index of Windows found for what is typed.
    pub files: Vec<files::Hit>,
    /// Apps by how much they are used.
    pub used: Vec<String>,
    pub habits: Habits,
    /// How this PC writes numbers: decimals with a comma, thousands with points.
    pub comma: bool,
    pub points: bool,
    /// All apps instead of those used most.
    pub all: bool,
    /// The foot asks how to leave.
    pub asks: bool,
    pub hibernates: bool,
    /// What the pointer is on in the foot.
    pub said: Option<String>,
}
impl Default for Start {
    fn default() -> Self {
        Start {
            field: TextBox::new(""),
            hits: vec![],
            at: 0,
            recent: vec![],
            files: vec![],
            used: vec![],
            habits: Default::default(),
            comma: false,
            points: false,
            all: false,
            asks: false,
            hibernates: false,
            said: None,
        }
    }
}

impl Start {
    pub fn clear(&mut self) {
        self.field = TextBox::new("");
        self.hits.clear();
        self.files.clear();
        self.at = 0;
    }
    /// What is looked for.
    pub fn query(&self) -> String {
        self.field.display_text().trim().to_string()
    }
    pub fn step(&mut self, up: bool) {
        let last = self.hits.len().saturating_sub(1);
        self.at = if up { (self.at + 1).min(last) } else { self.at.saturating_sub(1) };
    }
    /// Look again for what the field says.
    pub fn look(&mut self, apps: &Apps, settings: &Settings) {
        self.at = 0;
        self.files.clear();
        self.hits = self.find(apps, settings);
    }
    /// The same question, now that more is known. What was chosen stays chosen.
    pub fn look_again(&mut self, apps: &Apps, settings: &Settings) {
        let was = self.hits.get(self.at).map(|h| h.goal.clone());
        self.hits = self.find(apps, settings);
        self.at = was.and_then(|g| self.hits.iter().position(|h| h.goal == g)).unwrap_or(0);
    }
    fn find(&self, apps: &Apps, settings: &Settings) -> Vec<Hit> {
        let q = self.query();
        let q = q.as_str();
        if q.is_empty() {
            return vec![];
        }
        let lifts = self.habits.lifts(q);
        let mut found: Vec<(i32, Hit)> = vec![];
        for a in &apps.installed {
            let by_name = search::score(q, &a.name);
            let Some(s) = by_name.max(search::program_score(q, &a.target)) else { continue };
            // Between names that fit equally well the one that is used more is meant.
            let used = self.used.iter().position(|u| *u == a.id).map_or(0, |i| 40 - (i as i32).min(39));
            let lift = lifts.get(a.id.as_str()).copied().unwrap_or(0);
            found.push((s + used + lift, Hit { name: a.name.clone(), below: t("Aplicación", "App").into(), goal: Goal::App(a.id.clone()), icon: None }));
        }
        for r in &self.recent {
            if let Some(s) = search::score_exact(q, &r.name) {
                found.push((s - 30, Hit { name: r.name.clone(), below: r.place(), goal: Goal::Open(r.path.clone()), icon: None }));
            }
        }
        for c in settings.commands() {
            // One that does nothing we understand is not worth showing. No slips: it acts at once.
            if let Some(s) = search::score_exact(q, &c.name).filter(|_| !c.parsed().is_empty()) {
                found.push((s + 20, Hit { name: c.name.clone(), below: told(&c), goal: Goal::Command(c), icon: Some(Icon::Scene) }));
            }
        }
        for (s, name, page) in pages::find(q) {
            // An app of the same name is meant first.
            found.push((s - 20, Hit { name: name.into(), below: t("Configuración de Windows", "Windows settings").into(), goal: Goal::Open(page), icon: Some(Icon::Gear) }));
        }
        for (p, icon, es, en) in POWER.into_iter().filter(|p| self.hibernates || p.0 != PowerAct::Hibernate) {
            if let Some(s) = search::score_exact(q, es).max(search::score_exact(q, en)) {
                let below = if asks_first(p) { t("Este equipo, pregunta antes", "This PC, asks first") } else { t("Este equipo", "This PC") };
                found.push((s - 20, Hit { name: t(es, en).into(), below: below.into(), goal: Goal::Power(p), icon: Some(icon) }));
            }
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        let mut out: Vec<Hit> = vec![];
        if let Some(v) = calc::eval(q, self.comma, self.points) {
            let v = calc::show(v, self.comma);
            out.push(Hit { below: t("Resultado, Entrar lo copia", "Result, Enter copies it").into(), goal: Goal::Copy(v.clone()), name: v, icon: Some(Icon::Calculator) });
        }
        if let Some(url) = search::as_url(q) {
            out.push(Hit { name: q.into(), below: t("Abrir la página", "Open the page").into(), goal: Goal::Open(url), icon: Some(Icon::Web) });
        }
        if let Some((site, url)) = search::shortcut(q) {
            let what = q.split_once(char::is_whitespace).map_or("", |p| p.1).trim().to_string();
            out.push(Hit { name: what, below: t(format!("Buscar en {site}"), format!("Search {site}")), goal: Goal::Open(url), icon: Some(Icon::Search) });
        }
        out.extend(found.into_iter().map(|f| f.1));
        // Files come after everything else, but two of them always have their place.
        let files = self.files.iter().filter(|f| !self.recent.iter().any(|r| r.path == f.path)).collect::<Vec<_>>();
        out.truncate(RESULTS - files.len().min(2));
        for f in files {
            let r = Recent { name: f.name.clone(), path: f.path.clone() };
            out.push(Hit { below: r.place(), name: r.name, goal: Goal::Open(r.path), icon: None });
        }
        out.truncate(RESULTS);
        let url = format!("https://www.google.com/search?q={}", search::encode(q));
        out.push(Hit { name: t(format!("Buscar “{q}”"), format!("Search “{q}”")), below: t("En la web", "On the web").into(), goal: Goal::Open(url), icon: Some(Icon::Search) });
        out
    }
    /// The apps in the grid: those used most that are not on the bar already.
    pub fn tiles(&self, apps: &Apps, settings: &Settings) -> Vec<String> {
        let bar = apps.pins(settings.bar.pins.as_ref());
        let known = |id: &&String| apps.installed.iter().any(|a| a.id == **id) && !bar.contains(id);
        let mut out: Vec<String> = self.used.iter().filter(known).take(TILES).cloned().collect();
        for a in &apps.installed {
            if out.len() >= TILES {
                break;
            }
            if !out.contains(&a.id) && !bar.contains(&a.id) {
                out.push(a.id.clone());
            }
        }
        out
    }
}

/// The mark of the program: four tiles, one of them lit.
pub fn island(cx: Cx) -> Page {
    let mut page = Page::new(BAR, BAR);
    let open = cx.open(Panel::Start);
    page.part(rect(ISLAND_PAD, ISLAND_PAD, BUTTON, BUTTON), open, move |ui| {
        let (a, th) = (ui.area(), ui.t);
        if open {
            ui.p.fill(a, th.r.button, th.open);
        }
        let k = 18.0 / 24.0;
        let turned = if open { [(13.0, 13.0), (3.0, 13.0), (13.0, 3.0), (3.0, 3.0)] } else { [(3.0, 3.0), (13.0, 3.0), (3.0, 13.0), (13.0, 13.0)] };
        for (i, (x, y)) in turned.into_iter().enumerate() {
            let q = rect(9.0 + x * k, 9.0 + y * k, 8.0 * k, 8.0 * k);
            ui.p.fill(q, th.r.upto(2.4 * k), if i == 3 { th.accent } else { th.text });
        }
        ui.zone(a, th.r.button, Act::Toggle(Panel::Start), t("Inicio", "Start"));
    });
    page
}

const FIELD: f32 = 46.0;
const TEXT_X: f32 = 14.0 + 18.0 + 11.0;

fn field<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) {
    let f = &cx.m.start.field;
    let a = rect(10.0, y, START - 20.0, FIELD);
    let shown = f.display_text();
    let (before, room) = (f.before(f.display_caret()), a.w - TEXT_X - 14.0);
    let wide = |s: &str| if s.is_empty() { 0.0 } else { cx.fonts.measure(s, 15.0, 400, None).0 };
    // Long texts move along, so that the caret stays in sight.
    let shift = (wide(&before) - room + 2.0).max(0.0);
    let (from, to) = f.selection();
    let chosen = (from != to && !f.composing()).then(|| (wide(&f.before(from)), wide(&f.before(to))));
    page.part(a, (shown.clone(), from, to, f.display_caret()), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        ui.p.fill(a, th.r.card, th.text.alpha(0.09));
        ui.p.stroke(a, th.r.card, 1.5, th.accent);
        ui.icon(Icon::Search, rect(14.0, 0.0, 18.0, a.h), 18.0, th.text);
        let words = rect(TEXT_X, 0.0, room, a.h);
        if shown.is_empty() {
            // Room for the caret in front of it.
            ui.text(t("Buscar, calcular o abrir", "Search, calculate or open"), rect(TEXT_X + 4.0, 0.0, room, a.h), TextStyle::new(15.0, 400, th.dim));
        } else {
            ui.p.clip(words);
            if let Some((x0, x1)) = chosen {
                ui.p.fill(rect(TEXT_X + x0 - shift, 12.0, x1 - x0, a.h - 24.0), th.r.upto(3.0), th.accent.alpha(0.35));
            }
            ui.text(&shown, rect(TEXT_X - shift, 0.0, 4000.0, a.h), TextStyle::new(15.0, 400, th.text));
            ui.p.unclip();
        }
        ui.quiet(a, Act::Field, t("Buscar", "Search"));
    });
    let x = (a.x + TEXT_X + wide(&before) - shift).round();
    page.live.push((rect(x, y + 14.0, 1.5, 18.0), Live::Caret));
}

fn hit<'a>(cx: Cx<'a>, page: &mut Page<'a>, at: Rect, i: usize, h: &'a Hit) {
    let chosen = cx.m.start.at == i;
    let art = match (&h.icon, &h.goal) {
        (Some(i), _) => Art::Tile(*i, rgb(0x43474a)),
        (None, Goal::App(id) | Goal::Open(id) | Goal::Copy(id)) => cx.m.pictures.art(id),
        (None, Goal::Command(_) | Goal::Power(_)) => Art::Tile(Icon::Scene, rgb(0x43474a)),
    };
    let words = |y: f32| rect(at.x + 52.0, at.y + y, at.w - 66.0, 18.0);
    let long = [cx.pass(page, words(5.0), &h.name, TextStyle::new(13.0, 500, cx.t().text), chosen, None), cx.pass(page, words(23.0), &h.below, TextStyle::new(13.0, 400, cx.t().dim), chosen, None)];
    page.part(at, (chosen, art.key(), &h.name, &h.below, long), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        if chosen {
            ui.p.fill(a, th.r.card, th.fill);
        }
        ui.art(&art, rect(6.0, 6.0, 34.0, 34.0), th.r.inner);
        if !long[0] {
            ui.text(&h.name, rect(52.0, 5.0, a.w - 66.0, 18.0), TextStyle::new(13.0, 500, th.text));
        }
        if !long[1] {
            ui.text(&h.below, rect(52.0, 23.0, a.w - 66.0, 18.0), TextStyle::new(13.0, 400, th.dim));
        }
        ui.zone(a, th.r.card, Act::Result(i), &h.name);
    });
}

/// Every app by its name, in two columns.
fn all<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    const ROW: f32 = 44.0;
    let y = super::heading(page, y, t("Todas las apps", "All apps"));
    let mut apps: Vec<_> = cx.m.apps.installed.iter().map(|a| (search::plain(&a.name), a)).collect();
    apps.sort_by(|a, b| a.0.cmp(&b.0));
    let each = (START - 20.0) / 2.0;
    for (i, (_, app)) in apps.iter().enumerate() {
        let (art, name, id) = (cx.m.pictures.art(&app.id), app.name.as_str(), app.id.clone());
        let at = rect(10.0 + (i % 2) as f32 * each, y + (i / 2) as f32 * ROW, each, ROW);
        let over = cx.over(&Act::Launch(id.clone()));
        let passes = cx.pass_scrolled(page, rect(at.x + 50.0, at.y, each - 62.0, ROW), name, TextStyle::new(13.0, 400, cx.t().text), over);
        page.scrolled(at, (art.key(), name, &app.id, passes), move |ui| {
            let a = ui.area();
            ui.art(&art, rect(10.0, 8.0, 28.0, 28.0), ui.t.r.upto(8.0));
            if !passes {
                ui.text(name, rect(50.0, 0.0, a.w - 62.0, a.h), TextStyle::new(13.0, 400, ui.t.text));
            }
            ui.zone(a.inset(1.0, 1.0), ui.t.r.button, Act::Launch(id.clone()), name);
        });
    }
    let inner = apps.len().div_ceil(2) as f32 * ROW;
    // On a low screen fewer are seen at once.
    let seen = inner.min(9.0 * ROW).min((cx.tall - 260.0).max(3.0 * ROW));
    page.scroll = Some((rect(10.0, y, START - 20.0, seen), inner));
    y + seen + 10.0
}

/// What Windows has at hand, and how to leave.
fn foot<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) {
    let m = &cx.m.start;
    let (left, w, h) = (10.0, START - 20.0, 36.0);
    let close = rect(left + w - h, y, h, h);
    if m.asks {
        let ways: Vec<_> = POWER.iter().filter(|p| p.0 != PowerAct::Lock && (m.hibernates || p.0 != PowerAct::Hibernate)).map(|p| (p.0, t(p.2, p.3))).collect();
        // Longer words get more room.
        let wide: Vec<f32> = ways.iter().map(|p| cx.wide(p.1, 13.0, 600)).collect();
        let spare = (w - h - ways.len() as f32 * 6.0 - wide.iter().sum::<f32>()) / ways.len() as f32;
        let mut x = left;
        for ((act, name), wide) in ways.into_iter().zip(wide) {
            page.part(rect(x, y, wide + spare, h), name, move |ui| ui.button(ui.area(), name, false, Act::Power(act)));
            x += wide + spare + 6.0;
        }
        return page.part(close, "x", |ui| ui.round(Icon::Close, ui.area(), 18.0, Act::Power(PowerAct::Cancel), t("Cancelar", "Cancel")));
    }
    let (icon, label) = if m.all { (Icon::Left, t("Volver", "Back")) } else { (Icon::Apps, t("Todas las apps", "All apps")) };
    let chip = 38.0 + cx.wide(label, 13.0, 500) + 14.0;
    // While something is looked for there is nothing it could change.
    if m.hits.is_empty() {
        page.part(rect(left, y, chip, h), label, move |ui| {
            let a = ui.area();
            ui.p.fill(a, ui.t.r.pill(h / 2.0), ui.t.fill);
            ui.icon(icon, rect(12.0, 0.0, 18.0, h), 18.0, ui.t.text);
            ui.text(label, rect(38.0, 0.0, a.w - 46.0, h), TextStyle::new(13.0, 500, ui.t.text));
            ui.zone(a, ui.t.r.pill(h / 2.0), Act::AllApps, label);
        });
    }
    let at_hand = [
        (Icon::Disk, Act::Open(THIS_PC.into()), t("Este equipo", "This PC")),
        (Icon::Gear, Act::Open(SETTINGS.into()), t("Configuración de Windows", "Windows settings")),
        (Icon::Pulse, Act::TaskManager, t("Administrador de tareas", "Task Manager")),
        (Icon::Lock, Act::Power(PowerAct::Lock), t("Bloquear", "Lock")),
        (Icon::Power, Act::Power(PowerAct::Ask), t("Apagar o reiniciar", "Shut down or restart")),
    ];
    let mut x = left + w - at_hand.len() as f32 * 40.0 + 4.0;
    if let Some(said) = &m.said {
        page.part(rect(left + chip + 8.0, y, x - left - chip - 16.0, h), said, move |ui| ui.text(said, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).right()));
    }
    for (icon, act, name) in at_hand {
        page.part(rect(x, y, h, h), icon, move |ui| ui.round(icon, ui.area(), 18.0, act.clone(), name));
        x += 40.0;
    }
}

pub fn panel(cx: Cx) -> Page {
    let m = &cx.m.start;
    let mut page = Page::new(START, 0.0);
    let w = START - 20.0;
    let mut y = 10.0;
    if !m.hits.is_empty() {
        // The best is nearest to the field.
        for (i, h) in m.hits.iter().enumerate().rev() {
            hit(cx, &mut page, rect(10.0, y, w, 46.0), i, h);
            y += 48.0;
        }
        y += 10.0;
    } else if m.all {
        y = all(cx, &mut page, y);
    } else {
        if !m.recent.is_empty() {
            y = super::heading(&mut page, y, t("Seguir con", "Continue with"));
            let each = (w - 16.0) / 3.0;
            for (i, r) in m.recent.iter().take(3).enumerate() {
                let picture = cx.m.pictures.get(&format!("preview:{}", r.path));
                let key = picture.as_ref().map(|p| std::rc::Rc::as_ptr(p) as usize);
                let place = r.place();
                let x = 10.0 + i as f32 * (each + 8.0);
                let over = cx.over(&Act::Open(r.path.clone()));
                let long = [
                    cx.pass(&mut page, rect(x + 10.0, y + 98.0, each - 20.0, 18.0), &r.name, TextStyle::new(13.0, 500, cx.t().text), over, None),
                    cx.pass(&mut page, rect(x + 10.0, y + 116.0, each - 20.0, 16.0), &place, TextStyle::new(12.0, 400, cx.t().dim), over, None),
                ];
                page.part(rect(x, y, each, 140.0), (key, r, long), move |ui| {
                    let (a, th) = (ui.area(), ui.t);
                    ui.p.fill(a, th.r.card, th.text.alpha(0.07));
                    let pic = rect(6.0, 6.0, a.w - 12.0, 86.0);
                    match &picture {
                        // A picture fills its place. An icon in the middle of a ground is not stretched.
                        Some(p) if p.w.max(p.h) > 100 && p.w as f32 / p.h as f32 > 0.4 => ui.p.image(p, pic, th.r.inner, 1.0),
                        other => {
                            ui.p.fill(pic, th.r.inner, th.card);
                            match other {
                                Some(p) => ui.p.image_fit(p, pic.center(48.0, 48.0), 1.0),
                                None => ui.icon(Icon::Document, pic, 26.0, th.dim),
                            }
                        }
                    }
                    if !long[0] {
                        ui.text(&r.name, rect(10.0, 98.0, a.w - 20.0, 18.0), TextStyle::new(13.0, 500, th.text));
                    }
                    if !long[1] {
                        ui.text(&place, rect(10.0, 116.0, a.w - 20.0, 16.0), TextStyle::new(12.0, 400, th.dim));
                    }
                    ui.zone(a, th.r.card, Act::Open(r.path.clone()), &r.name);
                });
            }
            y = page.rule(y + 140.0);
        }
        let tiles = m.tiles(&cx.m.apps, &cx.m.settings);
        let each = w / ROW as f32;
        for (i, id) in tiles.iter().enumerate() {
            let (c, r) = (i % ROW, i / ROW);
            let (art, name, id) = (cx.m.pictures.art(id), cx.m.apps.name(id), id.clone());
            let (x, y) = (10.0 + c as f32 * each, y + r as f32 * 93.0);
            let over = cx.over(&Act::Launch(id.clone()));
            let passes = cx.pass(&mut page, rect(x + 5.0, y + 65.0, each - 10.0, 17.0), &name, TextStyle::new(12.0, 400, cx.t().text), over, None);
            page.part(rect(x, y, each, 91.0), (art.key(), name.clone(), id.clone(), passes), move |ui| {
                let (a, th) = (ui.area(), ui.t);
                ui.art(&art, rect((a.w - 48.0) / 2.0, 10.0, 48.0, 48.0), th.r.upto(14.0));
                if !passes {
                    ui.text(&name, rect(3.0, 65.0, a.w - 6.0, 17.0), TextStyle::new(12.0, 400, th.text).center());
                }
                ui.zone(a, th.r.card, Act::Launch(id.clone()), &name);
            });
        }
        if !tiles.is_empty() {
            y += tiles.len().div_ceil(ROW) as f32 * 93.0 + 10.0;
        }
    }
    field(cx, &mut page, y);
    y += FIELD + 10.0;
    foot(cx, &mut page, y);
    page.h = y + 46.0;
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use smoothly_core::removal::Remove;
    use smoothly_platform::apps::App;
    fn apps() -> Apps {
        let a = |id: &str, name: &str| App { id: id.into(), name: name.into(), target: format!("C:\\{id}.exe"), shared: false, place: String::new(), remove: Remove::default() };
        Apps { installed: vec![a("calc", "Calculadora"), a("chrome", "Google Chrome"), a("cal", "Calendario")], ..Default::default() }
    }
    fn names(s: &Start) -> Vec<&str> {
        s.hits.iter().map(|h| h.name.as_str()).collect()
    }
    #[test]
    fn the_app_that_is_used_comes_first_and_the_web_last() {
        let mut s = Start { used: vec!["cal".into()], ..Default::default() };
        s.field.set("cal");
        s.look(&apps(), &Settings::default());
        assert_eq!(names(&s), ["Calendario", "Calculadora", "Buscar “cal”"]);
        s.field.set("  ");
        s.look(&apps(), &Settings::default());
        assert!(s.hits.is_empty());
    }
    #[test]
    fn leaving_is_found_in_both_languages() {
        let mut s = Start::default();
        for (typed, p) in [("apagar", PowerAct::ShutDown), ("restart", PowerAct::Restart), ("cerrar ses", PowerAct::SignOut), ("bloq", PowerAct::Lock)] {
            s.field.set(typed);
            s.look(&apps(), &Settings::default());
            assert_eq!(s.hits[0].goal, Goal::Power(p));
        }
        s.field.set("hibernar");
        s.look(&apps(), &Settings::default());
        assert!(!s.hits.iter().any(|h| matches!(h.goal, Goal::Power(_))));
    }
    #[test]
    fn it_calculates_and_opens_addresses() {
        let mut s = Start::default();
        s.field.set("12*4");
        s.look(&apps(), &Settings::default());
        assert_eq!((s.hits[0].name.as_str(), &s.hits[0].goal), ("48", &Goal::Copy("48".into())));
        s.field.set("github.com/rust-lang");
        s.look(&apps(), &Settings::default());
        assert_eq!(s.hits[0].goal, Goal::Open("https://github.com/rust-lang".into()));
    }
    #[test]
    fn commands_are_found_and_say_what_they_do() {
        let mut s = Start::default();
        s.field.set("noche");
        s.look(&apps(), &Settings::default());
        assert_eq!((s.hits[0].name.as_str(), s.hits[0].below.as_str()), ("Noche", "No molestar activado · luz nocturna activada · volumen 20 %"));
        assert!(matches!(&s.hits[0].goal, Goal::Command(c) if c.steps.len() == 3));
        let none = Settings { commands: Some(vec![Command { name: "Noche".into(), steps: vec!["dance".into()] }]), ..Default::default() };
        s.look(&apps(), &none);
        assert_eq!(s.hits.len(), 1);
    }
    #[test]
    fn files_come_later_and_move_nothing_that_was_there() {
        let mut s = Start::default();
        s.field.set("cal");
        s.look(&apps(), &Settings::default());
        let before = s.hits.clone();
        s.step(true);
        let file = |n: &str| files::Hit { name: n.into(), path: format!("C:\\{n}"), folder: false };
        s.files = vec![file("cal.txt"), file("calor.pdf"), file("local.md")];
        s.look_again(&apps(), &Settings::default());
        assert_eq!((s.at, &s.hits[..2]), (1, &before[..2]));
        assert!(s.hits.len() <= RESULTS + 1 && s.hits.iter().filter(|h| matches!(&h.goal, Goal::Open(p) if p.starts_with("C:"))).count() >= 2);
        s.look(&apps(), &Settings::default());
        assert_eq!(s.hits, before);
    }
    #[test]
    fn the_selection_stays_within_the_list() {
        let mut s = Start::default();
        s.step(true);
        assert_eq!(s.at, 0);
        s.field.set("cal");
        s.look(&apps(), &Settings::default());
        (0..9).for_each(|_| s.step(true));
        assert_eq!(s.at, 2);
        s.step(false);
        assert_eq!(s.at, 1);
    }
    #[test]
    fn files_are_told_by_their_last_folders() {
        let r = |p: &str| Recent { name: String::new(), path: p.into() }.place();
        assert_eq!([r"F:\smoothly\PLAN.md", r"C:\Users\x\Pictures\a.png"].map(r), [r"F:\smoothly", r"x\Pictures"]);
    }
}
