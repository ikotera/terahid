//! 起動・終了・シグナル・統計の書き出し。ここで安全策の「終了しても何も残さない」を担う。
//! 終了の経路（メニューの Quit・SIGTERM/SIGINT/SIGHUP・自動終了）は、すべて `finalize` に集まる。
#![allow(unsafe_code)] // シグナルの待ち受け（libc）と getrusage を呼ぶため

use crate::args::{self, Args};
use crate::{logging, ui};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use terahid_core::{
    BypassReason, Config, ConfigHolder, JsonObject, Mode, ReloadOutcome, Trigger, version_label,
};
use terahid_mac::{
    Event, HotkeyRegistration, InputHandle, Shared, StartError, StartOptions, permissions, register_hotkey,
    start_input,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputStatus {
    /// `--no-input`
    Off,
    Running,
    PermissionMissing,
    Failed(String),
}

pub struct Ctx {
    pub shared: Arc<Shared>,
    pub args: Args,
    pub log_dir: PathBuf,
    pub input: Mutex<InputStatus>,
    pub holder: Mutex<ConfigHolder>,
    pub config_path: Option<PathBuf>,
    pub config_source: Mutex<String>,
    pub handle: Mutex<Option<InputHandle>>,
    pub hotkeys: Mutex<Vec<HotkeyRegistration>>,
    pub hotkey_status: Mutex<Vec<String>>,
    pub started: Instant,
    pub started_unix_ms: u128,
    pub finalizing: AtomicBool,
}

pub static CTX: OnceLock<Ctx> = OnceLock::new();

pub fn main() {
    // 最初に: シグナルを入力スレッド以外で受けるため、この後に作る全スレッドでブロックしておく
    let signals = block_signals();
    let args = match args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("terahid: {message}");
            std::process::exit(2);
        }
    };
    if args.help {
        print!("{}", args::HELP);
        return;
    }
    if args.version {
        println!("terahid {}", version_label());
        return;
    }
    if args.request_permissions {
        // 利用者が明示した時だけ、macOS の許可のダイアログを出す（1 回）。許可は次の起動から有効
        permissions::request(permissions::state());
    }

    let (config, source, config_path) = load_config(&args);
    let shared = Shared::new(&config.safety);
    if let Err(error) = shared.set_config(config.clone()) {
        eprintln!("terahid: configuration error: {error}");
        std::process::exit(1);
    }
    shared.set_inject_delay_us(args.inject_delay_us);
    let log_dir = args.log_dir.clone().unwrap_or_else(logging::default_dir);

    let ctx = Ctx {
        shared: Arc::clone(&shared),
        log_dir: log_dir.clone(),
        input: Mutex::new(if args.no_input { InputStatus::Off } else { InputStatus::Failed("not started".into()) }),
        holder: Mutex::new(ConfigHolder::new(config)),
        config_path,
        config_source: Mutex::new(source),
        handle: Mutex::new(None),
        hotkeys: Mutex::new(Vec::new()),
        hotkey_status: Mutex::new(Vec::new()),
        started: Instant::now(),
        started_unix_ms: logging::unix_ms(),
        finalizing: AtomicBool::new(false),
        args,
    };
    let _ = CTX.set(ctx);
    let ctx = CTX.get().expect("直前に設定した");

    spawn_event_logger(&shared, &log_dir);
    spawn_signal_thread(signals);
    if let Some(secs) = ctx.args.auto_exit_secs {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(secs));
            finalize("auto-exit");
        });
    }
    logging::append_event(&log_dir, &format!("start {} no_input={}", version_label(), ctx.args.no_input));

    if !ctx.args.no_input {
        start_input_hooks(ctx);
    }
    ui::run(ctx); // 戻らない（app.run）
}

fn load_config(args: &Args) -> (Config, String, Option<PathBuf>) {
    let default_path = std::env::var_os("HOME").map(|home| {
        PathBuf::from(home).join(terahid_core::CONFIG_DIRECTORY).join(terahid_core::CONFIG_FILE)
    });
    let path = args.config.clone().or_else(|| default_path.filter(|p| p.exists()));
    let Some(path) = path else {
        return (Config::default(), "built-in defaults".into(), None);
    };
    match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| Config::parse(&text).map_err(|e| e.to_string())) {
        Ok(config) => (config, "file".into(), Some(path)),
        Err(error) => {
            eprintln!("terahid: using built-in defaults because the configuration is invalid: {error}");
            (Config::default(), format!("built-in defaults (invalid file: {error})"), Some(path))
        }
    }
}

fn start_input_hooks(ctx: &'static Ctx) {
    let options = StartOptions { observe_hid: !ctx.args.no_hid };
    let status = match start_input(&ctx.shared, options) {
        Ok(handle) => {
            if let Ok(mut slot) = ctx.handle.lock() {
                *slot = Some(handle);
            }
            InputStatus::Running
        }
        Err(StartError::PermissionMissing(_)) => InputStatus::PermissionMissing,
        Err(error) => InputStatus::Failed(format!("{error:?}")),
    };
    if let Ok(mut slot) = ctx.input.lock() {
        *slot = status;
    }
    if ctx.args.hotkeys {
        register_hotkeys(ctx);
    }
}

/// 設定の `hotkey` 規則を `RegisterEventHotKey` に登録する（`--hotkeys` の時だけ。許可は不要）。
fn register_hotkeys(ctx: &'static Ctx) {
    let Ok(holder) = ctx.holder.lock() else { return };
    let mut statuses = Vec::new();
    let mut registrations = Vec::new();
    let mut id = 0;
    for rule in holder.current().rules.values().filter(|r| r.enabled) {
        let Trigger::Hotkey { key } = rule.trigger else { continue };
        id += 1;
        let modifiers = rule.modifiers.clone().unwrap_or_default();
        match register_hotkey(&ctx.shared, key, &modifiers, id) {
            Ok(registration) => {
                registrations.push(registration);
                statuses.push(format!("{{\"id\":{id},\"status\":\"registered\"}}"));
            }
            Err(error) => statuses.push(format!("{{\"id\":{id},\"status\":\"failed: {error:?}\"}}")),
        }
    }
    if let Ok(mut slot) = ctx.hotkeys.lock() {
        *slot = registrations;
    }
    if let Ok(mut slot) = ctx.hotkey_status.lock() {
        *slot = statuses;
    }
}

/// 稀な出来事を別スレッドでファイルに書き、メニューバーの表示を更新させる（コールバックの中で I/O しない）。
fn spawn_event_logger(shared: &Arc<Shared>, dir: &std::path::Path) {
    let (tx, rx) = std::sync::mpsc::channel::<Event>();
    shared.set_notifier(move |event| {
        let _ = tx.send(event);
    });
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        while let Ok(event) = rx.recv() {
            logging::append_event(&dir, &format!("{event:?}"));
            dispatch2::DispatchQueue::main().exec_async(ui::refresh);
        }
    });
}

// ---------------------------------------------------------------- シグナル

fn block_signals() -> libc::sigset_t {
    // SAFETY: 空の集合を初期化してからシグナルを足し、このスレッド（と以降に作るスレッド）でブロックする。
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut set, signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    }
}

/// `pkill -x terahid`（SIGTERM）・Ctrl-C・端末の切断で、タップを外して統計を書いて終わる。
fn spawn_signal_thread(set: libc::sigset_t) {
    std::thread::spawn(move || {
        let mut signal = 0;
        // SAFETY: block_signals で作った集合。出力先は有効な整数。
        unsafe { libc::sigwait(&set, &mut signal) };
        finalize("signal");
    });
}

// ---------------------------------------------------------------- 終了

/// 終了の唯一の経路。どのスレッドから呼んでもよい。①タップを今すぐ外す ②押しっぱなしを離す
/// ③入力スレッドを止める ④ホットキーを解除 ⑤統計を書く ⑥終了。固まっても 3 秒で強制終了する
/// （プロセスが無くなればタップも消えるので、入力は必ず戻る）。
pub fn finalize(reason: &str) -> ! {
    let Some(ctx) = CTX.get() else { std::process::exit(0) };
    if ctx.finalizing.swap(true, SeqCst) {
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(3));
        // SAFETY: 終了処理が固まったときの最後の手段。バッファの書き出しを待たずに終わる。
        unsafe { libc::_exit(1) };
    });
    ctx.shared.disable_tap_now();
    if let Ok(mut slot) = ctx.handle.lock()
        && let Some(handle) = slot.as_mut()
    {
        handle.stop();
    }
    if let Ok(mut slot) = ctx.hotkeys.lock() {
        for registration in slot.drain(..) {
            registration.unregister();
        }
    }
    let json = stats_json(ctx, reason);
    let path = logging::write_stats(&ctx.log_dir, &json);
    logging::append_event(&ctx.log_dir, &format!("exit reason={reason}"));
    if let Some(path) = path {
        println!("{{\"ev\":\"exit\",\"reason\":\"{reason}\",\"stats\":\"{}\"}}", path.display());
    }
    std::process::exit(0);
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Active => "active",
        Mode::Paused => "paused",
        Mode::Bypassed(BypassReason::Emergency) => "bypassed:emergency",
        Mode::Bypassed(BypassReason::SlowCallbacks) => "bypassed:slow-callbacks",
        Mode::Bypassed(BypassReason::TapDisabled) => "bypassed:tap-disabled",
    }
}

fn input_name(status: &InputStatus) -> String {
    match status {
        InputStatus::Off => "off".into(),
        InputStatus::Running => "running".into(),
        InputStatus::PermissionMissing => "permission-missing".into(),
        InputStatus::Failed(reason) => format!("failed: {reason}"),
    }
}

pub fn stats_json(ctx: &Ctx, reason: &str) -> String {
    let permission = permissions::state();
    let usage = resource_usage();
    let input = ctx.input.lock().map(|s| input_name(&s)).unwrap_or_default();
    let source = ctx.config_source.lock().map(|s| s.clone()).unwrap_or_default();
    let config_error = ctx.holder.lock().ok().and_then(|h| h.last_error().map(str::to_owned));
    let hotkeys = ctx.hotkey_status.lock().map(|s| s.join(",")).unwrap_or_default();
    let mut config = JsonObject::new().text("source", &source);
    if let Some(error) = config_error {
        config = config.text("last_reload_error", &error);
    }
    JsonObject::new()
        .text("version", &version_label())
        .num("pid", u64::from(std::process::id()))
        .num("started_unix_ms", ctx.started_unix_ms as u64)
        .float("duration_secs", ctx.started.elapsed().as_secs_f64())
        .text("exit_reason", reason)
        .text("final_mode", mode_name(ctx.shared.mode()))
        .text("input", &input)
        .object(
            "args",
            JsonObject::new()
                .boolean("no_input", ctx.args.no_input)
                .boolean("hid", !ctx.args.no_hid)
                .boolean("hotkeys", ctx.args.hotkeys)
                .num("inject_delay_us", u64::from(ctx.args.inject_delay_us))
                .float("auto_exit_secs", ctx.args.auto_exit_secs.unwrap_or(0.0)),
        )
        .object(
            "permissions",
            JsonObject::new()
                .boolean("input_monitoring", permission.input_monitoring)
                .boolean("accessibility", permission.accessibility)
                .num("hid_listen_access", u64::from(permissions::hid_listen_access())),
        )
        .object("config", config)
        .object("callback_ns", ctx.shared.callback_latency().to_json())
        .object("hid_latency_us", ctx.shared.hid_latency_us().to_json())
        .object("counters", ctx.shared.counters_json())
        .raw_array("hotkeys", &hotkeys)
        .object("process", usage)
        .finish()
}

fn resource_usage() -> JsonObject {
    // SAFETY: 出力先は初期化済みの構造体。
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    let secs = |t: libc::timeval| t.tv_sec as f64 + f64::from(t.tv_usec) / 1e6;
    JsonObject::new()
        .num("max_rss_bytes", usage.ru_maxrss.max(0) as u64) // macOS はバイト単位
        .float("cpu_user_secs", secs(usage.ru_utime))
        .float("cpu_system_secs", secs(usage.ru_stime))
}

// ---------------------------------------------------------------- メニューからの操作

pub fn reload_config(ctx: &Ctx) {
    let outcome = match ctx.config_path.as_ref().map(std::fs::read_to_string) {
        None => Ok(Config::default().to_toml().unwrap_or_default()), // ファイル無し: 既定値のまま
        Some(Ok(text)) => Ok(text),
        Some(Err(error)) => Err(error.to_string()),
    };
    let result = match outcome {
        Ok(text) => match ctx.holder.lock() {
            Ok(mut holder) => match holder.reload(&text) {
                ReloadOutcome::Applied => ctx.shared.set_config(holder.current().clone()).map_err(|e| e.to_string()),
                ReloadOutcome::Kept(reason) => Err(reason),
            },
            Err(_) => Err("internal error".into()),
        },
        Err(reason) => {
            if let Ok(mut holder) = ctx.holder.lock() {
                holder.note_error(&reason); // 読めなかった理由も「前回の設定で継続」として残す
            }
            Err(reason)
        }
    };
    match result {
        Ok(()) => logging::append_event(&ctx.log_dir, "config reloaded"),
        Err(reason) => logging::append_event(&ctx.log_dir, &format!("config kept: {reason}")),
    }
}
