# Brewbit roadmap

[Next milestones](#next-milestones) · [Release history](CHANGELOG.md) · [User guide](GUIDE.md)

## 0.3.0 — Update controls
- [x] Respect Homebrew pins and wait for idle when configured.
- [x] Optionally start scheduled installs only on AC power or between 01:00 and 06:00 local time. Explain delays and preserve manual override.
- [x] Show the running bundle path and Sparkle status alongside the last check.
- [x] Show the target version, download stages, restart blockers, next estimated check and installer health.
- [x] Defer running apps until quit, then recheck before installation.
- [x] Skip a specific version and manage Brewbit pins across all Brewbit update paths, including its Terminal script.
- [x] Retry transient failures with bounded backoff and show the next attempt.
- [x] Allow custom installation hours including overnight ranges.
- [x] Quiet mode with actionable alerts, optional weekly summaries, manual and mirrored-display presentation pauses and optional menu icon hiding.

## 0.4.0 — Catalog
- [x] Add a native sidebar with discovery, popular, recent, categories, installed apps and updates.
- [x] Add detail views with installation and, when available, a screenshot, repository, license, package architecture and release history.

## 0.5.0 — Cleanup
- [x] Add automatic, semi-automatic and manual Brewbit updates with a panel badge.
- [x] Preview space from stale versions, downloads, unused dependencies and temporary files.
- [x] Offer monthly cleanup of safe caches.
- [x] Preview matching private caches and logs before uninstalling a Homebrew cask. Protect shared data and documents.

## 0.6.0 — Migration
- [x] Export a Brewfile to iCloud Drive and restore selected packages on another Mac.
- [x] Explain which settings and user data are excluded.

## 0.7.0 — History
- [x] Record versions, durations, failures and reclaimed space. Summarize the last 30 days.

## 0.8.0 — Security
- [x] Flag known vulnerabilities, abandoned, deprecated or disabled packages and signature issues.
- [x] Prioritize security fixes.

## 0.9.0 — More sources
- [x] Integrate Mac App Store via mas and monitor compatible Sparkle and GitHub releases.
- [x] Avoid duplicate updates across providers and keep Homebrew migration opt-in.

## 1.0.0 — Release quality
- [x] Review accessibility, localization, performance, signing, notarization and upgrade reliability.
- [x] Sign and notarize the application and installer with Developer ID.
- [ ] Validate a downloaded build on a clean Mac.

## 1.1.0 — Installed applications
- [x] List Homebrew, App Store and standalone applications together and confirm removal.

## 1.2.0 — Multi-source updates
- [x] Automatically install compatible, verified Sparkle updates.
- [x] Detect and install compatible GitHub release assets.
- [x] Update Mac App Store apps via mas when authorized.
- [x] Update all eligible sources with one click.
- [x] Support individual application update rules across sources.

## 1.3.0 — Smart Inventory
- [x] Show disk usage, installation source, date the current copy was added and last launch.
- [x] Sort by name, size and Spotlight usage count.
- [x] Highlight apps unused for 30, 60 or 90 days.
- [x] Detect duplicate installations and apps requiring Rosetta.

## 1.3.1 — Smart Clean 2.0
- [x] Ghost Apps: flag potential cache and log leftovers from removed apps.
- [x] Review stale logs, caches and forgotten DMG and PKG installers.
- [x] Identify unused dependencies and preview recoverable space.
- [x] Offer selective developer cleanup for Xcode DerivedData, Cargo archives, npm caches and Docker Desktop logs.

## 1.3.2 — App browser
- [x] Build a native storefront with icons, descriptions, screenshots and ratings where available.
- [x] Add themed collections and favorites.
- [x] Suggest alternatives to paid software and filter free and open source apps.
- [x] Queue multiple installations.

## 1.3.3 — Security and privacy
- [x] Show developer, signature and notarization details.
- [x] Warn about signing team changes and abandoned apps.
- [x] Show declared permissions and a Mac security report.

## 1.3.4 — Menu
- [x] Group app management, update controls, logs and Brewbit actions.

## 1.3.5 — Backup and sync
- [x] Sync Homebrew scheduling preferences through iCloud Drive.
- [x] Compare installed apps and their history across Macs.
- [x] Restore work, home and developer Homebrew profiles with one install confirmation.

## 1.3.6 — Rollback
- [x] Keep optional pre-update backups with storage limits and automatic expiry.
- [x] Restore compatible previous versions when available.
- [x] Flag rejected launches from the app browser and matching post-update macOS crash reports.

## 1.3.7 — Dashboard
- [x] Summarize Mac health, Brewbit login status, launch agent files and version changes.
- [x] Chart updates, recovered space and estimated time saved.
- [x] Add small and medium macOS widgets.
- [ ] Verify WidgetKit gallery registration and shared activity on a Developer ID signed installation.

## 1.3.8 — Interface
- [x] Redesign the main window with native controls and Liquid Glass on supported systems.
- [x] Refine the compact menu bar panel.
- [x] Add a global shortcut and Spotlight-style search.
- [x] Integrate with Apple Shortcuts.
- [ ] Verify global shortcut delivery and Shortcuts indexing on a signed installed copy.

## Next milestones

These milestones describe planned work. See the [README](README.md) for features available today.

### 1.3.9 — Brewbit Doctor

- [ ] Check Homebrew health, missing dependencies, package conflicts, permissions and unavailable or stale sources.
- [ ] Show the last successful check and latest error for each provider. Inspect Sparkle, the running bundle path, installed version and optional administrator helper.
- [ ] Add a Mac overview health summary with individual findings, explanations and repair previews.
- [ ] Run diagnostics once a day in the background. Notify only when action is needed and avoid duplicate alerts for unchanged findings.
- [ ] Retry transient failures and refresh Brewbit-owned caches automatically. Ask before changing installed packages, permissions or privileged components.
- [ ] Recheck after a repair and record its outcome in the activity log.

### 1.4.0 — Update Intelligence

- [ ] **Update Radar** — Preview release notes, link to the original source and highlight security fixes or breaking changes when explicitly documented.
- [ ] **Smart Delay** — Let users wait a configurable number of days after publication. Show when the update becomes eligible and allow a manual override.
- [ ] **Update Confidence** — Show the evidence behind each recommendation, including release age, signing team changes, security advisories, rollback availability and prior local failures.
- [ ] Distinguish “update now”, “wait”, “review” and “unknown”. Explain missing or conflicting evidence. Never treat missing data as a safety signal.
- [ ] Keep signature checks, compatibility checks and explicit holds in force regardless of the recommendation. Define how urgent security fixes interact with delays.

### 1.4.1 — App Watch

- [ ] Watch manually installed apps for new Homebrew matches and notify once per new match.
- [ ] Preview the match and source before adoption. Allow dismissing or ignoring a suggestion.

### 1.4.2 — Coffee Break

- [ ] **Silent Hours** — Suggest maintenance windows from local idle patterns and let the user accept or adjust them.
- [ ] **Coffee Break** — Offer one action to start queued updates and previously approved cleanup. Preview the work and respect holds, running apps and cleanup exclusions.

### 1.4.3 — Drag & Drop

- [ ] Accept an app dropped onto Brewbit and offer Homebrew adoption or uninstallation where supported.
- [ ] Verify the target and preview affected files. Require confirmation before making changes.

### 1.4.4 — License Wallet

- [ ] Track licenses, subscriptions, renewal dates and optional reminders.
- [ ] Keep license keys in macOS Keychain. Exclude secrets from logs, exports and shared activity.
