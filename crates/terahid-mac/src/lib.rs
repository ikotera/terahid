//! terahid の macOS 固有部分（OS の入力・許可・ホットキー）。
//!
//! S2 の範囲: 能動の CGEventTap（素通し。規則は評価して結果を記録するだけ）、機器ごとに専有なしで開く
//! IOHIDManager の観測、`RegisterEventHotKey`、許可の判定、緊急停止と自動的な素通し。
//! 純粋な判断（状態機械・解放の台帳・統計・設定）は `terahid-core` にあり、ここは OS の呼び出しと
//! 薄い配線だけを持つ。イベントの書き換え・破棄・合成は S2 では行わない。
//! macOS 以外では空のクレート。
#![cfg(target_os = "macos")]
#![allow(unsafe_code)] // CoreGraphics・IOKit・Carbon・mach の C API を直接呼ぶため（理由はモジュールごとに記す）

mod ffi;
mod hid;
mod hotkey;
mod input;
mod shared;

pub mod decode;
pub mod keymap;
pub mod permissions;

pub use hotkey::{HotkeyError, HotkeyRegistration, register_hotkey};
pub use input::{InputHandle, StartError, StartOptions, start_input};
pub use shared::{Event, Shared, now_ns};
