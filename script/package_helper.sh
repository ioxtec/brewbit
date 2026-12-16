#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export BREWBIT_OWNER_UID="$(id -u)"
[[ "$BREWBIT_OWNER_UID" != 0 ]]
cargo build --locked --release -p brewbit-installer
label=local.hoxim.brewbit.installer
stage=$(mktemp -d)
root="$stage/root"
resources="$PWD/dist/Brewbit.app/Contents/Resources"
mkdir -p "$resources" "$root/LaunchDaemons" "$root/PrivilegedHelperTools"
chmod 1755 "$root/PrivilegedHelperTools"
install -m 755 target/release/brewbit-installer "$root/PrivilegedHelperTools/$label"
codesign --force --identifier "$label" --options runtime --sign - "$root/PrivilegedHelperTools/$label"
install -m 644 "installer/$label.plist" "$root/LaunchDaemons/$label.plist"
plutil -lint "$root/LaunchDaemons/$label.plist"
pkgbuild --root "$root" --install-location /Library --ownership recommended --identifier "$label" --version 2.0 --scripts installer/setup "$resources/Brewbit-Install.pkg"
pkgbuild --nopayload --identifier "$label.remove" --version 2.0 --scripts installer/remove "$resources/Brewbit-Remove.pkg"
