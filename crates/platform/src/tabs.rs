//! The tabs of browsers, by way of what Windows offers to those who cannot see the screen.
use crate::util::hwnd;
use smoothly_core::tabs;
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;

/// A browser that takes longer than this is not waited for.
const LONGEST: Duration = Duration::from_millis(1500);

struct Tab {
    window: isize,
    name: String,
    element: IUIAutomationElement,
}

/// Turn to the tab that plays this in one of these windows, and say which window that is. Not for the thread of the
/// interface.
pub fn turn_to(windows: &[isize], title: &str, artist: &str) -> Option<isize> {
    let all = crate::util::shield(vec![], || unsafe { read(windows) }.unwrap_or_default());
    let tab = &all[tabs::best(all.iter().map(|t| t.name.as_str()), title, artist)?];
    if let Err(e) = unsafe { choose(&tab.element) } {
        eprintln!("tab: {e}");
    }
    Some(tab.window)
}

unsafe fn read(windows: &[isize]) -> Result<Vec<Tab>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        ui.SetConnectionTimeout(LONGEST.as_millis() as u32)?;
        ui.SetTransactionTimeout(LONGEST.as_millis() as u32)?;
        let (any, with) = (ui.CreateTrueCondition()?, ui.CreateCacheRequest()?);
        with.AddProperty(UIA_NamePropertyId)?;
        with.AddProperty(UIA_ControlTypePropertyId)?;
        let since = Instant::now();
        let mut out = vec![];
        for w in windows {
            let Ok(root) = ui.ElementFromHandle(hwnd(*w)) else { continue };
            let mut next = VecDeque::from([root]);
            while let Some(e) = next.pop_front().filter(|_| since.elapsed() < LONGEST) {
                let Ok(inside) = e.FindAllBuildCache(TreeScope_Children, &any, &with) else { continue };
                for e in (0..inside.Length().unwrap_or(0)).filter_map(|i| inside.GetElement(i).ok()) {
                    match e.CachedControlType() {
                        Ok(k) if k == UIA_TabItemControlTypeId => out.push(Tab { window: *w, name: e.CachedName().map(|n| n.to_string()).unwrap_or_default(), element: e }),
                        // The page itself is long, and has tabs of its own that are none of ours.
                        Ok(k) if k == UIA_DocumentControlTypeId => {}
                        _ => next.push_back(e),
                    }
                }
            }
        }
        Ok(out)
    }
}
unsafe fn choose(tab: &IUIAutomationElement) -> Result<()> {
    unsafe {
        let select = || tab.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select();
        select().or_else(|_| tab.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)?.DoDefaultAction())
    }
}
