//! Notifications: what one looks like, wherever it is shown, and which of them ask for attention now.
use super::Cx;
use crate::act::{Act, Panel};
use crate::icon::Icon;
use crate::lang::t;
use crate::ui::{Art, Page, Ui};
use smoothly_compose::{Bitmap, TextStyle};
use smoothly_core::color::rgb;
use smoothly_core::settings::Alerts;
use smoothly_core::{codes, rect, Rect};
use smoothly_platform::notify::Note;
use std::rc::Rc;

/// How wide the card above the pill is, and the space inside of it.
pub const CARD: f32 = 400.0;
const PAD: f32 = 8.0;
/// The card shows so many at once; the panel has them all.
const AT_ONCE: usize = 3;
/// Who tells that a film is finished: ourselves.
pub const FILM: &str = "smoothly:film";
/// The buttons below one that offers something to do.
const BUTTONS: f32 = 32.0;

#[derive(Clone)]
pub struct Item {
    pub note: Note,
    /// A code to sign in with, if that is what it brings.
    pub code: Option<String>,
    pub copied: bool,
}
impl Item {
    pub fn new(note: Note) -> Item {
        let code = codes::find(&format!("{}\n{}", note.title, note.body));
        Item { note, code, copied: false }
    }
    /// It tells of a film, which can be looked at or found in its folder.
    pub fn film(&self) -> bool {
        self.note.aumid == FILM
    }
}

/// One that asks for attention, and for how much longer, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toast {
    pub id: u32,
    pub left: i64,
}

#[derive(Default)]
pub struct Notes {
    /// The newest first.
    pub all: Vec<Item>,
    pub toasts: Vec<Toast>,
    /// The pointer rests on the pill, so what is there is shown in full.
    pub near: bool,
    pub seen: bool,
    /// Windows does not let us read them.
    pub denied: bool,
}

impl Notes {
    pub fn find(&self, id: u32) -> Option<&Item> {
        self.all.iter().find(|n| n.note.id == id)
    }
    /// Everything there is, and which of it is new. Returns whether any of it wants to be seen now.
    pub fn hear(&mut self, all: Vec<Note>, fresh: &[u32], quiet: bool, open: bool, millis: i64) -> bool {
        let old = std::mem::take(&mut self.all);
        self.all = all.into_iter().map(|n| old.iter().find(|o| o.note == n).cloned().unwrap_or_else(|| Item::new(n))).collect();
        self.all.sort_by_key(|n| std::cmp::Reverse(n.note.at));
        self.toasts.retain(|t| self.all.iter().any(|n| n.note.id == t.id));
        if !fresh.is_empty() {
            self.seen = open;
        }
        if quiet || open {
            return false;
        }
        for id in fresh.iter().filter(|f| self.all.iter().any(|n| n.note.id == **f)) {
            self.toasts.retain(|t| t.id != *id);
            // A code takes a moment to be used, and what to do with a film one to be decided.
            let more = self.find(*id).map_or(1, |n| if n.code.is_some() { 3 } else { 1 + n.film() as i64 });
            self.toasts.insert(0, Toast { id: *id, left: millis * more });
        }
        !fresh.is_empty()
    }
    /// Time goes by. Returns whether one has had its time.
    pub fn pass(&mut self, millis: i64) -> bool {
        let before = self.toasts.len();
        self.toasts.iter_mut().for_each(|t| t.left -= millis);
        self.toasts.retain(|t| t.left > 0);
        if self.toasts.is_empty() {
            self.near = false;
        }
        before != self.toasts.len()
    }
    pub fn drop(&mut self, id: u32) {
        self.all.retain(|n| n.note.id != id);
        self.toasts.retain(|t| t.id != id);
    }
    pub fn copied(&mut self, id: u32) {
        if let Some(n) = self.all.iter_mut().find(|n| n.note.id == id) {
            n.copied = true;
        }
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.left = 1600;
        }
    }
    pub fn newest(&self) -> Option<&Item> {
        self.find(self.toasts.first()?.id)
    }
}

/// `482 913`: easier to read and to type than six in a row.
pub fn spaced(code: &str) -> String {
    let n = code.chars().count();
    if n < 6 || !n.is_multiple_of(2) || !code.chars().all(|c| c.is_ascii_digit()) {
        return code.into();
    }
    let half = n / 2;
    code.chars().take(half).chain([' ']).chain(code.chars().skip(half)).collect()
}

/// Who it is from: a person with the app in the corner, or the app alone.
#[derive(Clone)]
pub struct Face {
    person: Option<(Rc<Bitmap>, bool)>,
    app: Art,
}
impl Face {
    pub fn of(cx: Cx, n: &Note) -> Face {
        let person = n.face.as_ref().and_then(|f| Some((cx.m.pictures.get(&format!("face:{}", f.path))?, f.round)));
        let app = if n.aumid == FILM { Art::Tile(Icon::Film, rgb(0x43474a)) } else { cx.m.pictures.art(&n.aumid) };
        Face { person, app }
    }
    pub fn key(&self) -> (usize, usize) {
        (self.person.as_ref().map_or(0, |p| Rc::as_ptr(&p.0) as usize), self.app.key())
    }
    pub fn draw(&self, ui: &Ui, a: Rect) {
        let r = ui.t.r;
        match &self.person {
            Some((p, round)) => {
                ui.p.image(p, a, if *round { r.pill(a.w / 2.0) } else { r.upto(11.0) }, 1.0);
                let s = (a.w * 0.47).round();
                let b = rect(a.right() + 6.0 - s, a.bottom() + 4.0 - s, s, s);
                ui.p.fill(b.inset(-2.0, -2.0), r.upto(6.0) + 2.0, rgb(0x1a1f21));
                ui.art(&self.app, b, r.upto(6.0));
            }
            None => ui.art(&self.app, a, r.upto(11.0)),
        }
    }
}

fn ago(at: i64, now: i64) -> String {
    match (now - at) / 60 {
        i64::MIN..=0 => t("ahora", "now").into(),
        m @ 1..=59 => format!("{m} min"),
        m @ 60..=1439 => format!("{} h", m / 60),
        m => t(format!("{} d", m / 1440), format!("{} d", m / 1440)),
    }
}

/// Where the words of a notification go, and how high it is with them.
struct Place {
    h: f32,
    body: f32,
    words: f32,
}
fn measure(cx: Cx, n: &Item, w: f32, card: bool) -> Place {
    let right = match (card, &n.code) {
        (true, Some(_)) => 40.0 + 84.0,
        (true, None) => 40.0,
        (false, _) => 10.0,
    };
    let left = if card { 61.0 } else { 57.0 };
    let words = w - left - right;
    let body = if n.code.is_some() {
        24.0
    } else if n.note.body.is_empty() {
        0.0
    } else {
        let one = cx.fonts.measure("X", 13.0, 400, None).1;
        cx.fonts.measure(&n.note.body, 13.0, 400, Some(words)).1.min(one * 2.0 + 0.5).ceil()
    };
    let below = if card && n.film() { BUTTONS + 10.0 } else { 0.0 };
    Place { h: (16.0 + 20.0 + body).max(if card { 60.0 } else { 54.0 }) + below, body, words }
}

/// One notification. In the card it has a cross at its end; in the list the cross takes the place of the time.
fn note<'a>(cx: Cx<'a>, page: &mut Page<'a>, at: (f32, f32), w: f32, n: &'a Item, card: bool) -> f32 {
    let place = measure(cx, n, w, card);
    let (body, words) = (place.body, place.words);
    let film = card && n.film();
    let whole = place.h;
    let h = if film { whole - BUTTONS - 10.0 } else { whole };
    let id = n.note.id;
    let face = Face::of(cx, &n.note);
    let over = matches!(cx.hot, Some(Act::Note(i) | Act::Dismiss(i)) if *i == id);
    let title = if n.note.title.is_empty() { n.note.app.clone() } else { n.note.title.clone() };
    let when = ago(n.note.at, cx.m.utc);
    let time = cx.wide(&when, 12.0, 400);
    let name = cx.wide(&title, 14.0, 600);
    let depends = (id, face.key(), over && !card, when.clone(), (title.clone(), &n.note.body), &n.code, n.copied, &n.note.source);
    let r = rect(at.0, at.1, w, whole);
    let draw = move |ui: &mut Ui| {
        let (a, th) = (ui.area(), ui.t);
        let radius = if card { (th.r.panel - PAD).max(th.r.floor) } else { th.r.card };
        let (x, size) = if card { (10.0, 38.0) } else { (6.0, 38.0) };
        let top = if card { (h - 20.0 - body) / 2.0 } else { 8.0 };
        face.draw(ui, rect(x, if card { (h - size) / 2.0 } else { 8.0 }, size, size));
        let left = x + size + 13.0;
        // The title gives way to where it is from only when there is room for both.
        let end = if card { words } else { words - time - 8.0 };
        let from = n.note.source.as_deref().unwrap_or("");
        let given = name.min(end);
        ui.text(&title, rect(left, top, given + 1.0, 19.0), TextStyle::new(14.0, 600, th.text));
        if !from.is_empty() && end - given > 60.0 {
            ui.text(from, rect(left + given + 8.0, top + 1.0, end - given - 8.0, 19.0), TextStyle::new(12.0, 400, th.dim));
        }
        match &n.code {
            Some(c) => ui.text(&spaced(c), rect(left, top + 20.0, words, 25.0), TextStyle::new(20.0, 600, th.text)),
            None => ui.text(&n.note.body, rect(left, top + 20.0, words, body + 1.0), TextStyle::new(13.0, 400, th.text.alpha(0.78)).wrap()),
        }
        ui.zone(a, radius, Act::Note(id), &format!("{title}. {}", n.note.body));
        if film {
            let each = (w - 20.0 - 6.0) / 2.0;
            let q = th.r.within(radius, 10.0).max(th.r.inner).min(BUTTONS / 2.0);
            let all = [
                (t("Ver", "Watch"), Act::Note(id), th.accent, TextStyle::new(13.0, 600, th.on_accent)),
                (t("Mostrar en la carpeta", "Show in folder"), Act::Reveal(id), th.fill, TextStyle::new(13.0, 500, th.text)),
            ];
            for (i, (label, act, ground, style)) in all.into_iter().enumerate() {
                let b = rect(10.0 + i as f32 * (each + 6.0), h, each, BUTTONS);
                ui.p.fill(b, q, ground);
                ui.text(label, b, style.center());
                ui.zone(b, q, act, label);
            }
        }
        if let (true, Some(_)) = (card, &n.code) {
            let b = rect(w - 44.0 - 80.0, (h - 32.0) / 2.0, 80.0, 32.0);
            let q = th.r.pill(16.0).min(radius);
            ui.p.fill(b, q, th.accent);
            let label = if n.copied { t("Copiado", "Copied") } else { t("Copiar", "Copy") };
            ui.text(label, b, TextStyle::new(13.0, 600, th.on_accent).center());
            ui.zone(b, q, Act::Copy(id), label);
        }
        let cross = if card { rect(w - 37.0, (h - 30.0) / 2.0, 30.0, 30.0) } else { rect(w - 34.0, 4.0, 28.0, 28.0) };
        if card || over {
            ui.icon(Icon::Close, cross, 16.0, th.dim);
            ui.zone(cross, th.r.inner.max(th.r.upto(13.0)), Act::Dismiss(id), t("Descartar", "Dismiss"));
        } else {
            ui.text(&when, rect(w - 10.0 - time - 1.0, 9.0, time + 1.0, 18.0), TextStyle::new(12.0, 400, th.dim).right());
        }
    };
    if card {
        page.part(r, depends, draw);
    } else {
        page.scrolled(r, depends, draw);
    }
    whole
}

/// The card that grows out of the pill, or nothing when there is nothing to say in full.
pub fn card(cx: Cx) -> Option<Page> {
    let m = cx.m;
    let full = m.settings.notices.alerts == Alerts::Full || m.notes.near;
    if m.pill.covered || !full || cx.upright() && cx.still {
        return None;
    }
    let w = CARD - 2.0 * PAD;
    let mut page = Page::new(CARD, 0.0);
    let agent = super::pill::agent(m);
    let most = if agent.is_some() { 1 } else { AT_ONCE };
    let shown: Vec<&Item> = m.notes.toasts.iter().take(most).filter_map(|t| m.notes.find(t.id)).collect();
    if shown.is_empty() && agent.is_none() {
        return None;
    }
    let mut y = PAD;
    let more = m.notes.toasts.len() - shown.len();
    if more > 0 {
        page.part(rect(PAD, y, w, 30.0), more, move |ui| {
            let label = t(format!("Y {more} más"), format!("And {more} more"));
            ui.text(&label, ui.area(), TextStyle::new(13.0, 400, ui.t.dim).center());
            ui.zone(ui.area(), (ui.t.r.panel - PAD).max(ui.t.r.floor), Act::Toggle(Panel::Calendar), &label);
        });
        y += 30.0;
    }
    // The newest is nearest to the pill it comes from.
    for n in shown.into_iter().rev() {
        y += note(cx, &mut page, (PAD, y), w, n, true);
    }
    if let Some(a) = agent {
        let title = if a.title.is_empty() { a.project.clone() } else { a.title.clone() };
        let id = a.id.clone();
        let says = super::ai::wants(a.phase);
        page.part(rect(PAD, y, w, 60.0), (&a.id, title.clone(), says), move |ui| {
            let th = ui.t;
            let radius = (th.r.panel - PAD).max(th.r.floor);
            ui.art(&Art::Tile(Icon::Agent, rgb(0x3a4044)), rect(10.0, 11.0, 38.0, 38.0), th.r.upto(11.0));
            ui.text(says, rect(61.0, 11.0, w - 61.0 - 90.0, 19.0), TextStyle::new(14.0, 600, th.text));
            ui.text(&title, rect(61.0, 31.0, w - 61.0 - 90.0, 18.0), TextStyle::new(13.0, 400, th.text.alpha(0.78)));
            ui.zone(ui.area(), radius, Act::Agent(id.clone()), &title);
            let b = rect(w - 10.0 - 68.0, 14.0, 68.0, 32.0);
            ui.p.fill(b, th.r.pill(16.0).min(radius), th.accent);
            ui.text(t("Ver", "View"), b, TextStyle::new(13.0, 600, th.on_accent).center());
        });
        y += 60.0;
    }
    page.h = y + PAD;
    Some(page)
}

/// The list in the calendar's panel, from `y` on, no higher than `most`.
pub fn list<'a>(cx: Cx<'a>, page: &mut Page<'a>, y: f32, most: f32) -> f32 {
    let m = &cx.m.notes;
    let mut inner = 0.0;
    for n in &m.all {
        inner += note(cx, page, (10.0, y + inner), 328.0, n, false) + 2.0;
    }
    if inner == 0.0 {
        let says = if m.denied { t("Windows no deja leer las notificaciones.", "Windows does not let us read notifications.") } else { t("Todo al día.", "All caught up.") };
        page.part(rect(16.0, y, 316.0, 24.0), says, move |ui| ui.text(says, ui.area(), TextStyle::new(13.0, 400, ui.t.dim)));
        return y + 26.0;
    }
    let inner = inner - 2.0;
    let seen = inner.min(most);
    page.scroll = Some((rect(10.0, y, 328.0, seen), inner));
    y + seen
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(id: u32, title: &str, body: &str) -> Note {
        Note { id, app: "A".into(), aumid: "a".into(), title: title.into(), body: body.into(), at: id as i64, face: None, link: None, source: None, tray: None }
    }
    #[test]
    fn codes_are_told_in_two_halves() {
        assert_eq!(["482913", "1234", "12345678", "AB12CD", "1234567"].map(spaced), ["482 913", "1234", "1234 5678", "AB12CD", "1234567"]);
    }
    #[test]
    fn new_ones_ask_for_attention_unless_it_is_quiet() {
        let mut m = Notes::default();
        assert!(m.hear(vec![n(1, "a", ""), n(2, "b", "")], &[2], false, false, 5000));
        assert_eq!((m.all[0].note.id, m.toasts.as_slice()), (2, [Toast { id: 2, left: 5000 }].as_slice()));
        assert!(!m.hear(vec![n(2, "b", ""), n(3, "c", "")], &[3], true, false, 5000));
        assert_eq!((m.toasts.len(), m.seen), (1, false));
        assert!(!m.pass(4999) && m.pass(1) && m.toasts.is_empty());
    }
    #[test]
    fn what_is_gone_no_longer_asks() {
        let mut m = Notes::default();
        m.hear(vec![n(1, "a", "")], &[1], false, false, 5000);
        m.hear(vec![], &[], false, false, 5000);
        assert!(m.toasts.is_empty());
    }
}
