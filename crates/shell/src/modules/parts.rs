//! Pieces that several panels are made of: a row to choose, and a field to type into.
use super::Cx;
use crate::act::Act;
use crate::icon::Icon;
use crate::ui::{Live, Page, Ui};
use smoothly_compose::TextStyle;
use smoothly_core::color::Color;
use smoothly_core::edit::TextBox;
use smoothly_core::{rect, Rect};

/// What a row begins with.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Icon(Icon),
    /// A few letters.
    Word(String),
    /// How well a network is received, from 0 to 3.
    Signal(u8),
}
impl Mark {
    fn draw(&self, ui: &Ui, a: Rect, ink: Color) {
        match self {
            Mark::Icon(i) => ui.icon(*i, a, 18.0, ink),
            Mark::Word(w) => ui.text(w, a.inset(-8.0, 0.0), TextStyle::new(12.0, 600, ink).center()),
            Mark::Signal(n) => {
                ui.icon(Icon::Wifi, a, 18.0, if *n < 3 { ink.alpha(ink.a * 0.3) } else { ink });
                match n {
                    1 => ui.icon(Icon::WifiLow, a, 18.0, ink),
                    2 => ui.icon(Icon::WifiMiddle, a, 18.0, ink),
                    _ => {}
                }
            }
        }
    }
}
/// One of several that can be chosen.
pub struct Row {
    pub mark: Mark,
    pub name: String,
    /// Below the name. Can be empty.
    pub detail: String,
    /// It is the one.
    pub on: bool,
    /// Not there: it cannot be chosen now.
    pub act: Option<Act>,
    /// A small button at its end.
    pub aside: Option<(&'static str, Act)>,
}
impl Row {
    pub fn lay<'a>(self, cx: Cx<'a>, page: &mut Page<'a>, at: Rect, scrolls: bool) {
        let Row { mark, name, detail, on, act, aside } = self;
        let end = aside.as_ref().map_or(36.0, |a| cx.wide(a.0, 12.0, 500) + 28.0);
        let w = at.w - 41.0 - end;
        let words = if detail.is_empty() { rect(41.0, 0.0, w, at.h) } else { rect(41.0, 6.0, w, 17.0) };
        let t = cx.t();
        let ink = if on { t.on_accent } else { t.text };
        let over = on || act.as_ref().is_some_and(|a| cx.over(a));
        let style = TextStyle::new(13.0, 500, ink);
        let line = words.offset(at.x, at.y);
        let passes = if scrolls { cx.pass_scrolled(page, line, &name, style, over) } else { cx.pass(page, line, &name, style, over, None) };
        let key = (mark.clone(), name.clone(), detail.clone(), on, act.clone(), aside.as_ref().map(|a| a.0), passes);
        let draw = move |ui: &mut Ui| {
            let (a, th) = (ui.area(), ui.t);
            let second = if on { th.on_accent.alpha(0.78) } else { th.dim };
            if on {
                ui.p.fill(a, th.r.inner, th.accent);
            }
            mark.draw(ui, rect(8.0, 0.0, 20.0, a.h), ink);
            if !passes {
                ui.text(&name, words, style);
            }
            if !detail.is_empty() {
                ui.text(&detail, rect(41.0, 23.0, w, 15.0), TextStyle::new(12.0, 400, second));
            }
            match &act {
                Some(act) if !on => ui.zone(a, th.r.inner, act.clone(), &name),
                Some(act) => ui.quiet(a, act.clone(), &name),
                None => {}
            }
            match &aside {
                Some((label, act)) => {
                    let b = rect(a.w - end + 4.0, (a.h - 28.0) / 2.0, end - 12.0, 28.0);
                    let r = th.r.upto(9.0);
                    ui.p.fill(b, r, ink.alpha(0.14));
                    ui.text(label, b, TextStyle::new(12.0, 500, ink).center());
                    ui.zone(b, r, act.clone(), label);
                }
                None if on => ui.icon(Icon::Check, rect(a.w - 30.0, 0.0, 18.0, a.h), 18.0, ink),
                None => {}
            }
        };
        if scrolls {
            page.scrolled(at, key, draw);
        } else {
            page.part(at, key, draw);
        }
    }
}

/// How high a field is.
pub const FIELD: f32 = 46.0;
/// Where the words in it begin.
const TEXT_X: f32 = 43.0;
/// The same in one that is only as large as a row of a list.
const SMALL_X: f32 = 34.0;
/// A field to type into, with its caret.
pub struct Field<'f> {
    pub text: &'f TextBox,
    pub icon: Icon,
    /// What stands there while it is empty.
    pub hint: &'static str,
    pub name: &'static str,
    /// Nobody is to read it.
    pub secret: bool,
}
impl Field<'_> {
    /// `right`: so much of its end belongs to something else.
    pub fn lay<'a>(self, cx: Cx<'a>, page: &mut Page<'a>, a: Rect, right: f32) {
        self.sized(cx, page, a, right, TEXT_X, 15.0);
    }
    pub fn small<'a>(self, cx: Cx<'a>, page: &mut Page<'a>, a: Rect) {
        self.sized(cx, page, a, 0.0, SMALL_X, 13.0);
    }
    fn sized<'a>(self, cx: Cx<'a>, page: &mut Page<'a>, a: Rect, right: f32, left: f32, size: f32) {
        let (f, icon, hint, name, secret) = (self.text, self.icon, self.hint, self.name, self.secret);
        let seen = |s: String| if secret { "•".repeat(s.chars().count()) } else { s };
        let shown = seen(f.display_text());
        let (before, room) = (seen(f.before(f.display_caret())), a.w - left - 14.0 - right);
        let wide = |s: &str| if s.is_empty() { 0.0 } else { cx.fonts.measure(s, size, 400, None).0 };
        // Long texts move along, so that the caret stays in sight.
        let shift = (wide(&before) - room + 2.0).max(0.0);
        let (from, to) = f.selection();
        let chosen = (from != to && !f.composing()).then(|| (wide(&seen(f.before(from))), wide(&seen(f.before(to)))));
        page.part(a, (shown.clone(), from, to, f.display_caret(), icon, hint), move |ui| {
            let (a, th) = (ui.area(), ui.t);
            ui.p.fill(a, th.r.card, th.text.alpha(0.09));
            ui.p.stroke(a, th.r.card, 1.5, if size > 14.0 || !shown.is_empty() { th.accent } else { th.card_line });
            ui.icon(icon, rect(left - 29.0 * size / 15.0, 0.0, 18.0, a.h), size + 3.0, th.text);
            let words = rect(left, 0.0, room, a.h);
            if shown.is_empty() {
                // Room for the caret in front of it.
                ui.text(hint, rect(left + 4.0, 0.0, room, a.h), TextStyle::new(size, 400, th.dim));
            } else {
                ui.p.clip(words);
                if let Some((x0, x1)) = chosen {
                    ui.p.fill(rect(left + x0 - shift, 12.0, x1 - x0, a.h - 24.0), th.r.upto(3.0), th.accent.alpha(0.35));
                }
                ui.text(&shown, rect(left - shift, 0.0, 4000.0, a.h), TextStyle::new(size, 400, th.text));
                ui.p.unclip();
            }
            ui.quiet(a, Act::Field, name);
        });
        let x = (a.x + left + wide(&before) - shift).round();
        page.live.push((rect(x, a.cy() - 9.0, 1.5, 18.0), Live::Caret));
    }
}
