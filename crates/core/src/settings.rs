//! The settings file. What is missing, unknown or out of range falls back to a sensible value, so a
//! mistake in one line never costs the others.
use crate::commands::{self, Command};
use crate::store;
use serde::{Deserialize, Deserializer, Serialize};
use smoothly_shapes::color::Color;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Island {
    Start,
    Apps,
    Pill,
    Performance,
    Ai,
    /// What a file or a program of the user's says.
    Custom,
    /// Programs that work in the background.
    Tray,
    Controls,
    Clock,
}
impl Island {
    /// Those everybody has, in their usual order.
    pub const ALL: [Island; 8] = [Island::Start, Island::Apps, Island::Pill, Island::Performance, Island::Ai, Island::Tray, Island::Controls, Island::Clock];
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
    /// What the performance island shows.
    #[serde(deserialize_with = "lenient")]
    pub stats: Vec<Stat>,
}
impl Default for Bar {
    fn default() -> Self {
        Bar { gap: 8.0, pins: None, hidden: vec![], islands: Island::ALL.to_vec(), stats: Stat::USUAL.to_vec() }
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
}
impl Default for Notices {
    fn default() -> Self {
        Notices { alerts: Default::default(), do_not_disturb: false, seconds: 5.0 }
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
        self.custom.every = self.custom.every.clamp(2, 86400);
        if self.bar.islands.is_empty() {
            self.bar.islands = Island::ALL.to_vec();
        }
        let once = |v: &mut Vec<Island>| {
            let mut seen = vec![];
            v.retain(|i| {
                !seen.contains(i) && {
                    seen.push(*i);
                    true
                }
            });
        };
        once(&mut self.bar.islands);
        self.monitors.values_mut().filter_map(|m| m.islands.as_mut()).for_each(once);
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
    /// The islands of a screen, from left to right.
    pub fn islands(&self, screen: &str, primary: bool) -> Vec<Island> {
        match self.monitors.get(screen).and_then(|m| m.islands.clone()) {
            Some(v) => v,
            None if primary => self.bar.islands.clone(),
            None => vec![Island::Apps, Island::Clock],
        }
    }
    /// Show an island on a screen, or no longer. The last one stays: without any there would be no way back.
    pub fn toggle_island(&mut self, screen: &str, primary: bool, i: Island) {
        let mut now = self.islands(screen, primary);
        match now.iter().position(|x| *x == i) {
            Some(_) if now.len() == 1 => return,
            Some(at) => drop(now.remove(at)),
            // In front of the first one that usually comes after it.
            None => now.insert(now.iter().position(|x| *x > i).unwrap_or(now.len()), i),
        }
        self.arrange_islands(screen, primary, now);
    }
    /// Put these on a screen, in this order.
    pub fn arrange_islands(&mut self, screen: &str, primary: bool, now: Vec<Island>) {
        let own = self.monitors.get(screen).is_some_and(|m| m.islands.is_some());
        if primary && !own {
            self.bar.islands = now;
        } else {
            self.monitors.entry(screen.into()).or_default().islands = Some(now);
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
        }
        if primary {
            self.bar.islands = Island::ALL.to_vec();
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
        assert_eq!(s.islands("DISPLAY1", true), Island::ALL);
        assert_eq!(s.islands("DISPLAY2", false), [Island::Apps, Island::Clock]);
        assert_eq!(s.islands("DISPLAY9", false), [Island::Clock, Island::Pill]);
    }
    #[test]
    fn islands_come_and_go_on_one_screen_only() {
        let mut s = Settings::default();
        s.toggle_island("A", true, Island::Ai);
        s.toggle_island("B", false, Island::Pill);
        assert!(!s.islands("A", true).contains(&Island::Ai));
        assert_eq!(s.islands("B", false), [Island::Apps, Island::Pill, Island::Clock]);
        s.toggle_island("A", true, Island::Ai);
        assert_eq!(s.islands("A", true), Island::ALL);
        for i in [Island::Apps, Island::Pill, Island::Clock] {
            s.toggle_island("B", false, i);
        }
        assert_eq!(s.islands("B", false), [Island::Clock]);
        assert_eq!(Settings::parse(&s.text()), s);
    }
    #[test]
    fn each_screen_keeps_its_own_order() {
        let mut s = Settings::default();
        s.arrange_islands("B", false, vec![Island::Clock, Island::Apps]);
        assert_eq!((s.islands("A", true), s.islands("B", false)), (Island::ALL.to_vec(), vec![Island::Clock, Island::Apps]));
        s.arrange_islands("A", true, vec![Island::Clock, Island::Start]);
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
    fn commands_are_the_usual_ones_until_there_are_others() {
        assert_eq!(Settings::parse("").commands().len(), 3);
        let s = Settings::parse("[[commands]]\nname = \"Mail\"\ndo = [\"open mailto:\"]");
        assert_eq!(s.commands()[0].parsed(), [commands::Step::Open("mailto:".into())]);
        assert_eq!(Settings::parse(&s.text()), s);
        assert!(Settings::parse("commands = []").commands().is_empty());
    }
}
