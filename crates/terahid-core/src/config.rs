use crate::{
    CursorSettings, Device, Engine, GestureConfig, Key, KeyboardLayout, Modifier, Modifiers, Phase,
    SafetyConfig, ScrollConfig, Trigger,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt};

pub const CONFIG_FILE: &str = "config.toml";
pub const CONFIG_DIRECTORY: &str = ".config/terahid";

#[derive(Debug)]
pub enum ConfigError {
    Parse(Box<toml::de::Error>),
    Invalid { field: String, reason: String },
}
impl ConfigError {
    pub(crate) fn invalid(field: impl Into<String>, reason: impl Into<String>) -> Self {
        Self::Invalid {
            field: field.into(),
            reason: reason.into(),
        }
    }
}
impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => error.fmt(f),
            Self::Invalid { field, reason } => write!(f, "{field}: {reason}"),
        }
    }
}
impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub schema: u32,
    pub default_layout: Option<KeyboardLayout>,
    pub actions: BTreeMap<String, Action>,
    pub rules: BTreeMap<String, Rule>,
    pub app_groups: BTreeMap<String, Vec<String>>,
    pub devices: BTreeMap<String, DeviceProfile>,
    pub gestures: GestureConfig,
    pub scroll: ScrollConfig,
    pub cursor: CursorSettings,
    /// 緊急停止・自動的な素通しの設定（S2）。
    pub safety: SafetyConfig,
}

impl Default for Config {
    fn default() -> Self {
        let mut config = Self {
            schema: 1,
            default_layout: None,
            actions: BTreeMap::new(),
            rules: BTreeMap::new(),
            app_groups: BTreeMap::new(),
            devices: BTreeMap::new(),
            gestures: GestureConfig::default(),
            scroll: ScrollConfig::default(),
            cursor: CursorSettings::default(),
            safety: SafetyConfig::default(),
        };
        config.insert_defaults();
        config
    }
}
impl Config {
    fn insert_defaults(&mut self) {
        self.actions
            .entry("launcher".into())
            .or_insert(Action::Launcher);
        self.rules.entry("launcher".into()).or_insert_with(|| Rule {
            trigger: Trigger::Hotkey { key: Key::SPACE },
            action: "launcher".into(),
            modifiers: Some(vec![Modifier::Cmd]),
            app: None,
            group: None,
            device: None,
            layout: None,
            phase: Phase::Press,
            enabled: true,
            priority: 0,
        });
    }

    /// 読み込みと検証。無効な設定を有効な値として返さない。
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut config: Self = toml::from_str(text).map_err(|e| ConfigError::Parse(Box::new(e)))?;
        config.insert_defaults();
        Engine::compile(&config)?;
        Ok(config)
    }

    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub trigger: Trigger,
    pub action: String,
    pub app: Option<String>,
    pub group: Option<String>,
    pub device: Option<String>,
    pub layout: Option<KeyboardLayout>,
    /// 省略は任意、空配列は修飾なし。ホットキーは明示する。
    pub modifiers: Option<Vec<Modifier>>,
    #[serde(default)]
    pub priority: i16,
    #[serde(default)]
    pub phase: Phase,
    #[serde(default = "enabled")]
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    Launcher,
    PassThrough,
    SendKey {
        key: Key,
        #[serde(default)]
        modifiers: Vec<Modifier>,
    },
    RemapKey {
        key: Key,
    },
    RemapButton {
        button: u8,
    },
    HoldModifiers {
        modifiers: Vec<Modifier>,
    },
    Browser {
        operation: BrowserOperation,
    },
    System {
        operation: SystemOperation,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BrowserOperation {
    CloseTabsLeft,
    CloseTabsRight,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SystemOperation {
    ShowApps,
    ShowDesktop,
    MissionControl,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceProfile {
    pub vendor: u16,
    pub product: u16,
    pub name: Option<String>,
    pub serial: Option<String>,
    #[serde(default)]
    pub ignore: bool,
    #[serde(default)]
    pub ignore_vendor_events: bool,
    #[serde(default = "one")]
    pub pointer_multiplier: f64,
    #[serde(default = "one")]
    pub wheel_multiplier: f64,
}
impl DeviceProfile {
    pub(crate) fn matches(&self, device: Device<'_>) -> bool {
        self.vendor == device.vendor
            && self.product == device.product
            && self.name.as_deref().is_none_or(|x| Some(x) == device.name)
            && self
                .serial
                .as_deref()
                .is_none_or(|x| Some(x) == device.serial)
    }
    pub(crate) fn overlaps(&self, other: &Self) -> bool {
        self.vendor == other.vendor
            && self.product == other.product
            && compatible(self.name.as_deref(), other.name.as_deref())
            && compatible(self.serial.as_deref(), other.serial.as_deref())
    }
}

pub(crate) fn compatible<T: PartialEq>(left: Option<T>, right: Option<T>) -> bool {
    match (left, right) {
        (Some(l), Some(r)) => l == r,
        _ => true,
    }
}
pub(crate) fn checked_modifiers(
    field: &str,
    values: &[Modifier],
) -> Result<Modifiers, ConfigError> {
    let modifiers = Modifiers::new(values);
    if modifiers.len() != values.len() {
        return Err(ConfigError::invalid(field, "duplicate modifier"));
    }
    Ok(modifiers)
}
pub(crate) fn enabled() -> bool {
    true
}
pub(crate) fn one() -> f64 {
    1.0
}
pub(crate) fn button_valid(button: u8) -> bool {
    (1..=32).contains(&button)
}
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
pub(crate) fn app_pattern_valid(pattern: &str) -> bool {
    let value = pattern.strip_suffix('*').unwrap_or(pattern);
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}
pub(crate) fn app_matches(pattern: &str, app: &str) -> bool {
    pattern
        .strip_suffix('*')
        .map_or(app == pattern, |prefix| app.starts_with(prefix))
}
pub(crate) fn app_overlap(a: &str, b: &str) -> bool {
    match (a.strip_suffix('*'), b.strip_suffix('*')) {
        (Some(a), Some(b)) => a.starts_with(b) || b.starts_with(a),
        (Some(a), None) => b.starts_with(a),
        (None, Some(b)) => a.starts_with(b),
        (None, None) => a == b,
    }
}
