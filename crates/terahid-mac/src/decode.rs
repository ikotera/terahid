//! CGEvent の種別・フィールドから、コアの `Trigger` と `Phase` を決める（OS に触れない純粋な部分）。
//! 打った文字・キーの内容は保存しない。ここで作った値は規則の評価に使ってすぐ捨てる。

use crate::keymap::{key_from_virtual, modifier_flag_for_virtual};
use terahid_core::{Phase, Trigger, WheelDirection};

/// `CGEventType`
pub mod ty {
    pub const LEFT_DOWN: u32 = 1;
    pub const LEFT_UP: u32 = 2;
    pub const RIGHT_DOWN: u32 = 3;
    pub const RIGHT_UP: u32 = 4;
    pub const MOUSE_MOVED: u32 = 5;
    pub const LEFT_DRAGGED: u32 = 6;
    pub const RIGHT_DRAGGED: u32 = 7;
    pub const KEY_DOWN: u32 = 10;
    pub const KEY_UP: u32 = 11;
    pub const FLAGS_CHANGED: u32 = 12;
    pub const SCROLL: u32 = 22;
    pub const OTHER_DOWN: u32 = 25;
    pub const OTHER_UP: u32 = 26;
    pub const OTHER_DRAGGED: u32 = 27;
    pub const TAP_DISABLED_TIMEOUT: u32 = 0xFFFF_FFFE;
    pub const TAP_DISABLED_USER_INPUT: u32 = 0xFFFF_FFFF;
}

/// 件数を数える種別。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Key,
    Button,
    Motion,
    Scroll,
    Other,
}

pub fn kind(event_type: u32) -> Kind {
    match event_type {
        ty::KEY_DOWN | ty::KEY_UP | ty::FLAGS_CHANGED => Kind::Key,
        ty::LEFT_DOWN | ty::LEFT_UP | ty::RIGHT_DOWN | ty::RIGHT_UP | ty::OTHER_DOWN | ty::OTHER_UP => {
            Kind::Button
        }
        ty::MOUSE_MOVED | ty::LEFT_DRAGGED | ty::RIGHT_DRAGGED | ty::OTHER_DRAGGED => Kind::Motion,
        ty::SCROLL => Kind::Scroll,
        _ => Kind::Other,
    }
}

/// イベントから取り出した生の値（キーの内容は評価の間だけ持つ）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Raw {
    pub keycode: u16,
    pub autorepeat: bool,
    pub flags: u64,
    /// 0 起点のボタン番号（左 0・右 1・その他 2〜）。
    pub button: i64,
    pub scroll_vertical: i64,
    pub scroll_horizontal: i64,
}

/// 規則の評価に掛ける入力。移動・ドラッグ・対応しないキーは `None`（評価しない）。
pub fn decode(event_type: u32, raw: Raw) -> Option<(Trigger, Phase)> {
    match event_type {
        ty::KEY_DOWN | ty::KEY_UP => {
            let key = key_from_virtual(raw.keycode)?;
            let phase = if event_type == ty::KEY_UP {
                Phase::Release
            } else if raw.autorepeat {
                Phase::Repeat
            } else {
                Phase::Press
            };
            Some((Trigger::Key { key }, phase))
        }
        ty::FLAGS_CHANGED => {
            let key = key_from_virtual(raw.keycode)?;
            let bit = modifier_flag_for_virtual(raw.keycode)?;
            let phase = if raw.flags & bit != 0 { Phase::Press } else { Phase::Release };
            Some((Trigger::Key { key }, phase))
        }
        ty::LEFT_DOWN | ty::RIGHT_DOWN | ty::OTHER_DOWN => Some((button(event_type, raw), Phase::Press)),
        ty::LEFT_UP | ty::RIGHT_UP | ty::OTHER_UP => Some((button(event_type, raw), Phase::Release)),
        ty::SCROLL => {
            let direction = if raw.scroll_vertical > 0 {
                WheelDirection::Up
            } else if raw.scroll_vertical < 0 {
                WheelDirection::Down
            } else if raw.scroll_horizontal > 0 {
                WheelDirection::Left
            } else if raw.scroll_horizontal < 0 {
                WheelDirection::Right
            } else {
                return None;
            };
            Some((Trigger::Scroll { direction }, Phase::Press))
        }
        _ => None,
    }
}

fn button(event_type: u32, raw: Raw) -> Trigger {
    let number = match event_type {
        ty::LEFT_DOWN | ty::LEFT_UP => 0,
        ty::RIGHT_DOWN | ty::RIGHT_UP => 1,
        _ => raw.button.clamp(0, 31),
    };
    // 規則のボタン番号は 1〜32（左が 1）
    Trigger::Button { button: u8::try_from(number + 1).unwrap_or(32) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::flag;
    use terahid_core::Key;

    fn raw() -> Raw {
        Raw::default()
    }

    #[test]
    fn keys_map_with_phase() {
        let a = Raw { keycode: 0, ..raw() };
        let key = Key::from_keyboard_usage(0x04).expect("a");
        assert_eq!(decode(ty::KEY_DOWN, a), Some((Trigger::Key { key }, Phase::Press)));
        assert_eq!(decode(ty::KEY_UP, a), Some((Trigger::Key { key }, Phase::Release)));
        let repeat = Raw { autorepeat: true, ..a };
        assert_eq!(decode(ty::KEY_DOWN, repeat), Some((Trigger::Key { key }, Phase::Repeat)));
        assert_eq!(decode(ty::KEY_DOWN, Raw { keycode: 0x7f, ..raw() }), None);
    }

    #[test]
    fn modifier_changes_use_the_flag_bit() {
        let cmd = Key::from_keyboard_usage(0xe3).expect("left cmd");
        let down = Raw { keycode: 55, flags: flag::COMMAND, ..raw() };
        let up = Raw { keycode: 55, flags: 0, ..raw() };
        assert_eq!(decode(ty::FLAGS_CHANGED, down), Some((Trigger::Key { key: cmd }, Phase::Press)));
        assert_eq!(decode(ty::FLAGS_CHANGED, up), Some((Trigger::Key { key: cmd }, Phase::Release)));
    }

    #[test]
    fn buttons_are_one_based() {
        assert_eq!(decode(ty::LEFT_DOWN, raw()), Some((Trigger::Button { button: 1 }, Phase::Press)));
        assert_eq!(decode(ty::RIGHT_UP, raw()), Some((Trigger::Button { button: 2 }, Phase::Release)));
        let side = Raw { button: 3, ..raw() };
        assert_eq!(decode(ty::OTHER_DOWN, side), Some((Trigger::Button { button: 4 }, Phase::Press)));
    }

    #[test]
    fn scroll_direction_and_ignored_events() {
        let up = Raw { scroll_vertical: 3, ..raw() };
        assert_eq!(
            decode(ty::SCROLL, up),
            Some((Trigger::Scroll { direction: WheelDirection::Up }, Phase::Press))
        );
        let right = Raw { scroll_horizontal: -1, ..raw() };
        assert_eq!(
            decode(ty::SCROLL, right),
            Some((Trigger::Scroll { direction: WheelDirection::Right }, Phase::Press))
        );
        assert_eq!(decode(ty::SCROLL, raw()), None);
        assert_eq!(decode(ty::MOUSE_MOVED, raw()), None);
        assert_eq!(kind(ty::MOUSE_MOVED), Kind::Motion);
        assert_eq!(kind(ty::TAP_DISABLED_TIMEOUT), Kind::Other);
    }
}
