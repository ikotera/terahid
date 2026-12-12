//! S0 の試作 (3): GPUI。objc2・Swift の試作と同じ振る舞い・同じ JSON の出力。
//! 環境変数: TERAHID_SPIKE_OPEN=1 / TERAHID_SPIKE_CLOSE_AFTER=秒 / TERAHID_SPIKE_MAX_SECS=秒（既定 180）
#![allow(unsafe_code)] // メニューバーの項目を objc2 の unsafe な API で作るため

mod text_input;

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Application, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled,
    Window, WindowBounds, WindowKind, WindowOptions, div, px, rgb, size,
};
use text_input::TextInput;

thread_local! {
    static T_OPEN: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn env_secs(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

struct Launcher {
    input: Entity<TextInput>,
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        report_first_frame("launcher", window);
        div().size_full().bg(rgb(0xf2f2f2)).p_3().child(self.input.clone())
    }
}

struct Overlay;

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        report_first_frame("overlay", window);
        div().size_full().bg(rgb(0x222222)).text_color(rgb(0xffffff)).p_4().child("Layer 0 (spike overlay)")
    }
}

/// 最初の描画（render が呼ばれた時点と、次のフレームの開始）までの時間を出す。
fn report_first_frame(which: &'static str, window: &mut Window) {
    let Some(t) = T_OPEN.with(|c| c.get()) else { return };
    let render_ms = t.elapsed().as_secs_f64() * 1000.0;
    T_OPEN.with(|c| c.set(None));
    println!(
        "{{\"ev\":\"first_draw\",\"which\":\"{which}\",\"ms\":{render_ms:.2},\"basis\":\"first_render_call\",\"window_id\":-1,\"visible\":true,\"key\":{},\"app_active\":null}}",
        window.is_window_active()
    );
    window.on_next_frame(move |window, _cx| {
        println!(
            "{{\"ev\":\"next_frame\",\"which\":\"{which}\",\"ms\":{:.2},\"key\":{}}}",
            t.elapsed().as_secs_f64() * 1000.0,
            window.is_window_active()
        );
    });
}

fn popup(bounds: Bounds<gpui::Pixels>, focus: bool) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        ..Default::default()
    }
}

fn install_status_item() -> Option<objc2::rc::Retained<objc2_app_kit::NSStatusItem>> {
    use objc2::{MainThreadMarker, MainThreadOnly, sel};
    use objc2_app_kit::{NSMenu, NSMenuItem, NSStatusBar};
    use objc2_foundation::NSString;
    let mtm = MainThreadMarker::new()?;
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(-1.0);
    if let Some(button) = item.button(mtm) {
        button.setTitle(&NSString::from_str("T"));
    }
    let menu = NSMenu::new(mtm);
    let version = NSMenuItem::new(mtm);
    version.setTitle(&NSString::from_str("terahid v0.2.0 (S0 spike)"));
    version.setEnabled(false);
    menu.addItem(&version);
    let quit = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Quit"),
            Some(sel!(terminate:)),
            &NSString::from_str("q"),
        )
    };
    menu.addItem(&quit);
    item.setMenu(Some(&menu));
    Some(item)
}

fn main() {
    let t_main = Instant::now();
    Application::new().run(move |cx: &mut App| {
        // Dock に出さない（Accessory）。GPUI の起動後に切り替える
        {
            use objc2::MainThreadMarker;
            use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
            if let Some(mtm) = MainThreadMarker::new() {
                NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Accessory);
            }
        }
        let item = install_status_item();
        std::mem::forget(item); // 常駐の間は保持する
        text_input::bind_keys(cx);

        cx.spawn(async move |_cx| {
            println!(
                "{{\"ev\":\"ready\",\"ms_since_main\":{:.2},\"pid\":{}}}",
                t_main.elapsed().as_secs_f64() * 1000.0,
                std::process::id()
            );
        })
        .detach();

        if std::env::var("TERAHID_SPIKE_OPEN").is_ok() {
            let close_after = std::env::var("TERAHID_SPIKE_CLOSE_AFTER").ok().and_then(|v| v.parse::<f64>().ok());
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let handle = cx
                    .update(|cx| {
                        T_OPEN.with(|c| c.set(Some(Instant::now())));
                        let bounds = Bounds::centered(None, size(px(600.0), px(56.0)), cx);
                        let h = cx
                            .open_window(popup(bounds, std::env::var("TERAHID_SPIKE_NOKEY").is_err()), |window, cx| {
                                let input = cx.new(|cx| TextInput::new(cx, "Search apps and quick links"));
                                window.focus(&input.read(cx).focus_handle_for_spike());
                                cx.new(|_| Launcher { input })
                            })
                            .ok();
                        println!("{{\"ev\":\"launcher_ordered_front\"}}");
                        // 小窓: フォーカスを奪わない（focus: false）
                        let ob = Bounds::new(gpui::point(px(60.0), px(80.0)), size(px(220.0), px(90.0)));
                        let _ = cx.open_window(popup(ob, false), |_, cx| cx.new(|_| Overlay));
                        println!("{{\"ev\":\"overlay_ordered_front\"}}");
                        h
                    })
                    .ok()
                    .flatten();
                if let (Some(secs), Some(h)) = (close_after, handle) {
                    cx.background_executor().timer(Duration::from_secs_f64(secs)).await;
                    let _ = cx.update(|cx| {
                        let _ = h.update(cx, |_, window, _| window.remove_window());
                    });
                    println!("{{\"ev\":\"launcher_closed\"}}");
                }
            })
            .detach();
        }
        let max = env_secs("TERAHID_SPIKE_MAX_SECS", 180.0);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs_f64(max)).await;
            println!("{{\"ev\":\"exit\"}}");
            std::process::exit(0);
        })
        .detach();
    });
}
