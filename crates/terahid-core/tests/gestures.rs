use terahid_core::{Config, Direction, Engine, GestureThresholds, Point};

const DATA: &str = r#"
[gestures.thresholds]
step = 4.0
min_length = 12.0
[gestures.shapes.corner]
directions = ["right", "down"]
[gestures.shapes.diagonal]
directions = ["up-right"]
"#;

#[test]
fn samples_match_direction_sequence_from_screen_coordinates() {
    let points = [
        Point::new(0.0, 0.0),
        Point::new(1.0, -1.0),
        Point::new(5.0, 0.0),
        Point::new(14.0, 0.0),
        Point::new(14.0, 12.0),
    ];
    let cfg = Config::parse(DATA).expect("図形を定義できる");
    let engine = Engine::compile(&cfg).expect("有効な定義");
    assert_eq!(
        cfg.gestures.thresholds.directions(&points),
        Some(vec![Direction::Right, Direction::Down])
    );
    assert_eq!(engine.recognize_gesture(&points), Some("corner"));
    assert_eq!(
        engine.recognize_gesture(&[Point::new(0.0, 0.0), Point::new(12.0, -12.0)]),
        Some("diagonal")
    );
}

#[test]
fn short_noisy_wrong_direction_and_invalid_points_do_not_match() {
    let cfg = Config::parse(DATA).expect("図形を定義できる");
    let engine = Engine::compile(&cfg).expect("有効な定義");
    for points in [
        &[Point::new(0.0, 0.0), Point::new(6.0, 0.0)][..],
        &[
            Point::new(0.0, 0.0),
            Point::new(0.0, 12.0),
            Point::new(12.0, 12.0),
        ],
        &[
            Point::new(0.0, 0.0),
            Point::new(12.0, -12.0),
            Point::new(f64::NAN, 0.0),
        ],
    ] {
        assert_eq!(engine.recognize_gesture(points), None);
    }
    let tight = GestureThresholds {
        step: 4.0,
        min_length: 4.0,
    };
    assert_eq!(
        tight.directions(&[Point::new(0.0, 0.0), Point::new(6.0, 0.0)]),
        Some(vec![Direction::Right])
    );
}

#[test]
fn rejects_ambiguous_shapes_and_dangling_trigger() {
    let duplicate = format!("{DATA}\n[gestures.shapes.again]\ndirections=['right', 'down']");
    assert!(
        Config::parse(&duplicate)
            .expect_err("同一形状を拒否")
            .to_string()
            .contains("same directions")
    );
    let missing =
        "[rules.draw]\ntrigger={kind='gesture',button=7,gesture='unknown'}\naction='launcher'";
    assert!(
        Config::parse(missing)
            .expect_err("図形の定義が必要")
            .to_string()
            .contains("unknown gesture")
    );
}
