#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod act;
mod app;
mod asking;
mod drop;
mod frames;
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
mod snip;
mod stage;
mod toolbox;
mod ui;
mod update;
mod win;

use smoothly_platform::{taskbar, util};
use std::process::Command;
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
  --render <folder> [scale] [radius] [es|en]   pictures of the interface
  --stage <folder> [scale] [radius] [es|en]    pictures of the real glass as it moves
  --film <folder> [scale] [radius] [es|en]     the same as a film: a picture for each frame
  --frames [seconds] [thin|wide]               only the round corners of all windows, for so long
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
        "" => match install::welcome() {
            install::Start::Full => run(app::Run { trial: false }),
            install::Start::Trial => run(app::Run { trial: true }),
            install::Start::Nothing => Ok(()),
        },
        "--try" => run(app::Run { trial: true }),
        "--render" => prepare().and_then(|_queue| render::run(&args[1..])),
        "--stage" => prepare().and_then(|_queue| stage::run(&args[1..], false)),
        "--bench" => prepare().and_then(|_queue| stage::bench()),
        "--frames" => {
            frames::trial(arg(1).parse().unwrap_or(20), arg(2));
            Ok(())
        }
        "--film" => prepare().and_then(|_queue| stage::run(&args[1..], true)),
        "--guard" => {
            guard::detach(arg(1).parse().unwrap_or(0), arg(2) == "--try");
            Ok(())
        }
        "--watch" => {
            guard::watch(arg(1).parse().unwrap_or(0), arg(2) == "--try");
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
        // What came while the last one ran takes its place now, before there is anything to be seen.
        let auto = smoothly_core::settings::Settings::parse(&app::settings()).updates.auto;
        if auto.then(update::apply).flatten().is_some_and(|new| update::launch(&new)) {
            return Ok(());
        }
        // A copy that did not end properly may have left the taskbar hidden.
        taskbar::give_back(PATIENCE);
    }
    guard::start(how.trial);
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        util::note(app::CRASH, &format!("{} {} at {}\n{p}\n{}\n", smoothly_core::APP, env!("CARGO_PKG_VERSION"), util::now(), std::backtrace::Backtrace::force_capture()));
        before(p);
    }));
    let done = std::panic::catch_unwind(|| {
        let _queue = prepare()?;
        let mut a = app::App::new(how)?;
        a.main_loop();
        Result::Ok((a.next.take(), a.aside))
    });
    match done {
        Ok(Ok((next, aside))) => {
            // It waits until this one is gone.
            if let Some(new) = next.filter(|new| !update::launch(new)) {
                // The version before is in its place again.
                let _ = Command::new(new.0).spawn();
            }
            if aside {
                std::process::exit(guard::ASIDE as i32);
            }
            return Ok(());
        }
        // At logon Windows may not be ready for us yet.
        Ok(Err(e)) => util::note(app::CRASH, &format!("cannot start: {e}")),
        Err(_) => {}
    }
    if !how.trial {
        taskbar::give_back(PATIENCE);
    }
    std::process::exit(guard::PANIC as i32)
}
