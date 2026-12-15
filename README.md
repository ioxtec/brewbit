# Brewbit

Rust menu bar app for macOS 14+ using AppKit through objc2. Requires Homebrew
in /opt/homebrew or /usr/local, Rust (edition 2024) and Apple command line tools.

- `./script/build_and_run.sh --build` creates a locally signed dist/Brewbit.app.
- `./script/build_and_run.sh --verify` initializes the settings controls and runs
  one read-only package check against local Homebrew metadata, then exits.
- `./script/build_and_run.sh` builds and launches automatic updates.
- `cargo test` exercises the scheduling and upgrade logic with simulated input.

Quit Brewbit before rebuilding. Select “Ustawienia…” to change the check interval
(1, 3, 6, 12 or 24 hours), automatic installation, idle gating, self-updating
casks, login at startup or interactive authorization. Login at startup is opt-in
via SMAppService. Keep the bundle at a stable path and check Login Items in
System Settings after moving or rebuilding a locally signed copy.

## Scheduled updates

Checks run at launch and every six hours by default while Brewbit runs.
Brewbit calls brew update and brew outdated --json --greedy. Homebrew checks
self-updating casks and can download unversioned casks to compare checksums.
Pinned packages remain pinned. Disabled packages cannot be upgraded.

If updates are available, Brewbit waits for ten minutes without session input,
checking once per minute. At that point it refreshes metadata, checks idle
time again and calls brew upgrade --greedy. The Mac must be awake. Starting
to use it during installation does not interrupt an upgrade. Manual checks
via “Sprawdź i uaktualnij” bypass idle and automatic-install preferences.
A second scan reports outstanding updates. Disabling self-updating casks
uses --greedy-latest instead. The last run is in ~/Library/Logs/Brewbit.log.
Verification uses ~/Library/Logs/Brewbit-verify.log.

## Administrator approval

If sudo requires an interactive terminal, use “Dokończ aktualizacje w Terminalu…”.
The bundled Upgrade.command retries the upgrade as the current user. Only sudo
prompts for authentication. Brewbit never reads or stores passwords. You can
opt into opening Terminal automatically on authentication failures. After the
command finishes, use “Sprawdź i uaktualnij” or wait for the next scheduled check.
