//! What the icon of an app says about what has not been read in it.
use super::{Cx, Model};
use crate::act::Act;
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{key, Live, Page};
use smoothly_compose::live::{self, BADGE, BADGE_TEXT};
use smoothly_compose::Painter;
use smoothly_core::settings::Badge;
use smoothly_core::unread::{Told, Unread};
use smoothly_core::{rect, Rect};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Badges {
    pub unread: Unread,
    /// What Windows keeps for apps from the store, by the name they have there.
    pub kept: Vec<(String, Told)>,
    /// What there is now, for the apps that have something.
    pub now: HashMap<String, Told>,
    /// The app of each icon in the background, as far as it is known.
    pub tray: Vec<Option<String>>,
    /// The apps that have a number in the title of a window now.
    pub titled: HashSet<String>,
    /// The windows of programs in the background that were told of their button.
    pub greeted: HashSet<isize>,
    /// Whether an app is a browser: the numbers in its titles are those of websites.
    pub browsers: HashMap<String, bool>,
}

/// What is written there. Not there: nothing to say. Without words it is a dot.
pub fn says(m: &Model, app: &str) -> Option<String> {
    let told = m.badges.now.get(app).copied()?;
    match m.settings.notices.badge(app) {
        Badge::Off => None,
        Badge::Dot => Some(String::new()),
        Badge::Number => Some(told.words().unwrap_or_default()),
    }
}
/// The app of an icon in the background, if that app has no button on the bar that says the same.
pub fn hidden(m: &Model, icon: usize) -> Option<&str> {
    let app = m.badges.tray.get(icon)?.as_deref()?;
    (!m.apps.tasks.iter().any(|t| t.id == app)).then_some(app)
}
/// Whether something in the background has news that no button tells of.
pub fn behind(m: &Model) -> bool {
    (0..m.badges.tray.len()).filter_map(|i| hidden(m, i)).any(|app| says(m, app).is_some())
}

/// Put it at the corner of an icon whose middle is there. It is always there, also with nothing to say, so that it can come
/// and go.
pub fn put(cx: Cx, page: &mut Page, of: &str, (x, y): (f32, f32), says: Option<String>) {
    let wide = says.as_ref().map_or(0.0, |s| wide(cx, s));
    page.live.push((corner(x, y), Live::Badge { of: key(&of), says, wide }));
}
/// The place for it at an icon whose middle is there.
pub fn corner(x: f32, y: f32) -> Rect {
    rect(x + 19.0 - BADGE.0, y - 18.0, BADGE.0, BADGE.1)
}
/// Draw an icon whose middle is there, and leave out what the sign at its corner needs.
pub fn beside(p: &mut Painter, (x, y): (f32, f32), says: Option<(&str, f32)>, draw: impl FnOnce(&mut Painter)) {
    let Some((words, wide)) = says else { return draw(p) };
    let at = corner(x, y);
    let hole = live::badge_edge(live::badge(words, wide)).offset(at.x, at.y);
    p.round_hole(rect(x - 20.0, y - 20.0, 40.0, 40.0), hole, hole.h / 2.0, draw);
}
/// How much room its words take.
pub fn wide(cx: Cx, words: &str) -> f32 {
    if words.is_empty() {
        0.0
    } else {
        cx.fonts.measure(words, BADGE_TEXT, 700, None).0
    }
}

/// The entry in the menu of an app.
pub fn entry(m: &Model, app: &str) -> (Icon, String, Act) {
    let now = match m.settings.notices.badge(app) {
        Badge::Number => t("Contador: número", "Badge: number"),
        Badge::Dot => t("Contador: solo un punto", "Badge: just a dot"),
        Badge::Off => t("Contador: no", "Badge: off"),
    };
    (Icon::Bell, now.into(), Act::Badge(app.into()))
}
