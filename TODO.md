# Brewbit roadmap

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
- [ ] Sign with Developer ID, notarize and validate a downloaded build on a clean Mac.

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

## Additional ideas
- [ ] Smart Delay: wait several days after release before updating.
- [ ] Update Radar: preview release notes and highlight important changes.
- [ ] App Watch: notify when manually installed apps become available in Homebrew.
- [ ] Drag and drop an app to adopt it or uninstall it.
- [ ] License Wallet: manage subscriptions and keep license keys in Keychain.
- [ ] Brewbit Doctor: diagnose Homebrew problems and offer safe repairs.
- [ ] Silent Hours: suggest maintenance windows based on typical idle time.
- [ ] Coffee Break: immediately start queued updates and planned cleanup.
