#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
helper=target/release/brewbit-installer
export HOMEBREW_NO_AUTO_UPDATE=1
for name in tailscale-app nordvpn temurin adguard synology-drive; do
    file=$(brew --cache --cask "$name")
    if [[ "$file" == *.dmg ]]; then
        mount=$(mktemp -d)
        hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$mount" "$file" >/dev/null
        trap 'hdiutil detach "$mount" >/dev/null' EXIT
        file=$(find "$mount" -maxdepth 1 -iname '*.pkg' | head -1)
    fi
    "$helper" --audit "$name" "$file"
    if [[ -n "${mount:-}" ]]; then
        hdiutil detach "$mount" >/dev/null
        trap - EXIT
        unset mount
    fi
done
if "$helper" --audit nordvpn "$(brew --cache --cask tailscale-app)"; then
    echo "Unexpected acceptance of a different publisher" >&2
    exit 1
fi
echo "Cross-publisher rejection confirmed"
