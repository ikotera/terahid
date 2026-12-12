//! S0 の試作: 入力のフックの候補を、自然に来たイベントのコールバックの処理時間で測る。
//!
//! 使い方（すべて最大 30 秒で自動終了。イベントの書き換え・破棄・合成はしない）:
//!   spike-input perms                 許可の状態（ダイアログを出さずに調べる）
//!   spike-input hotkey-check          cmd+space のホットキーを登録できるか（登録してすぐ解除）
//!   spike-input tap-listen [秒]       CGEventTap（listen-only）
//!   spike-input tap-active [秒]       CGEventTap（能動。イベントをそのまま通すだけ）
//!   spike-input hid [秒]              IOHIDManager（専有なしの受信）
//! 許可が無いときは、許可を求めるダイアログを出さずに「許可待ち」と出して終わる。
//! キーの内容（どのキーか）は読まない・出さない。種別ごとの件数と処理時間だけを出す。
#![allow(unsafe_code)] // CoreGraphics・IOKit・Carbon の C API を直接呼ぶため

use std::ffi::{CString, c_void};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

type P = *mut c_void;

#[repr(C)]
struct TimebaseInfo {
    numer: u32,
    denom: u32,
}

unsafe extern "C" {
    fn mach_absolute_time() -> u64;
    fn mach_timebase_info(info: *mut TimebaseInfo) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: extern "C" fn(P, u32, P, P) -> P,
        user_info: P,
    ) -> P;
    fn CGEventTapEnable(tap: P, enable: bool);
    fn CGPreflightListenEventAccess() -> bool;
    fn CGPreflightPostEventAccess() -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFMachPortCreateRunLoopSource(alloc: P, port: P, order: isize) -> P;
    fn CFRunLoopGetCurrent() -> P;
    fn CFRunLoopAddSource(rl: P, source: P, mode: P);
    fn CFRunLoopRunInMode(mode: P, seconds: f64, return_after_source_handled: bool) -> i32;
    fn CFSetGetCount(set: P) -> isize;
    fn CFSetGetValues(set: P, values: *mut P);
    static kCFRunLoopCommonModes: P;
    static kCFRunLoopDefaultMode: P;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDManagerCreate(alloc: P, options: u32) -> P;
    fn IOHIDManagerSetDeviceMatching(manager: P, matching: P);
    fn IOHIDManagerRegisterInputValueCallback(manager: P, callback: extern "C" fn(P, i32, P, P), context: P);
    fn IOHIDManagerScheduleWithRunLoop(manager: P, run_loop: P, mode: P);
    fn IOHIDManagerOpen(manager: P, options: u32) -> i32;
    fn IOHIDManagerClose(manager: P, options: u32) -> i32;
    fn IOHIDManagerCopyDevices(manager: P) -> P;
    fn IOHIDDeviceOpen(device: P, options: u32) -> i32;
    fn IOHIDDeviceClose(device: P, options: u32) -> i32;
    fn IOHIDDeviceRegisterInputValueCallback(device: P, callback: extern "C" fn(P, i32, P, P), context: P);
    fn IOHIDDeviceScheduleWithRunLoop(device: P, run_loop: P, mode: P);
    fn IOHIDValueGetTimeStamp(value: P) -> u64;
    fn IOHIDValueGetElement(value: P) -> P;
    fn IOHIDElementGetUsagePage(element: P) -> u32;
    fn IOHIDCheckAccess(request_type: u32) -> u32;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetEventDispatcherTarget() -> P;
    fn RegisterEventHotKey(key_code: u32, modifiers: u32, id: HotKeyId, target: P, options: u32, out: *mut P) -> i32;
    fn UnregisterEventHotKey(hotkey: P) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

const N: usize = 1 << 16;
static SAMPLES: [AtomicU32; N] = [const { AtomicU32::new(0) }; N]; // 処理時間（ナノ秒）
static COUNT: AtomicUsize = AtomicUsize::new(0);
static LATENCY: [AtomicU32; N] = [const { AtomicU32::new(0) }; N]; // HID のカーネルの時刻→コールバック（マイクロ秒）
static LAT_COUNT: AtomicUsize = AtomicUsize::new(0);
static DISABLED: AtomicU64 = AtomicU64::new(0);
// 種別ごとの件数: 0 キー 1 マウスのボタン 2 移動・ドラッグ 3 スクロール 4 その他
static KINDS: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static TAP: AtomicUsize = AtomicUsize::new(0);
static NUMER: AtomicU32 = AtomicU32::new(1);
static DENOM: AtomicU32 = AtomicU32::new(1);

fn ticks_to_ns(t: u64) -> u64 {
    t * NUMER.load(Relaxed) as u64 / DENOM.load(Relaxed) as u64
}

fn record(start: u64) {
    let ns = ticks_to_ns(unsafe { mach_absolute_time() } - start);
    let i = COUNT.fetch_add(1, Relaxed);
    if i < N {
        SAMPLES[i].store(ns.min(u32::MAX as u64) as u32, Relaxed);
    }
}

extern "C" fn tap_callback(_proxy: P, ty: u32, event: P, _user: P) -> P {
    let start = unsafe { mach_absolute_time() };
    match ty {
        0xFFFF_FFFE | 0xFFFF_FFFF => {
            DISABLED.fetch_add(1, Relaxed);
            let tap = TAP.load(Relaxed) as P;
            if !tap.is_null() {
                unsafe { CGEventTapEnable(tap, true) };
            }
        }
        10..=12 => {
            KINDS[0].fetch_add(1, Relaxed);
            record(start);
        }
        1 | 2 | 3 | 4 | 25 | 26 => {
            KINDS[1].fetch_add(1, Relaxed);
            record(start);
        }
        5 | 6 | 7 | 27 => {
            KINDS[2].fetch_add(1, Relaxed);
            record(start);
        }
        22 => {
            KINDS[3].fetch_add(1, Relaxed);
            record(start);
        }
        _ => {
            KINDS[4].fetch_add(1, Relaxed);
            record(start);
        }
    }
    event // そのまま通す（書き換え・破棄はしない）
}

extern "C" fn hid_callback(_ctx: P, _result: i32, _sender: P, value: P) {
    let start = unsafe { mach_absolute_time() };
    let kernel_ts = unsafe { IOHIDValueGetTimeStamp(value) };
    let page = unsafe { IOHIDElementGetUsagePage(IOHIDValueGetElement(value)) };
    match page {
        0x07 => KINDS[0].fetch_add(1, Relaxed),
        0x09 => KINDS[1].fetch_add(1, Relaxed),
        0x01 => KINDS[2].fetch_add(1, Relaxed),
        _ => KINDS[4].fetch_add(1, Relaxed),
    };
    let lat_us = ticks_to_ns(start.saturating_sub(kernel_ts)) / 1000;
    let j = LAT_COUNT.fetch_add(1, Relaxed);
    if j < N {
        LATENCY[j].store(lat_us.min(u32::MAX as u64) as u32, Relaxed);
    }
    record(start);
}

fn pct(v: &[u32], p: f64) -> u32 {
    if v.is_empty() {
        return 0;
    }
    v[(((v.len() - 1) as f64) * p).round() as usize]
}

fn report(mode: &str, secs: f64, extra: &str) {
    let n = COUNT.load(Relaxed).min(N);
    let mut v: Vec<u32> = (0..n).map(|i| SAMPLES[i].load(Relaxed)).collect();
    v.sort_unstable();
    let ln = LAT_COUNT.load(Relaxed).min(N);
    let mut l: Vec<u32> = (0..ln).map(|i| LATENCY[i].load(Relaxed)).collect();
    l.sort_unstable();
    println!(
        "{{\"mode\":\"{mode}\",\"secs\":{secs:.1},\"callbacks\":{},\"cb_ns_p50\":{},\"cb_ns_p99\":{},\"cb_ns_max\":{},\"kind_key\":{},\"kind_button\":{},\"kind_move\":{},\"kind_scroll\":{},\"kind_other\":{},\"tap_disabled\":{},\"hid_latency_us_p50\":{},\"hid_latency_us_p99\":{}{extra}}}",
        COUNT.load(Relaxed),
        pct(&v, 0.5),
        pct(&v, 0.99),
        v.last().copied().unwrap_or(0),
        KINDS[0].load(Relaxed),
        KINDS[1].load(Relaxed),
        KINDS[2].load(Relaxed),
        KINDS[3].load(Relaxed),
        KINDS[4].load(Relaxed),
        DISABLED.load(Relaxed),
        pct(&l, 0.5),
        pct(&l, 0.99),
    );
}

fn run_loop(secs: f64) {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    while Instant::now() < end {
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.5, false) };
    }
}

fn perms() {
    let hid = unsafe { IOHIDCheckAccess(1) }; // 0 許可済み 1 拒否 2 未決定（ダイアログは出ない）
    println!(
        "{{\"mode\":\"perms\",\"ax_trusted\":{},\"listen_event_access\":{},\"post_event_access\":{},\"iohid_listen_access\":{hid}}}",
        unsafe { AXIsProcessTrusted() },
        unsafe { CGPreflightListenEventAccess() },
        unsafe { CGPreflightPostEventAccess() },
    );
}

fn tap(active: bool, secs: f64) {
    let name = if active { "tap-active" } else { "tap-listen" };
    let ok = if active {
        unsafe { AXIsProcessTrusted() && CGPreflightListenEventAccess() }
    } else {
        unsafe { CGPreflightListenEventAccess() }
    };
    if !ok {
        println!("{{\"mode\":\"{name}\",\"status\":\"permission_pending\",\"note\":\"許可が無いのでタップを作らない（ダイアログは出さない）\"}}");
        return;
    }
    // キー・ボタン・移動・ドラッグ・スクロール・修飾キー変化
    let mut mask: u64 = 0;
    for t in [1u32, 2, 3, 4, 5, 6, 7, 10, 11, 12, 22, 25, 26, 27] {
        mask |= 1 << t;
    }
    let options = if active { 0 } else { 1 };
    let t = unsafe { CGEventTapCreate(1, 0, options, mask, tap_callback, std::ptr::null_mut()) };
    if t.is_null() {
        println!("{{\"mode\":\"{name}\",\"status\":\"create_failed\"}}");
        return;
    }
    TAP.store(t as usize, Relaxed);
    unsafe {
        let src = CFMachPortCreateRunLoopSource(std::ptr::null_mut(), t, 0);
        CFRunLoopAddSource(CFRunLoopGetCurrent(), src, kCFRunLoopCommonModes);
        CGEventTapEnable(t, true);
    }
    run_loop(secs);
    unsafe { CGEventTapEnable(t, false) };
    report(name, secs, ",\"status\":\"ok\"");
}

fn hid(secs: f64) {
    let acc = unsafe { IOHIDCheckAccess(1) };
    if acc != 0 {
        println!("{{\"mode\":\"hid\",\"status\":\"permission_pending\",\"iohid_listen_access\":{acc},\"note\":\"入力監視の許可が無いので開かない（ダイアログは出さない）\"}}");
        return;
    }
    unsafe {
        let m = IOHIDManagerCreate(std::ptr::null_mut(), 0);
        IOHIDManagerSetDeviceMatching(m, std::ptr::null_mut()); // すべての HID 機器
        IOHIDManagerScheduleWithRunLoop(m, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
        // 機器の列挙の完了を待つ
        CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.5, false);
        // 全機器を一括で開く方式（IOHIDManagerOpen）。専有している他のアプリがあると失敗する（Layer Viewer の知見）
        let r = IOHIDManagerOpen(m, 0);
        let manager_open = format!("0x{:08x}", r as u32);
        if r == 0 {
            IOHIDManagerRegisterInputValueCallback(m, hid_callback, std::ptr::null_mut());
            let set = IOHIDManagerCopyDevices(m);
            let devices = if set.is_null() { 0 } else { CFSetGetCount(set) };
            run_loop(secs);
            IOHIDManagerClose(m, 0);
            report("hid", secs, &format!(",\"status\":\"ok\",\"strategy\":\"manager_open\",\"devices\":{devices}"));
            return;
        }
        // 機器ごとに開く方式（専有されていない機器だけが開ける）。専有（seize）はしない: options = 0
        let set = IOHIDManagerCopyDevices(m);
        let n = if set.is_null() { 0 } else { CFSetGetCount(set) } as usize;
        let mut devs: Vec<P> = vec![std::ptr::null_mut(); n];
        if n > 0 {
            CFSetGetValues(set, devs.as_mut_ptr());
        }
        let (mut opened, mut failed_exclusive, mut failed_other) = (0, 0, 0);
        let mut opened_devs = Vec::new();
        for d in devs {
            match IOHIDDeviceOpen(d, 0) as u32 {
                0 => {
                    opened += 1;
                    IOHIDDeviceRegisterInputValueCallback(d, hid_callback, std::ptr::null_mut());
                    IOHIDDeviceScheduleWithRunLoop(d, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
                    opened_devs.push(d);
                }
                0xe00002c5 => failed_exclusive += 1,
                _ => failed_other += 1,
            }
        }
        run_loop(secs);
        for d in opened_devs {
            IOHIDDeviceClose(d, 0);
        }
        report(
            "hid",
            secs,
            &format!(
                ",\"status\":\"ok\",\"strategy\":\"per_device_open\",\"manager_open\":\"{manager_open}\",\"devices\":{n},\"opened\":{opened},\"failed_exclusive_access\":{failed_exclusive},\"failed_other\":{failed_other}"
            ),
        );
    }
}

fn hotkey_check() {
    // cmd+space（キー 49・cmdKey=256）を登録できるかだけ確かめ、すぐ解除する（常駐させない）
    let mut href: P = std::ptr::null_mut();
    let id = HotKeyId { signature: u32::from_be_bytes(*b"thid"), id: 1 };
    let status = unsafe { RegisterEventHotKey(49, 256, id, GetEventDispatcherTarget(), 0, &mut href) };
    let unregistered = if status == 0 { unsafe { UnregisterEventHotKey(href) } } else { -1 };
    // -9878 (eventHotKeyExistsErr) は他のアプリが同じ組み合わせを握っている
    println!("{{\"mode\":\"hotkey-check\",\"register_status\":{status},\"unregister_status\":{unregistered}}}");
}

fn main() {
    let mut info = TimebaseInfo { numer: 1, denom: 1 };
    unsafe { mach_timebase_info(&mut info) };
    NUMER.store(info.numer, Relaxed);
    DENOM.store(info.denom, Relaxed);
    let args: Vec<String> = std::env::args().collect();
    let secs = args.get(2).and_then(|s| s.parse::<f64>().ok()).unwrap_or(30.0).clamp(1.0, 30.0);
    let _ = CString::new("");
    match args.get(1).map(String::as_str) {
        Some("perms") => perms(),
        Some("hotkey-check") => hotkey_check(),
        Some("tap-listen") => tap(false, secs),
        Some("tap-active") => tap(true, secs),
        Some("hid") => hid(secs),
        _ => eprintln!("使い方: spike-input perms|hotkey-check|tap-listen [秒]|tap-active [秒]|hid [秒]（最大 30 秒）"),
    }
}
