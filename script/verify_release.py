"""Verify the assembled ZIP, Sparkle feed and compatibility with the last release."""
import hashlib
import json
import os
import plistlib
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from appcast import NS, RELEASES, sign
from release import git, version_tuple


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify_metadata(info, previous, item, archive):
    version = info["CFBundleShortVersionString"]
    for key in ("CFBundleIdentifier", "SUPublicEDKey", "SUFeedURL"):
        require(info[key] == previous[key], f"Review migration before changing {key}")
    for key in ("SUVerifyUpdateBeforeExtraction", "SURequireSignedFeed"):
        require(info.get(key) is True, f"Missing {key}")
    require(set(info["CFBundleLocalizations"]) == {"en", "pl", "de", "es"}, "Missing localization")
    for key, field in (("CFBundleVersion", "version"), ("CFBundleShortVersionString", "shortVersionString"),
                       ("LSMinimumSystemVersion", "minimumSystemVersion")):
        require(item.findtext(f"{{{NS}}}{field}") == info[key], f"Feed mismatch for {key}")
    enclosure = item.find("enclosure")
    require(enclosure is not None, "Missing enclosure")
    require(enclosure.get("length") == str(archive.stat().st_size), "Incorrect download size")
    require(enclosure.get("url") == f"{RELEASES}/v{version}/{archive.name}", "Unexpected archive URL")
    require(item.findtext("description", "").strip(), "Missing release notes")
    return enclosure.attrib[f"{{{NS}}}edSignature"]


def verify(directory):
    require(git("rev-parse", "--is-shallow-repository") == "false", "Use a full checkout")
    version = plistlib.loads((directory / "Brewbit.app/Contents/Info.plist").read_bytes())["CFBundleShortVersionString"]
    archive = directory / f"Brewbit-{version}-macOS-arm64.zip"
    checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
    require(Path(f"{archive}.sha256").read_text().strip() == f"{checksum}  {archive.name}", "ZIP checksum mismatch")
    feed = directory / "appcast.xml"
    sign("--verify", feed)
    items = ET.parse(feed).findall("./channel/item")
    require(len(items) == 1, "Expected exactly one appcast item")
    tag = git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*", "HEAD^")
    require(version_tuple(version) > version_tuple(tag[1:]), "Version did not increase")
    previous = plistlib.loads(git("show", f"{tag}:script/Info.plist").encode())
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["ditto", "-x", "-k", archive, tmp], check=True)
        app = Path(tmp) / "Brewbit.app"
        info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
        require(info["CFBundleShortVersionString"] == version, "Archive version mismatch")
        shortcuts = json.loads((app / "Contents/Resources/Metadata.appintents/extract.actionsdata").read_bytes())
        required = {"BrewbitSearch", "BrewbitCatalog", "BrewbitOverview"}
        require(required <= set(shortcuts["actions"]), "Missing App Intents")
        require(required <= {item["actionIdentifier"] for item in shortcuts["autoShortcuts"]}, "Missing shortcuts")
        widget = app / "Contents/PlugIns/BrewbitWidget.appex"
        widget_info = plistlib.loads((widget / "Contents/Info.plist").read_bytes())
        require((app / "Contents/Frameworks/BrewbitDashboard.dylib").is_file(), "Missing dashboard")
        require(widget_info["CFBundleIdentifier"] == info["CFBundleIdentifier"] + ".widget", "Widget ID mismatch")
        for key in ("CFBundleVersion", "CFBundleShortVersionString"):
            require(widget_info[key] == info[key], f"Widget {key} mismatch")
        if os.environ.get("APPLE_RELEASE") or info.get("BrewbitWidgetGroup"):
            require(widget_info["BrewbitWidgetGroup"] == info["BrewbitWidgetGroup"], "Widget group mismatch")
            for target in (app, widget):
                rights = plistlib.loads(subprocess.check_output(["codesign", "-d", "--entitlements", "-", "--xml", target]))
                require(rights["com.apple.security.application-groups"] == [info["BrewbitWidgetGroup"]], "App group mismatch")
                if target == widget:
                    require(rights["com.apple.security.app-sandbox"] is True, "Widget sandbox missing")
        build = int(info["CFBundleVersion"])
        require(build == int(git("rev-list", "--count", "HEAD")) > int(git("rev-list", "--count", tag)),
                "Unexpected Sparkle build number")
        signature = verify_metadata(info, previous, items[0], archive)
        subprocess.run(["xcrun", "swift", "script/verify.swift", previous["SUPublicEDKey"], signature, archive], check=True)
        subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
        binary = app / "Contents/MacOS/brewbit"
        subprocess.run(["lipo", binary, "-verify_arch", "arm64"], check=True)
        for resource in ("Brewbit.icns", "Brewbit-Install.pkg", "Brewbit-Remove.pkg", "Upgrade.command"):
            require((app / "Contents/Resources" / resource).is_file(), f"Missing {resource}")
        require(os.access(app / "Contents/Resources/Upgrade.command", os.X_OK), "Terminal script is not executable")
        require((app / "Contents/Frameworks/Sparkle.framework/Sparkle").is_file(), "Missing Sparkle")
    print(f"Verified update metadata and signed ZIP from {tag} to {version} (build {build})")


if __name__ == "__main__":
    verify(Path(os.environ.get("BREWBIT_DIST", "dist")))
