//! Everything a click can mean.
use smoothly_core::settings::{Alerts, Feel, GlassKind, Island, Language, Stat};

/// The panels, each belonging to an island. One is open at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    Start,
    Music,
    Performance,
    Ai,
    Controls,
    /// Programs that work in the background.
    Tray,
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
    Hibernate,
    SignOut,
    Restart,
    ShutDown,
}

/// What unfolds under the volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fold {
    Outputs,
    Mixer,
}
/// The pages of the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Look,
    Bar,
    Notices,
    System,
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
    /// A number of the performance island.
    Stat(Stat),
    /// Seconds a notification stays.
    Stay(u8),
    /// On the screen the settings are about.
    Island(Island),
    /// The look of the design.
    UsualLook,
    /// The islands of the design, in their order.
    UsualBar,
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
    /// With the rights of an administrator, or without.
    Terminal(bool),
    Quit,
    // Search.
    Field,
    Result(usize),
    AllApps,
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
    AppMute(String),
    /// The output with this id.
    Output(String),
    Fold(Fold),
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
    Tab(Tab),
    /// Whose islands the settings are about.
    SettingsFor(isize),
    EditSettings,
    // Calendar.
    Month(i32),
    Today,
    /// Show the conversation of an agent.
    Agent(String),
}
