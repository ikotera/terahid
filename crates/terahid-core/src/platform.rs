use crate::{Action, Event};

/// 入力アダプターは OS の型をここまでに抽象化する。
/// コールバック型の実装ではコアに直接 `Event` を渡してもよい。
pub trait EventSource {
    type Error;
    fn next_event(&mut self) -> Result<Option<Event<'_>>, Self::Error>;
}

/// 動作の実行は OS のアダプターの責任。S1 では実機用の実装を持たない。
/// 押下に対応する解放・再読込時の停止は S2 の状態管理を通す。
pub trait InputAdapter: EventSource {
    fn apply(&mut self, action: &Action) -> Result<(), Self::Error>;
}
