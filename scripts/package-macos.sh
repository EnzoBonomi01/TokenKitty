#!/usr/bin/env bash
# Builds target/macos/TokenKitty.app for Apple silicon and Intel, and zips it for a release.
# Usage: scripts/package-macos.sh [VERSION]
set -euo pipefail
cd "$(dirname "$0")/.."

export MACOSX_DEPLOYMENT_TARGET=13.0
targets=(aarch64-apple-darwin x86_64-apple-darwin)
rustup target add "${targets[@]}"
binaries=()
for target in "${targets[@]}"; do
  cargo build --release --locked -p tokenkitty --target "$target"
  binaries+=("../$target/release/tokenkitty")
done
version="${1:-$(cargo pkgid -p tokenkitty | sed 's/.*[@#]//')}"
version="${version%%[-+]*}" # macOS only takes numbers here: 1.2.0-rc.1 becomes 1.2.0.

mkdir -p target/macos
cd target/macos
app=TokenKitty.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/tokenkitty" "${binaries[@]}"
cp ../../assets/icon.icns ../../LICENSE "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>pt-BR</string>
	<key>CFBundleExecutable</key>
	<string>tokenkitty</string>
	<key>CFBundleIconFile</key>
	<string>icon</string>
	<key>CFBundleIdentifier</key>
	<string>io.github.enzobonomi01.tokenkitty</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>TokenKitty</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$version</string>
	<key>CFBundleVersion</key>
	<string>$version</string>
	<key>LSMinimumSystemVersion</key>
	<string>$MACOSX_DEPLOYMENT_TARGET</string>
	<key>LSUIElement</key>
	<true/>
	<key>NSHighResolutionCapable</key>
	<true/>
</dict>
</plist>
PLIST
# Apple silicon only runs signed code. This signature needs no Apple account, so Gatekeeper
# still asks the user to allow the app once.
codesign --force --sign - "$app"

ditto -c -k --keepParent "$app" tokenkitty-macos.zip
shasum -a 256 tokenkitty-macos.zip > tokenkitty-macos.zip.sha256
