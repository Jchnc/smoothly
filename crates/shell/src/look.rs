//! What the glass is coloured like.
use smoothly_compose::glass::Skin;
use smoothly_core::color::Color;
use smoothly_core::theme::Theme;

/// A little light from the top left lies on the tint, and the edge catches more of it.
pub fn skin(t: &Theme) -> Skin {
    let sheen = t.glass.mix(Color::WHITE, 0.07);
    let white = |a| Color::WHITE.alpha(a);
    Skin {
        tint: [(0.0, sheen.alpha(t.glass.a)), (0.38, t.glass), (1.0, t.glass)],
        rim: [(0.0, white(0.34)), (0.32, white(0.07)), (0.68, white(0.05)), (1.0, white(0.17))],
        solid: t.solid,
        saturation: 1.7,
    }
}
