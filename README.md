# Brewbit

A Rust menu bar app for macOS using AppKit through objc2. Requires Homebrew
in /opt/homebrew or /usr/local, Rust (edition 2024) and Apple command line tools.

- `./script/build_and_run.sh --build` creates a locally signed dist/Brewbit.app.
- `./script/build_and_run.sh --verify` launches a single read-only package check
  against local Homebrew metadata, then exits.
- `./script/build_and_run.sh` builds and launches automatic updates.
- `cargo test` exercises update decisions with simulated Homebrew responses.

Normal launches immediately run brew update and brew outdated. When updates
are available, Brewbit runs brew upgrade --greedy-auto-updates and checks again.
This includes formulae and versioned casks with built-in updaters. Homebrew
handles pins and skips unversioned latest casks by default. Some installers may
require manual intervention. The last run is recorded in ~/Library/Logs/Brewbit.log.

The next cycle starts six hours after completion while the app remains open.
Use the menu to run a cycle early. Quit before rebuilding. To start at sign-in,
add the built app to Login Items in macOS System Settings.

## Administrator approval

If an upgrade fails because sudo needs an interactive terminal, use
“Dokończ aktualizacje w Terminalu…” in the status menu. The bundled
Upgrade.command retries the Homebrew upgrade as the current user. Only sudo
prompts for authentication. Brewbit never reads or stores passwords.
“Ustawienia…” lets you opt into opening Terminal automatically on future
authentication failures. After the command finishes, choose “Sprawdź i uaktualnij”
to refresh immediately or wait for the next scheduled cycle.

Verification writes to ~/Library/Logs/Brewbit-verify.log separately.
