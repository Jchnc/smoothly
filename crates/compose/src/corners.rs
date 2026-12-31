//! The corners of a window of somebody else, cut round without touching it: each is painted over with live pictures of what
//! is behind it, and with the window itself on top, in its new shape.
use crate::thumbs::shared;
use smoothly_shapes::color::Color;
use smoothly_shapes::{rect, Rect};
use std::ffi::c_void;
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows_numerics::{Matrix3x2, Vector2};

/// Draws the corners of all windows of one thread.
pub struct Kit {
    dev: IDCompositionDesktopDevice,
    factory: ID2D1Factory1,
}
/// A picture of a window: where the whole of it would be, what is shown of that, and how the corners of that are cut. Pixels
/// of our window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub id: isize,
    pub whole: Rect,
    pub at: Rect,
    pub corners: [f32; 4],
}
/// One corner. The last of the pictures is the window that is cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub which: usize,
    pub at: Rect,
    pub pictures: Vec<Picture>,
}
/// How the edge looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    /// Glass around it, so wide.
    pub ring: f32,
    pub glass: Color,
    pub line: Option<Color>,
    /// How wide the line is.
    pub stroke: f32,
    /// So wide is the edge that Windows draws itself.
    pub border: f32,
    pub shadow: Option<Shadow>,
}
/// The shadow Windows gives a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// That of the screen.
    pub scale: f32,
    /// Dark windows have a stronger one.
    pub dark: bool,
    /// So does the one in front.
    pub front: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// The window that is cut.
    pub at: Rect,
    /// The radius of each of its corners.
    pub radii: [f32; 4],
    pub corners: Vec<Corner>,
    pub ink: Ink,
}

pub struct Cut {
    win: HWND,
    _target: IDCompositionTarget,
    root: IDCompositionVisual2,
    edges: IDCompositionVisual2,
    /// How clearly the lines are seen.
    veil: IDCompositionEffectGroup,
    pages: [Option<Page>; 4],
    /// What the glass and the line along the sides are filled with.
    fills: [Option<IDCompositionSurface>; 2],
    drawn: Option<Drawing>,
}
/// A corner stays for as long as its window does. What is in it is moved, and only made anew when it is something else.
struct Page {
    visual: IDCompositionVisual2,
    /// From below: what is behind, the shadow and the glass, the window itself, its edge.
    floors: [IDCompositionVisual2; 4],
    clip: IDCompositionRectangleClip,
    behind: Vec<Shot>,
    own: Vec<Shot>,
    at: Rect,
}
/// A live picture on a page.
struct Shot {
    /// In pixels of the page.
    now: Picture,
    thumb: isize,
    picture: IDCompositionVisual2,
    holder: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
}

impl Kit {
    pub fn new() -> Result<Kit> {
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&crate::gfx::d3d_device()?.cast::<IDXGIDevice>()?)?;
            Ok(Kit { dev: DCompositionCreateDevice2(&d2d)?, factory })
        }
    }
    /// Whether this can be done on this computer.
    pub fn can() -> bool {
        shared().is_some()
    }
    pub fn valid(&self) -> bool {
        unsafe { self.dev.cast::<IDCompositionDevice>().is_ok_and(|d| d.CheckDeviceState().is_ok_and(|ok| ok.as_bool())) }
    }
    pub fn commit(&self) -> Result<()> {
        unsafe { self.dev.Commit() }
    }
    pub fn cut(&self, win: isize) -> Result<Cut> {
        let win = HWND(win as _);
        unsafe {
            let target = self.dev.CreateTargetForHwnd(win, true)?;
            let (root, edges, veil) = (self.dev.CreateVisual()?, self.dev.CreateVisual()?, self.dev.CreateEffectGroup()?);
            veil.SetOpacity2(0.0)?;
            edges.SetEffect(&veil)?;
            root.AddVisual(&edges, false, None)?;
            target.SetRoot(&root)?;
            Ok(Cut { win, _target: target, root, edges, veil, pages: Default::default(), fills: [None, None], drawn: None })
        }
    }
    fn paint(&self, w: f32, h: f32, draw: impl FnOnce(&ID2D1DeviceContext, Matrix3x2) -> Result<()>) -> Result<IDCompositionSurface> {
        unsafe {
            let s = self.dev.CreateSurface(w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?;
            let mut o = POINT::default();
            let dc: ID2D1DeviceContext = s.BeginDraw(None, &mut o)?;
            dc.SetDpi(96.0, 96.0);
            let at = Matrix3x2::translation(o.x as f32, o.y as f32);
            dc.SetTransform(&at);
            dc.Clear(None);
            let done = draw(&dc, at);
            s.EndDraw()?;
            done.map(|()| s)
        }
    }
    /// A quarter of a disc around the inner end of a corner, or only its edge.
    fn quarter(&self, side: f32, r: f32, filled: bool) -> Result<ID2D1PathGeometry1> {
        unsafe {
            let g = self.factory.CreatePathGeometry()?;
            let sink = g.Open()?;
            let p = |x: f32, y: f32| Vector2 { X: x, Y: y };
            sink.BeginFigure(p(side - r, side), if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: p(side, side - r),
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            if filled {
                sink.AddLine(p(side, side));
            }
            sink.EndFigure(if filled { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
            sink.Close()?;
            Ok(g)
        }
    }
    fn sprite(&self, s: &IDCompositionSurface, to: &Matrix3x2) -> Result<IDCompositionVisual2> {
        unsafe {
            let v = self.dev.CreateVisual()?;
            v.SetContent(s)?;
            v.SetTransform2(to)?;
            Ok(v)
        }
    }
    fn fill(&self, c: Color) -> Result<IDCompositionSurface> {
        self.paint(FILL, FILL, |dc, _| {
            unsafe { dc.Clear(Some(&color(c))) };
            Ok(())
        })
    }
    /// The lines and the glass along the four sides, between the corners.
    fn sides(&self, into: &IDCompositionVisual2, [glass, line]: &[Option<IDCompositionSurface>; 2], d: &Drawing) -> Result<()> {
        const N: f32 = FILL;
        let (at, radii, ink) = (d.at, d.radii, &d.ink);
        let put = |s: &IDCompositionSurface, r: Rect| unsafe {
            let v = self.sprite(s, &Matrix3x2 { M11: r.w / N, M12: 0.0, M21: 0.0, M22: r.h / N, M31: r.x, M32: r.y })?;
            v.SetBorderMode(DCOMPOSITION_BORDER_MODE_HARD)?;
            v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR)?;
            into.AddVisual(&v, false, None)
        };
        // `far` from the edge outwards, `thick`.
        let along = |far: f32, thick: f32| {
            let [tl, tr, bl, br] = radii;
            let (l, t, r, b) = (at.x, at.y, at.right(), at.bottom());
            [
                rect(l + tl, t - far, (at.w - tl - tr).max(0.0), thick),
                rect(l + bl, b + far - thick, (at.w - bl - br).max(0.0), thick),
                rect(l - far, t + tl, thick, (at.h - tl - bl).max(0.0)),
                rect(r + far - thick, t + tr, thick, (at.h - tr - br).max(0.0)),
            ]
        };
        if let Some(glass) = glass {
            along(ink.ring, ink.ring).into_iter().try_for_each(|r| put(glass, r))?;
        }
        if let Some(line) = line {
            along(ink.ring, ink.stroke).into_iter().try_for_each(|r| put(line, r))?;
        }
        Ok(())
    }
    fn page(&self, veil: &IDCompositionEffectGroup) -> Result<Page> {
        unsafe {
            let make = || self.dev.CreateVisual();
            let (visual, floors) = (make()?, [make()?, make()?, make()?, make()?]);
            for f in &floors {
                visual.AddVisual(f, false, None)?;
            }
            floors[3].SetEffect(veil)?;
            let clip = self.dev.CreateRectangleClip()?;
            visual.SetClip(&clip)?;
            Ok(Page { visual, floors, clip, behind: vec![], own: vec![], at: Rect::default() })
        }
    }
    /// The shadow and the glass of a corner, and the lines around it.
    fn inks(&self, [_, below, _, above]: &[IDCompositionVisual2; 4], which: usize, side: f32, ink: &Ink) -> Result<()> {
        // Everything is drawn for the first corner, and turned around for the others.
        let (x, y) = (which % 2 == 1, which > 1);
        let turned = |base: Matrix3x2, y: bool| {
            let flip = Matrix3x2 { M11: if x { -1.0 } else { 1.0 }, M12: 0.0, M21: 0.0, M22: if y { -1.0 } else { 1.0 }, M31: if x { side } else { 0.0 }, M32: if y { side } else { 0.0 } };
            flip * base
        };
        let brush = |dc: &ID2D1DeviceContext, c: Color| unsafe { dc.CreateSolidColorBrush(&color(c), None) };
        let under = self.paint(side, side, |dc, base| unsafe {
            if let Some(cast) = ink.shadow {
                let n = side.ceil().max(1.0) as u32;
                let px = shadow(n, ink.ring, y, cast);
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let b = dc.CreateBitmap(D2D_SIZE_U { width: n, height: n }, Some(px.as_ptr() as _), n * 4, &props)?;
                // From above to below it is as it is, only left and right are turned.
                dc.SetTransform(&turned(base, false));
                dc.DrawBitmap(&b, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            }
            dc.SetTransform(&turned(base, y));
            if ink.ring > 0.0 {
                dc.FillGeometry(&self.quarter(side, side, true)?, &brush(dc, ink.glass)?, None);
            }
            Ok(())
        })?;
        let over = self.paint(side, side, |dc, base| unsafe {
            dc.SetTransform(&turned(base, y));
            // The edge of the window is no part of what it shows, so it goes around the corner behind that.
            if ink.border > 0.0 {
                dc.DrawGeometry(&self.quarter(side, side - ink.ring - ink.border / 2.0, false)?, &brush(dc, BORDER)?, ink.border, None);
            }
            if let Some(line) = ink.line {
                dc.DrawGeometry(&self.quarter(side, side - ink.stroke / 2.0, false)?, &brush(dc, line)?, ink.stroke, None);
            }
            Ok(())
        })?;
        for (floor, s) in [(below, under), (above, over)] {
            unsafe {
                floor.SetContent(&s)?;
            }
        }
        Ok(())
    }
    /// Have these pictures on a floor of a page, from the back to the front. Those that were there stay, wherever they are now.
    fn shots(&self, win: HWND, floor: &IDCompositionVisual2, had: &mut Vec<Shot>, want: &[Picture], gone: &mut Vec<isize>) -> Result<()> {
        if had.len() == want.len() && had.iter().zip(want).all(|(a, b)| a.now.id == b.id) {
            return had.iter_mut().zip(want).try_for_each(|(s, p)| s.set(p));
        }
        let mut old = std::mem::take(had);
        for p in want {
            let kept = old.iter().position(|s| s.now.id == p.id).map(|i| old.remove(i));
            // One that cannot be had is left out: what is behind it is seen instead.
            let Some(mut s) = kept.or_else(|| self.shot(win, p).ok()) else { continue };
            s.set(p)?;
            had.push(s);
        }
        gone.extend(old.iter().map(|s| s.thumb));
        unsafe {
            floor.RemoveAllVisuals()?;
            had.iter().try_for_each(|s| floor.AddVisual(&s.holder, false, None))
        }
    }
    fn shot(&self, win: HWND, p: &Picture) -> Result<Shot> {
        let Some(make) = shared() else { return Err(E_NOTIMPL.into()) };
        unsafe {
            let (mut v, mut thumb) = (std::ptr::null_mut::<c_void>(), 0isize);
            make(win, HWND(p.id as _), 2, &whole(p), self.dev.as_raw(), &mut v, &mut thumb).ok()?;
            let made = (|| {
                if v.is_null() {
                    return Err(E_POINTER.into());
                }
                let picture: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
                let (holder, clip) = (self.dev.CreateVisual()?, self.dev.CreateRectangleClip()?);
                holder.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
                holder.SetClip(&clip)?;
                holder.AddVisual(&picture, false, None)?;
                // So that the first `set` sets all of it.
                let now = Picture { id: p.id, whole: rect(0.0, 0.0, p.whole.w, p.whole.h), at: Rect::default(), corners: [-1.0; 4] };
                Ok(Shot { now, thumb, picture, holder, clip })
            })();
            made.inspect_err(|_| drop_all(&[thumb]))
        }
    }
}

impl Shot {
    fn set(&mut self, p: &Picture) -> Result<()> {
        if self.now == *p {
            return Ok(());
        }
        unsafe {
            if (self.now.whole.w, self.now.whole.h) != (p.whole.w, p.whole.h) {
                DwmUpdateThumbnailProperties(self.thumb, &whole(p))?;
            }
            self.holder.SetTransform2(&Matrix3x2::translation(p.at.x, p.at.y))?;
            self.picture.SetOffsetX2(p.whole.x - p.at.x)?;
            self.picture.SetOffsetY2(p.whole.y - p.at.y)?;
        }
        if (self.now.at.w, self.now.at.h, self.now.corners) != (p.at.w, p.at.h, p.corners) {
            shape(&self.clip, p.at.w, p.at.h, p.corners)?;
        }
        self.now = *p;
        Ok(())
    }
}
impl Page {
    fn thumbs(&self) -> impl Iterator<Item = isize> + '_ {
        self.behind.iter().chain(&self.own).map(|s| s.thumb)
    }
}

impl Cut {
    /// Take on this form. Nothing is to be seen of it before `Kit::commit`. The pictures that come back are to be let go of
    /// after that.
    pub fn draw(&mut self, kit: &Kit, d: Drawing) -> Result<Vec<isize>> {
        let mut gone = vec![];
        let was = self.drawn.take();
        if was.as_ref() == Some(&d) {
            self.drawn = was;
            return Ok(gone);
        }
        let inked = was.as_ref().is_none_or(|w| w.ink != d.ink);
        unsafe {
            if inked {
                self.fills = [(d.ink.ring > 0.0).then(|| kit.fill(d.ink.glass)).transpose()?, d.ink.line.map(|l| kit.fill(l)).transpose()?];
            }
            if inked || was.is_none_or(|w| (w.at, w.radii) != (d.at, d.radii)) {
                self.edges.RemoveAllVisuals()?;
                kit.sides(&self.edges, &self.fills, &d)?;
            }
            for (which, page) in self.pages.iter_mut().enumerate() {
                let Some(c) = d.corners.iter().find(|c| c.which == which) else {
                    if let Some(old) = page.take() {
                        self.root.RemoveVisual(&old.visual)?;
                        gone.extend(old.thumbs());
                    }
                    continue;
                };
                let fresh = page.is_none();
                let p = match page {
                    Some(p) => p,
                    None => page.insert(kit.page(&self.veil)?),
                };
                if p.at != c.at {
                    p.visual.SetTransform2(&Matrix3x2::translation(c.at.x, c.at.y))?;
                }
                if p.at.w != c.at.w {
                    shape(&p.clip, c.at.w, c.at.h, [0.0; 4])?;
                }
                if inked || p.at.w != c.at.w {
                    kit.inks(&p.floors, which, c.at.w, &d.ink)?;
                }
                p.at = c.at;
                let on_page = |q: &Picture| Picture { whole: q.whole.offset(-c.at.x, -c.at.y), at: q.at.offset(-c.at.x, -c.at.y), ..*q };
                if let Some((own, behind)) = c.pictures.split_last() {
                    let behind: Vec<Picture> = behind.iter().map(on_page).collect();
                    kit.shots(self.win, &p.floors[0], &mut p.behind, &behind, &mut gone)?;
                    let (own, b) = (on_page(own), d.ink.border);
                    let own = Picture { at: rect(own.at.x + b, own.at.y + b, own.at.w - 2.0 * b, own.at.h - 2.0 * b), corners: own.corners.map(|r| (r - b).max(0.0)), ..own };
                    kit.shots(self.win, &p.floors[2], &mut p.own, &[own], &mut gone)?;
                }
                if fresh {
                    self.root.AddVisual(&p.visual, false, None)?;
                }
            }
        }
        self.drawn = Some(d);
        Ok(gone)
    }
    /// Open the corners from how Windows cuts them itself, with a radius of `least`. It begins with the next
    /// `Kit::commit`.
    pub fn open(&self, kit: &Kit, least: f32, time: Duration) -> Result<()> {
        let s = time.as_secs_f64();
        // Fast at first and slower later.
        let way = |from: f32, to: f32| unsafe {
            let a = kit.dev.CreateAnimation()?;
            a.AddCubic(0.0, from, (2.0 * f64::from(to - from) / s) as f32, (-f64::from(to - from) / (s * s)) as f32, 0.0)?;
            a.End(s, to)?;
            Ok::<_, Error>(a)
        };
        unsafe {
            self.veil.SetOpacity(&way(0.0, 1.0)?)?;
            for shot in self.pages.iter().flatten().flat_map(|p| &p.own) {
                let [a, b, c, d] = shot.now.corners.map(|r| way(least.min(r), r));
                let (a, b, c, d) = (a?, b?, c?, d?);
                shot.clip.SetTopLeftRadiusX(&a)?;
                shot.clip.SetTopLeftRadiusY(&a)?;
                shot.clip.SetTopRightRadiusX(&b)?;
                shot.clip.SetTopRightRadiusY(&b)?;
                shot.clip.SetBottomLeftRadiusX(&c)?;
                shot.clip.SetBottomLeftRadiusY(&c)?;
                shot.clip.SetBottomRightRadiusX(&d)?;
                shot.clip.SetBottomRightRadiusY(&d)?;
            }
        }
        Ok(())
    }
}
impl Drop for Cut {
    fn drop(&mut self) {
        self.pages.iter().flatten().for_each(|p| drop_all(&p.thumbs().collect::<Vec<_>>()));
    }
}
/// All of a window, as large as it is.
fn whole(p: &Picture) -> DWM_THUMBNAIL_PROPERTIES {
    const ENABLE_3D: u32 = 0x400_0000;
    let all = RECT { left: 0, top: 0, right: p.whole.w as i32, bottom: p.whole.h as i32 };
    DWM_THUMBNAIL_PROPERTIES {
        dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
        rcDestination: all,
        rcSource: all,
        opacity: 255,
        fVisible: true.into(),
        ..Default::default()
    }
}
fn shape(c: &IDCompositionRectangleClip, w: f32, h: f32, radii: [f32; 4]) -> Result<()> {
    unsafe {
        c.SetLeft2(0.0)?;
        c.SetTop2(0.0)?;
        c.SetRight2(w)?;
        c.SetBottom2(h)?;
        c.SetTopLeftRadiusX2(radii[0])?;
        c.SetTopLeftRadiusY2(radii[0])?;
        c.SetTopRightRadiusX2(radii[1])?;
        c.SetTopRightRadiusY2(radii[1])?;
        c.SetBottomLeftRadiusX2(radii[2])?;
        c.SetBottomLeftRadiusY2(radii[2])?;
        c.SetBottomRightRadiusX2(radii[3])?;
        c.SetBottomRightRadiusY2(radii[3])
    }
}
/// How large the surface is that something of one colour is stretched from.
const FILL: f32 = 8.0;

/// Let go of pictures that are no longer shown.
pub fn drop_all(ids: &[isize]) {
    for id in ids {
        let _ = unsafe { DwmUnregisterThumbnail(*id) };
    }
}
/// The edge Windows draws around a window that says nothing else.
const BORDER: Color = Color { r: 0.645, g: 0.64, b: 0.64, a: 0.53 };

/// How dark the shadow is at the outer end of a corner, and along its two edges at the inner ends of these: the one above or
/// below, and the one beside. Measured, as Windows says nothing about it.
const SHADOWS: [[[f32; 3]; 2]; 4] = [
    // Above, below. Light and behind others, light and in front, then the same for dark ones.
    [[0.024, 0.06, 0.071], [0.112, 0.18, 0.125]],
    [[0.051, 0.098, 0.098], [0.165, 0.243, 0.18]],
    [[0.063, 0.15, 0.17], [0.235, 0.365, 0.267]],
    [[0.122, 0.224, 0.23], [0.345, 0.482, 0.376]],
];
/// The shadow at a corner on the left: `n` pixels each way, and so `far` from the window. It is a black that is more or less
/// clear.
fn shadow(n: u32, far: f32, below: bool, cast: Shadow) -> Vec<u8> {
    let [tip, end, side] = SHADOWS[usize::from(cast.dark) * 2 + usize::from(cast.front)][usize::from(below)];
    let far = far / cast.scale;
    let least = |v: f32, reach: f32| v * (-far / reach).exp();
    let (tip, end, side, rise) = if below { (least(tip, 18.0), least(end, 80.0), least(side, 18.0), 5.0) } else { (least(tip, 16.0), least(end, 16.0), least(side, 18.0), 9.0) };
    // From the end of the corner inwards it soon gets as dark as it is along the edge.
    let part = |i: u32| 1.0 - (-(i as f32 + 0.5) / cast.scale / rise).exp();
    let mut px = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        let v = part(if below { n - 1 - y } else { y });
        for x in 0..n {
            let a = tip + (end - tip) * part(x) + (side - tip) * v;
            px.extend([0, 0, 0, (a.clamp(0.0, 1.0) * 255.0).round() as u8]);
        }
    }
    px
}
fn color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }
}
