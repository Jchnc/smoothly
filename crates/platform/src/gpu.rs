//! How busy the graphics card is, and how warm. Asks the counters Task Manager uses.
use windows::core::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gpu {
    /// 0–1, the busiest of its engines.
    pub load: f32,
    /// Degrees Celsius, when the driver tells.
    pub heat: Option<f32>,
    /// Bytes of its own memory: used, and all there are.
    pub memory: Option<(u64, u64)>,
}

/// The parts of the kernel interface for graphics that are not in the usual libraries.
mod kmt {
    use super::LUID;
    #[repr(C)]
    #[derive(Default)]
    pub struct OpenFromLuid {
        pub luid: LUID,
        pub adapter: u32,
    }
    #[repr(C)]
    pub struct Query {
        pub adapter: u32,
        pub kind: u32,
        pub data: *mut core::ffi::c_void,
        pub size: u32,
    }
    pub const PERFORMANCE: u32 = 62;
    #[repr(C)]
    #[derive(Default)]
    pub struct Performance {
        pub index: u32,
        pub memory: [u64; 5],
        pub fan: u32,
        pub power: u32,
        /// Tenths of a degree.
        pub heat: u32,
        pub state: u8,
    }
    #[link(name = "gdi32")]
    extern "system" {
        #[link_name = "D3DKMTOpenAdapterFromLuid"]
        pub fn open(o: *mut OpenFromLuid) -> i32;
        #[link_name = "D3DKMTQueryAdapterInfo"]
        pub fn query(q: *mut Query) -> i32;
        #[link_name = "D3DKMTCloseAdapter"]
        pub fn close(adapter: *const u32) -> i32;
    }
}

/// The card with the most memory of its own: the one that does the work where there are two.
fn card() -> Option<(LUID, u64)> {
    unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let all = (0..).map_while(|i| f.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok());
        all.filter(|d| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0).max_by_key(|d| d.DedicatedVideoMemory).map(|d| (d.AdapterLuid, d.DedicatedVideoMemory as u64))
    }
}

pub struct Meter {
    load: Counter,
    /// Made when somebody asks for it.
    memory: Option<Counter>,
    total: u64,
    /// How the names of its engines begin.
    name: String,
    adapter: u32,
    /// None of the counters is about this card. It got another number with a new driver, or it does nothing at all.
    pub unknown: bool,
}

/// A counter of Windows with one value for each of many things.
struct Counter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buffer: Vec<u64>,
}
impl Counter {
    fn new(path: PCWSTR) -> Option<Counter> {
        let mut c = Counter { query: Default::default(), counter: Default::default(), buffer: vec![] };
        unsafe {
            if PdhOpenQueryW(None, 0, &mut c.query) != 0 || PdhAddEnglishCounterW(c.query, path, 0, &mut c.counter) != 0 {
                return None;
            }
            PdhCollectQueryData(c.query);
        }
        Some(c)
    }
    /// The names and values that are not zero.
    fn read(&mut self) -> Option<Vec<(String, f64)>> {
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 {
                return None;
            }
            // Eight at a time, so that what is written there is aligned.
            self.buffer.resize(size as usize / 8 + 1, 0);
            size = (self.buffer.len() * 8) as u32;
            let items = self.buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 {
                return None;
            }
            let list = std::slice::from_raw_parts(items, count as usize);
            let known = list.iter().filter(|i| i.FmtValue.CStatus == 0 && i.FmtValue.Anonymous.doubleValue > 0.0);
            Some(known.filter_map(|i| Some((i.szName.to_string().ok()?, i.FmtValue.Anonymous.doubleValue))).collect())
        }
    }
}
impl Drop for Counter {
    fn drop(&mut self) {
        if !self.query.is_invalid() {
            unsafe { PdhCloseQuery(self.query) };
        }
    }
}

impl Meter {
    pub fn new() -> Option<Meter> {
        let (luid, total) = card()?;
        let load = Counter::new(w!("\\GPU Engine(*)\\Utilization Percentage"))?;
        let mut open = kmt::OpenFromLuid { luid, adapter: 0 };
        let adapter = if unsafe { kmt::open(&mut open) } == 0 { open.adapter } else { 0 };
        Some(Meter { load, memory: None, total, name: format!("luid_0x{:08X}_0x{:08X}", luid.HighPart, luid.LowPart), adapter, unknown: false })
    }
    /// `memory`: also how much of its memory is taken.
    pub fn read(&mut self, memory: bool) -> Gpu {
        let all = self.load.read().unwrap_or_default();
        self.unknown = !all.iter().any(|a| a.0.contains(&self.name));
        let load = busiest(all.into_iter(), &self.name);
        if !memory {
            self.memory = None;
        } else if self.memory.is_none() {
            self.memory = Counter::new(w!("\\GPU Adapter Memory(*)\\Dedicated Usage"));
        }
        let used = self.memory.as_mut().and_then(|m| m.read()).map(|all| all.iter().filter(|m| m.0.contains(&self.name)).map(|m| m.1).sum::<f64>() as u64);
        Gpu { load, heat: self.heat(), memory: used.filter(|_| self.total > 0).map(|u| (u.min(self.total), self.total)) }
    }
    fn heat(&self) -> Option<f32> {
        if self.adapter == 0 {
            return None;
        }
        let mut p = kmt::Performance::default();
        let mut q = kmt::Query { adapter: self.adapter, kind: kmt::PERFORMANCE, data: &mut p as *mut _ as _, size: size_of::<kmt::Performance>() as u32 };
        let ok = unsafe { kmt::query(&mut q) } == 0;
        (ok && p.heat > 0).then_some(p.heat as f32 / 10.0)
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        if self.adapter != 0 {
            unsafe { kmt::close(&self.adapter) };
        }
    }
}

/// Every process has a share of every engine. Those of one engine add up; the busiest engine counts.
fn busiest(shares: impl Iterator<Item = (String, f64)>, card: &str) -> f32 {
    let mut engines = std::collections::HashMap::<String, f64>::new();
    for (name, v) in shares {
        let Some(at) = name.find(card) else { continue };
        *engines.entry(name[at..].to_string()).or_default() += v;
    }
    (engines.values().fold(0.0f64, |a, b| a.max(*b)) / 100.0).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shares_of_one_engine_add_up_and_the_busiest_counts() {
        let s = |n: &str, v| (n.to_string(), v);
        let all = [
            s("pid_1_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 30.0),
            s("pid_2_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 12.0),
            s("pid_2_luid_0x0_0xA_phys_0_eng_5_engtype_Copy", 20.0),
            s("pid_2_luid_0x0_0xB_phys_0_eng_0_engtype_3D", 99.0),
        ];
        assert!((busiest(all.into_iter(), "luid_0x0_0xA") - 0.42).abs() < 1e-6);
        assert_eq!(busiest(std::iter::empty(), "x"), 0.0);
    }
    #[test]
    #[ignore = "needs a graphics card"]
    fn reads_the_real_card() {
        let mut m = Meter::new().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let t = std::time::Instant::now();
        let g = m.read(true);
        eprintln!("{g:?} in {:?}", t.elapsed());
        assert!((0.0..=1.0).contains(&g.load));
    }
}
