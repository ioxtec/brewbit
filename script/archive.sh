#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -m)" == arm64 ]]
version=$(python3 script/release.py)
export MACOSX_DEPLOYMENT_TARGET=14.0
BREWBIT_VERSION="$version" BREWBIT_BUILD="${GITHUB_RUN_NUMBER:-1}" ./script/build_and_run.sh --build
cd dist
codesign --verify --strict Brewbit.app
[[ "$(plutil -extract CFBundleShortVersionString raw Brewbit.app/Contents/Info.plist)" == "$version" ]]
zip="Brewbit-$version-macOS-arm64.zip"
ditto -c -k --sequesterRsrc --keepParent Brewbit.app "$zip"
shasum -a 256 "$zip" > "$zip.sha256"
shasum -a 256 -c "$zip.sha256"
if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
    echo "version=$version" >> "$GITHUB_OUTPUT"
fi
