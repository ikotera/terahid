//! 入力専用のスレッド: 能動の CGEventTap と IOHIDManager（機器ごと・専有なし）を 1 つの実行ループに載せる。
use crate::ffi::{self, P};
use crate::shared::{Event, Shared};
use crate::{hid, permissions};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::thread::JoinHandle;
use terahid_core::PermissionState;

/// 能動タップで受けるイベント: マウスのボタン・移動・ドラッグ・スクロール・キー・修飾キーの変化。
fn event_mask() -> u64 {
    [1u32, 2, 3, 4, 5, 6, 7, 10, 11, 12, 22, 25, 26, 27]
        .iter()
        .fold(0u64, |mask, t| mask | (1u64 << t))
}

#[derive(Clone, Copy, Debug)]
pub struct StartOptions {
    /// IOHIDManager の観測も行う（機器ごとに専有なしで開く）。
    pub observe_hid: bool,
}

#[derive(Debug)]
pub enum StartError {
    /// 許可が足りないのでタップを作っていない（ダイアログは出さない）。
    PermissionMissing(PermissionState),
    /// `CGEventTapCreate` が失敗した。
    TapCreateFailed,
    ThreadFailed,
}

pub struct InputHandle {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl InputHandle {
    /// タップを外して実行ループを止め、入力スレッドの終わりを短く待つ。
    pub fn stop(&mut self) {
        self.shared.disable_tap_now();
        self.shared.stop_input_loop();
        if let Some(thread) = self.thread.take() {
            // 最大 1 秒。入力スレッドが固まっていても終了を止めない（タップは既に外した）
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
            while !thread.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

extern "C" fn tap_callback(_proxy: P, event_type: u32, event: P, user: P) -> P {
    // SAFETY: 時刻の取得だけ。
    let started = unsafe { ffi::mach_absolute_time() };
    // SAFETY: user は `start_input` が `Arc::into_raw` で渡した Shared。プロセスの終わりまで解放しない。
    let shared = unsafe { &*(user as *const Shared) };
    shared.on_tap_event(event_type, event, started);
    event // S2 は常にそのまま通す（書き換え・破棄・合成はしない）
}

/// 許可を確かめ、入力スレッドを起動する。許可が無ければタップを作らない。
pub fn start_input(shared: &Arc<Shared>, options: StartOptions) -> Result<InputHandle, StartError> {
    let state = permissions::state();
    if !state.can_run_active_tap() {
        return Err(StartError::PermissionMissing(state));
    }
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), StartError>>();
    let thread_shared = Arc::clone(shared);
    let thread = std::thread::Builder::new()
        .name("terahid-input".into())
        .spawn(move || run_input(thread_shared, options, tx))
        .map_err(|_| StartError::ThreadFailed)?;
    match rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => {
            shared.notify(Event::InputStarted);
            Ok(InputHandle { shared: Arc::clone(shared), thread: Some(thread) })
        }
        Ok(Err(error)) => Err(error),
        Err(_) => Err(StartError::ThreadFailed),
    }
}

fn run_input(shared: Arc<Shared>, options: StartOptions, ready: std::sync::mpsc::Sender<Result<(), StartError>>) {
    let user = Arc::into_raw(Arc::clone(&shared)) as P; // 解放しない（コールバックが生きている間は有効に保つ）
    // SAFETY: 公開 API の呼び出し。戻りの null を確かめる。作った CFMachPort・RunLoopSource は
    // 実行ループが終わるまで保持する。
    unsafe {
        let tap = ffi::CGEventTapCreate(
            1, // kCGSessionEventTap
            0, // kCGHeadInsertEventTap
            0, // kCGEventTapOptionDefault（能動）
            event_mask(),
            tap_callback,
            user,
        );
        if tap.is_null() {
            let _ = ready.send(Err(StartError::TapCreateFailed));
            return;
        }
        let run_loop = ffi::CFRunLoopGetCurrent();
        shared.run_loop.store(run_loop, Relaxed);
        let source = ffi::CFMachPortCreateRunLoopSource(std::ptr::null_mut(), tap, 0);
        ffi::CFRunLoopAddSource(run_loop, source, ffi::kCFRunLoopCommonModes);
        shared.set_tap(tap);
        let observer = options.observe_hid.then(|| hid::open_observers(&shared, user, run_loop));
        ffi::CGEventTapEnable(tap, true);
        let _ = ready.send(Ok(()));
        ffi::CFRunLoopRun();
        // 実行ループが止まった: タップを外し、機器を閉じる
        ffi::CGEventTapEnable(tap, false);
        if let Some(observer) = observer {
            observer.close();
        }
    }
}
