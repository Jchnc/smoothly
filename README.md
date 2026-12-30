<div align="center">

# Smoothly

**The Windows 11 taskbar, as islands of glass.**

A floating bar where every island opens one thing, and springs back when you are done with it.

[**Download for Windows 11**](https://github.com/Jchnc/smoothly/releases/latest/download/smoothly.exe) · [All releases](https://github.com/Jchnc/smoothly/releases) · [Report a problem](https://github.com/Jchnc/smoothly/issues)

<img src="docs/smoothly.gif" width="100%" alt="The bar: Start, music, performance, controls and a notification open one after another, islands join, and the rounding changes live">

</div>

## What it does

| | |
|---|---|
| **Start** | Apps, recent files and one search for apps, files, Windows settings, sums and your own commands |
| **Music** | What is playing, a way to the window or browser tab it comes from, synced lyrics if you turn them on, volume with the wheel, and notifications that stay inside the bar |
| **Performance** | Processor, graphics, memory, disk and network. Pin the ones you want on the bar |
| **AI assistants** | What is left of your Claude and Codex limits, and whether it lasts at this pace |
| **Controls** | Sound, a mixer per app, brightness of every monitor, Bluetooth, night light |
| **Clock** | Notifications, calendar and a timer |
| **Tools** | Pick a colour, measure, magnify, read text off the screen, record a piece of it, or keep the PC awake |
| **Alt + Tab** | Live windows; type to filter them |

<p align="center">
  <img src="docs/start.webp" width="32%" alt="Start">
  <img src="docs/performance.webp" width="32%" alt="Performance">
  <img src="docs/controls.webp" width="32%" alt="Controls">
  <img src="docs/ai.webp" width="32%" alt="AI assistants">
  <img src="docs/calendar.webp" width="32%" alt="Notifications and calendar">
  <img src="docs/settings.webp" width="32%" alt="Settings">
</p>

**Make it yours.** Accent, rounding, darkness and size change while you drag. Drop an island onto another one to make
the two a single piece of glass, or between two to move it. Pull one up or outwards and it comes off again; hold **Shift**
to move all of them. Each monitor has its own islands. English and Spanish.

**It tells you quietly.** Downloads, copies and AI agents show their progress on the icon of their app. The cover breathes
with the bass. When you leave, the bar becomes one small piece with the time, until you come back. All of it can be changed
or switched off under *Settings → Effects*.

**Wherever you want it.** The bar stands on any edge of the screen, at its start, in the middle, at its end or spread along all
of it, and each monitor has its own place. On the left or right it is a slim column whose islands stretch when you point at
them to tell you more: *Settings → Bar*.

<img src="docs/column.jpg" width="100%" alt="The bar as a column on the left edge, with the panel of performance open beside it">

**Out of the way.** Let the bar slide past the edge of the screen and come back when the pointer gets near. You choose how
near, how long it waits, and on which monitors: *Settings → Effects → Hide*.

**Light.** Native Rust, no browser inside. The Windows compositor moves everything, so the animations go on even while the
program is busy.

**It stays.** A small second process watches over the bar: if it ever fails or hangs, it starts again, and if it cannot,
your Windows taskbar comes back.

## Install

1. Download [`smoothly.exe`](https://github.com/Jchnc/smoothly/releases/latest/download/smoothly.exe) and open it.
2. Choose **Yes** to install it, or **No** to try it beside the Windows taskbar without changing anything.

It installs for your user alone and needs no administrator rights. Remove it like any other app, from *Installed apps*.

> [!NOTE]
> The program is not signed, so Windows may say *"Windows protected your PC"*. Choose **More info → Run anyway**.
> Each release is built from this repository by [GitHub Actions](.github/workflows/release.yml) and lists its SHA-256.

It takes the place of the taskbar, so close other programs that do the same, such as Smooth, before you start it.

### Updates

Smoothly looks for a new version every few hours, checks it against the SHA-256 that GitHub gives, and puts it in place at
the next start, or right away if you choose *Update* in the menu of the bar. If a new version keeps failing, the one before
comes back by itself. You can switch this off in *Settings → System*.

### Privacy

No account and no telemetry. By itself it connects to one place, GitHub, to look for updates.
If you turn on lyrics, it also sends the title, the artist and the length of what plays to LRCLIB while they are to be seen,
and leaves out what does not look like a song. What it gets is kept in memory only.
Your settings stay in `%LOCALAPPDATA%\Smoothly`.

The first time you open the list of networks, Windows asks whether Smoothly may use your location. It asks that of every
program that looks for Wi-Fi networks. Smoothly uses it for nothing else, and works without it.

## Good to know

- Right-click the bar for its menu and settings, an island to join, separate or hide it, and Start for the tools of Windows.
- *Controls* has a card for the network: cables, and the Wi-Fi networks nearby. Airplane mode is a button above it.
  Windows prefers the cable for as long as one is plugged in.
- An island for the language of the keyboard is there from the start if you type with more than one. Otherwise add it in
  *Settings → Islands*. Turn the wheel over it to change to the next one.
- The wheel over the music, or over its panel, changes the volume of the whole PC, or only of the app that plays: *Settings → Effects → Volume*.
- The lyrics button in the panel of the music shows the words of the song, line by line; click a line to go there. They come from [LRCLIB](https://lrclib.net), which gets the title, the artist and the length and nothing else, and only once you have said yes. *Settings → Effects → Lyrics* puts the line that is sung on the island, too.
  Ctrl does the other one. Windows knows apps and not tabs, so a video in a browser takes the whole browser with it.
- With SteelSeries Sonar the volume is that of your headphones, and not of the output Sonar puts in front of them. If it
  picks the wrong one, choose it in the same place.
- Turn the wheel over the calendar to go through the months.
- The strip at the end of the bar shows the desktop, and brings the windows back.
- Monitors that take no brightness commands are dimmed with a veil that stays out of screenshots.
- If the taskbar of Windows is ever missing, run `smoothly --restore`.

<details>
<summary><b>Commands and scenes</b></summary>

Type the name of a command in Start to run it. *Work*, *Game* and *Night* are there from the beginning; a list of your
own in `settings.toml` replaces them. The file is read again whenever it changes.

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

</details>

<details>
<summary><b>An island of your own</b></summary>

It shows what a file contains or a program prints, as JSON. Only `text` is needed:

```json
{"text": "3 open", "detail": "Tickets", "value": 0.4, "hot": false, "open": "https://example.com"}
```

```toml
[custom]
file = 'D:\status.json'       # or: command = 'powershell -NoProfile -File D:\status.ps1'
every = 30                    # seconds
```

Then switch it on for the screens you want, in the settings.

</details>

## Build it

Needs Rust 1.90 or later and the Visual Studio Build Tools with a Windows SDK.

```
cargo build --profile fast               # for daily work
cargo test --workspace
target\fast\smoothly.exe --try           # beside the Windows taskbar: hides nothing, takes no keys
target\fast\smoothly.exe --render out    # every panel as a picture, with invented data
target\fast\smoothly.exe --help
```

`SMOOTHLY_HOME` uses another folder for the settings, and `SMOOTHLY_SPLIT=3` cuts the main monitor into three to try
several screens. To publish a version, set it in `Cargo.toml` and push a tag such as `v1.2.3`.

| Crate | Purpose |
|---|---|
| `motion` | Interruptible springs |
| `shapes` | Colours and rectangles |
| `compose` | Glass, text, icons and animation on the Windows compositor |
| `core` | Logic without any call to Windows; unit-tested |
| `platform` | Everything asked of Windows, one module per feature |
| `shell` | The bar, its islands and their panels |

## Licence and thanks

[GPL-3.0](LICENSE). Smoothly started from parts of [Smooth](https://github.com/fursonek/smooth), the project that
inspired it; [NOTICE.md](NOTICE.md) says which.
