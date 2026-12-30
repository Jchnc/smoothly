//! Whose is it: which program is behind the name a player has in the media controls.
use crate::search::plain;

/// How a program belongs to a player, the surest last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tie {
    #[default]
    None,
    /// They are only called alike.
    Name,
    /// The player started it to do a part of its work, as those do that are made of web pages.
    Helper,
    /// Windows says that it is the player.
    Own,
}

fn file(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or_default()
}
/// Whether a player is this program. `id` is what Windows calls the program. The media controls use the same name, or the
/// file of the program where it has none.
pub fn is(app: &str, id: &str, exe: &str) -> bool {
    !app.is_empty() && [id, exe, file(exe)].iter().any(|n| n.eq_ignore_ascii_case(app))
}
/// Whether the name of a player speaks of this program, however the words in it are kept apart.
pub fn alike(app: &str, exe: &str) -> bool {
    let bare = |s: &str| plain(s).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let name = file(exe).rsplit_once('.').map_or(file(exe), |n| n.0);
    let name = bare(name);
    name.chars().count() > 2 && bare(app).contains(&name)
}

/// Something that can make a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice<'a> {
    pub exe: &'a str,
    pub tie: Tie,
    pub playing: bool,
}
/// Which one is that of the player: one that can be heard before one that is silent for a moment, and the surest of
/// those. If none has anything to do with it, the only program that makes any sound.
pub fn voice(all: &[Voice]) -> Option<usize> {
    let tied = (0..all.len()).filter(|i| all[*i].tie != Tie::None);
    // Of those that are as good, the first.
    let best = tied.rev().max_by_key(|i| (all[*i].playing, all[*i].tie));
    best.or_else(|| {
        let first = all.iter().position(|v| v.playing)?;
        all.iter().filter(|v| v.playing).all(|v| v.exe.eq_ignore_ascii_case(all[first].exe)).then_some(first)
    })
}

/// Whether starting a program again as it was, but without its arguments, is the same program: not if it only runs what
/// it is given, as Java and Python do, or shows a file.
pub fn stands_alone(args: &[String]) -> bool {
    args.iter().skip(1).all(|a| a.is_empty() || a.starts_with(['-', '/']))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_player_goes_by_what_windows_calls_it_or_by_its_file() {
        let tune = r"C:\Down loads\youtube-music-desktop-app.exe";
        assert!(is("electron.app.YouTube Music Desktop App", "Electron.App.YouTube Music Desktop App", tune));
        assert!(is("fast.exe", r"C:\Fast\Fast.exe", r"C:\Fast\Fast.exe"));
        assert!(is(r"C:\Fast\Fast.exe", "", r"c:\fast\fast.exe"));
        assert!(!is("", "", "") && !is("fast.exe", "x", r"C:\breakfast.exe"));
    }
    #[test]
    fn names_are_alike_whatever_stands_between_the_words() {
        let tune = r"C:\a\youtube-music-desktop-app.exe";
        assert!(alike("electron.app.YouTube Music Desktop App", tune));
        assert!(alike("com.github.th-ch.youtube-music", r"C:\YouTube Music.exe"));
        assert!(alike("Música", r"C:\musica.exe"));
        assert!(!alike("Spotify", tune) && !alike("abc", r"C:\ab.exe") && !alike("", tune) && !alike("x", ""));
    }
    #[test]
    fn the_one_that_is_heard_goes_first_and_then_the_surest() {
        let v = |exe, tie, playing| Voice { exe, tie, playing };
        assert_eq!(voice(&[v("a", Tie::Name, true), v("b", Tie::Own, true), v("c", Tie::Own, true)]), Some(1));
        assert_eq!(voice(&[v("a", Tie::Own, false), v("b", Tie::Helper, true)]), Some(1), "a helper plays for it");
        assert_eq!(voice(&[v("a", Tie::None, true), v("b", Tie::Own, false)]), Some(1), "silent for a moment");
        assert_eq!(voice(&[v("a", Tie::None, true), v("b", Tie::None, false)]), Some(0), "it is the only one");
        assert_eq!(voice(&[v("A", Tie::None, true), v("a", Tie::None, true)]), Some(0), "twice the same program");
        assert_eq!(voice(&[v("a", Tie::None, true), v("b", Tie::None, true)]), None, "two could be meant");
        assert_eq!(voice(&[v("a", Tie::None, false)]), None);
        assert_eq!(voice(&[]), None);
    }
    #[test]
    fn what_only_runs_something_else_is_not_started_without_it() {
        let a = |s: &[&str]| stands_alone(&s.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(a(&["a.exe"]) && a(&["a.exe", "--hidden", "/tray"]) && a(&[]));
        assert!(!a(&["javaw.exe", "-jar", "player.jar"]) && !a(&["vlc.exe", r"C:\song.mp3"]));
    }
}
