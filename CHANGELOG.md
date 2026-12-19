# Changes

The release workflow uses the section of a version as its release notes.

## [1.2.0] - unreleased

- Initial setup: if the taskbar hides automatically, SideClock asks if the clock goes above the
  taskbar (50 px from the bottom edge) or at the bottom edge (10 px, the taskbar covers it when it
  slides up). If the taskbar is always in view, the clock goes above it. Existing settings do not
  change after the update.
- "Lock position" in the menu (on by default). With the position unlocked, drag a clock with the
  left mouse button to a new place on its monitor. SideClock saves the nearest edges and the
  distances, so the Position tab shows the new place. A clock that uses the default settings gets
  its own settings, except on a PC with only one monitor: then the default settings change.
- Click-through per monitor (Settings > System > Monitors, and in the menu): mouse clicks go
  through the clock to the window below it. Use the tray icon for the menu. Click-through is off
  while the position is unlocked.
- The settings window is a little higher by default (800 points), for the new monitor option.

## [1.1.2] - 2026-12-17

- Exit also closes an open settings window, so no SideClock process stays running (for example
  when you want to move or rename the program folder). An update closes it too.

## [1.1.1] - 2026-12-17

- The first start (and Initial setup) now also asks if SideClock should check GitHub for a new
  version once a week. It explains what the check sends. Existing settings do not change.
- Code signing policy and privacy policy (`CODE_SIGNING.md`, `PRIVACY.md`), in preparation for
  signed program files.

## [1.1.0] - 2026-12-17

- Week number in the custom date format: `W` (1-53) or `WW` (01-53), for example
  `ddd d MMM 'Wk' WW`. The week rule (first day of the week, which week is week 1) comes from
  the Windows regional settings.

## [1.0.0] - 2026-12-16

First public release.

- Clock on the monitors you select, and on no other monitor. Monitors are found again by their
  model code after sleep, cable changes, and restarts.
- Per monitor: show clock, always on top or behind all windows, hide for full-screen programs,
  default or own settings.
- Format: date and seconds, Windows regional formats, or custom time and date formats with a
  preview and checks.
- Appearance: font with favorites, size 8 to 200 pt, text and background colors, background box,
  3 px outline, or none, opacity.
- Position: top or bottom; left, center, or right; distance from the edges; text alignment.
- Start at sign-in (asked at the first start), one running program, restart after an internal
  error, tray icon with a menu.
- Weekly update check with a notification; updates install only after your OK and are checked
  against the SHA-256 list of the release.
- Remove SideClock in the settings: removes the start at sign-in, settings, and log files.

Notes:

- The program file is not signed. Windows can show "Windows protected your PC" at the first
  start: select More info, then Run anyway.
- The ARM64 program file is built automatically but not tested yet.
