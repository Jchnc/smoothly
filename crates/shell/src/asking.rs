//! Looks for the words of a song at LRCLIB, out of sight of the interface. One question after the other, never more than
//! needed, and nothing about who asks.
use crate::link::{Link, Msg};
use crate::modules::lyrics::{Ask, Said};
use smoothly_core::lyrics::{self as core, Words};
use smoothly_platform::{http, who};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;

/// Between two questions.
const PAUSE: Duration = Duration::from_millis(300);
/// More than twenty songs can have.
const MOST: u64 = 4 << 20;
/// The song that plays now. Nobody waits for the others any more.
static WANTED: AtomicU64 = AtomicU64::new(0);

/// Find the words of a song. `exes`: what is known to be behind its player.
pub fn look(link: &Link, mut ask: Ask, exes: Vec<String>) {
    WANTED.store(ask.id, SeqCst);
    link.job("lyrics", move |link| {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        ask.song.web = who::is_browser(&ask.app, &exes);
        if let Some(said) = find(&ask, || WANTED.load(SeqCst) == ask.id, |url| http::ask(url, &name(), MOST).ok()) {
            link.send(Msg::Lyrics(ask.id, ask.song.seconds, said));
        }
    });
}
/// The service wants to know which program asks, and where to find those who make it.
fn name() -> String {
    format!("{} v{} (https://github.com/Jchnc/smoothly)", smoothly_core::APP, env!("CARGO_PKG_VERSION"))
}
/// Not there: nobody waits for it any more.
fn find(ask: &Ask, wanted: impl Fn() -> bool, get: impl Fn(&str) -> Option<http::Answer>) -> Option<Said> {
    if !ask.forced && !core::like_a_song(&ask.song) {
        return Some(Said::NoSong);
    }
    let mut best = None;
    for (n, url) in core::questions(&ask.song).iter().enumerate() {
        if n > 0 {
            std::thread::sleep(PAUSE);
        }
        if !wanted() {
            return None;
        }
        let a = get(url);
        // A page to sign in to some network also says that all is well.
        let json = |a: &http::Answer| a.body.iter().find(|b| !b.is_ascii_whitespace()).is_some_and(|b| b"[{".contains(b));
        match a {
            Some(a) if a.status == 200 && json(&a) => {
                if let Some(f) = core::answer(&ask.song, &a.body) {
                    best = Some(f.better(best));
                }
            }
            Some(a) if matches!(a.status, 400 | 404 | 422) => {}
            a if best.is_none() => return Some(Said::Failed(a.and_then(|a| a.wait.or((a.status == 429).then_some(60))))),
            _ => break,
        }
        // Another try for some with times, but not a third one.
        if best.as_ref().is_some_and(|b| b.settles() || n > 0) {
            break;
        }
    }
    Some(Said::Found(best.map_or(Words::Unknown, |b| b.words)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use smoothly_core::lyrics::Song;
    use std::cell::RefCell;
    fn song(title: &str) -> Ask {
        let song = Song { title: title.into(), artist: "Nara Velo".into(), seconds: 200.0, ..Default::default() };
        Ask { id: 1, song, app: "a".into(), forced: false }
    }
    fn answer(status: u32, body: &str) -> Option<http::Answer> {
        Some(http::Answer { status, wait: None, body: body.into() })
    }
    const TIMED: &str = r#"[{"trackName":"Luz","artistName":"Nara Velo","duration":200,"plainLyrics":"uno\ndos","syncedLyrics":"[00:10.00]uno\n[00:20.00]dos"}]"#;
    const PLAIN: &str = r#"[{"trackName":"Luz","artistName":"Nara Velo","duration":200,"plainLyrics":"uno\ndos","syncedLyrics":null}]"#;
    /// What comes of these answers, and how many questions that took.
    fn play(a: &Ask, answers: &[Option<http::Answer>]) -> (Option<Said>, usize) {
        let left = RefCell::new(answers.iter().cloned());
        let n = RefCell::new(0);
        let said = find(
            a,
            || true,
            |_| {
                *n.borrow_mut() += 1;
                left.borrow_mut().next().unwrap_or(answer(404, "{}"))
            },
        );
        (said, n.into_inner())
    }
    #[test]
    fn it_asks_no_more_than_it_has_to() {
        assert!(matches!(play(&song("Luz"), &[answer(200, TIMED)]), (Some(Said::Found(Words::Timed(_))), 1)));
        assert!(matches!(play(&song("Luz"), &[answer(404, "{}"), answer(200, TIMED)]), (Some(Said::Found(Words::Timed(_))), 2)));
        assert!(matches!(play(&song("Luz"), &[answer(200, PLAIN), answer(200, PLAIN)]), (Some(Said::Found(Words::Plain(_))), 2)));
        let (none, n) = play(&song("Luz"), &[]);
        assert!(none == Some(Said::Found(Words::Unknown)) && n <= 4);
        assert_eq!(play(&song("Podcast - Episodio 3"), &[]), (Some(Said::NoSong), 0));
        assert_eq!(find(&song("Luz"), || false, |_| unreachable!()), None);
    }
    #[test]
    fn a_failure_is_not_the_same_as_no_words() {
        assert_eq!(play(&song("Luz"), &[None]).0, Some(Said::Failed(None)));
        assert_eq!(play(&song("Luz"), &[answer(200, "<html>sign in")]).0, Some(Said::Failed(None)));
        assert_eq!(play(&song("Luz"), &[answer(503, "")]).0, Some(Said::Failed(None)));
        assert_eq!(play(&song("Luz"), &[Some(http::Answer { status: 429, wait: Some(7), body: vec![] })]).0, Some(Said::Failed(Some(7))));
        assert!(matches!(play(&song("Luz"), &[answer(200, PLAIN), None]).0, Some(Said::Found(Words::Plain(_)))), "what is there is kept");
    }
    /// Asks the real service for the song in `SONG` (title|artist|album|seconds) and says how much came of it, not the words.
    #[test]
    #[ignore = "asks a real server"]
    fn a_real_song() {
        for one in std::env::var("SONG").unwrap_or_default().split(';') {
            let p: Vec<&str> = one.split('|').collect();
            let song = Song { title: p[0].into(), artist: p[1].into(), album: p[2].into(), seconds: p[3].parse().unwrap(), film: false, web: p.len() > 4 };
            let ask = Ask { id: 1, song, app: String::new(), forced: false };
            let n = std::cell::Cell::new(0);
            let at = std::time::Instant::now();
            let said = find(
                &ask,
                || true,
                |u| {
                    n.set(n.get() + 1);
                    http::ask(u, &name(), MOST).ok()
                },
            );
            let what = match said {
                Some(Said::Found(Words::Timed(l))) => format!("{} timed lines from {:.2}", l.len(), l[0].at),
                Some(Said::Found(Words::Plain(l))) => format!("{} plain lines", l.len()),
                other => format!("{other:?}"),
            };
            println!("{}: {what}, {} questions, {:?}", p[0], n.get(), at.elapsed());
            std::thread::sleep(PAUSE);
        }
    }
}
