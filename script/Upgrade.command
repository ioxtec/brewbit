#!/bin/bash
set -eu
export PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
brew=/opt/homebrew/bin/brew
if [[ ! -x "$brew" ]]; then brew=/usr/local/bin/brew; fi
echo 'Brewbit · Dokończenie aktualizacji Homebrew'
echo 'Jeśli sudo poprosi o hasło administratora, wpisz je tutaj. Znaki będą niewidoczne.'
echo "$brew upgrade --greedy-auto-updates"
if HOMEBREW_NO_AUTO_UPDATE=1 "$brew" upgrade --greedy-auto-updates; then
    echo 'Gotowe. W menu Brewbit wybierz „Sprawdź i uaktualnij”, aby odświeżyć stan.'
else
    echo 'Aktualizacja nie powiodła się. Sprawdź komunikaty powyżej.'
    exit 1
fi
