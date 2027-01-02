//! The settings, as a panel. Everything takes effect while it is being changed.
//!
//! Every page is a list of [`Bit`]s, which know their name, what they do and how they are set. The same lists are
//! searched, so nothing can be set that cannot be found.
use super::parts::Field;
use super::{Cx, Model};
use crate::act::{Act, Choice, Knob, Panel, Switch, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Live, Page, Ui};
use smoothly_compose::TextStyle;
use smoothly_core::color::{rgb, Color};
use smoothly_core::edit::TextBox;
use smoothly_core::settings::{Alerts, Align, Badge, Dock, Edge, Feel, Frame, GlassKind, Glimpse, Island, Language, Look, Outline, Pace, Perch, Row, Settings, Spot, Stat, Tool, Turns, Which, Work};
use smoothly_core::update::{State, Version};
use smoothly_core::{rect, search, theme::ACCENTS, Rect};

pub struct Options {
    pub tab: Tab,
    /// What is being looked for among all settings.
    pub field: TextBox,
    /// Whose islands they are about. Not there: those of the screen the panel is on.
    pub screen: Option<isize>,
    /// The panel they were opened from. They come out of the same island.
    pub from: Option<Panel>,
}
impl Default for Options {
    fn default() -> Self {
        Options { tab: Tab::default(), field: TextBox::new(""), screen: None, from: None }
    }
}

/// The page about an island. Not there: it has nothing of its own to be set.
pub fn about(i: Island) -> Option<Tab> {
    match i {
        Island::Apps | Island::Bubble => Some(Tab::Apps),
        Island::Pill => Some(Tab::Music),
        Island::Performance => Some(Tab::Performance),
        Island::Tools => Some(Tab::Tools),
        Island::Clock => Some(Tab::System),
        Island::Rest => Some(Tab::Rest),
        _ => None,
    }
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

/// How wide the list of pages is, and what is set on one of them.
const SIDE: f32 = 172.0;
const W: f32 = 460.0;
const X: f32 = 10.0 + SIDE + 12.0;
const WIDE: f32 = X + W + 10.0;
/// Every page is as high as the list of them, so nothing moves away from under the pointer. What is longer scrolls.
const TALL: f32 = 532.0;
/// Where what is on a page begins, below its name.
const TOP: f32 = 54.0;
const ROW: f32 = 48.0;
/// Between two rows.
const SPACE: f32 = 5.0;
/// Where the words of a row begin.
const WORDS: f32 = 46.0;
/// How far in the ones are that only matter while the one above is on.
const KID: f32 = 18.0;

/// The ground of a row, its sign and its words. `right` is how much of it belongs to what is set there.
fn words(ui: &mut Ui, icon: Icon, title: &str, detail: &str, right: f32) {
    let (a, th) = (ui.area(), ui.t);
    ui.card(a);
    // In one that is higher, what is set there is below them.
    let h = if right > 0.0 { a.h } else { a.h.min(ROW) };
    ui.icon(icon, rect(14.0, 0.0, 20.0, h), 19.0, th.text);
    let w = a.w - WORDS - right - 12.0;
    if detail.is_empty() {
        ui.text(title, rect(WORDS, 0.0, w, h), TextStyle::new(13.0, 500, th.text));
    } else {
        ui.text(title, rect(WORDS, h / 2.0 - 17.0, w, 18.0), TextStyle::new(13.0, 500, th.text));
        ui.text(detail, rect(WORDS, h / 2.0 + 1.0, w, 16.0), TextStyle::new(12.0, 400, th.dim));
    }
}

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

/// Where the switch itself is in a row like that.
fn track(at: Rect) -> Rect {
    rect(at.w - 48.0, at.h / 2.0 - 10.0, 36.0, 20.0)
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

/// One of several: its name, whether it is chosen, and what chooses it.
type One = (String, bool, Act);
fn one(name: &str, on: bool, c: Choice) -> One {
    (name.to_string(), on, Act::Choose(c))
}
/// How something is set.
enum How {
    Switch(bool, Act),
    /// One that excludes the others.
    Of(Vec<One>),
    /// Each for itself.
    Any(Vec<One>),
    /// The same with signs instead of words.
    Signs(Vec<(Icon, One)>),
    /// A row that is one of several.
    Mark(bool, Act),
    Turn(Knob),
    Accent,
    Do(Vec<One>),
    /// It is on another page.
    Go(Tab),
}
struct Item {
    icon: Icon,
    title: String,
    detail: String,
    /// Other words for it.
    also: &'static str,
    kid: bool,
    /// The page with more about it.
    more: Option<Tab>,
    how: How,
}
impl Item {
    fn new(icon: Icon, title: &str, detail: &str, how: How) -> Item {
        Item { icon, title: title.into(), detail: detail.into(), also: "", kid: false, more: None, how }
    }
    fn also(mut self, words: &'static str) -> Item {
        self.also = words;
        self
    }
}
enum Bit {
    Head(&'static str),
    Item(Item),
    /// A few lines that explain something.
    Note(&'static str),
    Screens,
    Docks,
    Order,
}
/// What a page is made of, in its order.
#[derive(Default)]
struct List {
    bits: Vec<Bit>,
    /// Also what does not matter at the moment.
    all: bool,
}
impl List {
    fn head(&mut self, text: &'static str) {
        self.bits.push(Bit::Head(text));
    }
    fn add(&mut self, i: Item) {
        self.bits.push(Bit::Item(i));
    }
    fn knob(&mut self, k: Knob) {
        self.add(knob(k));
    }
    fn switch(&mut self, icon: Icon, title: &str, detail: &str, on: bool, c: Choice) {
        self.add(Item::new(icon, title, detail, How::Switch(on, Act::Choose(c))));
    }
    /// What only matters while `on`.
    fn under(&mut self, on: bool, add: impl FnOnce(&mut List)) {
        if !on && !self.all {
            return;
        }
        let from = self.bits.len();
        add(self);
        for b in &mut self.bits[from..] {
            if let Bit::Item(i) = b {
                i.kid = true;
            }
        }
    }
}
fn knob(k: Knob) -> Item {
    let (icon, title, detail) = k.label();
    Item::new(icon, title, detail, How::Turn(k))
}
/// Which screens something is for.
fn screens(now: Which, act: fn(Which) -> Choice) -> Item {
    let all = [(t("Todos", "All"), Which::All), (t("Principal", "Main"), Which::Main), (t("Los demás", "Others"), Which::Others)];
    Item::new(Icon::Desktop, t("Monitores", "Screens"), "", How::Of(all.map(|(l, w)| one(l, now == w, act(w))).to_vec()))
}

fn look(s: &Settings, l: &mut List) {
    let look = &s.look;
    l.add(Item::new(Icon::Drop, t("Acento", "Accent"), t("Lo que resalta", "What stands out"), How::Accent).also(t("color tema", "color theme")));
    l.add(knob(Knob::Radius).also(t("esquinas bordes", "corners round")));
    let glass = |n, g| one(n, look.glass == g, Choice::Glass(g));
    let how = How::Of(vec![glass(t("Translúcido", "Clear"), GlassKind::Live), glass(t("Sólido", "Solid"), GlassKind::Solid)]);
    l.add(Item::new(Icon::Glass, t("Cristal", "Glass"), t("Si se ve lo de detrás", "Whether it shows what is behind"), how).also(t("transparencia fondo", "transparency background")));
    l.add(knob(Knob::Tint).also(t("transparencia opacidad", "transparency opacity")));
    l.head(t("Animaciones", "Animations"));
    let feel = |n, f| one(n, look.motion == f, Choice::Feel(f));
    let how = How::Of(vec![feel(t("Elástico", "Springy"), Feel::Springy), feel(t("Calmado", "Calm"), Feel::Calm)]);
    l.add(Item::new(Icon::Motion, t("Movimiento", "Motion"), t("Cómo se abren las cosas", "How things open"), how).also(t("animaciones", "animations")));
    let pace = |n, p| one(n, look.speed == p, Choice::Pace(p));
    let how = How::Of(vec![pace(t("Suave", "Gentle"), Pace::Relaxed), pace("Normal", Pace::Normal), pace(t("Rápida", "Quick"), Pace::Snappy)]);
    l.add(Item::new(Icon::Timer, t("Velocidad", "Speed"), t("De las animaciones", "Of the animations"), how));
    l.switch(Icon::Text, t("Texto animado", "Moving text"), t("Los nombres largos se desplazan", "Long names pass by"), look.marquee, Choice::Marquee);
}
fn place(cx: Cx, l: &mut List) {
    let (m, s) = (cx.m, &cx.m.settings);
    l.head(t("Pulsa un borde para poner ahí la barra", "Press an edge to put the bar there"));
    l.bits.push(Bit::Docks);
    let which = m.options.screen.unwrap_or(cx.screen);
    if let Some(screen) = m.controls.screens.iter().find(|s| s.id == which) {
        let now = s.dock(&screen.device, screen.primary).align;
        let all = [(Align::Start, t("Inicio", "Start")), (Align::Center, t("Centro", "Centre")), (Align::End, t("Final", "End")), (Align::Spread, t("Repartidas", "Spread out"))];
        l.add(Item::new(Icon::Bar, t("Alineación", "Alignment"), "", How::Of(all.map(|(a, n)| one(n, a == now, Choice::Align(a))).to_vec())));
    }
    l.add(knob(Knob::Size).also(t("escala grande", "scale large")));
    l.knob(Knob::Gap);
    if !l.all {
        l.add(Item::new(Icon::Eye, t("Ocultar la barra", "Hide the bar"), t("Cuando no la usas", "While you do not use it"), How::Go(Tab::Hide)));
    }
}
fn islands(cx: Cx, l: &mut List) {
    let m = cx.m;
    let which = m.options.screen.unwrap_or(cx.screen);
    if m.controls.screens.len() > 1 {
        l.bits.push(Bit::Screens);
    }
    let Some(s) = m.controls.screens.iter().find(|s| s.id == which) else { return };
    let here = m.settings.row(&s.device, s.primary).islands;
    l.head(t("Orden y uniones: arrástralas en la barra, o pulsa entre dos", "Order and joints: drag them on the bar, or press between two"));
    l.bits.push(Bit::Order);
    l.head(t("Cuáles se ven", "Which ones there are"));
    let own = m.settings.custom.is_set().then_some(Island::Custom);
    let mut all: Vec<Island> = Island::ALL.into_iter().chain(own).collect();
    all.sort();
    for island in all {
        let (icon, name) = called(island);
        let how = How::Switch(here.contains(&island), Act::Choose(Choice::Island(island)));
        l.add(Item { more: about(island), ..Item::new(icon, name, "", how) }.also(t("isla mostrar quitar", "island show remove")));
    }
}
fn apps(s: &Settings, l: &mut List) {
    l.switch(Icon::Label, t("Nombre de la app", "Name of the app"), t("De la que estás usando", "Of the one you are using"), s.bar.app_name, Choice::AppName);
    l.add(unread(s));
    let k = &s.tasks;
    l.switch(Icon::Download, t("Tareas en curso", "Tasks in progress"), t("Hasta dónde ha llegado lo que tarda", "How far along things are"), k.on, Choice::TasksOn);
    l.under(k.on, |l| {
        let place = |n, p| one(n, k.place == p, Choice::TasksPlace(p));
        let how = How::Of(vec![place(t("En la app", "In the app"), Spot::App), place(t("En burbuja", "In a bubble"), Spot::Bubble)]);
        l.add(Item::new(Icon::Apps, t("Dónde", "Where"), t("En su app o aparte", "In its app or apart"), how));
        l.knob(Knob::TaskAfter);
        let shows = Work::ALL.map(|work| {
            let name = match work {
                Work::Downloads => t("Descargas", "Downloads"),
                Work::Copies => t("Copias", "Copies"),
                Work::Agents => t("Asistentes", "Assistants"),
                Work::Builds => t("Lo demás", "The rest"),
            };
            one(name, k.shows.contains(&work), Choice::TasksShow(work))
        });
        l.add(Item::new(Icon::Eye, t("Qué se muestra", "What is shown"), "", How::Any(shows.to_vec())));
        l.switch(Icon::Check, t("Avisar al terminar", "Say when it is done"), t("Un momento, y se va", "For a moment, then it goes"), k.done, Choice::TasksDone);
    });
}
fn unread(s: &Settings) -> Item {
    let badge = |n, b| one(n, s.notices.badges == b, Choice::Badges(b));
    let how = How::Of(vec![badge(t("Número", "Number"), Badge::Number), badge(t("Punto", "Dot"), Badge::Dot), badge(t("Nada", "Nothing"), Badge::Off)]);
    Item::new(Icon::Chat, t("Sin leer", "Unread"), t("En el icono de cada app", "On the icon of each app"), how).also(t("contador notificaciones avisos", "count notifications badge"))
}
fn music(m: &Model, l: &mut List) {
    let s = &m.settings;
    let c = &s.cover;
    l.switch(Icon::Music, t("Portada viva", "Living cover"), t("Respira con lo que suena", "It breathes with what plays"), c.on, Choice::CoverOn);
    l.under(c.on, |l| {
        l.knob(Knob::CoverReach);
        l.knob(Knob::CoverLate);
        l.switch(Icon::Game, t("Parar en juegos", "Not in games"), "", c.rests_in_games, Choice::CoverGames);
        l.switch(Icon::Power, t("Parar con batería", "Not on battery"), "", c.rests_on_battery, Choice::CoverBattery);
    });
    let y = &s.lyrics;
    l.head(t("Letra", "Lyrics"));
    l.switch(Icon::Lyrics, t("Letra en el panel", "Lyrics in the panel"), t("En el de la música, línea a línea", "In that of the music, line by line"), y.agreed && y.panel, Choice::LyricsPanel);
    let what = t("Lo que se canta, en lugar del título", "What is sung, in place of the title");
    l.switch(Icon::Bar, t("Letra en la isla", "Lyrics on the island"), what, y.agreed && y.island, Choice::LyricsIsland);
    let pinned = y.agreed && y.pinned;
    l.switch(Icon::Pin, t("Letra fija", "Pinned lyrics"), t("Una tira que se aparta del puntero", "A strip that makes way for the pointer"), pinned, Choice::LyricsPinned);
    l.under(pinned, |l| {
        let rows = |n, next| one(n, y.next == next, Choice::LyricsNext(next));
        let how = How::Of(vec![rows(t("Una", "One"), false), rows(t("Dos", "Two"), true)]);
        l.add(Item::new(Icon::Lyrics, t("Líneas", "Lines"), t("Dos muestra también la que sigue", "Two shows the next one as well"), how).also(t("letra fija", "pinned lyrics")));
        let place = |n, p| one(n, y.place == p, Choice::LyricsPlace(p));
        let how = How::Of(vec![place(t("Junto a la música", "By the music"), Perch::Island), place(t("Arriba", "At the top"), Perch::Top)]);
        l.add(Item::new(Icon::Bar, t("Lugar", "Place"), "", how).also(t("letra fija", "pinned lyrics")));
        let screens = &m.controls.screens;
        if screens.len() > 1 {
            // One that is not there now leaves it to us.
            let chosen = screens.iter().find(|s| s.device == y.screen).map(|s| s.id);
            let auto = (t("Automático", "Automatic"), None);
            let all = std::iter::once(auto).chain(screens.iter().map(|s| (s.name.as_str(), Some(s.id))));
            let all = all.map(|(n, id)| one(n, id == chosen, Choice::LyricsScreen(id))).collect();
            // Many do not fit in one line.
            let how = if screens.len() > 3 { How::Any(all) } else { How::Of(all) };
            l.add(Item::new(Icon::Desktop, t("Monitor", "Screen"), "", how).also(t("letra fija pantalla mover", "pinned lyrics monitor move")));
        }
    });
    l.under(y.agreed && (y.panel || y.island || y.pinned), |l| l.knob(Knob::LyricsLater));
    l.bits.push(Bit::Note(t(
        "Para buscarla, Smoothly envía el título, el artista y la duración a LRCLIB, un servicio gratuito. Solo lo hace si se ve la letra, y no guarda nada en el disco.",
        "To find them, Smoothly sends the title, the artist and the length to LRCLIB, a free service. It only does so while they are to be seen, and keeps nothing on the disk.",
    )));
    l.head(t("Volumen", "Volume"));
    let (v, sound) = (&s.volume, &m.controls.sound);
    let turns = |n, w| one(n, v.wheel == w, Choice::Turns(w));
    let how = How::Of(vec![turns(t("Toda la PC", "The whole PC"), Turns::All), turns(t("Lo que suena", "What is playing"), Turns::Playing)]);
    l.add(Item::new(Icon::Volume, t("La rueda cambia", "The wheel changes"), t("Con Ctrl, lo contrario", "With Ctrl, the opposite"), how).also(t("volumen raton", "volume mouse")));
    l.head(t("El volumen controla", "The volume is that of"));
    // One that is not there now leaves it to us.
    let chosen = sound.devices.iter().find(|d| d.id == v.output).map_or("", |d| &d.id);
    let auto = (String::new(), t("Automático", "Automatic").to_string(), t("Lo que oyes, también con Sonar", "What you hear, with Sonar too").to_string());
    let outputs = sound.devices.iter().map(|d| {
        let (name, of) = super::controls::output_name(&d.name);
        (d.id.clone(), name, of)
    });
    for (id, name, detail) in std::iter::once(auto).chain(outputs) {
        let on = id == chosen;
        // Among what was found there is no heading above it.
        let detail = if l.all { t("Salida que controla el volumen", "Output the volume is that of").to_string() } else { detail };
        l.add(Item::new(Icon::Speaker, &name, &detail, How::Mark(on, Act::VolumeOf(id))).also(t("volumen salida altavoz", "volume output speaker")));
    }
}
fn performance(s: &Settings, l: &mut List) {
    let all = Stat::ALL.map(|x| one(super::performance::short(x), s.bar.stats.contains(&x), Choice::Stat(x)));
    l.add(
        Item::new(Icon::Pulse, t("Datos en la isla", "Numbers on the island"), t("Los que quieras ver", "Those you want to see"), How::Any(all.to_vec()))
            .also(t("procesador grafica memoria", "processor graphics memory")),
    );
}
fn tools(cx: Cx, l: &mut List) {
    let m = cx.m;
    let k = &m.settings.tools;
    let which = m.options.screen.unwrap_or(cx.screen);
    let here = m.controls.screens.iter().find(|s| s.id == which).is_some_and(|s| m.settings.islands(&s.device, s.primary).contains(&Island::Tools));
    l.switch(Icon::Tools, t("Isla Herramientas", "Tools island"), t("Capturas, colores, medidas y más", "Captures, colours, measures and more"), here, Choice::Island(Island::Tools));
    l.under(here, |l| {
        let wide = |n, w| one(n, k.wide == w, Choice::ToolsWide(w));
        let how = How::Of(vec![wide(t("Solo el icono", "Just the icon"), false), wide(t("Con fijadas", "With pinned ones"), true)]);
        l.add(Item::new(Icon::Bar, t("En la barra", "On the bar"), "", how));
        let pins = Tool::ALL.map(|x| {
            let (icon, name) = tool(x);
            (icon, one(name, k.pinned.contains(&x), Choice::ToolPin(x)))
        });
        l.add(Item::new(Icon::Pin, t("Fijadas", "Pinned"), t("Tres como mucho", "Three at most"), How::Signs(pins.to_vec())));
    });
    l.switch(Icon::Key, t("Atajos", "Shortcuts"), t("Win + Mayús + una letra", "Win + Shift + a letter"), k.keys, Choice::ToolKeys);
    l.switch(Icon::Picture, t("Guardar capturas", "Keep captures"), t("En Imágenes, además de copiarlas", "In Pictures, besides copying them"), k.save, Choice::ToolSave);
}
fn notices(s: &Settings, l: &mut List) {
    let n = &s.notices;
    let quiet = n.do_not_disturb;
    let how = How::Switch(quiet, Act::Switch(Switch::DoNotDisturb));
    let what = t("Se guardan en el calendario sin avisar", "Kept in the calendar without a word");
    l.add(Item::new(if quiet { Icon::Moon } else { Icon::Bell }, t("No molestar", "Do not disturb"), what, how).also(t("silencio notificaciones", "quiet notifications")));
    l.head(t("Cómo se muestran", "How they are shown"));
    for (a, title, detail) in [
        (Alerts::Discreet, t("Discretas", "Discreet"), t("Una línea en la isla de música; al acercarte se abre", "A line in the music island that opens when you come near")),
        (Alerts::Full, t("Completas", "Full"), t("Una tarjeta entera sobre la barra", "A whole card above the bar")),
        (Alerts::Dot, t("Solo un punto", "Just a dot"), t("Junto al reloj, sin texto", "Next to the clock, without words")),
    ] {
        l.add(Item::new(Icon::Bell, title, detail, How::Mark(n.alerts == a, Act::Choose(Choice::Alerts(a)))).also(t("notificaciones avisos", "notifications")));
    }
    l.head(t("Detalles", "Details"));
    let stay = |n_, s: u8| one(n_, n.seconds.round() as u8 == s, Choice::Stay(s));
    let how = How::Of(vec![stay("3 s", 3), stay("5 s", 5), stay("10 s", 10)]);
    l.add(Item::new(Icon::Timer, t("Duración", "Duration"), t("Antes de irse", "Before they go"), how).also(t("tiempo notificaciones", "time notifications")));
    if !l.all {
        l.add(unread(s));
    }
}
fn at_rest(s: &Settings, l: &mut List) {
    let r = &s.rest;
    l.switch(Icon::Moon, t("Modo reposo", "Rest"), t("Sin nadie, la barra se recoge en una pieza", "With nobody there the bar becomes one piece"), r.on, Choice::RestOn);
    l.under(r.on, |l| {
        l.knob(Knob::RestAfter);
        let shows = Glimpse::ALL.map(|g| {
            let name = match g {
                Glimpse::Music => t("Música", "Music"),
                Glimpse::Date => t("Fecha", "Date"),
                Glimpse::Notices => t("Avisos", "Notices"),
            };
            one(name, r.shows.contains(&g), Choice::RestShow(g))
        });
        l.add(Item::new(Icon::Clock, t("Qué se ve", "What is there"), t("Además de la hora", "Besides the time"), How::Any(shows.to_vec())));
        l.add(screens(r.screens, Choice::RestScreens));
        l.knob(Knob::RestDim);
        l.switch(Icon::Film, t("Respetar vídeos", "Not during films"), "", r.waits_for_video, Choice::RestVideo);
        l.switch(Icon::Desktop, t("Cuidar OLED", "Spare OLED"), "", r.oled, Choice::RestOled);
    });
}
fn hide(s: &Settings, l: &mut List) {
    let h = &s.hide;
    let what = t("Vuelve al acercar el ratón al borde", "It comes back when the pointer nears the edge");
    let how = How::Switch(h.on, Act::Choose(Choice::HideOn));
    l.add(Item::new(Icon::Eye, t("Ocultar la barra", "Hide the bar"), what, how).also(t("esconder automaticamente", "automatically")));
    l.under(h.on, |l| {
        l.knob(Knob::HideReach);
        l.knob(Knob::HideAfter);
        l.add(screens(h.screens, Choice::HideScreens));
        l.switch(Icon::Bell, t("Salir con los avisos", "Come out for notices"), t("Notificaciones y cambios de volumen", "Notifications and changes of the volume"), h.notices, Choice::HideNotices);
    });
}
fn windows(s: &Settings, l: &mut List) {
    let w = &s.windows;
    let how = How::Switch(w.on, Act::Choose(Choice::WindowsOn));
    let what = t("Las ventanas, con el redondeo de la barra", "Windows with the rounding of the bar");
    l.add(Item::new(Icon::Window, t("Modo inmersivo", "Immersive mode"), what, how).also(t("esquinas redondas", "round corners")));
    l.under(w.on, |l| {
        let frame = |n, f| one(n, w.frame == f, Choice::WindowsFrame(f));
        let how = How::Of(vec![frame(t("Sin", "None"), Frame::None), frame(t("Fino", "Thin"), Frame::Thin), frame(t("Ancho", "Wide"), Frame::Wide)]);
        l.add(Item::new(Icon::Glass, t("Marco de cristal", "Glass frame"), t("Alrededor de cada ventana", "Around each window"), how));
        let line = |n, o| one(n, w.outline == o, Choice::WindowsOutline(o));
        let how = How::Of(vec![line(t("Sin", "None"), Outline::None), line(t("Suave", "Soft"), Outline::Soft), line(t("Acento", "Accent"), Outline::Accent)]);
        l.add(Item::new(Icon::Area, t("Línea", "Line"), t("Que marca su borde", "That marks its edge"), how));
        let float = |n, f| one(n, w.float == f, Choice::WindowsFloat(f));
        let how = How::Of(vec![float(t("De borde a borde", "Edge to edge"), false), float(t("Flotando", "Floating"), true)]);
        l.add(Item::new(Icon::Size, t("Al maximizar", "When maximised"), "", how));
        if !l.all {
            l.add(Item::new(Icon::Corner, t("Redondeo", "Rounding"), t("El mismo de la barra, en Aspecto", "That of the bar, in Look"), How::Go(Tab::Look)));
        }
    });
}
fn system(m: &Model, l: &mut List) {
    let s = &m.settings;
    let lang = |n, x| one(n, s.look.language == x, Choice::Language(x));
    l.add(Item::new(Icon::Language, t("Idioma", "Language"), "", How::Of(vec![lang("Español", Language::Es), lang("English", Language::En)])));
    let how = How::Of(vec![one("12 h", !s.clock.h24, Choice::H24(false)), one("24 h", s.clock.h24, Choice::H24(true))]);
    l.add(Item::new(Icon::Clock, t("Reloj", "Clock"), "", how).also(t("hora", "time")));
    l.switch(Icon::Power, t("Iniciar con el PC", "Start with the PC"), "", m.autostart, Choice::Autostart);
    l.head(t("Teclas", "Keys"));
    l.switch(Icon::Key, t("Tecla Windows", "Windows key"), t("Abre Inicio de Smoothly", "Opens Start of Smoothly"), s.keys.win, Choice::WinKey);
    l.switch(Icon::Window, "Alt + Tab", t("Con el estilo de la barra", "In the style of the bar"), s.keys.alt_tab, Choice::AltTab);
    l.switch(Icon::Volume, t("Teclas de volumen", "Volume keys"), t("Se ven en la barra", "Shown on the bar"), s.keys.volume, Choice::VolumeKeys);
    l.head(t("Versión", "Version"));
    let own = Version::own();
    let state = match m.update {
        State::Unknown => t(format!("Versión {own}"), format!("Version {own}")),
        State::Looking => t(format!("Versión {own}, buscando una nueva"), format!("Version {own}, looking for a new one")),
        State::Newest => t(format!("Versión {own}, es la última"), format!("Version {own}, the latest one")),
        State::Fetching(v) => t(format!("Descargando la versión {v}"), format!("Downloading version {v}")),
        State::Ready(v) => t(format!("La versión {v} está lista"), format!("Version {v} is ready")),
        State::Failed => t(format!("Versión {own}, sin conexión con GitHub"), format!("Version {own}, GitHub cannot be reached")),
    };
    l.switch(Icon::Download, t("Actualizaciones automáticas", "Automatic updates"), &state, s.updates.auto, Choice::Updates);
    let (update, new) = match m.update {
        State::Ready(v) => (t(format!("Actualizar a {v}"), format!("Update to {v}")), true),
        _ => (t("Buscar versión", "Check for updates").to_string(), false),
    };
    let all = vec![(update, new, Act::Update), one(t("Aspecto original", "Reset the look"), false, Choice::UsualLook), (t("Editar archivo", "Edit the file").into(), false, Act::EditSettings)];
    l.add(Item::new(Icon::Tools, t("Mantenimiento", "Upkeep"), "", How::Do(all)).also(t("restablecer", "reset")));
}

type Named = (Tab, Icon, &'static str, &'static str);
/// All pages by what they are for, with their names and what is on them.
fn pages() -> [(&'static str, Vec<Named>); 4] {
    [
        (
            t("Tu barra", "Your bar"),
            vec![
                (Tab::Look, Icon::Drop, t("Aspecto", "Look"), t("Colores, esquinas y movimiento", "Colours, corners and motion")),
                (Tab::Place, Icon::Bar, t("Posición", "Position"), t("Dónde va y cuánto ocupa", "Where it goes and how large it is")),
                (Tab::Islands, Icon::Apps, t("Islas", "Islands"), t("Cuáles hay y en qué orden", "Which ones, and their order")),
            ],
        ),
        (
            t("Cada isla", "Each island"),
            vec![
                (Tab::Apps, Icon::Window, "Apps", t("Iconos, tareas y sin leer", "Icons, tasks and unread")),
                (Tab::Music, Icon::Music, t("Música", "Music"), t("Portada, letra y volumen", "Cover, lyrics and volume")),
                (Tab::Performance, Icon::Pulse, t("Rendimiento", "Performance"), t("Qué números enseña", "Which numbers it shows")),
                (Tab::Tools, Icon::Tools, t("Herramientas", "Tools"), t("Capturas, colores y medidas", "Captures, colours, measures")),
            ],
        ),
        (
            t("Cuándo", "When"),
            vec![
                (Tab::Notices, Icon::Bell, t("Avisos", "Notices"), t("Cómo y cuánto rato", "How, and for how long")),
                (Tab::Rest, Icon::Moon, t("Reposo", "Rest"), t("Cuando no hay nadie", "While nobody is there")),
                (Tab::Hide, Icon::Eye, t("Ocultar", "Hide"), t("Que la barra se aparte", "Getting out of the way")),
            ],
        ),
        (
            t("El PC", "The PC"),
            vec![
                (Tab::Windows, Icon::Area, t("Ventanas", "Windows"), t("Las de todas tus apps", "Those of all your apps")),
                (Tab::System, Icon::Gear, t("Sistema", "System"), t("Idioma, teclas y versión", "Language, keys and version")),
            ],
        ),
    ]
}
fn fill(cx: Cx, tab: Tab, l: &mut List) {
    let s = &cx.m.settings;
    match tab {
        Tab::Look => look(s, l),
        Tab::Place => place(cx, l),
        Tab::Islands => islands(cx, l),
        Tab::Apps => apps(s, l),
        Tab::Music => music(cx.m, l),
        Tab::Performance => performance(s, l),
        Tab::Tools => tools(cx, l),
        Tab::Notices => notices(s, l),
        Tab::Rest => at_rest(s, l),
        Tab::Hide => hide(s, l),
        Tab::Windows => windows(s, l),
        Tab::System => system(cx.m, l),
    }
}
/// Everything that has to do with these words, each with where it is.
fn found(cx: Cx, what: &str) -> Vec<Bit> {
    let mut out = vec![];
    for (tab, icon, name, about) in pages().into_iter().flat_map(|p| p.1) {
        if search::mentions(what, &[name]) {
            out.push(Bit::Item(Item::new(icon, name, about, How::Go(tab))));
        }
        let mut l = List { all: true, ..Default::default() };
        fill(cx, tab, &mut l);
        for b in l.bits {
            let Bit::Item(mut i) = b else { continue };
            let names: Vec<&str> = match &i.how {
                How::Of(all) | How::Any(all) | How::Do(all) => all.iter().map(|o| o.0.as_str()).collect(),
                How::Signs(all) => all.iter().map(|o| o.1 .0.as_str()).collect(),
                _ => vec![],
            };
            if search::mentions(what, &[&[i.title.as_str(), &i.detail, i.also], names.as_slice()].concat()) {
                (i.kid, i.more) = (false, None);
                i.detail = t(format!("En {name}"), format!("In {name}"));
                out.push(Bit::Item(i));
            }
        }
    }
    out
}
/// The settings as they were at first, as far as they are on that page.
pub fn usual(tab: Tab, s: &mut Settings, screen: Option<(String, bool)>) {
    let d = Settings::default();
    match tab {
        Tab::Look => s.look = Look { language: s.look.language, font: s.look.font.clone(), size: s.look.size, ..d.look },
        Tab::Place => {
            (s.look.size, s.bar.gap) = (d.look.size, d.bar.gap);
            if let Some((name, primary)) = screen {
                s.put(&name, primary, Dock::default());
            }
        }
        Tab::Islands => {
            if let Some((name, primary)) = screen {
                s.usual_islands(&name, primary);
            }
        }
        Tab::Apps => (s.bar.app_name, s.notices.badges, s.notices.badge_of, s.tasks) = (d.bar.app_name, d.notices.badges, d.notices.badge_of, d.tasks),
        // That what is sung is looked for elsewhere was agreed to once, and still is.
        Tab::Music => (s.cover, s.volume, s.lyrics) = (d.cover, d.volume, smoothly_core::settings::Lyrics { agreed: s.lyrics.agreed, ..d.lyrics }),
        Tab::Performance => s.bar.stats = d.bar.stats,
        Tab::Tools => s.tools = d.tools,
        Tab::Notices => s.notices = smoothly_core::settings::Notices { badges: s.notices.badges, badge_of: std::mem::take(&mut s.notices.badge_of), ..d.notices },
        Tab::Rest => s.rest = d.rest,
        Tab::Hide => s.hide = d.hide,
        Tab::Windows => s.windows = d.windows,
        Tab::System => (s.keys, s.clock.h24, s.updates) = (d.keys, d.clock.h24, d.updates),
    }
}

/// Between chips that are side by side.
const CHIP: f32 = 4.0;
const CHIP_H: f32 = 30.0;
fn chip<'a>(page: &mut Page<'a>, at: Rect, icon: Option<Icon>, (name, on, act): One, strong: bool) {
    page.part(at, (name.clone(), on), move |ui| {
        let (a, th) = (ui.area(), ui.t);
        let r = th.r.inner.max(th.r.upto(8.0)).min(a.h / 2.0);
        ui.p.fill(a, r, if on { th.accent } else { th.fill });
        let ink = if on { th.on_accent } else { th.text };
        match icon {
            Some(i) => ui.icon(i, a, 17.0, ink),
            None => ui.text(&name, a, TextStyle::new(13.0, if on && strong { 600 } else { 500 }, ink).center()),
        }
        ui.zone(a, r, act.clone(), &name);
    });
}
/// Several of them, on the right of the words when there is room for that, and below them otherwise.
fn chips<'a>(cx: Cx<'a>, page: &mut Page<'a>, at: Rect, i: Item, all: Vec<(Option<Icon>, One)>, strong: bool) -> f32 {
    let widths: Vec<f32> = all.iter().map(|(icon, o)| if icon.is_some() { 34.0 } else { cx.wide(&o.0, 13.0, 500) + 20.0 }).collect();
    let w = widths.iter().sum::<f32>() + CHIP * (all.len() as f32 - 1.0);
    let beside = w + 10.0 + named(cx, &i) + 8.0 <= at.w;
    let at = Rect { h: if beside { ROW } else { ROW + CHIP_H + 8.0 }, ..at };
    let (icon, title, detail) = (i.icon, i.title, i.detail);
    page.ground(at, (title.clone(), detail.clone(), at.h as i32), move |ui| words(ui, icon, &title, &detail, if beside { w } else { 0.0 }));
    let mut x = if beside { at.right() - w - 10.0 } else { at.x + WORDS };
    let y = if beside { at.y + (ROW - CHIP_H) / 2.0 } else { at.y + ROW - 2.0 };
    // What still does not fit shares what there is.
    let room = at.right() - 10.0 - x;
    let less = ((w - room) / all.len().max(1) as f32).max(0.0);
    for ((icon, o), w) in all.into_iter().zip(widths) {
        chip(page, rect(x, y, w - less, CHIP_H), icon, o, strong);
        x += w - less + CHIP;
    }
    at.h
}
/// How far the words of a row reach.
fn named(cx: Cx, i: &Item) -> f32 {
    WORDS + cx.wide(&i.title, 13.0, 500).max(cx.wide(&i.detail, 12.0, 400)) + 4.0
}
/// Put a row there. Returns how high it is.
fn lay<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, i: Item) -> f32 {
    let s = &cx.m.settings;
    let inset = if i.kid { KID } else { 0.0 };
    let at = rect(inset, y, W - inset, ROW);
    let (icon, more) = (i.icon, i.more);
    match i.how {
        How::Any(ref all) => {
            let all = all.iter().cloned().map(|o| (None, o)).collect();
            return chips(cx, page, at, i, all, false);
        }
        How::Do(ref all) => {
            let all = all.iter().cloned().map(|o| (None, o)).collect();
            return chips(cx, page, at, i, all, true);
        }
        How::Signs(ref all) => {
            let all = all.iter().cloned().map(|(i, o)| (Some(i), o)).collect();
            return chips(cx, page, at, i, all, false);
        }
        How::Of(ref all) => {
            let widths: Vec<f32> = all.iter().map(|o| cx.wide(&o.0, 13.0, 500) + 20.0).collect();
            let w = widths.iter().sum::<f32>() + 2.0 * Tabs::PAD;
            let names = all.iter().cloned().map(|(n, on, act)| (None, n, on, act)).collect();
            // Long names go below what they are about.
            let below = w + 10.0 + named(cx, &i) + 8.0 > at.w;
            let at = if below { Rect { h: ROW + 34.0, ..at } } else { at };
            let well = if below { rect(at.x + WORDS, at.y + ROW - 6.0, w.min(at.w - WORDS - 10.0), 32.0) } else { rect(at.right() - w - 8.0, at.y + 8.0, w, 32.0) };
            let (title, detail) = (i.title, i.detail);
            page.ground(at, (title.clone(), detail.clone(), w as i32, below), move |ui| {
                words(ui, icon, &title, &detail, if below { 0.0 } else { w });
                ui.p.fill(well.offset(-at.x, -at.y), ui.t.r.card.min(well.h / 2.0), ui.t.fill);
            });
            Tabs { names, widths }.lay(page, cx.t(), well, true);
            return at.h;
        }
        How::Switch(on, act) => {
            let (title, detail) = (i.title, i.detail);
            page.part(at, (icon, title.clone(), detail.clone(), on, more), move |ui| {
                let a = ui.area();
                words(ui, icon, &title, &detail, 46.0);
                ui.p.fill(track(a), ui.t.r.pill(10.0), if on { ui.t.accent } else { ui.t.fill });
                ui.zone(a, ui.t.r.card, act.clone(), &title);
                if let Some(tab) = more {
                    let name = t(format!("Ajustes de {title}"), format!("Settings of {title}"));
                    let b = rect(a.w - 92.0, a.cy() - 15.0, 30.0, 30.0);
                    ui.icon(Icon::Gear, b, 17.0, ui.t.dim);
                    ui.zone(b, ui.t.r.inner.max(ui.t.r.upto(8.0)), Act::Tab(tab), &name);
                }
            });
            page.live.push(switch_knob(cx, at, on));
        }
        How::Mark(on, act) => {
            let (title, detail) = (i.title, i.detail);
            page.part(at, (title.clone(), detail.clone(), on), move |ui| {
                let (a, th) = (ui.area(), ui.t);
                ui.card(a);
                mark(ui, rect(15.0, a.cy() - 9.0, 18.0, 18.0), on);
                let w = a.w - WORDS - 12.0;
                if detail.is_empty() {
                    ui.text(&title, rect(WORDS, 0.0, w, a.h), TextStyle::new(13.0, 500, th.text));
                } else {
                    ui.text(&title, rect(WORDS, a.cy() - 17.0, w, 18.0), TextStyle::new(13.0, 500, th.text));
                    ui.text(&detail, rect(WORDS, a.cy() + 1.0, w, 16.0), TextStyle::new(12.0, 400, th.dim));
                }
                ui.zone(a, th.r.card, act.clone(), &title);
            });
        }
        How::Turn(k) => {
            let (share, text, title, detail) = (k.share(s), k.text(s), i.title, i.detail);
            page.part(at, (title.clone(), detail.clone(), text.clone()), move |ui| {
                let a = ui.area();
                words(ui, icon, &title, &detail, 204.0);
                ui.track(rect(a.w - 204.0, 8.0, 140.0, 32.0), share, true, Act::Turn(k), &title);
                ui.text(&text, rect(a.w - 62.0, 0.0, 48.0, a.h), TextStyle::new(13.0, 500, ui.t.text).right());
            });
        }
        How::Go(tab) => {
            let (title, detail) = (i.title, i.detail);
            page.part(at, (title.clone(), detail.clone(), tab), move |ui| {
                let a = ui.area();
                words(ui, icon, &title, &detail, 40.0);
                ui.icon(Icon::Right, rect(a.w - 38.0, 0.0, 24.0, a.h), 18.0, ui.t.dim);
                ui.zone(a, ui.t.r.card, Act::Tab(tab), &title);
            });
        }
        How::Accent => {
            const EACH: f32 = 27.0;
            let now = s.look.accent().hex();
            let in_a_row = ACCENTS.len() / 2;
            let at = Rect { h: 2.0 * EACH + 12.0, ..at };
            let (title, detail) = (i.title, i.detail);
            page.part(at, (now.clone(), detail.clone()), move |ui| {
                let a = ui.area();
                let w = in_a_row as f32 * EACH;
                words(ui, icon, &title, &detail, w);
                for (i, c) in ACCENTS.into_iter().enumerate() {
                    let b = rect(a.w - 8.0 - w + (i % in_a_row) as f32 * EACH, 6.0 + (i / in_a_row) as f32 * EACH, EACH, EACH);
                    let r = ui.t.r.pill(EACH / 2.0);
                    if rgb(c).hex() == now {
                        ui.p.stroke(b.inset(1.0, 1.0), (r - 1.0).max(0.0), 2.0, ui.t.text);
                    }
                    let r5 = (r - 4.5).max(ui.t.r.floor.min(r));
                    ui.p.fill(b.inset(4.5, 4.5), r5, rgb(c));
                    ui.p.stroke(b.inset(4.5, 4.5), r5, 1.0, Color::WHITE.alpha(0.18));
                    ui.zone(b, r, Act::Choose(Choice::Accent(c)), t("Color de acento", "Accent colour"));
                }
            });
            return at.h;
        }
    }
    ROW
}
/// All of a page below its name, as high as it is.
fn body<'a>(cx: Cx<'a>, bits: Vec<Bit>) -> Page<'a> {
    let mut page = Page::new(W, 0.0);
    let m = cx.m;
    let which = m.options.screen.unwrap_or(cx.screen);
    let mut y = 0.0;
    for b in bits {
        y += SPACE
            + match b {
                Bit::Head(text) => {
                    let lead = if y > 0.0 { 6.0 } else { 0.0 };
                    page.part(rect(6.0, y + lead, W - 12.0, 20.0), text, move |ui| ui.text(text, ui.area(), TextStyle::new(12.0, 500, ui.t.dim)));
                    20.0 + lead
                }
                Bit::Item(i) => lay(cx, &mut page, y, i),
                Bit::Note(text) => {
                    let h = cx.fonts.measure(text, 12.0, 400, Some(W - 12.0)).1.ceil() + 4.0;
                    page.part(rect(6.0, y + 2.0, W - 12.0, h), text, move |ui| ui.text(text, ui.area(), TextStyle::new(12.0, 400, ui.t.dim).wrap()));
                    h + 2.0
                }
                Bit::Screens => {
                    let all = m.controls.screens.iter().map(|s| (None, s.name.clone(), s.id == which, Act::SettingsFor(s.id))).collect();
                    let at = rect(0.0, y, W, 34.0);
                    Tabs::even(all, at.w).lay(&mut page, cx.t(), at, false);
                    at.h
                }
                Bit::Docks => docks(cx, &mut page, y) - y,
                Bit::Order => match m.controls.screens.iter().find(|s| s.id == which) {
                    Some(s) => order(&mut page, y, m.settings.row(&s.device, s.primary), s.id) - y,
                    None => 0.0,
                },
            };
    }
    page.h = (y - SPACE).max(0.0);
    page
}

/// All pages below each other, by what they are for.
fn side<'a>(cx: Cx<'a>, page: &mut Page<'a>, now: Option<Tab>) {
    const EACH: f32 = 30.0;
    let field = Field { text: &cx.m.options.field, icon: Icon::Search, hint: t("Buscar un ajuste", "Find a setting"), name: t("Buscar un ajuste", "Find a setting"), secret: false };
    field.small(cx, page, rect(10.0, 10.0, SIDE, 36.0));
    let r = cx.t().r.card.min(EACH / 2.0);
    let well = rect(10.0, 46.0, SIDE, TALL - 56.0);
    let mut y = 52.0;
    for (group, all) in pages() {
        page.part(rect(20.0, y, SIDE - 20.0, 22.0), group, move |ui| ui.text(group, ui.area(), TextStyle::new(12.0, 500, ui.t.dim)));
        y += 23.0;
        for (tab, icon, name, _) in all {
            let (at, on) = (rect(10.0, y, SIDE, EACH), now == Some(tab));
            if on {
                page.live.push((at, Live::Thumb { well, radius: r, soft: false }));
            }
            page.part(at, (name, on), move |ui| {
                let (a, th) = (ui.area(), ui.t);
                let ink = if on { th.on_accent } else { th.text };
                ui.icon(icon, rect(10.0, 0.0, 18.0, a.h), 17.0, ink);
                ui.text(name, rect(37.0, 0.0, a.w - 42.0, a.h), TextStyle::new(13.0, if on { 600 } else { 500 }, ink));
                if on {
                    ui.quiet(a, Act::Tab(tab), name);
                } else {
                    ui.zone(a, r, Act::Tab(tab), name);
                }
            });
            y += EACH;
        }
        y += 6.0;
    }
}

pub fn panel(cx: Cx) -> Page {
    let mut page = Page::new(WIDE, TALL);
    let tab = cx.m.options.tab;
    let what = cx.m.options.field.display_text().trim().to_string();
    side(cx, &mut page, what.is_empty().then_some(tab));
    let (name, about, bits) = if what.is_empty() {
        let (_, _, name, about) = pages().into_iter().flat_map(|p| p.1).find(|p| p.0 == tab).unwrap_or((tab, Icon::Gear, "", ""));
        let mut l = List::default();
        fill(cx, tab, &mut l);
        (name, about.to_string(), l.bits)
    } else {
        let bits = found(cx, &what);
        let says = match bits.len() {
            0 => t("Nada con ese nombre", "Nothing with that name").to_string(),
            1 => t("1 ajuste", "1 setting").into(),
            n => t(format!("{n} ajustes"), format!("{n} settings")),
        };
        (t("Resultados", "Results"), says, bits)
    };
    let end = if what.is_empty() { cx.wide(t("Restablecer", "Reset"), 13.0, 500) + 20.0 } else { 0.0 };
    let wide = cx.wide(name, 16.0, 600);
    page.part(rect(X + 4.0, 10.0, W - 8.0 - end, 36.0), (name, about.clone()), move |ui| {
        let a = ui.area();
        ui.text(name, a, TextStyle::new(16.0, 600, ui.t.text));
        ui.text(&about, rect(wide + 12.0, 1.0, a.w - wide - 12.0, a.h), TextStyle::new(13.0, 400, ui.t.dim));
    });
    if what.is_empty() {
        page.part(rect(X + W - end, 15.0, end, 26.0), "usual", move |ui| {
            let label = t("Restablecer", "Reset");
            ui.text(label, ui.area(), TextStyle::new(13.0, 500, ui.t.text).center());
            ui.zone(ui.area(), ui.t.r.card.min(13.0), Act::Usual(tab), label);
        });
    }
    let body = body(cx, bits);
    let long = body.h > TALL - TOP - 10.0;
    page.hold(body, rect(X, TOP, W, TALL - TOP - 10.0), (tab, what));
    page.soft = if long { 8.0 } else { 0.0 };
    page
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

/// The islands in their order, with a link between any two that says whether they share one piece of glass.
fn order<'a>(page: &mut Page<'a>, y: f32, row: Row, screen: isize) -> f32 {
    const H: f32 = 48.0;
    let n = row.islands.len();
    let w = W;
    // Between them there is room for a link that can be hit.
    let token = ((w - 14.0 - (n as f32 - 1.0) * 16.0) / n as f32).clamp(24.0, 34.0).floor();
    let between = ((w - 14.0 - n as f32 * token) / n.saturating_sub(1).max(1) as f32).min(26.0);
    let all = n as f32 * token + (n as f32 - 1.0) * between;
    let left = ((w - all) / 2.0).round();
    let key: Vec<_> = row.blocks(|_| true);
    page.part(rect(0.0, y, w, H), (key, screen), move |ui| {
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
fn docks<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32) -> f32 {
    const H: f32 = 92.0;
    let m = cx.m;
    let screens = &m.controls.screens;
    let which = m.options.screen.unwrap_or(cx.screen);
    let card = rect(0.0, y, W, H);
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
    y + H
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
    #[test]
    fn no_page_and_no_setting_is_called_like_another() {
        let mut tabs: Vec<Tab> = pages().into_iter().flat_map(|p| p.1).map(|p| p.0).collect();
        let n = tabs.len();
        tabs.dedup();
        assert_eq!((n, tabs.len()), (12, 12));
    }
    #[test]
    fn a_page_is_put_back_and_nothing_else() {
        let mut s = Settings::default();
        (s.look.radius, s.look.size, s.look.language, s.hide.on, s.lyrics.agreed) = (3.0, 1.2, Language::En, true, true);
        usual(Tab::Look, &mut s, None);
        assert_eq!((s.look.radius, s.look.size, s.look.language, s.hide.on), (Settings::default().look.radius, 1.2, Language::En, true));
        usual(Tab::Hide, &mut s, None);
        usual(Tab::Music, &mut s, None);
        assert!(!s.hide.on && s.lyrics.agreed);
        for (_, all) in pages() {
            all.into_iter().for_each(|p| usual(p.0, &mut s, Some(("a".into(), true))));
        }
        assert_eq!((s.look.size, &s.windows), (1.0, &Default::default()));
    }
}
