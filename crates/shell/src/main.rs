#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod act;
mod app;
mod drop;
mod guard;
mod icon;
mod input;
mod install;
mod lang;
mod link;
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

use smoothly_platform::{taskbar, util};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::System::DispatcherQueueController;
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;

const HELP: &str = "smoothly [option]
  (nothing)     start, or open Start of the running copy
  --try         start beside the Windows taskbar: nothing is hidden, no keys are taken
  --quit        end the running copy
  --restore     bring the Windows taskbar back
  --install     copy it to the user's programs, with a shortcut in Start
  --uninstall   undo that
  --render <folder> [scale] [radius]   pictures of the interface
  --stage <folder> [scale] [radius]    pictures of the real glass as it moves
  --version";

/// How long to wait for Explorer where there is nothing else to do.
const PATIENCE: Duration = Duration::from_secs(2);

/// What the compositor needs of the thread that uses it. The queue has to be kept for as long as that goes on.
fn prepare() -> Result<DispatcherQueueController> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map_or("", |s| s.as_str());
    let first = arg(0);
    if !matches!(first, "" | "--guard" | "--watch") {
        // A program without a console can still write to the one it was started from.
        let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let done = match first {
        "" | "--try" => run(app::Run { trial: first == "--try" }),
        "--render" => prepare().and_then(|_queue| render::run(&args[1..])),
        "--stage" => prepare().and_then(|_queue| stage::run(&args[1..])),
        "--guard" => {
            guard::detach(arg(1).parse().unwrap_or(0));
            Ok(())
        }
        "--watch" => {
            guard::watch(arg(1).parse().unwrap_or(0));
            Ok(())
        }
        "--restore" => {
            taskbar::restore();
            Ok(())
        }
        "--quit" => {
            // Come back only when it is gone, so that whatever follows can start a new one.
            if let Some(pid) = win::call(win::Call::Quit) {
                guard::ended(pid, Duration::from_secs(10));
            }
            Ok(())
        }
        "--install" => install::install(),
        "--uninstall" => install::uninstall(arg(1) == "quiet"),
        "--version" => {
            println!("{} {}", smoothly_core::APP, env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "--help" | "-h" | "/?" => {
            println!("{HELP}");
            Ok(())
        }
        other => {
            eprintln!("unknown option: {other}\n{HELP}");
            std::process::exit(2);
        }
    };
    if let Err(e) = done {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run(how: app::Run) -> Result<()> {
    let since = Instant::now();
    while !guard::alone() {
        // One that is about to end no longer answers. Then this one takes its place.
        if win::call(win::Call::Show).is_some() || since.elapsed() > Duration::from_secs(5) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if !how.trial {
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::give_back(PATIENCE);
        guard::start();
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = format!("{} {}\n{p}\n{}\n", smoothly_core::APP, env!("CARGO_PKG_VERSION"), std::backtrace::Backtrace::force_capture());
        let _ = std::fs::write(util::data_dir().join("crash.txt"), text);
        before(p);
    }));
    let done = std::panic::catch_unwind(|| {
        let _queue = prepare()?;
        app::App::new(how)?.main_loop();
        Ok(())
    });
    if !matches!(done, Ok(Ok(()))) && !how.trial {
        taskbar::give_back(PATIENCE);
    }
    done.unwrap_or_else(|_| std::process::exit(guard::PANIC as i32))
}
