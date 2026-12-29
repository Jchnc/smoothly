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
        Radii { panel, floor, island, button, icon: (button - 7.0).max(floor), card, inner: (card - 6.0).max(floor), round: panel.min(22.0) }
    }
    /// Never more than `r`, and less when the chosen one is small. For things with a size of their own.
    pub fn upto(&self, r: f32) -> f32 {
        r.min(self.panel / 2.0)
    }
    /// Half a circle of `r`, as long as the chosen radius allows it.
    pub fn pill(&self, r: f32) -> f32 {
        r.min(self.panel)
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
    /// Opaque light parts, such as the full side of a slider, and what is written on them.
    pub light: Color,
    pub on_light: Color,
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
    pub warn: Color,
}

impl Theme {
    pub fn new(radius: f32, accent: Color, tint: f32) -> Self {
        let dark = rgb(0x1c1700);
        let on_accent = if accent.contrast(dark) >= accent.contrast(Color::WHITE) { dark } else { Color::WHITE };
        let white = |a| Color::WHITE.alpha(a);
        Theme {
            r: Radii::new(radius),
            text: rgb(0xf3f2ef),
            dim: rgb(0xb3b8b8),
            faint: rgb(0x838a8a),
            accent,
            on_accent,
            light: rgb(0xf3f2ef),
            on_light: rgb(0x161818),
            card: Color::BLACK.alpha(0.24),
            card_line: white(0.05),
            fill: white(0.12),
            hover: white(0.10),
            pressed: white(0.16),
            open: white(0.16),
            rule: white(0.09),
            glass: rgb(0x121618).alpha(tint.clamp(0.3, 0.95)),
            solid: rgb(0x1b1f21),
            warn: accent,
        }
    }
}

/// Whether a value needs attention: the only reason besides being active to use the accent.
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
        let t = Theme::new(24.0, rgb(0xfacc15), 0.7);
        assert!(t.text.contrast(t.solid) > 12.0);
        assert!(t.dim.contrast(t.solid) > 7.0);
        assert!(t.faint.contrast(t.solid) > 4.0);
        assert!(t.on_accent.contrast(t.accent) > 7.0);
        assert!(t.on_light.contrast(t.light) > 12.0);
    }
}
