# Smoothly

A personal shell for Windows 11: a floating bar of glass islands, and a panel that springs out of each one.
Written in Rust. The program decides where things go; the Windows compositor moves them.

## Build

Needs Rust 1.90+ and the Visual Studio Build Tools with a Windows SDK.

```
cargo build --profile fast        # day-to-day
cargo build --release             # what gets installed
cargo test --workspace
```

## Run

```
smoothly --try                    # beside the Windows taskbar: hides nothing, takes no keys
smoothly --restore                # bring the Windows taskbar back
smoothly --install                # copy it to your programs, with a shortcut in Start
smoothly --render out             # paint every panel to PNG files with sample data
smoothly --help
```

Settings live in `%LOCALAPPDATA%\Smoothly\settings.toml`. Most of them are in the settings panel: right-click the bar.
The file is read again whenever it changes. Set `SMOOTHLY_HOME` to use another folder.

## Layout

| Crate | Purpose |
|---|---|
| `motion` | Interruptible springs |
| `shapes` | Colours and rectangles |
| `compose` | Glass, text, icons and animation on the Windows compositor |
| `core` | Logic without any call to Windows; unit-tested |
| `platform` | Everything asked of Windows, one module per feature |
| `shell` | The bar, its islands and their panels |

`PLAN.md` holds the plan (Spanish) and `design/islas-vivas.html` the approved design.

## Licence

GPL-3.0. Built on parts of [Smooth](https://github.com/fursonek/smooth); see `NOTICE.md`.
