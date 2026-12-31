//! The corners of a window of somebody else, cut round without touching it: each is painted over with live pictures of what
//! is behind it, and with the window itself on top, in its new shape.
use crate::thumbs::shared;
use smoothly_shapes::color::Color;
use smoothly_shapes::{rect, Rect};
use std::collections::HashMap;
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
    veil: IDCompositionEffectGroup,
    shown: HashMap<usize, (Corner, Page)>,
    edge: Option<(Rect, [f32; 4], Ink)>,
}
struct Page {
    visual: IDCompositionVisual2,
    ids: Vec<isize>,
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
            root.SetEffect(&veil)?;
            root.AddVisual(&edges, false, None)?;
            target.SetRoot(&root)?;
            Ok(Cut { win, _target: target, root, edges, veil, shown: HashMap::new(), edge: None })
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
    /// The lines and the glass along the four sides, between the corners.
    fn sides(&self, into: &IDCompositionVisual2, at: Rect, radii: [f32; 4], ink: &Ink) -> Result<()> {
        const N: f32 = 8.0;
        let fill = |c: Color| {
            self.paint(N, N, |dc, _| unsafe {
                dc.Clear(Some(&color(c)));
                Ok(())
            })
        };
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
        if ink.ring > 0.0 {
            let glass = fill(ink.glass)?;
            along(ink.ring, ink.ring).into_iter().try_for_each(|r| put(&glass, r))?;
        }
        if let Some(line) = ink.line {
            let line = fill(line)?;
            along(ink.ring, ink.stroke).into_iter().try_for_each(|r| put(&line, r))?;
        }
        Ok(())
    }
    fn page(&self, win: HWND, c: &Corner, ink: &Ink) -> Result<Page> {
        let mut ids = vec![];
        let made = self.fill_page(win, c, ink, &mut ids);
        if made.is_err() {
            drop_all(&ids);
        }
        made.map(|visual| Page { visual, ids })
    }
    fn fill_page(&self, win: HWND, c: &Corner, ink: &Ink, ids: &mut Vec<isize>) -> Result<IDCompositionVisual2> {
        let side = c.at.w;
        // Everything is drawn for the first corner, and turned around for the others.
        let turned = |base: Matrix3x2| {
            let (x, y) = (c.which % 2 == 1, c.which > 1);
            let flip = Matrix3x2 { M11: if x { -1.0 } else { 1.0 }, M12: 0.0, M21: 0.0, M22: if y { -1.0 } else { 1.0 }, M31: if x { side } else { 0.0 }, M32: if y { side } else { 0.0 } };
            flip * base
        };
        unsafe {
            let page = self.dev.CreateVisual()?;
            page.SetTransform2(&Matrix3x2::translation(c.at.x, c.at.y))?;
            page.SetClip(&self.clip(rect(0.0, 0.0, side, side), [0.0; 4])?)?;
            let Some((own, behind)) = c.pictures.split_last() else { return Ok(page) };
            for p in behind {
                self.picture(win, &page, p, c.at, ids)?;
            }
            let brush = |dc: &ID2D1DeviceContext, c: Color| dc.CreateSolidColorBrush(&color(c), None);
            let below = self.paint(side, side, |dc, base| {
                if let Some(cast) = ink.shadow {
                    let n = side.ceil().max(1.0) as u32;
                    let px = shadow(n, ink.ring, c.which > 1, cast);
                    let props = D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                        dpiX: 96.0,
                        dpiY: 96.0,
                        ..Default::default()
                    };
                    let b = dc.CreateBitmap(D2D_SIZE_U { width: n, height: n }, Some(px.as_ptr() as _), n * 4, &props)?;
                    // From above to below it is as it is, only left and right are turned.
                    let flip = Matrix3x2 { M11: if c.which % 2 == 1 { -1.0 } else { 1.0 }, M31: if c.which % 2 == 1 { side } else { 0.0 }, ..Matrix3x2::identity() };
                    dc.SetTransform(&(flip * base));
                    dc.DrawBitmap(&b, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
                }
                dc.SetTransform(&turned(base));
                if ink.ring > 0.0 {
                    dc.FillGeometry(&self.quarter(side, side, true)?, &brush(dc, ink.glass)?, None);
                }
                Ok(())
            })?;
            page.AddVisual(&self.sprite(&below, &Matrix3x2::identity())?, false, None)?;
            // The edge of the window is no part of what it shows, so it goes around the corner behind that.
            let b = ink.border;
            let own = Picture { at: rect(own.at.x + b, own.at.y + b, own.at.w - 2.0 * b, own.at.h - 2.0 * b), corners: own.corners.map(|r| (r - b).max(0.0)), ..*own };
            self.picture(win, &page, &own, c.at, ids)?;
            if b > 0.0 {
                let edge = self.paint(side, side, |dc, base| {
                    dc.SetTransform(&turned(base));
                    dc.DrawGeometry(&self.quarter(side, side - ink.ring - b / 2.0, false)?, &brush(dc, BORDER)?, b, None);
                    Ok(())
                })?;
                page.AddVisual(&self.sprite(&edge, &Matrix3x2::identity())?, false, None)?;
            }
            if let Some(line) = ink.line {
                let above = self.paint(side, side, |dc, base| {
                    dc.SetTransform(&turned(base));
                    dc.DrawGeometry(&self.quarter(side, side - ink.stroke / 2.0, false)?, &brush(dc, line)?, ink.stroke, None);
                    Ok(())
                })?;
                page.AddVisual(&self.sprite(&above, &Matrix3x2::identity())?, false, None)?;
            }
            Ok(page)
        }
    }
    fn clip(&self, r: Rect, radii: [f32; 4]) -> Result<IDCompositionRectangleClip> {
        unsafe {
            let c = self.dev.CreateRectangleClip()?;
            c.SetLeft2(r.x)?;
            c.SetTop2(r.y)?;
            c.SetRight2(r.right())?;
            c.SetBottom2(r.bottom())?;
            c.SetTopLeftRadiusX2(radii[0])?;
            c.SetTopLeftRadiusY2(radii[0])?;
            c.SetTopRightRadiusX2(radii[1])?;
            c.SetTopRightRadiusY2(radii[1])?;
            c.SetBottomLeftRadiusX2(radii[2])?;
            c.SetBottomLeftRadiusY2(radii[2])?;
            c.SetBottomRightRadiusX2(radii[3])?;
            c.SetBottomRightRadiusY2(radii[3])?;
            Ok(c)
        }
    }
    /// One that cannot be had is left out: the window behind it is seen instead.
    fn picture(&self, win: HWND, page: &IDCompositionVisual2, p: &Picture, square: Rect, ids: &mut Vec<isize>) -> Result<()> {
        let Some(make) = shared() else { return Err(E_NOTIMPL.into()) };
        let source = HWND(p.id as _);
        unsafe {
            const ENABLE_3D: u32 = 0x400_0000;
            let whole = RECT { left: 0, top: 0, right: p.whole.w as i32, bottom: p.whole.h as i32 };
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | ENABLE_3D,
                rcDestination: whole,
                rcSource: whole,
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            let (mut v, mut id) = (std::ptr::null_mut::<c_void>(), 0isize);
            make(win, source, 2, &props, self.dev.as_raw(), &mut v, &mut id).ok()?;
            ids.push(id);
            if v.is_null() {
                return Err(E_POINTER.into());
            }
            let v: IDCompositionVisual2 = IUnknown::from_raw(v).cast()?;
            let holder = self.dev.CreateVisual()?;
            holder.SetTransform2(&Matrix3x2::translation(p.at.x - square.x, p.at.y - square.y))?;
            holder.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            holder.SetClip(&self.clip(rect(0.0, 0.0, p.at.w, p.at.h), p.corners)?)?;
            v.SetOffsetX2(p.whole.x - p.at.x)?;
            v.SetOffsetY2(p.whole.y - p.at.y)?;
            holder.AddVisual(&v, false, None)?;
            page.AddVisual(&holder, false, None)
        }
    }
}

impl Cut {
    /// Take on this form. Nothing is to be seen of it before `Kit::commit`, and what goes is only let go of after that.
    pub fn draw(&mut self, kit: &Kit, d: &Drawing) -> Result<Vec<isize>> {
        let mut gone = vec![];
        let edge = (d.at, d.radii, d.ink);
        let inked = self.edge.is_none_or(|e| e.2 != d.ink);
        unsafe {
            if self.edge != Some(edge) {
                self.edges.RemoveAllVisuals()?;
                kit.sides(&self.edges, d.at, d.radii, &d.ink)?;
                self.edge = Some(edge);
            }
            for which in 0..4 {
                let want = d.corners.iter().find(|c| c.which == which);
                if !inked && want == self.shown.get(&which).map(|s| &s.0) {
                    continue;
                }
                let page = want.map(|c| kit.page(self.win, c, &d.ink)).transpose();
                if let Some((_, old)) = self.shown.remove(&which) {
                    self.root.RemoveVisual(&old.visual)?;
                    gone.extend(old.ids);
                }
                if let (Some(c), Ok(Some(p))) = (want, page) {
                    self.root.AddVisual(&p.visual, false, None)?;
                    self.shown.insert(which, (c.clone(), p));
                }
            }
        }
        Ok(gone)
    }
    /// Come in, or go at once.
    pub fn show(&self, kit: &Kit, on: bool, time: Duration) -> Result<()> {
        unsafe {
            if !on || time.is_zero() {
                return self.veil.SetOpacity2(if on { 1.0 } else { 0.0 });
            }
            let a = kit.dev.CreateAnimation()?;
            let s = time.as_secs_f64();
            // Fast at first and slower later.
            a.AddCubic(0.0, 0.0, (2.0 / s) as f32, (-1.0 / (s * s)) as f32, 0.0)?;
            a.End(s, 1.0)?;
            self.veil.SetOpacity(&a)
        }
    }
}
impl Drop for Cut {
    fn drop(&mut self) {
        self.shown.values().for_each(|(_, p)| drop_all(&p.ids));
    }
}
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
