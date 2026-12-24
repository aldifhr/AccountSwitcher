# Security

## Reporting a problem

If you think you've found a security problem, please tell us privately rather than opening a public issue: go to
this repository's **Security** tab and click **Report a vulnerability**.

The things that matter most:

- **Saved passwords:** anything that could let a saved password end up anywhere other than the Riot Client's own
  password box.
- **Updates:** anything that could make AccountSwitcher download or install a file by itself, or announce an
  update from anywhere other than this fork's releases.
- **Closing programs:** anything that could make AccountSwitcher close a program that isn't the Riot Client or a
  Riot game.

## How AccountSwitcher protects you

- **Passwords** are stored in Windows Credential Manager for your Windows account, on your PC only. The app clears
  them from its memory after use and never shows them in messages, files or logs.
- **Signing in:** the app fills in the Riot Client's sign-in screen through Windows UI Automation (the interface
  screen readers use). It only types into a password box that hides what's typed, never sends keystrokes, and doesn't
  fill anything in while a Riot game is running.
- **Closing programs:** the app only closes the Riot Client from the folder Riot's install records name, and Riot
  games from Riot's game folders or by the exact names of Riot's game programs. If **Ask to close games** is ticked,
  it asks first.
- **Updates:** the app never downloads or installs an update. It only checks this fork's GitHub releases for a
  newer version and announces it in Settings; clicking the announcement opens the releases page, and the user
  downloads and installs the executable themselves. Releases are built by public CI from this source, with a
  `SHA256SUMS.txt` to verify the download against. No release-signing key is trusted.
- It needs no administrator rights and installs no service or driver. It collects nothing about you.

## For reviewers

Relevant code: passwords in `src/creds.rs`, `src/signin.rs` and `src/form.rs`; update checks in
`src/update.rs` and `src/updating.rs`, releases in `.github/workflows/build.yml`; closing programs in
`src/procs.rs`, `src/switch.rs` and `src/riot.rs`. The only update address contacted is this fork's
`releases/latest` page on `github.com`, including its redirect.
