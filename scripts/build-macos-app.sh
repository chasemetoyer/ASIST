#!/bin/sh
# Builds dist/MROS.app: the UI, the release binary (which embeds ui/dist), the bundle,
# and an ad-hoc code signature. Does not install anything outside this repository.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="$root/dist/MROS.app"

echo "==> UI"
(cd ui && { [ -d node_modules ] || npm install --no-fund --no-audit; } && npm run build)

echo "==> Rust (release)"
cargo build --release

echo "==> Bundle $app"
# Assemble beside the old bundle and swap by rename, so a running MROS keeps its
# executable and the bundle path never points at a half-written app.
final="$app"
app="$root/dist/.MROS.app.new"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/mros "$app/Contents/MacOS/MetoyerResearchOS"
# The CLI face: the same executable under its own name never opens a window.
ln -s MetoyerResearchOS "$app/Contents/MacOS/mros"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
swiftc -O scripts/make-icon.swift -o "$work/make-icon"
"$work/make-icon" "$work/AppIcon.iconset"
iconutil -c icns "$work/AppIcon.iconset" -o "$app/Contents/Resources/AppIcon.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>MROS</string>
  <key>CFBundleDisplayName</key><string>Metoyer Research OS</string>
  <key>CFBundleIdentifier</key><string>com.metoyer.mros</string>
  <key>CFBundleExecutable</key><string>MetoyerResearchOS</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSUIElement</key><false/>
</dict>
</plist>
PLIST
printf 'APPL????' > "$app/Contents/PkgInfo"

echo "==> Ad-hoc signature"
codesign --force --sign - --options runtime "$app"
codesign --verify --verbose=2 "$app"
rm -rf "$root/dist/.MROS.app.old"
[ -d "$final" ] && mv "$final" "$root/dist/.MROS.app.old"
mv "$app" "$final"
rm -rf "$root/dist/.MROS.app.old"
echo "Built $final"
