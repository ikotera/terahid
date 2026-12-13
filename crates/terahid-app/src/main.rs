//! terahid の常駐アプリ（S2: 素通しと安全策だけ）。
//!
//! メニューバーに常駐し、能動の CGEventTap でイベントを**そのまま通しながら**規則を評価して結果を数える
//! （dry-run）。書き換え・破棄・合成はしない。緊急停止・自動的な素通し・一時停止・終了時の統計の書き出しを持つ。
//! 立ち会いの手順は docs/steps/S2-handson.md。

#[cfg(target_os = "macos")]
mod args;
#[cfg(target_os = "macos")]
mod logging;
#[cfg(target_os = "macos")]
mod run;
#[cfg(target_os = "macos")]
mod ui;

#[cfg(target_os = "macos")]
fn main() {
    run::main();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("terahid は macOS 専用です");
    std::process::exit(2);
}
