//! Where a song is, between what its player says about it. Some say it every second, some only when it begins, and some
//! say it late or in whole seconds. So a clock of our own goes on meanwhile, and only follows what is really news.

/// What a player says, with all times in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said {
    pub position: f64,
    /// When that was true, on the clock of the PC. Not there: it never said so.
    pub at: Option<f64>,
    pub playing: bool,
    /// How fast it plays; 1 is as usual.
    pub rate: f64,
    /// 0: nobody knows.
    pub length: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Follow {
    song: Option<u64>,
    said: Said,
    /// Where it was at `since`.
    at: f64,
    since: f64,
}

/// Less than this is no reason to jump.
const SLACK: f64 = 0.35;
/// Older than this is no longer about the same moment.
const OLD: f64 = 6.0 * 3600.0;

impl Follow {
    /// Where it is now by our own clock.
    pub fn at(&self, now: f64) -> f64 {
        let on = if self.said.playing { (now - self.since).max(0.0) * self.said.rate } else { 0.0 };
        let p = (self.at + on).max(0.0);
        if self.said.length > 0.0 {
            p.min(self.said.length)
        } else {
            p
        }
    }
    /// The player has said something, or was asked again. Returns where the song is.
    pub fn hear(&mut self, song: u64, mut said: Said, now: f64) -> f64 {
        said.rate = if said.rate.is_finite() && said.rate > 0.0 { said.rate.min(16.0) } else { 1.0 };
        said.position = if said.position.is_finite() { said.position.max(0.0) } else { 0.0 };
        let news = (said.position, said.at) != (self.said.position, self.said.at);
        let mine = self.at(now);
        let age = said.at.map_or(0.0, |at| (now - at).clamp(0.0, OLD));
        let theirs = said.position + if said.playing { age * said.rate } else { 0.0 };
        let at = match self.song {
            None => theirs,
            // The title is often there before the time: this is still that of the song before.
            Some(s) if s != song && !news => 0.0,
            Some(s) if s != song => theirs,
            _ if !news => mine,
            // Whole seconds are up to one too early.
            _ if said.position.fract() == 0.0 && (0.0..1.0).contains(&(mine - theirs)) && said.position > 0.0 => mine,
            _ if (mine - theirs).abs() < SLACK => mine + (theirs - mine) * 0.3,
            _ => theirs,
        };
        *self = Follow { song: Some(song), said, at, since: now };
        self.at = self.at(now);
        self.at
    }
    /// Somebody has put it there. The player says so a little later.
    pub fn put(&mut self, at: f64, now: f64) {
        (self.at, self.since) = (at.max(0.0), now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn said(position: f64, at: f64, playing: bool) -> Said {
        Said { position, at: Some(at), playing, rate: 1.0, length: 200.0 }
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 0.02, "{a} is not {b}");
    }
    #[test]
    fn it_goes_on_by_itself() {
        let mut f = Follow::default();
        near(f.hear(1, said(10.0, 95.0, true), 100.0), 15.0);
        near(f.at(103.0), 18.0);
        // The same words again are no news.
        near(f.hear(1, said(10.0, 95.0, true), 104.0), 19.0);
        near(f.at(1000.0), 200.0);
    }
    #[test]
    fn it_stands_still_during_a_pause_even_if_nobody_says_where() {
        let mut f = Follow::default();
        f.hear(1, said(0.0, 100.0, true), 100.0);
        near(f.hear(1, said(0.0, 100.0, false), 130.0), 30.0);
        near(f.at(190.0), 30.0);
        near(f.hear(1, said(0.0, 100.0, true), 190.0), 30.0);
        near(f.at(195.0), 35.0);
    }
    #[test]
    fn a_seek_is_followed_at_once_and_a_tremble_is_not() {
        let mut f = Follow::default();
        f.hear(1, said(10.5, 100.0, true), 100.0);
        near(f.hear(1, said(90.5, 105.0, true), 105.0), 90.5);
        near(f.hear(1, said(91.4, 106.0, true), 106.0), 91.47);
        f.put(20.0, 107.0);
        near(f.hear(1, said(91.4, 106.0, true), 107.5), 20.5);
    }
    #[test]
    fn whole_seconds_do_not_pull_it_back() {
        let mut f = Follow::default();
        f.hear(1, said(10.4, 100.0, true), 100.0);
        for i in 1..30 {
            let now = 100.0 + i as f64;
            near(f.hear(1, said((10.4 + i as f64).floor(), now, true), now), 10.4 + i as f64);
        }
    }
    #[test]
    fn a_new_song_does_not_begin_where_the_old_one_was() {
        let mut f = Follow::default();
        f.hear(1, said(180.0, 100.0, true), 100.0);
        near(f.hear(2, said(180.0, 100.0, true), 110.0), 0.0);
        near(f.hear(2, said(180.0, 100.0, true), 112.0), 2.0);
        near(f.hear(2, said(2.8, 113.0, true), 113.0), 2.94);
        near(f.hear(3, said(0.5, 120.0, true), 120.0), 0.5);
    }
    #[test]
    fn it_plays_as_fast_as_it_is_told() {
        let mut f = Follow::default();
        f.hear(1, Said { rate: 2.0, ..said(10.0, 100.0, true) }, 100.0);
        near(f.at(105.0), 20.0);
        near(f.hear(1, said(10.0, 100.0, true), 105.0), 20.0);
        near(f.at(106.0), 21.0);
        f.hear(1, Said { rate: f64::NAN, position: f64::NAN, at: None, playing: true, length: 0.0 }, 107.0);
        assert!(f.at(110.0).is_finite());
    }
}
