//! How much there is that has not been read, app by app. There is no one place where Windows keeps that. Programs draw a
//! sign over their button on the taskbar and say in words what it means, apps from the store have a badge, some count in
//! the title of their window, and for all others there are the notifications that came since they were last looked at.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// From nothing to a lot, so of several the largest counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Told {
    Nothing,
    /// There is something, but it does not say how much.
    Something,
    Count(u32),
}
impl Told {
    fn count(n: u32) -> Told {
        if n > 0 {
            Told::Count(n)
        } else {
            Told::Nothing
        }
    }
    /// What fits on an icon.
    pub fn words(self) -> Option<String> {
        match self {
            Told::Count(n @ 1..=9) => Some(n.to_string()),
            Told::Count(10..) => Some("9+".into()),
            _ => None,
        }
    }
}

/// What the sign over a button means, by the words that come with it. `None` if it is about something else: whether one is
/// available, whose profile it is, that something is being recorded.
pub fn of_sign(words: &str, exe: &str) -> Option<Told> {
    let low = words.trim().to_lowercase();
    let n = number(&low);
    // Programs made with Electron say "-1 unread" when they only want the dot.
    if low.find(|c: char| c.is_ascii_digit()).is_some_and(|i| low[..i] == *"-" || low[..i] == *"−") {
        return Some(Told::Something);
    }
    // Discord counts its pictures from 0 and says that number, so it is always one less than the picture shows. It has
    // another way to say it as well, with more words and the right number.
    let discord = exe.rsplit('\\').next().is_some_and(|f| f.to_lowercase().starts_with("discord"));
    if let (true, Some(n), Some((_, "notifications"))) = (discord, n, low.split_once(' ')) {
        return Some(Told::Count(n.saturating_add(1)));
    }
    match n {
        // It is there, so there is something.
        Some(0) => Some(Told::Something),
        Some(n) => Some(Told::Count(n)),
        None => {
            const NEWS: [&str; 27] = [
                "unread",
                "new ",
                "messag",
                "mention",
                "notif",
                "mail",
                "sin leer",
                "no leíd",
                "nuev",
                "mensaj",
                "mencion",
                "non lu",
                "nouve",
                "ungelesen",
                "neue ",
                "nachricht",
                "não lid",
                "nova ",
                "novas ",
                "mensage",
                "nuov",
                "non lett",
                "непрочит",
                "сообщ",
                "未读",
                "未読",
                "통지",
            ];
            (!low.starts_with("no ") && NEWS.iter().any(|w| low.contains(w))).then_some(Told::Something)
        }
    }
}
/// The first number in it, unless that is a time, a share or a version.
fn number(s: &str) -> Option<u32> {
    let mut rest = &s[s.find(|c: char| c.is_ascii_digit())?..];
    let count = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut digits = String::new();
    loop {
        let (group, after) = rest.split_at(count(rest));
        digits.push_str(group);
        let Some(sign) = after.chars().next() else { break };
        let next = &after[sign.len_utf8()..];
        // 1,234 and 1 234 are one number.
        match (sign, count(next)) {
            ('%', _) | (':' | '/', 1..) => return None,
            (' ', 0) if next.starts_with('%') => return None,
            (',' | '.' | ' ' | '\u{a0}' | '\u{202f}' | '\'' | '’', 3) => rest = next,
            (',' | '.', 1..) => return None,
            _ => break,
        }
    }
    Some(digits.parse().unwrap_or(u32::MAX))
}

/// What the badge of an app from the store means: a number, or the name of a sign. Those that say how somebody is or
/// what plays are not about anything new.
pub fn of_badge(value: &str) -> Option<Told> {
    let v = value.trim();
    if let Ok(n) = v.parse() {
        return Some(Told::count(n));
    }
    match v.to_lowercase().as_str() {
        "none" => Some(Told::Nothing),
        "newmessage" | "alert" | "attention" | "alarm" => Some(Told::Something),
        _ => None,
    }
}

/// The number that a program puts beside its name: `(3) Name`, `Chat - Name (3)`, `Name - (3) Chat`. Only right beside
/// it, or every copy of a file would have something new. Telegram leaves its name out while a chat is open, and then the
/// number stands alone behind a dash: `Chat – (3)`.
pub fn of_title(title: &str, app: &str) -> Option<u32> {
    let (title, app) = (title.trim().to_lowercase(), app.trim().to_lowercase());
    if app.is_empty() {
        return None;
    }
    let first = |s: &str| {
        let (n, rest) = s.strip_prefix('(')?.split_once(')')?;
        Some((n.trim_end_matches('+').parse::<u32>().ok()?, rest.trim().to_string()))
    };
    let alone = |s: &str| !s.starts_with(|c: char| c.is_alphanumeric());
    if let Some((n, rest)) = first(&title) {
        let begins = rest.strip_prefix(&app).is_some_and(alone);
        let ends = rest.strip_suffix(&app).is_some_and(|r| r.trim_end().ends_with(['-', '–', '—', '|', '·']));
        if begins || ends {
            return Some(n);
        }
    }
    if let Some((n, rest)) = title.rfind('(').and_then(|i| Some((first(&title[i..])?, &title[..i]))).filter(|((_, after), _)| after.is_empty()).map(|((n, _), before)| (n, before.trim_end())) {
        let named = rest.strip_suffix(&app).is_some_and(|r| r.is_empty() || r.trim_end().ends_with(['-', '–', '—', '|', '·']));
        if named || rest.ends_with('–') {
            return Some(n);
        }
    }
    let rest = title.strip_prefix(&app)?.trim();
    let (n, rest) = first(rest).or_else(|| first(rest.strip_prefix(['-', '–', '—', '|', '·'])?.trim()).map(|(n, _)| (n, String::new())))?;
    rest.is_empty().then_some(n)
}

/// A window whose program has put a sign over its button, or taken it away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sign {
    pub window: isize,
    pub process: u32,
    pub exe: String,
    pub told: Told,
    /// It has said before that there is something. When the sign is gone after that, there is nothing.
    speaks: bool,
    /// There is a sign, but nobody knows what it means.
    #[serde(default)]
    silent: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Unread {
    pub signs: Vec<Sign>,
    /// When each app was last in front. Seconds since 1970, UTC.
    seen: HashMap<String, i64>,
    /// Nothing older than this counts.
    since: i64,
    /// When this was written down.
    at: i64,
}

/// What was known before is still true if we were away for no longer than this, in seconds.
const AWAY: i64 = 90;
/// What came while Windows was starting has not been seen by anybody.
const STARTING: i64 = 600;

impl Unread {
    pub fn new(kept: Unread, now: i64, booted: i64) -> Unread {
        if (0..=AWAY).contains(&(now - kept.at)) {
            return kept;
        }
        Unread { since: if (0..=STARTING).contains(&(now - booted)) { booted } else { now }, ..Default::default() }
    }
    pub fn to_keep(&self, now: i64) -> Unread {
        Unread { at: now, ..self.clone() }
    }
    /// A program says what the sign over a window means. `None`: nobody knows. Returns whether one like that was taken
    /// away: whatever there was has been seen.
    pub fn sign(&mut self, window: isize, process: u32, exe: String, told: Option<Told>) -> bool {
        let known = self.signs.iter().position(|s| s.window == window).map(|i| self.signs.remove(i)).filter(|k| k.process == process);
        let speaks = told.is_some_and(|t| t != Told::Nothing) || told.is_some() && known.as_ref().is_some_and(|k| k.speaks);
        self.signs.push(Sign { window, process, exe, told: told.unwrap_or(Told::Nothing), speaks, silent: told.is_none() });
        told == Some(Told::Nothing) && known.is_some_and(|k| k.silent)
    }
    /// This app is in front of the user, or was until now.
    pub fn looked(&mut self, app: &str, now: i64) {
        self.seen.insert(app.into(), now);
    }
    /// What there is for an app: what the signs over its windows say, its badge, the number in the title of its windows,
    /// or else its notifications, of which these are the times at which they came.
    pub fn of<'a>(&self, app: &str, signs: impl Iterator<Item = &'a Sign>, badge: Option<Told>, title: Option<u32>, notes: impl Iterator<Item = i64>) -> Told {
        // What a program says itself is right, also when that is nothing.
        let sign = signs.filter(|s| s.speaks).map(|s| s.told).max();
        sign.or(badge).or(title.map(Told::count)).unwrap_or_else(|| {
            let since = self.seen.get(app).map_or(self.since, |s| self.since.max(*s));
            Told::count(notes.filter(|at| *at > since).count() as u32)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DISCORD: &str = r"C:\x\app-1.0\Discord.exe";

    #[test]
    fn signs_are_understood() {
        for (words, told) in [
            ("3 unread messages", Some(Told::Count(3))),
            ("1 mensaje sin leer", Some(Told::Count(1))),
            ("You have 12 new messages", Some(Told::Count(12))),
            ("1,234 unread messages", Some(Told::Count(1234))),
            ("1 234 567 messages", Some(Told::Count(1_234_567))),
            ("2 chats, 14 messages", Some(Told::Count(2))),
            ("Version 1.5", None),
            ("99999999999999 unread", Some(Told::Count(u32::MAX))),
            ("5+ unread", Some(Told::Count(5))),
            ("More than 99 unread notifications", Some(Told::Count(99))),
            ("−1 unread", Some(Told::Something)),
            ("Unread messages", Some(Told::Something)),
            ("Mensajes nuevos", Some(Told::Something)),
            ("", None),
            ("Available", None),
            ("No notifications", None),
            ("Recording 03:45", None),
            ("45 % done", None),
            ("Profile of Ana", None),
        ] {
            assert_eq!(of_sign(words, "a.exe"), told, "{words}");
        }
    }
    /// It says "0 notifications" for one, up to "9 notifications" for ten and more.
    #[test]
    fn discord_says_one_too_few() {
        assert_eq!(of_sign("0 notifications", DISCORD), Some(Told::Count(1)));
        assert_eq!(of_sign("9 notifications", DISCORD).and_then(Told::words).as_deref(), Some("9+"));
        assert_eq!(of_sign("Unread messages", DISCORD), Some(Told::Something));
        assert_eq!(of_sign("3 notificaciones sin leer", DISCORD), Some(Told::Count(3)));
        assert_eq!(of_sign("3 unread notifications", DISCORD), Some(Told::Count(3)));
        assert_eq!(of_sign("-1 notificaciones sin leer", DISCORD), Some(Told::Something));
        assert_eq!(of_sign("2 notifications", "other.exe"), Some(Told::Count(2)));
    }
    #[test]
    fn badges_are_numbers_or_signs() {
        assert_eq!(["12", "0", "newMessage", "none", "busy", ""].map(of_badge), [Some(Told::Count(12)), Some(Told::Nothing), Some(Told::Something), Some(Told::Nothing), None, None]);
    }
    #[test]
    fn titles_count_beside_the_name() {
        for (title, app, n) in [
            ("Telegram (3)", "Telegram", Some(3)),
            ("Telegram Desktop (3)", "Telegram", None),
            ("Ana - Telegram (3)", "Telegram", Some(3)),
            ("(2) Ana – (5)", "Telegram", Some(5)),
            ("Ana (2)", "Telegram", None),
            ("(2) Discord | #general", "Discord", Some(2)),
            ("(4) Ana - Slack", "Slack", Some(4)),
            ("WhatsApp - (7) WhatsApp", "WhatsApp", Some(7)),
            ("(99+) Teams", "Teams", Some(99)),
            ("Notes (2).txt - Notepad", "Notepad", None),
            ("(2) Notes.txt", "Notepad", None),
            ("(3) Discordia", "Discord", None),
            ("Photos (2)", "Explorer", None),
            ("(3)", "", None),
            ("Discord", "Discord", None),
        ] {
            assert_eq!(of_title(title, app), n, "{title}");
        }
    }
    #[test]
    fn who_speaks_for_itself_is_believed() {
        let mut u = Unread::new(Unread::default(), 10_000, 0);
        let notes = [9_000, 10_005, 10_006];
        let now = |u: &Unread| u.of("a", u.signs.iter(), None, None, notes.into_iter());
        let say = |u: &mut Unread, t| assert!(!u.sign(1, 2, "a.exe".into(), t));
        assert_eq!(now(&u), Told::Count(2), "older ones were there before us");
        // Many programs begin by taking away a sign they never had.
        say(&mut u, Some(Told::Nothing));
        assert_eq!(now(&u), Told::Count(2));
        say(&mut u, Some(Told::Count(5)));
        assert_eq!(now(&u), Told::Count(5));
        say(&mut u, Some(Told::Nothing));
        assert_eq!(now(&u), Told::Nothing, "read somewhere else");
        // A sign without words does not tell what it is about, only when that is over.
        assert!(!u.sign(1, 2, "a.exe".into(), None));
        assert_eq!(now(&u), Told::Count(2));
        assert!(u.sign(1, 2, "a.exe".into(), Some(Told::Nothing)));
        assert!(!u.sign(1, 2, "a.exe".into(), Some(Told::Nothing)));
        u.looked("a", 10_005);
        assert_eq!(now(&u), Told::Count(1));
        assert_eq!(u.of("a", [].iter(), None, Some(4), notes.into_iter()), Told::Count(4));
        assert_eq!(u.of("a", [].iter(), Some(Told::Nothing), Some(4), notes.into_iter()), Told::Nothing);
    }
    #[test]
    fn a_short_absence_changes_nothing() {
        let of = |u: Unread, notes: [i64; 2]| u.of("a", [].iter(), None, None, notes.into_iter());
        let mut u = Unread::new(Unread::default(), 1000, 0);
        u.looked("a", 1050);
        let kept = u.to_keep(2000);
        assert_eq!(of(Unread::new(kept.clone(), 2010, 0), [1040, 1060]), Told::Count(1));
        assert_eq!(of(Unread::new(kept, 5000, 0), [1040, 1060]), Told::Nothing);
        // Windows has just started: they came before us, but nobody has seen them.
        assert_eq!(of(Unread::new(Unread::default(), 1000, 900), [800, 950]), Told::Count(1));
    }
}
