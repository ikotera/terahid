//! S2 の安全策の判断（OS に触れない）。架空の時刻・処理時間だけを使う。
use terahid_core::{
    BypassReason, Chord, Config, ConfigHolder, Guard, HeldInput, HeldSet, HidOpenFailure, JsonObject,
    Key, Mode, Modifier, Modifiers, OWN_EVENT_MARKER, PermissionAdvice, PermissionState, Reaction,
    ReloadOutcome, Releaser, SafetyConfig, TapDisableCause, classify_hid_open, is_own_event,
    summarize_latency,
};

const MS: u64 = 1_000_000;
const SEC: u64 = 1_000_000_000;

fn guard() -> Guard {
    Guard::new(SafetyConfig::default().guard_limits())
}

#[test]
fn default_emergency_chord_is_four_modifiers_and_escape() {
    let chord = SafetyConfig::default().emergency_stop;
    let all = Modifiers::new(&[Modifier::Ctrl, Modifier::Alt, Modifier::Cmd, Modifier::Shift]);
    assert!(chord.matches(Key::ESCAPE, all));
    // 余分な修飾キーが付いていても効く
    assert!(chord.matches(Key::ESCAPE, Modifiers::new(&[Modifier::Ctrl, Modifier::Alt, Modifier::Cmd, Modifier::Shift, Modifier::Fn])));
    // 1 つでも欠ければ効かない／別のキーでも効かない
    assert!(!chord.matches(Key::ESCAPE, Modifiers::new(&[Modifier::Ctrl, Modifier::Alt, Modifier::Cmd])));
    assert!(!chord.matches(Key::SPACE, all));
}

#[test]
fn safety_settings_are_validated_and_changeable() {
    let ok = Config::parse(
        "[safety]\nemergency_stop = { key = 'f12', modifiers = ['ctrl', 'alt'] }\nslow_streak = 4\n",
    )
    .expect("2 つの修飾キー＋F12 は妥当");
    assert_eq!(ok.safety.slow_streak, 4);
    assert_eq!(ok.safety.callback_budget_us, 1_000, "省略した項目は既定");

    for bad in [
        "[safety]\nemergency_stop = { key = 'escape', modifiers = ['cmd'] }\n", // 修飾キーが 1 つ
        "[safety]\nemergency_stop = { key = 'escape', modifiers = ['cmd', 'cmd'] }\n", // 重複
        "[safety]\nemergency_stop = { key = 'escape', modifiers = ['cmd', 'fn'] }\n", // fn は数えない
        "[safety]\nemergency_stop = { key = 'left-cmd', modifiers = ['ctrl', 'alt'] }\n", // 修飾キーそのもの
        "[safety]\nemergency_stop = { key = 'escape', modifiers = [] }\n",
        "[safety]\nslow_streak = 0\n",
        "[safety]\ncallback_budget_us = 5\n",
        "[safety]\ntap_disable_limit = 0\n",
        "[safety]\nunknown = 1\n",
    ] {
        assert!(Config::parse(bad).is_err(), "拒否されるはず: {bad}");
    }
}

#[test]
fn default_config_round_trips_with_safety_section() {
    let config = Config::default();
    let text = config.to_toml().expect("既定値を書き出せる");
    assert!(text.contains("[safety"));
    assert_eq!(Config::parse(&text).expect("書き出した設定を読み戻せる"), config);
}

#[test]
fn consecutive_slow_callbacks_switch_to_pass_through() {
    let mut g = guard(); // 上限 1 ms・連続 16 回
    for _ in 0..15 {
        assert_eq!(g.observe_duration(2 * MS), Reaction::None);
    }
    // 途中で速いものが 1 回挟まれば数え直す
    assert_eq!(g.observe_duration(100_000), Reaction::None);
    for _ in 0..15 {
        assert_eq!(g.observe_duration(2 * MS), Reaction::None);
    }
    assert_eq!(g.mode(), Mode::Active);
    assert_eq!(g.observe_duration(2 * MS), Reaction::DisableTap);
    assert_eq!(g.mode(), Mode::Bypassed(BypassReason::SlowCallbacks));
    // 素通しになった後は何もしない（二重に無効化しない）
    assert_eq!(g.observe_duration(5 * MS), Reaction::None);
}

#[test]
fn tap_disabled_by_os_is_reenabled_until_it_repeats() {
    let mut g = guard(); // 10 秒の窓に 3 回で素通し
    assert_eq!(g.observe_tap_disabled(TapDisableCause::Timeout, SEC), Reaction::EnableTap);
    assert_eq!(g.observe_tap_disabled(TapDisableCause::UserInput, 5 * SEC), Reaction::EnableTap);
    // 窓（10 秒）から外れた最初の 1 回は数えない
    assert_eq!(g.observe_tap_disabled(TapDisableCause::Timeout, 12 * SEC), Reaction::EnableTap);
    assert_eq!(g.observe_tap_disabled(TapDisableCause::Timeout, 13 * SEC), Reaction::DisableTap);
    assert_eq!(g.mode(), Mode::Bypassed(BypassReason::TapDisabled));
}

#[test]
fn slowly_spread_tap_disables_never_trip_the_limit() {
    let mut g = guard();
    for n in 0..20 {
        assert_eq!(
            g.observe_tap_disabled(TapDisableCause::Timeout, n * 11 * SEC),
            Reaction::EnableTap
        );
    }
    assert_eq!(g.mode(), Mode::Active);
}

#[test]
fn emergency_always_bypasses_and_resume_is_explicit() {
    let mut g = guard();
    assert_eq!(g.emergency(), Reaction::DisableTap);
    assert_eq!(g.mode(), Mode::Bypassed(BypassReason::Emergency));
    // 素通し中の遅れ・無効化の通知では自動で復帰しない
    assert_eq!(g.observe_duration(9 * MS), Reaction::None);
    assert_eq!(g.observe_tap_disabled(TapDisableCause::Timeout, SEC), Reaction::None);
    assert_eq!(g.mode(), Mode::Bypassed(BypassReason::Emergency));
    assert_eq!(g.resume(), Reaction::EnableTap);
    assert_eq!(g.mode(), Mode::Active);
    // 再開で数え直す: 直前の連続の遅れを持ち越さない
    for _ in 0..15 {
        g.observe_duration(2 * MS);
    }
    assert_eq!(g.mode(), Mode::Active);
}

#[test]
fn emergency_works_even_while_paused() {
    let mut g = guard();
    assert_eq!(g.pause(), Reaction::DisableTap);
    assert_eq!(g.mode(), Mode::Paused);
    assert_eq!(g.pause(), Reaction::None);
    assert_eq!(g.emergency(), Reaction::DisableTap);
    assert_eq!(g.mode(), Mode::Bypassed(BypassReason::Emergency));
    // 素通し中の「一時停止」は状態を変えない
    assert_eq!(g.pause(), Reaction::None);
    assert_eq!(g.mode(), Mode::Bypassed(BypassReason::Emergency));
    assert_eq!(g.resume(), Reaction::EnableTap);
    assert_eq!(g.resume(), Reaction::None);
}

#[test]
fn mode_codes_round_trip() {
    for mode in [
        Mode::Active,
        Mode::Paused,
        Mode::Bypassed(BypassReason::Emergency),
        Mode::Bypassed(BypassReason::SlowCallbacks),
        Mode::Bypassed(BypassReason::TapDisabled),
    ] {
        assert_eq!(Mode::from_code(mode.code()), mode);
    }
}

#[derive(Default)]
struct Recorder(Vec<HeldInput>);
impl Releaser for Recorder {
    fn release(&mut self, input: HeldInput) {
        self.0.push(input);
    }
}

#[test]
fn held_inputs_are_all_released_in_reverse_order() {
    let a = HeldInput::Key("a".parse().expect("キー"));
    let shift = HeldInput::Key("left-shift".parse().expect("キー"));
    let button = HeldInput::Button(4);
    let mut held = HeldSet::default();
    held.press(shift);
    held.press(a);
    held.press(a); // 二重の押下は 1 つ
    held.press(button);
    assert_eq!(held.len(), 3);
    assert!(held.release(a), "離した側で台帳から消える");
    assert!(!held.release(a), "既に離したものは偽");
    let mut recorder = Recorder::default();
    assert_eq!(held.release_all(&mut recorder), 2);
    assert_eq!(recorder.0, vec![button, shift], "押した順の逆");
    assert!(held.is_empty());
    assert_eq!(held.release_all(&mut recorder), 0, "二度目は何もしない");
}

#[test]
fn own_events_are_recognised_by_marker() {
    assert!(is_own_event(OWN_EVENT_MARKER));
    assert!(!is_own_event(0));
    assert_eq!(OWN_EVENT_MARKER.to_be_bytes(), *b"terahid\0");
}

#[test]
fn latency_summary_uses_percentiles_of_the_samples() {
    let mut samples: Vec<u32> = (1..=100).rev().map(|n| n * 1_000).collect();
    let s = summarize_latency(&mut samples, 100, 100_000, 3);
    assert_eq!((s.count, s.p50_ns, s.p99_ns, s.max_ns, s.over_budget), (100, 51_000, 99_000, 100_000, 3));
    assert_eq!(summarize_latency(&mut [], 0, 0, 0), Default::default());
    let json = s.to_json().finish();
    assert_eq!(
        json,
        r#"{"count":100,"p50_ns":51000,"p99_ns":99000,"max_ns":100000,"over_budget":3}"#
    );
}

#[test]
fn permissions_advice_names_the_missing_ones() {
    let state = |input_monitoring, accessibility| PermissionState { input_monitoring, accessibility };
    assert_eq!(state(true, true).advice(), PermissionAdvice::Granted);
    assert_eq!(state(false, true).advice(), PermissionAdvice::NeedInputMonitoring);
    assert_eq!(state(true, false).advice(), PermissionAdvice::NeedAccessibility);
    assert_eq!(state(false, false).advice(), PermissionAdvice::NeedBoth);
    assert!(state(true, true).can_run_active_tap());
    assert!(!state(true, false).can_run_active_tap());
}

#[test]
fn hid_open_failures_are_told_apart() {
    assert_eq!(classify_hid_open(0), None);
    assert_eq!(classify_hid_open(0xe000_02c5), Some(HidOpenFailure::ExclusivelyHeld));
    assert_eq!(classify_hid_open(0xe000_02e2), Some(HidOpenFailure::PermissionDenied));
    assert_eq!(classify_hid_open(0xe000_02c1), Some(HidOpenFailure::PermissionDenied));
    assert_eq!(classify_hid_open(0xe000_0001), Some(HidOpenFailure::Other(0xe000_0001)));
}

#[test]
fn failed_reload_keeps_the_last_valid_configuration() {
    let mut holder = ConfigHolder::new(Config::default());
    let good = "[safety]\nslow_streak = 7\n";
    assert_eq!(holder.reload(good), ReloadOutcome::Applied);
    assert_eq!(holder.current().safety.slow_streak, 7);
    let outcome = holder.reload("[safety]\nslow_streak = 0\n");
    let ReloadOutcome::Kept(reason) = outcome else {
        panic!("不正な設定は拒否される");
    };
    assert!(reason.contains("slow_streak"), "理由に項目名が出る: {reason}");
    assert_eq!(holder.current().safety.slow_streak, 7, "前回の正常値のまま");
    assert!(holder.last_error().is_some());
    assert_eq!(holder.reload("not toml ["), ReloadOutcome::Kept(holder.last_error().unwrap_or_default().to_string()));
    assert_eq!(holder.reload(good), ReloadOutcome::Applied);
    assert!(holder.last_error().is_none(), "成功すると理由を消す");
    holder.note_error("cannot read the file");
    assert_eq!(holder.last_error(), Some("cannot read the file"));
    assert_eq!(holder.current().safety.slow_streak, 7);
}

#[test]
fn json_object_escapes_and_nests() {
    let json = JsonObject::new()
        .text("name", "a\"b\\c\nd")
        .boolean("ok", true)
        .num("n", 3)
        .float("secs", 1.5)
        .object("inner", JsonObject::new().num("x", 1))
        .raw_array("list", r#"{"id":1},{"id":2}"#)
        .raw_array("empty", "")
        .finish();
    assert_eq!(
        json,
        r#"{"name":"a\"b\\c\nd","ok":true,"n":3,"secs":1.500,"inner":{"x":1},"list":[{"id":1},{"id":2}],"empty":[]}"#
    );
}

#[test]
fn chord_serializes_with_names() {
    let text = SafetyConfig::default().emergency_stop;
    let toml = Config::default().to_toml().expect("書き出せる");
    assert!(toml.contains("escape"), "{toml}");
    assert_eq!(text, Chord { key: Key::ESCAPE, modifiers: text.modifiers.clone() });
}
