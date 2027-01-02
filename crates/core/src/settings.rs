//! The settings file. What is missing, unknown or out of range falls back to a sensible value, so a
//! mistake in one line never costs the others.
use crate::commands::{self, Command};
use crate::store;
use serde::{Deserialize, Deserializer, Serialize};
use smoothly_shapes::color::Color;
pub use smoothly_shapes::Edge;
use std::collections::BTreeMap;
use std::path::Path;

/// Leaves the default in place when a value cannot be understood.
fn lenient<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(T::deserialize(toml::Value::deserialize(d)?).unwrap_or_default())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlassKind {
    /// Blurs whatever is behind, as it moves.
    #[default]
    Live,
    /// No transparency.
    Solid,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Feel {
    #[default]
    Springy,
    Calm,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pace {
    Relaxed,
    Normal,
    #[default]
    Snappy,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Es,
    En,
}
/// How a notification is announced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alerts {
    /// One line in the pill; the rest when pointed at.
    #[default]
    Discreet,
    /// At once in full, above the pill.
    Full,
    /// Only the dot next to the clock.
    Dot,
}
/// What the icon of an app says about what has not been read in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Badge {
    #[default]
    Number,
    /// That there is something, but not how much.
    Dot,
    Off,
}
impl Badge {
    pub fn next(self) -> Badge {
        match self {
            Badge::Number => Badge::Dot,
            Badge::Dot => Badge::Off,
            Badge::Off => Badge::Number,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Island {
    Start,
    Apps,
    Pill,
    Performance,
    Ai,
    /// Captures, colours and the like.
    Tools,
    /// What a file or a program of the user's says.
    Custom,
    /// Programs that work in the background.
    Tray,
    /// What the keyboard types.
    Language,
    Controls,
    Clock,
    /// The strip at the end that clears the desktop.
    Desktop,
    /// What takes a while, beside the music. It comes and goes by itself and is in no file.
    #[serde(skip)]
    Bubble,
    /// The one piece there is while nobody is at the computer.
    #[serde(skip)]
    Rest,
}
impl Island {
    /// Those there are for everybody, in their usual order.
    pub const ALL: [Island; 11] =
        [Island::Start, Island::Apps, Island::Pill, Island::Performance, Island::Ai, Island::Tools, Island::Tray, Island::Language, Island::Controls, Island::Clock, Island::Desktop];
    /// Those that are shown until somebody chooses.
    pub const USUAL: [Island; 10] = [Island::Start, Island::Apps, Island::Pill, Island::Performance, Island::Ai, Island::Tools, Island::Tray, Island::Controls, Island::Clock, Island::Desktop];
}

/// Where along its edge the bar is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    /// On the left, or at the top.
    Start,
    #[default]
    Center,
    End,
    /// Over all of it: what is before the music at one end, what is after it at the other.
    Spread,
}
impl Align {
    pub const ALL: [Align; 4] = [Align::Start, Align::Center, Align::End, Align::Spread];
}
/// Where the bar of a screen stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Dock {
    pub edge: Edge,
    pub align: Align,
}

/// The islands of a screen from left to right, and which of them share one piece of glass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub islands: Vec<Island>,
    pub joined: Vec<Vec<Island>>,
}
impl Row {
    /// The pieces of glass from left to right, each with its islands. Only neighbours can share one.
    /// `seen`: those that have something to show.
    pub fn blocks(&self, seen: impl Fn(Island) -> bool) -> Vec<Vec<Island>> {
        let mut out: Vec<Vec<Island>> = vec![];
        for i in self.islands.iter().copied().filter(|i| seen(*i)) {
            match out.last_mut().filter(|b| self.joined.iter().any(|j| j.contains(&i) && b.last().is_some_and(|l| j.contains(l)))) {
                Some(b) => b.push(i),
                None => out.push(vec![i]),
            }
        }
        out
    }
    pub fn block(&self, i: Island) -> Vec<Island> {
        self.blocks(|_| true).into_iter().find(|b| b.contains(&i)).unwrap_or_default()
    }
    /// Make one piece of the two that these are on.
    pub fn join(&mut self, a: Island, b: Island) {
        let mut all = self.block(a);
        all.extend(self.block(b));
        self.joined.iter_mut().for_each(|j| j.retain(|i| !all.contains(i)));
        self.joined.push(all);
        self.mend();
    }
    /// Make one of everything from one to the other, with what may be hidden in between.
    pub fn connect(&mut self, a: Island, b: Island) {
        let at = |i| self.islands.iter().position(|x| *x == i);
        let (Some(a), Some(b)) = (at(a), at(b)) else { return };
        for n in a.min(b)..a.max(b) {
            self.join(self.islands[n], self.islands[n + 1]);
        }
    }
    /// Cut between these neighbours.
    pub fn cut(&mut self, a: Island, b: Island) {
        let block = self.block(a);
        let Some(at) = block.iter().position(|i| *i == b).filter(|at| *at > 0) else { return };
        self.joined.iter_mut().for_each(|j| j.retain(|i| !block.contains(i)));
        self.joined.push(block[..at].to_vec());
        self.joined.push(block[at..].to_vec());
        self.mend();
    }
    /// Give it glass of its own. One from the middle leaves the others together, so it goes behind them.
    pub fn split(&mut self, i: Island) {
        let block = self.block(i);
        if block.first().is_some_and(|b| *b != i) {
            self.islands.retain(|x| *x != i);
            let last = block.iter().rfind(|x| **x != i).and_then(|l| self.islands.iter().position(|x| x == l));
            self.islands.insert(last.map_or(0, |l| l + 1), i);
        }
        self.free(i);
    }
    /// Give glass of its own to every one of those that share it with this one.
    pub fn scatter(&mut self, i: Island) {
        let block = self.block(i);
        self.joined.iter_mut().for_each(|j| j.retain(|x| !block.contains(x)));
        self.mend();
    }
    /// Take one out of the glass it shares, wherever it goes then. The others stay together.
    pub fn free(&mut self, i: Island) {
        self.joined.iter_mut().for_each(|j| j.retain(|x| *x != i));
        self.mend();
    }
    /// Show an island, or no longer. It comes back to where it belongs: to those it shared its glass with, or
    /// else in front of the first that usually comes after it, but never between two that belong together.
    pub fn toggle(&mut self, i: Island) {
        if let Some(at) = self.islands.iter().position(|x| *x == i) {
            // Without any there would be no way back.
            if self.islands.len() > 1 {
                self.islands.remove(at);
            }
            return;
        }
        let own = self.joined.iter().find(|j| j.contains(&i));
        let friend = own.and_then(|j| self.islands.iter().rposition(|x| j.contains(x) && *x < i).map(|p| p + 1).or_else(|| self.islands.iter().position(|x| j.contains(x))));
        let at = friend.unwrap_or_else(|| {
            let mut at = 0;
            for b in self.blocks(|_| true) {
                if b[0] > i {
                    break;
                }
                at += b.len();
            }
            at
        });
        self.islands.insert(at, i);
    }
    fn mend(&mut self) {
        // These come and go by themselves. No file has a word for them.
        let kept = |i: &Island| !matches!(i, Island::Bubble | Island::Rest);
        self.islands.retain(kept);
        self.joined.iter_mut().for_each(|j| j.retain(kept));
        let mut seen = vec![];
        let mut once = |i: &Island| {
            !seen.contains(i) && {
                seen.push(*i);
                true
            }
        };
        self.islands.retain(&mut once);
        let mut seen = vec![];
        for j in &mut self.joined {
            j.retain(|i| {
                !seen.contains(i) && {
                    seen.push(*i);
                    true
                }
            });
        }
        self.joined.retain(|j| j.len() > 1);
    }
}

/// What the performance island can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stat {
    Cpu,
    Gpu,
    Ram,
    Vram,
    /// How warm the graphics card is.
    Heat,
    Disk,
    Network,
}
impl Stat {
    pub const ALL: [Stat; 7] = [Stat::Cpu, Stat::Gpu, Stat::Ram, Stat::Vram, Stat::Heat, Stat::Disk, Stat::Network];
    pub const USUAL: [Stat; 3] = [Stat::Cpu, Stat::Gpu, Stat::Ram];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub radius: f32,
    pub accent: String,
    /// 1 is the size of the design.
    pub size: f32,
    /// How dark the glass is, 0.3 to 0.95.
    pub tint: f32,
    #[serde(deserialize_with = "lenient")]
    pub glass: GlassKind,
    #[serde(deserialize_with = "lenient")]
    pub motion: Feel,
    #[serde(deserialize_with = "lenient")]
    pub speed: Pace,
    #[serde(deserialize_with = "lenient")]
    pub language: Language,
    /// Whether words that are too long for their place pass by there.
    pub marquee: bool,
    /// Empty: the typeface of Windows.
    pub font: String,
}
impl Default for Look {
    fn default() -> Self {
        Look {
            radius: 24.0,
            accent: "#facc15".into(),
            size: 1.0,
            tint: 0.7,
            glass: Default::default(),
            motion: Default::default(),
            speed: Default::default(),
            language: Default::default(),
            marquee: true,
            font: String::new(),
        }
    }
}
impl Look {
    pub fn accent(&self) -> Color {
        let hex = self.accent.trim().trim_start_matches('#');
        let v = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
        smoothly_shapes::color::rgb(v.unwrap_or(0xfacc15))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    /// Below the bar, and between its islands.
    pub gap: f32,
    /// App ids in their order. Not there: whatever is pinned to the Windows taskbar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pins: Option<Vec<String>>,
    /// Apps that get no button.
    pub hidden: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub islands: Vec<Island>,
    /// Those that share one piece of glass.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Vec::is_empty")]
    pub joined: Vec<Vec<Island>>,
    /// Which edge of the main screen it stands on.
    #[serde(deserialize_with = "lenient")]
    pub edge: Edge,
    /// And where along that.
    #[serde(deserialize_with = "lenient")]
    pub align: Align,
    /// Whether the app in front has its name beside its icon.
    pub app_name: bool,
    /// What the performance island shows.
    #[serde(deserialize_with = "lenient")]
    pub stats: Vec<Stat>,
}
impl Default for Bar {
    fn default() -> Self {
        Bar { gap: 8.0, pins: None, hidden: vec![], islands: Island::USUAL.to_vec(), joined: vec![], edge: Edge::Bottom, align: Align::Center, app_name: true, stats: Stat::USUAL.to_vec() }
    }
}

/// Where the island of one's own gets its words from: a file, or else what a program prints. See `custom`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub file: String,
    pub command: String,
    /// Seconds from one look to the next.
    pub every: u32,
}
impl Default for Source {
    fn default() -> Self {
        Source { file: String::new(), command: String::new(), every: 30 }
    }
}
impl Source {
    pub fn is_set(&self) -> bool {
        !self.file.trim().is_empty() || !self.command.trim().is_empty()
    }
}

/// What one screen shows, by the name Windows gives it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Monitor {
    /// Not there: the main screen has all islands, the others the apps and the clock.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub islands: Option<Vec<Island>>,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Vec::is_empty")]
    pub joined: Vec<Vec<Island>>,
    /// Not there: the lower one. On the main screen, what `bar` says.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub edge: Option<Edge>,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// What to call it.
    pub name: String,
    /// The brightness it was given last, for those that cannot be asked or are darkened by us. 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    #[serde(deserialize_with = "lenient")]
    pub alerts: Alerts,
    pub do_not_disturb: bool,
    /// Seconds one stays in the pill.
    pub seconds: f32,
    #[serde(deserialize_with = "lenient")]
    pub badges: Badge,
    /// Apps that have it another way.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "BTreeMap::is_empty")]
    pub badge_of: BTreeMap<String, Badge>,
}
impl Notices {
    pub fn badge(&self, app: &str) -> Badge {
        self.badge_of.get(app).copied().unwrap_or(self.badges)
    }
    /// One app has it this way. Like all others is no exception.
    pub fn set_badge(&mut self, app: &str, b: Badge) {
        if b == self.badges {
            self.badge_of.remove(app);
        } else {
            self.badge_of.insert(app.into(), b);
        }
    }
}
impl Default for Notices {
    fn default() -> Self {
        Notices { alerts: Default::default(), do_not_disturb: false, seconds: 5.0, badges: Default::default(), badge_of: Default::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clock {
    pub h24: bool,
    pub monday: bool,
    /// Where the sun rises and sets. Not there: the middle of the country set in Windows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<(f64, f64)>,
}
impl Default for Clock {
    fn default() -> Self {
        Clock { h24: false, monday: true, place: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub win: bool,
    pub alt_tab: bool,
    pub volume: bool,
}
impl Default for Keys {
    fn default() -> Self {
        Keys { win: true, alt_tab: true, volume: true }
    }
}

/// Whose volume the wheel over the music changes. With Ctrl it is the other one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Turns {
    #[default]
    All,
    /// The app that plays.
    Playing,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volume {
    #[serde(deserialize_with = "lenient")]
    pub wheel: Turns,
    /// The output that is made louder or softer, by its id in Windows. Empty: the one that is heard.
    #[serde(deserialize_with = "lenient")]
    pub output: String,
}

/// Something that takes a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Work {
    Downloads,
    Copies,
    Agents,
    Builds,
}
impl Work {
    pub const ALL: [Work; 4] = [Work::Downloads, Work::Copies, Work::Agents, Work::Builds];
}
/// Where such things are to be seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Spot {
    /// The line under the app that works fills up.
    #[default]
    App,
    /// A bubble beside the music.
    Bubble,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tasks {
    pub on: bool,
    #[serde(deserialize_with = "lenient")]
    pub place: Spot,
    #[serde(deserialize_with = "lenient")]
    pub shows: Vec<Work>,
    /// Only what takes longer than so many seconds.
    pub after: f32,
    /// Say for a moment that it is done.
    pub done: bool,
}
impl Default for Tasks {
    fn default() -> Self {
        Tasks { on: true, place: Spot::App, shows: Work::ALL.to_vec(), after: 5.0, done: true }
    }
}

/// The cover on the bar breathes with the music.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cover {
    pub on: bool,
    /// How much larger it gets at most, 0.02 to 0.14. The ring around it begins there.
    pub reach: f32,
    /// How many seconds later than Windows says something is heard on Bluetooth. It does not know.
    pub late: f32,
    /// Not while playing.
    pub rests_in_games: bool,
    /// Not without the cable.
    pub rests_on_battery: bool,
}
impl Default for Cover {
    fn default() -> Self {
        Cover { on: true, reach: 0.1, late: 0.18, rests_in_games: true, rests_on_battery: true }
    }
}

/// The words of what plays. To find them, title, artist and length are sent to LRCLIB, so nothing of it is on before the
/// user has said so.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lyrics {
    /// The user knows what is sent, and to whom.
    pub agreed: bool,
    /// In the panel of the music.
    pub panel: bool,
    /// The line that is sung, in place of the title.
    pub island: bool,
    /// On a strip of glass of their own that is there as long as somebody sings.
    pub pinned: bool,
    /// That shows the next line, too.
    pub next: bool,
    #[serde(deserialize_with = "lenient")]
    pub place: Perch,
    /// The screen it is on, by what it is known by. Empty, or one that is not there: wherever the music is.
    pub screen: String,
    /// So many seconds later than they say, or earlier.
    pub later: f32,
}
impl Default for Lyrics {
    fn default() -> Self {
        Lyrics { agreed: false, panel: false, island: false, pinned: false, next: true, place: Perch::Island, screen: String::new(), later: 0.0 }
    }
}
/// Where the strip with the lyrics is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Perch {
    /// Beside the island of the music.
    #[default]
    Island,
    /// In the middle of the upper edge.
    Top,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Which {
    #[default]
    All,
    Main,
    Others,
}
/// What there is to be seen besides the time while nobody is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glimpse {
    Music,
    Date,
    Notices,
}
impl Glimpse {
    pub const ALL: [Glimpse; 3] = [Glimpse::Music, Glimpse::Date, Glimpse::Notices];
}
/// After a while without mouse and keyboard the islands become one quiet piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rest {
    pub on: bool,
    pub minutes: f32,
    #[serde(deserialize_with = "lenient")]
    pub shows: Vec<Glimpse>,
    #[serde(deserialize_with = "lenient")]
    pub screens: Which,
    /// How much darker it is, 0 to 0.6.
    pub dim: f32,
    /// Not while a film or a game runs.
    pub waits_for_video: bool,
    /// Moves by a few pixels now and then.
    pub oled: bool,
}
impl Default for Rest {
    fn default() -> Self {
        Rest { on: false, minutes: 3.0, shows: Glimpse::ALL.to_vec(), screens: Which::All, dim: 0.0, waits_for_video: true, oled: true }
    }
}

/// The bar stays below the edge of the screen until the pointer comes near.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hide {
    pub on: bool,
    #[serde(deserialize_with = "lenient")]
    pub screens: Which,
    /// So near to the edge it has to come.
    pub reach: f32,
    /// Seconds the bar stays once the pointer has gone.
    pub after: f32,
    /// It also comes for what has something to say.
    pub notices: bool,
}
impl Default for Hide {
    fn default() -> Self {
        Hide { on: false, screens: Which::All, reach: 12.0, after: 0.6, notices: false }
    }
}

/// Glass around a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frame {
    #[default]
    None,
    Thin,
    Wide,
}
impl Frame {
    /// How wide it is.
    pub fn width(self) -> f32 {
        match self {
            Frame::None => 0.0,
            Frame::Thin => 4.0,
            Frame::Wide => 9.0,
        }
    }
}
/// A line around a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outline {
    None,
    #[default]
    Soft,
    /// The one in front has it in the accent.
    Accent,
}
/// The windows of all apps with the corners of the bar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Windows {
    pub on: bool,
    #[serde(deserialize_with = "lenient")]
    pub frame: Frame,
    #[serde(deserialize_with = "lenient")]
    pub outline: Outline,
    /// One that is maximised keeps away from the edges of the screen.
    pub float: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Capture,
    Record,
    /// Copies words from a picture.
    Text,
    Color,
    Measure,
    Zoom,
    /// QR codes.
    Code,
    /// The computer does not go to sleep.
    Awake,
}
impl Tool {
    pub const ALL: [Tool; 8] = [Tool::Capture, Tool::Record, Tool::Text, Tool::Color, Tool::Measure, Tool::Zoom, Tool::Code, Tool::Awake];
}
/// So many tools have a button of their own on the bar at most.
pub const PINNED: usize = 3;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tools {
    /// Those that are pinned are on the bar too.
    pub wide: bool,
    #[serde(deserialize_with = "lenient")]
    pub pinned: Vec<Tool>,
    /// Win + Shift + a letter.
    pub keys: bool,
    /// Captures are kept among the pictures, and not only copied.
    pub save: bool,
}
impl Default for Tools {
    fn default() -> Self {
        Tools { wide: false, pinned: vec![Tool::Capture, Tool::Color], keys: true, save: true }
    }
}
impl Tools {
    /// Pin one, or no longer. The first one makes room when there are too many.
    pub fn pin(&mut self, t: Tool) {
        match self.pinned.iter().position(|x| *x == t) {
            Some(at) => drop(self.pinned.remove(at)),
            None => {
                self.pinned.push(t);
                let more = self.pinned.len().saturating_sub(PINNED);
                self.pinned.drain(..more);
            }
        }
    }
}

/// Put it in a list, or take it out.
pub fn flip<T: PartialEq + Ord>(all: &mut Vec<T>, one: T) {
    match all.iter().position(|x| *x == one) {
        Some(at) => drop(all.remove(at)),
        None => all.push(one),
    }
    all.sort();
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    /// Look for new versions, and put them in place at the next start.
    pub auto: bool,
}
impl Default for Updates {
    fn default() -> Self {
        Updates { auto: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "lenient")]
    pub look: Look,
    #[serde(deserialize_with = "lenient")]
    pub bar: Bar,
    #[serde(deserialize_with = "lenient")]
    pub notices: Notices,
    #[serde(deserialize_with = "lenient")]
    pub clock: Clock,
    #[serde(deserialize_with = "lenient")]
    pub keys: Keys,
    #[serde(deserialize_with = "lenient")]
    pub volume: Volume,
    #[serde(deserialize_with = "lenient")]
    pub tasks: Tasks,
    #[serde(deserialize_with = "lenient")]
    pub cover: Cover,
    #[serde(deserialize_with = "lenient")]
    pub lyrics: Lyrics,
    #[serde(deserialize_with = "lenient")]
    pub rest: Rest,
    #[serde(deserialize_with = "lenient")]
    pub hide: Hide,
    #[serde(deserialize_with = "lenient")]
    pub tools: Tools,
    #[serde(deserialize_with = "lenient")]
    pub windows: Windows,
    #[serde(deserialize_with = "lenient")]
    pub updates: Updates,
    #[serde(deserialize_with = "lenient", skip_serializing_if = "BTreeMap::is_empty")]
    pub monitors: BTreeMap<String, Monitor>,
    #[serde(deserialize_with = "lenient")]
    pub custom: Source,
    /// Not there: the usual ones.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<Command>>,
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s: Settings = toml::from_str(text).unwrap_or_default();
        s.mend();
        s
    }
    /// The same, but says so when the text makes no sense.
    pub fn understood(text: &str) -> Option<Settings> {
        let mut s: Settings = toml::from_str(text).ok()?;
        s.mend();
        Some(s)
    }
    pub fn load(path: &Path) -> Settings {
        Self::parse(&store::read(path).unwrap_or_default())
    }
    pub fn text(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
    fn mend(&mut self) {
        let within = |v: &mut f32, from: f32, to: f32, usual: f32| *v = if v.is_finite() { v.clamp(from, to) } else { usual };
        within(&mut self.look.radius, 0.0, 32.0, 24.0);
        within(&mut self.look.size, 0.75, 1.5, 1.0);
        within(&mut self.look.tint, 0.3, 0.95, 0.7);
        within(&mut self.bar.gap, 0.0, 24.0, 8.0);
        within(&mut self.notices.seconds, 2.0, 30.0, 5.0);
        within(&mut self.tasks.after, 0.0, 30.0, 5.0);
        within(&mut self.cover.reach, 0.02, 0.14, 0.1);
        within(&mut self.cover.late, 0.0, 0.5, 0.18);
        within(&mut self.lyrics.later, -3.0, 3.0, 0.0);
        within(&mut self.rest.minutes, 1.0, 30.0, 3.0);
        within(&mut self.rest.dim, 0.0, 0.6, 0.0);
        within(&mut self.hide.reach, 2.0, 80.0, 12.0);
        within(&mut self.hide.after, 0.2, 5.0, 0.6);
        self.tasks.shows.sort();
        self.tasks.shows.dedup();
        self.rest.shows.sort();
        self.rest.shows.dedup();
        let mut seen = vec![];
        self.tools.pinned.retain(|t| {
            !seen.contains(t) && seen.len() < PINNED && {
                seen.push(*t);
                true
            }
        });
        self.custom.every = self.custom.every.clamp(2, 86400);
        if self.bar.islands.is_empty() {
            self.bar.islands = Island::USUAL.to_vec();
        }
        let mend = |islands: &mut Vec<Island>, joined: &mut Vec<Vec<Island>>| {
            let mut r = Row { islands: std::mem::take(islands), joined: std::mem::take(joined) };
            r.mend();
            (*islands, *joined) = (r.islands, r.joined);
        };
        mend(&mut self.bar.islands, &mut self.bar.joined);
        for m in self.monitors.values_mut() {
            match &mut m.islands {
                Some(i) => mend(i, &mut m.joined),
                None => m.joined.clear(),
            }
        }
        self.bar.stats.sort();
        self.bar.stats.dedup();
        if self.bar.stats.is_empty() {
            self.bar.stats = Stat::USUAL.to_vec();
        }
        for m in self.monitors.values_mut() {
            m.light = m.light.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
        }
        self.clock.place = self.clock.place.filter(|(lat, lon)| lat.abs() <= 90.0 && lon.abs() <= 180.0);
    }
    /// Give the screens that are there what was kept for them under another name. Each is told by what it is now, and by
    /// what Windows calls it, which older versions went by. Returns whether anything has changed.
    pub fn adopt(&mut self, there: &[(&str, &str)]) -> bool {
        let before = (self.monitors.clone(), self.lyrics.screen.clone());
        for (key, name) in there.iter().filter(|(key, name)| key != name) {
            // What is left under a name would go to whichever screen has that name next.
            if let Some(old) = self.monitors.remove(*name) {
                self.monitors.entry(key.to_string()).or_insert(old);
            }
            if self.lyrics.screen == *name {
                self.lyrics.screen = key.to_string();
            }
        }
        // One without a serial number is known by where it is plugged in, and that can be another place now.
        let model = |key: &str| key.split_once("-UID").map(|k| k.0.to_string());
        for (key, _) in there.iter().filter(|(key, name)| key != name) {
            let Some(kind) = model(key) else { continue };
            let alike = |k: &str| model(k).as_ref() == Some(&kind);
            let only = there.iter().filter(|t| alike(t.0)).count() == 1;
            if only && alike(&self.lyrics.screen) {
                self.lyrics.screen = key.to_string();
            }
            if self.monitors.contains_key(*key) {
                continue;
            }
            let mut lost = self.monitors.keys().filter(|k| alike(k) && !there.iter().any(|t| t.0 == k.as_str()));
            let (one, more) = (lost.next().cloned(), lost.next().is_some());
            if let Some(old) = one.filter(|_| !more && only).and_then(|k| self.monitors.remove(&k)) {
                self.monitors.insert(key.to_string(), old);
            }
        }
        (&self.monitors, &self.lyrics.screen) != (&before.0, &before.1)
    }
    /// What the bar of a screen is made of.
    pub fn row(&self, screen: &str, primary: bool) -> Row {
        match self.monitors.get(screen).and_then(|m| Some((m.islands.clone()?, m.joined.clone()))) {
            Some((islands, joined)) => Row { islands, joined },
            None if primary => Row { islands: self.bar.islands.clone(), joined: self.bar.joined.clone() },
            None => Row { islands: vec![Island::Apps, Island::Clock, Island::Desktop], joined: vec![] },
        }
    }
    /// Where the bar of a screen stands.
    pub fn dock(&self, screen: &str, primary: bool) -> Dock {
        let usual = if primary { Dock { edge: self.bar.edge, align: self.bar.align } } else { Dock::default() };
        self.monitors.get(screen).map_or(usual, |m| Dock { edge: m.edge.unwrap_or(usual.edge), align: m.align.unwrap_or(usual.align) })
    }
    pub fn put(&mut self, screen: &str, primary: bool, to: Dock) {
        let own = self.monitors.get(screen).is_some_and(|m| m.edge.is_some() || m.align.is_some());
        if primary && !own {
            (self.bar.edge, self.bar.align) = (to.edge, to.align);
        } else if self.dock(screen, primary) != to {
            let m = self.monitors.entry(screen.into()).or_default();
            (m.edge, m.align) = (Some(to.edge), Some(to.align));
        }
    }
    pub fn islands(&self, screen: &str, primary: bool) -> Vec<Island> {
        self.row(screen, primary).islands
    }
    /// Show an island on a screen, or no longer. The last one stays.
    pub fn toggle_island(&mut self, screen: &str, primary: bool, i: Island) {
        self.change_row(screen, primary, |r| r.toggle(i));
    }
    pub fn change_row(&mut self, screen: &str, primary: bool, change: impl FnOnce(&mut Row)) {
        let before = self.row(screen, primary);
        let mut now = before.clone();
        change(&mut now);
        now.mend();
        if now == before {
            return;
        }
        let own = self.monitors.get(screen).is_some_and(|m| m.islands.is_some());
        if primary && !own {
            (self.bar.islands, self.bar.joined) = (now.islands, now.joined);
        } else {
            let m = self.monitors.entry(screen.into()).or_default();
            (m.islands, m.joined) = (Some(now.islands), now.joined);
        }
    }
    /// Show a number on the performance island, or no longer. The last one stays.
    pub fn toggle_stat(&mut self, s: Stat) {
        let v = &mut self.bar.stats;
        match v.iter().position(|x| *x == s) {
            Some(_) if v.len() == 1 => {}
            Some(at) => drop(v.remove(at)),
            None => v.push(s),
        }
        v.sort();
    }
    /// Back to the islands a screen has by itself.
    pub fn usual_islands(&mut self, screen: &str, primary: bool) {
        if let Some(m) = self.monitors.get_mut(screen) {
            m.islands = None;
            m.joined.clear();
        }
        if primary {
            self.bar.islands = Island::USUAL.to_vec();
            self.bar.joined.clear();
        }
    }
    pub fn commands(&self) -> Vec<Command> {
        self.commands.clone().unwrap_or_else(|| commands::usual(self.look.language == Language::En))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_screen_keeps_what_was_set_for_it_when_windows_names_them_the_other_way_round() {
        let mut s = Settings::parse("[monitors.'D1']\nislands = [\"apps\", \"clock\"]\n\n[monitors.'D2']\nname = \"Big\"");
        assert!(s.adopt(&[("BIG-1", "D2"), ("SMALL-1", "D1")]));
        let small = s.islands("SMALL-1", false);
        assert_eq!((small.as_slice(), s.monitors["BIG-1"].name.as_str()), (&[Island::Apps, Island::Clock][..], "Big"));
        assert!(!s.adopt(&[("BIG-1", "D1"), ("SMALL-1", "D2")]), "after a restart");
        assert_eq!((s.islands("SMALL-1", false), s.islands("BIG-1", true)), (small, s.bar.islands.clone()));
        assert!(!s.monitors.contains_key("D1") && !s.monitors.contains_key("D2"));
        assert!(!s.adopt(&[("D1", "D1")]), "Windows does not say which one it is");
    }
    #[test]
    fn the_lyrics_stay_on_the_screen_that_was_chosen_for_them() {
        let on = |screen: &str, there: &[(&str, &str)]| {
            let mut s = Settings::default();
            s.lyrics.screen = screen.into();
            let changed = s.adopt(there);
            (s.lyrics.screen, changed)
        };
        assert_eq!(on("X-UID1", &[("X-UID2", "D1"), ("Y-0a", "D2")]), ("X-UID2".into(), true), "on another socket");
        assert_eq!(on("D2", &[("Y-0a", "D2")]), ("Y-0a".into(), true), "chosen before it was known");
        for (screen, there) in [("", [("X-UID2", "D1"), ("Y-0a", "D2")]), ("Y-0a", [("Y-0b", "D1"), ("Y-0c", "D2")]), ("X-UID1", [("X-UID2", "D1"), ("X-UID3", "D2")])] {
            assert_eq!(on(screen, &there), (screen.into(), false));
        }
    }
    #[test]
    fn a_screen_without_a_number_may_be_plugged_in_elsewhere() {
        let kept = "[monitors.X-UID1]\nname = \"Mine\"";
        let mut s = Settings::parse(kept);
        assert!(s.adopt(&[("X-UID2", "D1")]));
        assert_eq!(s.monitors["X-UID2"].name, "Mine");
        // With two of them nobody can tell, and one with a number is another one.
        for there in [&[("X-UID2", "D1"), ("X-UID3", "D2")][..], &[("X-0a", "D1")], &[("Y-UID1", "D1")]] {
            assert!(!Settings::parse(kept).adopt(there));
        }
    }

    #[test]
    fn what_comes_and_goes_is_never_written() {
        let mut s = Settings::default();
        s.change_row("", true, |r| r.islands.insert(2, Island::Bubble));
        s.change_row("", true, |r| r.join(Island::Pill, Island::Rest));
        assert_eq!(s, Settings::default());
        s.change_row("", true, |r| r.split(Island::Bubble));
        assert!(!s.text().is_empty());
    }
    #[test]
    fn a_mistake_is_told_from_an_empty_file() {
        assert!(Settings::understood("[look\nradius = 8").is_none());
        assert_eq!(Settings::understood(""), Some(Settings::default()));
        // One value that makes no sense is no reason to lose the others.
        assert_eq!(Settings::understood("[look]\nradius = 12.0\nglass = \"foam\"").unwrap().look.radius, 12.0);
    }
    #[test]
    fn the_wheel_is_for_the_whole_pc_unless_somebody_wants_otherwise() {
        assert_eq!(Settings::parse("[lyrics]\nlater = 9").lyrics, Lyrics { later: 3.0, ..Default::default() }, "nothing is asked before the user says so");
        assert_eq!(Settings::default().volume.wheel, Turns::All);
        let s = Settings::parse("[volume]\nwheel = \"playing\"\noutput = 3");
        assert_eq!(s.volume, Volume { wheel: Turns::Playing, output: String::new() });
        assert_eq!(Settings::parse(&s.text()), s);
    }
    #[test]
    fn nothing_written_is_the_design() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("no toml ["), Settings::default());
        assert_eq!(Settings::parse(&Settings::default().text()), Settings::default());
    }
    #[test]
    fn a_mistake_costs_only_its_own_line() {
        let s = Settings::parse("[look]\nradius = 12\nglass = \"foam\"\n[clock]\nh24 = true\n[notices]\nalerts = 7");
        assert_eq!((s.look.radius, s.look.glass, s.clock.h24, s.notices.alerts), (12.0, GlassKind::Live, true, Alerts::Discreet));
    }
    #[test]
    fn numbers_stay_within_reason() {
        let s = Settings::parse("[look]\nradius = 900\nsize = nan\ntint = -1\naccent = \"yellow\"\n[clock]\nplace = [200.0, 0.0]");
        assert_eq!((s.look.radius, s.look.size, s.look.tint), (32.0, 1.0, 0.3));
        assert_eq!(s.look.accent(), Look::default().accent());
        assert_eq!(s.clock.place, None);
    }
    #[test]
    fn a_second_screen_has_apps_and_clock_unless_told_otherwise() {
        let s = Settings::parse("[monitors.\"DISPLAY9\"]\nislands = [\"clock\", \"clock\", \"pill\"]");
        assert_eq!(s.islands("DISPLAY1", true), Island::USUAL);
        assert_eq!(s.islands("DISPLAY2", false), [Island::Apps, Island::Clock, Island::Desktop]);
        assert_eq!(s.islands("DISPLAY9", false), [Island::Clock, Island::Pill]);
    }
    #[test]
    fn every_screen_has_its_bar_where_it_is_wanted() {
        let mut s = Settings::parse("[bar]\nedge = \"left\"\nalign = \"nowhere\"\n[monitors.\"B\"]\nedge = \"up\"\nalign = \"end\"");
        assert_eq!(s.dock("A", true), Dock { edge: Edge::Left, align: Align::Center });
        assert_eq!(s.dock("B", false), Dock { edge: Edge::Bottom, align: Align::End });
        assert_eq!(s.dock("C", false), Dock::default());
        let to = Dock { edge: Edge::Right, align: Align::Spread };
        s.put("A", true, to);
        s.put("C", false, to);
        s.put("D", false, Dock::default());
        let s = Settings::parse(&s.text());
        assert_eq!((s.dock("A", true), s.dock("C", false), s.monitors.contains_key("D")), (to, to, false));
        // The islands of that screen are still the usual ones.
        assert_eq!(s.islands("C", false), [Island::Apps, Island::Clock, Island::Desktop]);
        assert_eq!(s.dock("B", false).align, Align::End);
    }
    #[test]
    fn neighbours_share_glass_and_part_again() {
        use Island::*;
        let all = || Island::USUAL.into_iter().filter(|i| *i != Tools).collect::<Vec<_>>();
        let mut r = Row { islands: all(), joined: vec![] };
        r.join(Performance, Ai);
        r.join(Ai, Tray);
        assert_eq!(r.block(Tray), [Performance, Ai, Tray]);
        assert_eq!(r.blocks(|i| i != Ai)[3], [Performance, Tray]);
        // From the middle it goes behind the others, which stay together.
        let mut s = r.clone();
        s.split(Ai);
        assert_eq!((s.block(Performance), s.block(Ai)), (vec![Performance, Tray], vec![Ai]));
        s.split(Tray);
        assert_eq!(s.joined, Vec::<Vec<Island>>::new());
        let mut apart = r.clone();
        apart.scatter(Ai);
        assert_eq!((apart.islands, apart.joined.len()), (r.islands.clone(), 0));
        // One that is hidden comes back to its own, and no stranger gets between them.
        r.toggle(Ai);
        r.toggle(Ai);
        assert_eq!(r.block(Ai), [Performance, Ai, Tray]);
        r.join(Tray, Controls);
        r.toggle(Clock);
        r.toggle(Clock);
        assert_eq!(r.islands, all());
        r.cut(Ai, Tray);
        assert_eq!((r.block(Ai), r.block(Tray)), (vec![Performance, Ai], vec![Tray, Controls]));
    }
    #[test]
    fn what_shares_glass_is_kept_for_each_screen() {
        let mut s = Settings::default();
        s.change_row("A", true, |r| r.join(Island::Controls, Island::Clock));
        s.change_row("B", false, |r| r.join(Island::Apps, Island::Clock));
        assert_eq!(s.bar.joined, [[Island::Controls, Island::Clock]]);
        assert_eq!(s.row("B", false).joined, [[Island::Apps, Island::Clock]]);
        assert_eq!(Settings::parse(&s.text()), s);
        s.usual_islands("A", true);
        assert!(s.bar.joined.is_empty());
    }
    #[test]
    fn islands_come_and_go_on_one_screen_only() {
        let mut s = Settings::default();
        s.toggle_island("A", true, Island::Ai);
        s.toggle_island("B", false, Island::Pill);
        assert!(!s.islands("A", true).contains(&Island::Ai));
        assert_eq!(s.islands("B", false), [Island::Apps, Island::Pill, Island::Clock, Island::Desktop]);
        s.toggle_island("A", true, Island::Ai);
        assert_eq!(s.islands("A", true), Island::USUAL);
        for i in [Island::Apps, Island::Pill, Island::Clock, Island::Desktop] {
            s.toggle_island("B", false, i);
        }
        assert_eq!(s.islands("B", false), [Island::Desktop]);
        assert_eq!(Settings::parse(&s.text()), s);
    }
    #[test]
    fn each_screen_keeps_its_own_order() {
        let mut s = Settings::default();
        s.change_row("B", false, |r| r.islands = vec![Island::Clock, Island::Apps]);
        assert_eq!((s.islands("A", true), s.islands("B", false)), (Island::USUAL.to_vec(), vec![Island::Clock, Island::Apps]));
        s.change_row("A", true, |r| r.islands = vec![Island::Clock, Island::Start]);
        assert_eq!(s.bar.islands, [Island::Clock, Island::Start]);
    }
    #[test]
    fn the_performance_island_shows_what_was_chosen_and_never_nothing() {
        let mut s = Settings::parse("[bar]\nstats = [\"network\", \"cpu\", \"cpu\"]");
        assert_eq!(s.bar.stats, [Stat::Cpu, Stat::Network]);
        s.toggle_stat(Stat::Cpu);
        s.toggle_stat(Stat::Network);
        assert_eq!(s.bar.stats, [Stat::Network]);
        s.toggle_stat(Stat::Vram);
        assert_eq!(s.bar.stats, [Stat::Vram, Stat::Network]);
        assert_eq!(Settings::parse("[bar]\nstats = []").bar.stats, Stat::USUAL);
    }
    #[test]
    fn what_is_new_stays_within_reason_and_survives_the_file() {
        let s =
            Settings::parse("[tasks]\nplace = \"moon\"\nshows = [\"builds\", \"copies\", \"copies\"]\nafter = 99\n[rest]\ndim = 3\nminutes = 0\n[cover]\nreach = nan\n[hide]\nreach = 0\nafter = 60");
        assert_eq!((s.hide.on, s.hide.reach, s.hide.after), (false, 2.0, 5.0));
        assert_eq!((s.tasks.place, s.tasks.after, s.rest.dim, s.rest.minutes, s.cover.reach), (Spot::App, 30.0, 0.6, 1.0, 0.1));
        assert_eq!(s.tasks.shows, [Work::Copies, Work::Builds]);
        assert_eq!(Settings::parse(&s.text()), s);
        // What changes the whole bar has to be asked for.
        let s = Settings::default();
        assert!(s.tasks.on && s.cover.on && !s.rest.on && !s.hide.on);
    }
    #[test]
    fn no_more_than_three_tools_are_pinned() {
        let mut t = Tools::default();
        t.pin(Tool::Zoom);
        t.pin(Tool::Awake);
        assert_eq!(t.pinned, [Tool::Color, Tool::Zoom, Tool::Awake]);
        t.pin(Tool::Zoom);
        assert_eq!(t.pinned, [Tool::Color, Tool::Awake]);
        let s = Settings::parse("[tools]\npinned = [\"zoom\", \"zoom\", \"text\", \"color\", \"code\"]");
        assert_eq!(s.tools.pinned, [Tool::Zoom, Tool::Text, Tool::Color]);
    }
    #[test]
    fn commands_are_the_usual_ones_until_there_are_others() {
        assert_eq!(Settings::parse("").commands().len(), 3);
        let s = Settings::parse("[[commands]]\nname = \"Mail\"\ndo = [\"open mailto:\"]");
        assert_eq!(s.commands()[0].parsed(), [commands::Step::Open("mailto:".into())]);
        assert_eq!(Settings::parse(&s.text()), s);
        assert!(Settings::parse("commands = []").commands().is_empty());
    }
}
