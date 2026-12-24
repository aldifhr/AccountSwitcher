# Building from source

You need [Rust](https://rustup.rs) (stable, MSVC) and Visual Studio Build Tools with **Desktop development with C++**.
In PowerShell, from the project folder:

```powershell
. .\scripts\env.ps1
Invoke-ReleaseBuild
```

`Invoke-ReleaseBuild` (from `env.ps1`) is `cargo build --release` with your own folders (cargo's crate cache, your
user profile) replaced by short names in the paths Rust stores in the exe.

`target\release\accountswitcher.exe` installs itself to `%LOCALAPPDATA%\Programs\AccountSwitcher` when run. Start it
with `--portable` to run it where it is instead (a portable copy doesn't update itself).

## Tests

```powershell
cargo test
```

The tests run the app on hidden desktops against a stand-in Riot Client, with throwaway accounts, settings and update
feeds, so they never touch your own and nothing appears on screen. They never contact Riot.

## How it works

- Passwords are Windows Credential Manager generic credentials named `AccountSwitcher:<nickname>`; settings live under
  `HKEY_CURRENT_USER\Software\AccountSwitcher`.
- The Riot Client's location comes from Riot's install records in `%ProgramData%\Riot Games`. Sign-in uses Windows UI
  Automation (the interface screen readers use); no keystrokes are sent.
- Updates are check-only. Every 10 minutes the app reads where
  `github.com/aldifhr/AccountSwitcher/releases/latest` redirects; a newer tag is announced in Settings, and
  clicking the announcement opens the releases page in the browser. The app never downloads or installs an
  update, and trusts no release-signing key: this fork has none, and the upstream maintainer's key is not
  trusted here. The user downloads the executable themselves and can verify its SHA-256 against the release's
  `SHA256SUMS.txt`.
## Releases

Releases are built by public CI (`.github/workflows/build.yml`) on a GitHub-hosted Windows runner:
formatting check, `cargo test`, then the release build. Every run uploads the executable and
`SHA256SUMS.txt` as a workflow artifact; pushing a version tag (`v<version>`, matching
`Cargo.toml`) also attaches both to that tag's GitHub Release. Nothing is built or signed on a
private PC, so anyone can compare a release executable's SHA-256 with `SHA256SUMS.txt` and read
the exact source and build log it came from. There is no release-signing key and no mandatory
update mechanism.
