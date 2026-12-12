# layer-viewer-mac と knowledge-base の調査（PLAN の材料）

- 調査日: 2026-12-13
- 目的: terahid の PLAN.md（特に §1.3 技術選定・§1.4 前提知識・§8 ステップ・§9 未決事項）に貼る材料を集める。決め打ちはしない。
- 読んだもの: `~/Github/zmk-sofle/layer-viewer-mac/` の `TERAHID-HANDOVER.md`（terahid 向けの引継書）・`HANDOVER.md`・`README.md`、Swift ソースの行数、`~/Github/zmk-sofle/layer-viewer/README.md`、`~/Github/knowledge-base` の MOC・distill・atomic note、`~/Github/dotfiles/shared-references/dev/` の `stack-selection.md`・`principles.md`・`macos-look-and-feel.md`、自作プロジェクトの構成。すべて読むだけで、書き換えていない。
- 確度の表記: 【事実】は資料・実測に書かれていること（出典を併記）。【推測】は本書の筆者（AI）の推測。引継書の【実機】【試験】【ソース】【未確認】はそのまま引用する。
- 限界: Swift のソース本体は読んでいない（行数と構成は `wc` と引継書による）。引継書の記述はソースと食い違いうるので、実装の着手時に該当ファイルを読み直す。Karabiner・BetterTouchTool・BetterMouse・Raycast の実際の設定内容の調査は本書の範囲外。

---

## (a) layer-viewer-mac の機能一覧

引継書（`TERAHID-HANDOVER.md` §2）をもとに、terahid での扱いの案を付けた。規模は Swift 3,769 行（コア 1,718 行・アプリ 2,051 行）、単体テスト 1,008 行・76 件、外部ライブラリなし【事実・引継書 §1.3】。

| 機能 | 実装の場所（`layer-viewer-mac/Sources/` 以下） | terahid での扱いの案 | 難所 |
|---|---|---|---|
| 小窓の表示（枠なし・最前面・全 Space・ドラッグ移動・サイズ 3 段・不透明度 4 段・クリック透過） | `LayerViewer/App.swift`（`KeyboardView`・`KeyPainter`） | 作り直し（GUI は S0 で決める） | フォーカスを奪わない `NSPanel`（nonactivating）が要件。Rust の汎用ウィンドウ crate で作れるかは【未確認・引継書】。objc2 で直接作る案が確実と引継書は見ている【推測】 |
| レイヤーの追従（Raw HID のマスク → アクティブレイヤー、透過キーは下の層を薄く表示） | `LayerViewerCore/Keymap.swift`・`LayerReport.swift` | そのまま移す（core の crate） | layer id と index の区別。レイヤーは id 32 未満まで |
| 押下キーのハイライト | `LayerReport.swift`・`App.swift` | そのまま移す（解釈）＋作り直し（描画） | 打鍵中の CPU が 0.46〜0.75 秒/10 秒。全キーの再描画が主因（`sample` で確認）。押下キーだけ描き直す余地【事実・引継書 §6.3】 |
| 実際の文字の表示（ZMK キーコード → US/JIS の入力文字、Shift 時の補助表示） | `LayerViewerCore/Labels.swift`（150 行）・`HidUsage.swift` | そのまま移す（表ごと） | 動作を表示名の文字列で分岐している（ZMK v0.3 の名前依存）。terahid のリマップ（Karabiner 置き換え）とは別の話だが、「キーコード → 文字」の表は共通部品になりうる【推測】 |
| キーマップの取得（Studio RPC を USB シリアルで読み `keymap.json` に保存） | `LayerViewerCore/Studio.swift`（336 行）・`StudioEdit.swift`（289 行） | そのまま移す（protobuf は手書き推奨） | 手書き protobuf の癖（zigzag、packed、nanopb が oneof の 0 も送る）。実機の応答フレームが 16 進のフィクスチャとして残っている（そのまま Rust のテストに貼れる） |
| キーリピートの記録（3 か所の観測の突き合わせ、`events.log`・`incident-*.log`） | `LayerViewerCore/Recorder.swift`・`RecordFormat.swift`・`KeyCodes.swift`、`LayerViewer/Capture.swift`（`SofleKeyboardMonitor`・`KeyEventTap`・`RecordStore`） | 判定ロジックはそのまま移す。観測点は作り直し | 発生時刻（カーネルの時刻）で並べ直す設計を崩さない。terahid が入力を専有（seize）すると観測の意味が変わる（(b)・(g)） |
| キーボードの停止・設定の保存の計測（ファームウェアのレポート v3） | `LayerReport.swift`・ファームウェア `src/layer_report.c` | 解釈はそのまま移す。ファームは C のまま変更しない | レポートの版を上げるときはファームとアプリの両方を直す |
| キーマップの編集（動作＋引数を選んで割り当て → 保存／破棄／元に戻す） | `LayerViewerCore/StudioEdit.swift`・`EditSession.swift`、`LayerViewer/Editor.swift`（1,141 行） | core はそのまま移す。画面は作り直し | 最大の UI 部品（Editor.swift が最大のファイル）。画面のクリックからの通しは【未確認】。`save_changes` は実機で一度も送っていない |
| キーを押して割り当て（待ち受け中だけ全キーボード HID を読み候補にする） | `LayerViewerCore/KeyCapture.swift`、`Capture.swift`（`KeyCaptureMonitor`）、`Editor.swift` | 状態機械はそのまま移す。観測は作り直し | `IOHIDManagerOpen` が `kIOReturnExclusiveAccess` を返しても成功として続ける処理が要る。キー入力の飲み込み（ローカルのイベントモニターで nil を返す）は AppKit 依存 |
| 一括変更（Shift＋クリックで複数選択、同じ割り当てを昇順に送る、一括で元に戻す） | `LayerViewerCore/EditSession.swift`（`KeySelection`・`BulkAssign`・`EditJournal`） | そのまま移す | 拒否されたらそこで止める。戻しは全部か無し |
| 常駐（メニューバー `⌨`、未保存で `⌨•`、ログイン時に起動、Dock に出さない） | `App.swift`、`Info.plist`（`LSUIElement`） | 作り直し（terahid の常駐の器に統合） | `SMAppService.mainApp`（macOS 13 以降）。自作の mouse-dict-ocr に Rust での実装例あり（(f)） |
| 入力監視の許可（TCC）の確認・案内 | `App.swift`（`InputMonitoring`） | 作り直し | 許可は署名とバンドル ID にひも付く。terahid は別バンドル ID なので許可を出し直す。**HID を開けない理由を区別せず「許可が必要」と案内する欠陥あり**（(c)） |
| 画面の確認用の起動（`LAYERVIEWER_SNAPSHOT` で PNG 書き出し、`LAYERVIEWER_DEBUG`） | `App.swift`（`runSnapshot`） | 作り直し（同じ考え方を踏襲） | 画面収録の許可なしで画面を確認する手段として有用 |
| 設定の保存（小窓の位置・サイズ・不透明度・ホスト配列 US/JIS など） | `UserDefaults` | 作り直し（`~/.config/terahid/` の設定ファイル） | dotfiles の規約は設定を `~/.config/<project>/` に置く |
| 版の表示 | `App.swift`、`VERSION` | 作り直し | 規約でメイン画面に常時表示 |
| ブラウザ版（WebHID・Web Serial） | `~/Github/zmk-sofle/layer-viewer/` | 不要（引継書も引き継がなくてよいとしている） | ― |
| ファームウェア側のモジュール（`layer_report.c`・Raw HID v3） | `~/Github/zmk-sofle/src/` | 移さない（C のまま zmk-sofle に残す） | terahid は受け手だけ |

### 「移さずに済むもの」まとめ

- ファームウェア（Raw HID 送信側、ZMK 設定、UF2 書き込み手順）は zmk-sofle の側に残る。terahid が持つのは受信側だけ【事実・引継書】。
- ブラウザ版は不要【事実・引継書】。
- 記録機能は、キーリピートの原因が確定したら既定でオフにするかが未決（引継書 §8.4、PLAN Q5）。

### Rust に移すときの最大の難所（筆者の整理）

1. 【推測】**小窓と編集画面（AppKit の約 2,050 行）の作り直し**。純ロジックのコア（1,718 行）は機械的に移せるが、フォーカスを奪わない最前面パネルと、キーを受ける編集欄（IME・飲み込み）を両立させる部分は GUI の選択に左右される。引継書も「小窓に編集モードを統合するとフォーカスの切り替えが要る。どちらがよいかは【未確認】」としている（§8.1）。
2. 【事実・引継書 §7・§9.2】**入力の専有（seize）との衝突**。terahid が Karabiner の代わりにキーボードを専有すると、既存の Layer Viewer の記録は `IOHIDManagerOpen` が失敗して全体が止まり、誤った案内を出し続ける。これは terahid の設計そのものが記録機能の前提を変える点で、最も設計に効く。
3. 【事実・引継書 §5.4】**カーネルの時刻つきの HID 受信**。`hidapi` は時刻を返さない見込み【推測】で、記録には IOKit の直接呼び出し（`unsafe` が必要）が要る。dotfiles の規約はモジュール単位で `unsafe` を許可し理由を書く。

---

## (b) layer-viewer-mac の構成と入力の取り方

### 構成（3 層）

```text
LayerViewerCore（Swift、Foundation のみ・OS 非依存に近い）
  Studio RPC のフレーム／protobuf、レポート v3 の解釈、キーマップ解決、ラベル、
  記録の判定（Recorder）、編集の状態・履歴（EditSession／EditJournal）
LayerViewer（AppKit・IOKit）
  小窓・編集の窓・メニュー、Raw HID（HIDLink）、キーボード HID の観測、
  CGEventTap、入力監視の許可、ログの書き出し、設定
LayerViewerCoreTests（XCTest、76 件。実機用 3 件は既定で skip）
```

コアにも純粋でないものが少し入っている（POSIX のシリアル、保存場所、mach の時刻、macOS の仮想キーコード）【事実・引継書 §5.1】。terahid では core／transport／app の 3 層に分ける案が引継書にある（【推測】設計の提案）。

### 入力の取り方（キーボード 1 台から Mac まで）

| 経路 | 手段 | 許可 | 備考 |
|---|---|---|---|
| レイヤー状態・押下キー位置・計測値 | USB Raw HID（Usage Page `0xFF60`／Usage `0x61`）、32 バイトのレポート v3（先頭 `0x4C`）を IOHIDManager の時刻つき入力レポートコールバックで受ける | 不要（実測） | ホストが `0x4C` の出力レポートを送ると購読開始、5 秒間通知。アプリは 2 秒ごとに送り直す。送信は同期の `IOHIDDeviceSetReport` なので専用キューから（メインスレッドを止めうる） |
| キーマップ・物理配列・動作の一覧と編集 | ZMK Studio RPC を USB シリアル（`/dev/cu.usbmodem*` のうち `core.get_device_info` に応答する 1 本）で | 不要 | フレームは `0xAB`…`0xAD`（エスケープ `0xAC`）。ZMK Studio アプリが開いていると使えない。編集の間だけ開き、終えたら離す |
| キーボード HID の観測（記録用） | IOHIDManager（VID/PID＋Usage 1/6、`kIOHIDOptionsTypeNone`＝専有しない）、`IOHIDValueGetTimeStamp` | 入力監視 | Sofle は Karabiner に専有されていないので直接読める（Karabiner は「ポインティングデバイス兼用」の機器を既定で専有しない） |
| macOS のキーイベント（記録用） | `CGEvent.tapCreate(.cgSessionEventTap, .headInsertEventTap, .listenOnly, keyDown|keyUp)` | 入力監視 | 無効化（`tapDisabledByTimeout`／`ByUserInput`）されたら再開。timestamp の単位が環境で違うため現在時刻に近い解釈を採る |
| 全キーボードの観測（キーを押して割り当て） | 待ち受け中だけ IOHIDManager を開く | 入力監視 | Karabiner が専有する内蔵キーボードのせいで `kIOReturnExclusiveAccess`（0xe00002c5）。他の機器は開けているので成功として続ける |

出典: `TERAHID-HANDOVER.md` §4.3・§4.4・§5.3・§7、knowledge-base の `[[IOHIDManagerの全キーボード観測とKarabinerの専有]]`・`[[IOKit HIDの観測時刻と同期送信]]`。

### データの保存場所と形式（中身は見ていない・書き換えていない）

| 種類 | 場所 | 形式 |
|---|---|---|
| キーマップのキャッシュ | `~/Library/Application Support/LayerViewer/keymap.json` | `KeymapData` の JSON（保存時刻・キーの物理配置・レイヤーと割り当て・動作の表示名・動作の引数情報） |
| 編集の履歴 | 同 `edits.jsonl` | JSON Lines。1 行 1 キー（id・時刻・レイヤー・位置・変更前後・戻しの参照・一括操作の id） |
| 編集前の控え | 同 `keymap-backup-<日時>.json` | 整形 JSON |
| 記録 | `~/Library/Logs/LayerViewer/events.log`、`incident-<日時>.log` | 1 行 1 件のテキスト（時刻 `yyyy-MM-dd HH:mm:ss.SSS`）。異常時は直前 20 秒の観測 |
| 設定 | `UserDefaults`（ドメインは自作のバンドル ID） | host（us/jis）・showShift・unit・opacity・clickThrough・recording・origin |
| ログイン時に起動 | `SMAppService.mainApp` | システム設定のログイン項目 |

- 記録には打鍵の並び（キーの番号と時刻）が入るので、公開リポジトリやテストのフィクスチャに実際の記録を入れない。テストには架空の列を使う【事実・引継書 §9.3】。
- 同じファイルに 2 つのアプリが同時に追記しない。互換を保つなら JSON の形を保つ（`serde` の `default`／`skip_serializing_if` で旧い行も読める【推測】）。

### 権限

| 操作 | 許可 |
|---|---|
| キーボード HID を開く・読むだけのイベントタップ | 入力監視（`kTCCServiceListenEvent`） |
| イベントの書き換え・破棄・合成（能動的タップ・`CGEventPost`） | アクセシビリティ（別物） |
| ベンダー定義の Raw HID（`0xFF60`） | 不要（実測） |

- 許可は署名＋バンドル ID にひも付く。開発用証明書（Apple Development）で署名すると作り直しても残った【実機】。ad-hoc 署名だと作り直しごとに出し直し【推測・一般に知られた挙動】（`[[macOSの入力監視の許可とコード署名]]`・`[[証明書署名によるキーチェーン許可の保持]]`）。
- terahid は別バンドル ID なので、Layer Viewer の許可は引き継がれない【事実・引継書 §7.3】。

### テストの範囲

- 単体: 76 件。レポートの解釈、Studio のフレーム・応答（実機で記録した 16 進のフィクスチャ）、記録の判定（時刻の列）、編集の履歴・一括・戻し、キー捕捉の状態機械。
- 実機: `LAYERVIEWER_DEVICE_TEST=1` の門付き（RAM だけで変えて `discard_changes` で戻す。`save_changes` は送らない）。
- 画面: オフスクリーンの PNG による確認。クリックからの通しは【未確認】。

### 性能の実測値（Layer Viewer、比較の基準）

| 項目 | 上限（PLAN §11.1） | 実測 | 出典 |
|---|---|---|---|
| メモリ（phys_footprint） | 35 MB | v1.0.0: 20〜22 MB（ピーク 23〜29）、v1.1.0 記録中: 23 MB、v1.4.0: 22 MB、v1.5.0: 26〜27 MB（**ピーク 37 MB、上限超え、原因未確認**） | 引継書 §6.3 |
| 無操作時の CPU（10 秒の増分） | 0.1 秒 | 0.06〜0.08 秒 | 同 |
| 打鍵中の CPU（10 秒） | ― | 0.46〜0.75 秒（全キー再描画） | 同 |
| バイナリ | 2 MB | 0.5 MB（v1.1.0）→ 1.1 MB（v1.5.0） | 同 |
| macOS のリピートの間隔 | ― | 約 83〜84 ms | 同 |

---

## (c) 引継書の要点と未完の課題

### 引継書のパス

- `~/Github/zmk-sofle/layer-viewer-mac/TERAHID-HANDOVER.md`（terahid 向け。2026-12-12 作成。自己完結。約 75 KB）
- `~/Github/zmk-sofle/layer-viewer-mac/HANDOVER.md`（Layer Viewer に機能を足す人向け。2026-12-09、v1.2.0 時点の記述が残る）
- 正本は同ディレクトリの `PLAN.md`（食い違えば PLAN を優先）と `WISHLIST.md`。

### 要点（TERAHID-HANDOVER.md）

- §1 全体像: 分割キーボード Eyelash Sofle（ZMK v0.3）の「いまのレイヤーと押下キーを出す小窓」。Mac と話すのは左手（central）だけ。
- §3・§4 ハードとファーム: USB の VID/PID は ZMK の既定値で、ZMK のキーボードはどれも同じ。機器の特定は製品名＋シリアル番号。Raw HID レポート v3 の全バイト配置、Studio RPC のメッセージ番号と「実機で記録した応答の癖」10 件。
- §5 Rust への移植: Swift の各ファイルと Rust での作り方の対応表、OS 依存部品の表、crate の候補（すべて未検証）、フィクスチャの移し方、データ形式。
- §6 トラブルシューティング: キーリピート問題の経緯と、はまりどころの表（同期 `IOHIDDeviceSetReport`、`SetReportWithCallback` で入力が届かなくなる、CGEvent の timestamp 単位、Karabiner の専有、署名と許可、ほか）。
- §7 terahid への含意: Karabiner を置き換えると「専有」と「観測」の関係が設計の制約になる。
- §9 移行の注意: **terahid が同等になるまで Layer Viewer を止めない・消さない。併存させる**。

### 未完の課題（引継書 §6.1・§8・§9）

| 課題 | 状態 | terahid への影響 |
|---|---|---|
| キーリピート原因の確定。「キーボードの停止（キューの遅れ 150 ms 以上）が一度も記録されない」矛盾が未解決（probe が動いていないのか、保存はキューを止めていないのか） | 未解決【事実】。結論は【推測】を含む | 記録機能を terahid でも続けるかの判断材料 |
| 追加済みの対策（設定の保存の遅延を 1 時間に）で、書き込み後 8 日間 Sofle 由来の異常リピートは 0 回 | 【実機】 | 記録を既定オフにできる可能性 |
| 根本対策（ZMK のフォーク、RGB 自動消灯での保存をやめる等） | 未着手 | terahid の範囲外（zmk-sofle 側） |
| メイン GUI と編集 GUI の統合（小窓の編集モード、追従と固定の 2 種のレイヤー表示、フォーカス） | 未実装（引継書 §8.1 に要件） | terahid の GUI 設計の中心 |
| レイヤーの追加・削除（RPC は存在し ZMK v0.3 にも実装あり。実機で送ったことなし。現在のファームは予備レイヤーが無く `NO_SPACE` になる見込み） | 未実装・【未確認】 | 優先度は利用者に確認 |
| 別の自作キーボードへの対応（VID/PID・Raw HID・保存場所が 1 台分に固定） | 未実装。`DeviceProfile` の設計案あり（【推測】） | 設計時に最初から機器ごとの保存場所にするか |
| Bluetooth 接続時（USB を外したとき）に Raw HID・キーボード HID が受け取れるか | 【未確認】 | 常用が USB 前提でよいか |
| 画面操作の通し（編集・一括・キーを押して割り当て）、`save_changes` の実機応答、metadata の無い動作の割り当て可否 | 【未確認】 | 移植後に実機で確かめる項目 |
| メモリのピーク 37 MB（上限 35 MB 超） | 原因未確認（起動直後の揺れと推測） | terahid の上限設定の参考 |
| 既存の欠陥: `IOHIDManagerOpen` の失敗をすべて「許可が無い」と扱う | 【ソース】で確認。Layer Viewer 側の修正は別要望 | 併存中は terahid で Sofle を専有しない、または先に Layer Viewer を直す |
| インストール先が `~/Applications`（dotfiles の規約は `/Applications`） | PLAN Q7 で現状維持と判断 | terahid は規約どおり `/Applications` が自然【推測】 |

---

## (d) knowledge-base の関係ノート一覧（PLAN §1.4 に貼れる形）

`~/Github/knowledge-base`（読むだけ）。MOC は `[[Rust製macOSアプリ開発]]`・`[[ZMK分割キーボード]]`・`[[macOS]]`・`[[Appleプラットフォーム開発]]`。「Rust学習」は学習用で、今回の用途には直接は関係しない。

### 入力・HID・許可（terahid の中心）

- [[IOHIDManagerの全キーボード観測とKarabinerの専有]] — Karabiner が専有していると全キーボードの `IOHIDManagerOpen` が `kIOReturnExclusiveAccess`。機器ごとに開く。専有された内蔵キーボードの入力を仮想キーボード側から読めるかは未確認
- [[IOKit HIDの観測時刻と同期送信]] — 記録はカーネルの受信時刻で行い発生順に判定。同期の `IOHIDDeviceSetReport` はメインスレッドを止めうるので専用キュー。非同期版に替えると入力レポートが届かなくなった（原因不明）
- [[macOSの入力監視の許可とコード署名]] — HID・読むだけのタップは入力監視、書き換え・合成はアクセシビリティ。許可は署名にひも付き、Apple Development の証明書なら作り直しても残る
- [[証明書署名によるキーチェーン許可の保持]] — ad-hoc 署名だと版ごとに許可を聞き直される
- [[CGEventTapによる追加マウスボタンの横取り]] — マウスのボタン 3 以降は能動的タップで受けて破棄する。タップは読むだけ用と分ける（遅れが入力全体の遅れになる）。止められたら再開。Rust の `core-graphics` で実績あり（自作の別アプリ）
- [[キー捕捉画面での入力の飲み込み]] — ローカルのイベントモニターで nil を返し、HID で全部離すまで捨て続ける
- [[ZMKのRaw HIDによる状態通知]] — レポート形式、聞き手がいるときだけ送る、専用ワークキュー、素早いタップの取りこぼし対策
- [[ZMK Studio RPCのメッセージ構造]] — キーマップ・物理配列の読み方と応答の癖
- [[ZMK StudioのRPCシリアルポート]] — 複数のシリアルから Studio 用の 1 本を特定する
- [[ZMKキーコードと入力文字の対応]] — 「Shift+2」を実際の文字に直す表の作り方

### Karabiner・マウスの既存設定の知見

- [[Karabiner-Elementsのアプリ別マウスボタン割り当て]] — サイドボタン（button4/5）を最前面アプリの bundle ID に応じて戻る/進む・ページ送りに変える。`frontmost_application_if`・`keyboard_type_if`、同じボタンの複数ルールは上から最初に合ったもの
- [[Karabinerのkey_codeとキーボード配列]] — key_code は物理位置の名前で、JIS では記号キーが入れ替わる。JIS 用を上に置いて分岐
- [[Karabinerのルール登録形式]] — ファイル用 JSON／入力欄用 JSON／JavaScript（ES5.1）の 3 形式。ルールの中身は共通
- distill: [[Karabiner-Elements マウスボタン設定]]

### 常駐・AppKit・配布

- [[AppKitの常駐オーバーレイアプリ]] — nonactivating の最前面パネル、メニューバー、`SMAppService`、約 20 MB。画面収録の許可なしの確認方法
- [[Rust製GUIアプリのアプリバンドル化]] — `.app`・Info.plist・icns・署名・インストールをスクリプト 1 本で
- [[Tauriのアプリバンドルの署名]]・[[Tauriの窓を閉じてもアプリを残す終了]]・[[Tauriのウィンドウ種類ごとのメニュー]] — Tauri を選んだ場合の常駐・メニューの勘所
- [[macOS GUIアプリの自動操作テスト]] — CGEvent・`screencapture`・`osascript` での確認、IME と JIS 配列の落とし穴。CGEvent は IOHIDManager に届かない
- [[参照アプリ駆動のUI設計]] — 標準アプリを参照アプリにして差分を潰す
- [[App Napとタイマーの間延び]] — 見えていない常駐アプリはタイマーが間延びする（常駐アプリの計測で注意）

### 技術選定・計測

- [[Rustコアと交換可能なフロントエンド]] — コアを GUI・OS 非依存にし、画面は後から選ぶ・替える
- [[GPUIアプリの計測値（S0）]] — 空の窓 39 MB、初回描画 224〜265 ms（中央値）、フレーム間隔 約 33 ms（30 fps、原因は推測）、無操作 CPU 0.00〜0.03 秒
- [[GPUI Kitの部品と採用判断]] — `gpui-kit` の固定、部品の有無、IME は「この環境では未確認」、Zed の端末の部品は GPL-3.0
- [[TauriとSwiftUIの計測値の比較（S0）]] — 空の窓 70.9 MB（Tauri）対 22.5 MB（SwiftUI＋Rust）。起動の差 約 0.3〜0.4 秒
- [[RustとSwiftのつなぎ方の比較]] — 素の C ABI は依存 0・クリーンビルド 2.4 秒。UniFFI は 58 クレート・約 4 分
- [[physical footprintとRSS]]・[[WKWebViewの子プロセスのメモリの数え方]] — 比較は phys_footprint で
- [[高負荷時のタイマーの遅れ]] — 負荷が高い Mac では 20 ms の sleep が 65 ms 以上。計測は経過時間基準で
- [[Cargoのbuild-dir集約]]・[[ビルドの順番待ち（build-queue）]]・[[rust-toolchain.tomlによるリポジトリごとの固定]] — ビルド運用

### キーリピート調査（記録機能を残す場合）

- [[止まらないキーリピートの切り分け]]・[[ZMK centralのperipheralイベント待ち行列]]・[[ZMKのRGB自動消灯と設定の保存]]・[[Zephyrでの停止時間と関数の所要時間の計測]]
- distill: [[Layer Viewerによるキーボードの停止の計測]]・[[Layer Viewerのキーマップ編集]]・[[Layer Viewerのキーリピート記録機能]]・[[Layer Viewerの記録の時刻の精度]]

### 開発の進め方

- [[PLAN.md駆動のAI開発]]・[[ステップ単位の版管理]]・[[気づきの台帳による先行distill]]・[[沈黙する失敗経路の計装]]（常駐アプリで結果が出ない経路を計装する）
- [[実機XCTestの門とフレームのフィクスチャ]]・[[NSStackViewのdistributionと詰め方]]

### 利用者の好み・過去のつまずき（ノートから読み取れるもの）

- 【事実】重い常駐物を嫌う: Layer Viewer の上限は 35 MB、Hermes の画面 約 1.2 GB・Zed 約 1.2 GB を重い例として挙げている（`[[GPUIアプリの計測値（S0）]]`）。
- 【事実】標準アプリを参照アプリにして見た目と操作感を合わせる方針（`[[参照アプリ駆動のUI設計]]`）。
- 【事実】過去のつまずき: Karabiner の専有で全キーボードの観測が失敗、署名が変わると許可が外れる、同期 HID 送信でメインスレッドが止まる、GPUI の透明タイトルバーの誤ズームと IME での強制終了、Tauri は空の窓で約 71 MB。
- 【事実】Tauri は teraviewer で「将来の対応 OS を 1 つの画面のコードで覆える」ことを理由に選ばれ、軽さでは SwiftUI に負けた。選定は軽さと対応 OS のどちらを取るかの判断だった（`[[TauriとSwiftUIの計測値の比較（S0）]]`）。terahid の WISHLIST は軽さを最優先に置いている。

---

## (e) 技術選定の候補

dotfiles の `stack-selection.md` の基準: ①コアは Rust（GUI・OS 非依存）。②フロントエンドは用途と OS で毎回比較し、迷ったら S0 で空の窓（または最小の画面）を作って phys_footprint・初回描画・無操作時の CPU・バイナリを測って PLAN §11 に並べてから決める。③参照アプリがあり macOS だけなら SwiftUI/AppKit＋Rust コアが第一候補、Rust だけで完結・将来 Windows/Linux なら GPUI、複数 OS で同じ見た目なら Tauri。④ワークスペースは `core`／`mac`／`cli` の分割、`unsafe_code = "deny"`（OS の API を呼ぶ crate のモジュール単位で許可）、`unwrap` 警告、依存を足すときは理由とサイズ・メモリへの影響を確かめる。

terahid の特性（【事実】WISHLIST）: 軽量・起動とメモリ最小、スクリプト/プラグインなし（機能は Rust の crate として足す）、当面 macOS、将来 Windows/Linux を検討。ほかに常駐＋グローバル入力フック＋メニューバー＋ランチャー UI＋設定画面を 1 つで持つ必要がある。

### 参考: 過去の実測（条件が違うので横並びの絶対比較はしない）

| 構成 | 空の窓／最小構成の phys_footprint | 初回描画 | 無操作 CPU（10 秒） | バイナリ | 条件・出典 |
|---|---|---|---|---|---|
| Swift AppKit（Layer Viewer、小窓＋メニューバー） | 20〜22 MB（ピーク 23〜29） | 未記録 | 0.06〜0.08 秒 | 0.5〜1.1 MB | 2026-10〜12、実アプリ |
| SwiftUI＋Rust（teraviewer の試作） | 22.5 MB | 0.41 秒（`open` 経由） | 0.00〜0.02 秒 | 0.66 MB | 2026-12-09、M1・8 GB、高負荷、5 回の中央値 |
| GPUI＋GPUI Kit（teraclaw の試作） | 39 MB（一覧 59〜74、エディタ 78〜82） | 224〜265 ms（直接起動、中央値） | 0.00〜0.03 秒 | 23.4 MB | 2026-12-08、M1・8 GB、高負荷。フレーム間隔は 33 ms で未達 |
| Tauri 2（teraviewer の試作） | 70.9 MB（本体＋WebContent＋GPU＋Networking） | 0.64〜1.78 秒 | 0.00〜0.08 秒 | 7.8 MiB | 同上 |
| objc2 で AppKit を直接（mouse-dict-ocr、メニューバー常駐＋ポップアップ＋設定パネル） | **未計測**（資料に値なし） | 未記録 | 未記録 | 未記録 | 自作の既存アプリ。計測は S0 で行う |

注: GPUI の旧記載は空の窓で約 57 MB（`stack-selection.md`）。画面の構成と版が違い、39 MB と単純比較しない（`[[Rustコアと交換可能なフロントエンド]]`）。メモリ値はいずれも高負荷の Mac での 1 回の実測で、他の環境では変わる。

### 常駐のコア（アーキテクチャ）

| 候補 | 内容 | 扱い |
|---|---|---|
| A. 単一プロセス（ユーザー権限の常駐アプリ） | メニューバー常駐の 1 プロセスに、入力フック・ランチャー・設定 UI・Layer Viewer 相当を入れる | **S0 で測る**（基準構成。Layer Viewer・mouse-dict-ocr と同形） |
| B. 入力フックの専用プロセス＋ GUI プロセスに分割 | フックの遅れが GUI の描画で伸びない・GUI を閉じてもリマップが続く。IPC が要る | 参照のみ（Karabiner はこの分割と DriverKit の仮想デバイスを使うとされる【推測・一般に知られた構成だが本調査では未確認】）。A で入力の遅れが問題になったら S0 以降で測る |
| C. Rust コア＋Swift の GUI（C ABI） | 画面は AppKit/SwiftUI、コアは Rust。C ABI は依存 0・2.4 秒ビルド（実測） | **S0 で測る**候補の 1 つ（22.5 MB の実績） |

コアの crate 分割は `terahid-core`（OS 非依存: レポート解釈、protobuf・Studio、キーマップ、ラベル、記録の判定、編集の履歴、設定）／`terahid-mac`（IOKit・CGEventTap・AppKit・TCC）／`terahid-cli`（コアの確認・テスト）。引継書の 3 層案とも合う【推測】。

### 入力のフック

| 候補 | 内容 | 扱い |
|---|---|---|
| CGEventTap（能動的、アクセシビリティ） | イベントの書き換え・破棄。ボタン 3 以降の破棄に実績あり（自作の別アプリ、`core-graphics` crate）。コールバックの遅れが入力全体の遅れ、macOS が止めうる。機器単位の判別が弱い【推測】 | **S0 で測る**（遅れ、再開、キーリピートへの影響） |
| CGEventTap（読むだけ、入力監視） | 観測用。Layer Viewer の記録で実績あり | S0 で測る（記録を継続する場合） |
| IOHIDManager（専有しない、入力監視） | 観測用。カーネルの時刻つき。Raw HID の受信に必須 | S0 で測る（Rust から IOKit を呼ぶ形。`hidapi` では時刻が取れない見込み【推測】） |
| IOHIDManager の専有（seize）＋再注入 | 機器単位でキーを奪ってリマップ。再注入の手段（`CGEventPost` か仮想 HID）で挙動が変わる。**合成した keyDown に macOS が自動リピートを付けるかは未確認**（引継書 §7.2） | S0 で測る（リマップの実現性の核心。Layer Viewer の記録との併存は (g)） |
| DriverKit の仮想キーボード（Karabiner 方式） | 出力を仮想キーボードにする。署名の権限（entitlement）とシステム拡張の承認が要る【推測】 | 参照のみ。重く、軽量という WISHLIST と衝突しうる。S0 でまず上の 4 つを測り、足りなければ検討 |
| Raw HID の受信（Usage Page 0xFF60） | 許可不要。購読の要求は専用キューから | S0 で測る（Layer Viewer の機能の最小の部分） |

### GUI のフロントエンド

| 候補 | 強み | 懸念 | 扱い |
|---|---|---|---|
| objc2 の AppKit を直接（Rust のみ） | 自作の mouse-dict-ocr で、メニューバー・ポップアップ・設定パネル・ログイン起動・許可案内を実装済み。NSPanel 等の API を直接使える。IME は標準の部品 | 表現力の高いカスタム描画（キーボードの図）は手書きの描画コード。Windows/Linux へは移植不可（別の GUI が要る） | **S0 で測る** |
| Swift AppKit/SwiftUI ＋ Rust コア（C ABI） | `stack-selection.md` の第一候補（参照アプリがあり macOS だけ）。標準の見た目・IME・ダークモードが自動。22.5 MB の実績 | 2 言語。WISHLIST は「Rust の crate」で機能を足す方針で、Swift の GUI は方針とずれうる。Windows/Linux 用に別の GUI が要る | **S0 で測る**（WISHLIST との整合は (g) で確認） |
| GPUI | Rust のみ、Windows/Linux の対応は資料上あり（確かめていない）。39 MB・224〜265 ms の実績 | 見た目は自前。IME はこの環境で未確認。nonactivating の最前面パネルが作れるかは未確認。API の変更が多く依存を固定する運用が要る。ビルドが重い（クリーン 7 分） | **S0 で測る**（小窓の nonactivating と IME が決め手になる） |
| Tauri 2 | 複数 OS で同じ UI | 空の窓で 70.9 MB（Layer Viewer の上限 35 MB の約 2 倍）、起動 0.3〜0.4 秒の差 | 参照のみ（過去の実測で基準に届かないため。S0 で測らず並べる） |
| egui／iced／Slint | Rust だけで手軽 | 標準の見た目から離れる。メモリは未計測 | 参照のみ（`stack-selection.md` が道具的な画面向けとする） |
| TUI／CLI | 最小 | 小窓・メニューバー・設定画面に不向き | `terahid-cli`（確認・テスト用）として併用 |

### S0 で作って測るべきもの（案）

1. 空のメニューバー常駐（objc2 直接）／（Swift AppKit ＋ C ABI）／（GPUI）の最小構成を作り、phys_footprint・初回描画・無操作 CPU・バイナリを測る（`footprint <pid>`、`ps -o time=` の 10 秒の増分、環境変数で起動からの時間）。
2. 各構成で「フォーカスを奪わない最前面の小窓」を作れるか、IME 入力の欄が使えるか（ランチャーの検索欄を想定）を確かめる。
3. 入力フックの最小試作: CGEventTap（能動）の処理遅延と無効化の再開、IOHIDManager の専有＋再注入での macOS の自動リピートの挙動、Raw HID のカーネルの時刻つきの受信（Rust から IOKit）。
4. 計測は高負荷時に歪む（`[[高負荷時のタイマーの遅れ]]`）ので、条件（負荷平均）を併記し複数回の中央値で記録する。

### 参照だけにするもの（S0 で測らない案）

- Tauri・egui・iced・Slint は、過去の実測・資料の値を PLAN §1.3 に並べるだけにする。
- DriverKit の仮想デバイスは、専有＋再注入で足りないと分かった場合のみ検討する。
- `hidapi`・`serialport`・`prost` 等の crate は、依存を増やさない方針（WISHLIST）により、手書き（protobuf）か直接の API 呼び出しを先に当たる。引継書も protobuf は手書きを推奨している。

---

## (f) 流用できる自作の部品

| プロジェクト | 流用できそうなもの | 確度 |
|---|---|---|
| `~/Github/mouse-dict-ocr`（どこでもポップアップ辞書。Rust、約 6,700 行、`objc2` 系・`core-graphics`・`dispatch2`、GUI フレームワークなし） | `src/menubar.rs`（`NSStatusItem`・設定パネル・右クリックで終了・稼働中のアイコン）、`src/permissions.rs`（入力監視・アクセシビリティ・画面収録の判定と設定画面を開く、許可の案内）、`src/login_item.rs`（ログイン時に起動）、`src/popup.rs`（カーソル付近のポップアップ、ダーク/ライト、画面の座標変換）、`src/config.rs`（設定）、`packaging/build_app.sh`（`.app` の組み立て。証明書があればそれで署名、無ければ ad-hoc）、`CGEventTap` でのトリガーキー判定 | 構成はファイル一覧とメニュー関連の関数名、README で確認【事実】。コードの中身と品質は精読していない。メモリは未計測 |
| `~/Github/file-classifier`（`fc-core`／`fc-mac`／`fc-cli`／`fc-app`、GPUI） | crate の分割（コア／OS／CLI／GUI）の実例、`scripts/bundle.sh` 系の `.app` 化と `/Applications` へのインストール | 規約の出自。構成は一覧で確認【事実】 |
| `~/Github/teraclaw`（`teraclaw-core`／`-mac`／`-app`／`-cli` ほか、GPUI Kit） | GPUI の S0 計測の手順と値、GPUI の複数ウィンドウ・初期フォーカス・画像キャッシュ等の勘所（KB のノード）。`HANDOFF.md` あり | 値は KB の記述。コードは未読 |
| `~/Github/teraviewer`（`tv-core`／`tv-mac`／`tv-app`＝Tauri、SwiftUI の試作は `prototypes/`） | Tauri と SwiftUI＋Rust の S0 計測の方法と値、C ABI での Swift 連携の試作 | 値は KB の記述。コードは未読 |
| `~/Github/nohrs`・`~/Github/gpui-component` | nohrs: GPUI 製のファイラー系の外部プロジェクトに見える（構成のみ）。gpui-component: KB によれば利用者のフォークは上流より 33 コミット遅れで使わなかった | 必要になったときだけ見る。流用の判断材料としては弱い |
| `~/Github/raycast-scripts` | Raycast のスクリプト 2 本（EasyFind での検索、NAS の検索。AppleScript と bash）。引数 1 個のテキスト入力 → 検索を実行する形 | 内容を確認【事実】。Raycast の「ランチャー・検索・スクリプト実行」のうち、利用者が実際に書いたスクリプトはこの 2 本だけ。terahid ではスクリプト実行を持たない方針（WISHLIST）なので、必要な処理は Rust の crate として作り直す前提になる【推測】。NAS のアドレス等が含まれるので、本書では値を書かない |
| `~/Github/dotfiles/shared-references/dev/templates/`（`Cargo.toml`・`scripts/bundle.sh`・`make_icon.swift`） | ワークスペースの lints・profile、`.app` 化、SF Symbols のアイコン | `stack-selection.md` が言及【事実】。テンプレートの中身は未読 |
| `~/Github/zmk-sofle/layer-viewer-mac/Tests/LayerViewerCoreTests/Fixtures.swift` | 実機で記録した Studio RPC の応答（16 進）。言語に依存しないので Rust のテストにそのまま貼れる | 【事実・引継書 §5.5】 |

---

## (g) 利用者に確認すべき未決事項の案

優先度の高いものから。各項に推奨案（【推測】）を付けた。

1. **GUI の言語・方式**（最重要）: 「Rust の crate で機能を足す」方針から、GUI も Rust のみ（objc2 の AppKit 直接、または GPUI）か、Swift の GUI ＋ Rust コア（C ABI）まで許容するか。S0 の計測で決める前提で、許容範囲だけ先に確認する。案: Rust のみを既定にし、S0 で小窓の nonactivating と IME が Rust だけで実現できなければ Swift の薄い GUI を再検討。
2. **layer-viewer-mac を置き換えるか、併存か**: 引継書は「terahid が同等（表示・記録・編集）になるまで止めない・消さない」。案: 同等になって一定期間併走させ、同じ出来事が両方の記録に同じ判定で残るかを比べてから切り替える（引継書 §9.1 の提案）。置き換え後の Layer Viewer の扱い（アーカイブ、リポジトリは zmk-sofle に残す）も確認する。
3. **移行中の併存の方法**: （ア）同じ Sofle のキーボード HID を terahid が専有（seize）するかどうか。専有すると Layer Viewer の記録が全体で止まり、誤った案内を出す。選択肢: 併存中は terahid で Sofle を専有しない／先に Layer Viewer 側の `kIOReturnExclusiveAccess` の扱いを直す（Layer Viewer のコード変更）。（イ）Karabiner を併存させるか段階的に止めるか。専有の関係が複雑になる。（ウ）Studio のシリアルポートは同時に開かない。（エ）`edits.jsonl` に 2 つのアプリが同時に追記しない。
4. **Karabiner の置き換え範囲**: Sofle は Karabiner に専有されていない（ポインティングデバイス兼用のため）。内蔵キーボード・マウスのリマップをどこまで terahid に持たせるか（利用者の実際のルールの棚卸しが前提で、別途調べる）。
5. **入力の出力方式**: 専有＋再注入（`CGEventPost`）で足りるか、DriverKit の仮想キーボードまで許容するか。後者は署名・システム拡張の承認・（個人利用でも）Apple Developer Program の権限が要る見込み【推測】で、軽量という方針と衝突しうる。S0 で前者の挙動（自動リピートの扱いなど）を確かめてから確認する案。
6. **記録機能（キーリピート調査）の扱い**: 原因が確定していない（矛盾が未解決）。terahid へ移すか、既定オフにするか、Layer Viewer 側に残すか（引継書 §8.4、PLAN Q5 で未決）。
7. **キーボードの対象範囲**: Eyelash Sofle 1 台だけか、別の自作キーボードも想定するか。想定するなら最初から機器ごとの保存場所・`DeviceProfile` を設計に入れる（引継書 §8.3）。1 台だけなら決め打ちで軽くできる。
8. **キーマップ編集・レイヤー追加削除の優先度**: 編集 GUI は最大の UI 部品。表示のみを先に移し、編集は後のステップにするか。レイヤー追加は予備レイヤーのファーム変更が要る。
9. **Windows/Linux の将来の扱い**: 入力フック・HID・メニューバー相当は OS ごとに別実装になる。いまは `terahid-mac` に隔離するだけで、実装は先送りにする案でよいか。GUI の選択（objc2 直接は移植不可）への影響も併せて確認する。
10. **ランチャー（Raycast 置き換え）の範囲**: 検索対象（アプリ・ファイル・スクリプト）、日本語入力の検索欄、グローバルホットキー。スクリプト・プラグインなしの方針なので、現在使っている Raycast の機能を棚卸しして crate 化する範囲を決める。
11. **性能の上限**: Layer Viewer は 35 MB／無操作 CPU 0.1 秒（10 秒あたり）だった。terahid は機能が増えるので、S0 の下限を測ったうえで PLAN §11.1 の上限（例: phys_footprint、起動時間）を利用者と決める。
12. **配布・署名**: 開発用証明書（Apple Development）で署名し `/Applications` に入れる運用でよいか（許可の保持のため）。公開リポジトリだが自分用なので Developer ID 署名・公証は後回しでよいか。
13. **設定と記録の保存場所・互換**: `~/.config/terahid/` を既定にし、Layer Viewer の `keymap.json`・`edits.jsonl` を読み書きするか（互換を保つなら同じ形式、ただし同時書き込みは避ける）、新規に作り直すか。
14. **公開リポジトリでの注意**: 記録ファイルや打鍵の並びをテストのフィクスチャに入れない、バンドル ID・パスは公開してよい形にする。

---

## 付録: 引用元と読み残し

- 引継書は日付が 2026-12-12 で、直近の本体（v1.5.0）と一致している。ただし本書の筆者は Swift のソースを直接は確認していないため、実装時にソースで裏取りする。
- 読み残し: layer-viewer-mac の `PLAN.md`（約 77 KB。§9 の Q1〜Q20、§11 の計測の詳細）、`firmware/layer-viewer/`（UF2 の成果物の置き場。ファームの成果物のみと見える）、mouse-dict-ocr の実コードと実メモリ、利用者の Karabiner・BetterTouchTool・BetterMouse・Raycast の実設定。PLAN の起草時に必要なら追加で読む。
