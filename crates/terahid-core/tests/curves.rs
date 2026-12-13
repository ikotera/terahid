use terahid_core::{
    Acceleration, Config, Modifier, Modifiers, Point, ScrollInput, ScrollSettings, ScrollSource,
    ScrollState,
};

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-10, "{a} != {b}");
}
fn wheel(delta: Point, elapsed_ms: f64) -> ScrollInput {
    ScrollInput {
        delta,
        elapsed_ms,
        source: ScrollSource::Wheel,
        multiplier: 1.0,
        modifiers: Modifiers::default(),
    }
}

#[test]
fn two_equal_frames_release_same_distance_as_one_long_frame() {
    let settings = ScrollSettings {
        smooth: true,
        half_life_ms: 20.0,
        ..ScrollSettings::default()
    };
    let first = settings.frame(ScrollState::default(), wheel(Point::new(0.0, 8.0), 20.0));
    let second = settings.frame(first.state, wheel(Point::new(0.0, 0.0), 20.0));
    let long = settings.frame(ScrollState::default(), wheel(Point::new(0.0, 8.0), 40.0));
    near(first.delta.y, 4.0);
    near(second.delta.y, 2.0);
    near(long.delta.y, first.delta.y + second.delta.y);
}

#[test]
fn scroll_axis_swap_inversion_and_multipliers_apply_once() {
    let settings = ScrollSettings {
        invert_vertical: true,
        invert_horizontal: true,
        shift_horizontal: true,
        cmd_multiplier: 2.0,
        speed_x: 2.0,
        speed_y: 3.0,
        ..ScrollSettings::default()
    };
    let mut input = wheel(Point::new(0.0, 2.0), 10.0);
    input.multiplier = 0.5;
    let normal = settings.frame(ScrollState::default(), input);
    assert_eq!(normal.delta, Point::new(0.0, -3.0));
    input.modifiers = Modifiers::new(&[Modifier::Shift, Modifier::Cmd]);
    assert_eq!(
        settings.frame(ScrollState::default(), input).delta,
        Point::new(-4.0, 0.0)
    );
}

#[test]
fn app_patch_inherits_global_and_disabled_patch_does_not_apply() {
    let config = Config::parse(
        r#"
        [scroll.base]
        smooth = true
        invert_vertical = true
        speed_x = 2.0
        [scroll.apps."org.example.Reader"]
        invert_vertical = false
        [scroll.apps."org.example.Other"]
        enabled = false
        speed_x = 4.0
    "#,
    )
    .expect("アプリ別差分");
    let reader = config.scroll.for_app(Some("org.example.Reader"));
    assert!(reader.smooth && !reader.invert_vertical);
    near(reader.speed_x, 2.0);
    assert_eq!(
        config.scroll.for_app(Some("org.example.Other")),
        config.scroll.base
    );
}

#[test]
fn cursor_curve_scales_both_axes_and_saturates() {
    let curve = Acceleration {
        boost: 2.0,
        knee: 100.0,
    };
    near(curve.gain(0.0), 1.0);
    near(curve.gain(100.0), 2.0);
    assert!(curve.gain(1e9) < 3.0);
    let mut cursor = Config::default().cursor;
    cursor.acceleration = curve;
    let delta = cursor.frame(Point::new(0.6, 0.8), 10.0, 0.5);
    near(delta.x, 0.6);
    near(delta.y, 0.8);
    assert_eq!(
        cursor.frame(Point::new(f64::NAN, 1.0), 10.0, 1.0),
        Point::new(0.0, 0.0)
    );
}

#[test]
fn invalid_curve_parameters_are_rejected_with_the_setting_path() {
    for (text, name) in [
        (
            "[scroll.base]\nhalf_life_ms=0.0",
            "scroll.base.half_life_ms",
        ),
        (
            "[scroll.apps.'org.example.A']\nspeed_y=nan",
            "scroll.apps.org.example.A.speed_y",
        ),
        (
            "[cursor.acceleration]\nknee=0.0",
            "cursor.acceleration.knee",
        ),
    ] {
        let error = Config::parse(text).expect_err("不正な曲線").to_string();
        assert!(error.contains(name), "{error}");
    }
}

#[test]
fn reversing_a_scroll_brakes_the_old_impulse_and_pan_can_bypass_inertia() {
    let settings = ScrollSettings {
        smooth: true,
        half_life_ms: 10.0,
        reversal_brake: 1.0,
        ..ScrollSettings::default()
    };
    let a = settings.frame(ScrollState::default(), wheel(Point::new(0.0, 16.0), 10.0));
    let b = settings.frame(a.state, wheel(Point::new(0.0, -4.0), 10.0));
    near(b.delta.y, -2.0);
    let mut input = wheel(Point::new(1.0, 1.0), 10.0);
    input.source = ScrollSource::Pan;
    let c = settings.frame(ScrollState::default(), input);
    assert_eq!(c.delta, input.delta);
    assert_eq!(c.state, ScrollState::default());
}
