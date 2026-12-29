#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod act;
mod icon;
mod lang;
mod look;
mod modules;
mod place;
mod render;
mod sample;
mod screen;
mod sheet;
mod stage;
mod ui;
mod win;

use windows::System::DispatcherQueueController;
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::WinRT::*;

/// What the compositor needs of the thread that uses it. The queue has to be kept for as long as that goes on.
fn prepare() -> windows::core::Result<DispatcherQueueController> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    let done = match args.first().map(|a| a.as_str()) {
        Some("--render") => prepare().and_then(|_queue| render::run(&args[1..])),
        Some("--stage") => prepare().and_then(|_queue| stage::run(&args[1..])),
        _ => Ok(()),
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
