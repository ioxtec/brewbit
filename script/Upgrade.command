#!/bin/bash
set -eu
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
app="$(dirname "$0")/../MacOS/brewbit"
"$app" --terminal-message intro
if "$app" --terminal-upgrade; then
    "$app" --terminal-message done
else
    exit 1
fi
