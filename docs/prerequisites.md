# 前提知識（PLAN.md §1.4 から分けたもの）

- 作成: 2026-12-13。PLAN.md が 60 KB を超えたため移した。

## 前提知識（knowledge-base）

着手前に読んだノート（出典: docs/research/layer-viewer-and-kb.md の (d)。ノートの本文は調査の段階で読んだ）。

**比較の基準（既存 4 アプリの常駐コスト）**: 2026-12-13 計測。合計 **13 プロセス、RSS 116.9 MiB、phys_footprint 386.7 MiB（root の 3 プロセスは footprint が取れないので RSS で補うと 397.3 MiB）、CPU 2.30%（`top` の 30 秒平均。100% ＝ 1 コア）**。内訳は [docs/inventory.md](docs/inventory.md) §5。最大は Raycast の Node.js バックエンド（phys_footprint 132.3 MiB）。Layer Viewer は別に 20〜22 MB（ピーク最大 37 MB）・無操作 CPU 0.06〜0.08 秒／10 秒。

ノートの一覧（分類と、この計画への効き方）は [docs/knowledge-base-notes.md](docs/knowledge-base-notes.md)。特に効いたもの:

- [[IOHIDManagerの全キーボード観測とKarabinerの専有]]・[[macOSの入力監視の許可とコード署名]]・[[CGEventTapによる追加マウスボタンの横取り]] — 入力のフックと許可の設計（§1.3・§5）
- [[Karabinerのkey_codeとキーボード配列]]・[[Karabiner-Elementsのアプリ別マウスボタン割り当て]] — キーとボタンの規則の持ち方（§4.3）
- [[AppKitの常駐オーバーレイアプリ]]・[[TauriとSwiftUIの計測値の比較（S0）]]・[[GPUIアプリの計測値（S0）]]・[[RustとSwiftのつなぎ方の比較]] — GUI の候補と計測の基準（§1.3）
- [[証明書署名によるキーチェーン許可の保持]]・[[高負荷時のタイマーの遅れ]]・[[PLAN.md駆動のAI開発]] — 署名・計測・進め方
- 利用者の好み（ノートから）: 重い常駐物を嫌う（Layer Viewer の上限は 35 MB）。標準アプリを参照アプリにして見た目と操作感を合わせる。過去のつまずき: Karabiner の専有で全キーボードの観測が失敗、署名が変わると許可が外れる、同期 HID 送信で主スレッドが止まる、GPUI の IME の不具合、Tauri は空の窓で約 71 MB。
