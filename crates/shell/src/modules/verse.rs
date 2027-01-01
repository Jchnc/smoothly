//! The line that is sung, on a small strip of glass of its own. It is only there while somebody sings, and nothing on it
//! can be clicked: the pointer goes through to whatever is below.
use super::{lyrics, Cx, Model};
use crate::ui::{Page, Roll};
use smoothly_compose::TextStyle;
use smoothly_core::lyrics::Line;
use smoothly_core::rect;

/// How high the strip is with one line, with two, and while nobody sings.
const ONE: f32 = 38.0;
pub const TWO: f32 = 58.0;
const REST: f32 = 24.0;
const REST_WIDE: f32 = 54.0;
/// The middle of the first line, seen from the upper edge.
const FIRST: f32 = 19.0;
/// From one line to the next.
const STEP: f32 = 21.0;
/// How high the picture of a line is.
const TALL: f32 = 26.0;
/// Between the words and the ends of the strip.
const PAD: f32 = 16.0;
const SIZE: f32 = 16.0;
const LEAST: f32 = 12.0;
/// As wide as it gets.
const WIDE: f32 = 680.0;
/// Where the first line of a song is among what scrolls, so that there is something before it.
const START: f32 = 100.0;
/// What scrolls is seen through a window that is larger than the strip ever gets: only the glass cuts it off.
const MARGIN: f32 = 60.0;
/// So many lines are there at once, and the silences on both sides of the one that counts.
const LINES: usize = 4;
const SILENCES: usize = 2;

/// Whether it is to be there at all, as far as the settings say.
pub fn wanted(m: &Model) -> bool {
    let l = &m.settings.lyrics;
    l.agreed && l.pinned && m.media.playing()
}

/// The strip for a screen where a unit is `k` pixels.
pub fn page<'a>(cx: Cx<'a>, k: f32) -> Option<Page<'a>> {
    let m = cx.m;
    if m.verse != Some(cx.screen) || !wanted(m) {
        return None;
    }
    let (lines, at, sung) = lyrics::standing(m)?;
    if at >= lines.len() {
        // It is all over, and what comes now is only music.
        return None;
    }
    let most = WIDE.min(cx.room - 48.0) - 2.0 * PAD;
    // Its middle stays on the same pixel however wide it is, or the words would tremble.
    let even = |w: f32| 2.0 * (w * k / 2.0).ceil() / k;
    // What the words are, how large, and how wide that is.
    let words = |i: usize| {
        let text = lines.get(i).map(|l| l.text.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let w = cx.wide(&text, SIZE, 600);
        let size = if w > most { (SIZE * most / w).max(LEAST) } else { SIZE };
        let w = if size < SIZE { cx.wide(&text, size, 600) } else { w };
        (text, size, even(w.min(most) + 2.0))
    };
    let next = (sung && m.settings.lyrics.next && lines.get(at + 1).is_some_and(|l| !l.text.is_empty())).then_some(at + 1);
    let (w, h) = match (sung, next) {
        (false, _) => (REST_WIDE, REST),
        (_, None) => (words(at).2 + 2.0 * PAD, ONE),
        (_, Some(n)) => (words(at).2.max(words(n).2 * Roll::NEXT) + 2.0 * PAD, TWO),
    };
    let w = even(w);
    let mut page = Page::new(w, h);
    let line_y = |i: usize| START + i as f32 * STEP;
    let silence_y = |i: usize| line_y(i) - STEP / 2.0;
    let text_color = cx.t().text;
    let style = move |size| TextStyle::new(size, 600, text_color).center();
    // Every line keeps its place among the parts, so that only the one that is new has to be painted.
    let first = before(lines, at, sung);
    for slot in 0..LINES {
        let i = first + (slot + LINES - first % LINES) % LINES;
        let (text, size, wide) = words(i);
        let at = rect((w - wide) / 2.0, line_y(i) - TALL / 2.0, wide, TALL);
        page.line(at, 2 * i + 1, (text.clone(), size.to_bits()), move |ui| ui.text(&text, ui.area(), style(size)));
    }
    for slot in 0..SILENCES {
        let i = at + (slot + SILENCES - at % SILENCES) % SILENCES;
        let wide = even(REST_WIDE);
        page.line(rect((w - wide) / 2.0, silence_y(i) - TALL / 2.0, wide, TALL), 2 * i, (), |ui| {
            let a = ui.area();
            for n in -1..=1 {
                ui.p.circle(a.cx() + n as f32 * 11.0, a.cy(), 2.5, ui.t.text);
            }
        });
    }
    let (now, to) = if sung { (2 * at + 1, line_y(at) - FIRST) } else { (2 * at, silence_y(at) - REST / 2.0) };
    // The same for the whole song.
    let window = rect(-WIDE, -MARGIN, 3.0 * WIDE, TWO + 2.0 * MARGIN);
    page.scroll = Some((window, START + lines.len() as f32 * STEP + window.h));
    page.roll = Some(Roll { song: lyrics::song(m), now: Some(now), to, hot: None, picks: 0, strip: Some(next.map(|n| 2 * n + 1)) });
    Some(page)
}

/// The first of the lines that are there: the one that has just been sung, which still has to fade. The one after `at`
/// has to be among them, too.
fn before(lines: &[Line], at: usize, sung: bool) -> usize {
    let last = at.saturating_sub(1);
    if sung {
        return last;
    }
    let silent = lines[..at].iter().rev().take_while(|l| l.text.is_empty()).count();
    last.saturating_sub(silent).max((at + 2).saturating_sub(LINES))
}
/// Whether that line of a strip stands for silence.
pub fn silent(line: usize) -> bool {
    line.is_multiple_of(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silences_in_a_row_are_one_and_belong_to_what_comes_next() {
        let lines: Vec<Line> = [(10.0, "one"), (14.0, ""), (16.0, ""), (20.0, "two"), (60.0, "three"), (64.0, "")].map(|(at, t)| Line { at, text: t.into() }).into();
        let at = |t| lyrics::stand(&lines, t);
        assert_eq!([at(0.0), at(11.0), at(15.0), at(17.0), at(21.0)], [(0, false), (0, true), (3, false), (3, false), (3, true)]);
        assert_eq!(at(40.0), (4, false), "a line is not held for ever");
        assert_eq!(at(65.0), (6, false), "and after the last one there is nothing");
    }
    #[test]
    fn what_was_sung_last_is_there_until_it_has_faded() {
        let lines: Vec<Line> = ["a", "b", "", "c", "", "", "", "d"].map(|t| Line { at: 0.0, text: t.into() }).into();
        assert_eq!([before(&lines, 0, true), before(&lines, 1, true), before(&lines, 3, true)], [0, 0, 2]);
        assert_eq!((before(&lines, 0, false), before(&lines, 3, false)), (0, 1), "b, before one silence");
        assert_eq!(before(&lines, 7, false), 5, "c is too far away");
    }
    #[test]
    fn only_the_line_and_the_next_one_are_to_be_seen() {
        let r = Roll { song: 1, now: Some(5), to: 0.0, hot: None, picks: 0, strip: Some(Some(7)) };
        assert_eq!([3, 5, 7, 9].map(|l| r.look(l, false).0 > 0.0), [false, true, true, false]);
        assert!(!r.breathes(Some(5)) && !r.breathes(None));
        assert!(Roll { now: Some(4), ..r }.breathes(Some(4)));
    }
}
