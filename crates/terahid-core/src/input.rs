use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{fmt, str::FromStr};

/// USB Human Interface Device のキーボード／キーパッド用途（文字ではなく物理位置）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(u16);

impl Key {
    pub const SPACE: Self = Self(0x2c);
    pub const ESCAPE: Self = Self(0x29);
    pub const VENDOR_FN: Self = Self(0x100);

    /// 標準キーボード用途。ベンダー固有の fn は `VENDOR_FN` で表す。
    pub fn from_keyboard_usage(usage: u16) -> Option<Self> {
        matches!(usage, 0x04..=0xa4 | 0xb0..=0xdd | 0xe0..=0xe7).then_some(Self(usage))
    }

    pub fn keyboard_usage(self) -> Option<u16> {
        (self != Self::VENDOR_FN).then_some(self.0)
    }
}

impl FromStr for Key {
    type Err = String;
    fn from_str(name: &str) -> Result<Self, String> {
        let unknown = || format!("unknown physical key {name:?}");
        let usage = match name {
            "space" => return Ok(Self::SPACE),
            "fn" => return Ok(Self::VENDOR_FN),
            "enter" => 0x28,
            "escape" => 0x29,
            "backspace" => 0x2a,
            "tab" => 0x2b,
            "hyphen" => 0x2d,
            "open-bracket" => 0x2f,
            "close-bracket" => 0x30,
            "backslash" => 0x31,
            "semicolon" => 0x33,
            "grave" => 0x35,
            "caps-lock" => 0x39,
            "print-screen" => 0x46,
            "page-up" => 0x4b,
            "delete" => 0x4c,
            "page-down" => 0x4e,
            "right" => 0x4f,
            "left" => 0x50,
            "down" => 0x51,
            "up" => 0x52,
            "katakana" => 0x88,
            "convert" => 0x8a,
            "non-convert" => 0x8b,
            "eisuu" => 0x91,
            "kana" => 0x90,
            "left-control" => 0xe0,
            "left-shift" => 0xe1,
            "left-alt" => 0xe2,
            "left-cmd" => 0xe3,
            "right-control" => 0xe4,
            "right-shift" => 0xe5,
            "right-alt" => 0xe6,
            "right-cmd" => 0xe7,
            _ => match name.as_bytes() {
                [b'a'..=b'z'] => u16::from(name.as_bytes()[0] - b'a') + 0x04,
                [b'1'..=b'9'] => u16::from(name.as_bytes()[0] - b'1') + 0x1e,
                b"0" => 0x27,
                _ => {
                    if let Some(hex) = name.strip_prefix("hid:") {
                        if hex.len() != 2 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return Err(unknown());
                        }
                        u16::from_str_radix(hex, 16).map_err(|_| unknown())?
                    } else if let Some(number) = name.strip_prefix('f') {
                        let n = number.parse::<u16>().map_err(|_| unknown())?;
                        if n.to_string() != number {
                            return Err(unknown());
                        }
                        match n {
                            1..=12 => n + 0x39,
                            13..=24 => n + 0x5b,
                            _ => return Err(unknown()),
                        }
                    } else {
                        return Err(unknown());
                    }
                }
            },
        };
        Self::from_keyboard_usage(usage).ok_or_else(unknown)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::SPACE => f.write_str("space"),
            Self::ESCAPE => f.write_str("escape"),
            Self::VENDOR_FN => f.write_str("fn"),
            Self(0x3a..=0x45) => write!(f, "f{}", self.0 - 0x39),
            Self(0x68..=0x73) => write!(f, "f{}", self.0 - 0x5b),
            _ => write!(f, "hid:{:02x}", self.0),
        }
    }
}
impl Serialize for Key {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Modifier {
    Cmd,
    Shift,
    Ctrl,
    Alt,
    Fn,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers(u8);
impl Modifiers {
    pub fn new(modifiers: &[Modifier]) -> Self {
        Self(modifiers.iter().fold(0, |bits, m| bits | Self::from(*m).0))
    }
    pub fn contains(self, modifier: Modifier) -> bool {
        self.0 & Self::from(modifier).0 != 0
    }
    pub(crate) fn len(self) -> usize {
        self.0.count_ones() as usize
    }
}
impl From<Modifier> for Modifiers {
    fn from(modifier: Modifier) -> Self {
        Self(1 << modifier as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyboardLayout {
    Ansi,
    Iso,
    Jis,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollAxis {
    Vertical,
    Horizontal,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Trigger {
    Key { key: Key },
    Hotkey { key: Key },
    Button { button: u8 },
    Gesture { button: u8, gesture: String },
    Scroll { direction: WheelDirection },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WheelDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    #[default]
    Press,
    Release,
    Repeat,
}

/// `Emitted` は再注入・変換済みの出力。規則で再評価しない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    #[default]
    Physical,
    Emitted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context<'a> {
    pub app: Option<&'a str>,
    pub device: Option<Device<'a>>,
    pub layout: Option<KeyboardLayout>,
    pub modifiers: Modifiers,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device<'a> {
    pub vendor: u16,
    pub product: u16,
    pub name: Option<&'a str>,
    pub serial: Option<&'a str>,
}
#[derive(Clone, Copy, Debug)]
pub struct Event<'a> {
    pub trigger: &'a Trigger,
    pub context: Context<'a>,
    pub phase: Phase,
    pub origin: Origin,
}
