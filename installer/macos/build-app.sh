#!/usr/bin/env bash
set -euo pipefail

# Builds DraftNook in release mode, packages DraftNook.app for macOS,
# ad-hoc signs the bundle, and installs it to /Applications/DraftNook.app
# (or INSTALL_DIR if overridden). Pass --no-install to only build under target/macos/.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_NAME="DraftNook"
BUNDLE_ID="com.draftnook.app"
EXECUTABLE="draftnook"
INSTALL_DIR="${INSTALL_DIR:-/Applications}"
DO_INSTALL=1

for arg in "$@"; do
  case "$arg" in
    --no-install)
      DO_INSTALL=0
      ;;
    *)
      echo "Unknown argument: $arg" >&2
      echo "Usage: $0 [--no-install]" >&2
      exit 1
      ;;
  esac
done

cd "$ROOT_DIR"

if [[ -f "$ROOT_DIR/.env.google-drive" ]]; then
  set -a
  # shellcheck disable=SC1091
  source "$ROOT_DIR/.env.google-drive"
  set +a
fi

VERSION="$(awk -F'"' '/^version = "/ { print $2; exit }' Cargo.toml)"
if [[ -z "$VERSION" ]]; then
  echo "Failed to read workspace version from Cargo.toml" >&2
  exit 1
fi

echo "==> Building $APP_NAME $VERSION (release)..."
cargo build --release --locked --bin "$EXECUTABLE"

BIN_PATH="$ROOT_DIR/target/release/$EXECUTABLE"
if [[ ! -x "$BIN_PATH" ]]; then
  echo "Expected release binary not found at $BIN_PATH" >&2
  exit 1
fi

OUT_DIR="$ROOT_DIR/target/macos"
APP_BUNDLE="$OUT_DIR/$APP_NAME.app"
CONTENTS_DIR="$APP_BUNDLE/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"

rm -rf "$APP_BUNDLE"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"

cp "$BIN_PATH" "$MACOS_DIR/$EXECUTABLE"
chmod +x "$MACOS_DIR/$EXECUTABLE"

for doc in LICENSE-MIT LICENSE-APACHE THIRD_PARTY.md; do
  if [[ -f "$ROOT_DIR/$doc" ]]; then
    cp "$ROOT_DIR/$doc" "$RESOURCES_DIR/$doc"
  fi
done

ICON_SRC="$ROOT_DIR/crates/draftnook-app/assets/icon.png"
if [[ -f "$ICON_SRC" ]]; then
  echo "==> Generating $APP_NAME.icns..."
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "$TMP_DIR"' EXIT
  ICONSET_DIR="$TMP_DIR/$APP_NAME.iconset"
  mkdir -p "$ICONSET_DIR"

  for size in 16 32 128 256 512; do
    double=$((size * 2))
    sips -z "$size" "$size" "$ICON_SRC" --out "$ICONSET_DIR/icon_${size}x${size}.png" >/dev/null
    sips -z "$double" "$double" "$ICON_SRC" --out "$ICONSET_DIR/icon_${size}x${size}@2x.png" >/dev/null
  done

  iconutil -c icns "$ICONSET_DIR" -o "$RESOURCES_DIR/$APP_NAME.icns"
fi

cat > "$CONTENTS_DIR/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleExecutable</key>
  <string>${EXECUTABLE}</string>
  <key>CFBundleIconFile</key>
  <string>${APP_NAME}</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.graphics-design</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeExtensions</key>
      <array>
        <string>dnk</string>
      </array>
      <key>CFBundleTypeIconFile</key>
      <string>${APP_NAME}</string>
      <key>CFBundleTypeName</key>
      <string>DraftNook Design</string>
      <key>CFBundleTypeRole</key>
      <string>Editor</string>
      <key>LSHandlerRank</key>
      <string>Owner</string>
      <key>LSItemContentTypes</key>
      <array>
        <string>com.draftnook.design</string>
      </array>
    </dict>
  </array>
  <key>UTExportedTypeDeclarations</key>
  <array>
    <dict>
      <key>UTTypeConformsTo</key>
      <array>
        <string>public.data</string>
      </array>
      <key>UTTypeDescription</key>
      <string>DraftNook Design</string>
      <key>UTTypeIdentifier</key>
      <string>com.draftnook.design</string>
      <key>UTTypeTagSpecification</key>
      <dict>
        <key>public.filename-extension</key>
        <array>
          <string>dnk</string>
        </array>
      </dict>
    </dict>
  </array>
</dict>
</plist>
EOF

echo "==> Signing $APP_BUNDLE..."
codesign --force --deep --sign - "$APP_BUNDLE"
codesign --verify --deep --strict "$APP_BUNDLE"

echo "==> Built: $APP_BUNDLE"

if [[ "$DO_INSTALL" -eq 1 ]]; then
  if [[ ! -w "$INSTALL_DIR" ]]; then
    INSTALL_DIR="$HOME/Applications"
    mkdir -p "$INSTALL_DIR"
  fi
  TARGET_BUNDLE="$INSTALL_DIR/$APP_NAME.app"
  echo "==> Installing to $TARGET_BUNDLE..."
  rm -rf "$TARGET_BUNDLE"
  ditto "$APP_BUNDLE" "$TARGET_BUNDLE"
  codesign --verify --deep --strict "$TARGET_BUNDLE"
  echo "==> Installed: $TARGET_BUNDLE"
fi
