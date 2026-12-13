use std::{fmt::Write, hint::black_box, time::Instant};
use terahid_core::{Config, Context, Decision, Engine, Event, Origin, Phase, Trigger};

/// cargo test --release -p terahid-core --test performance -- --ignored --nocapture
#[test]
#[ignore = "実行時間の計測。性能や負荷の異なる環境の通常テストから除外する"]
fn rule_evaluation_latency() {
    const WARMUP: usize = 10_000;
    const SAMPLES: usize = 200_000;
    let mut text = String::from(
        "[app_groups]\nbrowsers=['org.example.FakeBrowser*']\n[actions.noop]\nkind='pass-through'\n[rules.browser]\ngroup='browsers'\ntrigger={kind='button',button=9}\naction='launcher'\n[rules.fallback]\ntrigger={kind='button',button=9}\naction='noop'\n",
    );
    for n in 0..80 {
        writeln!(text, "[rules.exact-{n}]\napp='org.example.Fake{n}'\ntrigger={{kind='button',button=9}}\naction='launcher'").expect("架空の設定");
    }
    for (n, usage) in (0x04..=0x34).filter(|&usage| usage != 0x2c).enumerate() {
        writeln!(
            text,
            "[rules.other-{n}]\ntrigger={{kind='key',key='hid:{:02x}'}}\naction='launcher'",
            usage
        )
        .expect("架空の設定");
    }
    let cfg = Config::parse(&text).expect("架空の設定");
    let engine = Engine::compile(&cfg).expect("規則の索引");
    let trigger = Trigger::Button { button: 9 };
    let cases = [
        "org.example.Fake30",
        "org.example.FakeBrowserDev",
        "org.example.Miss",
    ]
    .map(|app| Event {
        trigger: &trigger,
        context: Context {
            app: Some(app),
            ..Context::default()
        },
        phase: Phase::Press,
        origin: Origin::Physical,
    });
    for n in 0..WARMUP {
        black_box(engine.evaluate(black_box(&cases[n % cases.len()])));
    }
    let mut durations = Vec::with_capacity(SAMPLES);
    let mut applied = 0;
    for n in 0..SAMPLES {
        let event = &cases[n % cases.len()];
        let start = Instant::now();
        let decision = black_box(engine.evaluate(black_box(event)));
        durations.push(start.elapsed().as_nanos());
        applied += usize::from(matches!(decision, Decision::Apply(_)));
    }
    assert_eq!(applied, SAMPLES - SAMPLES / 3);
    durations.sort_unstable();
    let p50 = durations[SAMPLES / 2 - 1];
    let p99 = durations[SAMPLES * 99 / 100 - 1];
    let max = durations[SAMPLES - 1];
    println!(
        "rules={} samples={SAMPLES} p50={p50}ns p99={p99}ns max={max}ns",
        cfg.rules.len()
    );
    assert!(p99 <= 1_000_000, "p99 exceeded 1 ms: {p99} ns");
}
