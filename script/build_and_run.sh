#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app="${BREWBIT_DIST:-$PWD/dist}/Brewbit.app"
if [[ -n "${BREWBIT_DIST:-}" ]]; then
    [[ "${1:-}" == --build && "$BREWBIT_DIST" == /* && ! -e "$app" && ! -L "$app" ]] || {
        echo "Isolated builds require --build and a fresh absolute output directory." >&2
        exit 1
    }
elif pgrep -x brewbit >/dev/null; then
    echo "Quit Brewbit from its menu before rebuilding to avoid interrupting an upgrade." >&2
    exit 1
fi
./script/sparkle.sh
./script/shortcuts.sh "$app"
# Include the object hash in Cargo's fingerprint when only the intents changed.
intent="$PWD/target/shortcuts/$(shasum -a 256 target/shortcuts/actions.o | cut -d' ' -f1).o"
cp target/shortcuts/actions.o "$intent"
cargo rustc --release --locked --bin brewbit -- \
    -C link-arg="$intent" \
    -L "native=$(xcrun --show-sdk-path)/usr/lib/swift" -C link-arg=-Wl,-rpath,/usr/lib/swift
mkdir -p "$app/Contents/MacOS"
cp target/release/brewbit "$app/Contents/MacOS/"
cp script/Info.plist "$app/Contents/"
if [[ -n "${BREWBIT_VERSION:-}" ]]; then
    plutil -replace CFBundleShortVersionString -string "$BREWBIT_VERSION" "$app/Contents/Info.plist"
fi
build=$(git rev-list --count HEAD 2>/dev/null || echo 1)
plutil -replace CFBundleVersion -string "$build" "$app/Contents/Info.plist"
mkdir -p "$app/Contents/Frameworks" "$app/Contents/Resources"
ditto target/sparkle/Sparkle.framework "$app/Contents/Frameworks/Sparkle.framework"
cp target/sparkle/LICENSE "$app/Contents/Resources/Sparkle-LICENSE"
notices="$app/Contents/Resources/Artwork"
mkdir -p "$notices/devicon"
cp assets/NOTICE.txt assets/pipx-LICENSE "$notices/"
cp assets/devicon/LICENSE "$notices/devicon/"
cp script/Upgrade.command "$app/Contents/Resources/"
./script/package_helper.sh
./script/dashboard.sh "$app"
xcrun swift script/app_icon.swift assets/Brewbit.svg target/Brewbit.iconset
iconutil -c icns target/Brewbit.iconset -o "$app/Contents/Resources/Brewbit.icns"
plutil -replace CFBundleIconFile -string Brewbit.icns "$app/Contents/Info.plist"
codesign --force --sign - "$app"
case "${1:-run}" in
    --build) ;;
    --verify)
        started=$(date +%s)
        open -n -W "$app" --args --verify
        [[ $(stat -f %m "$HOME/Library/Logs/Brewbit-verify.log") -ge $started ]]
        tail -n 1 "$HOME/Library/Logs/Brewbit-verify.log" | grep -Fx 'Scan complete'
        ;;
    run) open "$app" ;;
    *) exit 2 ;;
esac
