use crate::{
    ConfigError, Modifier, Modifiers, Point,
    config::{app_pattern_valid, enabled},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Acceleration {
    pub boost: f64,
    pub knee: f64,
}
impl Default for Acceleration {
    fn default() -> Self {
        Self {
            boost: 0.0,
            knee: 100.0,
        }
    }
}
impl Acceleration {
    /// 低速の 1 倍から高速の 1 + boost 倍へ滑らかに近づく。knee で増分が半分になる。
    pub fn gain(self, speed: f64) -> f64 {
        if !speed.is_finite() || speed <= 0.0 || self.validate("acceleration").is_err() {
            return 1.0;
        }
        1.0 + self.boost / (1.0 + self.knee / speed)
    }
    fn validate(self, path: &str) -> Result<(), ConfigError> {
        if !(0.0..=100.0).contains(&self.boost) {
            return Err(out_of_range(path, "boost", "0..=100"));
        }
        if !(0.01..=1_000_000.0).contains(&self.knee) {
            return Err(out_of_range(path, "knee", "0.01..=1000000"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CursorSettings {
    pub acceleration: Acceleration,
    pub multiplier: f64,
    pub drag_threshold: f64,
}
impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            acceleration: Acceleration::default(),
            multiplier: 1.0,
            drag_threshold: 0.0,
        }
    }
}
impl CursorSettings {
    pub(crate) fn validate(self) -> Result<(), ConfigError> {
        self.acceleration.validate("cursor.acceleration")?;
        check_multiplier("cursor", "multiplier", self.multiplier)?;
        if !(0.0..=1000.0).contains(&self.drag_threshold) {
            return Err(out_of_range("cursor", "drag_threshold", "0..=1000"));
        }
        Ok(())
    }

    /// 同じフレーム倍率を両軸に適用して移動方向を保つ。入力速度は座標単位／秒。
    pub fn frame(self, delta: Point, elapsed_ms: f64, device_multiplier: f64) -> Point {
        if !valid_multiplier(device_multiplier) || !elapsed_ms.is_finite() || elapsed_ms <= 0.0 {
            return zero();
        }
        let speed = delta.x.hypot(delta.y) / elapsed_ms * 1000.0;
        let gain = self.multiplier * device_multiplier * self.acceleration.gain(speed);
        finite_point(Point::new(delta.x * gain, delta.y * gain)).unwrap_or_else(zero)
    }

    pub fn drag_started(self, displacement: Point) -> bool {
        let length = displacement.x.hypot(displacement.y);
        length.is_finite() && length > 0.0 && length >= self.drag_threshold
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScrollSettings {
    pub smooth: bool,
    pub half_life_ms: f64,
    pub reversal_brake: f64,
    pub speed_x: f64,
    pub speed_y: f64,
    pub acceleration: Acceleration,
    pub invert_vertical: bool,
    pub invert_horizontal: bool,
    pub shift_horizontal: bool,
    pub cmd_multiplier: f64,
    pub pan_inertia: bool,
}
impl Default for ScrollSettings {
    fn default() -> Self {
        Self {
            smooth: false,
            half_life_ms: 40.0,
            reversal_brake: 0.0,
            speed_x: 1.0,
            speed_y: 1.0,
            acceleration: Acceleration::default(),
            invert_vertical: false,
            invert_horizontal: false,
            shift_horizontal: false,
            cmd_multiplier: 1.0,
            pan_inertia: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollSource {
    Wheel,
    Pan,
}
#[derive(Clone, Copy, Debug)]
pub struct ScrollInput {
    pub delta: Point,
    pub elapsed_ms: f64,
    pub source: ScrollSource,
    pub multiplier: f64,
    pub modifiers: Modifiers,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollState {
    pending: Point,
    source: Option<ScrollSource>,
}
impl Default for ScrollState {
    fn default() -> Self {
        Self {
            pending: zero(),
            source: None,
        }
    }
}
impl ScrollState {
    pub fn is_idle(self) -> bool {
        self.pending == zero()
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollFrame {
    pub delta: Point,
    pub state: ScrollState,
}

impl ScrollSettings {
    fn validate(self, path: &str) -> Result<(), ConfigError> {
        if !(0.01..=10_000.0).contains(&self.half_life_ms) {
            return Err(out_of_range(path, "half_life_ms", "0.01..=10000"));
        }
        if !(0.0..=1.0).contains(&self.reversal_brake) {
            return Err(out_of_range(path, "reversal_brake", "0..=1"));
        }
        for (field, value) in [
            ("speed_x", self.speed_x),
            ("speed_y", self.speed_y),
            ("cmd_multiplier", self.cmd_multiplier),
        ] {
            check_multiplier(path, field, value)?;
        }
        self.acceleration.validate(&format!("{path}.acceleration"))
    }

    /// 入力を変換し、フレームの移動量と次の状態を返す。追加入力のないフレームは delta=0。
    /// `state` は同じ機器・適用設定・入力種別の間だけ引き継ぐ。
    pub fn frame(self, state: ScrollState, input: ScrollInput) -> ScrollFrame {
        let empty = ScrollFrame {
            delta: zero(),
            state: ScrollState::default(),
        };
        if !input.elapsed_ms.is_finite()
            || input.elapsed_ms < 0.0
            || !valid_multiplier(input.multiplier)
        {
            return empty;
        }
        let mut delta = input.delta;
        if self.shift_horizontal && input.modifiers.contains(Modifier::Shift) {
            delta = Point::new(delta.x + delta.y, 0.0);
        }
        let speed = if input.elapsed_ms > 0.0 {
            delta.x.hypot(delta.y) / input.elapsed_ms * 1000.0
        } else {
            0.0
        };
        let gain = self.acceleration.gain(speed)
            * input.multiplier
            * if input.modifiers.contains(Modifier::Cmd) {
                self.cmd_multiplier
            } else {
                1.0
            };
        let signed = |v: f64, inverse: bool| if inverse { -v } else { v };
        let Some(delta) = finite_point(Point::new(
            signed(delta.x * gain * self.speed_x, self.invert_horizontal),
            signed(delta.y * gain * self.speed_y, self.invert_vertical),
        )) else {
            return empty;
        };
        if !self.smooth || (input.source == ScrollSource::Pan && !self.pan_inertia) {
            return ScrollFrame {
                delta,
                state: ScrollState::default(),
            };
        }
        let pending = if state.source == Some(input.source) {
            state.pending
        } else {
            zero()
        };
        let ratio = -(-std::f64::consts::LN_2 * input.elapsed_ms / self.half_life_ms).exp_m1();
        if !ratio.is_finite() || !(0.0..=1.0).contains(&ratio) {
            return empty;
        }
        let step = |old: f64, next: f64| {
            let opposite =
                old != 0.0 && next != 0.0 && old.is_sign_positive() != next.is_sign_positive();
            let total = if opposite {
                old * (1.0 - self.reversal_brake) + next
            } else {
                old + next
            };
            let sent = total * ratio;
            let remaining = total - sent;
            if ratio > 0.0 && remaining.abs() < 1e-6 {
                (total, 0.0)
            } else {
                (sent, remaining)
            }
        };
        let (x, px) = step(pending.x, delta.x);
        let (y, py) = step(pending.y, delta.y);
        match (
            finite_point(Point::new(x, y)),
            finite_point(Point::new(px, py)),
        ) {
            (Some(delta), Some(pending)) => ScrollFrame {
                delta,
                state: ScrollState {
                    pending,
                    source: Some(input.source),
                },
            },
            _ => empty,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScrollConfig {
    pub base: ScrollSettings,
    pub apps: BTreeMap<String, ScrollOverride>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScrollOverride {
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub smooth: Option<bool>,
    pub half_life_ms: Option<f64>,
    pub reversal_brake: Option<f64>,
    pub speed_x: Option<f64>,
    pub speed_y: Option<f64>,
    pub acceleration: Option<AccelerationOverride>,
    pub invert_vertical: Option<bool>,
    pub invert_horizontal: Option<bool>,
    pub shift_horizontal: Option<bool>,
    pub cmd_multiplier: Option<f64>,
    pub pan_inertia: Option<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccelerationOverride {
    pub boost: Option<f64>,
    pub knee: Option<f64>,
}
impl ScrollOverride {
    fn merge(self, base: ScrollSettings) -> ScrollSettings {
        ScrollSettings {
            smooth: self.smooth.unwrap_or(base.smooth),
            half_life_ms: self.half_life_ms.unwrap_or(base.half_life_ms),
            reversal_brake: self.reversal_brake.unwrap_or(base.reversal_brake),
            speed_x: self.speed_x.unwrap_or(base.speed_x),
            speed_y: self.speed_y.unwrap_or(base.speed_y),
            acceleration: self
                .acceleration
                .map_or(base.acceleration, |a| Acceleration {
                    boost: a.boost.unwrap_or(base.acceleration.boost),
                    knee: a.knee.unwrap_or(base.acceleration.knee),
                }),
            invert_vertical: self.invert_vertical.unwrap_or(base.invert_vertical),
            invert_horizontal: self.invert_horizontal.unwrap_or(base.invert_horizontal),
            shift_horizontal: self.shift_horizontal.unwrap_or(base.shift_horizontal),
            cmd_multiplier: self.cmd_multiplier.unwrap_or(base.cmd_multiplier),
            pan_inertia: self.pan_inertia.unwrap_or(base.pan_inertia),
        }
    }
}
impl ScrollConfig {
    pub fn for_app(&self, app: Option<&str>) -> ScrollSettings {
        app.and_then(|id| self.apps.get(id))
            .filter(|patch| patch.enabled)
            .map_or(self.base, |patch| patch.merge(self.base))
    }
    pub(crate) fn validate(&self) -> Result<(), ConfigError> {
        self.base.validate("scroll.base")?;
        for (app, patch) in &self.apps {
            let path = format!("scroll.apps.{app}");
            if !app_pattern_valid(app) || app.ends_with('*') {
                return Err(ConfigError::invalid(path, "expected an exact app ID"));
            }
            patch.merge(self.base).validate(&path)?;
        }
        Ok(())
    }
}

fn finite_point(point: Point) -> Option<Point> {
    (point.x.is_finite() && point.y.is_finite()).then_some(point)
}
const fn zero() -> Point {
    Point::new(0.0, 0.0)
}
fn valid_multiplier(value: f64) -> bool {
    (0.01..=100.0).contains(&value)
}
fn check_multiplier(path: &str, field: &str, value: f64) -> Result<(), ConfigError> {
    if valid_multiplier(value) {
        Ok(())
    } else {
        Err(out_of_range(path, field, "0.01..=100"))
    }
}
fn out_of_range(path: &str, field: &str, range: &str) -> ConfigError {
    ConfigError::invalid(
        format!("{path}.{field}"),
        format!("expected a finite number in {range}"),
    )
}
