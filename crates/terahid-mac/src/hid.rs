//! IOHIDManager による観測。**専有しない**（open のオプションは 0）。機器ごとに開く（全機器の一括の
//! open は他のアプリの専有で失敗するため。docs/steps/S0.md §4）。数えるのは種別（usage page）ごとの件数と、
//! カーネルの時刻からコールバックまでの遅れだけ。どのキーが押されたかは読まない。
use crate::ffi::{self, P};
use crate::permissions;
use crate::shared::{Shared, ticks_to_ns};
use std::sync::atomic::Ordering::Relaxed;
use terahid_core::{HidOpenFailure, classify_hid_open};

pub(crate) struct Observer {
    devices: Vec<P>,
}

extern "C" fn hid_callback(context: P, _result: i32, _sender: P, value: P) {
    // SAFETY: 時刻の取得だけ。
    let now = unsafe { ffi::mach_absolute_time() };
    // SAFETY: context は `open_observers` に渡した Shared（解放しない）。value は OS が有効にして渡す。
    let (shared, kernel_ts) = unsafe { (&*(context as *const Shared), ffi::IOHIDValueGetTimeStamp(value)) };
    shared.counters.hid_callbacks.fetch_add(1, Relaxed);
    let micros = ticks_to_ns(now.saturating_sub(kernel_ts)) / 1_000;
    shared.record_hid_latency(micros);
}

/// 入力スレッドの実行ループに、開けた機器を載せる。許可が無ければ開かない（ダイアログは出さない）。
///
/// # Safety
/// `user` は `Arc::into_raw` で作った Shared へのポインタ、`run_loop` は呼び出したスレッドの実行ループ。
pub(crate) unsafe fn open_observers(shared: &Shared, user: P, run_loop: P) -> Observer {
    let mut observer = Observer { devices: Vec::new() };
    if permissions::hid_listen_access() != 0 {
        shared.counters.hid_skipped_no_permission.fetch_add(1, Relaxed);
        return observer;
    }
    // SAFETY: IOKit・CoreFoundation の公開関数。戻りの null を確かめ、集合は使い終わったら解放する。
    unsafe {
        let manager = ffi::IOHIDManagerCreate(std::ptr::null_mut(), 0);
        if manager.is_null() {
            return observer;
        }
        ffi::IOHIDManagerSetDeviceMatching(manager, std::ptr::null_mut()); // すべての HID 機器
        ffi::IOHIDManagerScheduleWithRunLoop(manager, run_loop, ffi::kCFRunLoopDefaultMode);
        ffi::CFRunLoopRunInMode(ffi::kCFRunLoopDefaultMode, 0.5, false); // 機器の列挙を待つ
        // 全機器の一括 open（専有はしない: options = 0）。他のアプリの専有で失敗するのは想定内（S0 の実測）。
        // 失敗しても機器ごとの open で観測を続けるので、戻り値は記録するだけ。
        let manager_code = ffi::IOHIDManagerOpen(manager, 0) as u32;
        shared.counters.hid_manager_open_code.store(u64::from(manager_code), Relaxed);
        let set = ffi::IOHIDManagerCopyDevices(manager);
        if set.is_null() {
            return observer;
        }
        let count = ffi::CFSetGetCount(set).max(0) as usize;
        let mut devices: Vec<P> = vec![std::ptr::null_mut(); count];
        if count > 0 {
            ffi::CFSetGetValues(set, devices.as_mut_ptr());
        }
        for device in devices {
            let code = ffi::IOHIDDeviceOpen(device, 0) as u32; // 0 = 専有しない
            match classify_hid_open(code) {
                None => {
                    shared.counters.hid_opened.fetch_add(1, Relaxed);
                    ffi::IOHIDDeviceRegisterInputValueCallback(device, hid_callback, user);
                    ffi::IOHIDDeviceScheduleWithRunLoop(device, run_loop, ffi::kCFRunLoopDefaultMode);
                    observer.devices.push(device);
                }
                Some(HidOpenFailure::ExclusivelyHeld) => {
                    shared.counters.hid_failed_exclusive.fetch_add(1, Relaxed);
                }
                Some(HidOpenFailure::PermissionDenied) => {
                    shared.counters.hid_failed_permission.fetch_add(1, Relaxed);
                }
                Some(HidOpenFailure::Other(_)) => {
                    shared.counters.hid_failed_other.fetch_add(1, Relaxed);
                }
            }
        }
        // set は機器の参照を保持しているので、機器を閉じるまで解放しない（プロセスの間保持する）
    }
    observer
}

impl Observer {
    pub(crate) fn close(self) {
        for device in self.devices {
            // SAFETY: open に成功した機器。専有していないので閉じるだけ。
            unsafe { ffi::IOHIDDeviceClose(device, 0) };
        }
    }
}
