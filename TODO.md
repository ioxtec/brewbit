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
