use crate::{ConfigError, config::valid_id};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

const MAX_POINTS: usize = 4096;
const MAX_DIRECTIONS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}
impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    Right,
    DownRight,
    Down,
    DownLeft,
    Left,
    UpLeft,
    Up,
    UpRight,
}
impl Direction {
    fn from_delta(dx: f64, dy: f64) -> Self {
        const OCTANT: f64 = std::f64::consts::SQRT_2 - 1.0;
        if dy.abs() <= dx.abs() * OCTANT {
            if dx > 0.0 { Self::Right } else { Self::Left }
        } else if dx.abs() <= dy.abs() * OCTANT {
            if dy > 0.0 { Self::Down } else { Self::Up }
        } else {
            match (dx > 0.0, dy > 0.0) {
                (true, true) => Self::DownRight,
                (false, true) => Self::DownLeft,
                (true, false) => Self::UpRight,
                (false, false) => Self::UpLeft,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GestureThresholds {
    pub step: f64,
    pub min_length: f64,
}
impl Default for GestureThresholds {
    fn default() -> Self {
        Self {
            step: 8.0,
            min_length: 28.0,
        }
    }
}
impl GestureThresholds {
    fn valid(self) -> bool {
        (0.01..=10_000.0).contains(&self.step) && (self.step..=100_000.0).contains(&self.min_length)
    }

    /// 画面座標（右・下が正）を 8 方向に量子化し、連続する同方向をまとめる。
    /// 小さい移動は捨て、短すぎる線や非有限の座標は認識しない。
    pub fn directions(self, points: &[Point]) -> Option<Vec<Direction>> {
        if !self.valid() || points.len() > MAX_POINTS {
            return None;
        }
        let (first, rest) = points.split_first()?;
        if !first.x.is_finite() || !first.y.is_finite() {
            return None;
        }
        let mut anchor = *first;
        let mut total = 0.0;
        let mut directions = Vec::new();
        for &p in rest {
            let dx = p.x - anchor.x;
            let dy = p.y - anchor.y;
            let length = dx.hypot(dy);
            // hypot(infinity, NaN) も含め、一筆全体を無効にする。
            if !length.is_finite() {
                return None;
            }
            if length < self.step {
                continue;
            }
            anchor = p;
            total += length;
            if !total.is_finite() {
                return None;
            }
            let direction = Direction::from_delta(dx, dy);
            if directions.last() != Some(&direction) {
                if directions.len() == MAX_DIRECTIONS {
                    return None;
                }
                directions.push(direction);
            }
        }
        (total >= self.min_length).then_some(directions)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GestureConfig {
    pub thresholds: GestureThresholds,
    pub shapes: BTreeMap<String, GestureShape>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GestureShape {
    pub directions: Vec<Direction>,
}

pub(crate) struct GestureIndex<'a> {
    thresholds: GestureThresholds,
    shapes: HashMap<&'a [Direction], &'a str>,
}
impl<'a> GestureIndex<'a> {
    pub(crate) fn compile(config: &'a GestureConfig) -> Result<Self, ConfigError> {
        if !config.thresholds.valid() {
            return Err(ConfigError::invalid(
                "gestures.thresholds",
                "step must be in 0.01..=10000 and min_length in step..=100000",
            ));
        }
        let mut shapes = HashMap::new();
        for (id, shape) in &config.shapes {
            let path = &shape.directions;
            let field = format!("gestures.shapes.{id}");
            if !valid_id(id)
                || !(1..=MAX_DIRECTIONS).contains(&path.len())
                || path.windows(2).any(|w| w[0] == w[1])
            {
                return Err(ConfigError::invalid(
                    field,
                    "expected a valid ID and 1..=32 directions without consecutive repeats",
                ));
            }
            if let Some(previous) = shapes.insert(path.as_slice(), id.as_str()) {
                return Err(ConfigError::invalid(
                    field,
                    format!("same directions as gestures.shapes.{previous}"),
                ));
            }
        }
        Ok(Self {
            thresholds: config.thresholds,
            shapes,
        })
    }
    pub(crate) fn recognize(&self, points: &[Point]) -> Option<&'a str> {
        if self.shapes.is_empty() {
            return None;
        }
        let path = self.thresholds.directions(points)?;
        self.shapes.get(path.as_slice()).copied()
    }
}
