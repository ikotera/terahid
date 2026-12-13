//! タップのコールバック・UI・シグナルのスレッドが共有する状態と、コールバックの本体。
//!
//! 設計: コールバックは**入力専用のスレッド**で動き、UI のスレッドの停滞が入力に響かない（PLAN §1.3 の
//! 「伸びるならフック専用のスレッド」を最初から採用）。コールバックの中ではファイル・ネットワークに触れず、
//! ロックは `Guard` の短い Mutex だけ。稀な出来事（無効化・緊急停止など）は `notify` で外へ知らせる。
//! 打った文字・キーの種類は保存しない。数えるのは種別ごとの件数と処理時間だけ。

use crate::decode::{self, Kind, Raw, ty};
use crate::ffi::{self, P};
use crate::keymap::{key_from_virtual, modifiers_from_flags, virtual_from_key};
use std::sync::atomic::{AtomicPtr, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use terahid_core::{
    Config, ConfigError, Context, Decision, Engine, Event as RuleEvent, Guard, HeldInput, HeldSet,
    JsonObject, LatencySummary, Mode, OWN_EVENT_MARKER, Origin, Reaction, Releaser, SafetyConfig,
    TapDisableCause, Chord, Phase, is_own_event, summarize_latency,
};

const RING: usize = 1 << 16;
/// 合成の遅延を入れる試験（`--inject-delay-us`）の上限。入力を止めすぎないための安全弁。
pub const MAX_INJECT_DELAY_US: u32 = 50_000;

/// 稀な出来事。ログと UI の更新に使う（打った内容を含まない）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    ModeChanged(Mode),
    TapDisabled(TapDisableCause),
    TapReenabled,
    Hotkey(u32),
    InputStarted,
}

#[derive(Default)]
pub(crate) struct Counters {
    pub callbacks: AtomicU64,
    pub key: AtomicU64,
    pub button: AtomicU64,
    pub motion: AtomicU64,
    pub scroll: AtomicU64,
    pub other: AtomicU64,
    pub own_skipped: AtomicU64,
    pub undecoded: AtomicU64,
    pub decision_apply: AtomicU64,
    pub decision_pass: AtomicU64,
    pub disabled_timeout: AtomicU64,
    pub disabled_user: AtomicU64,
    pub over_budget: AtomicU64,
    pub hotkey_presses: AtomicU64,
    pub held_released: AtomicU64,
    pub hid_callbacks: AtomicU64,
    pub hid_opened: AtomicU64,
    pub hid_failed_exclusive: AtomicU64,
    pub hid_failed_permission: AtomicU64,
    pub hid_failed_other: AtomicU64,
    pub hid_skipped_no_permission: AtomicU64,
    /// 全機器の一括 open の戻り値（0 なら成功、0xe00002c5 は他のアプリの専有）
    pub hid_manager_open_code: AtomicU64,
}

pub struct Shared {
    guard: Mutex<Guard>,
    mode: AtomicU8,
    tap: AtomicPtr<std::ffi::c_void>,
    pub(crate) run_loop: AtomicPtr<std::ffi::c_void>,
    emergency: Chord,
    budget_ns: u64,
    engine: AtomicPtr<Engine<'static>>,
    inject_delay_ns: AtomicU64,
    held: Mutex<HeldSet>,
    notify: OnceLock<Box<dyn Fn(Event) + Send + Sync>>,
    pub(crate) counters: Counters,
    samples: Vec<AtomicU32>,
    sample_count: AtomicU64,
    max_ns: AtomicU64,
    hid_samples: Vec<AtomicU32>,
    hid_count: AtomicU64,
    hid_max_us: AtomicU64,
}

fn timebase() -> (u64, u64) {
    static TB: OnceLock<(u64, u64)> = OnceLock::new();
    *TB.get_or_init(|| {
        let mut info = ffi::TimebaseInfo { numer: 1, denom: 1 };
        // SAFETY: 出力先は有効な構造体。
        unsafe { ffi::mach_timebase_info(&mut info) };
        (u64::from(info.numer), u64::from(info.denom.max(1)))
    })
}

pub(crate) fn ticks_to_ns(ticks: u64) -> u64 {
    let (n, d) = timebase();
    ticks.saturating_mul(n) / d
}

/// 単調増加の時刻（ナノ秒）。
pub fn now_ns() -> u64 {
    // SAFETY: 引数なしの時刻の取得。
    ticks_to_ns(unsafe { ffi::mach_absolute_time() })
}

impl Shared {
    pub fn new(safety: &SafetyConfig) -> Arc<Self> {
        let limits = safety.guard_limits();
        let ring = || (0..RING).map(|_| AtomicU32::new(0)).collect::<Vec<_>>();
        Arc::new(Self {
            guard: Mutex::new(Guard::new(limits)),
            mode: AtomicU8::new(Mode::Active.code()),
            tap: AtomicPtr::new(std::ptr::null_mut()),
            run_loop: AtomicPtr::new(std::ptr::null_mut()),
            emergency: safety.emergency_stop.clone(),
            budget_ns: limits.budget_ns,
            engine: AtomicPtr::new(std::ptr::null_mut()),
            inject_delay_ns: AtomicU64::new(0),
            held: Mutex::new(HeldSet::default()),
            notify: OnceLock::new(),
            counters: Counters::default(),
            samples: ring(),
            sample_count: AtomicU64::new(0),
            max_ns: AtomicU64::new(0),
            hid_samples: ring(),
            hid_count: AtomicU64::new(0),
            hid_max_us: AtomicU64::new(0),
        })
    }

    /// 稀な出来事の通知先（一度だけ設定できる）。呼ばれるスレッドは決まっていないので、重い処理や
    /// UI の操作はせず、キューに積むなどして手早く返すこと。
    pub fn set_notifier(&self, notifier: impl Fn(Event) + Send + Sync + 'static) {
        let _ = self.notify.set(Box::new(notifier));
    }

    pub(crate) fn notify(&self, event: Event) {
        if let Some(notifier) = self.notify.get() {
            notifier(event);
        }
    }

    /// 規則の評価に使う設定を差し替える。検証済みの設定は消えずに残る（一回の再読み込みで数 KB）。
    pub fn set_config(&self, config: Config) -> Result<(), ConfigError> {
        let config: &'static Config = Box::leak(Box::new(config));
        let engine = Box::into_raw(Box::new(Engine::compile(config)?));
        // 古いエンジンは解放しない（コールバックが参照中かもしれないため）。
        self.engine.store(engine, std::sync::atomic::Ordering::Release);
        Ok(())
    }

    pub fn set_inject_delay_us(&self, micros: u32) {
        self.inject_delay_ns
            .store(u64::from(micros.min(MAX_INJECT_DELAY_US)) * 1_000, Relaxed);
    }

    pub fn mode(&self) -> Mode {
        Mode::from_code(self.mode.load(Relaxed))
    }

    pub(crate) fn set_tap(&self, tap: P) {
        self.tap.store(tap, Relaxed);
    }

    pub fn tap_installed(&self) -> bool {
        !self.tap.load(Relaxed).is_null()
    }

    fn set_tap_enabled(&self, enabled: bool) {
        let tap = self.tap.load(Relaxed);
        if !tap.is_null() {
            // SAFETY: tap は作成済みの CFMachPort。有効・無効の切り替えはスレッドを問わず呼べる。
            unsafe { ffi::CGEventTapEnable(tap, enabled) };
        }
    }

    /// タップを今すぐ外す（終了・シグナル・ウォッチドッグから、どのスレッドでも呼べる）。
    pub fn disable_tap_now(&self) {
        self.set_tap_enabled(false);
        self.release_held();
    }

    /// 入力スレッドの実行ループを止める。
    pub fn stop_input_loop(&self) {
        let run_loop = self.run_loop.load(Relaxed);
        if !run_loop.is_null() {
            // SAFETY: 入力スレッドが保存した実行ループ。停止の要求は別のスレッドから呼んでよい。
            unsafe { ffi::CFRunLoopStop(run_loop) };
        }
    }

    /// 合成して押している入力をすべて離す。S2 では何も合成しないので通常は 0 件。
    pub fn release_held(&self) -> usize {
        let Ok(mut held) = self.held.lock() else { return 0 };
        let released = held.release_all(&mut CgReleaser);
        self.counters.held_released.fetch_add(released as u64, Relaxed);
        released
    }

    fn react(&self, reaction: Reaction) {
        match reaction {
            Reaction::None => {}
            Reaction::EnableTap => self.set_tap_enabled(true),
            Reaction::DisableTap => {
                self.set_tap_enabled(false);
                self.release_held();
            }
        }
    }

    fn with_guard(&self, f: impl FnOnce(&mut Guard) -> Reaction) {
        let Ok(mut guard) = self.guard.lock() else {
            // ロックが壊れていたら安全側（素通し）に倒す
            self.set_tap_enabled(false);
            return;
        };
        let before = guard.mode();
        let reaction = f(&mut guard);
        let after = guard.mode();
        self.mode.store(after.code(), Relaxed);
        self.react(reaction);
        drop(guard);
        if before != after {
            self.notify(Event::ModeChanged(after));
        }
    }

    /// メニューの Pause・Resume・緊急停止（UI・シグナルのスレッドから）。
    pub fn pause(&self) {
        self.with_guard(Guard::pause);
    }
    pub fn resume(&self) {
        self.with_guard(Guard::resume);
    }
    pub fn emergency_stop(&self) {
        self.with_guard(Guard::emergency);
    }

    // ------------------------------------------------------------ タップのコールバック

    pub(crate) fn on_tap_event(&self, event_type: u32, event: P, started_ticks: u64) {
        match event_type {
            ty::TAP_DISABLED_TIMEOUT | ty::TAP_DISABLED_USER_INPUT => {
                let cause = if event_type == ty::TAP_DISABLED_TIMEOUT {
                    self.counters.disabled_timeout.fetch_add(1, Relaxed);
                    TapDisableCause::Timeout
                } else {
                    self.counters.disabled_user.fetch_add(1, Relaxed);
                    TapDisableCause::UserInput
                };
                self.notify(Event::TapDisabled(cause));
                let now = ticks_to_ns(started_ticks);
                self.with_guard(|g| g.observe_tap_disabled(cause, now));
                if self.mode() == Mode::Active {
                    self.notify(Event::TapReenabled);
                }
                return;
            }
            _ => {}
        }
        if self.mode() != Mode::Active {
            return; // 一時停止・素通しの直後に残った分。何もせず通す
        }
        self.handle_input(event_type, event);
        let inject = self.inject_delay_ns.load(Relaxed);
        if inject > 0 {
            let until = started_ticks.saturating_add(inject * timebase().1 / timebase().0.max(1));
            // SAFETY: 時刻の取得だけ。
            while unsafe { ffi::mach_absolute_time() } < until {
                std::hint::spin_loop();
            }
        }
        // SAFETY: 時刻の取得だけ。
        let elapsed = ticks_to_ns(unsafe { ffi::mach_absolute_time() }.saturating_sub(started_ticks));
        self.record(elapsed);
        self.with_guard(|g| g.observe_duration(elapsed));
    }

    fn handle_input(&self, event_type: u32, event: P) {
        let c = &self.counters;
        c.callbacks.fetch_add(1, Relaxed);
        let kind = decode::kind(event_type);
        match kind {
            Kind::Key => c.key.fetch_add(1, Relaxed),
            Kind::Button => c.button.fetch_add(1, Relaxed),
            Kind::Motion => c.motion.fetch_add(1, Relaxed),
            Kind::Scroll => c.scroll.fetch_add(1, Relaxed),
            Kind::Other => c.other.fetch_add(1, Relaxed),
        };
        // SAFETY: event は OS がコールバックの間だけ有効にして渡した CGEvent。以下の取得は読み取りだけ。
        let (own, flags) = unsafe {
            (
                ffi::CGEventGetIntegerValueField(event, ffi::FIELD_SOURCE_USER_DATA),
                ffi::CGEventGetFlags(event),
            )
        };
        if is_own_event(own) {
            c.own_skipped.fetch_add(1, Relaxed); // 自分が合成したものは規則に戻さない
            return;
        }
        if kind == Kind::Motion {
            return; // 移動は規則の対象外（S5 のカーソルで扱う）
        }
        let mut raw = Raw { flags, ..Raw::default() };
        // SAFETY: 同上（読み取りだけ）。
        unsafe {
            match kind {
                Kind::Key => {
                    raw.keycode = ffi::CGEventGetIntegerValueField(event, ffi::FIELD_KEYBOARD_KEYCODE) as u16;
                    raw.autorepeat = ffi::CGEventGetIntegerValueField(event, ffi::FIELD_KEYBOARD_AUTOREPEAT) != 0;
                }
                Kind::Button => {
                    raw.button = ffi::CGEventGetIntegerValueField(event, ffi::FIELD_MOUSE_BUTTON_NUMBER);
                }
                Kind::Scroll => {
                    raw.scroll_vertical = ffi::CGEventGetIntegerValueField(event, ffi::FIELD_SCROLL_DELTA_AXIS_1);
                    raw.scroll_horizontal = ffi::CGEventGetIntegerValueField(event, ffi::FIELD_SCROLL_DELTA_AXIS_2);
                }
                _ => {}
            }
        }
        let modifiers = modifiers_from_flags(flags);
        if event_type == ty::KEY_DOWN
            && key_from_virtual(raw.keycode).is_some_and(|key| self.emergency.matches(key, modifiers))
        {
            self.with_guard(Guard::emergency);
            return;
        }
        let Some((trigger, phase)) = decode::decode(event_type, raw) else {
            c.undecoded.fetch_add(1, Relaxed);
            return;
        };
        let engine = self.engine.load(std::sync::atomic::Ordering::Acquire);
        if engine.is_null() {
            return;
        }
        let rule_event = RuleEvent {
            trigger: &trigger,
            context: Context { modifiers, ..Context::default() },
            phase: if phase == Phase::Press { Phase::Press } else { phase },
            origin: Origin::Physical,
        };
        // SAFETY: engine は set_config が `Box::into_raw` で作り、解放しない（プロセスの間有効）。
        match unsafe { &*engine }.evaluate(&rule_event) {
            Decision::PassThrough => c.decision_pass.fetch_add(1, Relaxed),
            Decision::Apply(_) => c.decision_apply.fetch_add(1, Relaxed), // S2 は記録するだけ
        };
    }

    fn record(&self, nanos: u64) {
        let i = self.sample_count.fetch_add(1, Relaxed) as usize;
        self.samples[i & (RING - 1)].store(nanos.min(u64::from(u32::MAX)) as u32, Relaxed);
        self.max_ns.fetch_max(nanos, Relaxed);
        if nanos > self.budget_ns {
            self.counters.over_budget.fetch_add(1, Relaxed);
        }
    }

    pub(crate) fn record_hid_latency(&self, micros: u64) {
        let i = self.hid_count.fetch_add(1, Relaxed) as usize;
        self.hid_samples[i & (RING - 1)].store(micros.min(u64::from(u32::MAX)) as u32, Relaxed);
        self.hid_max_us.fetch_max(micros, Relaxed);
    }

    // ------------------------------------------------------------ 統計

    fn ring_summary(ring: &[AtomicU32], count: u64, max: u64, over: u64) -> LatencySummary {
        let n = (count as usize).min(RING);
        let mut v: Vec<u32> = ring[..n].iter().map(|a| a.load(Relaxed)).collect();
        summarize_latency(&mut v, count, max, over)
    }

    /// タップのコールバックの処理時間（ナノ秒）。
    pub fn callback_latency(&self) -> LatencySummary {
        Self::ring_summary(
            &self.samples,
            self.sample_count.load(Relaxed),
            self.max_ns.load(Relaxed),
            self.counters.over_budget.load(Relaxed),
        )
    }

    /// 機器の入力のカーネル時刻からコールバックまでの遅れ（マイクロ秒。`p50_ns` などの欄名はそのまま
    /// だが単位はマイクロ秒）。
    pub fn hid_latency_us(&self) -> LatencySummary {
        Self::ring_summary(&self.hid_samples, self.hid_count.load(Relaxed), self.hid_max_us.load(Relaxed), 0)
    }

    pub fn counters_json(&self) -> JsonObject {
        let c = &self.counters;
        let n = |a: &AtomicU64| a.load(Relaxed);
        JsonObject::new()
            .num("callbacks", n(&c.callbacks))
            .num("kind_key", n(&c.key))
            .num("kind_button", n(&c.button))
            .num("kind_motion", n(&c.motion))
            .num("kind_scroll", n(&c.scroll))
            .num("kind_other", n(&c.other))
            .num("own_skipped", n(&c.own_skipped))
            .num("undecoded", n(&c.undecoded))
            .num("decision_apply", n(&c.decision_apply))
            .num("decision_pass_through", n(&c.decision_pass))
            .num("tap_disabled_timeout", n(&c.disabled_timeout))
            .num("tap_disabled_user_input", n(&c.disabled_user))
            .num("hotkey_presses", n(&c.hotkey_presses))
            .num("held_released_at_stop", n(&c.held_released))
            .num("hid_callbacks", n(&c.hid_callbacks))
            .num("hid_opened", n(&c.hid_opened))
            .num("hid_failed_exclusive_access", n(&c.hid_failed_exclusive))
            .num("hid_failed_permission", n(&c.hid_failed_permission))
            .num("hid_failed_other", n(&c.hid_failed_other))
            .num("hid_skipped_no_permission", n(&c.hid_skipped_no_permission))
            .num("hid_manager_open_code", n(&c.hid_manager_open_code))
    }
}

/// 合成した押下を離す実装。印（`OWN_EVENT_MARKER`）を付けて送るので、自分の規則には戻らない。
/// S2 では台帳が常に空なので呼ばれない（仕組みと台帳の試験だけ用意した）。
struct CgReleaser;

impl Releaser for CgReleaser {
    fn release(&mut self, input: HeldInput) {
        // SAFETY: 作ったイベントと発生源は使い終わったら解放する。引数は有効な値。
        unsafe {
            let source = ffi::CGEventSourceCreate(1); // kCGEventSourceStateHIDSystemState
            let event = match input {
                HeldInput::Key(key) => match virtual_from_key(key) {
                    Some(code) => ffi::CGEventCreateKeyboardEvent(source, code, false),
                    None => std::ptr::null_mut(),
                },
                HeldInput::Button(button) => {
                    let probe = ffi::CGEventCreate(std::ptr::null_mut());
                    let at = if probe.is_null() {
                        ffi::CGPoint { x: 0.0, y: 0.0 }
                    } else {
                        let p = ffi::CGEventGetLocation(probe);
                        ffi::CFRelease(probe);
                        p
                    };
                    let (mouse_type, number) = match button {
                        1 => (ty::LEFT_UP, 0),
                        2 => (ty::RIGHT_UP, 1),
                        n => (ty::OTHER_UP, u32::from(n.saturating_sub(1))),
                    };
                    ffi::CGEventCreateMouseEvent(source, mouse_type, at, number)
                }
            };
            if !event.is_null() {
                ffi::CGEventSetIntegerValueField(event, ffi::FIELD_SOURCE_USER_DATA, OWN_EVENT_MARKER);
                ffi::CGEventPost(1, event); // kCGSessionEventTap
                ffi::CFRelease(event);
            }
            if !source.is_null() {
                ffi::CFRelease(source);
            }
        }
    }
}
