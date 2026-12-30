//! Volume, outputs, per-app volume, and the live levels behind the music animation.
#![allow(non_snake_case)] // for `IPolicyConfig`, whose names are not ours
use crate::util::{file_stem, process_path, take};
use crate::Post;
use smoothly_core::hush::{out, Hush};
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, sync_channel, RecvTimeoutError, Sender, SyncSender};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::Properties::{DEVPKEY_Device_EnumeratorName, DEVPKEY_Device_FriendlyName};
use windows::Win32::Foundation::{E_ACCESSDENIED, E_FAIL, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VT_BLOB;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub headphones: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// Program path, or empty for system sounds.
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    pub playing: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sound {
    pub volume: f32,
    pub muted: bool,
    /// Whether all microphones are muted; `None` when there is none, or nobody has asked yet.
    pub quiet: Option<bool>,
    /// Id of the output in use; empty when there is none.
    pub device: String,
    pub devices: Vec<Device>,
    pub sessions: Vec<Session>,
    /// Counts what `Cmd::App` has done, and says which program it was for and how loud that is now. No program: it was
    /// for the whole PC.
    pub turned: (u32, Option<(String, f32)>),
}
#[derive(Clone, Debug)]
pub enum Cmd {
    Refresh,
    Volume(f32),
    /// Change by hundredths.
    Step(i32),
    /// The same for the player with that name in the media controls. `exes`: programs that may be behind the name.
    /// Where it cannot be told which one it is, for the whole PC.
    App {
        app: String,
        exes: Vec<String>,
        by: i32,
    },
    /// The output whose volume is meant. Empty: the one that is heard, see `heard`.
    Control(String),
    ToggleMute,
    Device(String),
    Session(String, f32),
    SessionMute(String, bool),
    /// Keep the per-app list fresh; only while someone is looking at it.
    Watch(bool),
    /// The same for the microphones.
    WatchMicrophones(bool),
    /// Mute every microphone, or let them hear again.
    MuteMicrophones(bool),
}

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient, IAudioSessionNotification, IAudioSessionEvents)]
struct Listener(Box<dyn Fn()>);
impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.0();
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
impl IAudioSessionNotification_Impl for Listener_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        self.0();
        Ok(())
    }
}
impl IAudioSessionEvents_Impl for Listener_Impl {
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        self.0();
        Ok(())
    }
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn devices(e: &IMMDeviceEnumerator) -> Result<Vec<Device>> {
    unsafe {
        let c = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut out = vec![];
        for i in 0..c.GetCount()? {
            let d = c.Item(i)?;
            let p = d.OpenPropertyStore(STGM_READ)?;
            let key = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };
            let form = p.GetValue(&PKEY_AudioEndpoint_FormFactor).ok().and_then(|v| u32::try_from(&v).ok()).unwrap_or(1);
            out.push(Device { id: take(d.GetId()?), name: p.GetValue(&key)?.to_string(), headphones: matches!(form as i32, 3 | 5) });
        }
        Ok(out)
    }
}

/// The microphones that are there. This does not listen to any of them.
fn microphones(e: &IMMDeviceEnumerator) -> Result<Vec<(String, IMMDevice)>> {
    unsafe {
        let c = e.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        (0..c.GetCount()?).map(|i| c.Item(i).and_then(|d| Ok((take(d.GetId()?), d)))).collect()
    }
}

type Control = (IAudioSessionControl2, ISimpleAudioVolume, String);
fn controls_on(d: &IMMDevice) -> Vec<Control> {
    unsafe { d.Activate(CLSCTX_ALL, None) }.and_then(|m| controls_of(&m)).unwrap_or_default()
}
/// What plays on any output, that of `first` before the others.
fn controls(e: &IMMDeviceEnumerator, first: &str) -> Vec<Control> {
    let of = |d: IMMDevice| Some((unsafe { d.GetId() }.map(take).ok()?, controls_on(&d)));
    let mut all: Vec<(String, Vec<Control>)> = unsafe {
        let Ok(c) = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else { return vec![] };
        (0..c.GetCount().unwrap_or(0)).filter_map(|i| of(c.Item(i).ok()?)).collect()
    };
    all.sort_by_key(|d| d.0 != first);
    all.into_iter().flat_map(|d| d.1).collect()
}
fn controls_of(m: &IAudioSessionManager2) -> Result<Vec<Control>> {
    unsafe {
        let l = m.GetSessionEnumerator()?;
        let mut out = vec![];
        for i in 0..l.GetCount()? {
            let c: IAudioSessionControl2 = l.GetSession(i)?.cast()?;
            if c.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let exe = if c.IsSystemSoundsSession().0 == 0 { String::new() } else { c.GetProcessId().ok().and_then(process_path).unwrap_or_default() };
            if exe.is_empty() && c.IsSystemSoundsSession().0 != 0 {
                continue;
            }
            let v = c.cast()?;
            out.push((c, v, exe));
        }
        Ok(out)
    }
}
/// The part of Windows that mixes the sound. It has a session of its own where a virtual output is passed on to a real one.
fn is_engine(exe: &str) -> bool {
    file_stem(exe).eq_ignore_ascii_case("audiodg")
}
fn sessions(all: Vec<Control>) -> Vec<Session> {
    let mut out: Vec<Session> = vec![];
    // Nobody knows the engine as a program.
    for (c, v, exe) in all.into_iter().filter(|c| !is_engine(&c.2)) {
        unsafe {
            let s = Session { exe, volume: v.GetMasterVolume().unwrap_or(1.0), muted: v.GetMute().is_ok_and(|m| m.as_bool()), playing: c.GetState().is_ok_and(|s| s == AudioSessionStateActive) };
            match out.iter_mut().find(|o| o.exe == s.exe) {
                Some(o) => o.playing |= s.playing,
                None => out.push(s),
            }
        }
    }
    out.sort_by_key(|s| (s.exe.is_empty(), !s.playing, s.exe.to_lowercase()));
    out
}

/// Whether an output only passes on what it gets. SteelSeries Sonar makes one of these the output of Windows, mixes what
/// comes in, and has the engine play it on the headphones. The volume of Windows then turns the wrong one.
fn is_virtual(name: &str) -> bool {
    name.to_lowercase().contains("sonar")
}
/// An output, as far as it matters for where the sound ends up.
struct Way {
    id: String,
    passes_on: bool,
    /// What the engine itself plays there: nothing, something at times, something now.
    engine: u8,
    peak: f32,
}
/// The output whose volume makes a difference to who listens: the `chosen` one if it is there, or else the `usual` one,
/// unless that passes everything on. Between two sounds there is nothing to go by, so `last` still counts.
fn heard(chosen: &str, usual: &str, last: &str, ways: &[Way]) -> String {
    let there = |id: &str| ways.iter().find(|w| w.id == id);
    if there(chosen).is_some() {
        return chosen.into();
    }
    if !there(usual).is_some_and(|w| w.passes_on) {
        return usual.into();
    }
    let ends = ways.iter().filter(|w| !w.passes_on && w.engine > 0);
    let best = ends.max_by(|a, b| (a.engine, a.id == last).cmp(&(b.engine, b.id == last)).then(a.peak.total_cmp(&b.peak)));
    best.or(there(last).filter(|w| !w.passes_on)).map_or(usual, |w| &w.id).into()
}
/// All outputs. What is played on them takes a moment to find out, and is only looked at if it is needed.
fn ways(e: &IMMDeviceEnumerator, all: &[Device], usual: &str) -> Vec<Way> {
    let deep = all.iter().any(|d| d.id == usual && is_virtual(&d.name));
    let way = |d: &Device| {
        let (passes_on, mut engine, mut loud) = (is_virtual(&d.name), 0, 0.0);
        if deep && !passes_on {
            if let Ok(o) = unsafe { e.GetDevice(&HSTRING::from(&d.id)) } {
                let its = controls_on(&o).into_iter().filter(|c| is_engine(&c.2));
                engine = its.map(|c| if unsafe { c.0.GetState() }.is_ok_and(|s| s == AudioSessionStateActive) { 2 } else { 1 }).max().unwrap_or(0);
                loud = peak(&o);
            }
        }
        Way { id: d.id.clone(), passes_on, engine, peak: loud }
    };
    all.iter().map(way).collect()
}

/// Whether the name a player has in the media controls speaks of this program.
fn speaks_of(app: &str, exe: &str) -> bool {
    let stem = file_stem(exe).to_lowercase();
    stem.len() > 2 && app.to_lowercase().contains(&stem)
}
/// Which program makes the sound of a player: one of `exes`, or one its name speaks of, or the only one that makes any.
fn maker<'a>(app: &str, exes: &[String], all: &'a [Session]) -> Option<&'a str> {
    let all: Vec<&Session> = all.iter().filter(|s| !s.exe.is_empty()).collect();
    let mut playing = all.iter().filter(|s| s.playing);
    let known = |s: &Session| exes.iter().any(|e| e.eq_ignore_ascii_case(&s.exe));
    let named = |s: &Session| speaks_of(app, &s.exe);
    let one = playing.clone().find(|s| known(s)).or_else(|| playing.clone().find(|s| named(s))).or_else(|| all.iter().find(|s| known(s)));
    let only = || playing.next().filter(|_| playing.next().is_none());
    one.or_else(only).map(|s| s.exe.as_str())
}

/// Tracks which programs use a microphone.
pub struct Ears {
    e: IMMDeviceEnumerator,
    listener: ComObject<Listener>,
    /// Our event subscriptions. Must be kept alive, and renewed on each call to `recording`.
    held: Vec<(IAudioSessionManager2, Vec<Control>)>,
    /// Microphones Windows or a security program keeps from us. Some ask the user every time, so they are left alone
    /// until they are plugged in anew.
    refused: Vec<String>,
}
impl Ears {
    /// `changed` is called on other threads and must return at once. After it, ask `recording` again.
    pub fn new(changed: impl Fn() + 'static) -> Result<Ears> {
        let ears = Ears { e: enumerator()?, listener: ComObject::new(Listener(Box::new(changed))), held: vec![], refused: vec![] };
        unsafe { ears.e.RegisterEndpointNotificationCallback(&ears.listener.to_interface::<IMMNotificationClient>())? };
        Ok(ears)
    }
    /// Register before reading so we don't miss any events.
    pub fn recording(&mut self) -> Vec<String> {
        let (on_new, on_state): (IAudioSessionNotification, IAudioSessionEvents) = (self.listener.to_interface(), self.listener.to_interface());
        let mut out = vec![];
        unsafe {
            for (m, list) in self.held.drain(..) {
                let _ = m.UnregisterSessionNotification(&on_new);
                list.iter().for_each(|c| drop(c.0.UnregisterAudioSessionNotification(&on_state)));
            }
            let Ok(all) = self.e.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) else { return out };
            let all: Vec<_> = (0..all.GetCount().unwrap_or(0)).filter_map(|i| all.Item(i).ok()).filter_map(|d| Some((d.GetId().map(take).ok()?, d))).collect();
            self.refused.retain(|r| all.iter().any(|d| d.0 == *r));
            for (id, d) in all {
                if self.refused.contains(&id) {
                    continue;
                }
                let m = match d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                    Ok(m) => m,
                    Err(e) => {
                        if e.code() == E_ACCESSDENIED {
                            self.refused.push(id);
                        }
                        continue;
                    }
                };
                let _ = m.RegisterSessionNotification(&on_new);
                // Windows only reports new sessions after the existing ones have been counted, which this does.
                let list = controls_of(&m).unwrap_or_default();
                for (c, _, exe) in &list {
                    let _ = c.RegisterAudioSessionNotification(&on_state);
                    if !exe.is_empty() && c.GetState().is_ok_and(|s| s == AudioSessionStateActive) {
                        out.push(exe.clone());
                    }
                }
                self.held.push((m, list));
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

/// Runs until the sender is dropped.
/// The sound Windows plays for a new volume. Whoever has chosen none there hears none.
pub fn chime() {
    let _ = unsafe { PlaySoundW(w!("SystemDefault"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT) };
}

/// So many hundredths louder or softer.
fn stepped(now: f32, by: i32) -> f32 {
    (((now * 100.0).round() + by as f32) / 100.0).clamp(0.0, 1.0)
}
pub fn start(post: Post<Sound>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("sound", move || unsafe {
        let Ok(e) = enumerator() else { return };
        let refresh = || {
            let own = own.clone();
            Listener(Box::new(move || drop(own.send(Cmd::Refresh))))
        };
        let on_volume: IAudioEndpointVolumeCallback = refresh().into();
        let on_device: IMMNotificationClient = refresh().into();
        let _ = e.RegisterEndpointNotificationCallback(&on_device);
        let mut open: Option<(IAudioEndpointVolume, String)> = None;
        // Whose volume it is, as far as somebody has chosen; which one it was last; and what became of `Cmd::App`.
        let (mut chosen, mut whose, mut turned) = (String::new(), String::new(), (0, None));
        let mut last = Sound::default();
        let mut watch = false;
        let mut listen = false;
        let mut inputs: Vec<(String, IAudioEndpointVolume)> = vec![];
        let mut hush = Hush::default();
        let mut next = Cmd::Refresh;
        // Taken from the queue, but not yet its turn.
        let mut kept = None;
        loop {
            if let Cmd::Control(c) = &next {
                chosen = c.clone();
            }
            let id = e.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| d.GetId()).map(take).unwrap_or_default();
            let outputs = devices(&e).unwrap_or_default();
            whose = heard(&chosen, &id, &whose, &ways(&e, &outputs, &id));
            // After the sound service was started anew the device has the same name, but what was opened on it is dead.
            let dead = open.as_ref().is_some_and(|o| o.0.GetMasterVolumeLevelScalar().is_err());
            if dead || open.as_ref().map_or("", |o| o.1.as_str()) != whose {
                if let Some(o) = open.take() {
                    let _ = o.0.UnregisterControlChangeNotify(&on_volume);
                }
                let of = |id: &str| e.GetDevice(&HSTRING::from(id)).and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None));
                if let Some(v) = Some(&whose).filter(|w| !w.is_empty()).and_then(|w| of(w).ok()) {
                    let _ = v.RegisterControlChangeNotify(&on_volume);
                    open = Some((v, whose.clone()));
                }
            }
            if let Some((v, _)) = &open {
                let step = |n: i32| {
                    let x = stepped(v.GetMasterVolumeLevelScalar().unwrap_or(0.0), n);
                    let _ = v.SetMasterVolumeLevelScalar(x, std::ptr::null());
                    let _ = v.SetMute(x <= 0.001, std::ptr::null());
                };
                match &next {
                    Cmd::Volume(x) => {
                        let _ = v.SetMasterVolumeLevelScalar(x.clamp(0.0, 1.0), std::ptr::null());
                        let _ = v.SetMute(*x <= 0.001, std::ptr::null());
                    }
                    Cmd::Step(n) => step(*n),
                    Cmd::App { app, exes, by } => {
                        let all = controls(&e, &id);
                        let exe = maker(app, exes, &sessions(all.clone())).map(String::from);
                        turned = (
                            turned.0 + 1,
                            exe.map(|exe| {
                                let its: Vec<_> = all.iter().filter(|c| c.2 == exe).collect();
                                // A program may have several, and what counts is the one that can be heard.
                                let first = its.iter().find(|c| c.0.GetState().is_ok_and(|s| s == AudioSessionStateActive)).or(its.first());
                                let x = stepped(first.and_then(|c| c.1.GetMasterVolume().ok()).unwrap_or(1.0), *by);
                                for (_, s, _) in its {
                                    let _ = s.SetMasterVolume(x, std::ptr::null());
                                    let _ = s.SetMute(false, std::ptr::null());
                                }
                                (exe, x)
                            }),
                        );
                        if turned.1.is_none() {
                            step(*by);
                        }
                    }
                    Cmd::ToggleMute => {
                        let m = v.GetMute().is_ok_and(|m| m.as_bool());
                        let _ = v.SetMute(!m, std::ptr::null());
                    }
                    Cmd::Session(exe, x) => {
                        for (_, s, _) in controls(&e, &id).iter().filter(|c| c.2 == *exe) {
                            let _ = s.SetMasterVolume(x.clamp(0.0, 1.0), std::ptr::null());
                            let _ = s.SetMute(false, std::ptr::null());
                        }
                    }
                    Cmd::SessionMute(exe, m) => {
                        for (_, s, _) in controls(&e, &id).iter().filter(|c| c.2 == *exe) {
                            let _ = s.SetMute(*m, std::ptr::null());
                        }
                    }
                    _ => {}
                }
            }
            match &next {
                Cmd::Device(id) => {
                    if let Ok(p) = CoCreateInstance::<_, IPolicyConfig>(&POLICY, None, CLSCTX_ALL) {
                        let id = HSTRING::from(id);
                        for role in [eConsole, eMultimedia, eCommunications] {
                            let _ = p.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok();
                        }
                    }
                }
                Cmd::Watch(w) => watch = *w,
                Cmd::WatchMicrophones(w) => listen = *w,
                _ => {}
            }
            let there = if listen { microphones(&e).unwrap_or_default() } else { vec![] };
            if !there.iter().map(|m| &m.0).eq(inputs.iter().map(|m| &m.0)) {
                for (_, v) in inputs.drain(..) {
                    let _ = v.UnregisterControlChangeNotify(&on_volume);
                }
                for (id, d) in there {
                    if let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                        let _ = v.RegisterControlChangeNotify(&on_volume);
                        inputs.push((id, v));
                    }
                }
            }
            let muted = || -> Vec<(String, bool)> { inputs.iter().map(|(id, v)| (id.clone(), v.GetMute().is_ok_and(|m| m.as_bool()))).collect() };
            if let Cmd::MuteMicrophones(mute) = &next {
                let list = hush.set(&muted(), *mute);
                for (_, v) in inputs.iter().filter(|m| list.contains(&m.0)) {
                    let _ = v.SetMute(*mute, std::ptr::null());
                }
            }
            let quiet = if listen { out(&muted()) } else { last.quiet };
            let mut now = Sound { device: id, devices: outputs, quiet, turned: turned.clone(), ..Default::default() };
            if let Some((v, _)) = &open {
                now.volume = v.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                now.muted = v.GetMute().is_ok_and(|m| m.as_bool());
                if watch {
                    now.sessions = sessions(controls(&e, &now.device));
                }
            }
            if now != last {
                last = now.clone();
                post(now);
            }
            next = match kept.take() {
                Some(c) => c,
                None => match if watch { rx.recv_timeout(Duration::from_millis(900)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => Cmd::Refresh,
                    Err(_) => break,
                },
            };
            // A dragged slider sends many values; only the latest matters.
            while let Ok(c) = rx.try_recv() {
                match (&next, &c) {
                    (_, Cmd::Refresh) => {}
                    (Cmd::Refresh, _) | (Cmd::Volume(_), Cmd::Volume(_)) => next = c,
                    (Cmd::Session(a, _), Cmd::Session(b, _)) if a == b => next = c,
                    (Cmd::Step(a), Cmd::Step(b)) => next = Cmd::Step(a + b),
                    (Cmd::App { app: a, by: x, .. }, Cmd::App { app: b, exes, by: y }) if a == b => next = Cmd::App { app: b.clone(), exes: exes.clone(), by: x + y },
                    _ => {
                        kept = Some(c);
                        break;
                    }
                }
            }
        }
        let _ = e.UnregisterEndpointNotificationCallback(&on_device);
    });
    tx
}
static LISTENING: AtomicU32 = AtomicU32::new(0);

/// What to listen to.
#[derive(Clone, Default)]
pub struct Player {
    /// The name it has in the media controls.
    pub app: String,
    /// The programs that may be behind that.
    pub exes: Vec<String>,
    /// How much later than Windows says something is heard on Bluetooth.
    pub late: Duration,
}

/// Follow the beat of what a player plays, and of nothing else: 1 right on it, falling to 0 before the next.
/// Only that number leaves this function; the sound itself is thrown away.
pub fn listen(to: Player, post: Post<f32>) {
    let me = LISTENING.fetch_add(1, Relaxed) + 1;
    crate::util::thread("levels", move || {
        /// It takes a player a moment to be heard. Until then nobody else is taken for it.
        const PATIENCE: u32 = 6;
        let mut tries = 0;
        while LISTENING.load(Relaxed) == me {
            // The player may end or start over; look again for whatever is there.
            if follow(me, &to, tries >= PATIENCE, &post).is_ok_and(|heard| heard) {
                tries = 0;
            }
            tries += 1;
            if LISTENING.load(Relaxed) == me {
                post(0.0);
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    });
}
pub fn stop_listening() {
    LISTENING.fetch_add(1, Relaxed);
}

/// Where the sound of a player comes from.
#[derive(PartialEq)]
struct Source {
    process: u32,
    /// The output it plays on takes its time.
    bluetooth: bool,
}
/// `guess`: the only program that makes any sound will do.
fn source(e: &IMMDeviceEnumerator, to: &Player, guess: bool) -> Option<Source> {
    unsafe {
        let all = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        let outputs: Vec<IMMDevice> = (0..all.GetCount().ok()?).filter_map(|i| all.Item(i).ok()).collect();
        let mut playing = vec![];
        for d in &outputs {
            let on = controls_on(d).into_iter().filter(|c| !c.2.is_empty() && !is_engine(&c.2) && c.0.GetState().is_ok_and(|s| s == AudioSessionStateActive));
            playing.extend(on.filter_map(|(c, _, exe)| Some((exe, c.GetProcessId().ok()?, d))));
        }
        let all: Vec<Session> = playing.iter().map(|p| Session { exe: p.0.clone(), volume: 1.0, muted: false, playing: true }).collect();
        let exe = maker(&to.app, &to.exes, &all)?;
        if !guess && !speaks_of(&to.app, exe) && !to.exes.iter().any(|e| e.eq_ignore_ascii_case(exe)) {
            return None;
        }
        let (_, process, on) = playing.iter().find(|p| p.0 == exe)?;
        // What a virtual output gets is heard on a real one, the loudest.
        let real = |d: &&IMMDevice| !named(d).is_some_and(|n| is_virtual(&n));
        let on = if real(on) { on } else { outputs.iter().filter(real).max_by(|a, b| peak(a).total_cmp(&peak(b))).unwrap_or(on) };
        Some(Source { process: *process, bluetooth: bluetooth(on) })
    }
}
fn property(d: &IMMDevice, key: PROPERTYKEY) -> Option<String> {
    unsafe { d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&key)).ok().map(|v| v.to_string()) }
}
fn named(d: &IMMDevice) -> Option<String> {
    property(d, PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid })
}
fn bluetooth(d: &IMMDevice) -> bool {
    let key = PROPERTYKEY { fmtid: DEVPKEY_Device_EnumeratorName.fmtid, pid: DEVPKEY_Device_EnumeratorName.pid };
    property(d, key).is_some_and(|n| n.to_uppercase().starts_with("BTH"))
}
fn peak(d: &IMMDevice) -> f32 {
    unsafe { d.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).and_then(|m| m.GetPeakValue()).unwrap_or(0.0) }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(SyncSender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}
/// The sound of one program and those it has started, whatever else plays. Windows does this since 2020.
fn sound_of(process: u32) -> Result<IAudioClient> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: process, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE },
        },
    };
    let blob = BLOB { cbSize: size_of_val(&params) as u32, pBlobData: &params as *const _ as *mut u8 };
    let inner = PROPVARIANT_0_0 { vt: VT_BLOB, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { blob } };
    // It must not be cleared: what it points to is ours.
    let asks = ManuallyDrop::new(PROPVARIANT { Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(inner) } });
    let (tx, done) = sync_channel(1);
    unsafe {
        let when: IActivateAudioInterfaceCompletionHandler = Activated(tx).into();
        let asked = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*asks), &when)?;
        done.recv_timeout(Duration::from_secs(3)).map_err(|_| Error::from(E_FAIL))?;
        let (mut went, mut client) = (HRESULT(0), None);
        asked.GetActivateResult(&mut went, &mut client)?;
        went.ok()?;
        client.ok_or(Error::from(E_FAIL))?.cast()
    }
}

/// Returns whether there was anything to follow.
fn follow(me: u32, to: &Player, guess: bool, post: &Post<f32>) -> Result<bool> {
    const RATE: u32 = 48_000;
    const STEP: Duration = Duration::from_millis(12);
    /// Smaller changes nobody sees.
    const FINE: f32 = 0.02;
    /// So often in a row without a sound: is it somebody else by now?
    const QUIET: u32 = 160;
    let e = enumerator()?;
    let Some(from) = source(&e, to, guess) else { return Ok(false) };
    let late = if from.bluetooth { to.late } else { Duration::ZERO };
    let f = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
    unsafe {
        let c = sound_of(from.process)?;
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, &f, None)?;
        let cap: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        let mut pulse = Pulse::new(RATE as f32);
        let mut waiting: VecDeque<(Instant, f32)> = VecDeque::new();
        let (mut told, mut quiet) = (0.0, 0u32);
        while LISTENING.load(Relaxed) == me {
            std::thread::sleep(STEP);
            let mut any = false;
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                for i in 0..n as usize {
                    let s = if silent { 0.0 } else { (*(p as *const f32).add(i * 2) + *(p as *const f32).add(i * 2 + 1)) / 2.0 };
                    any |= s != 0.0;
                    pulse.hear(s);
                }
                cap.ReleaseBuffer(n)?;
            }
            if !any {
                pulse.rest(STEP.as_secs_f32());
            }
            let now = Instant::now();
            waiting.push_back((now + late, pulse.level()));
            let mut due = None;
            while waiting.front().is_some_and(|w| w.0 <= now) {
                due = waiting.pop_front().map(|w| w.1);
            }
            if let Some(v) = due.map(|v| if v < FINE { 0.0 } else { v }) {
                if ((v - told).abs() >= FINE || v == 0.0 && told != 0.0) && LISTENING.load(Relaxed) == me {
                    told = v;
                    post(v);
                }
            }
            quiet = if any { 0 } else { quiet + 1 };
            if quiet >= QUIET {
                quiet = 0;
                if source(&e, to, guess).is_none_or(|s| s != from) {
                    break;
                }
            }
        }
        let _ = c.Stop();
    }
    Ok(true)
}

/// Lets through what lies around one pitch.
#[derive(Clone, Copy, Default)]
struct Filter {
    b0: f32,
    a1: f32,
    a2: f32,
    x: [f32; 2],
    y: [f32; 2],
}
impl Filter {
    fn new(low: f32, high: f32, rate: f32) -> Filter {
        let (mid, q) = ((low * high).sqrt(), (low * high).sqrt() / (high - low));
        let w = std::f32::consts::TAU * mid / rate;
        let (alpha, a0) = (w.sin() / (2.0 * q), 1.0 + w.sin() / (2.0 * q));
        Filter { b0: alpha / a0, a1: -2.0 * w.cos() / a0, a2: (1.0 - alpha) / a0, ..Default::default() }
    }
    fn pass(&mut self, x: f32) -> f32 {
        let y = self.b0 * (x - self.x[1]) - self.a1 * self.y[0] - self.a2 * self.y[1];
        (self.x, self.y) = ([x, self.x[0]], [y, self.y[0]]);
        y
    }
}
/// How loud one range is, compared with how loud it has been lately.
#[derive(Default)]
struct Range {
    filter: Filter,
    power: f32,
    usual: f32,
    /// How far its beats stand out, in dB.
    span: f32,
}
/// Turns sound into its beat. A tone that goes on is none, however loud, and a quiet song has as much of it as a loud one.
struct Pulse {
    /// The drum and the bass, and what lies above them for songs that have neither.
    ranges: [Range; 2],
    /// Samples until the next look, and how many there are from one to the next.
    left: u32,
    every: u32,
    rate: f32,
    out: f32,
}
impl Pulse {
    const EVERY: f32 = 0.01;
    /// Below this there is nothing to hear.
    const FAINT: f32 = -62.0;
    fn new(rate: f32) -> Pulse {
        let range = |low, high| Range { filter: Filter::new(low, high, rate), usual: Pulse::FAINT, span: Pulse::LEAST, ..Default::default() };
        let every = (rate * Pulse::EVERY) as u32;
        Pulse { ranges: [range(45.0, 130.0), range(150.0, 450.0)], left: every, every, rate, out: 0.0 }
    }
    /// A range that changes less than this has no beat, in dB.
    const LEAST: f32 = 4.0;
    fn hear(&mut self, s: f32) {
        // Long enough for the slowest wave not to look like a beat of its own.
        let soft = 1.0 / (0.022 * self.rate);
        for r in &mut self.ranges {
            let y = r.filter.pass(s);
            r.power += (y * y - r.power) * soft;
        }
        self.left -= 1;
        if self.left == 0 {
            self.left = self.every;
            self.look();
        }
    }
    fn look(&mut self) {
        /// How long it takes to get used to another loudness, in seconds.
        const USED: f32 = 0.7;
        let dt = Pulse::EVERY;
        let mut beats = [0.0; 2];
        let mut loud = [Pulse::FAINT; 2];
        for ((r, beat), loud) in self.ranges.iter_mut().zip(&mut beats).zip(&mut loud) {
            let db = (10.0 * r.power.max(1e-9).log10()).max(Pulse::FAINT);
            r.usual += (db - r.usual) * dt / USED;
            let over = db - r.usual;
            r.span = (r.span - 1.2 * dt).max(over.min(18.0)).max(Pulse::LEAST);
            *beat = if db > Pulse::FAINT { (over / r.span).clamp(0.0, 1.0) } else { 0.0 };
            *loud = r.usual;
        }
        // The bass leads, unless there is hardly any.
        let bass = ((loud[0] - loud[1] + 20.0) / 10.0).clamp(0.0, 1.0);
        let now = (beats[0] * bass).max(beats[1] * (1.0 - 0.6 * bass));
        // Up at once, down gently.
        self.out = now.max(self.out * (-dt / 0.17f32).exp());
    }
    /// Nothing came for a while.
    fn rest(&mut self, time: f32) {
        self.out *= (-time / 0.17).exp();
    }
    fn level(&self) -> f32 {
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: f32 = 48000.0;
    fn tone(hz: f32, t: f32) -> f32 {
        (std::f32::consts::TAU * hz * t).sin()
    }
    /// The level every 10 ms, after some seconds to get used to it.
    fn levels(sound: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut p = Pulse::new(RATE);
        (0..(8.0 * RATE) as usize)
            .filter_map(|i| {
                p.hear(sound(i as f32 / RATE));
                (i % 480 == 479 && i as f32 > 4.0 * RATE).then(|| p.level())
            })
            .collect()
    }
    /// A drum twice a second, over a bass that never stops.
    fn drum(t: f32) -> f32 {
        let since = t % 0.5;
        0.5 * tone(60.0, since) * (-since / 0.09).exp() + 0.05 * tone(82.0, t) + 0.08 * tone(330.0, t)
    }
    #[test]
    fn it_beats_with_the_drum_whatever_the_volume() {
        for volume in [1.0, 0.05] {
            let v = levels(|t| drum(t) * volume);
            for beat in v.as_chunks::<50>().0 {
                let (top, low) = (beat.iter().copied().fold(0.0, f32::max), beat.iter().copied().fold(1.0, f32::min));
                assert!(top > 0.7 && low < 0.3, "{volume}: {top} {low}");
            }
        }
    }
    #[test]
    fn a_song_without_drums_still_beats() {
        // A guitar.
        let v = levels(|t| 0.3 * tone(220.0, t) * (-(t % 0.6) / 0.15).exp());
        assert!(v.iter().copied().fold(0.0, f32::max) > 0.7 && v.iter().copied().fold(1.0, f32::min) < 0.3);
    }
    #[test]
    fn what_goes_on_and_on_is_no_beat() {
        for hz in [50.0, 90.0, 300.0] {
            let most = levels(|t| 0.6 * tone(hz, t)).into_iter().fold(0.0, f32::max);
            assert!(most < 0.15, "{hz} Hz: {most}");
        }
        assert!(levels(|_| 0.0).iter().all(|v| *v == 0.0));
    }
    #[test]
    fn the_volume_is_that_of_what_is_heard() {
        let way = |id: &str, passes_on, engine, peak| Way { id: id.into(), passes_on, engine, peak };
        let plain = [way("phones", false, 0, 0.5), way("screen", false, 2, 0.9)];
        assert_eq!(heard("", "phones", "", &plain), "phones", "without Sonar it is what Windows says");
        assert_eq!(heard("screen", "phones", "", &plain), "screen", "unless somebody chose");
        assert_eq!(heard("gone", "phones", "", &plain), "phones");
        let sonar = |phones, screen| [way("game", true, 0, 0.0), way("chat", true, 0, 0.0), way("screen", false, screen, 0.9), way("phones", false, phones, 0.1)];
        assert_eq!(heard("", "game", "", &sonar(2, 0)), "phones");
        assert_eq!(heard("", "game", "screen", &sonar(2, 1)), "phones", "what plays now goes first");
        assert_eq!(heard("", "game", "phones", &sonar(2, 2)), "phones", "no jumping back and forth");
        assert_eq!(heard("", "game", "phones", &sonar(0, 0)), "phones", "between two sounds");
        assert_eq!(heard("", "game", "", &sonar(0, 0)), "game", "nothing to go by");
        assert_eq!(heard("", "game", "gone", &sonar(0, 0)), "game");
        assert_eq!(heard("", "", "", &[]), "");
        assert!(is_virtual("SteelSeries Sonar - Gaming (SteelSeries Sonar Virtual Audio Device)") && !is_virtual("Altavoces (Realtek(R) Audio)"));
        assert!(is_engine(r"C:\Windows\System32\audiodg.exe") && !is_engine("") && !is_engine(r"C:\audiodg\a.exe"));
    }
    #[test]
    fn the_program_behind_a_player_is_found() {
        let s = |exe: &str, playing| Session { exe: exe.into(), volume: 1.0, muted: false, playing };
        let (fox, chat, tune) = (r"C:\Fox\firefox.exe", r"C:\Discord\Discord.exe", r"C:\Spotify\Spotify.exe");
        let all = [s(chat, true), s(fox, true), s(tune, false), s("", true)];
        assert_eq!(maker("308046B0AF4A39CB", &[fox.to_uppercase()], &all), Some(fox), "by the program");
        assert_eq!(maker("Firefox", &[], &all), Some(fox), "by its name");
        assert_eq!(maker("308046B0AF4A39CB", &[], &all), None, "two could be meant");
        assert_eq!(maker("308046B0AF4A39CB", &[], &[s(fox, true), s(tune, false), s("", true)]), Some(fox), "it is the only one");
        assert_eq!(maker("x", &[tune.into()], &all), Some(tune), "silent for a moment");
        assert_eq!(maker("x", &[], &[]), None);
    }
    /// Plays silence, so nothing is to be heard, and changes only the volume of this program.
    #[test]
    #[ignore = "needs an output"]
    fn one_program_gets_softer_and_the_pc_does_not() {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data".to_vec();
        wav.extend(80_000u32.to_le_bytes());
        wav.extend([128u8; 80_000]);
        let size = wav.len() as u32 - 8;
        wav[4..8].copy_from_slice(&size.to_le_bytes());
        unsafe { PlaySoundW(PCWSTR(wav.as_ptr() as _), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) }.unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let (tx, heard) = channel();
        let to = start(std::sync::Arc::new(move |s: Sound| drop(tx.send(s))));
        let next = || heard.recv_timeout(Duration::from_secs(3)).unwrap();
        let first = next();
        let me = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let turn = |by| to.send(Cmd::App { app: "somebody".into(), exes: vec![me.clone()], by }).unwrap();
        let mut last = 0.0;
        for (by, n) in [(100, 1), (-30, 2), (100, 3)] {
            turn(by);
            let now = std::iter::repeat_with(next).find(|s| s.turned.0 == n).unwrap();
            let (exe, volume) = now.turned.1.expect("found");
            assert!(exe.eq_ignore_ascii_case(&me));
            assert_eq!((now.volume, now.muted), (first.volume, first.muted), "the PC stays as loud as it was");
            if n == 2 {
                assert!((volume - 0.7).abs() < 0.01, "{volume}");
            }
            last = volume;
        }
        assert_eq!(last, 1.0);
        // Every output can be the one that is meant, and is only looked at here.
        for d in &first.devices {
            to.send(Cmd::Control(d.id.clone())).unwrap();
            let volume = std::iter::from_fn(|| heard.recv_timeout(Duration::from_millis(300)).ok()).last().map(|s| s.volume);
            println!("{} {volume:?}", d.name);
        }
        unsafe {
            let e = enumerator().unwrap();
            let mut all = first.devices.clone();
            all.iter_mut().filter(|d| d.id == first.device).for_each(|d| d.name = "Sonar".into());
            let at = std::time::Instant::now();
            let ways = ways(&e, &all, &first.device);
            println!("{:?}, heard on {}", at.elapsed(), super::heard("", &first.device, "", &ways));
            let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
        }
    }
    #[test]
    fn steps_end_at_both_ends() {
        assert_eq!((stepped(0.456, 2), stepped(0.99, 4), stepped(0.01, -4)), (0.48, 1.0, 0.0));
    }
}
