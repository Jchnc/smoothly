//! Everything a click can mean.
use smoothly_core::settings::Alerts;

/// The panels, each belonging to an island. One is open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Start,
    Music,
    Performance,
    Ai,
    Controls,
    Calendar,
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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    /// Takes the click and does nothing.
    Nothing,
    Toggle(Panel),
    // Apps and windows.
    App(String),
    Window(isize),
    CloseWindow(isize),
    Launch(String),
    /// A file, a folder or an address.
    Open(String),
    Pin(String),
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
    Alerts(Alerts),
    // Calendar.
    Month(i32),
    Today,
    /// Show the conversation of an agent.
    Agent(String),
}
