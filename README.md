<div align="center">

# Brewbit

**See what needs updating on your Mac. Let Homebrew handle it when you step away.**

[Download Brewbit for Apple Silicon](https://github.com/ioxtec/brewbit/releases/latest) · [Installation](#get-started) · [Full guide](GUIDE.md)

macOS 14 or later · Homebrew · English, Polish, German and Spanish

</div>

<p align="center">
  <img src="assets/screenshots/updates.png" width="406" alt="Brewbit menu bar panel showing Firefox being verified, Obsidian downloading and Blender waiting">
</p>

## Know what changed

Smart Inventory in **Apps → Installed** shows size, usage, duplicate copies and Intel-only apps. Filter by 30, 60 or 90 days of inactivity.

Brewbit can also install supported updates from the Mac App Store, Sparkle and GitHub Releases. Choose providers and enable installation in **Other update sources**. [Check compatibility and permissions](GUIDE.md#other-update-sources).


Open Brewbit from the menu bar to see which packages are waiting, which are downloading and which have finished. The last verified updates stay visible after a restart, with the old and new versions side by side.

## Choose a quiet moment

Brewbit checks at launch and every six hours by default. Change the interval in **Settings**, or let automatic installation wait until your Mac has been idle for ten minutes.

Want to check before a meeting? **Check** refreshes the list without installing anything. **Update now** starts the upgrade immediately.

## Keep Brewbit up to date

Brewbit can update itself in the background. When a download is ready,
click **Update** beside the app name to restart after any current work finishes.
Click outside the panel to dismiss it.

## Find your next app

Search the Homebrew catalog by app name, see what’s installed and review apps you already own under **To adopt**. You decide which ones to bring under Homebrew management. Homebrew checks compatibility before taking over.

<p align="center">
  <img src="assets/screenshots/catalog.png" width="686" alt="Brewbit catalog with search, installed apps and an option to bring IINA under Homebrew management">
</p>

*Screenshots use sample apps and versions.*

## Get started

1. You’ll need an Apple Silicon Mac running macOS 14 or later with [Homebrew](https://brew.sh/). The app catalog requires Homebrew 7.
2. [Download the latest release](https://github.com/ioxtec/brewbit/releases/latest) and follow the [verification and installation steps](GUIDE.md#download).
3. Open Brewbit from Applications and choose **Settings** to set your update preferences.

The [release workflow](script/APPLE_RELEASE.md) requires Developer ID signatures and Apple notarization for new releases. Earlier downloads and local builds may trigger Gatekeeper warnings.

[Updating from 0.1.0](GUIDE.md#updating-brewbit) · [How scheduling works](GUIDE.md#scheduled-updates) · [Optional installer service](GUIDE.md#optional-macos-installer-service)
