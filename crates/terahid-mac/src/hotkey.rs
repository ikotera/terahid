//! Carbon の `RegisterEventHotKey`（許可は不要）。押されたら件数と通知を出すだけ（S2）。
//! イベントはアプリのイベントループ（`NSApplication.run`）が配るので、UI のスレッドで登録する。
use crate::ffi::{self, P};
use crate::keymap::{carbon_modifiers, virtual_from_key};
use crate::shared::{Event, Shared};
use std::sync::Arc;
use std::sync::Once;
use std::sync::atomic::Ordering::Relaxed;
use terahid_core::{Key, Modifier};

const SIGNATURE: u32 = u32::from_be_bytes(*b"thid");
const CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const KIND_HOTKEY_PRESSED: u32 = 5;
const PARAM_DIRECT: u32 = u32::from_be_bytes(*b"----");
const TYPE_HOTKEY_ID: u32 = u32::from_be_bytes(*b"hkid");

#[derive(Debug, PartialEq, Eq)]
pub enum HotkeyError {
    /// この物理キーは登録できない（仮想キーコードに無い）。
    UnsupportedKey,
    /// OS のエラー。`-9878`（eventHotKeyExistsErr）は他のアプリが同じ組み合わせを持っている。
    Os(i32),
}

pub struct HotkeyRegistration {
    reference: P,
}

// SAFETY: 登録の参照は不透明なハンドルで、解除だけに使う。
unsafe impl Send for HotkeyRegistration {}

impl HotkeyRegistration {
    pub fn unregister(self) {
        // SAFETY: RegisterEventHotKey が返した参照。
        unsafe { ffi::UnregisterEventHotKey(self.reference) };
    }
}

extern "C" fn on_hotkey(_next: P, event: P, user: P) -> i32 {
    // SAFETY: user は install 時に渡した Shared（解放しない）。
    let shared = unsafe { &*(user as *const Shared) };
    let mut id = ffi::HotKeyId { signature: 0, id: 0 };
    // SAFETY: id は十分な大きさのバッファ。
    unsafe {
        ffi::GetEventParameter(
            event,
            PARAM_DIRECT,
            TYPE_HOTKEY_ID,
            std::ptr::null_mut(),
            std::mem::size_of::<ffi::HotKeyId>(),
            std::ptr::null_mut(),
            (&raw mut id).cast(),
        );
    }
    shared.counters.hotkey_presses.fetch_add(1, Relaxed);
    shared.notify(Event::Hotkey(id.id));
    0 // noErr: 処理した
}

/// ホットキーを登録する。`id` は通知に出る番号。ハンドラはプロセスで 1 回だけ入れる。
pub fn register_hotkey(
    shared: &Arc<Shared>,
    key: Key,
    modifiers: &[Modifier],
    id: u32,
) -> Result<HotkeyRegistration, HotkeyError> {
    let code = virtual_from_key(key).ok_or(HotkeyError::UnsupportedKey)?;
    static INSTALL: Once = Once::new();
    let mut install_status = 0;
    INSTALL.call_once(|| {
        let spec = ffi::EventTypeSpec { event_class: CLASS_KEYBOARD, event_kind: KIND_HOTKEY_PRESSED };
        let user = Arc::into_raw(Arc::clone(shared)) as P; // 解放しない
        let mut handler: P = std::ptr::null_mut();
        // SAFETY: 公開 API。spec は呼び出しの間有効。
        install_status = unsafe {
            ffi::InstallEventHandler(ffi::GetApplicationEventTarget(), on_hotkey, 1, &spec, user, &mut handler)
        };
    });
    if install_status != 0 {
        return Err(HotkeyError::Os(install_status));
    }
    let mut reference: P = std::ptr::null_mut();
    let hotkey_id = ffi::HotKeyId { signature: SIGNATURE, id };
    // SAFETY: 公開 API。reference は出力先。
    let status = unsafe {
        ffi::RegisterEventHotKey(
            u32::from(code),
            carbon_modifiers(modifiers),
            hotkey_id,
            ffi::GetApplicationEventTarget(),
            0,
            &mut reference,
        )
    };
    if status == 0 {
        Ok(HotkeyRegistration { reference })
    } else {
        Err(HotkeyError::Os(status))
    }
}
