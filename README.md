<div align="center">

# Smoothly

**Your Windows 11 taskbar, as islands of glass.**

Each island opens one thing, does it well, and springs back.<br>Native, 5 MB, free, and yours down to the corners.

[**Download for Windows 11**](https://github.com/Jchnc/smoothly/releases/latest/download/smoothly.exe) · [All releases](https://github.com/Jchnc/smoothly/releases) · [Report a problem](https://github.com/Jchnc/smoothly/issues)

<img src="docs/smoothly.gif" width="100%" alt="The bar at work: Start opens, lyrics follow a song in the panel and on the bar, AI limits, a notification grows out of its island, islands join and part, the bar moves to other edges, and colours and corners change live">

</div>

## What sets it apart

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/lyrics.webp" width="100%" alt="The music panel with the current line of a song highlighted, and the same line on the bar">
<h3>Lyrics that follow the song</h3>
Line by line in the panel, and on the bar if you like. Click a line to jump there. Works with Spotify, browsers and other
players that use the media controls of Windows.
</td>
<td width="50%" valign="top">
<img src="docs/ai.webp" width="100%" alt="The limits of Claude and Codex, one that is enough and one that runs out early">
<h3>AI limits that look ahead</h3>
Not only what is left of your Claude and Codex limits, but whether it lasts at this pace. Agents of T3 Code show there, too,
and say when they need you.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/notices.webp" width="100%" alt="Three notifications in a card that grows out of the music island">
<h3>Notifications that stay in the bar</h3>
They arrive inside an island and grow only when you point at them. Codes come with a button to copy them.
</td>
<td valign="top">
<img src="docs/islands.webp" width="100%" alt="Music and performance as two islands, and below as a single one">
<h3>Islands you can join</h3>
Drop one onto another and the two become a single piece of glass. Pull it, and it comes off again.
</td>
</tr>
<tr>
<td valign="top">
<img src="docs/edges.webp" width="100%" alt="The bar on the left, top, bottom and right edge of the screen">
<h3>Any edge, any monitor</h3>
Bottom, top, left or right; each monitor has its own place and its own islands. On the sides it is a slim column that tells
more when you point at it.
</td>
<td valign="top">
<img src="docs/looks.webp" width="100%" alt="The same panel in yellow and round, cyan and square, and pink in between">
<h3>One look, all the way down</h3>
Accent, rounding, glass and size change while you drag. Every inner corner follows the outer one, so it always fits.
</td>
</tr>
</table>

## Everything else a bar should do

| | |
|---|---|
| **Start** | Apps, recent files and one search for apps, files, Windows settings, sums and your own commands |
| **Music** | A way to the window or browser tab that plays, a cover that breathes with the bass, and volume with the wheel, for the PC or only for that app |
| **Performance** | Processor, graphics, memory, disk and network. Pin the ones you want on the bar |
| **Controls** | Sound, a mixer per app, brightness of every monitor, Wi-Fi, Bluetooth, airplane mode, night light |
| **Clock** | Notifications, calendar and a timer |
| **Tools** | Capture or record the screen, copy text off it, pick a colour, measure, magnify, make a QR code, keep the PC awake |
| **Tasks** | Unread badges on app icons, and the progress of downloads, copies and AI agents |
| **Windows** | Every app window with the rounding of the bar, if you turn on the immersive mode |
| **Alt + Tab** | Live windows; type to filter them |

<p align="center">
  <img src="docs/start.webp" width="49%" alt="Start">
  <img src="docs/performance.webp" width="49%" alt="Performance">
  <img src="docs/controls.webp" width="49%" alt="Controls, with the mixer open">
  <img src="docs/calendar.webp" width="49%" alt="Notifications and calendar">
  <img src="docs/tools.webp" width="49%" alt="Tools">
  <img src="docs/settings.webp" width="49%" alt="Settings">
</p>

**Out of the way.** The bar can slide past the edge of the screen and come back when the pointer gets near, or become one
small piece with the time when you leave. You choose, for each monitor.

**Light.** Native Rust, no browser inside. The Windows compositor moves everything, so the animations go on even while the
program is busy.

**It stays.** A small second process watches over the bar: if it ever fails or hangs, it starts again, and if it cannot,
your Windows taskbar comes back.

**Nothing is forced on you.** Effects, islands and notices can each be changed or switched off. English and Spanish.

## Install

1. Download [`smoothly.exe`](https://github.com/Jchnc/smoothly/releases/latest/download/smoothly.exe) and open it.
2. Choose **Yes** to install it, or **No** to try it beside the Windows taskbar without changing anything.

It installs for your user alone and needs no administrator rights. Remove it like any other app, from *Installed apps*.

> [!NOTE]
> The program is not signed, so Windows may say *"Windows protected your PC"*. Choose **More info → Run anyway**.
> Each release is built from the tag of its version in this repository and lists its SHA-256.

It takes the place of the taskbar, so close other programs that do the same, such as Smooth, before you start it.

### Updates

Smoothly looks for a new version every few hours, checks it against the SHA-256 that GitHub gives, and puts it in place at
the next start, or right away if you choose *Update* in the menu of the bar. If a new version keeps failing, the one before
comes back by itself. You can switch this off in *Settings → System*.

### Privacy

No account and no telemetry. By itself it connects to one place, GitHub, to look for updates.

Lyrics are off until you say yes. Then your PC sends the title, the artist and the length of what plays to
[LRCLIB](https://lrclib.net), a free service. What does not look like a song is left out, and what comes
back is kept in memory only.

Your settings stay in `%LOCALAPPDATA%\Smoothly`.

The first time you open the list of networks, Windows asks whether Smoothly may use your location. It asks that of every
program that looks for Wi-Fi networks. Smoothly uses it for nothing else, and works without it.

## Good to know

- Right-click the bar for its menu and settings, an island to join, separate or remove it, and Start for the tools of Windows.
- *Controls* has a card for the network: cables, and the Wi-Fi networks nearby. Airplane mode is a button above it.
  Windows prefers the cable for as long as one is plugged in.
- The immersive mode is in *Settings → Windows*. It touches no other program: the corners are painted over each window. While
  you drag one, it has the corners of Windows. Full-screen programs are left alone.
- Drop an island between two others to move it, and hold **Shift** to move all that are joined.
- An island for the language of the keyboard is there from the start if you type with more than one. Otherwise add it in
  *Settings → Islands*. Turn the wheel over it to change to the next one.
- The wheel over the music, or over its panel, changes the volume of the whole PC, or only of the app that plays: *Settings → Music*.
  Ctrl does the other one. Windows knows apps and not tabs, so a video in a browser takes the whole browser with it.
- The button with the lines, in the panel of the music, shows the lyrics. The pin beside it keeps the
  line being sung in sight on a small strip that makes way for the pointer. *Settings → Music* puts them on the island,
  too, moves them earlier or later and picks the monitor of the strip. A version that lasts longer than the song gets its words without the times.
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

The pictures on this page are made of invented data by the program itself; [`tools/pictures`](tools/pictures) says how.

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
