//! Everything a click can mean.
use smoothly_core::settings::{Alerts, Feel, GlassKind, Island, Language};

/// The panels, each belonging to an island. One is open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Start,
    Music,
    Performance,
    Ai,
    Controls,
    Calendar,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch {
    Bluetooth,
    DoNotDisturb,
    NightLight,
    Microphone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PowerAct {
    Lock,
    Ask,
    Cancel,
    Sleep,
    Restart,
    ShutDown,
}

/// A setting that is a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Knob {
    Radius,
    Gap,
    Tint,
    Size,
}
/// A setting that is one of a few, or that is on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    Accent(u32),
    Glass(GlassKind),
    Feel(Feel),
    Alerts(Alerts),
    H24(bool),
    Language(Language),
    WinKey,
    AltTab,
    VolumeKeys,
    Autostart,
    /// On the screen where it is chosen.
    Island(Island),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    Toggle(Panel),
    // Apps and windows.
    App(String),
    Window(isize),
    CloseWindow(isize),
    Launch(String),
    /// A file, a folder or an address.
    Open(String),
    Pin(String),
    /// Start it again beside what is open.
    Another(String),
    Admin(String),
    CloseApp(String),
    TaskManager,
    Quit,
    // Search.
    Field,
    Result(usize),
    // Music and timer.
    Play,
    Next,
    Previous,
    Seek,
    TimerMinutes,
    TimerStart,
    TimerPause,
    TimerStop,
    // Sound and light.
    Volume,
    Mute,
    AppVolume(String),
    Output,
    Brightness(isize),
    PickScreen(isize),
    AllScreens,
    Switch(Switch),
    Tray(usize),
    Power(PowerAct),
    // Notifications.
    Note(u32),
    Dismiss(u32),
    Copy(u32),
    ClearNotes,
    // Settings.
    Turn(Knob),
    Choose(Choice),
    // Calendar.
    Month(i32),
    Today,
    /// Show the conversation of an agent.
    Agent(String),
}
