#!/usr/bin/env bash
# Builds target/release/Awake.app for this Mac.
#   --install    also copy it to ~/Applications
#   --release    build a universal (Apple Silicon and Intel) app and zip it for a GitHub release
set -euo pipefail
cd "$(dirname "$0")/.."

mode="${1:-}"
case "$mode" in
    "" | --install | --release) ;;
    *) echo "usage: $0 [--install | --release]" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/release/Awake.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"

if [[ "$mode" == "--release" ]]; then
    cargo build --release --target aarch64-apple-darwin
    cargo build --release --target x86_64-apple-darwin
    lipo -create -output "$app/Contents/MacOS/Awake" \
        target/aarch64-apple-darwin/release/awake target/x86_64-apple-darwin/release/awake
else
    cargo build --release
    cp target/release/awake "$app/Contents/MacOS/Awake"
fi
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

if [[ "$mode" == "--release" ]]; then
    zip="target/release/Awake-${version}-macos-universal.zip"
    rm -f "$zip"
    # ditto keeps the bundle's signature and permissions intact.
    ditto -c -k --keepParent "$app" "$zip"
    shasum -a 256 "$zip"
fi

if [[ "$mode" == "--install" ]]; then
    mkdir -p "$HOME/Applications"
    rm -rf "$HOME/Applications/Awake.app"
    cp -R "$app" "$HOME/Applications/"
    echo "Installed to ~/Applications/Awake.app"
fi
