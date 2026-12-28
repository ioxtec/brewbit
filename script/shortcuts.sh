#!/bin/bash
set -euo pipefail
out="$PWD/target/shortcuts"
mkdir -p "$out" "$1/Contents/Resources"
for language in pl de es; do
    mkdir -p "$1/Contents/Resources/$language.lproj"
    cp "dashboard/$language.lproj/Localizable.strings" "$1/Contents/Resources/$language.lproj/"
done
triple=arm64-apple-macosx14.0
sdk=$(xcrun --show-sdk-path)
toolchain=$(dirname "$(dirname "$(dirname "$(xcrun --find swiftc)")")")
printf '%s\n' "$PWD/dashboard/Shortcuts.swift" > "$out/sources"
printf '%s\n' "$out/actions.swiftconstvalues" > "$out/values"
echo '["AppIntent","AppShortcutsProvider","AppEnum","AppEntity"]' > "$out/protocols.json"
xcrun swiftc -target "$triple" -module-name BrewbitActions -parse-as-library -O \
    -module-cache-path "$PWD/target/SwiftModuleCache" -emit-object dashboard/Shortcuts.swift \
    -Xfrontend -const-gather-protocols-list -Xfrontend "$out/protocols.json" \
    -emit-const-values-path "$out/actions.swiftconstvalues" -o "$out/actions.o"
xcrun appintentsmetadataprocessor --output "$1/Contents/Resources" --toolchain-dir "$toolchain" \
    --module-name BrewbitActions --sdk-root "$sdk" --xcode-version "$(xcodebuild -version | awk '/Build version/{print $3}')" \
    --platform-family macOS --deployment-target 14.0 --target-triple "$triple" \
    --source-file-list "$out/sources" --swift-const-vals-list "$out/values"
test -s "$1/Contents/Resources/Metadata.appintents/extract.actionsdata"
