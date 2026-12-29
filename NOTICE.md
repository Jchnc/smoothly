# Notices

Smoothly is free software under the GNU General Public License, version 3 (see `LICENSE`).

It is built on work from [Smooth](https://github.com/fursonek/smooth) 0.6.1 (commit `bbcdaf1`), by the Smooth contributors.
The following crates started as copies of that project and have been modified since December 2026:

| Crate | Original licence | What changed |
|---|---|---|
| `crates/motion`, `crates/shapes`, `crates/compose` | MIT OR Apache-2.0 | Renamed; vector icons, silhouettes and live parts added |
| `crates/core`, `crates/platform` | GPL-3.0-only | Renamed; modules outside the scope removed, others added |
| `crates/shell/src/win.rs`, `guard.rs`, `drop.rs`, parts of `link.rs` | GPL-3.0-only | Adapted to the new shell |

The licence texts of the first three crates are kept in their folders.
Everything else in `crates/shell` is new.
