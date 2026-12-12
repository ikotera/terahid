//! terahid のコア（GUI・OS に依存しない部分）。
//!
//! いまは版を返すだけ。設定のモデル・リマップの規則エンジン・ジェスチャー認識の
//! 純ロジックは S1 で足す（PLAN.md §8）。

/// ワークスペースの版（`Cargo.toml` の `[workspace.package] version`）。
/// 画面には常にこの値を表示する（PLAN.md §3）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 版を `v0.1.0` の形で返す。
pub fn version_label() -> String {
    format!("v{VERSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_label_has_v_prefix_and_three_parts() {
        let label = version_label();
        assert!(label.starts_with('v'));
        let parts: Vec<&str> = label[1..].split('.').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }
}
