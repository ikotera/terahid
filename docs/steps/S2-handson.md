# S2 立ち会いの手順書（実機での確認）

- 対象: S2（安全策と入力の基盤）の実機の確認。実装の内容と受け入れ条件は [S2.md](S2.md)、PLAN の §8.2。
- **所要時間の目安: 約 50〜60 分**（必須の項目 0〜9 で約 45 分、任意の項目 10〜11 で約 15 分）。
- 準備ができたと AI が報告してから行う。利用者が「始める」と言うまで terahid は起動しない。
- 用語: dry-run（ドライラン）＝規則を評価して結果を数えるだけで、イベントを書き換えない。S2 の terahid は常にこれ。

## 0. 前提と安全の確認（5 分）

- **S2 の terahid は入力を書き換えない**。キー・マウス・スクロールのイベントはそのまま通し、種別ごとの件数と処理時間を数えるだけ。合成の入力も送らない。専有（seize）もしない。
- 予備の入力手段を手元に置く（内蔵キーボード・トラックパッド、または別のマウス）。キーボードが効かなくなっても、メニューバーの `T` からマウスで Quit できるようにするため。
- 自動終了がある（下の起動コマンドは 120 秒で自分で終わる）。
- 作業中の書類は保存しておく（万一の再起動に備えて）。
- 別の端末を 1 つ開いておく（止める操作用。`pkill` はここから打つ）。
- 記録されるもの（個人の入力内容は記録しない）: 種別ごとの件数（キー／ボタン／移動／スクロール）、コールバックの処理時間（p50・p99・最大）、規則の決定の件数（apply／pass-through）、OS がタップを無効化した回数、許可の有無、状態の変化の名前。**打った文字・押したキーの種類・アプリ名は記録しない**。保存先は `~/Library/Logs/terahid/`（`events.log` と `stats-<時刻>-<pid>.json`）。

### 止め方（先に覚える）

| 順 | 操作 | 効果 |
|---|---|---|
| 1 | **緊急停止キー: `control + option + command + shift + escape`**（4 つの修飾キーを押したまま Esc） | イベントタップを即座に外して素通しにする。メニューバーが `T!` になり、状態に「Pass-Through: Emergency stop」と出る |
| 2 | メニューバーの `T` → **Quit terahid** | 後始末をして終了（統計を書く） |
| 3 | 別の端末で `pkill -x terahid` | 同じ後始末をして終了（SIGTERM） |
| 4 | 別の端末で `pkill -9 -x terahid` | 強制終了。プロセスが無くなればタップも消えるので、入力はすぐ元に戻る |
| 5 | 何もしない | 起動から 120 秒で自動終了 |
| 最悪 | マウスでメニューバーから Quit／別の Mac から SSH で `pkill -9 -x terahid`／電源ボタンの長押し | 再起動後は何も常駐しない（ログイン項目に入れていない） |

緊急停止のキーは設定（`[safety] emergency_stop`）で変えられる。既定の組み合わせは、修飾キーを 4 つ使う（誤って押しにくい）のと、`command + option + escape`（強制終了）を含まない形にしたことで、既知のショートカットと衝突しにくい。

## 1. 許可を付ける（5 分）

terahid.app 自身に許可を付ける。**ダイアログは `--request-permissions` を付けた起動で 1 回だけ出る**（普段の起動では出さない）。

```bash
cd ~/Github/terahid
mkdir -p ~/Library/Logs/terahid
# 許可のダイアログを 1 回出す（メニューバーだけを 30 秒出して終わる。タップは作らない）
open -n target/handson/terahid.app --args --request-permissions --no-input --auto-exit-secs 30
```

1. 出たダイアログで「システム設定を開く」（または、システム設定 → プライバシーとセキュリティ）。
2. **入力監視（Input Monitoring）** と **アクセシビリティ（Accessibility）** の両方で terahid を有効にする。一覧に無ければ「+」で `target/handson/terahid.app` を選ぶ。
3. 許可は**次の起動から**効く。メニューバーの `T` を開き、許可の行が両方 `Granted` になることを確かめる（起動し直す）。
4. 見る点: 許可が無いうちは、メニューに `Input hooks are off (Permission Required)`、`Input Monitoring: Not Granted` などと**案内が出て、タップを作らない**。ダイアログが何度も出ない。
5. 署名: 立ち会い用の .app は Apple Development の証明書で署名してある（AI の報告に種類を書く）ので、作り直しても許可は外れない。アドホック署名だった場合は、作り直すたびに許可を付け直す。

**後で外す方法**: システム設定の同じ一覧で terahid をオフにして「−」で削除。または端末で
`tccutil reset ListenEvent com.ikotera.terahid && tccutil reset Accessibility com.ikotera.terahid`。

端末から実行ファイル（`target/handson/terahid.app/Contents/MacOS/terahid`）を直接起動すると、許可は**端末アプリのもの**が使われ、terahid.app の許可の確認にならない。この手順書は `open` で起動する（terahid.app 自身の許可を使う）。

## 起動コマンド（以降の項目で使う）

```bash
cd ~/Github/terahid
open -n target/handson/terahid.app --args \
  --config "$PWD/examples/s2-handson.toml" --hotkeys --auto-exit-secs 120
```

- 120 秒で自動終了し、終了時に `~/Library/Logs/terahid/stats-*.json` を書く。結果は `scripts/s2-collect.py report`。
- 設定 `examples/s2-handson.toml` は架空の dry-run 用。ランチャーのホットキーを cmd+space ではなく `control + option + shift + H` にしてある（Raycast の cmd+space を奪わないため）。`--hotkeys` を付けないとホットキーは登録されない。
- 起動したら、メニューバーに `T` が出る。クリックして、先頭行に版（`terahid v0.3.0`）、状態（`Active`）、許可の行を確かめる。

## 2. 素通し中に普段の入力が変わらない（約 10 分）

起動（120 秒）して、次を**普段どおり**行う。2〜3 回に分けてよい。

| 利用者がする操作 | 見る点 |
|---|---|
| テキストエディタで英数字・記号・大文字・数字・Backspace・矢印・Tab・Enter を打つ | 打ったとおりに出る。欠け・二重・遅れが無い |
| キーを押しっぱなし（自動リピート） | 普段どおり連続して入る |
| `command` `shift` `option` `control` の組み合わせ（⌘C・⌘V・⌘Z・⇧⌘4 など）、Caps Lock、fn | 普段どおり効く。修飾キーが押しっぱなしにならない |
| **日本語入力**: 「にほんご」と打って Space で変換、Enter で確定。英数・かなキーで切り替え | 変換候補が出る、確定できる、切り替わる。変換中の遅れが無い |
| マウスのクリック・ダブルクリック・右クリック・ドラッグ・サイドボタン | 普段どおり |
| スクロール（縦・横・慣性あり）、トラックパッドの 2 本指・ピンチ | 普段どおり滑らか。止まらない |
| Karabiner の入れ替え（例: ハイフンとセミコロン）・BTT のジェスチャーがある場合 | 普段どおり動く（項目 7 と同時に見てよい） |

記録される値（終了後 `scripts/s2-collect.py report`）: `callbacks` が数百〜数千、`kind_key`・`kind_button`・`kind_motion`・`kind_scroll` が触った種別だけ 0 でない、`tap_disabled` が 0、`own_skipped` が 0、`decision_apply`（dry-run の「当たった」件数）が右クリック・スクロールの回数ぶん。**入力が 1 つでも変わったら、その時刻と操作を控える**（`events.log` の時刻と突き合わせる）。

## 3. 能動タップのコールバックの処理時間（約 5 分）

PLAN §11.1: 1 回の処理が **99 パーセンタイルで 1 ms 以下**。規則の評価を入れた実物の値（S0 では空のコールバックしか測れなかった）。

| 利用者がする操作 | 見る点 |
|---|---|
| 起動して 120 秒の間、**マウスを速く動かし続ける（10 秒）→ キーを連打（10 秒）→ スクロールし続ける（10 秒）**。メニューバーの `T` を開いたまま打つ・動かす時間も 10 秒作る | 入力が引っかからない |
| 終了後 `scripts/s2-collect.py report` | 「コールバック p50 / p99 / 最大」の p99 が **1000 µs 以下**、「1 ms を超えた回数」が少ない |

メニューを開く・設定を再読み込みするなど、UI を動かした時間があっても p99 が伸びないこと（入力専用のスレッドで処理しているため）を見る。伸びた場合は、その時刻の操作を控える。

## 4. 緊急停止（約 3 分）

1. 起動する。`T` → 状態が `Active`。
2. **`control + option + command + shift + escape`** を押す。
3. 見る点: メニューバーが `T!` に変わる。メニューの状態が `Pass-Through: Emergency stop`。普段の入力は引き続き効く（そもそも素通し）。`~/Library/Logs/terahid/events.log` に `ModeChanged(Bypassed(Emergency))` が出る（時刻は押した時刻に近い）。
4. メニューの **Resume** で `Active` に戻る。もう一度緊急停止を押す。
5. 一時停止（項目 5）の最中に緊急停止を押しても、`Pass-Through: Emergency stop` になる。

## 5. Pause / Resume（約 3 分）

1. 起動し、メニューの **Pause**。見る点: `T⏸`、状態 `Paused`、メニューの項目が **Resume** に変わる。タイプ・マウスは普段どおり。
2. **Resume**。見る点: `T`、状態 `Active`。
3. 終了後、`events.log` に `ModeChanged(Paused)` と `ModeChanged(Active)` が時刻つきで残る。一時停止中はタップを外しているので、その間の `callbacks` は増えない（Pause の前後で統計を比べるなら、別々の起動で `stats` を取る）。

## 6. 自動的な素通し（遅いコールバック）と設定の再読み込み（約 5 分）

**6a 遅いコールバック**: わざと遅くして、素通しに切り替わることを見る。

```bash
open -n target/handson/terahid.app --args \
  --config "$PWD/examples/s2-handson.toml" --inject-delay-us 3000 --auto-exit-secs 60
```

- 全コールバックが 3 ms 余計に掛かる。マウスを少し動かす。
- 見る点: 1 秒以内に `T!`、状態 `Pass-Through: Callbacks too slow`、`events.log` に `ModeChanged(Bypassed(SlowCallbacks))`。素通しになった後は、マウスの動きの引っかかりが消える。**Resume** すると `Active` に戻り、また遅れて素通しに戻る。
- 注意: 遅れを入れた間はマウスが少し重い（3 ms × 連続 16 回まで）。上限は安全のため 50 ms に制限してある。OS によるタップの無効化（`kCGEventTapDisabledByTimeout`）を実際に起こす試験は、入力を長く止める危険があるので行わない（未確認として残す。復帰の判断は単体テストで確かめてある）。

**6b 設定の再読み込み**（前回の正常な設定で継続）:

1. 設定のコピーで起動する: `cp examples/s2-handson.toml /tmp/s2.toml`、`open -n target/handson/terahid.app --args --config /tmp/s2.toml --auto-exit-secs 120`。
2. 別の端末でコピーを壊す（元のファイルは触らない）: `printf '\n[safety]\nslow_streak = 0\n' >> /tmp/s2.toml`（`[safety]` が二重になり不正）。メニューの **Reload Configuration** を押す。
3. 見る点: メニューに `Using last valid configuration` の行が出て、入力・状態（`Active`）は変わらない。`events.log` に `config kept: …`（理由）が残る。コピーを直して（`cp examples/s2-handson.toml /tmp/s2.toml`）もう一度 Reload すると行が消え、`events.log` に `config reloaded`。
4. 起動時に不正な設定ファイルを渡した場合は、組み込みの既定値で動き続ける（終了後の `stats` の `config.source` に理由）。

## 7. Karabiner・BTT・BetterMouse と同時に動かす（約 5 分。項目 2・3 と並行してよい）

1. 起動前に `scripts/s2-collect.py others` を実行して、既存アプリが動いていることを記録する。
2. 普段どおり Karabiner の入れ替え・BTT のジェスチャー・BetterMouse のスクロールを使いながら、項目 2・3 を行う。
3. 見る点: 3 つのアプリの動作が普段と同じ。terahid の `tap_disabled` が 0。`hid_failed_exclusive_access` は Karabiner が専有する機器の数（S0 では 2）。入力の二重適用・取りこぼしが無い。terahid を終了した後も 3 つのアプリが普段どおり。
4. 参考: terahid の能動タップは Karabiner の出力（仮想キーボード）を見る位置（セッション）にある。BTT・BetterMouse もセッションのタップを使うので、順序によっては片方のイベントしか見えないことがある。S2 は素通しなので影響は出ない見込みだが、気づいた差を記録する。

## 8. 終了後に何も残らない（約 5 分）

次を**終了後**に確かめる（Quit・`pkill -x terahid`・強制終了の 3 通りのそれぞれで 1 回ずつ）。

```bash
pgrep -fl terahid                                  # 何も出ない
ls ~/Library/LaunchAgents /Library/LaunchAgents /Library/LaunchDaemons 2>/dev/null | grep -i terahid   # 何も出ない
ls ~/.config/terahid 2>/dev/null                   # S2 は設定を書かない（あなたが作っていなければ無い）
ls -l ~/Library/Logs/terahid                       # events.log と stats-*.json だけ
```

- Quit・`pkill -x terahid`: `stats-*.json` が書かれ、`events.log` の最後に `exit reason=quit`／`exit reason=signal`。
- `pkill -9 -x terahid`（強制終了）: 統計は書かれない（書く暇が無い）。見る点: **入力が直ちに普通に戻る**、`pgrep` が空。キーボード・マウスを専有していないので、他に解放するものは無い。
- 起動しっぱなしにしない（120 秒の自動終了を使う）。ログイン項目・LaunchAgent は作らない。

## 9. 常駐時のメモリ・CPU（約 6 分）

1. 起動する（`--auto-exit-secs 400`）。
2. **操作せずに**別の端末で: `scripts/s2-collect.py sample --secs 300 --interval 10 --out /tmp/s2-samples.json`
3. 見る点（PLAN §11.1）: `footprint_mb_max` が **40 MB 以下**、`cpu_secs_per_10s` が **0.05 秒未満**（無操作）。結果は `scripts/s2-collect.py report --samples /tmp/s2-samples.json` の表にも出る。
4. 操作中の CPU は参考値。上の項目 3 の間に `sample --secs 30 --interval 5` を取ってもよい。

## 10.（任意）S0 の未計測のうち安全なもの

- **機器ごとの専有なしの観測**: 項目 2 の途中で外付けキーボードを打つ・マウスを動かす。終了後の表で `機器の観測 開けた / 専有で失敗` が S0 の値（22 前後・2）に近く、`機器の入力の遅れ p50 / p99` が小さい。入力監視が無いと「許可で失敗」が増える（案内の区別。R-058）。
- **日本語入力（AppKit の入力欄）**: S0 の試作の入力パネルで日本語を打つ。
  ```bash
  cd ~/Github/terahid/spikes/gui-objc2 && CARGO_TARGET_DIR=~/Github/terahid/target/spike-objc2 cargo build --release
  TERAHID_SPIKE_OPEN=1 TERAHID_SPIKE_CLOSE_AFTER=60 TERAHID_SPIKE_MAX_SECS=90 ~/Github/terahid/target/spike-objc2/release/spike-gui-objc2
  ```
  入力欄に「にほんご」を入力・変換・確定。見る点: 変換候補が入力欄の近くに出る、確定できる、前面のアプリの入力に影響しない。90 秒で自動終了。

## 11.（任意・利用者が望めば）`hidutil` の再適用と fn（キーボードを専有しない）

**予備の外付けキーボード 1 台**だけで行う（自作キーボードは使わない）。機器の識別子（vendor・product）は `hidutil list` で確かめる。

```bash
hidutil property --get UserKeyMapping                          # 現在（通常は (null)）
# 例: その機器だけ Caps Lock を Backspace にする（<V> <P> は機器の 10 進の識別子）
hidutil property --matching '{"VendorID":<V>,"ProductID":<P>}' --set '{"UserKeyMapping":[{"HIDKeyboardModifierMappingSrc":0x700000039,"HIDKeyboardModifierMappingDst":0x70000002A}]}'
# 元に戻す（必ず実行する）
hidutil property --matching '{"VendorID":<V>,"ProductID":<P>}' --set '{"UserKeyMapping":[]}'
hidutil property --get UserKeyMapping                          # (null) に戻ったか
```

見る点: その機器だけに効く／他の機器に効かない、**再接続・スリープ復帰で消えるか**、fn（Apple 独自の用途）への割り当てが効くか。結果は S6 の方式（PLAN §9.2 Q12）に使う。再起動すれば元に戻る。

## 結果の集め方

```bash
scripts/s2-collect.py report                            # 最新の stats-*.json を PLAN §11.1 の上限と並べた表にする
scripts/s2-collect.py report --samples /tmp/s2-samples.json   # 項目 9 のメモリ・CPU も加える
scripts/s2-collect.py others                            # Karabiner・BTT・BetterMouse の動作の有無
tail -n 40 ~/Library/Logs/terahid/events.log             # 状態の変化の時刻
```

出力を AI に渡す（または貼る）と、PLAN の §11.2（計測記録）と S2.md の受け入れ記録に反映する。

## 記録表（立ち会いで埋める）

| # | 項目 | 結果 | メモ |
|---|---|---|---|
| 1 | 許可の付与・案内の表示（ダイアログは 1 回だけ） | | |
| 2 | 素通し中の入力（キー・マウス・スクロール・日本語入力）が変わらない | | |
| 3 | コールバックの p99（目標 ≤ 1 ms） | | |
| 4 | 緊急停止（素通し・メニューの表示・events.log） | | |
| 5 | Pause / Resume | | |
| 6a | 遅いコールバックで素通しに切り替わる | | |
| 6b | 不正な設定で前回の設定のまま／案内が出る | | |
| 7 | Karabiner・BTT・BetterMouse と同時に支障が無い | | |
| 8 | 終了後に何も残らない（Quit・SIGTERM・強制終了） | | |
| 9 | 常駐のメモリ（≤ 40 MB）・無操作の CPU（< 0.05 秒／10 秒） | | |
| 10 | 機器の観測（開けた数・専有の失敗・遅れ）／日本語入力（AppKit） | | |
| 11 | `hidutil` の再適用・fn（任意） | | |
