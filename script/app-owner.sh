#!/bin/bash
# Installer runs this after placing the bundle. Stay on the boot volume and
# never assign a system-wide application to a non-admin or a login window.
set -euo pipefail
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
[[ "${3:-}" == / ]] || exit 0
uid=$(/usr/bin/stat -f %u /dev/console)
[[ "$uid" =~ ^[0-9]+$ && "$uid" -ge 501 ]] || exit 0
groups=$(/usr/bin/id -G "$uid")
[[ " $groups " == *" 80 "* ]] || exit 0
gid=$(/usr/bin/id -g "$uid")
[[ "$gid" =~ ^[0-9]+$ ]] || exit 1

app=/Applications/Brewbit.app
[[ -d "$app" && ! -L "$app" ]] || exit 1
cd -P "$app"
[[ "$PWD" == "$app" ]] || exit 1
# Installer can skip the payload if a newer build is already installed.
# Bind the ownership change to this exact signed build, not just its name.
expected='@CDHASH@'
actual=$(/usr/bin/codesign -dv --verbose=4 . 2>&1 | /usr/bin/sed -n 's/^CDHash=//p')
[[ "$actual" == "$expected" ]] || exit 0
/usr/bin/codesign --verify --deep --strict "-R=identifier \"local.hoxim.brewbit\" and cdhash H\"$expected\"" .
# Reject unexpected owners, writable entries, hard links and special files.
unsafe=$(/usr/bin/find -P -x . \( ! -user root -o -type f -links +1 -o ! -type l -perm +6022 -o ! -type f ! -type d ! -type l \) -print)
if [[ -n "$unsafe" ]]; then
    echo "Brewbit: unexpected bundle ownership or permissions. Ownership unchanged." >&2
    exit 0
fi
[[ "$(/usr/bin/stat -f %u /dev/console)" == "$uid" ]] || exit 1
# App Management policy can deny ownership changes independently of root.
# Keep the signed install usable and allow Sparkle to request authorization.
if ! /usr/sbin/chown -n -R -P -x "$uid:$gid" .; then
    echo "Brewbit: macOS restricted ownership changes. Updates may require authorization." >&2
fi
