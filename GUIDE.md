# Brewbit

Brewbit is a Rust menu bar app for macOS 14+ with a native AppKit interface in English, Polish, German and Spanish.
Track pending updates, watch per-package progress and review recently installed versions.
Hover over the toolbar icons to see their actions.

## Download

[Get the latest release](https://github.com/ioxtec/brewbit/releases/latest) for Apple Silicon.
Install Homebrew in /opt/homebrew or /usr/local. The catalog expects Homebrew 7.
Download the ZIP and its matching .sha256 file into the same folder and run
`shasum -a 256 -c Brewbit-*.zip.sha256` there. Extract Brewbit.app and move it to Applications.

New automated releases include a signed and notarized PKG alongside the ZIP.
Older releases and local previews may lack notarization.

Starting with 1.3.3, the PKG attempts to assign the verified app in /Applications
to the active console administrator and their primary group. This allows Sparkle
to replace it without an ownership prompt when the enclosing directory is also
writable. Non-admin sessions, unattended installs without a console user and
managed Macs may still require authorization. This handoff applies only to PKG
installs. Sparkle ZIP updates do not run the installer script. The separately
installed privileged helper remains root-owned.

## Updating Brewbit

Install the latest release manually once if upgrading from 0.1.0. Use a stable location
writable by your account, such as ~/Applications. Sparkle checks GitHub Releases
every six hours by default, independently of Homebrew. It checks signatures
on the feed and archive before extraction. No GitHub login is needed.
The More menu offers manual checks, the installed version and release history.
Choose a mode in **Settings → Brewbit**.

- **Automatic** (default) downloads in the background. Every 30 seconds after staging,
  Brewbit checks for ten minutes of Mac inactivity, no active tasks, no open
  Brewbit windows or panel, and no presentation pause before restarting.
- **Semi-automatic** downloads in the background and waits for a click to restart.
- **Manual** checks only when requested from the More menu.

Manual and scheduled checks use the panel without opening Sparkle windows.
The More menu reports the result. A manual check downloads an available update.
Clicking the badge during download queues a restart once staging and active tasks finish.
Major upgrades and scheduled downloads with automatic downloading disabled wait for a click.

Click **Update** next to Brewbit in the panel to restart without waiting for
inactivity. If a task is running, Brewbit finishes it first. Sparkle can also install a staged
update when you quit. macOS may request authorization for protected locations.
Self-updates do not install or replace the optional system service.

## Update controls in 0.3.0

- **Homebrew** sets the scan interval and conditions for starting a scheduled
  batch. Hours are local, the end is exclusive and matching hours allow the
  full day. Update Now bypasses scheduling conditions but respects package
  holds and running apps.
- **More → Update rules** lets you skip the exact version in the queue or
  hold a package until you remove its rule. Existing Homebrew pins are
  independent. Rules apply to direct Brewbit upgrades and its Terminal
  script. They cannot control other Homebrew commands or dependency changes.
- Brewbit matches running casks by app filename, display name and package
  token. It checks deferred apps every minute and rescans before upgrading.
  A renamed app or a background tool may not match.
- Temporary network failures schedule another check in 5, 15 and 45 minutes
  before returning to the regular schedule. A scheduled retry still respects
  your preferences.
- **Notifications** includes a manual presentation pause for automatic
  installs, background restarts and alerts. Quiet mode suppresses success
  notices and automatic Terminal launches, and pauses when the main display
  is mirrored. Use the manual pause for screen sharing without mirroring.
  Weekly totals count verified updates at the first check after seven days.
  Reopen Brewbit from Applications to reveal a hidden menu bar icon.
- **Brewbit** shows a snapshot of Sparkle activity and checks whether the
  installer responds. The next check is an estimate based on Sparkle's last
  check and interval. Download status is reported in stages.

## App Browser

In Discover, open the menu beside search to browse Creative Studio, Work and Study, Mac Essentials or the curated free and open source selections. These lists are partial and may include apps with optional paid features. Check the publisher for current terms. Search for Photoshop or Microsoft 365 to find alternatives.

Click the heart to save a favorite locally across launches. Click the plus on a new app to add it to the session queue. Click the checkmark to remove it. Select Install queue to see the order. The Install button at the bottom reviews the full queue even when a search hides some items. Confirm once to run installations sequentially. Brewbit refreshes inventory before each attempt and skips changed versions or unavailable items. An error does not stop subsequent installs. Install apps requiring administrator privileges individually. Adoptions always require separate confirmation.

Opening details for selected apps queries Apple's US catalog using a fixed listing ID. Brewbit requires a matching Mac edition and bundle ID. It shows a rating only with recorded votes and may download a screenshot from Apple's CDN. Store data never selects the Homebrew package.

Search within a section. Categories are estimates based on Homebrew descriptions.
Popular downloads aggregate 30-day cask rankings from formulae.brew.sh when
opened or refreshed. The first 100 matches in the local catalog are shown.
New arrivals are tracked locally for 30 days after the initial baseline in
~/Library/Application Support/Brewbit/catalog-seen.json. The Updates list
uses the most recent successful cask check in this session.

Use the info button for details. Opening details for a recognized GitHub
repository requests its public license, release feed and README preview.
GitHub previews require a supported PNG file. Package architecture is inferred
from explicit requirements or download naming, not a complete list of all
architectures offered by the publisher. Online metadata is for display only.
Install and adoption still require confirmation and use Homebrew.

## Other update sources

Choose **More → Other update sources** to opt into individual providers. All three are initially off. **Save and check** applies the selection and runs a preview. Scheduled checks and the **Check** button refresh the list. Enabled checks may contact Apple, application publishers and GitHub. Results stay in memory.

- **Mac App Store** uses [mas](https://github.com/mas-cli/mas) with `outdated --json`. A separate button installs the mas formula via Homebrew and enables this provider. Click **Check** afterwards. Use a recent mas with JSON support. The arrow opens the app’s store listing.
- **Sparkle** reads public HTTPS feeds from SUFeedURL in application bundles. It compares stable numeric versions, respects macOS release bounds and skips named channels. A build number alone is considered only when it is dotted and the installed build matches the display version. The arrow launches the local app so you can use its own updater.
- **GitHub Releases** uses a unique repository match from the signed Homebrew catalog. The arrow opens the project's latest release page. Check platform and architecture there before downloading.

Brewbit looks for top-level bundles in /Applications and ~/Applications. Recognized Homebrew installations take precedence. Store receipts exclude apps from feed checks. Sparkle takes precedence over GitHub when both are enabled and the feed can be read. The panel groups these updates separately. Enable **Install updates from selected sources** to include eligible apps in **Update Now** and scheduled automatic updates. Monitoring alone never installs anything. The usual idle, power, pause and time settings apply to scheduled installs. Open apps wait until they quit. Use the rules menu to hold a bundle or skip a version across external sources.

Store updates use mas for one app ID at a time with no interactive password prompt. If authorization is unavailable, use the App Store link. Sparkle requires an Ed25519-signed ZIP. GitHub requires one compatible macOS ZIP with a SHA-256 digest and no existing Sparkle feed or key. Brewbit accepts a single app up to 512 MiB compressed and 2 GiB expanded, verifies matching Developer ID team, bundle ID and version, checks arm64 and Gatekeeper, and exchanges bundles on the same volume. Unsupported formats, ambiguous matches and unwritable locations require updating at the source. Brewbit's own Sparkle updater is independent.

Coverage is best effort. Ambiguous apps, feeds requiring authentication, redirects, IPv6-only feeds and unsupported version formats can be missed. Source errors and partial feed coverage appear in the panel. Checks use direct HTTPS connections and may fail on proxy-only networks.

## Security and privacy

Open **More → Security and privacy → Without OSV** for a manual Mac report. Brewbit reads FileVault, Gatekeeper, System Integrity Protection and application firewall status. Disabled protections are flagged. Missing or unrecognized results stay unknown. The report never changes security settings.

Brewbit scans top-level apps in /Applications and ~/Applications including standalone apps. The progress label identifies the current app. Large bundles may take several minutes. Signature checks use Apple's `codesign --verify --strict --deep`. Missing permissions, links, altered bundles and timeouts can limit coverage. The first verified Team ID for each bundle identifier is saved in local preferences. A different signing team triggers a warning without replacing that first observation. This is a local comparison, not a tamper-proof log. Legitimate ownership changes can trigger it.

Open **Apps → Installed → ⓘ → Security and privacy** to inspect a local copy. The report displays the certificate when available, Team ID and signature result. Gatekeeper assessment is separate. Only explicit notarization evidence is labeled confirmed. App Store distribution is reported separately. An unknown result does not imply malicious software. macOS may contact Apple for trust checks.

The app report lists usage descriptions from Info.plist and enabled boolean com.apple.security entitlements from the main signature. These declarations do not indicate whether access was granted or used. Brewbit does not read the macOS consent database.

Homebrew support warnings use recorded deprecations, disabled packages and explicit maintenance notices. For recognized GitHub projects, app details also flag an explicit archive marker from the existing repository lookup. No age cutoff is used to infer abandonment.

**Include OSV** runs [Homebrew's vulns command](https://docs.brew.sh/Manpage#vulns-options-formula) for installed formulae only. Queries may disclose package identifiers and versions to OSV. A missing command, timeout or incomplete report limits coverage. Brewbit ignores findings for already patched issues and excludes uncertain installed versions without an SBOM.

Automatic OSV queries are off by default. Change the checkbox in Security and privacy and confirm either scan to save it. When enabled, Brewbit requests a report when it finds outdated formulae. Reports are reused in memory for up to six hours, including a manual report. A failed query leaves ordinary upgrades available. The orange shield identifies matching advisories. Exact known fix targets come first, then other affected formulae, ordered by severity within each group. This changes ordering only. Pins, skip rules, running applications and scheduling restrictions still apply. A newer version may leave some advisories unresolved. Run a fresh scan to check.

## History and statistics

Open **More → History and statistics** for a rolling 30-day view. **Failures** filters the list while the four totals still describe the entire period. The most recent operation appears first. Hover over truncated labels to read the full text.

History starts with 0.7.0. It covers Homebrew and external app updates attempted by Brewbit, failed checks, catalog installs and adoptions, migration installs, uninstalls and Smart Clean. An update counts as successful after its command succeeds and the follow-up scan no longer lists it. Failed verification and handoffs to Terminal are unverified. Skipped packages, successful scans, Brewbit self-updates and external commands are excluded. Time is summed across recorded operations, including failed attempts.

Reclaimed space is approximate. It uses Homebrew's cleanup summary, the measured size of unused dependencies before successful removal and the sizes of deleted downloads. Missing measurements and files moved to Trash do not add to the total.

Brewbit stores metadata locally in `~/Library/Application Support/Brewbit/activity.json`. It discards entries older than 30 days on the next write. The ledger contains no raw command output and is excluded from Brewfile exports.

## Moving to another Mac

Choose **More → Move packages to another Mac → Export Brewfile**. Save the file in iCloud Drive (suggested when available) or another folder. Wait for sync or transfer the file yourself.

On the destination Mac with Homebrew installed, choose **Restore** in the same menu. Open the Brewfile, review the missing packages and select only sources you trust. Nothing is selected initially. Homebrew installs current versions and may install dependencies. Check the completion summary for failures and reopen the same file to retry missing packages.

The list includes installed formulae, dependencies and casks. It may reveal private tap names. It excludes version pins, installation options, credentials, licenses, preferences, files and application data. Back these up separately. Brewbit accepts its own simple double-quoted `brew` and `cask` declarations and comments. It never evaluates Ruby or runs a full Brewfile. A third-party tap may need to be configured separately.

## Smart Clean and uninstalling

Open **Smart Clean** from More or the catalog. Review one group at a time.
Estimates can overlap. Homebrew supplies the cleanup preview and determines
which versions, caches, links, staging files and empty directories to prune.
Brewbit disables automatic dependency removal for that operation.
Unused dependencies have a separate autoremove preview. Programs installed
outside Homebrew may still depend on them. Brewbit repeats the dry run and
stops if it changes. Confirmed cleanup is permanent.

Smart Clean 2.0 offers seven additional manual scans in the group picker, even when Homebrew cannot return a preview. Choose a group to scan it. Items must have been created and modified at least 30 days ago. Directories with newer descendants, symbolic links, hard-linked files or other volumes are skipped. The scanner skips trees over 100,000 entries or 64 levels deep.

- **Ghost Apps** suggests reverse-domain folders in ~/Library/Caches and ~/Library/Logs without a matching app in the Applications folders, Launch Services or running apps. Review the paths carefully. A missing registration does not prove an uninstall.
- **Old logs and caches** covers recognized app folders in those two locations and loose .log files in ~/Library/Logs.
- **Installers** checks only top-level DMG and PKG files in ~/Downloads.
- **Xcode** checks DerivedData subfolders. **Cargo** checks cached .crate downloads. **npm** checks debug logs and the entire _cacache directory only if all entries qualify. **Docker Desktop** checks host .log files only. Images, volumes and containers are outside this scan.

All boxes start unchecked. Selections persist across pages. Review the selected paths and estimated size before confirming. Brewbit checks the selection again and moves eligible items to Trash. Space is reclaimed when the Trash is emptied. Monthly cleanup never includes these groups.

The downloads group covers regular, single-link Homebrew cache files in
~/Library/Caches/Homebrew/downloads. Completed downloads must be older than
120 days by modification time. Partial downloads ending in .incomplete must
be older than seven days and are eligible for manual cleanup only.
Settings → Notifications includes an optional 30-day cleanup of completed
downloads only. The first run waits 30 days, then uses a successful scheduled
check outside presentation pauses. This is disabled by default.

### Smart Inventory

Open **Apps → Installed** to start a local background scan. Sort by name, allocated bundle size or Spotlight usage count. Click **All** to cycle through 30+, 60+ and 90+ days since last use, then return to all apps. Orange dates flag at least 30 days of inactivity. Apps without a known last use are excluded from inactivity filters.

Spotlight provides the date the current copy was added, last use and usage count when indexed. Updates or moves can change the date added. Missing metadata stays unknown. Size excludes separate support files. Hover over the app name to compare paths when two copies share a bundle ID. Rosetta marks Intel-only main executables. Use **Refresh** to rescan. Inventory data stays in memory.

Open **Apps → Installed** to search Homebrew casks and top-level application bundles in /Applications and ~/Applications. Select **Uninstall** in the row or details view and review the path and size before confirming.

For a standalone or App Store app, Brewbit moves just the selected .app to Trash. Settings, documents and background services remain. Use the vendor uninstaller for products with additional services. Protected Apple apps, Brewbit itself and unverified locations are excluded from standalone removal.

For Homebrew casks, the confirmation includes the installed version.
Quit the app first. Brewbit checks the installed version again, then uses
Homebrew's standard cask uninstall without force or zap. Vendor uninstall
steps may require administrator authorization. Brewbit never enters passwords.
Optional cleanup targets only exact bundle ID folders in ~/Library/Caches
and ~/Library/Logs when macOS reports a single matching app. Both are off
by default. Selected folders go to Trash after successful removal.
Brewbit leaves documents, preferences, containers and shared data alone.

## Build from source

Install stable Rust (edition 2024) and Apple command line tools.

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

## Catalog and migration

All three browser tabs scroll continuously. The list reuses seven rows, including
partially visible entries, and requests artwork only for the visible results.
Changing the search or tab returns to the top. Refreshing preserves the offset.
The house icon opens the catalog website in the default browser. The play
icon opens the matching local app. Each shortcut appears only when its
destination is available.

The update panel and browser use Finder icons for matching local app bundles.
Common formulae use bundled project logos (see assets/NOTICE.txt). Other
command-line packages retain the terminal symbol.
For visible catalog entries that are available to install, Brewbit requests
256 px PNG icons from [CaskFlow](https://github.com/alielsokary/CaskFlow)
on raw.githubusercontent.com. GitHub receives the cask token in the URL.
The search query and installed app list stay local. Disable online icons in
Settings to use only local icons and placeholders. Icons are cached in memory.


“Szukaj aplikacji…” searches Homebrew casks locally by token and display name.
“Zainstalowane” is refreshed from `brew list --cask` after a check, on opening the
browser, after installing, or on demand. New casks enter the update cycle without a
separate registration step. The browser reads the Homebrew 7 signed packages cache
in the default Homebrew cache or HOMEBREW_CACHE. If Homebrew changes the cache
format or signing key the browser fails closed. Use `brewbit --check-catalog` to
diagnose the index and see migration candidates.

“Do przejęcia” matches top-level bundles in /Applications and ~/Applications by
artifact name. It excludes duplicate, symlinked, store-receipted and already managed
applications. A suggestion does not establish where the app was downloaded.
Only after confirmation does Brewbit request `brew install --cask --adopt` with
the original directory. Homebrew checks compatibility. No forced replacement is
requested. Initial installs that need sudo can open Terminal for interactive
authorization. The last installation log is ~/Library/Logs/Brewbit-install.log.

## Scheduled updates

Checks run at launch and every six hours by default while Brewbit runs.
Brewbit calls brew update and brew outdated --json --greedy. Homebrew checks
self-updating casks and can download unversioned casks to compare checksums.
Pinned packages remain pinned. Disabled packages cannot be upgraded.

If updates are available, Brewbit waits for ten minutes without session input,
checking once per minute. At that point it refreshes metadata, checks idle
time again and upgrades formulae and selected casks separately. The Mac must be awake. Starting
to use it during installation does not interrupt an upgrade. “Sprawdź” refreshes the list without installing packages. “Uaktualnij teraz” runs
the upgrade immediately, bypassing idle and automatic-install preferences.
The menu bar icon keeps a fixed width. Its tooltip and the open panel show
the number of processed packages, including failed attempts.
Each package is processed individually, then Homebrew checks the results.
The last verified batch stays separate from pending updates across relaunches
in ~/Library/Application Support/Brewbit/last-updates.json.
A second scan reports outstanding updates. Disabling self-updating casks
uses --greedy-latest instead. The last run is in ~/Library/Logs/Brewbit.log.
Verification uses ~/Library/Logs/Brewbit-verify.log.

## Optional macOS installer service

Install while signed in to the desktop account that will use Brewbit.
Setup binds the service to the active console UID (501 or higher) at installation.
The embedded executable uses the hardened runtime. Release builds sign it with Developer ID and sign both helper packages.

In “Pomocnik administratora…” open the setup package and approve it in the
macOS Installer. The package installs a root-owned launchd job and executable
under /Library/LaunchDaemons and /Library/PrivilegedHelperTools respectively,
both named local.hoxim.brewbit.installer. The system starts the job on demand
for a local Unix socket. Version 1 users can approve the version 2 update in the same menu.
Use the menu to remove version 2 before deleting Brewbit or reassigning the account UID. Rebuilding the
app does not replace the installed service. Confirm connectivity with
`dist/Brewbit.app/Contents/MacOS/brewbit --check-helper`.

### Scope and trust

The client fetches the Homebrew artifact and mounts disk images as the user.
The service accepts requests from **any process running under the numeric UID
selected at installation**. It receives package bytes and either a pinned product index or a signed
catalog with a cask token. It accepts no commands or paths. The service copies up to 1 GiB into a private
directory, requires a notarized Developer ID Installer with the expected
publisher, validates the single component receipt ID and requires a version
newer than the existing macOS receipt. Installation runs vendor scripts as
root. The service trusts those publishers and macOS package assessment.
It never invokes Homebrew, requests passwords or changes sudoers.

Version 2 validates the Homebrew PS512 signature using the public key from
[Homebrew](https://github.com/Homebrew/brew/blob/main/Library/Homebrew/api/homebrew-1.pem)
independently in the service. Dynamic requests require a catalog issued within
48 hours, a simple HTTPS .pkg cask, a matching SHA-256, one exact installed receipt,
a matching numeric release, and an existing root-owned app under /Applications
with a verified Apple-anchored signature from the same Team ID. The service
authorizes eligible upgrades by signed metadata and installed receipt. It does
not trust local Caskroom files as evidence of publisher identity. Any process
on the authorized account can request an eligible upgrade even outside the UI.
Multi-component, script and disk-image installers are outside this dynamic policy.

The original pinned exceptions in installer/src/lib.rs cover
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

If sudo requires an interactive terminal, use “Autoryzuj…”.
The bundled Upgrade.command retries the upgrade as the current user. Only sudo
prompts for authentication. Brewbit never reads or stores passwords. You can
opt into opening Terminal automatically on authentication failures. After the
command finishes, use “Sprawdź” or wait for the next scheduled check.

## Releases

A push to main runs formatting checks, tests and Clippy on a standard macOS
GitHub Actions runner. It publishes the verified ZIP, PKG, SHA-256 checksums and signed appcast.xml together.
The app bundles Sparkle from a checksum-pinned upstream release. The Actions
secret SPARKLE_PRIVATE_KEY must match SUPublicEDKey in script/Info.plist.
Keep the signing key backed up securely. Losing it can require a manual reinstall.
Sparkle compares CFBundleVersion (commit count on the full main history).
Keep release history linear and use a full checkout for release builds.
The Cargo package version is the minimum release version. Each new commit
released after that increments the patch number unless the manifest specifies
a higher version. The Git tag and bundle contain the released version.
Add a matching `## X.Y.Z` section to CHANGELOG.md for curated notes.
Otherwise the workflow lists commit subjects since the previous release.
Run `./script/archive.sh` on Apple Silicon to build a local preview.

## Local macOS installer

Run `./script/installer.sh` after building the release bundle, or supply an
explicit path to the verified app and an output directory. The script creates
an unsigned package for /Applications and a SHA-256 checksum. The postinstall
script is bound to the exact code directory hash of the packaged application.
It expands the package and checks its contents against the source before
exporting it. Sparkle continues to use the signed ZIP. A local package does
not confer Developer ID trust or notarization.

## Local release checks

Run `./script/candidate.sh` from a clean commit on macOS with the Sparkle signing key available. It builds in a fresh directory under `target`, checks offscreen controls in all four languages, signs the update, verifies the ZIP against the previous release key and builds a test installer. It does not publish or install the candidate.

The local ad hoc signature and Sparkle signature do not establish Developer ID trust. Verify Developer ID signing, notarization and Gatekeeper acceptance separately before distributing to new Macs.

## Backups and Sync

Open **Apps → Backups and Sync → Homebrew profiles**. Save Work, Home or
Development to capture installed formulae and casks, including dependencies.
Restoring selects missing packages for review. Deselect any unwanted entries
before confirming installation. Existing packages stay in place. Profiles
contain package names, without pinned versions, binaries or app data.

By default, profiles stay in `~/Library/Application Support/Brewbit`. Enabling
sync switches to a separate set in **iCloud Drive → Brewbit**. Save a profile
again there to share it. Turning sync off leaves the cloud files in place.

On each Mac, enable sync with the same iCloud Drive account. An existing
cloud schedule takes precedence on first use. Saving changes to Homebrew
interval, installation hours, automatic mode, AC, idle or self-updating app
options publishes that schedule on the next successful exchange. Concurrent
edits can overwrite each other. Presentation mode, Terminal prompts, Sparkle
settings, login items, credentials and administrator permissions stay local.

Brewbit exchanges files when enabled, before scheduled checks, on Sync Now
and when comparing Macs. Allow iCloud time to deliver files. Each snapshot
contains the computer name, Homebrew packages, top-level apps in /Applications
and ~/Applications, available versions and up to 100 install, update or removal
events from the last 30 days. Compare Macs lists differences under each Mac,
followed by its recent activity. A version change appears on both sides.

## Previous app versions

Open **Apps → Previous app versions → Settings** to enable local copies.
They are off by default. Choose 1, 5 or 10 GB and 7, 14 or 30 days
(defaults: 5 GB and 14 days). Saving these settings, scheduled checks,
listing copies and completing a backup enforce both limits, newest first.
Turning off new copies leaves existing ones subject to expiry. Files stay
in `~/Library/Application Support/Brewbit/Rollback.noindex` on this Mac.

Brewbit attempts a copy before upgrading an eligible direct Homebrew cask
with a known app artifact or replacing an app from Sparkle or GitHub.
Backups are best effort. Updates can proceed without one. Only successful
upgrades with a matching Developer ID team and increasing numeric app
version qualify. PKG installers, formulae, App Store apps, Brewbit itself
and upgrades performed outside the main updater are excluded.

The list shows snapshots matching the currently installed version.
A warning indicates a rejected launch from Brewbit or a matching macOS
crash report found when opening the list. This does not prove that the
upgrade caused a crash. Brewbit never test-launches apps automatically.

Quit the app and confirm the replacement. Brewbit checks the bundle ID,
version, signing team, Sparkle key, Gatekeeper assessment, macOS minimum
and arm64 support before swapping the bundles. It requires write access.
Restoring can reintroduce security issues and does not restore user data,
plugins or helper tools. Newer data may be incompatible with older apps.

Brewbit adds an update rule for the rejected external release. Homebrew
receipts are unchanged, so Homebrew may still show the newer version.
Use Homebrew to reinstall the current cask if you need to reconcile it.

## Mac overview and widget

Open **Mac overview** from the menu. Select a metric to switch the chart
and use the 7- or 30-day control to change the period. Dates use the
local calendar. Each successful update counts once. Time saved is an
estimate of 30 seconds of interaction per update. Reclaimed space is based
on successful activity records with reported byte counts. Reopen the
dashboard for a fresh reading.

The health panel includes protection checks, available home volume space
and Brewbit's own login status. Agent files lists unique plist names from
the user and system Library/LaunchAgents directories. A file does not
prove that an agent is enabled. Open Login Settings for the system list.

After launching a Developer ID signed installation, choose Edit Widgets
on the desktop and search for Brewbit. The widget shows seven calendar
days of activity. macOS schedules refreshes. The shared app group holds
only a timestamp and daily counts of updates, failures and reclaimed bytes.
The app's local history retains package names and version details.
Ad hoc builds can render the dashboard but lack the production app group.

## Interface and shortcuts

Press **Option-Command-B** while Brewbit runs, or use the magnifying glass in
the menu bar panel. The switch at the bottom of Quick Search disables or
re-enables the global shortcut. If another app already owns the shortcut,
open Quick Search from the menu and retry after resolving the conflict.

Type an app name or a Brewbit action. Use the arrow keys to select a result,
Return to open it and Escape to dismiss. Local results cover top-level apps in
/Applications, ~/Applications, /System/Applications and the system Utilities
folder. The Homebrew result opens the full catalog with the query prefilled.
Opening a search result never requests package installation.

The chart icon opens Mac overview even during background checks. Filter
version changes by app name or version. The catalog sidebar uses the native
glass effect on macOS 26 or later and sidebar material on earlier releases.

In Apple Shortcuts, search for Brewbit to open Quick Search, Mac Overview
or the app catalog. These actions open the corresponding interface.
