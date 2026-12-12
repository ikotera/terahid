# 技術の候補（PLAN.md §1.3 の詳細）

- 作成: 2026-12-13（v0.1.0）。出典は [research/layer-viewer-and-kb.md](research/layer-viewer-and-kb.md) の (e)。過去の実測は条件が違うので横並びの絶対比較はしない。
- 判定は S0（v0.2.0）の計測で確定した。要点は PLAN.md §1.3、理由は [steps/S0.md](steps/S0.md)、値は [measurements.md](measurements.md)。下の「S0 の判定の全文」が PLAN.md §1.3 の元の表。

**GUI（フロントエンド）**

| 候補 | 判定 | 理由 |
|---|---|---|
| objc2 で AppKit を直接（Rust のみ） | S0 で計測して決める | 自作の mouse-dict-ocr でメニューバー・ポップアップ・設定パネル・ログイン時の起動・許可の案内の実装例がある。フォーカスを奪わない `NSPanel` を直接作れる。メモリは未計測。Windows・Linux へは別の GUI が要る |
| Swift AppKit／SwiftUI ＋ Rust コア（C ABI） | S0 で計測して決める | `stack-selection.md` の第一候補（macOS 専用・参照アプリあり）。空の窓 22.5 MB の実績（teraviewer の試作）。2 言語になり、「機能は Rust の crate で足す」方針とずれうる（§9.2 Q11） |
| GPUI（Rust のみ） | S0 で計測して決める | Rust だけで完結し、将来の Windows・Linux の候補。空の窓 39 MB・初回描画 224〜265 ms の実績（teraclaw の試作）。nonactivating の最前面パネルと IME が作れるかが未確認で、決め手になる |
| Tauri 2 | 参照のみ（S0 で作らない） | 空の窓 70.9 MB（WebKit の子プロセスを含む）。Layer Viewer の実測 20〜22 MB の 3 倍以上で、軽さ最優先の方針に合わない |
| egui／iced／Slint | 参照のみ | 標準の見た目から離れる（設定画面を System Settings に合わせる方針に合わない） |
| CLI（terahid-cli） | 採用（GUI と併用） | 設定の検証・規則の試運転・計測に使う。GUI ではない |

**入力のフックと出力**

| 候補 | 判定 | 理由 |
|---|---|---|
| CGEventTap（能動的。アクセシビリティ） | S0 で計測して決める | マウスのボタン・スクロール・描画ジェスチャー・キーの書き換えの基本。追加ボタンの横取りは自作の別アプリで実績あり。イベントに機器の識別が付かないため、機器ごとのキーの入れ替えには足りない見込み【推測】 |
| IOHIDManager（専有しない・観測。入力監視） | S0 で計測して決める | 機器の識別とカーネルの時刻。Layer Viewer の記録と Raw HID の受信で実績あり |
| IOHIDManager の専有（seize）＋再注入（`CGEventPost`） | S0 で計測して決める | 機器ごとのキーの入れ替え（K4〜K10）の本命。合成したキーに macOS が自動リピートを付けるか、修飾キーの状態が崩れないかが未確認 |
| `hidutil`（UserKeyMapping。機器単位の単純な入れ替え） | S0 で確かめる | ドライバ無し・常駐の処理なしで済む可能性。条件付き（アプリ別・修飾キーの組み合わせ）には向かない。今の設定のどこまでが収まるかを確かめる |
| 仮想 HID（DriverKit。Karabiner 方式） | 参照のみ（上で足りないと分かったときだけ検討） | root のデーモン・システム拡張の承認・特別な権限が要り【推測】、軽さと単純さの方針に反する |

## S0 の判定の全文（PLAN.md §1.3 から移した）

S0（v0.2.0）で 3 つの GUI と入力のフックを試作して計測し、決めた。理由・計測・立ち会いの項目は [docs/steps/S0.md](docs/steps/S0.md)、生の値と条件は [docs/measurements.md](docs/measurements.md)、候補の過去の実測は [docs/tech-candidates.md](docs/tech-candidates.md)。計測は負荷の高い Mac（負荷平均 5〜16）で行ったので、時間の値はぶれが大きく、メモリの値の方が信頼できる。

| 区分 | 候補 | 判定（S0） |
|---|---|---|
| GUI | **objc2 で AppKit を直接（Rust のみ）** | **採用（暫定。§9.2 Q11 で利用者に確認）**。常駐 11.7 MB・入力欄を出した後 14.6〜22.8 MB・バイナリ 0.41 MB・依存 18 クレート。標準の部品で日本語入力・設定画面の見た目が自動。mouse-dict-ocr に実装例 |
| GUI | Swift AppKit＋Rust コア（C ABI） | 不採用（逃げ道として残す）。計測は objc2 とほぼ同じ（常駐 11.6 MB・開いた後 15.8〜23.3 MB）。2 言語になる点だけが差。S7 で objc2 の設定画面が重すぎると分かれば「画面だけ Swift」へ |
| GUI | GPUI | 不採用。常駐 12.0 MB だが開いた後 21.4〜25.8 MB（ピーク 36.7）、バイナリ 3.88 MB、依存 719 クレート、メニューバーの公開 API が無い（objc2 を併用）、日本語入力が未確認、見た目は自前。将来の他 OS 対応は 1.0.0 の後に判断（Q17） |
| GUI | Tauri 2・egui／iced／Slint | 参照のみ（作っていない。Tauri は空の窓 70.9 MB の過去の実測） |
| GUI 以外 | terahid-cli（設定の検証・試運転・計測） | 採用 |
| 入力 | CGEventTap（能動。マウスのボタン・スクロール・ジェスチャー） | 採用。作れた。listen-only は自然の 464 件で p99 375 ns（空のコールバック）。能動の処理時間は未計測（立ち会い） |
| 入力 | IOHIDManager（専有しない観測） | 採用。**機器ごとに開く**（一括の open は Karabiner の専有で `0xe00002c5`。24 機器中 22 が開けた）。時刻の遅れは未計測 |
| 入力 | ホットキー（Carbon `RegisterEventHotKey`） | 採用（S8）。cmd+space を登録できた（許可不要。Raycast が動いたままで） |
| 入力 | `hidutil` の UserKeyMapping（機器別の 1 対 1 の入れ替え） | **S6 の第一候補（推奨。§9.2 Q12）**。仕組みは資料で確認、現在は未使用（全サービス `(null)`）。再接続・スリープ後の再適用と fn は立ち会いで確かめる |
| 入力 | IOHIDManager の専有＋`CGEventPost` の再注入 | **試作しない**（入力を止める危険）。Karabiner の資料では専有に root が必要。ユーザー権限で専有できるかを立ち会いで確かめるまで保留 |
| 入力 | 仮想 HID（DriverKit。Karabiner 方式） | 使わない（root のデーモン・システム拡張が要り、軽さと単純さの方針に反する） |

**常駐の形**: 単一のユーザー権限の常駐プロセス（メニューバー）。描画中のコールバックの遅れは S0 では測れていない（利用者の入力が来なかった）ので、S2 で規則の評価を入れた実物で測り、伸びるなら入力のフック専用のスレッドまたはプロセスの分割を検討する。

**ビルドのコマンド（予定）**: `cargo build --release -p terahid-app`（GUI のクレートは S3 で `crates/terahid-app` に作る）。`.app` は `scripts/bundle.sh`（`dist/terahid.app`。署名は Apple Development の証明書、無ければアドホック）、`scripts/bundle.sh --install` で `/Applications` に入れ替える。いまの `bundle.sh` は S0 の試作（`spikes/gui-objc2`）を組み立てる。CI（`build-macos.yml`）も同じ `scripts/bundle.sh` で `.app` を作って upload する。Swift は使わないので Swift のビルドは要らない。
