//! The words of a song: which ones are asked for, whether an answer is really about this song, and which line is sung now.
//!
//! What a player says is anything from a clean name to the title of a video. So it is tidied step by step, and an answer
//! only counts when title and artist fit; its times only count when it is as long as what plays. No words are better than
//! those of another song.
use crate::search::plain;
use serde::Deserialize;
use std::collections::BTreeSet;

/// What plays, as the player tells it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 0: nobody knows.
    pub seconds: f64,
    /// Windows was told that it is a film and no music.
    pub film: bool,
    /// It comes from a browser, where anything can play.
    pub web: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Seconds from the start.
    pub at: f64,
    /// Empty where nobody sings.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Words {
    Timed(Vec<Line>),
    /// Nobody knows when each is sung, or not for a version as long as this one.
    Plain(Vec<String>),
    /// There is a song, but nobody sings in it.
    Instrumental,
    /// Nobody has them.
    Unknown,
}

/// After so many seconds a line has been sung, even if the next one is far away.
const HELD: f64 = 12.0;
/// A silence shorter than this is only a breath.
const BREATH: f64 = 4.0;

/// The line that is sung at a moment. Not there: it has not begun.
pub fn line_at(lines: &[Line], t: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= t).checked_sub(1)
}
/// The same, but nothing while nobody sings.
pub fn sung(lines: &[Line], t: f64) -> Option<usize> {
    line_at(lines, t).filter(|i| !lines[*i].text.is_empty() && t - lines[*i].at < HELD)
}
/// When there is something else to show than at that moment.
pub fn change_after(lines: &[Line], t: f64) -> Option<f64> {
    let next = lines.get(lines.partition_point(|l| l.at <= t)).map(|l| l.at);
    let over = sung(lines, t).map(|i| lines[i].at + HELD);
    [next, over].into_iter().flatten().reduce(f64::min)
}

// Reading them.

/// `mm:ss.xx`, also with hours in front, in seconds.
fn stamp(s: &str) -> Option<f64> {
    let mut all = 0.0;
    let parts: Vec<&str> = s.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for p in parts {
        let p = p.trim().replace(',', ".");
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        all = all * 60.0 + p.parse::<f64>().ok()?;
    }
    Some(all)
}
/// Without the times that some files have for each word: `<00:12.00>`.
fn without_word_times(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(from) = rest.find('<') {
        match rest[from..].find('>') {
            Some(n) if stamp(&rest[from + 1..from + n]).is_some() => {
                out.push_str(&rest[..from]);
                rest = &rest[from + n + 1..];
            }
            _ => {
                out.push_str(&rest[..=from]);
                rest = &rest[from + 1..];
            }
        }
    }
    out + rest
}
fn one_space(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Lines with times in front, in the order they are sung. Not there: that is no such text.
pub fn timed(text: &str) -> Option<Vec<Line>> {
    let (mut all, mut shift): (Vec<Line>, f64) = (vec![], 0.0);
    for l in text.lines() {
        let (mut rest, mut at) = (l.trim().trim_start_matches('\u{feff}'), vec![]);
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            match stamp(tag) {
                Some(t) => at.push(t),
                None => {
                    if let Some(ms) = tag.strip_prefix("offset:").and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()) {
                        shift = ms / 1000.0;
                    }
                    break;
                }
            }
            rest = after.trim_start();
        }
        let text = one_space(&without_word_times(rest));
        all.extend(at.into_iter().map(|at| Line { at, text: text.clone() }));
    }
    // More of it means earlier.
    all.iter_mut().for_each(|l| l.at = (l.at - shift).max(0.0));
    all.sort_by(|a, b| a.at.total_cmp(&b.at));
    let mut out: Vec<Line> = vec![];
    for l in all {
        match out.last_mut() {
            // Two at once are one with a translation below it.
            Some(o) if l.at - o.at < 0.05 => {
                if !l.text.is_empty() && l.text != o.text {
                    o.text = if o.text.is_empty() { l.text } else { format!("{}\n{}", o.text, l.text) };
                }
            }
            Some(o) if l.text.is_empty() && o.text.is_empty() => {}
            _ => out.push(l),
        }
    }
    // A breath between two lines is not worth letting go of the first one.
    let next: Vec<Option<f64>> = out.iter().skip(1).map(|l| Some(l.at)).chain([None]).collect();
    let mut n = next.into_iter();
    out.retain(|l| {
        let next = n.next().flatten();
        !l.text.is_empty() || next.is_none_or(|n| n - l.at >= BREATH)
    });
    let sung = out.iter().filter(|l| !l.text.is_empty()).count();
    (sung >= 2 && out.last()?.at > out.first()?.at).then_some(out)
}
fn untimed(text: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for l in text.lines().map(one_space) {
        if !l.is_empty() || out.last().is_some_and(|o| !o.is_empty()) {
            out.push(l);
        }
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    (!out.is_empty()).then_some(out)
}

// Tidying names.

fn words(text: &str) -> Vec<String> {
    let text: String = plain(text).chars().filter(|c| !matches!(c, '\'' | '’' | '`' | '´')).collect();
    text.replace('&', " and ").split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}
fn compact(text: &str) -> String {
    words(text).concat()
}

/// Says something about the video or the file, and nothing about the song.
#[rustfmt::skip]
const NOISE: [&str; 44] = [
    "official", "oficial", "officiel", "offizielles", "ufficiale", "video", "videoclip", "clip", "music", "musical", "audio", "lyric", "lyrics",
    "letra", "letras", "con", "with", "and", "y", "visualizer", "visualiser", "visualizador", "hd", "hq", "uhd", "4k", "8k", "1080p", "720p", "mv", "m",
    "v", "remaster", "remastered", "remasterizado", "remasterizada", "digital", "explicit", "clean", "subtitulado", "subtitulada", "sub", "full", "original",
];
/// Of these alone it can be told at the end of a title that they do not belong to it.
#[rustfmt::skip]
const TAIL: [&str; 21] = [
    "official", "oficial", "video", "videoclip", "clip", "audio", "lyric", "lyrics", "letra", "letras", "visualizer", "visualiser", "visualizador", "hd",
    "hq", "4k", "8k", "mv", "remastered", "subtitulado", "subtitulada",
];
/// Another version, which is sung at other times: as it is written, and what it is.
#[rustfmt::skip]
const VERSIONS: [(&str, &str); 34] = [
    ("live", "live"), ("vivo", "live"), ("directo", "live"), ("concert", "live"), ("concierto", "live"), ("unplugged", "live"), ("session", "live"),
    ("sesion", "live"), ("remix", "remix"), ("rmx", "remix"), ("mix", "remix"), ("bootleg", "remix"), ("mashup", "remix"), ("acoustic", "acoustic"),
    ("acustico", "acoustic"), ("acustica", "acoustic"), ("karaoke", "karaoke"), ("instrumental", "instrumental"), ("cover", "cover"), ("sped", "fast"),
    ("nightcore", "fast"), ("speed", "fast"), ("slowed", "slow"), ("reverb", "slow"), ("demo", "demo"), ("extended", "extended"), ("edit", "edit"),
    ("orchestral", "orchestral"), ("reprise", "reprise"), ("piano", "piano"), ("loop", "long"), ("hour", "long"), ("hours", "long"), ("horas", "long"),
];
const FEATURING: [&str; 5] = ["feat", "ft", "featuring", "prod", "from"];

fn noise(w: &[String]) -> bool {
    w.iter().all(|w| NOISE.contains(&w.as_str()) || w.bytes().all(|b| b.is_ascii_digit()))
}
fn versions(w: &[String]) -> BTreeSet<&'static str> {
    w.iter().filter_map(|w| VERSIONS.iter().find(|v| v.0 == w)).map(|v| v.1).collect()
}

/// A title taken apart.
#[derive(Clone, Debug, Default, PartialEq)]
struct Name {
    /// As it would be written, without what does not belong to it.
    text: String,
    versions: BTreeSet<&'static str>,
    /// What else is said in brackets.
    aside: BTreeSet<String>,
    /// The same as it was written, to ask for it.
    more: String,
}
impl Name {
    /// What stands in brackets or behind a dash: nothing to do with the song, another version of it, or something else.
    fn add(&mut self, said: &str) {
        let w = words(said);
        let v = versions(&w);
        if !v.is_empty() {
            self.versions.extend(v);
        } else if !noise(&w) && !FEATURING.contains(&w[0].as_str()) && w[0] != "con" && w[0] != "with" {
            self.aside.insert(w.concat());
            self.more += &format!(" ({})", said.trim());
        }
    }
}
/// ` - ` and its relatives.
fn parts(text: &str) -> Vec<&str> {
    let mut out = vec![text];
    for by in [" - ", " – ", " — ", " | ", " ‒ ", " // ", " • ", " · ", " ~ ", "｜"] {
        out = out.into_iter().flat_map(|t| t.split(by)).collect();
    }
    out.into_iter().map(str::trim).filter(|t| !words(t).is_empty()).collect()
}
/// From where somebody else is named who takes part.
fn guests(text: &str) -> Option<usize> {
    let low = text.to_ascii_lowercase();
    [" feat ", " feat. ", " ft ", " ft. ", " featuring ", " prod. ", " prod by "].iter().filter_map(|f| low.find(f)).filter(|at| *at > 0).min()
}
/// The name of a file without what says how it is stored and which one it is on the disc.
fn unfiled(title: &str) -> &str {
    let t = title.trim();
    let Some((name, _)) = t.rsplit_once('.').filter(|(_, e)| ["mp3", "flac", "m4a", "wav", "ogg", "opus", "mp4", "webm", "mkv", "aac", "wma"].contains(&e.to_ascii_lowercase().as_str())) else {
        return t;
    };
    let rest = name.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = rest.trim_start_matches(['.', '-', '_', ' ']);
    if rest.is_empty() || rest.len() == name.len() {
        name
    } else {
        rest
    }
}
fn name(title: &str) -> Name {
    let mut n = Name::default();
    // What is in brackets.
    let (mut out, mut inside, mut depth) = (String::new(), String::new(), 0);
    for c in title.chars() {
        match c {
            '(' | '[' | '{' | '【' | '（' => {
                depth += 1;
                inside.push(' ');
            }
            ')' | ']' | '}' | '】' | '）' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let said = std::mem::take(&mut inside);
                    if !words(&said).is_empty() {
                        n.add(&said);
                    }
                    out.push(' ');
                }
            }
            c if depth > 0 => inside.push(c),
            c => out.push(c),
        }
    }
    if words(&out).is_empty() {
        // All of it is in brackets, so that is the title.
        out = title.chars().map(|c| if "()[]{}【】（）".contains(c) { ' ' } else { c }).collect();
        n = Name::default();
    }
    // What stands behind the last dash, if it is only about the version.
    let mut p = parts(&out);
    while p.len() > 1 {
        let w = words(p[p.len() - 1]);
        let about = |w: &String| VERSIONS.iter().any(|v| v.0 == w);
        if !(noise(&w) || w.first().is_some_and(about) && w.len() > 2 || w.last().is_some_and(about) || w.len() == 1 && about(&w[0])) {
            break;
        }
        n.add(p[p.len() - 1]);
        p.pop();
    }
    let mut text = p.join(" - ");
    if let Some(at) = guests(&format!("{text} ")) {
        text.truncate(at);
    }
    // What is said about the video without brackets.
    let mut w: Vec<&str> = text.split_whitespace().collect();
    while w.len() > 1 && words(w[w.len() - 1]).iter().all(|x| TAIL.contains(&x.as_str())) {
        w.pop();
    }
    n.text = w.join(" ").trim_matches([' ', '-', '|', ',', '"', '“', '”']).to_string();
    n
}
/// The name of a channel, as the one of who sings.
fn who(artist: &str) -> String {
    let a = artist.trim();
    let a = a.strip_suffix("- Topic").unwrap_or(a).trim();
    let Some(a) = a.strip_suffix("VEVO").or_else(|| a.strip_suffix("Vevo")).filter(|a| !a.trim().is_empty()) else { return a.to_string() };
    // `TwoWordsVEVO`.
    let mut out = String::new();
    for c in a.trim().chars() {
        if c.is_uppercase() && out.chars().last().is_some_and(char::is_lowercase) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}
/// Everybody who is named there, and all of them together, as they are compared.
fn singers(artist: &str) -> BTreeSet<String> {
    let artist = who(artist);
    let mut text = format!(" {artist} ");
    for by in [" feat. ", " feat ", " ft. ", " ft ", " x ", " X ", " y ", " and ", " And ", " vs ", " vs. ", " con ", " with ", " Feat. ", " Ft. ", ",", "&", ";", "/", "+", "•", "|"] {
        text = text.replace(by, "\u{1}");
    }
    let official = |w: Vec<String>| w.into_iter().filter(|w| !["official", "oficial", "music", "musica", "tv", "channel", "canal", "the"].contains(&w.as_str())).collect::<String>();
    let each = text.split('\u{1}').chain([artist.as_str()]).flat_map(|t| [compact(t), official(words(t))]);
    each.filter(|s| s.chars().count() > 1 || !s.is_ascii()).collect()
}

/// How many letters have to be changed, up to a few.
fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut before = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let next = (before + (x != y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            before = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}
/// Whether two titles are the same but for a slip of the pen. A number is never one.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (compact(a), compact(b));
    let digits = |s: &str| s.chars().filter(|c| c.is_numeric()).collect::<String>();
    let slips = a.chars().count().min(b.chars().count()).min(200) / 10;
    !a.is_empty() && (a == b || slips > 0 && a.len().abs_diff(b.len()) <= 8 && digits(&a) == digits(&b) && apart(&a, &b) <= slips.min(2))
}

/// One way to understand what the player says.
#[derive(Clone, Debug, PartialEq)]
struct Guess {
    title: Name,
    artist: String,
}
/// All of them, the most likely one first.
fn guesses(s: &Song) -> Vec<Guess> {
    let (raw, artist) = (unfiled(&s.title), who(&s.artist));
    let whole = name(raw);
    let mut out = vec![];
    let known = singers(&artist);
    let p = parts(&whole.text);
    let given = |text: &str| Name { text: name(text).text, ..whole.clone() };
    if p.len() > 1 {
        for (a, t) in [(p[0], p[1]), (p[1], p[0])] {
            out.push(Guess { title: given(t), artist: a.to_string() });
        }
        // It names the one who sings, too: then the other half is the title.
        if singers(p[1]).intersection(&known).next().is_some() && singers(p[0]).intersection(&known).next().is_none() {
            out.reverse();
        }
    }
    // Singer "Song".
    let quoted = [('"', '"'), ('“', '”'), ('「', '」'), ('『', '』'), ('«', '»')].into_iter().find_map(|(a, b)| {
        let (before, rest) = raw.split_once(a)?;
        let (inside, _) = rest.split_once(b)?;
        (!words(inside).is_empty()).then(|| (before.trim().trim_end_matches(['-', ' ']).to_string(), inside.to_string()))
    });
    if let Some((before, inside)) = quoted {
        out.push(Guess { title: given(&inside), artist: if words(&before).is_empty() { artist.clone() } else { before } });
    }
    let plainly = Guess { title: whole, artist };
    // A real name with a dash in it comes with an album.
    let first = out.is_empty() || !s.album.trim().is_empty();
    out.insert(if first { 0 } else { out.len() }, plainly);
    let mut seen = BTreeSet::new();
    out.retain(|g| !g.title.text.is_empty() && seen.insert((compact(&g.title.text), compact(&g.artist))));
    out
}

/// Somebody speaks, plays a game or shows something.
#[rustfmt::skip]
const TALK: [&str; 40] = [
    "podcast", "episode", "episodio", "capitulo", "tutorial", "gameplay", "trailer", "teaser", "walkthrough", "review", "unboxing", "noticias", "news",
    "audiobook", "audiolibro", "entrevista", "interview", "vlog", "stream", "asmr", "reaccion", "reaction", "documental", "documentary", "sermon",
    "lecture", "webinar", "curso", "course", "how to", "como hacer", "explained", "explicado", "playlist", "compilation", "recopilacion", "full album",
    "album completo", "let s play", "speedrun",
];
/// Whether it is worth asking at all. Nobody else has to know which films somebody watches.
pub fn like_a_song(s: &Song) -> bool {
    let (title, album) = (words(unfiled(&s.title)), !words(&s.album).is_empty());
    let long = if album { 3600.0 } else { 1200.0 };
    if title.is_empty() || s.seconds > 0.0 && !(30.0..=long).contains(&s.seconds) {
        return false;
    }
    let all = format!(" {} ", title.join(" "));
    let series = title.iter().any(|w| w.starts_with('s') && w.split_once('e').is_some_and(|(a, b)| a.len() > 1 && !b.is_empty() && a[1..].bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())));
    let talks = TALK.iter().any(|t| all.contains(&format!(" {t} ")) && all.trim() != *t);
    if series || talks {
        return false;
    }
    if album {
        return true;
    }
    let raw = unfiled(&s.title);
    let video = title.iter().any(|w| ["lyric", "lyrics", "letra", "remix", "feat", "ft", "karaoke", "visualizer", "videoclip"].contains(&w.as_str()))
        || ["official video", "official music video", "video oficial", "official audio", "audio oficial"].iter().any(|t| all.contains(t));
    let singer = s.artist.trim_end().ends_with("- Topic") || s.artist.trim_end().to_ascii_lowercase().ends_with("vevo");
    if video || singer {
        return true;
    }
    let p = parts(&name(raw).text).into_iter().map(|p| words(p).len()).collect::<Vec<_>>();
    let pair = p.len() == 2 && p.iter().all(|n| *n <= 7) && !raw.contains(['?', '#', '¿']);
    if s.web || s.film {
        return pair && !s.film;
    }
    // A program that plays music and little else.
    pair || !words(&s.artist).is_empty()
}

// Asking.

pub const HOST: &str = "https://lrclib.net";
fn encoded(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out += &format!("%{b:02X}"),
        }
    }
    out
}
/// The questions, one after the other until one is answered. Most songs need one.
pub fn questions(s: &Song) -> Vec<String> {
    // Longer names are no names.
    let short = |t: &str| t.chars().take(200).collect::<String>();
    let (all, mut out) = (guesses(s), vec![]);
    let Some(first) = all.first() else { return out };
    let whole = (1.0..=3600.0).contains(&s.seconds.round());
    if whole && !words(&first.artist).is_empty() {
        // One that comes with its album is written as in the shops; a video is not.
        let (t, a) = if s.album.trim().is_empty() { (format!("{}{}", first.title.text, first.title.more), first.artist.as_str()) } else { (s.title.trim().to_string(), s.artist.trim()) };
        out.push(format!("{HOST}/api/get?track_name={}&artist_name={}&duration={}", encoded(&short(&t)), encoded(&short(a)), s.seconds.round()));
    }
    for g in all.iter().filter(|g| !words(&g.artist).is_empty()).take(2) {
        out.push(format!("{HOST}/api/search?track_name={}&artist_name={}", encoded(&short(&g.title.text)), encoded(&short(&g.artist))));
    }
    if all.len() < 2 {
        let of = format!("{} {}", first.title.text, first.artist);
        out.push(format!("{HOST}/api/search?q={}", encoded(&short(of.trim()))));
    }
    out
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    track_name: Option<String>,
    artist_name: Option<String>,
    duration: Option<f64>,
    instrumental: Option<bool>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}
/// One of them, or a list. What is not understood is not there.
fn records(json: &[u8]) -> Vec<Record> {
    match serde_json::from_slice(json) {
        Ok(serde_json::Value::Array(all)) => all.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        Ok(v @ serde_json::Value::Object(_)) => serde_json::from_value(v).into_iter().collect(),
        _ => vec![],
    }
}

/// An answer that fits. The higher, the better.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub words: Words,
    rank: (u8, bool, i64, bool),
}
/// As far apart they are still the same recording.
const CLOSE: f64 = 3.0;

fn judge(s: &Song, all: &[Guess], r: &Record) -> Option<Found> {
    let theirs = name(r.track_name.as_deref()?);
    let by = singers(r.artist_name.as_deref()?);
    let named = |g: &&Guess| same(&g.title.text, &theirs.text) && singers(&g.artist).intersection(&by).next().is_some();
    // The title of a video that names both, without anything between them.
    let loose = |g: &&Guess| {
        let ours: BTreeSet<String> = words(&g.title.text).into_iter().collect();
        let (t, a): (BTreeSet<_>, BTreeSet<_>) = (words(&theirs.text).into_iter().collect(), words(r.artist_name.as_deref().unwrap_or("")).into_iter().collect());
        !a.is_empty() && t.difference(&a).next().is_some() && ours == t.union(&a).cloned().collect()
    };
    let g = all.iter().find(named).or_else(|| all.iter().find(loose))?;
    let numbered = |n: &Name| n.aside.iter().filter(|a| a.chars().any(char::is_numeric)).cloned().collect::<Vec<_>>();
    if numbered(&g.title) != numbered(&theirs) {
        return None;
    }
    let theirs_long = r.duration.unwrap_or(0.0);
    let off = if s.seconds > 0.0 && theirs_long > 0.0 { (s.seconds - theirs_long).abs() } else { f64::INFINITY };
    if off.is_finite() && !(0.4..=2.5).contains(&(s.seconds / theirs_long)) {
        return None;
    }
    let alike = g.title.versions == theirs.versions && (g.title.aside == theirs.aside || off <= 1.5);
    // Of two that last the same, the one that is also called the same.
    let near = -off.min(1e6).round() as i64;
    let same_aside = g.title.aside == theirs.aside;
    let good = |s: &Option<String>| s.as_ref().filter(|s| !s.trim().is_empty()).cloned();
    let lines = good(&r.synced_lyrics).and_then(|t| timed(&t));
    if let Some(lines) = &lines {
        let within = lines.last().is_some_and(|l| l.at <= s.seconds + 5.0);
        if alike && off <= CLOSE && within {
            return Some(Found { words: Words::Timed(lines.clone()), rank: (3, true, near, same_aside) });
        }
    }
    let written = good(&r.plain_lyrics).and_then(|t| untimed(&t));
    if let Some(p) = written.or_else(|| lines.and_then(|l| untimed(&l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")))) {
        return Some(Found { words: Words::Plain(p), rank: (1, alike, near, same_aside) });
    }
    (r.instrumental == Some(true) && alike).then_some(Found { words: Words::Instrumental, rank: (if off <= CLOSE { 2 } else { 0 }, true, near, same_aside) })
}
/// The best answer about this song in what the server says.
pub fn answer(s: &Song, json: &[u8]) -> Option<Found> {
    let all = guesses(s);
    records(json).iter().filter_map(|r| judge(s, &all, r)).max_by_key(|f| f.rank)
}
impl Found {
    /// Nothing better is to be expected of another question.
    pub fn settles(&self) -> bool {
        self.rank.0 >= 2
    }
    pub fn better(self, other: Option<Found>) -> Found {
        match other {
            Some(o) if o.rank > self.rank => o,
            _ => self,
        }
    }
}

/// How many seconds to wait after so many vain tries, or as long as the server wishes. `luck` from 0 to 1 keeps those
/// who failed together from coming back together.
pub fn wait(tries: u32, wish: Option<u64>, luck: f64) -> f64 {
    let usual: [f64; 6] = [5.0, 15.0, 45.0, 120.0, 300.0, 600.0];
    let own = usual[(tries as usize).min(usual.len() - 1)];
    wish.map_or(own, |w| own.max(w.min(3600) as f64)) * (1.0 + 0.3 * luck.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    // All songs, singers and words here are invented.
    fn song(title: &str, artist: &str, seconds: f64) -> Song {
        Song { title: title.into(), artist: artist.into(), seconds, ..Default::default() }
    }
    const LRC: &str = "[00:10.00] La primera farola\n[00:20.00] La segunda\n[00:30.00] Y la última";
    fn record(title: &str, artist: &str, seconds: f64) -> serde_json::Value {
        serde_json::json!({"trackName": title, "artistName": artist, "duration": seconds, "instrumental": false, "plainLyrics": "La primera farola\nLa segunda", "syncedLyrics": LRC})
    }
    /// 2: with times, 1: without, 0: not this song.
    fn takes(s: &Song, title: &str, artist: &str, seconds: f64) -> u8 {
        match answer(s, record(title, artist, seconds).to_string().as_bytes()).map(|f| f.words) {
            Some(Words::Timed(_)) => 2,
            Some(Words::Plain(_)) => 1,
            _ => 0,
        }
    }

    #[test]
    fn lines_are_read_with_their_times() {
        let l = timed("[ar:Nadie]\n[00:12.50]<00:12.50>Uno <00:13.00> dos\n[01:00.00][00:20,00] Estribillo \n[00:25.000]\n[00:40.00] Tres\n").unwrap();
        let got: Vec<(f64, &str)> = l.iter().map(|l| (l.at, l.text.as_str())).collect();
        assert_eq!(got, [(12.5, "Uno dos"), (20.0, "Estribillo"), (25.0, ""), (40.0, "Tres"), (60.0, "Estribillo")]);
    }
    #[test]
    fn short_breaths_are_no_silence_and_a_translation_stays_with_its_line() {
        let l = timed("[00:01.00]a\n[00:02.00]\n[00:03.00]b\n[00:03.00]c < 3").unwrap();
        assert_eq!(l.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["a", "b\nc < 3"]);
    }
    #[test]
    fn an_offset_moves_all_of_them() {
        let l = timed("[offset:+500]\n[00:10.00]a\n[00:12.00]b").unwrap();
        assert_eq!((l[0].at, l[1].at), (9.5, 11.5));
    }
    #[test]
    fn what_has_no_times_is_not_taken_for_it() {
        for t in ["", "solo\ntexto", "[00:00.00]a\n[00:00.00]b", "[Coro]\nuno", "[00:10.00]uno", "[aa:bb]x\n[1]y"] {
            assert_eq!(timed(t), None, "{t}");
        }
    }
    #[test]
    fn the_line_that_is_sung() {
        let l = timed("[00:10.00]a\n[00:20.00]\n[00:30.00]b").unwrap();
        assert_eq!([0.0, 10.0, 19.9, 20.0, 30.0, 99.0].map(|t| line_at(&l, t)), [None, Some(0), Some(0), Some(1), Some(2), Some(2)]);
        assert_eq!([0.0, 11.0, 25.0, 31.0, 50.0].map(|t| sung(&l, t)), [None, Some(0), None, Some(2), None]);
        assert_eq!([0.0, 11.0, 25.0, 31.0, 50.0].map(|t| change_after(&l, t)), [Some(10.0), Some(20.0), Some(30.0), Some(42.0), None]);
    }
    #[test]
    fn titles_of_videos_are_tidied() {
        for t in [
            "Luz de Farol (Official Video)",
            "Luz de farol [Letra]",
            "Luz de Farol (Official Music Video) [4K]",
            "Luz de Farol (feat. Otra Persona)",
            "Luz de farol ft. Otra Persona (Video Oficial)",
            "Luz de Farol - Remastered 2011",
            "Luz de Farol Official Video",
            "Luz de farol | Lyric Video",
            "Luz de Farol (Lyrics)",
        ] {
            assert_eq!(name(t), Name { text: name(t).text, ..Default::default() }, "{t}");
            assert_eq!(compact(&name(t).text), "luzdefarol", "{t}");
        }
        assert_eq!(name("Luz de Farol (Live at Ningún Sitio)").versions, ["live"].into());
        assert_eq!(name("Luz de Farol - En vivo").versions, ["live"].into());
        assert_eq!(name("Luz de Farol - Alguien Remix").versions, ["remix"].into());
        assert_eq!(name("(Lo que queda)").text.trim(), "Lo que queda");
        assert_eq!(name("Audio").text, "Audio", "something is always left");
    }
    #[test]
    fn the_same_song_is_known_however_it_is_called() {
        for (t, a) in [
            ("Luz de Farol", "Nara Velo"),
            ("Luz de Farol", "Nara Velo, Otra Persona"),
            ("Nara Velo - Luz de Farol (Official Video)", "NaraVeloVEVO"),
            ("Nara Velo - Luz de Farol [Letra]", "Letras y Más"),
            ("Luz de Farol - Nara Velo", "Un canal"),
            ("Luz de Farol", "Nara Velo - Topic"),
            ("LUZ DE FAROL (Video Oficial)", "NaraVeloVEVO"),
            ("Nara Velo \"Luz de Farol\" Official MV", "Un sello"),
            ("Nara Velo Luz de Farol (Letra)", "Letras y Más"),
            ("Nara Velo & Otra Persona - Luz de Farol", "Un canal"),
            ("Luz de Fárol", "Nára Velo"),
            ("03 - Nara Velo - Luz de Farol.mp3", ""),
        ] {
            assert_eq!(takes(&song(t, a, 201.0), "Luz de Farol", "Nara Velo", 200.0), 2, "{t} / {a}");
        }
    }
    #[test]
    fn another_song_is_never_taken() {
        let s = song("Luz de Farol", "Nara Velo", 200.0);
        assert_eq!(takes(&s, "Luz de Luna", "Nara Velo", 200.0), 0);
        assert_eq!(takes(&s, "Luz de Farol", "Otra Persona", 200.0), 0);
        assert_eq!(takes(&song("Noches 1", "Nara Velo", 200.0), "Noches 2", "Nara Velo", 200.0), 0);
        assert_eq!(takes(&song("Noches (Parte 1)", "Nara Velo", 200.0), "Noches (Parte 2)", "Nara Velo", 200.0), 0);
        assert_eq!(takes(&song("Cómo arreglar un farol", "Bricolaje fácil", 200.0), "Farol", "Nara Velo", 200.0), 0);
        assert_eq!(takes(&song("Luz de Farol", "", 200.0), "Luz de Farol", "Nara Velo", 200.0), 0, "nobody knows whose it is");
        assert_eq!(takes(&song("Nara Velo - Todo el concierto", "Un canal", 1100.0), "Todo el concierto", "Nara Velo", 200.0), 0);
        assert_eq!(answer(&s, b"<html>"), None);
        assert_eq!(answer(&s, br#"{"message":"x","name":"TrackNotFound","statusCode":404}"#), None);
        assert_eq!(answer(&s, br#"[1, null, {"trackName": 3}]"#), None);
    }
    #[test]
    fn times_only_count_for_the_same_recording() {
        let s = song("Nara Velo - Luz de Farol (Official Video)", "x", 240.0);
        assert_eq!(takes(&s, "Luz de Farol", "Nara Velo", 200.0), 1, "the video is longer");
        assert_eq!(takes(&song("Luz de Farol (Live)", "Nara Velo", 200.0), "Luz de Farol", "Nara Velo", 200.0), 1);
        assert_eq!(takes(&song("Luz de Farol", "Nara Velo", 200.0), "Luz de Farol - Acoustic", "Nara Velo", 200.0), 1);
        assert_eq!(takes(&song("Luz de Farol (En vivo)", "Nara Velo", 200.0), "Luz de Farol (Live at X)", "Nara Velo", 201.0), 2);
        assert_eq!(takes(&song("Luz de Farol", "Nara Velo", 0.0), "Luz de Farol", "Nara Velo", 200.0), 1, "nobody knows how long it is");
        // Times that go on after the end belong to something else.
        assert_eq!(takes(&song("Luz", "Nara Velo", 20.0), "Luz", "Nara Velo", 20.0), 1);
    }
    #[test]
    fn the_best_of_many_is_taken() {
        let s = song("Luz de Farol", "Nara Velo", 200.0);
        let mut plain = record("Luz de Farol", "Nara Velo", 200.0);
        plain["syncedLyrics"] = serde_json::Value::Null;
        let all = serde_json::json!([record("Luz de Farol", "Nara Velo", 260.0), plain, record("Luz de Farol", "Nara Velo", 202.0)]);
        let f = answer(&s, all.to_string().as_bytes()).unwrap();
        assert!(f.settles() && matches!(f.words, Words::Timed(_)));
        let mut none = record("Luz de Farol", "Nara Velo", 200.0);
        (none["syncedLyrics"], none["plainLyrics"], none["instrumental"]) = (serde_json::Value::Null, serde_json::Value::Null, true.into());
        assert_eq!(answer(&s, none.to_string().as_bytes()).map(|f| f.words), Some(Words::Instrumental));
    }
    #[test]
    fn what_a_song_is_also_called_tells_it_from_another_upload() {
        let s = song("Nara Velo - Luz de Farol (La Noche Larga) (Official Video)", "NaraVeloVEVO", 211.0);
        let q = questions(&s);
        assert!(q[0].contains("track_name=Luz%20de%20Farol%20%28La%20Noche%20Larga%29&"), "{q:?}");
        assert!(q[1].contains("/search?track_name=Luz%20de%20Farol&"), "{q:?}");
        let mut right = record("Luz de Farol (La noche larga)", "Nara Velo", 210.6);
        right["syncedLyrics"] = "[00:15.00] La primera farola\n[00:25.00] La segunda".into();
        for all in [[right.clone(), record("Luz de Farol", "Nara Velo", 210.9)], [record("Luz de Farol", "Nara Velo", 210.9), right]] {
            let Some(Words::Timed(l)) = answer(&s, serde_json::json!(all).to_string().as_bytes()).map(|f| f.words) else { panic!() };
            assert_eq!(l[0].at, 15.0);
        }
    }
    #[test]
    fn few_questions_are_asked_and_they_say_no_more_than_they_must() {
        let mut s = song("Luz & Sombra", "Nara", 200.4);
        s.album = "Un disco".into();
        let q = questions(&s);
        assert_eq!(q[0], "https://lrclib.net/api/get?track_name=Luz%20%26%20Sombra&artist_name=Nara&duration=200");
        assert!(q.len() <= 4 && q.iter().all(|q| !q.contains("disco") && q.is_ascii()));
        let q = questions(&song("Nara Velo - Luz de Farol (Official Video)", "Un canal", 200.0));
        assert!(q[0].contains("track_name=Luz%20de%20Farol&artist_name=Nara%20Velo&"), "{q:?}");
        assert!(q.len() <= 4);
        assert!(questions(&song("Luz", "Nara", 0.0)).iter().all(|q| q.contains("/search?")));
        assert!(questions(&song("", "", 200.0)).is_empty() && questions(&song("♪", "x", 200.0)).is_empty());
    }
    #[test]
    fn only_songs_are_asked_about() {
        let web = |t: &str, a: &str, s: f64| like_a_song(&Song { web: true, ..song(t, a, s) });
        for (t, a) in [
            ("Nara Velo - Luz de Farol", "Un canal"),
            ("Luz de Farol", "NaraVeloVEVO"),
            ("Luz de Farol", "Nara Velo - Topic"),
            ("Luz de Farol (Official Video)", "Nara Velo"),
            ("Luz de Farol letra", "x"),
        ] {
            assert!(web(t, a, 200.0), "{t}");
        }
        for (t, a) in [
            ("Cómo arreglar un farol", "Bricolaje"),
            ("Mi viaje a la costa", "Ana"),
            ("Podcast - Episodio 12", "Ana"),
            ("La serie S01E02", ""),
            ("Farol - Tutorial completo", "Ana"),
            ("¿Qué es la luz? - Ciencia", "Ana"),
        ] {
            assert!(!web(t, a, 200.0), "{t}");
        }
        assert!(!web("Nara Velo - Luz de Farol", "x", 7200.0) && !web("Nara Velo - Luz de Farol", "x", 8.0));
        assert!(like_a_song(&song("Luz de Farol", "Nara Velo", 200.0)), "a player of music");
        assert!(!like_a_song(&Song { film: true, ..song("Una película", "", 1000.0) }));
        assert!(like_a_song(&Song { web: true, album: "Un disco".into(), ..song("Luz de Farol", "Nara Velo", 1500.0) }));
    }
    #[test]
    fn it_waits_longer_and_longer_and_as_long_as_it_is_told() {
        assert_eq!([0, 1, 5, 99].map(|n| wait(n, None, 0.0)), [5.0, 15.0, 600.0, 600.0]);
        assert_eq!(wait(0, Some(60), 0.0), 60.0);
        assert_eq!(wait(1, None, 1.0), 19.5);
    }
    #[test]
    fn odd_titles_do_no_harm() {
        for t in ["(", ")", "((((", "-", " - ", "a - ", "\"", "「」", "[]", "feat. x", "🎵", "ß", ".mp3", "1.mp3", "a feat. ", "İ feat. x", "|", "()()"] {
            let s = song(t, t, 200.0);
            let _ = (like_a_song(&s), questions(&s), answer(&s, record(t, t, 200.0).to_string().as_bytes()));
        }
    }
}
