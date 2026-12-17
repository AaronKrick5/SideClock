# Privacy policy

SideClock does not collect, store, or send personal data. It has no telemetry, no analytics, and
no advertising.

## Data on your computer

- Settings and the log file are in `%LOCALAPPDATA%\SideClock`. They stay on your computer.
- "Start at sign-in" adds the value `SideClock` to
  `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`.
- **Remove SideClock** (Settings > System > General) deletes all of this.

## Network connections

SideClock connects to the network only for updates, and only to GitHub:

- **Weekly update check** (asked at the first start; change it later in Settings > System >
  General > Check for updates weekly) and **Check for updates...** in the menu: one HTTPS request to
  `api.github.com` for the latest SideClock release.
- **Install an update** (only after you select it): download of the new program file and of
  `SHA256SUMS.txt` from the SideClock release page on `github.com`.

These requests send only what every HTTPS request sends: your IP address and the text
`SideClock/<version>` as the program name. SideClock sends no other information. GitHub's
handling of this data is described in the
[GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

The links in Settings > About (project page, report a problem, sponsor) open in your web
browser. SideClock itself does not connect to these pages.

## Contact

Questions: [Issues](https://github.com/AaronKrick5/SideClock/issues).
