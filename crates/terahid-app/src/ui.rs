//! メニューバーの常駐（objc2 で AppKit を直接。S0 の試作と mouse-dict-ocr の形を流用）。
//! 文言はすべて `terahid_core::Locale` の辞書から出す。重い処理はせず、状態の表示と操作の受け付けだけ。
#![allow(unsafe_code)] // objc2 の AppKit 呼び出し（msg_send・target-action）を使うため

use crate::run::{CTX, Ctx, InputStatus, finalize, reload_config};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar,
    NSStatusItem, NSWorkspace,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString, NSURL};
use std::cell::RefCell;
use terahid_core::{BypassReason, Locale, Mode, Text, version_label};
use terahid_mac::permissions;

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

struct Ui {
    item: Retained<NSStatusItem>,
    status: Retained<NSMenuItem>,
    input: Retained<NSMenuItem>,
    config: Retained<NSMenuItem>,
    input_monitoring: Retained<NSMenuItem>,
    accessibility: Retained<NSMenuItem>,
    pause: Retained<NSMenuItem>,
    open_input_monitoring: Retained<NSMenuItem>,
    open_accessibility: Retained<NSMenuItem>,
    menu: Retained<NSMenu>,
    _controller: Retained<Controller>,
}

fn t(text: Text) -> &'static str {
    Locale::English.text(text)
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TerahidController"]
    #[ivars = ()]
    struct Controller;

    impl Controller {
        #[unsafe(method(togglePause:))]
        fn toggle_pause(&self, _sender: Option<&AnyObject>) {
            if let Some(ctx) = CTX.get() {
                match ctx.shared.mode() {
                    Mode::Active => ctx.shared.pause(),
                    _ => ctx.shared.resume(),
                }
            }
            refresh();
        }
        #[unsafe(method(reloadConfig:))]
        fn reload(&self, _sender: Option<&AnyObject>) {
            if let Some(ctx) = CTX.get() {
                reload_config(ctx);
            }
            refresh();
        }
        #[unsafe(method(openInputMonitoring:))]
        fn open_input_monitoring(&self, _sender: Option<&AnyObject>) {
            open_url(terahid_mac::permissions::INPUT_MONITORING_PANE);
        }
        #[unsafe(method(openAccessibility:))]
        fn open_accessibility(&self, _sender: Option<&AnyObject>) {
            open_url(terahid_mac::permissions::ACCESSIBILITY_PANE);
        }
        #[unsafe(method(quitApp:))]
        fn quit_app(&self, _sender: Option<&AnyObject>) {
            finalize("quit");
        }
    }

    unsafe impl NSObjectProtocol for Controller {}

    unsafe impl NSMenuDelegate for Controller {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, _menu: &NSMenu) {
            refresh();
        }
    }
);

fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

fn menu_item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<objc2::runtime::Sel>,
    key: &str,
    target: Option<&Controller>,
) -> Retained<NSMenuItem> {
    // SAFETY: 標準の初期化子。action は Controller に定義したセレクタ。
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        )
    };
    match target {
        // SAFETY: target は UI が保持する Controller（メニューより長く生きる）。
        Some(target) => unsafe { item.setTarget(Some(target)) },
        None => item.setEnabled(false), // 情報の行は選べない
    }
    item
}

/// メニューバーに出して実行ループへ入る。戻らない。
pub fn run(ctx: &'static Ctx) -> ! {
    let Some(mtm) = MainThreadMarker::new() else { finalize("no-main-thread") };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory); // Dock に出さない

    let controller: Retained<Controller> = {
        let this = Controller::alloc(mtm).set_ivars(());
        // SAFETY: NSObject の init。
        unsafe { msg_send![super(this), init] }
    };
    let c = Some(&*controller);
    let menu = NSMenu::new(mtm);
    menu.setAutoenablesItems(false);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*controller)));

    // 先頭行は版（PLAN §3）
    let version = menu_item(mtm, &format!("{} {}", t(Text::AppName), version_label()), None, "", None);
    let status = menu_item(mtm, "", None, "", None);
    let input = menu_item(mtm, "", None, "", None);
    let config = menu_item(mtm, "", None, "", None);
    let input_monitoring = menu_item(mtm, "", None, "", None);
    let accessibility = menu_item(mtm, "", None, "", None);
    let pause = menu_item(mtm, t(Text::Pause), Some(sel!(togglePause:)), "", c);
    let reload = menu_item(mtm, t(Text::ReloadConfig), Some(sel!(reloadConfig:)), "", c);
    let open_input_monitoring =
        menu_item(mtm, t(Text::OpenInputMonitoringSettings), Some(sel!(openInputMonitoring:)), "", c);
    let open_accessibility =
        menu_item(mtm, t(Text::OpenAccessibilitySettings), Some(sel!(openAccessibility:)), "", c);
    let quit = menu_item(mtm, t(Text::Quit), Some(sel!(quitApp:)), "q", c);
    for item in [&version, &status, &input, &config, &input_monitoring, &accessibility] {
        menu.addItem(item);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    for item in [&pause, &reload, &open_input_monitoring, &open_accessibility] {
        menu.addItem(item);
    }
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&quit);

    let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
    item.setMenu(Some(&menu));
    UI.with(|ui| {
        *ui.borrow_mut() = Some(Ui {
            item,
            status,
            input,
            config,
            input_monitoring,
            accessibility,
            pause,
            open_input_monitoring,
            open_accessibility,
            menu: menu.clone(),
            _controller: controller,
        });
    });
    refresh();
    if ctx.args.print_menu {
        UI.with(|ui| {
            if let Some(ui) = ui.borrow().as_ref() {
                for item in ui.menu.itemArray().iter() {
                    let title = item.title().to_string();
                    if !title.is_empty() {
                        println!("menu-item: {title}");
                    }
                }
                if let Some(button) = ui.item.button(mtm) {
                    println!("status-title: {}", button.title());
                }
            }
        });
    }
    app.run();
    finalize("run-loop-ended")
}

fn mode_line(mode: Mode) -> String {
    match mode {
        Mode::Active => t(Text::StatusActive).into(),
        Mode::Paused => t(Text::StatusPaused).into(),
        Mode::Bypassed(reason) => format!(
            "{}: {}",
            t(Text::StatusPassThrough),
            t(match reason {
                BypassReason::Emergency => Text::BypassEmergency,
                BypassReason::SlowCallbacks => Text::BypassSlowCallbacks,
                BypassReason::TapDisabled => Text::BypassTapDisabled,
            })
        ),
    }
}

/// 状態の表示を更新する（メインスレッドで呼ぶ。他のスレッドからは dispatch で渡す）。
pub fn refresh() {
    let Some(ctx) = CTX.get() else { return };
    let Some(mtm) = MainThreadMarker::new() else { return };
    let mode = ctx.shared.mode();
    let input = ctx.input.lock().map(|s| s.clone()).unwrap_or(InputStatus::Off);
    let permission = permissions::state();
    let granted = |ok: bool| t(if ok { Text::Granted } else { Text::NotGranted });
    let running = input == InputStatus::Running;
    let config_line = ctx
        .holder
        .lock()
        .ok()
        .and_then(|h| h.last_error().map(|_| t(Text::ConfigKept).to_string()))
        .unwrap_or_default();
    UI.with(|ui| {
        let ui = ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let title_mark = match (&input, mode) {
            (InputStatus::Running, Mode::Active) => "T",
            (InputStatus::Running, Mode::Paused) => "T\u{23F8}",
            (InputStatus::Running, Mode::Bypassed(_)) => "T!",
            _ => "T\u{25CB}",
        };
        if let Some(button) = ui.item.button(mtm) {
            button.setTitle(&NSString::from_str(title_mark));
        }
        let status_text = if running { mode_line(mode) } else { String::new() };
        ui.status.setTitle(&NSString::from_str(&status_text));
        ui.status.setHidden(!running);
        let input_text = match &input {
            InputStatus::Off => t(Text::InputHooksOff).to_string(),
            InputStatus::Running => String::new(),
            InputStatus::PermissionMissing => format!("{} ({})", t(Text::InputHooksOff), t(Text::PermissionRequired)),
            InputStatus::Failed(_) => t(Text::InputHooksFailed).to_string(),
        };
        ui.input.setTitle(&NSString::from_str(&input_text));
        ui.input.setHidden(input_text.is_empty());
        ui.config.setTitle(&NSString::from_str(&config_line));
        ui.config.setHidden(config_line.is_empty());
        ui.input_monitoring.setTitle(&NSString::from_str(&format!(
            "{}: {}",
            t(Text::PermissionInputMonitoring),
            granted(permission.input_monitoring)
        )));
        ui.accessibility.setTitle(&NSString::from_str(&format!(
            "{}: {}",
            t(Text::PermissionAccessibility),
            granted(permission.accessibility)
        )));
        ui.open_input_monitoring.setHidden(permission.input_monitoring);
        ui.open_accessibility.setHidden(permission.accessibility);
        ui.pause.setTitle(&NSString::from_str(t(if mode == Mode::Active { Text::Pause } else { Text::Resume })));
        ui.pause.setEnabled(running);
    });
}
