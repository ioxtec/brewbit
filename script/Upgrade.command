#!/bin/bash
set -eu
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
brew=/opt/homebrew/bin/brew
if [[ ! -x "$brew" ]]; then brew=/usr/local/bin/brew; fi
app="$(dirname "$0")/../MacOS/brewbit"
"$app" --terminal-message intro
unset HOMEBREW_UPGRADE_GREEDY HOMEBREW_UPGRADE_AUTO_UPDATES_CASKS
scope=--greedy
if [[ "$(/usr/bin/defaults read local.hoxim.brewbit SkipSelfUpdating 2>/dev/null || true)" == 1 ]]; then scope=--greedy-latest; fi
echo "$brew upgrade $scope"
if HOMEBREW_NO_AUTO_UPDATE=1 "$brew" upgrade $scope; then
    "$app" --terminal-message done
else
    "$app" --terminal-message failed
    exit 1
fi
