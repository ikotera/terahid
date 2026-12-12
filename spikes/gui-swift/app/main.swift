// S0 の試作 (2): Swift AppKit ＋ Rust コア（C ABI）。objc2 版と同じ振る舞い・同じ JSON の出力。
// 環境変数: TERAHID_SPIKE_OPEN=1 / TERAHID_SPIKE_CLOSE_AFTER=秒 / TERAHID_SPIKE_MAX_SECS=秒（既定 180）
import AppKit

let tMain = DispatchTime.now()
func msSince(_ t: DispatchTime) -> Double { Double(DispatchTime.now().uptimeNanoseconds - t.uptimeNanoseconds) / 1e6 }
func out(_ s: String) { print(s); fflush(stdout) }

var tOpen: DispatchTime? = nil

final class SpikePanel: NSPanel {
    var canKey = false
    override var canBecomeKey: Bool { canKey }
    override var canBecomeMain: Bool { false }
}

final class DrawView: NSView {
    var label = ""
    override func draw(_ dirtyRect: NSRect) {
        if let t = tOpen {
            tOpen = nil
            let w = window
            out("{\"ev\":\"first_draw\",\"which\":\"\(label)\",\"ms\":\(String(format: "%.2f", msSince(t))),\"window_id\":\(w?.windowNumber ?? -1),\"visible\":\(w?.isVisible ?? false),\"key\":\(w?.isKeyWindow ?? false),\"app_active\":\(NSApp.isActive)}")
        }
    }
}

final class Controller: NSObject {
    var launcher: SpikePanel?
    var overlay: SpikePanel?

    func makePanel(_ frame: NSRect, key: Bool) -> SpikePanel {
        let p = SpikePanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.canKey = key
        p.isReleasedWhenClosed = false
        p.level = NSWindow.Level(rawValue: 25)
        return p
    }

    @objc func openLauncher() {
        let p = makePanel(NSRect(x: 400, y: 500, width: 600, height: 56), key: true)
        let v = DrawView(frame: NSRect(x: 0, y: 0, width: 600, height: 56)); v.label = "launcher"
        let f = NSTextField(frame: NSRect(x: 12, y: 12, width: 576, height: 32))
        f.placeholderString = "Search apps and quick links"
        f.isEditable = true
        v.addSubview(f)
        p.contentView = v
        p.center()
        tOpen = DispatchTime.now()
        if ProcessInfo.processInfo.environment["TERAHID_SPIKE_NOKEY"] != nil {
            // 利用者が操作中の計測では、キー入力を奪わないよう前面に出すだけにする
            p.orderFrontRegardless()
        } else {
            p.makeKeyAndOrderFront(nil)
            p.makeFirstResponder(f)
        }
        out("{\"ev\":\"launcher_ordered_front\"}")
        launcher = p
    }

    func openOverlay() {
        let p = makePanel(NSRect(x: 60, y: 80, width: 220, height: 90), key: false)
        p.ignoresMouseEvents = true
        p.isOpaque = false
        p.backgroundColor = NSColor(white: 0.1, alpha: 0.85)
        p.collectionBehavior = [.canJoinAllSpaces, .stationary, .ignoresCycle]
        let v = DrawView(frame: NSRect(x: 0, y: 0, width: 220, height: 90)); v.label = "overlay"
        let l = NSTextField(labelWithString: "Layer 0 (spike overlay)")
        l.textColor = .white
        l.frame = NSRect(x: 12, y: 30, width: 196, height: 24)
        v.addSubview(l)
        p.contentView = v
        p.orderFrontRegardless()
        out("{\"ev\":\"overlay_ordered_front\"}")
        overlay = p
    }

    @objc func openAll() { openLauncher(); openOverlay() }

    @objc func closeLauncher() {
        launcher?.orderOut(nil); launcher?.close(); launcher = nil
        out("{\"ev\":\"launcher_closed\"}")
    }

    @objc func quitNow() { out("{\"ev\":\"exit\"}"); exit(0) }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let controller = Controller()

let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
item.button?.title = "T"
let menu = NSMenu()
let ver = NSMenuItem(title: "terahid v0.2.0 (S0 spike) core " + String(cString: terahid_core_version()), action: nil, keyEquivalent: "")
ver.isEnabled = false
menu.addItem(ver)
let open = NSMenuItem(title: "Open Launcher", action: #selector(Controller.openLauncher), keyEquivalent: "")
open.target = controller
menu.addItem(open)
let quit = NSMenuItem(title: "Quit", action: #selector(Controller.quitNow), keyEquivalent: "q")
quit.target = controller
menu.addItem(quit)
item.menu = menu

let env = ProcessInfo.processInfo.environment
DispatchQueue.main.async {
    out("{\"ev\":\"ready\",\"ms_since_main\":\(String(format: "%.2f", msSince(tMain))),\"pid\":\(getpid()),\"core_score\":\(terahid_core_fuzzy_score("saf", "Safari"))}")
}
if env["TERAHID_SPIKE_OPEN"] != nil {
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { controller.openAll() }
    if let c = env["TERAHID_SPIKE_CLOSE_AFTER"], let secs = Double(c) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3 + secs) { controller.closeLauncher() }
    }
}
let maxSecs = Double(env["TERAHID_SPIKE_MAX_SECS"] ?? "") ?? 180
DispatchQueue.main.asyncAfter(deadline: .now() + maxSecs) { controller.quitNow() }
app.run()
