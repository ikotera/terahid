//! macOS の仮想キーコード（`kVK_*`、Carbon の Events.h）と HID の Keyboard/Keypad Usage の対応。
//! JIS（英数・かな・¥・_）を含む。ここにないキー（メディアキー等）は `None` で、規則の評価をしない。
//! OS に触れない純粋な表なので、単体テストで往復を確かめる。

use terahid_core::{Key, Modifier, Modifiers};

/// (仮想キーコード, HID usage)
const TABLE: &[(u16, u16)] = &[
    // 英字（ANSI の物理位置。JIS でも位置は同じ）
    (0, 0x04), (11, 0x05), (8, 0x06), (2, 0x07), (14, 0x08), (3, 0x09), (5, 0x0a), (4, 0x0b),
    (34, 0x0c), (38, 0x0d), (40, 0x0e), (37, 0x0f), (46, 0x10), (45, 0x11), (31, 0x12), (35, 0x13),
    (12, 0x14), (15, 0x15), (1, 0x16), (17, 0x17), (32, 0x18), (9, 0x19), (13, 0x1a), (7, 0x1b),
    (16, 0x1c), (6, 0x1d),
    // 数字
    (18, 0x1e), (19, 0x1f), (20, 0x20), (21, 0x21), (23, 0x22), (22, 0x23), (26, 0x24), (28, 0x25),
    (25, 0x26), (29, 0x27),
    // 記号・編集
    (36, 0x28), (53, 0x29), (51, 0x2a), (48, 0x2b), (49, 0x2c), (27, 0x2d), (24, 0x2e), (33, 0x2f),
    (30, 0x30), (42, 0x31), (41, 0x33), (39, 0x34), (50, 0x35), (43, 0x36), (47, 0x37), (44, 0x38),
    (57, 0x39),
    // ファンクション
    (122, 0x3a), (120, 0x3b), (99, 0x3c), (118, 0x3d), (96, 0x3e), (97, 0x3f), (98, 0x40),
    (100, 0x41), (101, 0x42), (109, 0x43), (103, 0x44), (111, 0x45),
    (105, 0x68), (107, 0x69), (113, 0x6a), (106, 0x6b), (64, 0x6c), (79, 0x6d), (80, 0x6e),
    // ナビゲーション
    (114, 0x75), (115, 0x4a), (116, 0x4b), (117, 0x4c), (119, 0x4d), (121, 0x4e), (124, 0x4f),
    (123, 0x50), (125, 0x51), (126, 0x52),
    // テンキー
    (75, 0x54), (67, 0x55), (78, 0x56), (69, 0x57), (76, 0x58), (83, 0x59), (84, 0x5a), (85, 0x5b),
    (86, 0x5c), (87, 0x5d), (88, 0x5e), (89, 0x5f), (91, 0x60), (92, 0x61), (82, 0x62), (65, 0x63),
    (81, 0x67), (95, 0x85),
    // JIS 配列のキー（¥・_・英数・かな）
    (93, 0x89), (94, 0x87), (102, 0x91), (104, 0x90),
    // 修飾キー（左右を区別）
    (59, 0xe0), (56, 0xe1), (58, 0xe2), (55, 0xe3), (62, 0xe4), (60, 0xe5), (61, 0xe6), (54, 0xe7),
];

/// 仮想キーコード → 物理キー。
pub fn key_from_virtual(code: u16) -> Option<Key> {
    TABLE
        .iter()
        .find(|(vk, _)| *vk == code)
        .and_then(|(_, usage)| Key::from_keyboard_usage(*usage))
}

/// 物理キー → 仮想キーコード（ホットキーの登録に使う）。
pub fn virtual_from_key(key: Key) -> Option<u16> {
    let usage = key.keyboard_usage()?;
    TABLE.iter().find(|(_, u)| *u == usage).map(|(vk, _)| *vk)
}

/// `CGEventFlags` のビット。
pub mod flag {
    pub const SHIFT: u64 = 0x0002_0000;
    pub const CONTROL: u64 = 0x0004_0000;
    pub const ALT: u64 = 0x0008_0000;
    pub const COMMAND: u64 = 0x0010_0000;
    pub const FN: u64 = 0x0080_0000;
}

pub fn modifiers_from_flags(flags: u64) -> Modifiers {
    let mut list = [Modifier::Cmd; 5];
    let mut n = 0;
    for (bit, modifier) in [
        (flag::COMMAND, Modifier::Cmd),
        (flag::SHIFT, Modifier::Shift),
        (flag::CONTROL, Modifier::Ctrl),
        (flag::ALT, Modifier::Alt),
        (flag::FN, Modifier::Fn),
    ] {
        if flags & bit != 0 {
            list[n] = modifier;
            n += 1;
        }
    }
    Modifiers::new(&list[..n])
}

/// 修飾キーのキーコードに対応する `CGEventFlags` のビット（flagsChanged で押下か離したかを決める）。
pub fn modifier_flag_for_virtual(code: u16) -> Option<u64> {
    Some(match code {
        54 | 55 => flag::COMMAND,
        56 | 60 => flag::SHIFT,
        58 | 61 => flag::ALT,
        59 | 62 => flag::CONTROL,
        63 => flag::FN,
        _ => return None,
    })
}

/// `Modifiers` → Carbon のホットキーの修飾キー（cmdKey=256, shiftKey=512, optionKey=2048, controlKey=4096）。
pub fn carbon_modifiers(modifiers: &[Modifier]) -> u32 {
    modifiers.iter().fold(0, |bits, m| {
        bits | match m {
            Modifier::Cmd => 256,
            Modifier::Shift => 512,
            Modifier::Alt => 2048,
            Modifier::Ctrl => 4096,
            Modifier::Fn => 0,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_has_no_duplicates() {
        for (i, (vk, usage)) in TABLE.iter().enumerate() {
            assert!(!TABLE[..i].iter().any(|(v, _)| v == vk), "仮想キー {vk} が重複");
            assert!(!TABLE[..i].iter().any(|(_, u)| u == usage), "usage {usage:#x} が重複");
            assert!(Key::from_keyboard_usage(*usage).is_some(), "usage {usage:#x} がコアで不正");
        }
    }

    #[test]
    fn round_trips_and_known_keys() {
        for (vk, _) in TABLE {
            let key = key_from_virtual(*vk).expect("表のキー");
            assert_eq!(virtual_from_key(key), Some(*vk));
        }
        assert_eq!(key_from_virtual(53), Some(Key::ESCAPE));
        assert_eq!(key_from_virtual(49), Some(Key::SPACE));
        assert_eq!(key_from_virtual(0), "a".parse().ok());
        assert_eq!(key_from_virtual(102), "eisuu".parse().ok());
        assert_eq!(key_from_virtual(104), "kana".parse().ok());
        assert_eq!(key_from_virtual(105), "f13".parse().ok());
        assert_eq!(key_from_virtual(59), "left-control".parse().ok());
        assert_eq!(key_from_virtual(0x7f), None);
    }

    #[test]
    fn flags_map_to_modifiers() {
        let m = modifiers_from_flags(flag::COMMAND | flag::SHIFT | 0x0001_0000 /* caps lock */);
        assert!(m.contains(Modifier::Cmd) && m.contains(Modifier::Shift));
        assert!(!m.contains(Modifier::Ctrl) && !m.contains(Modifier::Alt));
        assert_eq!(modifier_flag_for_virtual(55), Some(flag::COMMAND));
        assert_eq!(modifier_flag_for_virtual(0), None);
    }

    #[test]
    fn carbon_modifier_bits() {
        assert_eq!(carbon_modifiers(&[Modifier::Cmd]), 256);
        assert_eq!(carbon_modifiers(&[Modifier::Shift, Modifier::Alt]), 512 | 2048);
    }
}
