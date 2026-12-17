#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app="$PWD/dist/Brewbit.app"
if pgrep -x brewbit >/dev/null; then
    echo "Quit Brewbit from its menu before rebuilding to avoid interrupting an upgrade." >&2
    exit 1
fi
cargo build --release --locked
mkdir -p "$app/Contents/MacOS"
cp target/release/brewbit "$app/Contents/MacOS/"
cp script/Info.plist "$app/Contents/"
if [[ -n "${BREWBIT_VERSION:-}" ]]; then
    plutil -replace CFBundleShortVersionString -string "$BREWBIT_VERSION" "$app/Contents/Info.plist"
    plutil -replace CFBundleVersion -string "${BREWBIT_BUILD:-1}" "$app/Contents/Info.plist"
fi
mkdir -p "$app/Contents/Resources"
cp script/Upgrade.command "$app/Contents/Resources/"
./script/package_helper.sh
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
