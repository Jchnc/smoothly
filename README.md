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
Right-click Start for the tools of Windows; shutting down is at the foot of its panel, or a word away in the search.
Drag an island between two others to move it, or onto another one to make the two one piece of glass; the menu of an island, or the page of the islands in the settings, joins and parts them too.
The strip at the end of the bar clears the desktop and brings the windows back.
Turn the wheel over the media island to change the volume. The pins in the performance panel choose what its island shows. Monitors that take no brightness commands are dimmed with a
veil that stays out of screenshots.
The file is read again whenever it changes. Set `SMOOTHLY_HOME` to use another folder.

### Commands and scenes

Type the name of a command in Start to run it. *Work*, *Game* and *Night* are there from the beginning; a list of your
own replaces them:

```toml
[[commands]]
name = "Night"
do = ["do-not-disturb on", "night-light on", "volume 20", "brightness 30"]

[[commands]]
name = "Notes"
do = ['open D:\Notes', 'run "C:\Tools\editor.exe" --new']
```

Steps: `open <file, folder or address>`, `run <program> <arguments>`, `volume 0–100`, `brightness 0–100`,
`do-not-disturb on|off`, `night-light on|off`, `microphone on|off`.

### An island of your own

It shows what a file contains or a program prints, as JSON. Only `text` is needed:

```json
{"text": "3 open", "detail": "Tickets", "value": 0.4, "hot": false, "open": "https://example.com"}
```

```toml
[custom]
file = 'D:\status.json'       # or: command = 'powershell -NoProfile -File D:\status.ps1'
every = 30                    # seconds
```

Then switch it on for the screens you want, in the settings panel.

### Trying several screens

`SMOOTHLY_SPLIT=3 smoothly --try` cuts the main monitor into three.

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
