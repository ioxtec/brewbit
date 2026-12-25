#!/bin/bash
# Keep local release checks independent from the installed app and development build.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
export BREWBIT_DIST
BREWBIT_DIST=$(mktemp -d "$PWD/target/candidate.XXXXXX")
echo "Candidate directory: $BREWBIT_DIST"
./script/archive.sh
./script/verify_ui.sh
python3 -B script/appcast.py
python3 -B script/verify_release.py
./script/installer.sh "$BREWBIT_DIST/Brewbit.app" "$BREWBIT_DIST"
