//! Alt+Tab: the windows, the last used first.
use super::{apps, Cx};
use crate::icon::Icon;
use crate::ui::Page;
use smoothly_compose::TextStyle;
use smoothly_core::{rect, search};

#[derive(Default)]
pub struct Switcher {
    /// Those that fit what was typed.
    pub windows: Vec<isize>,
    pub at: usize,
    all: Vec<isize>,
    pub typed: String,
}
impl Switcher {
    pub fn new(windows: Vec<isize>) -> Self {
        Switcher { all: windows.clone(), windows, at: 0, typed: String::new() }
    }
    /// A key: a number goes to that window, letters leave only the windows whose `words` they fit.
    /// Returns whether anything has changed.
    pub fn typed(&mut self, key: u16, words: impl Fn(isize) -> String) -> bool {
        const BACK: u16 = 8;
        let mut typed = self.typed.clone();
        match key {
            0x31..=0x39 | 0x61..=0x69 => {
                let n = (key & 0xf) as usize - 1;
                let there = n < self.windows.len();
                if there {
                    self.at = n;
                }
                return there;
            }
            BACK if !typed.is_empty() => drop(typed.pop()),
            0x41..=0x5a => typed.push((key as u8 + 32) as char),
            _ => return false,
        }
        let fit: Vec<isize> = self.all.iter().copied().filter(|h| typed.is_empty() || search::score_exact(&typed, &words(*h)).is_some()).collect();
        // A letter that fits nothing was a slip.
        if fit.is_empty() {
            return false;
        }
        let was = self.windows.get(self.at);
        self.at = was.and_then(|w| fit.iter().position(|f| f == w)).unwrap_or(0);
        (self.windows, self.typed) = (fit, typed);
        true
    }
    pub fn step(&mut self, back: bool) {
        let n = self.windows.len().max(1);
        self.at = (self.at + if back { n - 1 } else { 1 }) % n;
    }
}

/// How many columns and rows so many windows make on a screen so wide.
fn grid(n: usize, wide: f32) -> (usize, usize) {
    let most = (((wide * 0.8 - 12.0) / (apps::PREVIEW.0 + 8.0)) as usize).clamp(1, 7);
    // As even as they can be: three and two rather than four and one.
    let rows = n.div_ceil(most).max(1);
    (n.div_ceil(rows).max(1), rows)
}

pub fn page<'a>(cx: Cx<'a>, wide: f32, high: f32) -> Page<'a> {
    let s = &cx.m.switcher;
    let (w, h) = apps::PREVIEW;
    let (columns, rows) = grid(s.windows.len(), wide);
    // Rows that do not fit are scrolled through by the selection.
    let fit = (((high * 0.8 - 12.0) / (h + 8.0)) as usize).clamp(1, rows);
    let first = (s.at / columns).saturating_sub(fit - 1);
    let mut page = Page::new(20.0 + columns as f32 * w + (columns - 1) as f32 * 8.0, 20.0 + fit as f32 * h + (fit - 1) as f32 * 8.0);
    for (i, hwnd) in s.windows.iter().enumerate().skip(first * columns).take(fit * columns) {
        let (c, r) = (i % columns, i / columns - first);
        // The last row may have fewer. They stand in the middle.
        let missing = (columns * (i / columns + 1)).saturating_sub(s.windows.len()) as f32;
        apps::window_card(cx, &mut page, rect(10.0 + (c as f32 + missing / 2.0) * (w + 8.0), 10.0 + r as f32 * (h + 8.0), w, h), *hwnd, false, i == s.at);
    }
    if !s.typed.is_empty() {
        let (a, text) = (rect(16.0, page.h, page.w - 32.0, 26.0), s.typed.clone());
        page.part(a, &s.typed, move |ui| {
            ui.icon(Icon::Search, rect(0.0, 0.0, 16.0, 18.0), 16.0, ui.t.dim);
            ui.text(&text, rect(24.0, 0.0, ui.area().w - 24.0, 18.0), TextStyle::new(13.0, 500, ui.t.text));
        });
        page.h += 26.0;
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_fill_rows_that_fit_the_screen() {
        assert_eq!(grid(1, 2560.0), (1, 1));
        assert_eq!(grid(9, 2560.0), (5, 2));
        assert_eq!(grid(5, 1000.0), (3, 2));
        assert_eq!(grid(0, 1000.0), (1, 1));
    }
    #[test]
    fn the_selection_goes_round() {
        let mut s = Switcher::new(vec![1, 2, 3]);
        s.step(true);
        assert_eq!(s.at, 2);
        s.step(false);
        assert_eq!(s.at, 0);
    }
    #[test]
    fn numbers_jump_and_letters_filter() {
        let words = |h| ["Chrome smooth", "Discord general", "Chrome mail"][h as usize - 1].to_string();
        let mut s = Switcher::new(vec![1, 2, 3]);
        let key = |s: &mut Switcher, c: char| s.typed(c.to_ascii_uppercase() as u16, words);
        assert!(key(&mut s, '3') && s.at == 2);
        assert!(!key(&mut s, '4') && s.at == 2);
        assert!(key(&mut s, 'c') && key(&mut s, 'h'));
        assert_eq!((&s.windows[..], s.at), (&[1, 3][..], 1));
        // Nothing is called so, and what was typed before still holds.
        assert!(!key(&mut s, 'x'));
        assert_eq!(s.typed, "ch");
        assert!(s.typed(8, words) && s.typed(8, words) && !s.typed(8, words));
        assert_eq!((s.windows.len(), s.at), (3, 2));
    }
}
