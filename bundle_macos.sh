#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT"

VERSION="$(awk -F'"' '/^version =/{print $2; exit}' Cargo.toml)"
APP_NAME="Christmas Hat"
DIST_DIR="$ROOT/dist"
APP_DIR="$DIST_DIR/$APP_NAME.app"
CONTENTS="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RESOURCES_DIR="$CONTENTS/Resources"

INSTALLED_TARGETS="$(rustup target list --installed 2>/dev/null || true)"
HAS_ARM64=0
HAS_X64=0
grep -qx "aarch64-apple-darwin" <<<"$INSTALLED_TARGETS" && HAS_ARM64=1
grep -qx "x86_64-apple-darwin" <<<"$INSTALLED_TARGETS" && HAS_X64=1

ARCH_LABEL="$(uname -m)"
BIN_SRC=""

if [[ "$HAS_ARM64" -eq 1 && "$HAS_X64" -eq 1 ]]; then
    echo "==> Building Universal Binary (arm64 + x86_64, v$VERSION)..."
    cargo build --release --target aarch64-apple-darwin
    cargo build --release --target x86_64-apple-darwin
    mkdir -p "$DIST_DIR"
    lipo -create \
        "target/aarch64-apple-darwin/release/christmas_hat" \
        "target/x86_64-apple-darwin/release/christmas_hat" \
        -output "$DIST_DIR/christmas_hat_universal"
    BIN_SRC="$DIST_DIR/christmas_hat_universal"
    ARCH_LABEL="universal"
    APP_ICON_SRC="$(find target/aarch64-apple-darwin/release/build -name 'app-icon.png' -print -quit)"
else
    echo "==> Building release binary (v$VERSION)..."
    cargo build --release
    BIN_SRC="target/release/christmas_hat"
    HOST_TRIPLE="$(rustc -vV | awk '/^host:/{print $2}')"
    case "$HOST_TRIPLE" in
        aarch64-*) ARCH_LABEL="arm64" ;;
        x86_64-*)  ARCH_LABEL="x86_64" ;;
    esac
    APP_ICON_SRC="$(find target/release/build -name 'app-icon.png' -print -quit)"
fi

if [[ -z "${APP_ICON_SRC:-}" ]]; then
    echo "error: app-icon.png not found in target build dir" >&2
    exit 1
fi

echo "==> Generating AppIcon.icns from assets/hat.svg..."
ICONSET="$(mktemp -d)/AppIcon.iconset"
mkdir -p "$ICONSET"

for size in 16 32 64 128 256; do
    sips -z "$size" "$size" "$APP_ICON_SRC" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    if [[ "$double" -le 512 ]]; then
        sips -z "$double" "$double" "$APP_ICON_SRC" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
    fi
done

rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"
iconutil -c icns "$ICONSET" -o "$RESOURCES_DIR/AppIcon.icns"
rm -rf "$(dirname "$ICONSET")"

cp "$BIN_SRC" "$MACOS_DIR/christmas_hat"
rm -f "$DIST_DIR/christmas_hat_universal"
chmod +x "$MACOS_DIR/christmas_hat"

cat > "$CONTENTS/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleDisplayName</key>
    <string>圣诞帽</string>
    <key>CFBundleExecutable</key>
    <string>christmas_hat</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>cn.biexiaozhi.christmas-hat</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Christmas Hat</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSAccessibilityUsageDescription</key>
    <string>需要辅助功能权限以定位桌面图标和程序坞图标，为它们戴上圣诞帽。</string>
</dict>
</plist>
EOF

codesign --force --deep --sign - "$APP_DIR" >/dev/null 2>&1 || true

ZIP_OUT="$DIST_DIR/Christmas-Hat-v${VERSION}-macos-${ARCH_LABEL}.zip"
DMG_OUT="$DIST_DIR/Christmas-Hat-v${VERSION}-macos-${ARCH_LABEL}.dmg"
rm -f "$ZIP_OUT" "$DMG_OUT"

echo "==> Packaging ZIP: $(basename "$ZIP_OUT")"
ditto -c -k --sequesterRsrc --keepParent "$APP_DIR" "$ZIP_OUT"

echo "==> Packaging DMG: $(basename "$DMG_OUT")"
DMG_STAGE="$(mktemp -d)"
cp -R "$APP_DIR" "$DMG_STAGE/"
ln -s /Applications "$DMG_STAGE/Applications"
hdiutil create -volname "$APP_NAME v${VERSION}" -srcfolder "$DMG_STAGE" -ov -format UDZO "$DMG_OUT" >/dev/null
rm -rf "$DMG_STAGE"

echo "==> Done! Artifacts:"
ls -lh "$MACOS_DIR/christmas_hat" "$ZIP_OUT" "$DMG_OUT"
