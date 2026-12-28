#!/bin/bash
# Run only offscreen checks in a disposable bundle with isolated defaults.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$(mktemp -d "$PWD/target/ui-check.XXXXXX")
trap 'rm -rf "$stage"' EXIT
xcrun swiftc -parse-as-library dashboard/Summary.swift script/test_dashboard.swift -o "$stage/test-dashboard"
TZ=America/Los_Angeles "$stage/test-dashboard"
xcrun swiftc -parse-as-library -target arm64-apple-macos14.0 dashboard/{Summary,QuickSearch,Shortcuts}.swift \
    script/test_search.swift -o "$stage/test-search"
"$stage/test-search"
app="$stage/Brewbit.app"
ditto "${BREWBIT_DIST:-dist}/Brewbit.app" "$app"
plutil -replace CFBundleIdentifier -string local.hoxim.brewbit.quality "$app/Contents/Info.plist"
codesign --force --sign - "$app"
for lang in en pl de es; do
    case "$lang" in
        en) title="Brewbit settings" ;;
        pl) title="Ustawienia Brewbit" ;;
        de) title="Brewbit-Einstellungen" ;;
        es) title="Ajustes de Brewbit" ;;
    esac
    output=$("$app/Contents/MacOS/brewbit" --verify-ui -AppleLanguages "($lang)")
    echo "$output"
    [[ "$output" == *"$title"* ]] || exit 1
done
