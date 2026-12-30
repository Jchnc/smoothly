//! The icons of the shell: one hand, one line width, drawn on a grid of 24.
use smoothly_compose::{Painter, Path};
use smoothly_core::color::Color;
use smoothly_core::Rect;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

enum Stroke {
    Line(&'static str),
    /// Filled as well, for the signs of a player.
    Solid(&'static str),
    Thick(&'static str, f32),
}
use Stroke::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Search,
    Previous,
    Next,
    Pause,
    Play,
    Timer,
    Settings,
    Lock,
    Power,
    Volume,
    Sun,
    Network,
    Bluetooth,
    Bell,
    Moon,
    Microphone,
    Agent,
    Folder,
    Web,
    Chat,
    Terminal,
    Code,
    Music,
    Document,
    Calculator,
    Close,
    Left,
    Right,
    Muted,
    Picture,
    Headphones,
    Warm,
    Burst,
    Hexagon,
    Check,
    Clock,
    Speaker,
    Film,
    Game,
    Wifi,
    /// The same with fewer waves.
    WifiLow,
    WifiMiddle,
    Plane,
    Eye,
    Offline,
    MicrophoneOff,
    Pin,
    Plus,
    Shield,
    Pulse,
    Corner,
    Spacing,
    Size,
    Scene,
    Up,
    Down,
    Mixer,
    Drop,
    Apps,
    Glass,
    Motion,
    Key,
    Language,
    Bar,
    Heat,
    Disk,
    Gear,
    Link,
    Cut,
    Label,
    Desktop,
    Download,
    Tools,
    Area,
    Window,
    Record,
    Text,
    Pick,
    Rule,
    Zoom,
    Qr,
    Cup,
    Brush,
    /// To where it is.
    Go,
    Lyrics,
    Unreached,
}

impl Icon {
    #[rustfmt::skip]
    fn strokes(self) -> &'static [Stroke] {
        match self {
            Icon::Search => &[Line("M4.5 11a6.5 6.5 0 1 1 13 0a6.5 6.5 0 1 1 -13 0z"), Line("M16 16l4.5 4.5")],
            Icon::Previous => &[Solid("M18 6v12l-9-6zM6 6v12")],
            Icon::Next => &[Solid("M6 6v12l9-6zM18 6v12")],
            Icon::Pause => &[Thick("M9 6v12M15 6v12", 3.4)],
            Icon::Play => &[Solid("M8 5.5v13l11-6.5z")],
            Icon::Timer => &[Line("M5 13.5a7 7 0 1 1 14 0a7 7 0 1 1 -14 0z"), Line("M12 10v3.5l2 2M9.5 3h5")],
            Icon::Settings => &[Line("M4 7h9M17 7h3M4 17h3M11 17h9"), Line("M12.8 7a2.2 2.2 0 1 1 4.4 0a2.2 2.2 0 1 1 -4.4 0z"), Line("M6.8 17a2.2 2.2 0 1 1 4.4 0a2.2 2.2 0 1 1 -4.4 0z")],
            Icon::Gear => &[Line("M5.8 12a6.2 6.2 0 1 1 12.4 0a6.2 6.2 0 1 1 -12.4 0z"), Line("M9.6 12a2.4 2.4 0 1 1 4.8 0a2.4 2.4 0 1 1 -4.8 0z"), Thick("M12 5.4V3.6M12 20.4v-1.8M5.4 12H3.6M20.4 12h-1.8M7.33 7.33L6.06 6.06M17.94 17.94l-1.27 -1.27M16.67 7.33l1.27 -1.27M6.06 17.94l1.27 -1.27", 2.6)],
            Icon::Lock => &[Line("M8 11h8a2.5 2.5 0 0 1 2.5 2.5v4a2.5 2.5 0 0 1 -2.5 2.5h-8a2.5 2.5 0 0 1 -2.5 -2.5v-4a2.5 2.5 0 0 1 2.5 -2.5z"), Line("M8.5 11V8a3.5 3.5 0 017 0v3")],
            Icon::Power => &[Line("M12 3.5V12M7 6.8a7.5 7.5 0 1010 0")],
            Icon::Volume => &[Line("M4 10v4h3.5L12 18V6L7.5 10zM15.5 9.5a4 4 0 010 5M18 7a7.5 7.5 0 010 10")],
            Icon::Sun => &[Line("M8.2 12a3.8 3.8 0 1 1 7.6 0a3.8 3.8 0 1 1 -7.6 0z"), Line("M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2M6 6l1.4 1.4M16.6 16.6L18 18M18 6l-1.4 1.4M7.4 16.6L6 18")],
            Icon::Network => &[Line("M10.2 3.5h3.6a1.2 1.2 0 0 1 1.2 1.2v2.6a1.2 1.2 0 0 1 -1.2 1.2h-3.6a1.2 1.2 0 0 1 -1.2 -1.2v-2.6a1.2 1.2 0 0 1 1.2 -1.2z"), Line("M4.7 15.5h3.6a1.2 1.2 0 0 1 1.2 1.2v2.6a1.2 1.2 0 0 1 -1.2 1.2h-3.6a1.2 1.2 0 0 1 -1.2 -1.2v-2.6a1.2 1.2 0 0 1 1.2 -1.2z"), Line("M15.7 15.5h3.6a1.2 1.2 0 0 1 1.2 1.2v2.6a1.2 1.2 0 0 1 -1.2 1.2h-3.6a1.2 1.2 0 0 1 -1.2 -1.2v-2.6a1.2 1.2 0 0 1 1.2 -1.2z"), Line("M12 8.5V12M6.5 15.5V12h11v3.5")],
            Icon::Bluetooth => &[Line("M7 7.5l10 9-5 4.5V3l5 4.5-10 9")],
            Icon::Bell => &[Line("M6 16.5V11a6 6 0 0112 0v5.5l1.5 1.5h-15zM10 20.5h4")],
            Icon::Moon => &[Line("M19.5 14.5A8 8 0 119.5 4.5a6.5 6.5 0 0010 10z")],
            Icon::Microphone => &[Line("M12 3.5h0a3 3 0 0 1 3 3v5a3 3 0 0 1 -3 3h0a3 3 0 0 1 -3 -3v-5a3 3 0 0 1 3 -3z"), Line("M5.5 11.5a6.5 6.5 0 0013 0M12 18v3")],
            Icon::Agent => &[Line("M8 8h8a3.5 3.5 0 0 1 3.5 3.5v4a3.5 3.5 0 0 1 -3.5 3.5h-8a3.5 3.5 0 0 1 -3.5 -3.5v-4a3.5 3.5 0 0 1 3.5 -3.5z"), Line("M12 8V4.5M9 13v1.5M15 13v1.5")],
            Icon::Folder => &[Line("M3.5 7a2 2 0 012-2H10l2 2.5h6.5a2 2 0 012 2V17a2 2 0 01-2 2h-13a2 2 0 01-2-2z")],
            Icon::Web => &[Line("M4 12a8 8 0 1 1 16 0a8 8 0 1 1 -16 0z"), Line("M8.8 12a3.2 3.2 0 1 1 6.4 0a3.2 3.2 0 1 1 -6.4 0z"), Line("M12 8.8h7.3M9.3 13.7L5.6 7.4M14.7 13.7L11 20")],
            Icon::Chat => &[Line("M5 6.5h14v9.5h-7l-4 3.5V16H5z")],
            Icon::Terminal => &[Line("M5 8l4 4-4 4M12.5 16.5H19")],
            Icon::Code => &[Line("M9 7l-5 5 5 5M15 7l5 5-5 5")],
            Icon::Music => &[Line("M9 17V6l10-2v11"), Line("M4 17a2.5 2.5 0 1 1 5 0a2.5 2.5 0 1 1 -5 0z"), Line("M14 15a2.5 2.5 0 1 1 5 0a2.5 2.5 0 1 1 -5 0z")],
            Icon::Document => &[Line("M7 3.5h7l4 4v13H7zM10 12h5M10 16h5")],
            Icon::Calculator => &[Line("M8 3.5h8a2.5 2.5 0 0 1 2.5 2.5v12a2.5 2.5 0 0 1 -2.5 2.5h-8a2.5 2.5 0 0 1 -2.5 -2.5v-12a2.5 2.5 0 0 1 2.5 -2.5z"), Line("M9 8h6M9 12.5h0.01M12 12.5h0.01M15 12.5h0.01M9 16.5h0.01M12 16.5h0.01M15 16.5h0.01")],
            Icon::Close => &[Line("M7 7l10 10M17 7L7 17")],
            Icon::Left => &[Line("M14 7l-5 5 5 5")],
            Icon::Right => &[Line("M10 7l5 5-5 5")],
            Icon::Muted => &[Line("M4 10v4h3.5L12 18V6L7.5 10zM16 10l4.5 4.5M20.5 10L16 14.5")],
            Icon::Picture => &[Line("M6.5 5h11a2.5 2.5 0 0 1 2.5 2.5v9a2.5 2.5 0 0 1 -2.5 2.5h-11a2.5 2.5 0 0 1 -2.5 -2.5v-9a2.5 2.5 0 0 1 2.5 -2.5z"), Line("M5 17l5-5 3 3 2.5-2.5L19 16"), Line("M14 9.5a1 1 0 1 1 2 0a1 1 0 1 1 -2 0z")],
            Icon::Headphones => &[Line("M5 15v-3a7 7 0 0114 0v3M5 14.5h2.5V19H6a1 1 0 01-1-1zM19 14.5h-2.5V19H18a1 1 0 001-1z")],
            Icon::Warm => &[Line("M4.5 12a7.5 7.5 0 1 1 15 0a7.5 7.5 0 1 1 -15 0z"), Line("M12 4.5v15M12 8h6M12 12h7.5M12 16h6")],
            Icon::Burst => &[Line("M12 4v16M5 8l14 8M19 8L5 16")],
            Icon::Hexagon => &[Line("M12 3.5l7.4 4.25v8.5L12 20.5l-7.4-4.25v-8.5z")],
            Icon::Check => &[Line("M5.5 12.5l4.5 4.5 9-10")],
            Icon::Clock => &[Line("M4 12a8 8 0 1 1 16 0a8 8 0 1 1 -16 0z"), Line("M12 7.5V12l3 2")],
            Icon::Speaker => &[Line("M9 3.5h6a2.5 2.5 0 0 1 2.5 2.5v12a2.5 2.5 0 0 1 -2.5 2.5h-6a2.5 2.5 0 0 1 -2.5 -2.5v-12a2.5 2.5 0 0 1 2.5 -2.5z"), Line("M9 14.5a3 3 0 1 1 6 0a3 3 0 1 1 -6 0z"), Line("M12 7.5h0.01")],
            Icon::Film => &[Line("M6.5 5h11a2.5 2.5 0 0 1 2.5 2.5v9a2.5 2.5 0 0 1 -2.5 2.5h-11a2.5 2.5 0 0 1 -2.5 -2.5v-9a2.5 2.5 0 0 1 2.5 -2.5z"), Solid("M10.5 9.5v5l4-2.5z")],
            Icon::Game => &[Line("M7.5 7.5h9a4.5 4.5 0 0 1 4.4 5.4l-0.7 3.5a2.3 2.3 0 01-4 1L14.5 15.5h-5l-1.7 1.9a2.3 2.3 0 01-4-1l-0.7-3.5a4.5 4.5 0 0 1 4.4-5.4zM8.5 10v3M7 11.5h3M16 11.5h0.01")],
            Icon::Wifi => &[Line("M3.5 9.5a12.500 12.500 0 0117 0M6.500 13a8 8 0 0111 0M9.500 16.300a3.700 3.700 0 015 0"), Solid("M11.4 19a0.6 0.6 0 1 1 1.2 0a0.6 0.6 0 1 1 -1.2 0z")],
            Icon::WifiLow => &[Line("M9.5 16.3a3.7 3.7 0 015 0"), Solid("M11.4 19a0.6 0.6 0 1 1 1.2 0a0.6 0.6 0 1 1 -1.2 0z")],
            Icon::WifiMiddle => &[Line("M6.5 13a8 8 0 0111 0M9.5 16.3a3.7 3.7 0 015 0"), Solid("M11.4 19a0.6 0.6 0 1 1 1.2 0a0.6 0.6 0 1 1 -1.2 0z")],
            Icon::Plane => &[Line("M12 3.5c1 0 1.6 1.2 1.6 2.7v3.6l6.9 4.2v2l-6.9-2.2v3.900l2.200 1.600v1.400l-3.800-1.100-3.800 1.100v-1.400l2.200-1.600v-3.900L3.500 16v-2l6.900-4.200V6.200c0-1.500 .6-2.700 1.600-2.700z")],
            Icon::Eye => &[Line("M3.500 12c2.500-4.300 5.300-6.200 8.500-6.200s6 1.900 8.500 6.200c-2.500 4.300-5.300 6.200-8.500 6.200S6 16.300 3.500 12z"), Line("M9.400 12a2.600 2.600 0 1 1 5.200 0a2.600 2.600 0 1 1 -5.200 0z")],
            Icon::Offline => &[Line("M4 12a8 8 0 1 1 16 0a8 8 0 1 1 -16 0z"), Line("M6.500 6.500l11 11")],
            Icon::MicrophoneOff => &[Line("M9 8.500V11.500a3 3 0 005 2.200M15 10.500V6.500a3 3 0 00-5.600-1.500M5.500 11.500a6.500 6.500 0 0010.500 5.100M18.500 11.500a6.500 6.500 0 01-.6 2.700M12 18v3M5 4l14 16")],
            Icon::Pin => &[Line("M9 4h6l-.7 5.500 3 3.500H6.700l3-3.500zM12 13v7")],
            Icon::Plus => &[Line("M12 5.500v13M5.500 12h13")],
            Icon::Shield => &[Line("M12 3.500l7 2.500v5.500c0 4.500-3 7.500-7 9c-4-1.500-7-4.500-7-9V6z")],
            Icon::Pulse => &[Line("M3.500 12h4l2.500-6.500 4 13 2.500-6.500h4")],
            Icon::Corner => &[Line("M4.500 19.500V13a8.500 8.500 0 018.500-8.500h6.500")],
            Icon::Spacing => &[Line("M5 5v14M19 5v14M9 12h6")],
            Icon::Size => &[Line("M14 4.500h5.500V10M10 19.500H4.500V14M19.500 4.500l-6 6M4.500 19.500l6-6")],
            Icon::Scene => &[Line("M12 3.500l2.200 6.300 6.300 2.200-6.300 2.200L12 20.500l-2.200-6.300L3.500 12l6.300-2.200z")],
            Icon::Heat => &[Line("M10 13.500V6a2 2 0 0 1 4 0v7.500a4 4 0 1 1 -4 0z"), Solid("M10.500 17a1.500 1.500 0 1 1 3 0a1.500 1.500 0 1 1 -3 0z")],
            Icon::Disk => &[Line("M6.500 5h11l2.500 8.500v3a2.500 2.500 0 0 1 -2.500 2.500h-11a2.500 2.500 0 0 1 -2.500 -2.500v-3zM4 13.500h16M16.500 16.300h0.01M13.500 16.300h0.01")],
            Icon::Up => &[Line("M7 14.500l5-5 5 5")],
            Icon::Down => &[Line("M7 9.500l5 5 5-5")],
            Icon::Mixer => &[Line("M6 4v8.500M6 17v3M12 4v3M12 11.500V20M18 4v7.500M18 16v4"), Line("M3.800 14.800a2.200 2.200 0 1 1 4.400 0a2.200 2.200 0 1 1 -4.400 0z"), Line("M9.800 9.200a2.200 2.200 0 1 1 4.400 0a2.200 2.200 0 1 1 -4.400 0z"), Line("M15.800 13.800a2.200 2.200 0 1 1 4.400 0a2.200 2.200 0 1 1 -4.400 0z")],
            Icon::Drop => &[Line("M12 3.500c3.500 4 6 6.800 6 10a6 6 0 0 1 -12 0c0-3.200 2.500-6 6-10z")],
            Icon::Apps => &[Line("M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z")],
            Icon::Glass => &[Line("M4 9.500a5.500 5.500 0 1 1 11 0a5.500 5.500 0 1 1 -11 0z"), Line("M9 14.500a5.500 5.500 0 1 1 11 0a5.500 5.500 0 1 1 -11 0z")],
            Icon::Motion => &[Line("M3.500 15c2.500 0 2.500-7 5-7s2.500 9 5 9 2.500-5 4-5 1.500 2 3 2")],
            Icon::Key => &[Line("M5.500 6.500h13a2 2 0 0 1 2 2v7a2 2 0 0 1 -2 2h-13a2 2 0 0 1 -2 -2v-7a2 2 0 0 1 2 -2z"), Line("M8 14.500h8M7.500 10h0.01M10.500 10h0.01M13.500 10h0.01M16.500 10h0.01")],
            Icon::Language => &[Line("M4 12a8 8 0 1 1 16 0a8 8 0 1 1 -16 0z"), Line("M4 12h16M12 4c5 4.500 5 11.500 0 16M12 4c-5 4.500-5 11.500 0 16")],
            Icon::Link => &[Line("M10 14a4 4 0 0 0 6 .4l2.6-2.6a4 4 0 0 0-5.700-5.700L11.500 7.500"), Line("M14 10a4 4 0 0 0-6-.4l-2.600 2.600a4 4 0 0 0 5.700 5.700l1.400-1.400")],
            Icon::Cut => &[Line("M9 5.500H6.500a3 3 0 0 0-3 3v7a3 3 0 0 0 3 3H9M15 5.500h2.500a3 3 0 0 1 3 3v7a3 3 0 0 1-3 3H15M12 4v3M12 10.500v3M12 17v3")],
            Icon::Label => &[Line("M5 7.500V5h14v2.500M12 5v14M9.500 19h5")],
            Icon::Desktop => &[Line("M5.500 4.500h13a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-13a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2z"), Line("M8.500 20h7")],
            Icon::Download => &[Line("M12 4v11M7 10.500l5 5 5-5M5 19.500h14")],
            Icon::Tools => &[Line("M14.800 6.200a4.300 4.300 0 0 0 -5.600 5.500L4.300 16.600a2.100 2.100 0 0 0 3 3l4.900-4.900a4.300 4.300 0 0 0 5.600-5.600L15 11.900 12.100 9z")],
            Icon::Area => &[Line("M4.500 8.500v-2a2 2 0 0 1 2 -2h2M15.500 4.500h2a2 2 0 0 1 2 2v2M19.500 15.500v2a2 2 0 0 1 -2 2h-2M8.500 19.500h-2a2 2 0 0 1 -2 -2v-2M11 4.500h2M11 19.500h2M4.500 11v2M19.500 11v2")],
            Icon::Window => &[Line("M6 5h12a2 2 0 0 1 2 2v10a2 2 0 0 1 -2 2H6a2 2 0 0 1 -2 -2V7a2 2 0 0 1 2 -2zM4 9h16")],
            Icon::Record => &[Line("M4 12a8 8 0 1 1 16 0a8 8 0 1 1 -16 0z"), Solid("M9.500 12a2.500 2.500 0 1 1 5 0a2.500 2.500 0 1 1 -5 0z")],
            Icon::Text => &[Line("M4.500 8V6a1.500 1.500 0 0 1 1.500 -1.500h2M16 4.500h2a1.500 1.500 0 0 1 1.500 1.500v2M19.500 16v2a1.500 1.500 0 0 1 -1.500 1.500h-2M8 19.500H6a1.500 1.500 0 0 1 -1.500 -1.500v-2M8.500 9.500V8.500h7v1M12 8.500v7M10.500 15.500h3")],
            Icon::Pick => &[Line("M13.500 6.500l4 4M12 8l4 4M14.500 9.500l3-3a1.900 1.900 0 0 0 -2.700 -2.700l-3 3M13 9L5.500 16.500 4.500 19.500l3-1L15 11")],
            Icon::Rule => &[Line("M4 15.500L15.500 4l4.500 4.500L8.500 20zM7 12.500l1.800 1.800M9.800 9.700l2.700 2.700M12.600 6.900l1.800 1.800")],
            Icon::Zoom => &[Line("M4.500 11a6.500 6.500 0 1 1 13 0a6.500 6.500 0 1 1 -13 0zM16 16l4.500 4.500M11 8.500v5M8.500 11h5")],
            Icon::Qr => &[Line("M4.500 4.500h5.500v5.500H4.500zM14 4.500h5.500v5.500H14zM4.500 14h5.500v5.500H4.500zM14 14h2v2h-2zM19 14v2M14 19.500h2M18.500 18.500h1v1h-1z")],
            Icon::Cup => &[Line("M5 9.500h11v5a4.500 4.500 0 0 1 -4.500 4.500h-2A4.500 4.500 0 0 1 5 14.500zM16 11h1.500a2 2 0 0 1 0 4.500H16M8.500 4v2M12.500 4v2")],
            Icon::Go => &[Line("M13.5 5H19v5.5M19 5l-7.5 7.5"), Line("M18 14.500v2a2.500 2.500 0 0 1 -2.500 2.500h-8a2.500 2.500 0 0 1 -2.500 -2.500v-8a2.500 2.500 0 0 1 2.500 -2.500h2")],
            Icon::Lyrics => &[Line("M5 6h14M5 10.5h9M5 15h12M5 19.5h6")],
            Icon::Unreached => &[Line("M4 4l16 16M8.5 15.5a5 5 0 0 1 6.5 -0.4M5.5 12.2a9.5 9.5 0 0 1 4 -2.3M13.5 9.6a9.5 9.5 0 0 1 5 2.6M12 19h0.01")],
            Icon::Brush => &[Line("M5 19.500l1-4L16.500 5a2 2 0 0 1 3 3L9 18.500zM14.500 7l3 3")],
            Icon::Bar => &[Line("M5.500 14.500h13a2.500 2.500 0 0 1 0 5h-13a2.500 2.500 0 0 1 0 -5z"), Line("M4 5h16M4 9.500h9")],
        }
    }
}

/// Lines are this wide on a grid of 24, whatever the size of the icon.
const WIDTH: f32 = 1.6;

type Parsed = Rc<Vec<(Path, bool, f32)>>;
thread_local! {
    static PARSED: RefCell<HashMap<Icon, Parsed>> = RefCell::default();
}
fn parsed(i: Icon) -> Parsed {
    PARSED.with_borrow_mut(|all| {
        let read = |s: &Stroke| match s {
            Line(d) => (Path::parse(d), false, WIDTH),
            Solid(d) => (Path::parse(d), true, WIDTH),
            Thick(d, w) => (Path::parse(d), false, *w),
        };
        all.entry(i).or_insert_with(|| Rc::new(i.strokes().iter().map(read).collect())).clone()
    })
}

/// Draw it `size` large in the middle of `a`.
pub fn draw(p: &Painter, i: Icon, a: Rect, size: f32, col: Color) {
    let k = size / 24.0;
    let b = a.center(size, size);
    for (path, solid, width) in parsed(i).iter() {
        if *solid {
            p.fill_path(path, (b.x, b.y), k, col);
        }
        // Small icons keep lines that can be seen.
        p.stroke_path(path, (b.x, b.y), k, (width * k).max(1.15), col);
    }
}
