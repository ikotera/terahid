# 依存クレートとライセンス

S1 の既定対象は `terahid-core` と `terahid-cli`。実行時に OS 用のライブラリは追加していない。設定と試運転列に同じ TOML 解析器を使い、コマンドラインの引数処理は標準ライブラリで行う。実際の解決版の正本は `Cargo.lock`。

| 種別 | パッケージ（S1 の解決版） | ライセンス |
|---|---|---|
| 直接 | `serde` 1.0.230、`toml` 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| 間接 | `serde_core` 1.0.230、`serde_spanned` 1.1.3、`toml_datetime` 1.1.3+spec-1.1.0、`toml_parser` 1.1.7+spec-1.1.0、`toml_writer` 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| 間接 | `winnow` 1.0.5 | MIT |
| ビルド時 | `serde_derive` 1.0.230、`proc-macro2` 1.0.107、`quote` 1.0.47、`syn` 3.0.10 | MIT OR Apache-2.0 |
| ビルド時 | `unicode-ident` 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |

版とライセンスは `cargo metadata --format-version 1 --locked` の `packages` から確認した。OS・画面の試作は独立したワークスペース（`spikes/`）であり、この一覧に含まない。
