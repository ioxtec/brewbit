<div align="center">
  <img src="assets/Brewbit.svg" width="104" alt="">
  <h1>Brewbit</h1>
  <p><strong>Keep your Mac apps and Homebrew tools up to date while you’re away.</strong></p>
  <p>A native menu bar app for Apple silicon · macOS 14+ · Homebrew</p>
  <p><a href="https://github.com/ioxtec/brewbit/releases/latest"><strong>Download Brewbit for Mac</strong></a> &nbsp;·&nbsp; <a href="#get-started">Installation</a> &nbsp;·&nbsp; <a href="GUIDE.md">User guide</a> &nbsp;·&nbsp; <a href="CHANGELOG.md">What’s new</a></p>
</div>

Brewbit picks up the apps and command-line tools you install through Homebrew. It checks at launch and every six hours by default. Let it wait for ten minutes of inactivity, or click **Update now** before you step away.

<p align="center">
  <img src="assets/screenshots/queue.png" width="344" alt="Brewbit is downloading Node, verifying GitHub CLI and waiting to update Python. Recent updates show the old and new versions.">
</p>

## Get started

1. Install [Homebrew](https://brew.sh/) if you don’t already have it. The app catalog requires Homebrew 7.
2. Download the **.pkg** from the [latest release](https://github.com/ioxtec/brewbit/releases/latest). Open the signed, notarized installer. Prefer a ZIP? [Verify and install it manually](GUIDE.md#download).
3. Open **Brewbit** from Applications and click the coffee cup in the menu bar. **Check** previews updates. **Update now** starts installing eligible updates.

The interface is available in English, Polish, German and Spanish. Brewbit can [update itself](GUIDE.md#updating-brewbit) through Sparkle.

## Decide when updates run

- **In the middle of a project?** Hold a package or skip one version. Brewbit defers recognized running apps and checks again after they quit.
- **Working on battery?** Limit scheduled installs to AC power or set a time window, even one that crosses midnight.
- **Giving a presentation?** Pause automatic installs, background restarts and alerts from Settings.

Apps installed outside Homebrew can have updates too. Enable **Mac App Store**, **Sparkle** or **GitHub Releases** in [Other update sources](GUIDE.md#other-update-sources). Monitoring and automatic installation are separate choices. Some updates still need administrator approval or the publisher’s installer.

## Find an app without leaving the keyboard

Press <kbd>⌥</kbd> <kbd>⌘</kbd> <kbd>B</kbd> to open Quick Search. Type a name to launch a local app or send the same search to Homebrew. You can also open the catalog, search or Mac overview from [Apple Shortcuts](GUIDE.md#interface-and-shortcuts).

<p align="center">
  <img src="assets/screenshots/search.png" width="540" alt="Quick Search with keyboard navigation and shortcuts to Mac overview, the app catalog, history, settings and the activity log">
</p>

Browse [curated collections](GUIDE.md#app-browser), save favorites and review a queue of apps to install together. Already downloaded an app from its developer? **Apps → To adopt** shows potential Homebrew matches for you to review.

## See what changed this week

Click the chart icon to compare the last **7 or 30 days**. Search version history by app or version, check available disk space and review FileVault, Gatekeeper, SIP and firewall status. A small or medium [desktop widget](GUIDE.md#mac-overview-and-widget) shows the week’s activity at a glance.

<p align="center">
  <img src="assets/screenshots/overview.png" width="780" alt="Mac overview showing a seven-day update chart, reclaimed space, estimated time saved, Mac protection, login items and version changes">
</p>

*Screenshots use sample data. Time saved is an estimate based on 30 seconds per successful update.*

## When an update goes wrong

Before your next update, enable [local backups](GUIDE.md#previous-app-versions) in **Apps → Previous app versions → Settings**. Set a space limit and expiry period. If a supported app starts crashing, review the warning and choose whether to restore the previous signed version.

Rollback replaces the app bundle only. It leaves your documents and settings in place. Homebrew may still report the newer version.

## More ways to manage your Mac

| I want to… | Where to start |
| --- | --- |
| Find rarely used apps or duplicate installations | **Apps → Installed** shows size, last use and Intel-only apps. |
| Free up disk space | [Smart Clean](GUIDE.md#smart-clean-and-uninstalling) previews caches, leftover files and developer downloads before removal. |
| Check who signed an app | [Security and privacy](GUIDE.md#security-and-privacy) shows the developer, signature status and declared permissions. |
| Set up a second Mac | [Backups and Sync](GUIDE.md#backups-and-sync) saves Homebrew profiles, compares inventories and optionally shares your schedule through iCloud Drive. |

[Build from source](GUIDE.md#build-from-source) · [Roadmap](TODO.md) · [Report an issue](https://github.com/ioxtec/brewbit/issues)
