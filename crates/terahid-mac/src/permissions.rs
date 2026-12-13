//! 許可の判定と案内（R-058）。**調べるだけの関数はダイアログを出さない**。`request` だけが macOS の
//! 許可のダイアログを出すので、利用者が明示した時（`--request-permissions`）にだけ 1 回呼ぶ。
use crate::ffi;
use std::ptr::null_mut;
use terahid_core::PermissionState;

/// 入力監視（`CGPreflightListenEventAccess`）とアクセシビリティ（`AXIsProcessTrusted`）。ダイアログなし。
pub fn state() -> PermissionState {
    // SAFETY: 引数の無い問い合わせの関数。副作用なし。
    unsafe {
        PermissionState {
            input_monitoring: ffi::CGPreflightListenEventAccess(),
            accessibility: ffi::AXIsProcessTrusted(),
        }
    }
}

/// `IOHIDCheckAccess(kIOHIDRequestTypeListenEvent)`: 0 許可 1 拒否 2 未決定。ダイアログなし。
pub fn hid_listen_access() -> u32 {
    // SAFETY: 問い合わせだけ。
    unsafe { ffi::IOHIDCheckAccess(1) }
}

/// 足りない許可について macOS のダイアログを出す（許可のリストにこのアプリが載る）。
/// 利用者が明示した時だけ呼ぶこと。呼んでも許可は次の起動から有効になる。
pub fn request(state: PermissionState) {
    // SAFETY: CoreGraphics・ApplicationServices の公開関数。辞書は作って直後に解放する。
    unsafe {
        if !state.input_monitoring {
            ffi::CGRequestListenEventAccess();
        }
        if !state.accessibility {
            let keys = [ffi::kAXTrustedCheckOptionPrompt];
            let values = [ffi::kCFBooleanTrue];
            let options = ffi::CFDictionaryCreate(
                null_mut(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &raw const ffi::kCFTypeDictionaryKeyCallBacks,
                &raw const ffi::kCFTypeDictionaryValueCallBacks,
            );
            ffi::AXIsProcessTrustedWithOptions(options);
            if !options.is_null() {
                ffi::CFRelease(options);
            }
        }
    }
}

/// システム設定の該当ペインを開く URL（プライバシーとセキュリティ）。
pub const INPUT_MONITORING_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";
pub const ACCESSIBILITY_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
