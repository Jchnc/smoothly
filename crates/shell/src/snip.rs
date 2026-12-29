//! What is done on the screen itself: choosing a part of it or a window, taking a colour, measuring, looking closer.
//! While that lasts a still picture of every screen lies over it, so nothing moves away under the pointer.
use crate::lang::t;
use crate::win::{self, Button, Cursor, Ev};
use smoothly_compose::glass::fade;
use smoothly_compose::parts::{glide, Frame};
use smoothly_compose::{Bitmap, Gfx, Layer, TextStyle};
use smoothly_core::color::{rgb, Color};
use smoothly_core::theme::Theme;
use smoothly_core::{rect, Rect};
use smoothly_motion::Motion;
use smoothly_platform::image::Pixels;
use smoothly_platform::screen::{self, Area, Camera};
use smoothly_platform::util::{hwnd, Monitor};
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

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
}
impl Note {
    fn new(gfx: &Rc<Gfx>, root: &ContainerVisual) -> Result<Note> {
        let layer = gfx.layer()?;
        layer.visual.SetOpacity(0.0)?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Note { layer, said: String::new(), size: (0.0, 0.0) })
    }
    fn say(&mut self, gfx: &Gfx, t: &Theme, k: f32, s: &str) -> Result<()> {
        if self.said == s {
            return Ok(());
        }
        const H: f32 = 32.0;
        let w = gfx.shared.measure(s, 13.0, 500, None).0.ceil() + 26.0;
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
        fade(&self.layer.visual, None, if on { 1.0 } else { 0.0 }, FADE, Duration::ZERO)
    }
    fn put(&self, x: f32, y: f32) -> Result<()> {
        glide(&self.layer.visual, x.round(), y.round(), None)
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
    _picture: Option<Layer>,
    /// Everything but what is chosen. It is one very wide line around that.
    shade: Option<Frame>,
    wide: f32,
    frame: Frame,
    hint: Note,
    /// The size of what is chosen, or what is written beside the pointer.
    label: Note,
    lens: Option<Layer>,
}
impl Drop for Pane {
    fn drop(&mut self) {
        win::destroy(self.input);
        win::destroy(self.show);
    }
}
impl Pane {
    fn new(gfx: &Rc<Gfx>, size: f32, m: &Monitor, seen: Option<Pixels>, line: Color) -> Result<Pane> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, size, m, seen, line, (show, input)).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, size: f32, m: &Monitor, seen: Option<Pixels>, line: Color, (show, input): (isize, isize)) -> Result<Pane> {
        let c = &gfx.compositor;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(show), true)? };
        let root = c.CreateContainerVisual()?;
        let (w, h, k) = (m.w as f32, m.h as f32, m.scale * size);
        root.SetSize(Vector2 { X: w, Y: h })?;
        target.SetRoot(&root)?;
        let kids = root.Children()?;
        let picture = match &seen {
            Some(p) => {
                let (l, b) = (gfx.layer()?, Bitmap::new(p.w, p.h, p.bgra.clone()));
                l.paint(w, h, 1.0, |p| p.image(&b, rect(0.0, 0.0, w, h), 0.0, 1.0))?;
                kids.InsertAtTop(&l.visual)?;
                Some(l)
            }
            None => None,
        };
        // Its corners are round on the outside as well, and have to stay off the screen.
        let wide = 2.0 * w.max(h);
        let shade = seen.is_some().then(|| Frame::new(gfx, (w, h), wide, Color::BLACK.alpha(SHADE))).transpose()?;
        let frame = Frame::new(gfx, (w, h), (2.0 * k).round(), line)?;
        if let Some(s) = &shade {
            kids.InsertAtTop(&s.visual)?;
        }
        kids.InsertAtTop(&frame.visual)?;
        let (label, hint) = (Note::new(gfx, &root)?, Note::new(gfx, &root)?);
        Ok(Pane { m: m.clone(), k, show, input, _target: target, root, seen, _picture: picture, shade, wide, frame, hint, label, lens: None })
    }
    fn area(&self) -> Area {
        Area::new(self.m.x, self.m.y, self.m.w, self.m.h)
    }
    /// Choose this part of the screen, seen from its corner. The rest is dark.
    fn choose(&self, a: Rect, t: &Theme, motion: Option<smoothly_motion::Spring>) -> Result<()> {
        let line = (2.0 * self.k).round();
        let r = t.r.floor * self.k;
        let r = r.min(a.w / 2.0).min(a.h / 2.0);
        if let Some(s) = &self.shade {
            s.go(a.inset(-self.wide, -self.wide), self.wide + r, motion, FADE)?;
        }
        if a.w > 0.0 {
            self.frame.go(a.inset(-line, -line), r + line, motion, FADE)?;
        }
        Ok(())
    }
    /// Beside a point, or on the other side of it where there is no room.
    fn beside(&self, x: f32, y: f32, (w, h): (f32, f32)) -> (f32, f32) {
        let gap = 18.0 * self.k;
        let one = |at: f32, long: f32, all: f32| if at + gap + long > all { (at - gap - long).max(0.0) } else { at + gap };
        (one(x, w, self.m.w as f32), one(y, h, self.m.h as f32))
    }
}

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
    camera: Option<Camera>,
}

impl Snip {
    pub fn new(gfx: &Rc<Gfx>, theme: Theme, motion: Motion, size: f32, monitors: &[Monitor], aim: Aim, at: (i32, i32)) -> Result<Snip> {
        // All of them before anything of ours is on one.
        let live = aim == Aim::Zoom;
        let seen: Vec<_> = monitors.iter().map(|m| (!live).then(|| screen::grab(Area::new(m.x, m.y, m.w, m.h))).flatten()).collect();
        let windows = if matches!(aim, Aim::Window(_)) { screen::windows() } else { vec![] };
        let line = if matches!(aim, Aim::Area(Use::Film) | Aim::Window(Use::Film)) { RED } else { theme.accent };
        let panes: Vec<Pane> = monitors.iter().zip(seen).map(|(m, s)| Pane::new(gfx, size, m, s, line)).collect::<Result<_>>()?;
        let mut s = Snip { aim, gfx: gfx.clone(), theme, motion, panes, windows, at, from: None, chosen: None, power: POWER.0, camera: None };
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
            if live {
                screen::camera_shy(p.show, true);
            }
        }
        s.follow()?;
        for p in &s.panes {
            win::place(p.input, p.m.x, p.m.y, p.m.w, p.m.h);
            win::region(p.input, (p.m.x, p.m.y), &[(p.m.x, p.m.y, p.m.x + p.m.w, p.m.y + p.m.h, 0)]);
            win::visible(p.show, true);
            win::visible(p.input, true);
        }
        s.raise();
        win::cursor(if live { Cursor::Arrow } else { Cursor::Cross });
        Ok(s)
    }
    /// For pictures of itself. What enlarges the screen is not seen by any camera otherwise.
    pub fn reveal(&self) {
        self.panes.iter().for_each(|p| screen::camera_shy(p.show, false));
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
    /// It goes on by itself, and not only when the pointer moves.
    pub fn runs(&self) -> bool {
        self.aim == Aim::Zoom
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
                self.camera = None;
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
        let was = self.chosen;
        self.chosen = self.choice();
        let size = self.chosen.map(|a| format!("{} × {}", a.w, a.h));
        // What is dragged is where the pointer is. What is only pointed at glides from one to the next.
        let on = if self.from.is_some() { None } else { self.motion.follow() };
        let (gfx, th, chosen, at) = (&self.gfx, &self.theme, self.chosen, self.at);
        for (i, p) in self.panes.iter_mut().enumerate() {
            let (x, y) = ((at.0 - p.m.x) as f32, (at.1 - p.m.y) as f32);
            let mine = chosen.filter(|_| here == Some(i)).map(|a| rect((a.x - p.m.x) as f32, (a.y - p.m.y) as f32, a.w as f32, a.h as f32));
            match (self.aim, mine) {
                (Aim::Color | Aim::Zoom, _) => {}
                (_, Some(a)) => {
                    if was.is_none() && on.is_some() {
                        // It opens around the pointer.
                        p.choose(rect(x, y, 0.0, 0.0), th, None)?;
                        p.frame.go(rect(x, y, 0.0, 0.0), 0.0, None, FADE)?;
                    }
                    p.choose(a, th, on)?;
                    p.label.say(gfx, th, p.k, size.as_deref().unwrap_or_default())?;
                    p.label.show(true)?;
                    let (w, h) = p.label.size;
                    let gap = 10.0 * p.k;
                    let below = a.bottom() + gap + h < p.m.h as f32;
                    p.label.put((a.cx() - w / 2.0).clamp(gap, p.m.w as f32 - w - gap), if below { a.bottom() + gap } else { (a.bottom() - gap - h).max(gap) })?;
                }
                (_, None) => {
                    let last = p.frame.at().map_or(rect(x, y, 0.0, 0.0), |a| rect(a.cx(), a.cy(), 0.0, 0.0));
                    p.choose(last, th, on)?;
                    p.frame.hide(FADE)?;
                    p.label.show(false)?;
                }
            }
        }
        match self.aim {
            Aim::Color => self.sample(here),
            Aim::Zoom => self.magnify(here),
            _ => Ok(()),
        }
    }
    /// The pixels around the pointer, and what colour the one in the middle is.
    fn sample(&mut self, here: Option<usize>) -> Result<()> {
        let (col, at, th) = (self.colour(), self.at, &self.theme);
        for (i, p) in self.panes.iter_mut().enumerate() {
            let Some(c) = col.filter(|_| here == Some(i)) else {
                if let Some(l) = &p.lens {
                    l.visual.SetOpacity(0.0)?;
                }
                continue;
            };
            let Some(seen) = &p.seen else { continue };
            let (x, y) = (at.0 - p.m.x, at.1 - p.m.y);
            const PAD: f32 = 8.0;
            const GRID: f32 = CELL * (2 * AROUND + 1) as f32;
            let (w, h) = (GRID + 2.0 * PAD, GRID + 2.0 * PAD + 44.0);
            let l = lens(&mut p.lens, &self.gfx, &p.root)?;
            l.paint(w, h, p.k, |q| {
                let a = rect(0.0, 0.0, w, h);
                let r = th.r.panel.min(20.0);
                q.fill(a, r, th.solid.alpha(0.96));
                q.stroke(a, r, 1.0, Color::WHITE.alpha(0.14));
                let grid = rect(PAD, PAD, GRID, GRID);
                q.round_clip(grid, th.r.within(r, PAD), |q| {
                    for (dy, dx) in (-AROUND..=AROUND).flat_map(|dy| (-AROUND..=AROUND).map(move |dx| (dy, dx))) {
                        let cell = rect(PAD + (dx + AROUND) as f32 * CELL, PAD + (dy + AROUND) as f32 * CELL, CELL, CELL);
                        q.fill(cell, 0.0, rgb(seen.colour(x + dx, y + dy)));
                    }
                });
                let mid = rect(PAD + AROUND as f32 * CELL, PAD + AROUND as f32 * CELL, CELL, CELL);
                q.stroke(mid.inset(-1.0, -1.0), th.r.upto(3.0), 2.0, Color::WHITE);
                q.stroke(mid.inset(-2.0, -2.0), th.r.upto(4.0), 1.0, Color::BLACK.alpha(0.6));
                q.text(&hex(c), rect(PAD + 2.0, GRID + PAD + 6.0, GRID, 20.0), TextStyle::new(15.0, 600, th.text));
                q.text(&parts(c), rect(PAD + 2.0, GRID + PAD + 26.0, GRID, 16.0), TextStyle::new(12.0, 400, th.dim));
            })?;
            l.visual.SetOpacity(1.0)?;
            let to = p.beside(x as f32, y as f32, (w * p.k, h * p.k));
            if let Some(l) = &p.lens {
                glide(&l.visual, to.0.round(), to.1.round(), None)?;
            }
        }
        Ok(())
    }
    /// What lies around the pointer, larger. It is what is there right now.
    fn magnify(&mut self, here: Option<usize>) -> Result<()> {
        let th = &self.theme;
        for (i, p) in self.panes.iter_mut().enumerate() {
            if here != Some(i) {
                if let Some(l) = &p.lens {
                    l.visual.SetOpacity(0.0)?;
                }
                continue;
            }
            let (w, h) = (LENS.0 * p.k, LENS.1 * p.k);
            let need = ((w / self.power as f32).ceil() as i32, (h / self.power as f32).ceil() as i32);
            if self.camera.as_ref().is_none_or(|c| (c.w, c.h) != need) {
                self.camera = Camera::new(need.0, need.1);
            }
            let Some(c) = &self.camera else { return Ok(()) };
            c.look(self.at.0 - need.0 / 2, self.at.1 - need.1 / 2, false);
            let seen = c.pixels();
            let b = Bitmap::new(seen.w, seen.h, seen.bgra);
            let power = format!("{} ×", self.power);
            lens(&mut p.lens, &self.gfx, &p.root)?.paint(LENS.0, LENS.1, p.k, |q| {
                let a = rect(0.0, 0.0, LENS.0, LENS.1);
                q.image(&b, a, th.r.panel, 1.0);
                q.stroke(a, th.r.panel, 2.0, th.accent);
                let tag = rect(a.right() - 48.0, a.bottom() - 32.0, 38.0, 22.0);
                q.fill(tag, th.r.within(th.r.panel, 10.0).min(11.0), th.solid.alpha(0.9));
                q.text(&power, tag, TextStyle::new(12.0, 600, th.text).center());
            })?;
            if let Some(l) = &p.lens {
                l.visual.SetOpacity(1.0)?;
                glide(&l.visual, ((self.at.0 - p.m.x) as f32 - w / 2.0).round(), ((self.at.1 - p.m.y) as f32 - h / 2.0).round(), None)?;
            }
        }
        Ok(())
    }
}
fn lens<'l>(slot: &'l mut Option<Layer>, gfx: &Rc<Gfx>, root: &ContainerVisual) -> Result<&'l Layer> {
    if slot.is_none() {
        let l = gfx.layer()?;
        root.Children()?.InsertAtTop(&l.visual)?;
        *slot = Some(l);
    }
    slot.as_ref().ok_or_else(Error::empty)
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
    pub fn new(gfx: &Rc<Gfx>, theme: &Theme, size: f32, monitors: &[Monitor], a: Area) -> Result<Edge> {
        let mut all = vec![];
        for m in monitors.iter().filter(|m| Area::new(m.x, m.y, m.w, m.h).within(&a).is_some()) {
            let p = Pane::new(gfx, size, m, None, RED)?;
            screen::camera_shy(p.show, true);
            let at = rect((a.x - m.x) as f32, (a.y - m.y) as f32, a.w as f32, a.h as f32);
            // Of a whole screen the edge has to be within.
            let line = (2.0 * p.k).round();
            let whole = a.w >= m.w && a.h >= m.h;
            p.choose(if whole { at.inset(line, line) } else { at }, theme, None)?;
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
