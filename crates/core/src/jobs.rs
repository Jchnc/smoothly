//! What takes a while: how far it is, how long it still needs, and when it is worth showing. Programs tell the
//! taskbar how far they are, window by window; the agents say that they are at it, but not how far.
use crate::settings::{Tasks, Work};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum From {
    Window(isize),
    Agent(String),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Running,
    Paused,
    Failed,
    Done,
}
/// What a program has said to the taskbar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    /// So much of it, 0 to 1.
    Share(f32),
    /// It is at it, but cannot say how far.
    Busy,
    Running,
    Paused,
    Failed,
    /// There is nothing going on any more.
    Over,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub from: From,
    /// The app it belongs to.
    pub app: String,
    pub work: Work,
    pub title: String,
    /// Not there: nobody knows how far it is.
    pub share: Option<f32>,
    pub state: State,
    /// When it began, and for one that is over when it ended. Milliseconds.
    since: i64,
    ended: i64,
    /// Where it was when it could first be measured.
    first: Option<(i64, f32)>,
}
impl Job {
    /// Seconds it will still take, once there is something to go by.
    pub fn left(&self, now: i64) -> Option<i64> {
        let ((at, was), share) = (self.first?, self.share?);
        let (time, way) = ((now - at) as f32 / 1000.0, share - was);
        (self.state == State::Running && time >= 2.0 && way > 0.01).then(|| ((1.0 - share) * time / way).ceil() as i64)
    }
    fn busy(&self) -> bool {
        matches!(self.state, State::Running | State::Paused)
    }
}

/// How long one that is over is still there, in milliseconds. One that went wrong is there a little longer.
const DONE: i64 = 3000;
const FAILED: i64 = 8000;
/// One that ends with less than this was given up.
const ALL_BUT: f32 = 0.9;

#[derive(Clone, Debug, Default)]
pub struct Jobs {
    all: Vec<Job>,
}

/// What kind of work a program does, by the name of its file.
pub fn work_of(exe: &str) -> Work {
    let name = exe.rsplit('\\').next().unwrap_or(exe).to_lowercase();
    let name = name.trim_end_matches(".exe");
    const COPIES: [&str; 9] = ["explorer", "7zfm", "7zg", "winrar", "teracopy", "totalcmd64", "robocopy", "nanazip", "filezilla"];
    const BUILDS: [&str; 16] =
        ["devenv", "code", "cursor", "windowsterminal", "wezterm-gui", "alacritty", "conemu64", "powershell", "pwsh", "cmd", "idea64", "rider64", "clion64", "studio64", "unity", "unrealeditor"];
    if COPIES.contains(&name) {
        Work::Copies
    } else if BUILDS.contains(&name) {
        Work::Builds
    } else {
        Work::Downloads
    }
}

impl Jobs {
    fn find(&mut self, from: &From) -> Option<&mut Job> {
        self.all.iter_mut().find(|j| j.from == *from)
    }
    /// A program says something about what it is doing. `who` tells its app, the kind of work and a title.
    pub fn hear(&mut self, window: isize, said: Said, now: i64, who: impl FnOnce() -> (String, Work, String)) {
        let from = From::Window(window);
        if said == Said::Over {
            return self.over(&from, now, 0.0);
        }
        // One that was over has begun again.
        if self.find(&from).is_none_or(|j| !j.busy() && !matches!(said, Said::Failed | Said::Paused)) {
            self.all.retain(|j| j.from != from);
            let (app, work, title) = who();
            self.all.push(Job { from: from.clone(), app, work, title, share: None, state: State::Running, since: now, ended: 0, first: None });
        }
        let Some(j) = self.find(&from) else { return };
        match said {
            Said::Share(v) => {
                let v = v.clamp(0.0, 1.0);
                // The next file of several, or another download altogether.
                if j.first.is_none() || j.share.is_some_and(|s| v < s - 0.02) {
                    j.first = Some((now, v));
                }
                j.share = Some(v);
            }
            Said::Busy => (j.share, j.first, j.state) = (None, None, State::Running),
            Said::Running => j.state = State::Running,
            Said::Paused => j.state = State::Paused,
            Said::Failed => (j.state, j.ended) = (State::Failed, now),
            Said::Over => {}
        }
    }
    fn over(&mut self, from: &From, now: i64, least: f32) {
        let Some(j) = self.find(from) else { return };
        match j.state {
            State::Done => {}
            // What went wrong is told until it has been read.
            State::Failed => {}
            _ if j.share.is_none_or(|s| s >= least) => (j.state, j.ended) = (State::Done, now),
            _ => self.all.retain(|j| j.from != *from),
        }
    }
    /// Forget those whose window has gone. One that was all but done is done.
    pub fn windows(&mut self, there: impl Fn(isize) -> bool, now: i64) {
        let gone: Vec<From> = self.all.iter().filter(|j| j.busy() && matches!(j.from, From::Window(h) if !there(h))).map(|j| j.from.clone()).collect();
        gone.iter().for_each(|f| self.over(f, now, ALL_BUT));
    }
    /// The agents that are at work now, each with its title.
    pub fn agents(&mut self, app: &str, now: i64, all: &[(String, String)], failed: &[String]) {
        for (id, title) in all {
            let from = From::Agent(id.clone());
            if self.find(&from).is_none_or(|j| !j.busy()) {
                self.all.retain(|j| j.from != from);
                self.all.push(Job { from, app: app.into(), work: Work::Agents, title: title.clone(), share: None, state: State::Running, since: now, ended: 0, first: None });
            }
        }
        let gone: Vec<String> =
            self.all.iter().filter(|j| j.busy()).filter_map(|j| if let From::Agent(id) = &j.from { Some(id.clone()) } else { None }).filter(|id| !all.iter().any(|a| a.0 == *id)).collect();
        for id in gone {
            let bad = failed.contains(&id);
            if let Some(j) = self.find(&From::Agent(id)) {
                (j.state, j.ended) = (if bad { State::Failed } else { State::Done }, now);
            }
        }
    }
    /// Those that are to be seen now, the oldest first.
    pub fn seen(&self, s: &Tasks, now: i64) -> Vec<&Job> {
        let long = (s.after * 1000.0) as i64;
        let show = |j: &&Job| {
            s.on && s.shows.contains(&j.work)
                && match j.state {
                    State::Running | State::Paused => now - j.since >= long,
                    State::Done => s.done && j.ended - j.since >= long && now - j.ended < DONE,
                    State::Failed => now - j.ended < FAILED,
                }
        };
        self.all.iter().filter(show).collect()
    }
    /// How far an app is, with all that it does taken together.
    pub fn of_app(&self, s: &Tasks, app: &str, now: i64) -> Option<(Option<f32>, State)> {
        let all: Vec<&Job> = self.seen(s, now).into_iter().filter(|j| j.app == app).collect();
        let first = all.first()?;
        let state = all.iter().find(|j| j.state == State::Failed).or(all.iter().find(|j| j.state == State::Running)).unwrap_or(first).state;
        let shares: Vec<f32> = all.iter().filter_map(|j| if j.state == State::Done { Some(1.0) } else { j.share }).collect();
        Some(((!shares.is_empty()).then(|| shares.iter().sum::<f32>() / shares.len() as f32), state))
    }
    /// The one that stands for all of them: what went wrong first, then what can be measured.
    pub fn first<'a>(seen: &[&'a Job]) -> Option<&'a Job> {
        let by = |f: &dyn Fn(&Job) -> bool| seen.iter().copied().find(|j| f(j));
        by(&|j| j.state == State::Failed).or_else(|| by(&|j| j.busy() && j.share.is_some())).or_else(|| by(&Job::busy)).or(seen.last().copied())
    }
    /// Let go of what has had its time. Returns in how many milliseconds to look again.
    pub fn pass(&mut self, s: &Tasks, now: i64) -> Option<u64> {
        self.all.retain(|j| j.busy() || now - j.ended < FAILED);
        let long = (s.after * 1000.0) as i64;
        let next = |j: &Job| match j.state {
            State::Running | State::Paused if now - j.since < long => Some(long - (now - j.since)),
            // Its window may go without a word.
            State::Running if j.share.is_some() => Some(1000),
            State::Running | State::Paused => Some(2000),
            State::Done if now - j.ended < DONE => Some(DONE - (now - j.ended)),
            State::Failed => Some(FAILED - (now - j.ended)),
            State::Done => None,
        };
        self.all.iter().filter_map(next).min().map(|ms| ms.max(20) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn who() -> (String, Work, String) {
        ("web".into(), Work::Downloads, "Web".into())
    }
    fn said(j: &mut Jobs, at: i64, s: Said) {
        j.hear(7, s, at, who);
    }
    #[test]
    fn only_what_takes_a_while_is_shown_and_then_it_says_that_it_is_done() {
        let (mut j, s) = (Jobs::default(), Tasks::default());
        said(&mut j, 0, Said::Share(0.1));
        assert!(j.seen(&s, 4000).is_empty());
        assert_eq!(j.pass(&s, 4000), Some(1000));
        said(&mut j, 6000, Said::Share(0.4));
        assert_eq!(j.of_app(&s, "web", 6000), Some((Some(0.4), State::Running)));
        assert_eq!(j.seen(&s, 6000)[0].left(6000), Some(12));
        said(&mut j, 9000, Said::Over);
        assert_eq!(j.of_app(&s, "web", 9100), Some((Some(1.0), State::Done)));
        assert!(j.seen(&s, 12_500).is_empty());
        // One that was over before anybody had seen it is not mentioned.
        said(&mut j, 20_000, Said::Share(0.1));
        said(&mut j, 21_000, Said::Over);
        assert!(j.seen(&s, 21_000).is_empty());
    }
    #[test]
    fn one_that_is_given_up_says_nothing_and_one_that_fails_does() {
        let (mut j, s) = (Jobs::default(), Tasks::default());
        said(&mut j, 0, Said::Share(0.3));
        j.windows(|_| false, 9000);
        assert!(j.seen(&s, 9000).is_empty());
        said(&mut j, 10_000, Said::Share(0.95));
        j.windows(|_| false, 19_000);
        assert_eq!(j.seen(&s, 19_000)[0].state, State::Done);
        said(&mut j, 30_000, Said::Share(0.5));
        said(&mut j, 30_500, Said::Failed);
        said(&mut j, 30_600, Said::Over);
        assert_eq!(j.of_app(&s, "web", 31_000).map(|l| l.1), Some(State::Failed));
        j.pass(&s, 40_000);
        assert!(j.all.is_empty());
    }
    #[test]
    fn a_pause_keeps_how_far_it_was_and_the_next_file_starts_over() {
        let (mut j, s) = (Jobs::default(), Tasks { after: 0.0, ..Default::default() });
        said(&mut j, 0, Said::Share(0.6));
        said(&mut j, 100, Said::Paused);
        assert_eq!(j.of_app(&s, "web", 200), Some((Some(0.6), State::Paused)));
        said(&mut j, 5000, Said::Running);
        said(&mut j, 6000, Said::Share(0.1));
        said(&mut j, 9000, Said::Share(0.4));
        assert_eq!(j.seen(&s, 9000)[0].left(9000), Some(6));
    }
    #[test]
    fn agents_are_at_it_until_they_are_not() {
        let (mut j, s) = (Jobs::default(), Tasks { after: 0.0, ..Default::default() });
        let at = |id: &str| (id.to_string(), "Build".to_string());
        j.agents("t3", 0, &[at("a"), at("b")], &[]);
        assert_eq!(j.seen(&s, 10).len(), 2);
        assert_eq!(j.of_app(&s, "t3", 10), Some((None, State::Running)));
        j.agents("t3", 1000, &[at("b")], &["a".into()]);
        assert_eq!(Jobs::first(&j.seen(&s, 1000)).map(|j| j.state), Some(State::Failed));
        let some = Tasks { shows: vec![Work::Copies], ..s };
        assert!(j.seen(&some, 1000).is_empty());
    }
    #[test]
    fn programs_are_told_apart_by_what_they_are_for() {
        assert_eq!([r"C:\Windows\explorer.exe", r"C:\x\WindowsTerminal.exe", r"C:\x\chrome.exe"].map(work_of), [Work::Copies, Work::Builds, Work::Downloads]);
    }
}
