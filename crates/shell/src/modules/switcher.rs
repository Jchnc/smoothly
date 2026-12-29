//! Alt+Tab: the windows, the last used first.
use super::{apps, Cx};
use crate::ui::Page;
use smoothly_core::rect;

#[derive(Default)]
pub struct Switcher {
    pub windows: Vec<isize>,
    pub at: usize,
}
impl Switcher {
    pub fn open(&self) -> bool {
        !self.windows.is_empty()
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
        let mut s = Switcher { windows: vec![1, 2, 3], at: 0 };
        s.step(true);
        assert_eq!(s.at, 2);
        s.step(false);
        assert_eq!(s.at, 0);
    }
}
