//! The islands. Each module keeps its own state, hears the messages it cares about, and says what
//! its island and its panel look like. None of them knows about windows, screens or painting.
pub mod ai;
pub mod apps;
pub mod badges;
pub mod calendar;
pub mod controls;
pub mod custom;
pub mod jobs;
pub mod language;
pub mod lyrics;
pub mod media;
pub mod menu;
pub mod notes;
pub mod options;
pub mod pages;
pub mod parts;
pub mod performance;
pub mod pill;
pub mod rest;
pub mod start;
pub mod switcher;
pub mod timer;
pub mod tools;
pub mod tray;
pub mod verse;

use crate::act::{Act, Panel, Tab};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Art, Page};
use smoothly_compose::painter::Shared;
use smoothly_compose::Bitmap;
use smoothly_core::color::rgb;
use smoothly_core::date::Date;
use smoothly_core::settings::{Edge, Island, Settings};
use smoothly_core::theme::{self, Theme};
use smoothly_core::{rect, Rect};
use smoothly_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Pictures by what they are of. Asking for one that is not there yet orders it.
#[derive(Default)]
pub struct Pictures {
    have: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    wanted: RefCell<HashSet<String>>,
}
impl Pictures {
    pub fn get(&self, id: &str) -> Option<Rc<Bitmap>> {
        if id.is_empty() {
            return None;
        }
        let have = self.have.borrow();
        if let Some(b) = have.get(id) {
            return b.clone();
        }
        self.wanted.borrow_mut().insert(id.to_string());
        None
    }
    /// An app's icon, or a plain tile until it is there.
    pub fn art(&self, id: &str) -> Art {
        self.get(id).map_or(Art::Tile(Icon::Bell, rgb(0x43474a)), Art::Image)
    }
    pub fn put(&self, id: String, p: Option<Pixels>) {
        self.have.borrow_mut().insert(id, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
    }
    /// Order the icons again, and show the old ones until the new ones are there.
    pub fn renew(&self) {
        let have = self.have.borrow();
        self.wanted.borrow_mut().extend(have.keys().filter(|k| !k.starts_with("face:") && !k.starts_with("preview:")).cloned());
    }
    /// It is on its way. What there was before is good enough until then.
    pub fn expect(&self, id: String) {
        self.have.borrow_mut().entry(id).or_insert(None);
    }
    pub fn forget(&self, id: &str) {
        self.have.borrow_mut().remove(id);
    }
    /// What was asked for since the last time.
    pub fn orders(&self) -> Vec<String> {
        self.wanted.borrow_mut().drain().collect()
    }
}

/// Everything the interface shows.
pub struct Model {
    pub settings: Settings,
    pub theme: Theme,
    /// Seconds of local time.
    pub now: i64,
    /// Seconds since 1970, UTC.
    pub utc: i64,
    pub pictures: Pictures,
    /// The panel that is open.
    pub panel: Option<Panel>,
    /// The screen it is on. Not there: all of them.
    pub panel_on: Option<isize>,
    pub apps: apps::Apps,
    pub media: media::Media,
    pub lyrics: lyrics::Lyrics,
    /// The screen that shows them on a strip of their own, if they are to be seen there.
    pub verse: Option<isize>,
    pub timer: timer::Timer,
    pub performance: performance::Performance,
    pub ai: ai::Ai,
    pub custom: Option<smoothly_core::custom::Custom>,
    pub controls: controls::Controls,
    /// What the window in front is typed into with.
    pub keyboard: smoothly_platform::keyboard::Now,
    pub options: options::Options,
    pub notes: notes::Notes,
    pub badges: badges::Badges,
    pub calendar: calendar::Calendar,
    pub start: start::Start,
    pub pill: pill::Pill,
    pub switcher: switcher::Switcher,
    /// What takes a while.
    pub jobs: smoothly_core::jobs::Jobs,
    pub rest: rest::Rest,
    pub tools: tools::Tools,
    /// Whose windows are shown, or `jobs::ALL`.
    pub peek: Option<String>,
    /// The island that the pointer has stretched, and the screen that is on. Only in a column.
    pub out: Option<(isize, Island)>,
    /// Whether it starts together with Windows.
    pub autostart: bool,
    /// Whether there is a newer version, and how far that is.
    pub update: smoothly_core::update::State,
}

impl Model {
    pub fn new(settings: Settings) -> Self {
        let look = &settings.look;
        let theme = Theme::new(look.radius, look.accent(), look.tint);
        Model {
            theme,
            now: 0,
            utc: 0,
            pictures: Default::default(),
            panel: None,
            panel_on: None,
            apps: Default::default(),
            media: Default::default(),
            lyrics: Default::default(),
            verse: None,
            timer: Default::default(),
            performance: Default::default(),
            ai: Default::default(),
            custom: None,
            controls: Default::default(),
            keyboard: Default::default(),
            options: Default::default(),
            notes: Default::default(),
            badges: Default::default(),
            calendar: Default::default(),
            start: Default::default(),
            pill: Default::default(),
            switcher: Default::default(),
            jobs: Default::default(),
            rest: Default::default(),
            tools: Default::default(),
            peek: None,
            out: None,
            autostart: false,
            update: Default::default(),
            settings,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
}

/// What a view gets to see.
#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub m: &'a Model,
    pub fonts: &'a Shared,
    /// What is under the pointer.
    pub hot: Option<&'a Act>,
    /// The screen it is for.
    pub screen: isize,
    /// How wide that is, in units.
    pub room: f32,
    /// How high.
    pub tall: f32,
    /// The one its bar stands on.
    pub edge: Edge,
    /// Something is open beside the bar, so nothing can come out of it there.
    pub still: bool,
}
impl<'a> Cx<'a> {
    pub fn t(&self) -> &'a Theme {
        &self.m.theme
    }
    /// Whether this panel is open here.
    pub fn open(&self, p: Panel) -> bool {
        self.m.panel == Some(p) && self.m.panel_on.is_none_or(|s| s == self.screen)
    }
    /// Whether the islands stand on each other, with no more room than the bar is thick.
    pub fn upright(&self) -> bool {
        self.edge.upright()
    }
    /// An arrow the way things open from the bar.
    pub fn away(&self) -> Icon {
        match self.edge {
            Edge::Bottom => Icon::Up,
            Edge::Top => Icon::Down,
            Edge::Left => Icon::Right,
            Edge::Right => Icon::Left,
        }
    }
    /// Whether the pointer has stretched that island.
    fn stretched(&self, i: Island) -> bool {
        self.m.out == Some((self.screen, i))
    }
    /// Whether this is under the pointer.
    pub fn over(&self, a: &Act) -> bool {
        self.hot == Some(a)
    }
    /// Let a line pass by if it is too long for its place. `when`: it is worth it right now. Returns whether it
    /// does, and then it must not be written there too.
    pub fn pass(&self, page: &mut Page, at: Rect, text: &str, style: smoothly_compose::TextStyle, when: bool, laps: Option<i32>) -> bool {
        let long = when && self.m.settings.look.marquee && self.wide(text, style.size, style.weight) > at.w;
        if long {
            let style = smoothly_compose::TextStyle { align: smoothly_compose::Align::Left, ..style };
            page.passing.push(crate::ui::Passing { at, text: text.into(), style, scrolls: false, laps });
        }
        long
    }
    /// The same in the part that scrolls.
    pub fn pass_scrolled(&self, page: &mut Page, at: Rect, text: &str, style: smoothly_compose::TextStyle, when: bool) -> bool {
        let long = self.pass(page, at, text, style, when, None);
        if let Some(p) = page.passing.last_mut().filter(|_| long) {
            p.scrolls = true;
        }
        long
    }
    pub fn wide(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.fonts.measure(s, size, weight, None).0.ceil()
    }
}

/// How long the content of an island with one button is made: its padding, the button's, and what is in it.
fn single<'a>(cx: Cx<'a>, inner: f32, panel: Panel, name: &'static str) -> Page<'a> {
    framed(cx, inner + 2.0 * (theme::ISLAND_PAD + 12.0), panel, name)
}
/// An island so long that is one button. With the height of the bar it is a circle.
fn framed<'a>(cx: Cx<'a>, w: f32, panel: Panel, name: &'static str) -> Page<'a> {
    let (mut page, at) = if cx.upright() {
        let b = button(w);
        (Page::new(theme::BAR, w), rect(b.y, b.x, b.h, b.w))
    } else {
        (Page::new(w, theme::BAR), button(w))
    };
    let open = cx.open(panel);
    page.part(at, open, move |ui| {
        let a = ui.area();
        if open {
            ui.p.fill(a, ui.t.r.button, ui.t.open);
        }
        ui.zone(a, ui.t.r.button, Act::Toggle(panel), name);
    });
    page
}
/// A strip that clears the desktop, or brings the windows back.
fn desktop<'a>(cx: Cx) -> Page<'a> {
    let (w, h) = cx.edge.turn((DESKTOP, theme::BAR));
    let mut page = Page::new(w, h);
    page.part(rect(0.0, 0.0, w, h), ("desktop", w as i32), |ui| {
        let a = ui.area();
        let line = if a.h > a.w { (3.0, 18.0) } else { (18.0, 3.0) };
        ui.p.fill(a.center(line.0, line.1), ui.t.r.upto(1.5), ui.t.dim);
        ui.zone(a.inset(3.0, 3.0), ui.t.r.button.min(DESKTOP / 2.0 - 3.0), Act::Desktop, t("Mostrar el escritorio", "Show the desktop"));
    });
    page
}
const DESKTOP: f32 = 20.0;
/// The one button of an island so wide.
pub fn button(w: f32) -> Rect {
    rect(theme::ISLAND_PAD, theme::ISLAND_PAD, w - 2.0 * theme::ISLAND_PAD, theme::BUTTON)
}

/// What an island looks like on a screen. The pill is not here; it is a piece of its own.
pub fn island<'a>(cx: Cx<'a>, i: Island) -> Page<'a> {
    match i {
        Island::Start => start::island(cx),
        Island::Apps => apps::island(cx),
        Island::Performance => performance::island(cx),
        Island::Ai => ai::island(cx),
        Island::Custom => custom::island(cx),
        Island::Tray => tray::island(cx),
        Island::Language => language::island(cx),
        Island::Controls => controls::island(cx),
        Island::Clock => calendar::island(cx),
        Island::Desktop => desktop(cx),
        Island::Pill => Page::new(if cx.upright() { theme::BAR } else { pill::WIDTH }, theme::BAR),
        Island::Tools => tools::island(cx),
        // These two come and go by themselves, see `place`.
        Island::Bubble | Island::Rest => Page::new(0.0, theme::BAR),
    }
}
/// What an island has to say that there is no room for in it. It comes out of the bar there.
pub struct Tongue<'a> {
    pub page: Page<'a>,
    /// It is a card with a neck, and not just more of the island.
    pub neck: bool,
}
/// Those that can stretch.
pub const STRETCH: [Island; 4] = [Island::Pill, Island::Performance, Island::Custom, Island::Rest];
pub fn tongue(cx: Cx, i: Island) -> Option<Tongue> {
    if i == Island::Pill {
        if let Some(page) = notes::card(cx) {
            return Some(Tongue { page, neck: true });
        }
    }
    if !cx.upright() || cx.still {
        return None;
    }
    let page = match i {
        Island::Pill => pill::tongue(cx, cx.stretched(i)),
        Island::Performance if cx.stretched(i) => Some(performance::tongue(cx)),
        Island::Custom if cx.stretched(i) => custom::tongue(cx),
        Island::Rest => rest::tongue(cx),
        _ => None,
    };
    page.map(|page| Tongue { page, neck: false })
}
/// Where words begin on what comes out of a column, and how much they keep free at their end: close to the island, and
/// with some room at the end that is round.
fn beside(cx: Cx) -> (f32, f32) {
    if cx.edge == Edge::Right {
        (16.0, 6.0)
    } else {
        (6.0, 16.0)
    }
}
pub fn panel<'a>(cx: Cx<'a>, p: Panel) -> Page<'a> {
    match p {
        Panel::Start => start::panel(cx),
        Panel::Music => media::panel(cx),
        Panel::Performance => performance::panel(cx),
        Panel::Ai => ai::panel(cx),
        Panel::Tray => tray::panel(cx),
        Panel::Tools => tools::panel(cx),
        Panel::Language => language::panel(cx),
        Panel::Controls => controls::panel(cx),
        Panel::Calendar => calendar::panel(cx),
        Panel::Settings => options::panel(cx),
    }
}
/// The island a panel springs out of.
pub fn home(m: &Model, p: Panel) -> Island {
    match p {
        // The settings can be opened from everywhere, and stay where that was.
        Panel::Settings if m.options.from.is_some_and(|f| f != Panel::Settings) => home(m, m.options.from.unwrap_or(Panel::Controls)),
        Panel::Start => Island::Start,
        Panel::Music => Island::Pill,
        Panel::Performance => Island::Performance,
        Panel::Ai => Island::Ai,
        Panel::Controls | Panel::Settings => Island::Controls,
        Panel::Tray => Island::Tray,
        Panel::Language => Island::Language,
        Panel::Tools => Island::Tools,
        Panel::Calendar => Island::Clock,
    }
}

/// What a panel is about, and the way to what can be set about it. Returns where things go on.
fn title<'a>(page: &mut Page<'a>, name: String, tab: Option<Tab>) -> f32 {
    page.part(rect(16.0, 10.0, page.w - 74.0, 32.0), name.clone(), move |ui| ui.text(&name, ui.area(), smoothly_compose::TextStyle::new(15.0, 600, ui.t.text)));
    if let Some(tab) = tab {
        page.part(rect(page.w - 42.0, 10.0, 32.0, 32.0), "settings", move |ui| ui.round(Icon::Settings, ui.area(), 18.0, Act::Settings(tab), t("Ajustes", "Settings")));
    }
    50.0
}
/// A heading within a panel.
fn heading<'a>(page: &mut Page<'a>, y: f32, text: &'static str) -> f32 {
    page.part(rect(16.0, y, 300.0, 22.0), text, move |ui| ui.text(text, ui.area(), smoothly_compose::TextStyle::new(13.0, 500, ui.t.dim)));
    y + 29.0
}
