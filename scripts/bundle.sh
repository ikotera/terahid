#!/bin/bash
# terahid.app を組み立てる（dist/terahid.app）。必要なら /Applications に入れる。
#
#   scripts/bundle.sh            # dist/terahid.app を作る
#   scripts/bundle.sh --install  # 作ってから /Applications に入れる（動いていれば終了させてから置き換える）
#
# いまの GUI は S0 の試作（spikes/gui-objc2。objc2 で AppKit を直接）。製品の GUI クレート（S3）ができたら
# GUI_MANIFEST を差し替える。版は Cargo.toml の [workspace.package] version から取る。
# 出自: dotfiles/shared-references/dev/templates/scripts/bundle.sh（アイコン生成は未実装なので省いた）
set -euo pipefail

cd "$(dirname "$0")/.."

# ---- プロジェクトごとの設定 ----
NAME="terahid"
BUNDLE_ID="com.ikotera.terahid"
GUI_MANIFEST="spikes/gui-objc2/Cargo.toml"   # S3 で製品の GUI クレートに替える
GUI_BIN="spike-gui-objc2"                    # 同上（実行ファイル名）
MIN_MACOS=13.0
CATEGORY=public.app-category.utilities
# --------------------------------

VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
APP=dist/$NAME.app
TARGET_DIR="$(dirname "$GUI_MANIFEST")/target"

echo "==> $NAME $VERSION をビルド"
cargo build --release --locked --manifest-path "$GUI_MANIFEST" --target-dir "$TARGET_DIR"

echo "==> $APP を作る"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET_DIR/release/$GUI_BIN" "$APP/Contents/MacOS/$NAME"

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
echo "==> 署名: ${IDENTITY%%:*}"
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
