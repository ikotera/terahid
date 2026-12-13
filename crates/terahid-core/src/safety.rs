//! 安全策の純粋な判断（S2）。OS・時計・ファイルに触れない。時刻と処理時間は呼び出し側が渡す。
//!
//! 入力を横取りするアプリは、止まった・遅れたときに入力が使えなくなるのが最も重い故障
//! （docs/spec.md §5）。ここでは「いつ素通しに戻すか」「何を解放するか」を判断だけとして持ち、
//! イベントタップの無効化や CGEvent の送出は OS 側（terahid-mac）が行う。

use crate::{ConfigError, Key, Modifier, Modifiers};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

// ---------------------------------------------------------------- 合成イベントの印

/// terahid が合成したイベントに付ける印（macOS では CGEvent の `kCGEventSourceUserData`）。
/// この印のあるイベントは規則に戻さない（再帰・二重適用の防止）。値は ASCII の "terahid\0"。
pub const OWN_EVENT_MARKER: i64 = 0x7465_7261_6869_6400;

pub fn is_own_event(marker: i64) -> bool {
    marker == OWN_EVENT_MARKER
}

// ---------------------------------------------------------------- 緊急停止のキー

/// キー 1 つと修飾キーの組み合わせ。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chord {
    pub key: Key,
    pub modifiers: Vec<Modifier>,
}

impl Chord {
    /// 押されている修飾キーが必要な修飾キーをすべて含み、キーが一致すれば真。
    /// 余分な修飾キー（Caps Lock・fn など）は許す（緊急時に確実に効かせるため）。
    pub fn matches(&self, key: Key, pressed: Modifiers) -> bool {
        key == self.key && self.modifiers.iter().all(|m| pressed.contains(*m))
    }
}

/// 安全策の設定（`[safety]`）。既定値は S2 の立ち会いで確かめる前提の仮決め。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SafetyConfig {
    /// 緊急停止。既定は ctrl+alt+cmd+shift+escape（4 つの修飾キーと Esc。誤って押しにくく、
    /// 既知のショートカットと衝突しにくい。cmd+alt+escape は「強制終了」なので含めない形にした）。
    pub emergency_stop: Chord,
    /// コールバック 1 回の処理時間の上限（マイクロ秒）。PLAN §11.1 の 99 パーセンタイル 1 ms に合わせる。
    pub callback_budget_us: u32,
    /// 上限を連続してこの回数超えたら素通しに切り替える。
    pub slow_streak: u32,
    /// OS にタップを無効化された回数がこの窓の中でこの回数に達したら素通しに切り替える。
    pub tap_disable_limit: u32,
    pub tap_disable_window_secs: u32,
}

impl Default for SafetyConfig {
    fn default() -> Self {
        Self {
            emergency_stop: Chord {
                key: Key::ESCAPE,
                modifiers: vec![Modifier::Ctrl, Modifier::Alt, Modifier::Cmd, Modifier::Shift],
            },
            callback_budget_us: 1_000,
            slow_streak: 16,
            tap_disable_limit: 3,
            tap_disable_window_secs: 10,
        }
    }
}

impl SafetyConfig {
    pub(crate) fn validate(&self) -> Result<(), ConfigError> {
        let bad = |field: &str, reason: &str| ConfigError::invalid(format!("safety.{field}"), reason);
        let chord = &self.emergency_stop;
        for (i, m) in chord.modifiers.iter().enumerate() {
            if chord.modifiers[..i].contains(m) {
                return Err(bad("emergency_stop", "duplicate modifier"));
            }
        }
        if chord.modifiers.iter().filter(|m| **m != Modifier::Fn).count() < 2 {
            return Err(bad(
                "emergency_stop",
                "needs at least two modifiers other than fn (a plain key could stop terahid by accident)",
            ));
        }
        if matches!(chord.key.keyboard_usage(), Some(0xe0..=0xe7) | None) {
            return Err(bad("emergency_stop", "the key must not be a modifier key or fn"));
        }
        let in_range = |v: u32, lo: u32, hi: u32| (lo..=hi).contains(&v);
        if !in_range(self.callback_budget_us, 100, 100_000) {
            return Err(bad("callback_budget_us", "expected 100..=100000"));
        }
        if !in_range(self.slow_streak, 1, 1_000) {
            return Err(bad("slow_streak", "expected 1..=1000"));
        }
        if !in_range(self.tap_disable_limit, 1, 64) {
            return Err(bad("tap_disable_limit", "expected 1..=64"));
        }
        if !in_range(self.tap_disable_window_secs, 1, 3_600) {
            return Err(bad("tap_disable_window_secs", "expected 1..=3600"));
        }
        Ok(())
    }

    pub fn guard_limits(&self) -> GuardLimits {
        GuardLimits {
            budget_ns: u64::from(self.callback_budget_us) * 1_000,
            slow_streak: self.slow_streak,
            disable_limit: self.tap_disable_limit as usize,
            disable_window_ns: u64::from(self.tap_disable_window_secs) * 1_000_000_000,
        }
    }
}

// ---------------------------------------------------------------- 状態機械

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BypassReason {
    /// 緊急停止のキー。
    Emergency,
    /// コールバックが続けて遅かった。
    SlowCallbacks,
    /// OS がタップを何度も無効化した。
    TapDisabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 規則を評価している（S2 では結果を記録するだけ）。
    Active,
    /// 利用者の操作で一時停止（タップを外している）。
    Paused,
    /// 安全策で素通しに戻した。利用者が明示的に再開するまで戻さない。
    Bypassed(BypassReason),
}

impl Mode {
    /// アトミック変数で共有するための番号。
    pub fn code(self) -> u8 {
        match self {
            Self::Active => 0,
            Self::Paused => 1,
            Self::Bypassed(BypassReason::Emergency) => 2,
            Self::Bypassed(BypassReason::SlowCallbacks) => 3,
            Self::Bypassed(BypassReason::TapDisabled) => 4,
        }
    }
    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Paused,
            2 => Self::Bypassed(BypassReason::Emergency),
            3 => Self::Bypassed(BypassReason::SlowCallbacks),
            4 => Self::Bypassed(BypassReason::TapDisabled),
            _ => Self::Active,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapDisableCause {
    /// `kCGEventTapDisabledByTimeout`（コールバックが遅く OS が外した）。
    Timeout,
    /// `kCGEventTapDisabledByUserInput`。
    UserInput,
}

/// 呼び出し側（OS 層）が行うこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    None,
    /// タップを有効に戻す。
    EnableTap,
    /// タップを無効にして素通しにする（押している合成入力の解放も行う）。
    DisableTap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuardLimits {
    pub budget_ns: u64,
    pub slow_streak: u32,
    pub disable_limit: usize,
    pub disable_window_ns: u64,
}

pub struct Guard {
    limits: GuardLimits,
    mode: Mode,
    slow_run: u32,
    disabled_at: Vec<u64>,
}

impl Guard {
    pub fn new(limits: GuardLimits) -> Self {
        Self {
            limits,
            mode: Mode::Active,
            slow_run: 0,
            disabled_at: Vec::with_capacity(limits.disable_limit + 1),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// コールバック 1 回の処理時間を渡す。続けて上限を超えたら素通しにする。
    pub fn observe_duration(&mut self, nanos: u64) -> Reaction {
        if self.mode != Mode::Active {
            return Reaction::None;
        }
        if nanos <= self.limits.budget_ns {
            self.slow_run = 0;
            return Reaction::None;
        }
        self.slow_run += 1;
        if self.slow_run >= self.limits.slow_streak {
            self.mode = Mode::Bypassed(BypassReason::SlowCallbacks);
            return Reaction::DisableTap;
        }
        Reaction::None
    }

    /// OS がタップを無効化した。窓の中で回数が上限に達したら復帰せず素通しにする。
    pub fn observe_tap_disabled(&mut self, _cause: TapDisableCause, now_ns: u64) -> Reaction {
        if self.mode != Mode::Active {
            return Reaction::None;
        }
        let window = self.limits.disable_window_ns;
        self.disabled_at.retain(|t| now_ns.saturating_sub(*t) <= window);
        self.disabled_at.push(now_ns);
        if self.disabled_at.len() >= self.limits.disable_limit {
            self.mode = Mode::Bypassed(BypassReason::TapDisabled);
            Reaction::DisableTap
        } else {
            Reaction::EnableTap
        }
    }

    /// 緊急停止。どの状態からでも素通しにする（一時停止中でも理由を残す）。
    pub fn emergency(&mut self) -> Reaction {
        self.mode = Mode::Bypassed(BypassReason::Emergency);
        Reaction::DisableTap
    }

    pub fn pause(&mut self) -> Reaction {
        if self.mode == Mode::Active {
            self.mode = Mode::Paused;
            Reaction::DisableTap
        } else {
            Reaction::None
        }
    }

    /// 一時停止・素通しから明示的に再開する。数え直す。
    pub fn resume(&mut self) -> Reaction {
        if self.mode == Mode::Active {
            return Reaction::None;
        }
        self.mode = Mode::Active;
        self.slow_run = 0;
        self.disabled_at.clear();
        Reaction::EnableTap
    }
}

// ---------------------------------------------------------------- 押しっぱなしの防止

/// terahid が合成して押している入力。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeldInput {
    Key(Key),
    Button(u8),
}

/// 解放を実際に行う OS 側の実装（合成した key up・button up を送る）。
pub trait Releaser {
    fn release(&mut self, input: HeldInput);
}

/// 合成した押下の台帳。押したら記録し、離したら消す。素通しへの切り替え・設定の再読み込み・
/// 終了・停止の時は、残っているものを必ず離す。S2 では何も合成しないので常に空。
#[derive(Default)]
pub struct HeldSet {
    items: Vec<HeldInput>,
}

impl HeldSet {
    pub fn press(&mut self, input: HeldInput) {
        if !self.items.contains(&input) {
            self.items.push(input);
        }
    }
    pub fn release(&mut self, input: HeldInput) -> bool {
        let before = self.items.len();
        self.items.retain(|i| *i != input);
        self.items.len() != before
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    /// 押した順の逆に、残っているものをすべて離して空にする。離した数を返す。
    pub fn release_all(&mut self, releaser: &mut dyn Releaser) -> usize {
        let count = self.items.len();
        while let Some(input) = self.items.pop() {
            releaser.release(input);
        }
        count
    }
}

// ---------------------------------------------------------------- 処理時間の統計

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LatencySummary {
    pub count: u64,
    pub p50_ns: u64,
    pub p99_ns: u64,
    pub max_ns: u64,
    pub over_budget: u64,
}

/// 標本（ナノ秒。多すぎて落とした分は含まない）から p50・p99 を出す。`count` は全件数。
pub fn summarize_latency(samples: &mut [u32], count: u64, max_ns: u64, over_budget: u64) -> LatencySummary {
    samples.sort_unstable();
    let pick = |p: f64| -> u64 {
        if samples.is_empty() {
            0
        } else {
            u64::from(samples[(((samples.len() - 1) as f64) * p).round() as usize])
        }
    };
    LatencySummary {
        count,
        p50_ns: pick(0.5),
        p99_ns: pick(0.99),
        max_ns,
        over_budget,
    }
}

// ---------------------------------------------------------------- 許可と機器の開けない理由（R-058）

/// 実機に問い合わせた許可の結果（ダイアログを出さずに調べた値）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PermissionState {
    pub input_monitoring: bool,
    pub accessibility: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionAdvice {
    Granted,
    NeedInputMonitoring,
    NeedAccessibility,
    NeedBoth,
}

impl PermissionState {
    pub fn advice(self) -> PermissionAdvice {
        match (self.input_monitoring, self.accessibility) {
            (true, true) => PermissionAdvice::Granted,
            (false, true) => PermissionAdvice::NeedInputMonitoring,
            (true, false) => PermissionAdvice::NeedAccessibility,
            (false, false) => PermissionAdvice::NeedBoth,
        }
    }
    /// 能動のタップは入力監視とアクセシビリティの両方がそろって初めて作る。
    pub fn can_run_active_tap(self) -> bool {
        self.input_monitoring && self.accessibility
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidOpenFailure {
    /// 入力監視の許可が無い。
    PermissionDenied,
    /// 他のアプリが専有している（Karabiner など）。
    ExclusivelyHeld,
    Other(u32),
}

/// `IOHIDDeviceOpen` の戻り値（IOReturn）を、案内に使える理由に分ける。成功なら `None`。
pub fn classify_hid_open(code: u32) -> Option<HidOpenFailure> {
    match code {
        0 => None,
        0xe000_02c5 => Some(HidOpenFailure::ExclusivelyHeld), // kIOReturnExclusiveAccess
        0xe000_02c1 | 0xe000_02e2 => Some(HidOpenFailure::PermissionDenied), // NotPrivileged / NotPermitted
        other => Some(HidOpenFailure::Other(other)),
    }
}

// ---------------------------------------------------------------- 設定の再読み込み（前回の正常値を保つ）

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReloadOutcome {
    Applied,
    /// 新しい設定が不正なので前回の正常な設定で続ける。理由つき。
    Kept(String),
}

pub struct ConfigHolder {
    current: crate::Config,
    last_error: Option<String>,
}

impl ConfigHolder {
    pub fn new(initial: crate::Config) -> Self {
        Self {
            current: initial,
            last_error: None,
        }
    }
    pub fn current(&self) -> &crate::Config {
        &self.current
    }
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
    /// 読み込み前の失敗（ファイルを読めない等）を、設定は前回のままで理由だけ残す。
    pub fn note_error(&mut self, reason: &str) {
        self.last_error = Some(reason.to_owned());
    }
    /// 検証に通れば置き換え、通らなければ前回のまま理由を残す。
    pub fn reload(&mut self, text: &str) -> ReloadOutcome {
        match crate::Config::parse(text) {
            Ok(config) => {
                self.current = config;
                self.last_error = None;
                ReloadOutcome::Applied
            }
            Err(error) => {
                let reason = error.to_string();
                self.last_error = Some(reason.clone());
                ReloadOutcome::Kept(reason)
            }
        }
    }
}

// ---------------------------------------------------------------- 記録（JSON の 1 段の組み立て）

/// 終了時の統計を書き出す最小の JSON 組み立て（依存を増やさない）。値は数・真偽・文字列と入れ子の対象だけ。
/// 打った文字・押したキーの種類は渡さない（種別ごとの件数だけ）。
#[derive(Default)]
pub struct JsonObject {
    body: String,
}

impl JsonObject {
    pub fn new() -> Self {
        Self::default()
    }
    fn key(&mut self, key: &str) {
        if !self.body.is_empty() {
            self.body.push(',');
        }
        self.body.push('"');
        escape_into(&mut self.body, key);
        self.body.push_str("\":");
    }
    pub fn num(mut self, key: &str, value: u64) -> Self {
        self.key(key);
        let _ = write!(self.body, "{value}");
        self
    }
    pub fn float(mut self, key: &str, value: f64) -> Self {
        self.key(key);
        let _ = write!(self.body, "{value:.3}");
        self
    }
    pub fn boolean(mut self, key: &str, value: bool) -> Self {
        self.key(key);
        self.body.push_str(if value { "true" } else { "false" });
        self
    }
    pub fn text(mut self, key: &str, value: &str) -> Self {
        self.key(key);
        self.body.push('"');
        escape_into(&mut self.body, value);
        self.body.push('"');
        self
    }
    /// 既に JSON として組み立てた要素を `,` で連ねたもの（空でもよい）を配列として入れる。
    pub fn raw_array(mut self, key: &str, joined_items: &str) -> Self {
        self.key(key);
        let _ = write!(self.body, "[{joined_items}]");
        self
    }
    pub fn object(mut self, key: &str, value: Self) -> Self {
        self.key(key);
        self.body.push_str(&value.finish());
        self
    }
    pub fn finish(self) -> String {
        format!("{{{}}}", self.body)
    }
}

fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
}

impl LatencySummary {
    pub fn to_json(self) -> JsonObject {
        JsonObject::new()
            .num("count", self.count)
            .num("p50_ns", self.p50_ns)
            .num("p99_ns", self.p99_ns)
            .num("max_ns", self.max_ns)
            .num("over_budget", self.over_budget)
    }
}
