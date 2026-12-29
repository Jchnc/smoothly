//! What is done on the screen itself: choosing a part of it or a window, taking a colour, measuring, looking closer.
//! While that lasts a still picture of every screen lies over it, so nothing moves away under the pointer.
use crate::lang::t;
use crate::win::{self, Button, Cursor, Ev};
use smoothly_compose::glass::fade;
use smoothly_compose::parts::glide;
use smoothly_compose::{Closer, Cut, Gfx, Layer, TextStyle};
use smoothly_core::color::{rgb, Color};
use smoothly_core::theme::Theme;
use smoothly_core::{rect, Rect};
use smoothly_motion::Motion;
use smoothly_platform::image::Pixels;
use smoothly_platform::screen::{self, Area};
use smoothly_platform::util::{hwnd, Monitor};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What a part of the screen is chosen for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Capture,
    Film,
    Text,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Area(Use),
    Window(Use),
    Color,
    Measure,
    Zoom,
}
/// What came of something the user did.
#[derive(Debug, PartialEq)]
pub enum Got {
    /// It goes on.
    Nothing,
    Over,
    /// This part of the desktop, and what was to be seen there.
    Area(Use, Area, Pixels),
    Color(u32),
    Size(i32, i32),
}

/// How dark everything is that is not chosen.
const SHADE: f32 = 0.46;
/// A click that trembles is no choice.
const LEAST: i32 = 5;
/// The glass that shows things larger, in units, and how much larger at first, at least and at most.
const LENS: (f32, f32) = (320.0, 200.0);
const POWER: (i32, i32, i32) = (4, 2, 12);
/// So many pixels around the pointer are shown on each side of it when a colour is taken, each this large.
const AROUND: i32 = 3;
const CELL: f32 = 16.0;
const FADE: Duration = Duration::from_millis(130);

/// Something small that lies above the picture and says something.
struct Note {
    layer: Layer,
    said: String,
    size: (f32, f32),
    shown: Cell<bool>,
}
impl Note {
    fn new(gfx: &Rc<Gfx>, root: &ContainerVisual) -> Result<Note> {
        let layer = gfx.layer()?;
        layer.visual.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Note { layer, said: String::new(), size: (0.0, 0.0), shown: Cell::new(false) })
    }
    fn say(&mut self, gfx: &Gfx, t: &Theme, k: f32, s: &str) -> Result<()> {
        if self.said == s {
            return Ok(());
        }
        const H: f32 = 32.0;
        // Numbers that change all the time do not change how wide it is.
        let widest: String = s.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
        let w = gfx.shared.measure(&widest, 13.0, 500, None).0.ceil() + 26.0;
        self.layer.paint(w, H, k, |p| {
            let (a, r) = (rect(0.0, 0.0, w, H), t.r.upto(H / 2.0));
            p.fill(a, r, t.solid.alpha(0.94));
            p.stroke(a, r, 1.0, Color::WHITE.alpha(0.14));
            p.text(s, a, TextStyle::new(13.0, 500, t.text).center());
        })?;
        (self.said, self.size) = (s.into(), (w * k, H * k));
        self.show(true)
    }
    fn show(&self, on: bool) -> Result<()> {
        if self.shown.replace(on) == on {
            return Ok(());
        }
        fade(&self.layer.visual, None, if on { 1.0 } else { 0.0 }, FADE, Duration::ZERO)
    }
    fn put(&self, x: f32, y: f32) -> Result<()> {
        glide(&self.layer.visual, x.round(), y.round(), None)
    }
}

/// The glass at the pointer. What is in it is part of the picture of the screen, enlarged.
struct Lens {
    root: ContainerVisual,
    closer: Closer,
    /// What lies on it, and what is written there now.
    front: Layer,
    says: u32,
    size: (f32, f32),
}
impl Lens {
    /// `size` is that of all of it and `hole` where the picture is, in units.
    fn new(gfx: &Rc<Gfx>, on: &ContainerVisual, picture: &Layer, k: f32, size: (f32, f32), (hole, radius): (Rect, f32), back: Option<(Color, f32)>) -> Result<Lens> {
        let root = gfx.compositor.CreateContainerVisual()?;
        let kids = root.Children()?;
        if let Some((col, r)) = back {
            let l = gfx.layer()?;
            l.paint(size.0, size.1, k, |p| p.fill(rect(0.0, 0.0, size.0, size.1), r, col))?;
            kids.InsertAtTop(&l.visual)?;
        }
        let closer = Closer::new(gfx, picture, (hole.w * k, hole.h * k), radius * k)?;
        glide(&closer.visual, hole.x * k, hole.y * k, None)?;
        kids.InsertAtTop(&closer.visual)?;
        let front = gfx.layer()?;
        kids.InsertAtTop(&front.visual)?;
        root.SetOpacity(0.0)?;
        on.Children()?.InsertAtTop(&root)?;
        Ok(Lens { root, closer, front, says: u32::MAX, size: (size.0 * k, size.1 * k) })
    }
    fn put(&self, x: f32, y: f32) -> Result<()> {
        self.root.SetOpacity(1.0)?;
        self.root.SetOffset(Vector3 { X: x.round(), Y: y.round(), Z: 0.0 })
    }
}

/// One screen of it.
struct Pane {
    m: Monitor,
    k: f32,
    show: isize,
    input: isize,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    /// What was there when it began.
    seen: Option<Pixels>,
    picture: Option<Layer>,
    cut: Cut,
    hint: Note,
    /// The size of what is chosen, or what is written beside the pointer.
    label: Note,
    lens: Option<Lens>,
}
impl Drop for Pane {
    fn drop(&mut self) {
        win::destroy(self.input);
        win::destroy(self.show);
    }
}
impl Pane {
    fn new(gfx: &Rc<Gfx>, size: f32, m: &Monitor, seen: Option<Pixels>, (line, glides): (Color, bool)) -> Result<Pane> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, size, m, seen, (line, glides), (show, input)).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, size: f32, m: &Monitor, seen: Option<Pixels>, (line, glides): (Color, bool), (show, input): (isize, isize)) -> Result<Pane> {
        let c = &gfx.compositor;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(show), true)? };
        let root = c.CreateContainerVisual()?;
        let (w, h, k) = (m.w as f32, m.h as f32, m.scale * size);
        root.SetSize(Vector2 { X: w, Y: h })?;
        target.SetRoot(&root)?;
        let kids = root.Children()?;
        let picture = match &seen {
            Some(p) => {
                let l = gfx.layer()?;
                l.still(p.w, p.h, &p.bgra)?;
                kids.InsertAtTop(&l.visual)?;
                Some(l)
            }
            None => None,
        };
        let cut = Cut::new(gfx, (w, h), (2.0 * k).round(), line, seen.is_some().then(|| Color::BLACK.alpha(SHADE)), glides)?;
        kids.InsertAtTop(&cut.visual)?;
        let (label, hint) = (Note::new(gfx, &root)?, Note::new(gfx, &root)?);
        Ok(Pane { m: m.clone(), k, show, input, _target: target, root, seen, picture, cut, hint, label, lens: None })
    }
    fn area(&self) -> Area {
        Area::new(self.m.x, self.m.y, self.m.w, self.m.h)
    }
}

/// Beside a point, or on the other side of it where there is no room.
fn beside(k: f32, m: &Monitor, x: f32, y: f32, (w, h): (f32, f32)) -> (f32, f32) {
    let gap = 18.0 * k;
    let one = |at: f32, long: f32, all: f32| if at + gap + long > all { (at - gap - long).max(0.0) } else { at + gap };
    (one(x, w, m.w as f32), one(y, h, m.h as f32))
}

/// Where the pointer is, what is chosen, whether it is being dragged, and how much larger things are.
type Now = ((i32, i32), Option<Area>, bool, i32);

pub struct Snip {
    pub aim: Aim,
    gfx: Rc<Gfx>,
    theme: Theme,
    motion: Motion,
    panes: Vec<Pane>,
    windows: Vec<Area>,
    at: (i32, i32),
    /// Where the button went down.
    from: Option<(i32, i32)>,
    chosen: Option<Area>,
    power: i32,
    /// What was shown last, so nothing is done twice.
    last: Option<Now>,
}

impl Snip {
    pub fn new(gfx: &Rc<Gfx>, theme: Theme, motion: Motion, size: f32, monitors: &[Monitor], aim: Aim, at: (i32, i32)) -> Result<Snip> {
        // All of them before anything of ours is on one.
        let seen = screen::grab_all(&monitors.iter().map(|m| Area::new(m.x, m.y, m.w, m.h)).collect::<Vec<_>>());
        let windows = if matches!(aim, Aim::Window(_)) { screen::windows() } else { vec![] };
        let line = if matches!(aim, Aim::Area(Use::Film) | Aim::Window(Use::Film)) { RED } else { theme.accent };
        let panes: Vec<Pane> = monitors.iter().zip(seen).map(|(m, s)| Pane::new(gfx, size, m, s, (line, matches!(aim, Aim::Window(_))))).collect::<Result<_>>()?;
        let mut s = Snip { aim, gfx: gfx.clone(), theme, motion, panes, windows, at, from: None, chosen: None, power: POWER.0, last: None };
        let words = match aim {
            Aim::Area(_) => t("Arrastra para elegir una zona. Esc cancela", "Drag to choose an area. Esc cancels"),
            Aim::Window(_) => t("Haz clic en una ventana. Esc cancela", "Click a window. Esc cancels"),
            Aim::Color => t("Clic para copiar el color. Esc cancela", "Click to copy the colour. Esc cancels"),
            Aim::Measure => t("Apunta o arrastra para medir, clic para copiar", "Point or drag to measure, click to copy"),
            Aim::Zoom => t("La rueda acerca y aleja. Clic para cerrar", "The wheel goes closer. Click to close"),
        };
        for p in &mut s.panes {
            p.hint.say(gfx, &s.theme, p.k, words)?;
            p.hint.put((p.m.w as f32 - p.hint.size.0) / 2.0, 28.0 * p.k)?;
        }
        s.follow()?;
        for p in &s.panes {
            win::place(p.input, p.m.x, p.m.y, p.m.w, p.m.h);
            win::region(p.input, (p.m.x, p.m.y), &[(p.m.x, p.m.y, p.m.x + p.m.w, p.m.y + p.m.h, 0)]);
            win::visible(p.show, true);
            win::visible(p.input, true);
        }
        s.raise();
        win::cursor(if aim == Aim::Zoom { Cursor::Arrow } else { Cursor::Cross });
        Ok(s)
    }
    /// Take the keyboard, so Esc ends it.
    pub fn focus(&self) {
        if let Some(p) = self.panes.get(self.pane().unwrap_or(0)) {
            win::focus(p.input);
        }
    }
    /// Above everything else, the bar too.
    pub fn raise(&self) {
        for p in &self.panes {
            win::raise(p.show);
            win::raise(p.input);
        }
    }
    pub fn ours(&self, h: isize) -> bool {
        self.panes.iter().any(|p| p.input == h || p.show == h)
    }
    /// It is over, and fades away until it is dropped.
    pub fn leave(&self) {
        win::capture(None);
        win::cursor(Cursor::Arrow);
        for p in &self.panes {
            win::visible(p.input, false);
            let _ = fade(&p.root, None, 0.0, FADE, Duration::ZERO);
        }
    }
    pub const LEAVES: u64 = FADE.as_millis() as u64 + 30;

    fn pane(&self) -> Option<usize> {
        // What was begun on a screen stays there.
        let (x, y) = self.from.unwrap_or(self.at);
        self.panes.iter().position(|p| p.area().has(x, y))
    }
    pub fn input(&mut self, e: &Ev) -> Got {
        let got = match *e {
            Ev::Move(_, x, y) => {
                self.at = (x, y);
                Got::Nothing
            }
            Ev::Press(h, Button::Left, x, y) => {
                (self.at, self.from) = ((x, y), Some((x, y)));
                win::capture(Some(h));
                self.panes.iter().for_each(|p| drop(p.hint.show(false)));
                Got::Nothing
            }
            Ev::Press(_, Button::Right, ..) => Got::Over,
            Ev::Release(_, Button::Left, x, y) if self.from.is_some() => {
                self.at = (x, y);
                let _ = self.follow();
                let got = self.done();
                self.from = None;
                win::capture(None);
                got
            }
            Ev::Wheel(_, w, x, y) if self.aim == Aim::Zoom => {
                self.at = (x, y);
                self.power = (self.power + w.delta.signum()).clamp(POWER.1, POWER.2);
                Got::Nothing
            }
            Ev::Lost => {
                self.from = None;
                Got::Nothing
            }
            Ev::Key(k) if VIRTUAL_KEY(k) == VK_ESCAPE => Got::Over,
            _ => return Got::Nothing,
        };
        if got == Got::Nothing && self.follow().is_err() {
            return Got::Over;
        }
        got
    }
    /// The button was let go.
    fn done(&self) -> Got {
        let picture = |a: &Area| {
            let p = self.panes.iter().find(|p| p.area().within(a).is_some())?;
            Some(p.seen.as_ref()?.crop(Area { x: a.x - p.m.x, y: a.y - p.m.y, ..*a }))
        };
        match (self.aim, &self.chosen) {
            (Aim::Zoom, _) => Got::Over,
            (Aim::Area(u) | Aim::Window(u), Some(a)) => picture(a).map_or(Got::Nothing, |p| Got::Area(u, *a, p)),
            (Aim::Measure, Some(a)) => Got::Size(a.w, a.h),
            (Aim::Color, _) => self.colour().map_or(Got::Nothing, Got::Color),
            _ => Got::Nothing,
        }
    }
    fn colour(&self) -> Option<u32> {
        let p = &self.panes[self.pane()?];
        Some(p.seen.as_ref()?.colour(self.at.0 - p.m.x, self.at.1 - p.m.y))
    }
    /// What would be chosen now.
    fn choice(&self) -> Option<Area> {
        let p = &self.panes[self.pane()?];
        let dragged = self.from.map(|f| Area::between(f, self.at)).filter(|a| a.w.max(a.h) >= LEAST).and_then(|a| a.within(&p.area()));
        match self.aim {
            Aim::Area(_) => dragged,
            // The part of it that is on this screen.
            Aim::Window(_) => self.windows.iter().find(|w| w.has(self.at.0, self.at.1)).and_then(|w| w.within(&p.area())),
            Aim::Measure => dragged.or_else(|| {
                let a = p.seen.as_ref()?.extent(self.at.0 - p.m.x, self.at.1 - p.m.y);
                Some(Area { x: a.x + p.m.x, y: a.y + p.m.y, ..a })
            }),
            Aim::Color | Aim::Zoom => None,
        }
    }
    /// Show what the pointer is at.
    pub fn follow(&mut self) -> Result<()> {
        let here = self.pane();
        self.chosen = self.choice();
        let now = (self.at, self.chosen, self.from.is_some(), self.power);
        let was = self.last.replace(now);
        match self.aim {
            Aim::Color | Aim::Zoom if was != Some(now) => self.look(here),
            // The pointer has moved, but it is still the same window.
            Aim::Area(_) | Aim::Window(_) | Aim::Measure if was.is_none_or(|w| (w.1, w.2) != (now.1, now.2)) => self.outline(here),
            _ => Ok(()),
        }
    }
    fn outline(&mut self, here: Option<usize>) -> Result<()> {
        let (gfx, th, at) = (&self.gfx, &self.theme, self.at);
        // From one window to the next it glides. Anything else is where the pointer is.
        let on = self.motion.follow();
        for (i, p) in self.panes.iter_mut().enumerate() {
            let Some(a) = self.chosen.filter(|_| here == Some(i)) else {
                let last = p.cut.at().unwrap_or(rect((at.0 - p.m.x) as f32, (at.1 - p.m.y) as f32, 0.0, 0.0));
                p.cut.go(rect(last.cx().round(), last.cy().round(), 0.0, 0.0), false, on, FADE)?;
                p.label.show(false)?;
                continue;
            };
            let r = rect((a.x - p.m.x) as f32, (a.y - p.m.y) as f32, a.w as f32, a.h as f32);
            p.cut.go(r, true, on, FADE)?;
            p.label.say(gfx, th, p.k, &format!("{} × {}", a.w, a.h))?;
            p.label.show(true)?;
            let ((w, h), gap) = (p.label.size, 10.0 * p.k);
            let below = r.bottom() + gap + h < p.m.h as f32;
            p.label.put((r.cx() - w / 2.0).clamp(gap, p.m.w as f32 - w - gap), if below { r.bottom() + gap } else { (r.bottom() - gap - h).max(gap) })?;
        }
        Ok(())
    }
    /// The glass at the pointer: the pixels there and their colour, or all of it larger.
    fn look(&mut self, here: Option<usize>) -> Result<()> {
        let (col, at, th, zoom, power) = (self.colour(), self.at, &self.theme, self.aim == Aim::Zoom, self.power);
        for (i, p) in self.panes.iter_mut().enumerate() {
            let (Some(c), Some(picture)) = (col.filter(|_| here == Some(i)), &p.picture) else {
                if let Some(l) = &p.lens {
                    l.root.SetOpacity(0.0)?;
                }
                continue;
            };
            const PAD: f32 = 8.0;
            const GRID: f32 = CELL * (2 * AROUND + 1) as f32;
            const PICK: (f32, f32) = (GRID + 2.0 * PAD, GRID + 2.0 * PAD + 44.0);
            let round = if zoom { th.r.panel } else { th.r.panel.min(20.0) };
            if p.lens.is_none() {
                p.lens = Some(if zoom {
                    Lens::new(&self.gfx, &p.root, picture, p.k, LENS, (rect(0.0, 0.0, LENS.0, LENS.1), round), None)?
                } else {
                    Lens::new(&self.gfx, &p.root, picture, p.k, PICK, (rect(PAD, PAD, GRID, GRID), th.r.within(round, PAD)), Some((th.solid.alpha(0.96), round)))?
                });
            }
            let Some(l) = &mut p.lens else { continue };
            let (x, y) = (at.0 - p.m.x, at.1 - p.m.y);
            let says = if zoom { power as u32 } else { c };
            if std::mem::replace(&mut l.says, says) != says {
                let (w, h) = if zoom { LENS } else { PICK };
                let a = rect(0.0, 0.0, w, h);
                l.front.paint(w, h, p.k, |q| {
                    if zoom {
                        q.stroke(a, round, 2.0, th.accent);
                        let tag = rect(a.right() - 48.0, a.bottom() - 32.0, 38.0, 22.0);
                        q.fill(tag, th.r.within(round, 10.0).min(11.0), th.solid.alpha(0.9));
                        return q.text(&format!("{power} ×"), tag, TextStyle::new(12.0, 600, th.text).center());
                    }
                    q.stroke(a, round, 1.0, Color::WHITE.alpha(0.14));
                    let mid = rect(PAD + AROUND as f32 * CELL, PAD + AROUND as f32 * CELL, CELL, CELL);
                    q.stroke(mid.inset(-1.0, -1.0), th.r.upto(3.0), 2.0, Color::WHITE);
                    q.stroke(mid.inset(-2.0, -2.0), th.r.upto(4.0), 1.0, Color::BLACK.alpha(0.6));
                    q.text(&hex(c), rect(PAD + 2.0, GRID + PAD + 6.0, GRID, 20.0), TextStyle::new(15.0, 600, th.text));
                    q.text(&parts(c), rect(PAD + 2.0, GRID + PAD + 26.0, GRID, 16.0), TextStyle::new(12.0, 400, th.dim));
                })?;
            }
            let on = self.motion.follow();
            l.closer.look(x, y, if zoom { power as f32 } else { CELL * p.k }, on)?;
            let to = if zoom { (x as f32 - l.size.0 / 2.0, y as f32 - l.size.1 / 2.0) } else { beside(p.k, &p.m, x as f32, y as f32, l.size) };
            l.put(to.0, to.1)?;
        }
        Ok(())
    }
}
/// `#E27A58`
pub fn hex(c: u32) -> String {
    format!("#{c:06X}")
}
pub fn parts(c: u32) -> String {
    format!("{}, {}, {}", c >> 16 & 255, c >> 8 & 255, c & 255)
}

/// What says that something is being filmed.
pub const RED: Color = rgb(0xff453a);
/// The edge of what is being filmed. It is not in the film.
pub struct Edge(Vec<Pane>);
impl Edge {
    pub fn new(gfx: &Rc<Gfx>, size: f32, monitors: &[Monitor], a: Area) -> Result<Edge> {
        let mut all = vec![];
        for m in monitors.iter().filter(|m| Area::new(m.x, m.y, m.w, m.h).within(&a).is_some()) {
            let p = Pane::new(gfx, size, m, None, (RED, false))?;
            screen::camera_shy(p.show, true);
            let at = rect((a.x - m.x) as f32, (a.y - m.y) as f32, a.w as f32, a.h as f32);
            // Of a whole screen the edge has to be within.
            let line = (2.0 * p.k).round();
            let whole = a.w >= m.w && a.h >= m.h;
            p.cut.go(if whole { at.inset(line, line) } else { at }, true, None, FADE)?;
            win::visible(p.show, true);
            win::raise(p.show);
            all.push(p);
        }
        Ok(Edge(all))
    }
    pub fn reveal(&self) {
        self.0.iter().for_each(|p| screen::camera_shy(p.show, false));
    }
    pub fn raise(&self) {
        self.0.iter().for_each(|p| win::raise(p.show));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_colour_is_written_in_two_ways() {
        assert_eq!((hex(0xe27a58), parts(0xe27a58)), ("#E27A58".into(), "226, 122, 88".into()));
        assert_eq!(hex(0x00000a), "#00000A");
    }
}
