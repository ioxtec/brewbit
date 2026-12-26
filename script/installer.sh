#!/bin/bash
# Bind the postinstall ownership handoff to the verified release bundle.
set -euo pipefail
name=Brewbit
identifier=local.hoxim.brewbit
app="${1:-dist/$name.app}"
out="${2:-$(dirname "$app")}"
plist="$app/Contents/Info.plist"
[[ "$(plutil -extract CFBundleIdentifier raw "$plist")" == "$identifier" ]]
version=$(plutil -extract CFBundleShortVersionString raw "$plist")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
codesign --verify --deep --strict "$app"
mkdir -p "$out"
out=$(cd "$out" && pwd)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/root" "$stage/scripts"
hash=$(codesign -dv --verbose=4 "$app" 2>&1 | sed -n 's/^CDHash=//p')
[[ "$hash" =~ ^[0-9a-f]{40}$ ]]
sed "s/@CDHASH@/$hash/" "$(dirname "$0")/app-owner.sh" > "$stage/scripts/postinstall"
chmod 755 "$stage/scripts/postinstall"
bash -n "$stage/scripts/postinstall"
ditto "$app" "$stage/root/$name.app"
cd "$stage"
pkgbuild --analyze --root root components.plist
# Never let Installer replace another checkout, a mounted copy or a newer release.
plutil -replace 0.BundleIsRelocatable -bool NO components.plist
plutil -replace 0.BundleIsVersionChecked -bool YES components.plist
plutil -replace 0.BundleHasStrictIdentifier -bool YES components.plist
plutil -replace 0.BundleOverwriteAction -string upgrade components.plist
pkgbuild --root root --component-plist components.plist --install-location /Applications \
    --identifier "$identifier.pkg" --version "$version" --ownership recommended --scripts scripts app.pkg
cat >distribution.xml <<XML
<installer-gui-script minSpecVersion="2">
    <title>$name $version</title>
    <options customize="never" allow-external-scripts="no" hostArchitectures="arm64"/>
    <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
    <volume-check><allowed-os-versions><os-version min="14.0"/></allowed-os-versions></volume-check>
    <choices-outline><line choice="app"/></choices-outline>
    <choice id="app" visible="false"><pkg-ref id="$identifier.pkg"/></choice>
    <pkg-ref id="$identifier.pkg" version="$version" onConclusion="none">app.pkg</pkg-ref>
</installer-gui-script>
XML
pkg="$name-$version-macOS-arm64.pkg"
productbuild --distribution distribution.xml --package-path . "$pkg"
pkgutil --expand-full "$pkg" expanded
cmp scripts/postinstall expanded/app.pkg/Scripts/postinstall
[[ -x expanded/app.pkg/Scripts/postinstall ]]
payload="expanded/app.pkg/Payload"
[[ "$(ls -A "$payload")" == "$name.app" ]]
codesign --verify --deep --strict "$payload/$name.app"
# Compare files and symlink targets without following the framework aliases.
python3 - root "$payload" <<'PYTHON'
import hashlib
from pathlib import Path
import sys

def manifest(root):
    for path in root.rglob("*"):
        if path.is_symlink():
            entry = ("link", path.readlink())
        elif path.is_file():
            with path.open("rb") as source:
                digest = hashlib.sha256()
                for block in iter(lambda: source.read(1024 * 1024), b""):
                    digest.update(block)
            entry = ("file", digest.digest(), path.stat().st_mode & 0o111)
        else:
            entry = ("directory",)
        yield path.relative_to(root), entry

if dict(manifest(Path(sys.argv[1]))) != dict(manifest(Path(sys.argv[2]))):
    sys.exit("Installer contents differ from the source bundle")
PYTHON
shasum -a 256 "$pkg" > "$pkg.sha256"
mv "$pkg" "$pkg.sha256" "$out/"
echo "Unsigned local installer: $out/$pkg"
