#!/bin/bash
set -euo pipefail
app=${1:?Missing app}/Contents
widget="$app/PlugIns/BrewbitWidget.appex"
mkdir -p "$widget/Contents/MacOS" "$app/Frameworks"
cp dashboard/Info.plist "$widget/Contents/"
for key in CFBundleVersion CFBundleShortVersionString; do
    value=$(plutil -extract "$key" raw "$app/Info.plist")
    plutil -insert "$key" -string "$value" "$widget/Contents/Info.plist"
done
flags=(-target arm64-apple-macos14.0 -parse-as-library -O -module-cache-path "$PWD/target/SwiftModuleCache")
lib="$app/Frameworks/BrewbitDashboard.dylib"
xcrun swiftc "${flags[@]}" -emit-library -Xlinker -install_name -Xlinker @rpath/BrewbitDashboard.dylib \
    dashboard/Summary.swift dashboard/QuickSearch.swift dashboard/Dashboard.swift -o "$lib"
xcrun swiftc "${flags[@]}" -application-extension dashboard/Summary.swift dashboard/Widget.swift \
    -o "$widget/Contents/MacOS/BrewbitWidget"
codesign --force --sign - "$lib"
codesign --force --sign - "$widget"
