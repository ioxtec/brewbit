#!/bin/bash
set -euo pipefail
app=${1:?Missing app}
: "${APPLE_APPLICATION:?Missing Developer ID Application}"
frameworks="$app/Contents/Frameworks"
sign() {
    codesign --force --timestamp --options runtime --sign "$APPLE_APPLICATION" "$@"
}
# Rebuild the embedded packages with the signed privileged executable.
export BREWBIT_DIST
BREWBIT_DIST=$(cd "$(dirname "$app")" && pwd)
./script/package_helper.sh
for pkg in "$app"/Contents/Resources/Brewbit-{Install,Remove}.pkg; do
    productsign --timestamp --sign "${APPLE_INSTALLER:?}" "$pkg" "$pkg.signed"
    mv "$pkg.signed" "$pkg"
    pkgutil --check-signature "$pkg"
done
sparkle="$frameworks/Sparkle.framework/Versions/B"
sign --preserve-metadata=entitlements "$sparkle/XPCServices/Downloader.xpc"
sign "$sparkle/XPCServices/Installer.xpc"
sign "$sparkle/Autoupdate"
sign "$sparkle/Updater.app"
sign "$sparkle"
sign "$app"
codesign --verify --strict --deep --verbose=2 "$app"
codesign -dv --verbose=4 "$app" 2>&1 | grep -F "Authority=$APPLE_APPLICATION"
