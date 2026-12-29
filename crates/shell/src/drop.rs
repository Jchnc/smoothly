//! Files dragged over the bar from other programs. Adapted from Smooth, see NOTICE.md.
use crate::win::{push, Ev};
use smoothly_platform::util::{hwnd, text};
use std::cell::Cell;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;

thread_local! {
    /// Whether they could be let go where the pointer is. Set by the program after it has heard where that is.
    static WELCOME: Cell<bool> = const { Cell::new(false) };
}
pub fn welcome(on: bool) {
    WELCOME.set(on);
}

#[implement(IDropTarget)]
struct Target {
    win: isize,
    /// Whether there are files in what is being dragged.
    good: Cell<bool>,
    /// Draws the dragged picture under the pointer, as Explorer does.
    helper: Option<IDropTargetHelper>,
}

fn format() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}
/// More than anybody opens at once.
const MOST: u32 = 50;
fn names(d: HDROP) -> Vec<String> {
    unsafe {
        let n = DragQueryFileW(d, u32::MAX, None);
        let one = |i| {
            let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
            DragQueryFileW(d, i, Some(&mut b));
            text(&b)
        };
        if n > MOST {
            return vec![];
        }
        (0..n).map(one).collect()
    }
}
fn files(d: &IDataObject) -> Vec<String> {
    unsafe {
        let Ok(mut m) = d.GetData(&format()) else { return vec![] };
        let v = if m.tymed == TYMED_HGLOBAL.0 as u32 { names(HDROP(m.u.hGlobal.0)) } else { vec![] };
        ReleaseStgMedium(&mut m);
        v
    }
}

impl Target {
    fn effect(&self) -> DROPEFFECT {
        if self.good.get() && WELCOME.get() {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }
    fn tell(&self, at: Option<&POINTL>) {
        if self.good.get() {
            push(Ev::Drag(self.win, at.map(|p| (p.x, p.y))));
        }
    }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        WELCOME.set(false);
        self.good.set(d.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&format()) }.is_ok()));
        unsafe {
            *out = self.effect();
            if let (Some(h), Some(d)) = (&self.helper, d.as_ref()) {
                let _ = h.DragEnter(hwnd(self.win), d, &POINT { x: pt.x, y: pt.y }, self.effect());
            }
        }
        self.tell(Some(pt));
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        unsafe {
            *out = self.effect();
            if let Some(h) = &self.helper {
                let _ = h.DragOver(&POINT { x: pt.x, y: pt.y }, self.effect());
            }
        }
        self.tell(Some(pt));
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if let Some(h) = &self.helper {
            let _ = unsafe { h.DragLeave() };
        }
        self.tell(None);
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, out: *mut DROPEFFECT) -> Result<()> {
        let effect = self.effect();
        unsafe { *out = effect };
        if let Some(d) = d.as_ref() {
            if let Some(h) = &self.helper {
                let _ = unsafe { h.Drop(d, &POINT { x: pt.x, y: pt.y }, effect) };
            }
            if effect != DROPEFFECT_NONE {
                push(Ev::Drop(self.win, files(d), pt.x, pt.y));
            }
        }
        self.tell(None);
        Ok(())
    }
}

/// Let files be dropped on a window.
pub fn accept(win: isize) {
    unsafe {
        // On top of what the thread already is; asking again does no harm.
        let _ = OleInitialize(None);
        let helper = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
        let t: IDropTarget = Target { win, good: Cell::new(false), helper }.into();
        if let Err(e) = RegisterDragDrop(hwnd(win), &t) {
            eprintln!("nothing can be dropped: {e}");
        }
    }
}
pub fn refuse(win: isize) {
    let _ = unsafe { RevokeDragDrop(hwnd(win)) };
}
