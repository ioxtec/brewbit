# Changelog

## 1.3.8

- Search local apps and Brewbit actions with Option-Command-B. Send a query to the Homebrew catalog without installing anything.
- Jump to search and Mac overview from the compact menu panel, filter version changes and use a native glass sidebar on supported Macs.
- Open Quick Search, Mac Overview and the app catalog with Apple Shortcuts.
- Track updates, disk space and version changes in Mac overview. Add a weekly Brewbit widget to your desktop.
- Optionally keep local copies of supported apps and restore a previous version after an update.
- Save Homebrew profiles, compare Macs and opt in to schedule sync through iCloud Drive.

## 1.3.7

- Open Mac overview from the menu for interactive 7- and 30-day charts, version changes, protection status, disk space and login information.
- Review successful updates, reclaimed space and estimated hands-on time saved, assuming 30 seconds per successful update.
- Add a small or medium Brewbit widget for the past week. Only aggregate counts and byte totals are shared.

## 1.3.6

- Optionally save local copies before eligible Homebrew, Sparkle and GitHub app updates. Choose a storage limit and expiry period.
- Review previous versions under Apps → Previous app versions. Restore a compatible signed app after confirmation.
- Flag launch requests rejected in the app browser and recent macOS crash reports matching the updated version.

## 1.3.5

- Save Work, Home and Development Homebrew profiles. Review all missing packages before installing them together.
- Optionally share the Homebrew schedule and profiles via iCloud Drive. Compare Mac inventories and recent app activity under Apps → Backups and Sync.

## 1.3.4

- Find app management, update controls, history and logs in dedicated submenus.
- Check Brewbit's own version, update status and release notes together in the Brewbit submenu.

## 1.3.3

- Assign the installed Brewbit bundle to the active Mac administrator when permitted, reducing Sparkle authorization prompts.
- Inspect the signing certificate, Team ID, signature integrity, Gatekeeper evidence and declared access for an installed app.
- Compare signing teams with the first verified local observation. Flag archived GitHub repositories alongside existing Homebrew maintenance warnings.
- Review FileVault, Gatekeeper, System Integrity Protection and firewall status. Follow signature scan progress across Homebrew and standalone apps.

## 1.3.2

- Browse themed collections, save favorites and find curated free or open source apps. Search for a product such as Photoshop to see suggested alternatives.
- Review multiple new installations together and follow their progress. A failed item leaves the rest of the queue running.
- Show optional screenshots and ratings for selected Mac App Store editions in app details.

## 1.3.1

- Review possible leftovers from removed apps, old caches and logs, and forgotten DMG or PKG downloads in Smart Clean 2.0.
- Select old Xcode DerivedData folders, Cargo downloads, npm cache or logs, and Docker Desktop host logs for Trash. Review paths and estimated size before confirming.
- Keep local scans available if a Homebrew preview fails. Monthly cleanup is unchanged.

## 1.3.0

- See bundle size, source, date added, last use and usage count in Installed.
- Sort by name, size or usage and filter for apps unused for at least 30, 60 or 90 days.
- Identify duplicate bundle IDs and Intel-only Mac apps that require Rosetta on Apple Silicon.

## 1.2.0

- Include selected Mac App Store, Sparkle and GitHub updates in scheduled installations and Update Now. Existing monitoring preferences stay read-only until installation is enabled.
- Verify compatible signed applications, defer running apps and keep unsupported releases accessible at their source. Mac App Store updates require prior authorization for mas.
- Hold an app or skip a version across external providers and review attempts in history.

## 1.1.0

- Search installed Homebrew casks, Mac App Store apps and standalone apps in /Applications and ~/Applications together.
- Choose Uninstall from an installed app's row or details and review its path and size. Standalone apps move to Trash after confirmation. Documents, settings and background services stay in place.
- Open the update source from a single button with an aligned label, arrow and action-specific tooltip.

## 1.0.2

- Follow validated GitHub release redirects when checking Sparkle feeds for apps such as Watra.
- Show the app name and update source when a feed check fails. The tooltip retains the overall feed count.

## 1.0.1

- Check for Brewbit updates from the menu without opening Sparkle windows. See the result in the menu and download status beside Brewbit.
- Click the badge during a download to restart as soon as the update is ready and active tasks finish. Automatic mode still waits for ten minutes of inactivity.

## 1.0.0

- Transfer selected Homebrew packages to another Mac with a Brewfile. Review 30 days of updates, failures, durations and estimated reclaimed space.
- Check support status and app signatures. Opt into OSV reports to prioritize security fixes while preserving package rules.
- Monitor Mac App Store, Sparkle and GitHub releases separately. External updates open in their original source.
- Improve VoiceOver labels, distinguish Homebrew actions from other updates and avoid rebuilding hidden views during background work.
- Validate the packaged app, version progression and Sparkle update metadata before publication.

## 0.9.0

- Enable Mac App Store, Sparkle and GitHub Releases monitoring independently. Optionally install mas through Homebrew.
- Review external updates in a dedicated panel section and open the original source for installation.
- Prefer Homebrew for packages it manages and keep migration an explicit choice.

## 0.8.0

- Review Homebrew support status and local signature warnings in Package security.
- Optionally check formulae against OSV, see advisory IDs and known fixed versions, and prioritize affected packages without overriding update rules.
- Display partial scan coverage and distinguish unavailable trust services from individual signature failures.

## 0.7.0

- Open History and statistics from the menu to review 30 days of package activity, versions, durations, failures and estimated space reclaimed.
- Filter failed operations and distinguish unverified updates from confirmed successes.

## 0.6.0

- Export installed Homebrew formulae and casks to a Brewfile in iCloud Drive or a folder of your choice.
- Review missing packages on another Mac and install only selected entries. The migration dialog explains which settings and user data are excluded.

## 0.5.0

- Explore the redesigned catalog by category, popularity or new arrivals. View screenshots and recent releases without losing your search or scroll position.
- Choose automatic, semi-automatic or manual Brewbit updates. By default, restart after ten idle minutes or click Update sooner. Scheduled reminders appear in the panel.
- Preview Homebrew cleanup, unused dependencies and old downloads in Smart Clean. Review one group at a time before permanent removal.
- Optionally clean completed Homebrew downloads older than 120 days every 30 days.
- Uninstall a Homebrew cask from its details. Move selected private logs and caches to Trash only after a successful uninstall.

## 0.4.0

- Browse apps by category, 30-day Homebrew popularity, new arrivals, installed apps, pending updates and adoption candidates.
- Open the info button to see package details, a screenshot and recent GitHub releases when available. Start installation or adoption from the same view.
- Keep the current search and scroll position when returning from details.

## 0.3.0

- Defer recognized running applications and check again before upgrading.
- Use Update rules in the menu to skip a version or hold a package. Brewbit's Terminal script follows these rules.
- Retry temporary network failures after 5, 15 and 45 minutes.
- Set custom installation hours, including windows across midnight.
- Add a presentation pause, quiet mode, optional weekly summaries and menu bar icon hiding.
- Review Sparkle download stages, restart blockers, estimated checks and installer connectivity in tabbed settings.
- Optionally start scheduled Homebrew installations only on AC power or within a local time window. Checks continue normally and Update Now bypasses these restrictions.
- See why an installation is waiting in the menu bar panel.

## 0.2.5

- The menu bar panel now groups footer icons closer to their labels and leaves more space below the divider.

## 0.2.4

- Restart Brewbit automatically in the background when a signed update is ready and Brewbit is free. Saved idle preferences are preserved.
- Click Update next to Brewbit to install a downloaded update. Running Homebrew tasks finish before the restart.
- Dismiss the menu bar panel by clicking the desktop or another app.
- Find illustrated setup instructions and a local macOS installer builder in the repository.

## 0.2.3

- Use Brewbit in English, Polish, German or Spanish. The interface follows your macOS language preferences.
- Recognize Brewbit by its new amber coffee cup icon.
- Look for the matching monochrome cup in the menu bar when everything is up to date. Update, lock and warning symbols still show when needed.

## 0.2.2

- Find the “Uaktualnij teraz” button and its download icon next to the pending update count.
- See labels and more descriptive tooltips for the menu bar panel's bottom controls.
- Keep the catalog, check and log buttons in the same positions when updates appear.

## 0.2.1

- Use the compact menu bar panel to install pending updates immediately or wait until the Mac is idle.
- Scroll through the catalog, installed apps and migration suggestions without paging.
- Open an application's website or launch its installed copy directly from search results.
- Show Finder icons and tool logos in the menu. Online catalog icons can be disabled in Settings.

## 0.2.0

- Keep the menu bar icon stationary during upgrades. Progress stays in the panel and tooltip.
- Check for Brewbit updates every six hours and verify the signed Sparkle feed and archive.
- Wait for ten minutes of inactivity and completion of Homebrew work before automatic restarts.
- Configure self-updates in Settings or check manually and open release history from the More menu.
- Install this version manually once when upgrading from 0.1.0.

## 0.1.0

- Monitor Homebrew formulae and casks from a native macOS menu bar popover.
- View pending upgrades, live progress and recently updated versions.
- Open the app browser, refresh updates and view logs using icons with Polish tooltips.
- Check every six hours and install during idle time, including self-updating casks by default.
- Search the cask catalog and review suggestions for bringing manually installed apps into Homebrew.
- Optionally authorize eligible package upgrades via a local helper without saving passwords.
