#!/usr/bin/env bash
# Builds target/release/Awake.app. Pass --install to copy it to ~/Applications.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release

app=target/release/Awake.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp target/release/awake "$app/Contents/MacOS/Awake"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Awake</string>
    <key>CFBundleIdentifier</key><string>io.github.ramanic.awake</string>
    <key>CFBundleExecutable</key><string>Awake</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>${version}</string>
    <key>CFBundleVersion</key><string>${version}</string>
    <key>LSMinimumSystemVersion</key><string>12.0</string>
    <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
# Ad-hoc signature so Gatekeeper accepts a locally built app.
codesign --force --sign - "$app"
echo "Built $app"

if [[ "${1:-}" == "--install" ]]; then
    mkdir -p "$HOME/Applications"
    rm -rf "$HOME/Applications/Awake.app"
    cp -R "$app" "$HOME/Applications/"
    echo "Installed to ~/Applications/Awake.app"
fi
