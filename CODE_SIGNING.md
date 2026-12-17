# Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

This policy covers the Windows program files of SideClock (`SideClock-x64.exe` and
`SideClock-arm64.exe`) that are published on the
[Releases](https://github.com/AaronKrick5/SideClock/releases) page of this repository.

## What is signed

- Only program files that GitHub Actions builds from the source code in this repository, with
  the release workflow (`.github/workflows/release.yml`). No file is built or signed on a
  personal computer.
- SideClock is one program file. It has no installer and no separate library files.
- The program file has the product name "SideClock" and the version from `Cargo.toml` in its
  version information.
- Third-party components are Rust crates that are compiled into the program from source. Their
  licenses are checked in each build (`deny.toml`). No third-party program file is signed.

## Team roles

| Role | Members |
| --- | --- |
| Committers and authors | [Aaron (@AaronKrick5)](https://github.com/AaronKrick5) |
| Reviewers | [Aaron (@AaronKrick5)](https://github.com/AaronKrick5) |
| Approvers | [Aaron (@AaronKrick5)](https://github.com/AaronKrick5) |

- Authors can change the source code. Each change goes through a pull request, and the
  automated build must pass before the merge.
- Reviewers check every change proposed by people who are not committers (pull requests from
  other contributors) before it is merged.
- Approvers approve each signing request by hand in SignPath before a release is signed.
- Some changes are written with AI coding tools. The author tests each change on Windows and
  approves it before the merge.
- All team members use multi-factor authentication on GitHub and on SignPath.

## Privacy policy

See [PRIVACY.md](PRIVACY.md). In short: SideClock sends no data about you. It connects to
GitHub only to check for and download updates, and you can turn the weekly check off.
