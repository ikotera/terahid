#!/bin/bash
# terahid.app を組み立てる（dist/terahid.app）。必要なら /Applications に入れる。
#
#   scripts/bundle.sh            # dist/terahid.app を作る
#   BUNDLE_DIR=target/handson scripts/bundle.sh   # 置き場を変える（立ち会い用。/Applications には入れない）
#   scripts/bundle.sh --install  # 作ってから /Applications に入れる（動いていれば終了させてから置き換える）
#
# 組み立てるのは製品の常駐アプリ（crates/terahid-app。S2 から。objc2 で AppKit を直接）。
# 版は Cargo.toml の [workspace.package] version から取る。
# 出自: dotfiles/shared-references/dev/templates/scripts/bundle.sh（アイコン生成は未実装なので省いた）
set -euo pipefail

cd "$(dirname "$0")/.."

# ---- プロジェクトごとの設定 ----
NAME="terahid"
BUNDLE_ID="com.ikotera.terahid"
PACKAGE="terahid-app"                        # 常駐アプリのクレート
BIN="terahid"                                # 実行ファイル名（[[bin]] name）
MIN_MACOS=13.0
CATEGORY=public.app-category.utilities
# --------------------------------

VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
APP="${BUNDLE_DIR:-dist}/$NAME.app"

echo "==> $NAME $VERSION をビルド"
cargo build --release --locked -p "$PACKAGE"
# 成果物の置き場（~/.cargo/config の build.target-dir 等で変わりうるので cargo に聞く）
TARGET_DIR="$(cargo metadata --format-version 1 --no-deps --locked | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

echo "==> $APP を作る"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET_DIR/release/$BIN" "$APP/Contents/MacOS/$NAME"

# LSUIElement: Dock に出ないメニューバー常駐アプリ
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$NAME</string>
  <key>CFBundleDisplayName</key><string>$NAME</string>
  <key>CFBundleExecutable</key><string>$NAME</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>LSMinimumSystemVersion</key><string>$MIN_MACOS</string>
  <key>LSApplicationCategoryType</key><string>$CATEGORY</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# 署名: キーチェーンに Apple Development の証明書があればそれで署名する（許可が版をまたいで保たれる）。
# 無ければアドホック（CI はこちら。作り直すたびに許可を聞き直される）。
IDENTITY="${SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -1)}"
if [[ -z "$IDENTITY" ]]; then
  echo "    注意: 署名用の証明書が無いためアドホックで署名する"
  IDENTITY="-"
fi
if [[ "$IDENTITY" == "-" ]]; then echo "==> 署名: アドホック"; else echo "==> 署名: ${IDENTITY%%:*}"; fi
codesign --force --deep --sign "$IDENTITY" "$APP"
codesign --verify --deep --strict "$APP"
echo "==> 作成: ${APP}（$(du -sh "$APP" | cut -f1)）"

if [[ "${1:-}" == "--install" ]]; then
  DEST=/Applications/$NAME.app
  osascript -e "tell application id \"$BUNDLE_ID\" to quit" >/dev/null 2>&1 || true
  pkill -x "$NAME" 2>/dev/null || true
  rm -rf "$DEST"
  ditto "$APP" "$DEST"
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST"
  echo "==> インストール: ${DEST}"
fi
