# SideClock

A small clock for Windows 11 that stays visible on the monitors you select, and never draws on
the others.

## Why

Windows 11 applies taskbar auto-hide to all monitors. If you hide the taskbar to protect an
OLED monitor from burn-in, the clock on your other monitors is hidden too. SideClock gives you a
clock on the monitors you choose, and nothing on the rest.

## Features

- A clock per monitor, on or off, that stays correct after sleep, monitor changes, and restarts.
- Always on top (below the taskbar when it slides into view), or behind all windows so that it
  shows only on the desktop.
- Hides for full-screen programs such as videos and games (per monitor, can be turned off).
- Position, font, size (8 to 200 pt), colors, background box, outline, or none.
- Date and seconds, Windows regional formats, or your own time and date formats.
- Default settings for all monitors, or own settings per monitor.
- Starts at sign-in (optional), tray icon with a menu, weekly update check (optional).

## Download and install

1. Open the [latest release](https://github.com/AaronKrick5/SideClock/releases/latest) and
   download `SideClock-x64.exe` (most PCs) or `SideClock-arm64.exe` (Windows on ARM; not tested
   yet).
2. Put the file in a folder of your own, for example `%LOCALAPPDATA%\Programs\SideClock`. You
   can rename it to `SideClock.exe`. Use a folder that you can write to without administrator
   rights (not `Program Files`), so that updates can replace the file.
3. Start it. At the first start SideClock asks which monitors get a clock, if the clock goes
   above an auto-hiding taskbar, if it should start when you sign in, and if it should check
   GitHub for updates once a week.

The program file is not signed yet (see [Code signing policy](#code-signing-policy)). When you
start it the first time, Windows can show "Windows protected your PC". Select **More info**, then
**Run anyway**. If Smart App Control is on (Windows Security > App & browser control), it blocks
unsigned programs with no option to run them. The source code and the automated build of each
release are public in this repository. To check a download, compare its SHA-256 value with
`SHA256SUMS.txt` in the release:

```
Get-FileHash .\SideClock-x64.exe -Algorithm SHA256
```

## Use

- Right-click the clock or the SideClock tray icon for the menu: clock per monitor, date,
  seconds, Lock position, click-through per monitor, Settings, Check for updates, Exit.
- To move a clock with the mouse, turn off **Lock position** in the menu, drag the clock, then
  turn **Lock position** on again.
- **Click-through** (per monitor) lets mouse clicks go through the clock. The right-click menu
  then opens only from the tray icon.
- **Settings** has the tabs System (general options, monitors, about), Format, Appearance, and
  Position. Changes apply at once.
- **Initial setup** (Settings > System > Monitors) asks the first-start questions again.
- Settings and the log file are in `%LOCALAPPDATA%\SideClock`.

## Updates

Once a week SideClock asks GitHub for a newer release (Settings > System > General > Check for
updates weekly). If there is one, a notification appears. Click it to install: SideClock
downloads the new program file from the release, checks its SHA-256 value, puts it in place, and
starts again. Your settings stay. Nothing is installed without your OK. SideClock sends no other
data anywhere. See the [privacy policy](PRIVACY.md).

## Remove

Settings > System > General > **Remove SideClock**. This stops the clock, removes the start at
sign-in, and deletes all settings and log files. Then the program folder opens: delete the
program file to finish.

## Problems and support

Report a problem on the [Issues](https://github.com/AaronKrick5/SideClock/issues) page. For a
problem with the clock position or with full-screen programs, turn on Settings > System >
General > Developer logs, repeat the problem, and attach `%LOCALAPPDATA%\SideClock\sideclock.log`.

SideClock is free and open source. If you find it valuable, you can support it through
[GitHub Sponsors](https://github.com/sponsors/AaronKrick5).

## Technology

- Rust, with Microsoft's `windows` crate. Only documented Windows interfaces. The settings
  window uses egui.
- Targets: Windows 11, x64 and ARM64. ARM64 builds are not tested yet.
- All `unsafe` code is in the `src/win.rs` module.

## Build from source

```
cargo build --release --target x86_64-pc-windows-msvc
```

The compiler version is fixed in `rust-toolchain.toml`. Each change is built and tested by
GitHub Actions. A version tag (`v1.2.3`) makes a release with the program files and
`SHA256SUMS.txt` (`.github/workflows/release.yml`); the notes come from `CHANGELOG.md`.

## Component checks

The automated build checks all components for security advisories and for licenses
(`deny.toml`). Dependabot proposes component updates each week.

## Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org). Team roles, what is signed, and the privacy policy:
[CODE_SIGNING.md](CODE_SIGNING.md).

## License

MIT. See `LICENSE`.
