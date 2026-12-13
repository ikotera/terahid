use terahid_core::{
    Action, Config, Context, Decision, Engine, Event, Key, Modifier, Origin, Phase, Trigger,
};

#[test]
fn empty_config_resolves_cmd_space_and_not_plain_space() {
    let config = Config::parse("").expect("空の設定は有効");
    let engine = Engine::compile(&config).expect("既定値は検証済み");
    let trigger = Trigger::Hotkey { key: Key::SPACE };
    let mut event = Event {
        trigger: &trigger,
        context: Context::default(),
        phase: Phase::Press,
        origin: Origin::Physical,
    };
    assert_eq!(engine.evaluate(&event), Decision::PassThrough);
    event.context.modifiers = Modifier::Cmd.into();
    assert_eq!(engine.evaluate(&event), Decision::Apply(&Action::Launcher));
}

#[test]
fn custom_launcher_replaces_default_and_simulated_output_does_not_reenter() {
    let config = Config::parse(
        r#"
        [rules.launcher]
        trigger = { kind = "hotkey", key = "f8" }
        modifiers = ["shift"]
        action = "launcher"
    "#,
    )
    .expect("既定の割り当てを置き換えられる");
    let engine = Engine::compile(&config).expect("設定が有効");
    let trigger = Trigger::Hotkey {
        key: "f8".parse().expect("物理キー"),
    };
    let mut event = Event {
        trigger: &trigger,
        context: Context {
            modifiers: Modifier::Shift.into(),
            ..Context::default()
        },
        phase: Phase::Press,
        origin: Origin::Physical,
    };
    assert_eq!(engine.evaluate(&event), Decision::Apply(&Action::Launcher));
    event.origin = Origin::Emitted;
    assert_eq!(engine.evaluate(&event), Decision::PassThrough);
    event.origin = Origin::Physical;
    event.phase = Phase::Release;
    assert_eq!(engine.evaluate(&event), Decision::PassThrough);
    event.trigger = &Trigger::Hotkey { key: Key::SPACE };
    event.context.modifiers = Modifier::Cmd.into();
    assert_eq!(engine.evaluate(&event), Decision::PassThrough);
}
#[test]
fn app_override_then_group_then_global() {
    let config = Config::parse(
        r#"
        [app_groups]
        browsers = ["org.example.First*", "org.example.Second"]
        [actions.common]
        kind = "browser"
        operation = "close-tabs-right"
        [actions.special]
        kind = "send-key"
        key = "f4"
        [actions.noop]
        kind = "pass-through"
        [rules.fallback]
        trigger = { kind = "button", button = 8 }
        action = "noop"
        [rules.browser]
        trigger = { kind = "button", button = 8 }
        group = "browsers"
        action = "common"
        [rules.exception]
        trigger = { kind = "button", button = 8 }
        app = "org.example.Second"
        action = "special"
    "#,
    )
    .expect("異なる優先順位で上書きできる");
    let engine = Engine::compile(&config).expect("有効");
    let trigger = Trigger::Button { button: 8 };
    for (app, action) in [
        ("org.example.First.Dev", Some("common")),
        ("org.example.Second", Some("special")),
        ("org.example.Other", None),
    ] {
        let event = Event {
            trigger: &trigger,
            context: Context {
                app: Some(app),
                ..Context::default()
            },
            phase: Phase::Press,
            origin: Origin::Physical,
        };
        let expected = action.map_or(Decision::PassThrough, |id| {
            Decision::Apply(&config.actions[id])
        });
        assert_eq!(engine.evaluate(&event), expected);
    }
}

#[test]
fn aliases_and_modifier_order_do_not_hide_duplicate_rules() {
    let error = Config::parse(
        r#"
        [rules.first]
        trigger = { kind = "key", key = "a" }
        modifiers = ["cmd", "alt"]
        action = "launcher"
        [rules.second]
        trigger = { kind = "key", key = "hid:04" }
        modifiers = ["alt", "cmd"]
        action = "launcher"
    "#,
    )
    .expect_err("入力は同じ")
    .to_string();
    assert!(
        error.contains("rules.first") && error.contains("rules.second"),
        "{error}"
    );
}

#[test]
fn raw_default_hotkey_conflict_is_rejected() {
    let error = Config::parse(
        r#"
        [rules.space]
        trigger = { kind = "key", key = "space" }
        action = "launcher"
    "#,
    )
    .expect_err("cmd+space と奪い合う")
    .to_string();
    assert!(
        error.contains("rules.launcher") && error.contains("rules.space"),
        "{error}"
    );
}

#[test]
fn overlapping_groups_and_device_selectors_are_rejected() {
    let error = Config::parse(
        r#"
        [app_groups]
        general = ["org.example.*"]
        narrower = ["org.example.App"]
        [rules.general]
        trigger = { kind = "button", button = 10 }
        group = "general"
        action = "launcher"
        [rules.narrower]
        trigger = { kind = "button", button = 10 }
        group = "narrower"
        action = "launcher"
    "#,
    )
    .expect_err("グループに交差がある")
    .to_string();
    assert!(
        error.contains("rules.general") && error.contains("rules.narrower"),
        "{error}"
    );
    let error = Config::parse(
        r#"
        [devices.a]
        vendor = 10
        product = 20
        [devices.b]
        vendor = 10
        product = 20
        serial = "fake-02"
    "#,
    )
    .expect_err("機器の条件に交差がある")
    .to_string();
    assert!(
        error.contains("devices.a") && error.contains("devices.b"),
        "{error}"
    );
}

#[test]
fn disabled_device_bypasses_even_a_global_rule() {
    let config = Config::parse(
        r#"
        [devices.disabled]
        vendor = 10
        product = 20
        ignore = true
    "#,
    )
    .expect("機器設定は有効");
    let engine = Engine::compile(&config).expect("有効");
    let trigger = Trigger::Hotkey { key: Key::SPACE };
    let event = Event {
        trigger: &trigger,
        phase: Phase::Press,
        origin: Origin::Physical,
        context: Context {
            device: Some(terahid_core::Device {
                vendor: 10,
                product: 20,
                name: None,
                serial: None,
            }),
            modifiers: Modifier::Cmd.into(),
            ..Context::default()
        },
    };
    assert_eq!(engine.evaluate(&event), Decision::PassThrough);
}

#[test]
fn key_swaps_are_terminal_actions_and_layout_is_overridable() {
    let config = Config::parse(
        r#"
        default_layout = "jis"
        [actions.alpha]
        kind = "remap-key"
        key = "b"
        [actions.beta]
        kind = "remap-key"
        key = "a"
        [rules.alpha]
        trigger = { kind = "key", key = "a" }
        layout = "jis"
        action = "alpha"
        [rules.beta]
        trigger = { kind = "key", key = "b" }
        layout = "jis"
        action = "beta"
    "#,
    )
    .expect("交換は再帰ではない");
    let engine = Engine::compile(&config).expect("有効");
    let key = "a".parse().expect("物理キー");
    let mut event = Event {
        trigger: &Trigger::Key { key },
        context: Context::default(),
        phase: Phase::Press,
        origin: Origin::Physical,
    };
    assert_eq!(
        engine.evaluate(&event),
        Decision::Apply(&config.actions["alpha"])
    );
    event.context.layout = Some(terahid_core::KeyboardLayout::Ansi);
    assert_eq!(engine.evaluate(&event), Decision::PassThrough);
}

#[test]
fn unknown_keys_actions_and_fields_are_rejected() {
    for (text, needle) in [
        (
            "[rules.bad]\ntrigger = { kind = 'key', key = 'imaginary' }\naction = 'launcher'",
            "unknown physical key",
        ),
        (
            "[rules.bad]\ntrigger = { kind = 'key', key = 'hid:a5' }\naction = 'launcher'",
            "unknown physical key",
        ),
        (
            "[rules.bad]\ntrigger = { kind = 'key', key = 'a' }\naction = 'missing'",
            "unknown action",
        ),
        (
            "[rules.bad]\ntrigger = { kind = 'key', key = 'a', typo = 1 }\naction = 'launcher'",
            "unknown field",
        ),
        ("schema = 42", "only schema 1"),
    ] {
        let error = Config::parse(text)
            .expect_err("誤った設定を拒否")
            .to_string();
        assert!(error.contains(needle), "{error}");
    }
}

#[test]
fn effective_settings_round_trip() {
    let cfg = Config::parse("").expect("既定値");
    let shown = cfg.to_toml().expect("表示に変換");
    assert_eq!(Config::parse(&shown).expect("表示の再読込"), cfg);
}
#[test]
fn explicit_device_override_can_win_over_app_scope() {
    let config = Config::parse(
        r#"
        [devices.demo]
        vendor = 10
        product = 20
        [actions.reassign]
        kind = "remap-button"
        button = 2
        [rules.app]
        app = "org.example.Viewer"
        trigger = { kind = "button", button = 8 }
        action = "launcher"
        [rules.device]
        priority = 1
        device = "demo"
        trigger = { kind = "button", button = 8 }
        action = "reassign"
    "#,
    )
    .expect("明示的な優先度を指定できる");
    let engine = Engine::compile(&config).expect("有効");
    let trigger = Trigger::Button { button: 8 };
    let event = Event {
        trigger: &trigger,
        context: Context {
            app: Some("org.example.Viewer"),
            device: Some(terahid_core::Device {
                vendor: 10,
                product: 20,
                name: None,
                serial: None,
            }),
            ..Context::default()
        },
        phase: Phase::Press,
        origin: Origin::Physical,
    };
    assert_eq!(
        engine.evaluate(&event),
        Decision::Apply(&config.actions["reassign"])
    );
}
