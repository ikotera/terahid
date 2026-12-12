//! S0 の試作 (1): objc2 で AppKit を直接。
//! メニューバー常駐（版を表示）＋ランチャーの入力パネル＋フォーカスを奪わない最前面の小窓。
//! 環境変数: TERAHID_SPIKE_OPEN=1（起動の 0.3 秒後に両方を開く）、TERAHID_SPIKE_CLOSE_AFTER=秒（開いた後に
//! ランチャーを閉じる）、TERAHID_SPIKE_MAX_SECS=秒（自動終了。既定 180）。
//! 標準出力に JSON の行を出す。合成の入力は一切送らない。
#![allow(unsafe_code)] // AppKit の呼び出し（objc2 の unsafe な API）を使うため

use std::cell::RefCell;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSMenu, NSMenuItem,
    NSPanel, NSStatusBar, NSStatusItem, NSTextField, NSView, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString};

thread_local! {
    static T_MAIN: RefCell<Option<Instant>> = const { RefCell::new(None) };
    static T_OPEN: RefCell<Option<Instant>> = const { RefCell::new(None) };
    static STATE: RefCell<State> = RefCell::new(State::default());
}

#[derive(Default)]
struct State {
    launcher: Option<Retained<SpikePanel>>,
    overlay: Option<Retained<SpikePanel>>,
    _item: Option<Retained<NSStatusItem>>,
    _controller: Option<Retained<Controller>>,
}

fn ms(since: &RefCell<Option<Instant>>) -> f64 {
    since.borrow().map(|t| t.elapsed().as_secs_f64() * 1000.0).unwrap_or(-1.0)
}

fn env_secs(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "SpikePanel"]
    #[ivars = ()]
    struct SpikePanel;

    impl SpikePanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            // ランチャーはキーになれる（入力を受ける）。小窓はなれない（フォーカスを奪わない）。
            self.styleMask().contains(NSWindowStyleMask::Titled)
                || self.title().to_string() == "launcher"
        }
    }
);

#[derive(Default)]
struct DrawIvars {
    label: &'static str,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "SpikeDrawView"]
    #[ivars = DrawIvars]
    struct DrawView;

    impl DrawView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: CGRect) {
            let label = self.ivars().label;
            let first = T_OPEN.with(|t| {
                let v = ms(t);
                if v >= 0.0 { *t.borrow_mut() = None; }
                v
            });
            if first >= 0.0 {
                let win = self.window();
                let app = NSApplication::sharedApplication(self.mtm());
                println!(
                    "{{\"ev\":\"first_draw\",\"which\":\"{label}\",\"ms\":{first:.2},\"window_id\":{},\"visible\":{},\"key\":{},\"app_active\":{}}}",
                    win.as_ref().map(|w| w.windowNumber()).unwrap_or(-1),
                    win.as_ref().map(|w| w.isVisible()).unwrap_or(false),
                    win.as_ref().map(|w| w.isKeyWindow()).unwrap_or(false),
                    app.isActive()
                );
            }
        }
    }
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SpikeController"]
    #[ivars = ()]
    struct Controller;

    impl Controller {
        #[unsafe(method(ready))]
        fn ready(&self) {
            println!(
                "{{\"ev\":\"ready\",\"ms_since_main\":{:.2},\"pid\":{}}}",
                T_MAIN.with(ms),
                std::process::id()
            );
        }
        #[unsafe(method(openAll))]
        fn open_all(&self) {
            open_launcher(self.mtm());
            open_overlay(self.mtm());
        }
        #[unsafe(method(openLauncher))]
        fn open_launcher_action(&self) {
            open_launcher(self.mtm());
        }
        #[unsafe(method(closeLauncher))]
        fn close_launcher(&self) {
            STATE.with(|s| {
                if let Some(p) = s.borrow_mut().launcher.take() {
                    p.orderOut(None);
                    p.close();
                }
            });
            println!("{{\"ev\":\"launcher_closed\"}}");
        }
        #[unsafe(method(quitNow))]
        fn quit_now(&self) {
            println!("{{\"ev\":\"exit\"}}");
            std::process::exit(0);
        }
    }

    unsafe impl NSObjectProtocol for Controller {}
);

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn make_panel(mtm: MainThreadMarker, frame: CGRect, title: &str) -> Retained<SpikePanel> {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let this = SpikePanel::alloc(mtm).set_ivars(());
    let panel: Retained<SpikePanel> = unsafe {
        msg_send![super(this), initWithContentRect: frame, styleMask: style,
                  backing: NSBackingStoreType::Buffered, defer: false]
    };
    panel.setTitle(&NSString::from_str(title));
    unsafe { panel.setReleasedWhenClosed(false) };
    panel
}

fn draw_view(mtm: MainThreadMarker, frame: CGRect, label: &'static str) -> Retained<DrawView> {
    let this = DrawView::alloc(mtm).set_ivars(DrawIvars { label });
    unsafe { msg_send![super(this), initWithFrame: frame] }
}

fn open_launcher(mtm: MainThreadMarker) {
    let panel = make_panel(mtm, rect(400.0, 500.0, 600.0, 56.0), "launcher");
    panel.setLevel(25); // NSStatusWindowLevel 相当
    let view = draw_view(mtm, rect(0.0, 0.0, 600.0, 56.0), "launcher");
    let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(12.0, 12.0, 576.0, 32.0));
    field.setPlaceholderString(Some(&NSString::from_str("Search apps and quick links")));
    field.setEditable(true);
    view.addSubview(&field);
    panel.setContentView(Some(&view));
    panel.center();
    T_OPEN.with(|t| *t.borrow_mut() = Some(Instant::now()));
    if std::env::var("TERAHID_SPIKE_NOKEY").is_ok() {
        // 利用者が操作中の計測では、キー入力を奪わないよう前面に出すだけにする
        panel.orderFrontRegardless();
    } else {
        panel.makeKeyAndOrderFront(None);
        panel.makeFirstResponder(Some(&field));
    }
    println!("{{\"ev\":\"launcher_ordered_front\"}}");
    STATE.with(|s| s.borrow_mut().launcher = Some(panel));
}

fn open_overlay(mtm: MainThreadMarker) {
    let panel = make_panel(mtm, rect(60.0, 80.0, 220.0, 90.0), "overlay");
    panel.setLevel(25);
    panel.setIgnoresMouseEvents(true);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::colorWithWhite_alpha(0.1, 0.85)));
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    let view = draw_view(mtm, rect(0.0, 0.0, 220.0, 90.0), "overlay");
    let label = NSTextField::labelWithString(&NSString::from_str("Layer 0 (spike overlay)"), mtm);
    label.setTextColor(Some(&NSColor::whiteColor()));
    label.setFrame(rect(12.0, 30.0, 196.0, 24.0));
    view.addSubview(&label);
    panel.setContentView(Some(&view));
    // フォーカスを奪わない: キーにもメインにもしない。orderFront だけ。
    panel.orderFrontRegardless();
    println!("{{\"ev\":\"overlay_ordered_front\"}}");
    STATE.with(|s| s.borrow_mut().overlay = Some(panel));
}

fn main() {
    T_MAIN.with(|t| *t.borrow_mut() = Some(Instant::now()));
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let controller: Retained<Controller> = {
        let this = Controller::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    };

    // メニューバー: 版を先頭行に出す
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
    if let Some(button) = item.button(mtm) {
        button.setTitle(&NSString::from_str("T"));
    }
    let menu = NSMenu::new(mtm);
    let version = NSMenuItem::new(mtm);
    version.setTitle(&NSString::from_str("terahid v0.2.0 (S0 spike)"));
    version.setEnabled(false);
    menu.addItem(&version);
    let open = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Open Launcher"),
            Some(sel!(openLauncher)),
            &NSString::from_str(""),
        )
    };
    unsafe { open.setTarget(Some(&controller)) };
    menu.addItem(&open);
    let quit = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Quit"),
            Some(sel!(quitNow)),
            &NSString::from_str("q"),
        )
    };
    unsafe { quit.setTarget(Some(&controller)) };
    menu.addItem(&quit);
    item.setMenu(Some(&menu));

    let none: Option<&AnyObject> = None;
    let c: &AnyObject = &controller;
    unsafe {
        let _: () = msg_send![c, performSelector: sel!(ready), withObject: none, afterDelay: 0.0f64];
        if std::env::var("TERAHID_SPIKE_OPEN").is_ok() {
            let _: () = msg_send![c, performSelector: sel!(openAll), withObject: none, afterDelay: 0.3f64];
            if let Ok(v) = std::env::var("TERAHID_SPIKE_CLOSE_AFTER") {
                let after = 0.3 + v.parse::<f64>().unwrap_or(5.0);
                let _: () = msg_send![c, performSelector: sel!(closeLauncher), withObject: none, afterDelay: after];
            }
        }
        let max = env_secs("TERAHID_SPIKE_MAX_SECS", 180.0);
        let _: () = msg_send![c, performSelector: sel!(quitNow), withObject: none, afterDelay: max];
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s._item = Some(item);
        s._controller = Some(controller);
    });
    app.run();
}
