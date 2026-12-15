# Brewbit

Rust menu bar app for macOS 14+ using AppKit through objc2. Requires Homebrew
in /opt/homebrew or /usr/local, Rust (edition 2024) and Apple command line tools.

- `./script/build_and_run.sh --build` creates a locally signed dist/Brewbit.app.
- `./script/build_and_run.sh --verify` initializes the settings controls and runs
  one read-only package check against local Homebrew metadata, then exits.
- `./script/build_and_run.sh` builds and launches automatic updates.
- `cargo test --workspace` exercises the scheduling and upgrade logic with simulated input.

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
time again and upgrades formulae and selected casks separately. The Mac must be awake. Starting
to use it during installation does not interrupt an upgrade. Manual checks
via “Sprawdź i uaktualnij” bypass idle and automatic-install preferences.
A second scan reports outstanding updates. Disabling self-updating casks
uses --greedy-latest instead. The last run is in ~/Library/Logs/Brewbit.log.
Verification uses ~/Library/Logs/Brewbit-verify.log.

## Optional macOS installer service

Build as the Mac account that will use Brewbit. The generated packages are
local, unsigned installer packages for this machine. The embedded executable
uses an ad hoc signature and the hardened runtime. These are development
artifacts and are unsuitable for distribution.

In “Pomocnik administratora…” open the setup package and approve it in the
macOS Installer. The package installs a root-owned launchd job and executable
under /Library/LaunchDaemons and /Library/PrivilegedHelperTools respectively,
both named local.hoxim.brewbit.installer. The system starts the job on demand
for a local Unix socket. Use the same menu to remove it before deleting Brewbit,
reassigning the account UID or installing a new helper version. Rebuilding the
app does not replace the installed service. Confirm connectivity with
`dist/Brewbit.app/Contents/MacOS/brewbit --check-helper`.

### Scope and trust

The client fetches the Homebrew artifact and mounts disk images as the user.
The service accepts requests from **any process running under the numeric UID
used at build time**. It receives a product index and package bytes, never
a command or source path. The service copies up to 1 GiB into a private
directory, requires a notarized Developer ID Installer with the expected
publisher, validates the single component receipt ID and requires a version
newer than the existing macOS receipt. Installation runs vendor scripts as
root. The service trusts those publishers and macOS package assessment.
It never invokes Homebrew, requests passwords or changes sudoers.

Supported receipt identities are listed in installer/src/lib.rs. They cover
Tailscale standalone, NordVPN, AdGuard, Synology Drive 4.x and Temurin JDK 27.
A change of signer, package layout, receipt, unsupported version format or
same-version rebuild can require manual review. Other products use Homebrew.
Homebrew can continue to report the old Caskroom version after a direct vendor
install. Brewbit checks macOS receipts on subsequent scans and leaves Homebrew
metadata untouched. A separate bulk brew upgrade may reinstall such a cask.

For a non-installing validation run, first cache the five casks with brew fetch,
then run `./script/audit_packages.sh`. This checks the artifacts as the user.
It also verifies that Tailscale fails the NordVPN publisher check.

## Interactive fallback

If sudo requires an interactive terminal, use “Dokończ aktualizacje w Terminalu…”.
The bundled Upgrade.command retries the upgrade as the current user. Only sudo
prompts for authentication. Brewbit never reads or stores passwords. You can
opt into opening Terminal automatically on authentication failures. After the
command finishes, use “Sprawdź i uaktualnij” or wait for the next scheduled check.
