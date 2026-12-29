//! The islands. Each module keeps its own state, hears the messages it cares about, and says what
//! its island and its panel look like. None of them knows about windows, screens or painting.
pub mod ai;
pub mod apps;
pub mod calendar;
pub mod controls;
pub mod custom;
pub mod media;
pub mod menu;
pub mod notes;
pub mod options;
pub mod pages;
pub mod performance;
pub mod pill;
pub mod start;
pub mod switcher;
pub mod timer;
pub mod tray;

use crate::act::{Act, Panel};
use crate::icon::Icon;
use crate::ui::{Art, Page};
use smoothly_compose::painter::Shared;
use smoothly_compose::Bitmap;
use smoothly_core::color::rgb;
use smoothly_core::date::Date;
use smoothly_core::settings::{Island, Settings};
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
    pub timer: timer::Timer,
    pub performance: performance::Performance,
    pub ai: ai::Ai,
    pub custom: Option<smoothly_core::custom::Custom>,
    pub controls: controls::Controls,
    pub options: options::Options,
    pub notes: notes::Notes,
    pub calendar: calendar::Calendar,
    pub start: start::Start,
    pub pill: pill::Pill,
    pub switcher: switcher::Switcher,
    /// Whether it starts together with Windows.
    pub autostart: bool,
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
            timer: Default::default(),
            performance: Default::default(),
            ai: Default::default(),
            custom: None,
            controls: Default::default(),
            options: Default::default(),
            notes: Default::default(),
            calendar: Default::default(),
            start: Default::default(),
            pill: Default::default(),
            switcher: Default::default(),
            autostart: false,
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
}
impl<'a> Cx<'a> {
    pub fn t(&self) -> &'a Theme {
        &self.m.theme
    }
    /// Whether this panel is open here.
    pub fn open(&self, p: Panel) -> bool {
        self.m.panel == Some(p) && self.m.panel_on.is_none_or(|s| s == self.screen)
    }
    pub fn wide(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.fonts.measure(s, size, weight, None).0.ceil()
    }
}

/// How wide the content of an island with one button is made: its padding, the button's, and what is in it.
fn single<'a>(cx: Cx<'a>, inner: f32, panel: Panel, name: &'static str) -> Page<'a> {
    framed(cx, inner + 2.0 * (theme::ISLAND_PAD + 12.0), panel, name)
}
/// An island so wide that is one button. With the height of the bar it is a circle.
fn framed<'a>(cx: Cx<'a>, w: f32, panel: Panel, name: &'static str) -> Page<'a> {
    let mut page = Page::new(w, theme::BAR);
    let open = cx.open(panel);
    page.part(button(w), open, move |ui| {
        let a = ui.area();
        if open {
            ui.p.fill(a, ui.t.r.button, ui.t.open);
        }
        ui.zone(a, ui.t.r.button, Act::Toggle(panel), name);
    });
    page
}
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
        Island::Controls => controls::island(cx),
        Island::Clock => calendar::island(cx),
        Island::Pill => Page::new(pill::WIDTH, theme::BAR),
    }
}
pub fn panel<'a>(cx: Cx<'a>, p: Panel) -> Page<'a> {
    match p {
        Panel::Start => start::panel(cx),
        Panel::Music => media::panel(cx),
        Panel::Performance => performance::panel(cx),
        Panel::Ai => ai::panel(cx),
        Panel::Tray => tray::panel(cx),
        Panel::Controls => controls::panel(cx),
        Panel::Calendar => calendar::panel(cx),
        Panel::Settings => options::panel(cx),
    }
}
/// The island a panel springs out of.
pub fn home(p: Panel) -> Island {
    match p {
        Panel::Start => Island::Start,
        Panel::Music => Island::Pill,
        Panel::Performance => Island::Performance,
        Panel::Ai => Island::Ai,
        Panel::Controls | Panel::Settings => Island::Controls,
        Panel::Tray => Island::Tray,
        Panel::Calendar => Island::Clock,
    }
}

/// A heading within a panel.
fn heading<'a>(page: &mut Page<'a>, y: f32, text: &'static str) -> f32 {
    page.part(rect(16.0, y, 200.0, 22.0), text, move |ui| ui.text(text, ui.area(), smoothly_compose::TextStyle::new(13.0, 500, ui.t.dim)));
    y + 29.0
}
