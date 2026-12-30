//! Which tab of a browser it is that plays something, going by what it is called.
use crate::search::plain;

/// How browsers mark a tab that can be heard, for those who cannot see its sign.
const HEARD: [&str; 8] = ["audio playing", "playing audio", "reproduciendo audio", "se esta reproduciendo audio", "reproduzindo audio", "lecture audio", "audiowiedergabe", "riproduzione audio"];

fn words(text: &str) -> Vec<String> {
    plain(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}
/// Whether all of these words stand there, one behind the other.
fn says(all: &[String], some: &[String]) -> bool {
    !some.is_empty() && all.windows(some.len()).any(|w| w == some)
}

/// How well what a tab is called fits what is playing. 0: not at all.
pub fn fits(tab: &str, title: &str, artist: &str) -> u32 {
    let all = words(tab);
    let song = 4 * says(&all, &words(title)) as u32;
    let heard = HEARD.iter().any(|h| says(&all, &words(h)));
    // Who plays it is written on many tabs, so that alone says little.
    song + 2 * heard as u32 + says(&all, &words(artist)) as u32
}
/// The one that fits best, the first of those that fit as well.
pub fn best<'a>(tabs: impl Iterator<Item = &'a str>, title: &str, artist: &str) -> Option<usize> {
    let all = tabs.enumerate().map(|(i, t)| (i, fits(t, title, artist)));
    all.filter(|t| t.1 > 1).reduce(|a, b| if b.1 > a.1 { b } else { a }).map(|t| t.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(tabs: &[&str], title: &str) -> Option<usize> {
        best(tabs.iter().copied(), title, "Nadie")
    }
    #[test]
    fn the_tab_with_the_song_is_found() {
        assert_eq!(of(&["Correo", "(3) Canción Lenta - YouTube", "Nadie"], "Cancion lenta"), Some(1));
        assert_eq!(of(&["Google", "Go - YouTube"], "Go"), Some(1), "whole words only");
    }
    #[test]
    fn one_that_can_be_heard_goes_before_one_that_only_speaks_of_it() {
        assert_eq!(of(&["Lenta - Buscar", "Lenta - YouTube - Audio playing"], "Lenta"), Some(1));
        assert_eq!(of(&["Correo", "Radio: Reproduciendo audio"], "Algo distinto"), Some(1));
    }
    #[test]
    fn none_is_better_than_a_wrong_one() {
        assert_eq!(of(&["Correo", "Nadie en directo"], "Lenta"), None);
        assert_eq!(of(&["Correo"], ""), None);
        assert_eq!(of(&["Correo"], "♪"), None);
    }
}
