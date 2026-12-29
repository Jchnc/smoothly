//! Commands of one's own, and scenes, which are commands that set several things at once.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Command {
    pub name: String,
    /// What it does, one after the other. See `Step::parse`.
    #[serde(rename = "do")]
    pub steps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A file, a folder, an address or a program.
    Open(String),
    /// A program and what it is told.
    Run(String, String),
    /// 0–1.
    Volume(f32),
    Brightness(f32),
    DoNotDisturb(bool),
    NightLight(bool),
    Microphone(bool),
}

/// A program, in quotes if there are blanks in it, and what it is told.
pub fn split(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let (program, args) = match line.strip_prefix('"') {
        Some(r) => r.split_once('"')?,
        None => line.split_once(char::is_whitespace).unwrap_or((line, "")),
    };
    (!program.is_empty()).then_some((program, args.trim()))
}

impl Step {
    /// `open <target>`, `run <program> <arguments>`, `volume 30`, `brightness 40`,
    /// `do-not-disturb on`, `night-light off`, `microphone on`. Nothing for anything else.
    pub fn parse(line: &str) -> Option<Step> {
        let (what, rest) = line.trim().split_once(char::is_whitespace)?;
        let rest = rest.trim();
        let on = || match rest.to_ascii_lowercase().as_str() {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        let share = || rest.trim_end_matches('%').trim_end().parse::<f32>().ok().filter(|v| (0.0..=100.0).contains(v)).map(|v| v / 100.0);
        Some(match what.to_ascii_lowercase().as_str() {
            "open" if !rest.is_empty() => Step::Open(rest.trim_matches('"').into()),
            "run" => split(rest).map(|(program, args)| Step::Run(program.into(), args.into()))?,
            "volume" => Step::Volume(share()?),
            "brightness" => Step::Brightness(share()?),
            "do-not-disturb" => Step::DoNotDisturb(on()?),
            "night-light" => Step::NightLight(on()?),
            "microphone" => Step::Microphone(on()?),
            _ => return None,
        })
    }
}
impl Command {
    pub fn parsed(&self) -> Vec<Step> {
        self.steps.iter().filter_map(|s| Step::parse(s)).collect()
    }
}

/// What there is until somebody writes their own.
pub fn usual(english: bool) -> Vec<Command> {
    let names = if english { ["Work", "Game", "Night"] } else { ["Trabajo", "Juego", "Noche"] };
    let one = |name: &str, steps: &[&str]| Command { name: name.into(), steps: steps.iter().map(|s| s.to_string()).collect() };
    vec![one(names[0], &["do-not-disturb off", "night-light off"]), one(names[1], &["do-not-disturb on", "night-light off"]), one(names[2], &["do-not-disturb on", "night-light on", "volume 20"])]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps_are_understood_or_left_out() {
        assert_eq!(Step::parse("volume 30 %"), Some(Step::Volume(0.3)));
        assert_eq!(Step::parse("  Night-Light ON "), Some(Step::NightLight(true)));
        assert_eq!(Step::parse(r"open C:\My files\a.txt"), Some(Step::Open(r"C:\My files\a.txt".into())));
        assert_eq!(Step::parse(r#"run "C:\My apps\a.exe" --now x"#), Some(Step::Run(r"C:\My apps\a.exe".into(), "--now x".into())));
        assert_eq!(Step::parse("run code"), Some(Step::Run("code".into(), String::new())));
        for bad in ["", "volume", "volume 300", "volume -1", "volume nan", "microphone maybe", "format c:", "run \"\" x", "run \"open"] {
            assert_eq!(Step::parse(bad), None, "{bad}");
        }
    }
    #[test]
    fn the_usual_ones_have_no_mistakes() {
        assert!(usual(true).iter().all(|c| c.parsed().len() == c.steps.len()));
    }
}
