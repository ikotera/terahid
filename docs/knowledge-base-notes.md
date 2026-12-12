# knowledge-base の関係ノート（PLAN.md §1.4 の一覧）

- 作成: 2026-12-13（v0.1.0）。出典は [research/layer-viewer-and-kb.md](research/layer-viewer-and-kb.md) の (d)。ノートは利用者の knowledge-base（非公開）にあり、`[[ノート名]]` で示す。
- PLAN.md §1.4 には特に効いたものだけを置いた。

- 入力・HID・許可（terahid の中心）
  - [[IOHIDManagerの全キーボード観測とKarabinerの専有]] — 専有された機器があると全キーボードの `IOHIDManagerOpen` が `kIOReturnExclusiveAccess` を返す。機器ごとに開く
  - [[IOKit HIDの観測時刻と同期送信]] — 記録はカーネルの受信時刻で。同期の `IOHIDDeviceSetReport` は専用キューから
  - [[macOSの入力監視の許可とコード署名]] — 読むだけは入力監視、書き換え・合成はアクセシビリティ。許可は署名にひも付く
  - [[証明書署名によるキーチェーン許可の保持]] — ad-hoc 署名だと版ごとに許可を聞き直される
  - [[CGEventTapによる追加マウスボタンの横取り]] — ボタン 3 以降は能動的タップで受けて破棄。読むだけのタップと分ける。止められたら再開
  - [[キー捕捉画面での入力の飲み込み]]、[[ZMKのRaw HIDによる状態通知]]、[[ZMK Studio RPCのメッセージ構造]]、[[ZMK StudioのRPCシリアルポート]]、[[ZMKキーコードと入力文字の対応]] — Layer Viewer の機能を移すとき
- Karabiner・マウスの既存設定
  - [[Karabiner-Elementsのアプリ別マウスボタン割り当て]]、[[Karabinerのkey_codeとキーボード配列]]（key_code は物理位置。JIS では記号キーが入れ替わる）、[[Karabinerのルール登録形式]]、distill [[Karabiner-Elements マウスボタン設定]]
- 常駐・AppKit・配布
  - [[AppKitの常駐オーバーレイアプリ]]（nonactivating の最前面パネル、約 20 MB）、[[Rust製GUIアプリのアプリバンドル化]]、[[macOS GUIアプリの自動操作テスト]]（CGEvent は IOHIDManager に届かない）、[[参照アプリ駆動のUI設計]]、[[App Napとタイマーの間延び]]
- 技術選定・計測
  - [[Rustコアと交換可能なフロントエンド]]、[[GPUIアプリの計測値（S0）]]、[[GPUI Kitの部品と採用判断]]、[[TauriとSwiftUIの計測値の比較（S0）]]、[[RustとSwiftのつなぎ方の比較]]（素の C ABI は依存 0）、[[physical footprintとRSS]]、[[WKWebViewの子プロセスのメモリの数え方]]、[[高負荷時のタイマーの遅れ]]、[[Cargoのbuild-dir集約]]、[[ビルドの順番待ち（build-queue）]]
- キーリピート調査（記録機能を移すとき）
  - [[止まらないキーリピートの切り分け]]、[[ZMK centralのperipheralイベント待ち行列]]、[[ZMKのRGB自動消灯と設定の保存]]、distill [[Layer Viewerによるキーボードの停止の計測]]・[[Layer Viewerのキーマップ編集]]・[[Layer Viewerのキーリピート記録機能]]・[[Layer Viewerの記録の時刻の精度]]
- 進め方
  - [[PLAN.md駆動のAI開発]]、[[ステップ単位の版管理]]、[[気づきの台帳による先行distill]]、[[沈黙する失敗経路の計装]]
- 利用者の好み（ノートから）: 重い常駐物を嫌う（Layer Viewer の上限は 35 MB）。標準アプリを参照アプリにして見た目と操作感を合わせる。過去のつまずき: Karabiner の専有で全キーボードの観測が失敗、署名が変わると許可が外れる、同期 HID 送信で主スレッドが止まる、GPUI の IME の不具合、Tauri は空の窓で約 71 MB。
