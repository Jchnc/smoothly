//! Everything a click can mean.
use smoothly_core::settings::{Alerts, Align, Badge, Edge, Feel, Frame, GlassKind, Glimpse, Island, Language, Outline, Pace, Perch, Spot, Stat, Tool, Turns, Which, Work};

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
    /// Of the keyboard.
    Language,
    Tools,
    Calendar,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch {
    Wifi,
    Airplane,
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

/// What a picture or a film is taken of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shot {
    #[default]
    Area,
    Window,
    Screen,
}
/// What unfolds in a panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fold {
    Network,
    Outputs,
    Mixer,
    Timer,
}
/// The pages of the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Look,
    /// Where the bar is, and how large.
    Place,
    Islands,
    Apps,
    Music,
    Performance,
    Tools,
    Notices,
    Rest,
    Hide,
    /// Those of all apps.
    Windows,
    System,
}

/// A setting that is a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Knob {
    Radius,
    Gap,
    Tint,
    Size,
    /// How long something has to take to be shown.
    TaskAfter,
    /// How long nobody has to be there, and how much darker the bar is then.
    RestAfter,
    RestDim,
    CoverReach,
    CoverLate,
    LyricsLater,
    /// How near the pointer has to come, and how long the bar stays without it.
    HideReach,
    HideAfter,
}
/// A setting that is one of a few, or that is on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Choice {
    Accent(u32),
    Glass(GlassKind),
    Feel(Feel),
    Pace(Pace),
    /// Where along its edge the bar of that screen is.
    Align(Align),
    /// Whether the app in front has its name on the bar.
    AppName,
    Marquee,
    Alerts(Alerts),
    Badges(Badge),
    H24(bool),
    Language(Language),
    WinKey,
    AltTab,
    VolumeKeys,
    Autostart,
    /// New versions come by themselves.
    Updates,
    /// Whose volume the wheel over the music changes.
    Turns(Turns),
    /// A number of the performance island.
    Stat(Stat),
    /// Seconds a notification stays.
    Stay(u8),
    /// On the screen the settings are about.
    Island(Island),
    TasksOn,
    TasksPlace(Spot),
    TasksShow(Work),
    TasksDone,
    RestOn,
    RestShow(Glimpse),
    RestScreens(Which),
    RestVideo,
    RestOled,
    CoverOn,
    CoverGames,
    CoverBattery,
    LyricsPanel,
    LyricsIsland,
    LyricsPinned,
    LyricsNext(bool),
    LyricsPlace(Perch),
    /// Not there: wherever the music is.
    LyricsScreen(Option<isize>),
    HideOn,
    HideScreens(Which),
    HideNotices,
    /// Whether those that are pinned are on the bar.
    ToolsWide(bool),
    ToolPin(Tool),
    ToolKeys,
    ToolSave,
    WindowsOn,
    WindowsFrame(Frame),
    WindowsOutline(Outline),
    WindowsFloat(bool),
    /// The look of the design.
    UsualLook,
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
    /// What the icon of that app says of what has not been read: the next way.
    Badge(String),
    /// Start it again beside what is open.
    Another(String),
    Admin(String),
    CloseApp(String),
    TaskManager,
    /// Go to what takes a while.
    Jobs,
    /// Hide all windows, or bring them back.
    Desktop,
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
    /// To the window that plays, and the tab in it.
    Source,
    /// Show the words of the song, or hide them.
    Lyrics,
    /// Let them stay in sight, or no longer.
    LyricsPin,
    /// The user knows what that sends to whom, and wants it or not.
    LyricsAgree(bool),
    /// Look for them once more, or although it does not look like a song.
    LyricsFind,
    /// Go to where this line is sung.
    Line(usize),
    TimerMinutes,
    TimerStart,
    TimerPause,
    TimerStop,
    // Sound and light.
    Volume,
    Mute,
    AppVolume(String),
    /// Whose volume the volume is. Empty: that of the output that is heard.
    VolumeOf(String),
    AppMute(String),
    /// The output with this id.
    Output(String),
    Fold(Fold),
    Brightness(isize),
    PickScreen(isize),
    AllScreens,
    Switch(Switch),
    /// Join this network, or ask for its password.
    Wifi(String),
    /// Leave the network there is. Then the cable is used, if there is one.
    LeaveWifi,
    /// With the password that was typed.
    JoinWifi,
    /// No password after all.
    CancelWifi,
    /// Show what was typed, or hide it again.
    Peek,
    /// Type with this layout.
    Layout(isize),
    Tray(usize),
    Power(PowerAct),
    // Tools.
    Tool(Tool),
    Shot(Shot),
    /// Stay awake for so many minutes, or until this is asked for again.
    Awake(Option<u32>),
    /// Look for a code on the screens, or make one of what was copied.
    ReadCode,
    MakeCode,
    /// Take what this tool brought last once more.
    Recent(Tool),
    /// Draw on the last capture.
    Draw,
    // Notifications.
    Note(u32),
    /// Show the file it is about in its folder.
    Reveal(u32),
    Dismiss(u32),
    Copy(u32),
    ClearNotes,
    // Settings.
    Turn(Knob),
    Choose(Choice),
    Tab(Tab),
    /// Everything on that page as it was at first.
    Usual(Tab),
    /// Open the settings on this page.
    Settings(Tab),
    /// Make one piece of glass of two neighbours on a screen, or two of one.
    Join(isize, Island, Island),
    /// Give an island glass of its own.
    Split(isize, Island),
    /// All that share their glass with this one get their own.
    Scatter(isize, Island),
    /// Take an island off the bar of a screen.
    TakeOff(isize, Island),
    /// Whose islands the settings are about.
    SettingsFor(isize),
    /// Stand the bar of a screen on that edge of it.
    Dock(isize, Edge),
    EditSettings,
    /// Look for a new version, or change to the one that is ready.
    Update,
    // Calendar.
    Month(i32),
    /// The days. The wheel turns the months there.
    Days,
    Today,
    /// Show the conversation of an agent.
    Agent(String),
}
