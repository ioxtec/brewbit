#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -z "${APPLE_APPLICATION:-}" ]]; then
    cargo build --locked --release -p brewbit-installer
fi
label=local.hoxim.brewbit.installer
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root="$stage/root"
resources="${BREWBIT_DIST:-$PWD/dist}/Brewbit.app/Contents/Resources"
mkdir -p "$resources" "$root/LaunchDaemons" "$root/PrivilegedHelperTools"
chmod 1755 "$root/PrivilegedHelperTools"
install -m 755 target/release/brewbit-installer "$root/PrivilegedHelperTools/$label"
helper="$root/PrivilegedHelperTools/$label"
if [[ -n "${APPLE_APPLICATION:-}" ]]; then
    codesign --force --timestamp --identifier "$label" --options runtime --sign "$APPLE_APPLICATION" "$helper"
    codesign --verify --strict "$helper"
else
    codesign --force --identifier "$label" --options runtime --sign - "$helper"
fi
install -m 644 "installer/$label.plist" "$root/LaunchDaemons/$label.plist"
plutil -lint "$root/LaunchDaemons/$label.plist"
pkgbuild --root "$root" --install-location /Library --ownership recommended --identifier "$label" --version 2.1 --scripts installer/setup "$resources/Brewbit-Install.pkg"
pkgbuild --nopayload --identifier "$label.remove" --version 2.1 --scripts installer/remove "$resources/Brewbit-Remove.pkg"
