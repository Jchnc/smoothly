//! The look as numbers. One radius is chosen; every other one is what is left of it after the
//! padding in between, so nested corners always share a centre.
use smoothly_shapes::color::{rgb, Color};

/// Height of the bar, and what everything on it is made of.
pub const BAR: f32 = 48.0;
/// Between the edge of an island and its buttons.
pub const ISLAND_PAD: f32 = 6.0;
pub const BUTTON: f32 = 36.0;
/// Between the edge of a panel and its cards.
pub const PANEL_PAD: f32 = 10.0;
pub const PANEL: f32 = 348.0;
pub const START: f32 = 540.0;
/// Accents that can be told from each other and read on dark glass, in two rows.
pub const ACCENTS: [u32; 14] = [
    0xf87171, 0xfb923c, 0xfacc15, 0xa3e635, 0x34d399, 0x22d3ee, 0x38bdf8, //
    0x60a5fa, 0x818cf8, 0xc084fc, 0xe879f9, 0xf472b6, 0xfda4af, 0xf3f2ef,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    /// The one that is chosen: panels.
    pub panel: f32,
    /// Islands; half their height at most.
    pub island: f32,
    /// Buttons on an island.
    pub button: f32,
    /// App icons on those buttons.
    pub icon: f32,
    /// Cards, fields and rows in a panel.
    pub card: f32,
    /// What lies in a card.
    pub inner: f32,
    /// Things that are round unless all is square: play, switches.
    pub round: f32,
    /// The least there is, so nothing sharp sits in something soft.
    pub floor: f32,
}
impl Radii {
    pub fn new(chosen: f32) -> Self {
        let panel = chosen.clamp(0.0, 32.0);
        let floor = (panel / 4.0).min(4.0);
        let island = panel.min(BAR / 2.0);
        let button = (island - ISLAND_PAD).max(floor);
        let card = (panel - PANEL_PAD).max(floor);
        Radii { panel, floor, island, button, icon: (button - 7.0).max(floor), card, inner: (card - 6.0).max(floor), round: (button * 22.0 / 18.0).min(22.0) }
    }
    /// Never more than `r`, and less when the chosen one is small. For things with a size of their own.
    pub fn upto(&self, r: f32) -> f32 {
        r.min(self.panel / 2.0)
    }
    /// Half a circle of `r` in a round look. Otherwise the corner that buttons have, so a circle never sits among boxes.
    pub fn pill(&self, r: f32) -> f32 {
        r.min(self.button)
    }
    /// What lies `pad` within something with the corner `r`.
    pub fn within(&self, r: f32, pad: f32) -> f32 {
        (r - pad).max(self.floor.min(r))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub r: Radii,
    pub text: Color,
    /// Second to the text, still easy to read.
    pub dim: Color,
    /// Days of another month and the like.
    pub faint: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Wells that cards are.
    pub card: Color,
    pub card_line: Color,
    /// Buttons, and the empty part of bars.
    pub fill: Color,
    pub hover: Color,
    pub pressed: Color,
    /// A button whose panel is open, and the app in front.
    pub open: Color,
    pub rule: Color,
    pub glass: Color,
    pub solid: Color,
    /// What needs attention. Never close to the accent, which only says that something is on.
    pub warn: Color,
    pub on_warn: Color,
}

impl Theme {
    pub fn new(radius: f32, accent: Color, tint: f32) -> Self {
        // Nearly black, with a hint of what it is written on.
        let dark = |on: Color| on.mix(Color::BLACK, 0.89);
        let on_accent = if accent.contrast(dark(accent)) >= accent.contrast(Color::WHITE) { dark(accent) } else { Color::WHITE };
        let far = |c: Color| (c.r - accent.r).abs() + (c.g - accent.g).abs() + (c.b - accent.b).abs();
        // The first that cannot be taken for the accent.
        let warn = [0xff7a6b, 0xff5c7a].map(rgb).into_iter().find(|c| far(*c) > 0.45).unwrap_or(rgb(0xffc53d));
        let white = |a| Color::WHITE.alpha(a);
        Theme {
            r: Radii::new(radius),
            text: rgb(0xf3f2ef),
            dim: rgb(0xb3b8b8),
            faint: rgb(0x838a8a),
            accent,
            on_accent,
            card: Color::BLACK.alpha(0.24),
            card_line: white(0.05),
            fill: white(0.12),
            hover: white(0.10),
            pressed: white(0.16),
            open: white(0.16),
            rule: white(0.09),
            glass: rgb(0x121618).alpha(tint.clamp(0.3, 0.95)),
            solid: rgb(0x1b1f21),
            warn,
            on_warn: dark(warn),
        }
    }
}

/// Whether a value needs attention.
pub fn hot(percent: u32) -> bool {
    percent >= 85
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_radius_gives_all_others() {
        let r = Radii::new(24.0);
        assert_eq!((r.island, r.button, r.icon, r.card, r.inner, r.floor), (24.0, 18.0, 11.0, 14.0, 8.0, 4.0));
    }
    #[test]
    fn nested_corners_share_a_centre() {
        for n in 14..=32 {
            let r = Radii::new(n as f32);
            assert_eq!(r.panel - r.card, PANEL_PAD);
            assert_eq!(r.island - r.button, ISLAND_PAD);
        }
    }
    #[test]
    fn what_is_round_follows_the_chosen_radius_like_a_button() {
        let all = |n: f32| [14.0, 17.8].map(|r| Radii::new(n).pill(r));
        assert_eq!((all(24.0), all(12.0), all(0.0)), ([14.0, 17.8], [6.0, 6.0], [0.0, 0.0]));
        let r = Radii::new(12.0);
        assert_eq!((r.within(6.0, 4.0), r.within(18.0, 4.0), Radii::new(0.0).within(0.0, 4.0)), (3.0, 14.0, 0.0));
    }
    #[test]
    fn square_is_square_everywhere_and_nothing_is_negative() {
        let r = Radii::new(0.0);
        assert!([r.panel, r.island, r.button, r.icon, r.card, r.inner, r.round, r.floor].iter().all(|v| *v == 0.0));
        for n in 0..=40 {
            let r = Radii::new(n as f32);
            assert!(r.inner >= r.floor && r.card >= r.inner && r.icon >= r.floor && r.island <= BAR / 2.0);
        }
    }
    #[test]
    fn everything_written_can_be_read() {
        let t = Theme::new(24.0, rgb(ACCENTS[2]), 0.7);
        assert!(t.text.contrast(t.solid) > 12.0);
        assert!(t.dim.contrast(t.solid) > 7.0);
        assert!(t.faint.contrast(t.solid) > 4.0);
    }
    #[test]
    fn every_accent_can_be_seen_and_written_on() {
        for a in ACCENTS {
            let t = Theme::new(24.0, rgb(a), 0.7);
            assert!(t.accent.contrast(t.solid) > 5.0, "{a:x} on glass");
            assert!(t.on_accent.contrast(t.accent) > 6.0, "{a:x} written on");
            assert!(t.on_warn.contrast(t.warn) > 6.0 && t.warn.contrast(t.solid) > 5.0, "{a:x} with a warning");
        }
    }
    #[test]
    fn a_warning_is_told_from_the_accent() {
        for a in ACCENTS {
            let t = Theme::new(24.0, rgb(a), 0.7);
            let d = (t.warn.r - t.accent.r).abs() + (t.warn.g - t.accent.g).abs() + (t.warn.b - t.accent.b).abs();
            assert!(d > 0.3, "{a:x} {d}");
        }
    }
}
