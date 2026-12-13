# 依存クレートとライセンス

S1 の既定対象は `terahid-core` と `terahid-cli`。S2 で `terahid-mac`（外部クレートなし。C API を直接宣言）と `terahid-app`（下の表）を足した。設定と試運転列に同じ TOML 解析器を使い、コマンドラインの引数処理は標準ライブラリで行う。実際の解決版の正本は `Cargo.lock`。

| 種別 | パッケージ（S1 の解決版） | ライセンス |
|---|---|---|
| 直接 | `serde` 1.0.230、`toml` 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| 間接 | `serde_core` 1.0.230、`serde_spanned` 1.1.3、`toml_datetime` 1.1.3+spec-1.1.0、`toml_parser` 1.1.7+spec-1.1.0、`toml_writer` 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| 間接 | `winnow` 1.0.5 | MIT |
| ビルド時 | `serde_derive` 1.0.230、`proc-macro2` 1.0.107、`quote` 1.0.47、`syn` 3.0.10 | MIT OR Apache-2.0 |
| 直接（`terahid-app`、macOS のみ） | `objc2` 0.6.5、`objc2-app-kit` 0.3.2、`objc2-foundation` 0.3.2、`dispatch2` 0.3.1、`libc` 0.2.191 | MIT／Zlib／Apache-2.0 のいずれか（各クレートの表記に従う。S0 の試作と同じ版） |
| 間接（同上） | `objc2-core-foundation`・`objc2-core-graphics`・`objc2-core-data`・`objc2-core-image`・`objc2-core-text`・`objc2-core-video`・`objc2-cloud-kit`・`objc2-io-surface`・`objc2-quartz-core`・`objc2-encode`・`block2`・`bitflags` | 同上 |
| ビルド時 | `unicode-ident` 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |

版とライセンスは `cargo metadata --format-version 1 --locked` の `packages` から確認した。OS・画面の試作は独立したワークスペース（`spikes/`）であり、この一覧に含まない。
