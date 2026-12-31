//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agents;
pub mod bluetooth;
pub mod bubble;
pub mod calc;
pub mod codes;
pub mod commands;
pub mod custom;
pub mod date;
pub mod edit;
pub mod flow;
pub mod follow;
pub mod frames;
pub mod habits;
pub mod hush;
pub mod i18n;
pub mod jobs;
pub mod keyboard;
pub mod layout;
pub mod looks;
pub mod lyrics;
pub mod night;
pub mod removal;
pub mod search;
pub mod settings;
pub mod store;
pub mod sun;
pub mod tabs;
pub mod tasks;
pub mod theme;
pub mod toast;
pub mod unread;
pub mod update;
pub mod usage;
pub mod valve;
pub mod who;

pub use smoothly_shapes::{color, geom, rect, Edge, Rect};

/// The one place the product name lives.
pub const APP: &str = "Smoothly";
