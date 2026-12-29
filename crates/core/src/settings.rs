//! The settings file. What is missing, unknown or out of range falls back to a sensible value, so a
//! mistake in one line never costs the others.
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
    Controls,
    Clock,
}
impl Island {
    pub const ALL: [Island; 7] = [Island::Start, Island::Apps, Island::Pill, Island::Performance, Island::Ai, Island::Controls, Island::Clock];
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
}
impl Default for Bar {
    fn default() -> Self {
        Bar { gap: 8.0, pins: None, hidden: vec![], islands: Island::ALL.to_vec() }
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
        self.clock.place = self.clock.place.filter(|(lat, lon)| lat.abs() <= 90.0 && lon.abs() <= 180.0);
    }
    /// The islands of a screen, from left to right.
    pub fn islands(&self, screen: &str, primary: bool) -> Vec<Island> {
        match self.monitors.get(screen).and_then(|m| m.islands.clone()) {
            Some(v) => v,
            None if primary => self.bar.islands.clone(),
            None => self.bar.islands.iter().copied().filter(|i| matches!(i, Island::Apps | Island::Clock)).collect(),
        }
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
}
