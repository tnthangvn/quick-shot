import AppKit
import CoreGraphics

private final class RuntimeLog: @unchecked Sendable {
    static let shared = RuntimeLog()
    private let lock = NSLock()
    private let url = FileManager.default.temporaryDirectory.appendingPathComponent("quickshot-runtime.log")

    func write(_ message: String) {
        lock.lock()
        defer { lock.unlock() }
        let line = "\(Date()) \(message)\n"
        guard let data = line.data(using: .utf8) else { return }
        if !FileManager.default.fileExists(atPath: url.path) {
            FileManager.default.createFile(atPath: url.path, contents: nil,
                attributes: [.posixPermissions: 0o600])
        }
        guard let file = try? FileHandle(forWritingTo: url) else { return }
        defer { try? file.close() }
        _ = try? file.seekToEnd()
        try? file.write(contentsOf: data)
    }
}

@MainActor
final class QuickShotDelegate: NSObject, NSApplicationDelegate {
    private var statusItem: NSStatusItem!
    private var captureItem: NSMenuItem!
    private var toggleItem: NSMenuItem!
    private var captureProcess: Process?
    private var settingsProcess: Process?
    private var enabled = UserDefaults.standard.object(forKey: "captureEnabled") as? Bool ?? true

    func applicationDidFinishLaunching(_ notification: Notification) {
        RuntimeLog.shared.write("launcher started pid=\(ProcessInfo.processInfo.processIdentifier)")
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        let menu = NSMenu()
        menu.addItem(NSMenuItem(title: "QuickShot", action: nil, keyEquivalent: ""))
        menu.addItem(.separator())
        captureItem = item("Chụp màn hình", #selector(capture), in: menu)
        toggleItem = item("", #selector(toggle), in: menu)
        menu.addItem(.separator())
        item("Cài đặt…", #selector(settings), in: menu)
        item("Quyền chụp màn hình…", #selector(permissions), in: menu)
        menu.addItem(.separator())
        item("Thoát QuickShot", #selector(quit), in: menu)
        menu.autoenablesItems = false
        statusItem.menu = menu
        refresh()
        if CommandLine.arguments.contains("--capture") { capture() }
    }

    func applicationWillTerminate(_ notification: Notification) {
        captureProcess?.terminate()
        settingsProcess?.terminate()
    }

    @discardableResult
    private func item(_ title: String, _ action: Selector, in menu: NSMenu) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: "")
        item.target = self
        menu.addItem(item)
        return item
    }

    private func refresh() {
        let symbol = enabled ? "viewfinder" : "viewfinder.circle"
        statusItem.button?.image = NSImage(systemSymbolName: symbol, accessibilityDescription: "QuickShot")
        statusItem.button?.image?.isTemplate = true
        statusItem.button?.appearsDisabled = !enabled
        statusItem.button?.toolTip = enabled ? "QuickShot — đang bật" : "QuickShot — đang tắt"
        toggleItem.title = enabled ? "Tắt QuickShot" : "Bật QuickShot"
        toggleItem.state = enabled ? .on : .off
        captureItem.isEnabled = enabled && captureProcess == nil
    }

    @objc private func toggle() {
        enabled.toggle()
        UserDefaults.standard.set(enabled, forKey: "captureEnabled")
        refresh()
    }

    @objc private func capture() {
        RuntimeLog.shared.write("capture requested enabled=\(enabled) busy=\(captureProcess != nil) access=\(CGPreflightScreenCaptureAccess())")
        guard enabled, captureProcess == nil else { return }
        // The resident app owns the TCC grant, so request it in this process.
        // The actual capture still decides success when preflight is stale.
        if !CGPreflightScreenCaptureAccess() {
            _ = CGRequestScreenCaptureAccess()
            if !CGPreflightScreenCaptureAccess() { permissions() }
        }
        // Run after the menu closes so it does not appear in the screenshot.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in
            guard let self, self.enabled, self.captureProcess == nil else { return }
            self.captureProcess = self.start("gui")
            self.refresh()
        }
    }

    @objc private func settings() {
        if let process = settingsProcess, process.isRunning {
            NSRunningApplication(processIdentifier: process.processIdentifier)?.activate()
            return
        }
        settingsProcess = start("settings")
    }

    private func start(_ command: String) -> Process? {
        let process = Process()
        process.executableURL = Bundle.main.url(forAuxiliaryExecutable: "quickshot-core")
        let debug = CommandLine.arguments.contains("--debug")
            || ProcessInfo.processInfo.environment["QUICKSHOT_DEBUG"] == "1"
        process.arguments = debug ? ["--debug", command] : [command]
        var environment = ProcessInfo.processInfo.environment
        if let url = Bundle.main.url(forResource: "runtime-env", withExtension: "plist"),
           let data = try? Data(contentsOf: url),
           let values = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: String] {
            environment.merge(values) { _, value in value }
        }
        environment["GSK_RENDERER"] = "cairo"
        process.environment = environment
        // A regular file cannot block on EOF if a descendant inherits stderr.
        // Waiting for a pipe to reach EOF can leave the menu permanently busy.
        let errorURL = FileManager.default.temporaryDirectory
            .appendingPathComponent("quickshot-child-\(UUID().uuidString).log")
        guard FileManager.default.createFile(atPath: errorURL.path, contents: nil,
                attributes: [.posixPermissions: 0o600]),
              let errors = try? FileHandle(forWritingTo: errorURL) else {
            showError("Không tạo được file ghi lỗi tạm.", capture: command == "gui")
            return nil
        }
        process.standardError = errors
        process.terminationHandler = { [weak self] child in
            RuntimeLog.shared.write("\(command) exited status=\(child.terminationStatus)")
            try? errors.close()
            let data = (try? Data(contentsOf: errorURL)) ?? Data()
            let message = String(data: data, encoding: .utf8) ?? "Không mở được ứng dụng."
            RuntimeLog.shared.write(message)
            try? FileManager.default.removeItem(at: errorURL)
            DispatchQueue.main.async {
                guard let self else { return }
                if command == "gui" { self.captureProcess = nil }
                else { self.settingsProcess = nil }
                self.refresh()
                if child.terminationStatus != 0 {
                    self.showError(message, capture: command == "gui")
                }
            }
        }
        do {
            try process.run()
            RuntimeLog.shared.write("started \(command) pid=\(process.processIdentifier) executable=\(process.executableURL?.path ?? "missing")")
            return process
        } catch {
            try? errors.close()
            try? FileManager.default.removeItem(at: errorURL)
            showError(error.localizedDescription, capture: command == "gui")
            return nil
        }
    }

    private func showError(_ message: String, capture: Bool) {
        let alert = NSAlert()
        alert.messageText = capture ? "Không chụp được màn hình" : "Không mở được Cài đặt"
        alert.informativeText = message
        alert.alertStyle = .warning
        alert.addButton(withTitle: "Đóng")
        if capture { alert.addButton(withTitle: "Mở cài đặt quyền") }
        NSApp.activate()
        if alert.runModal() == .alertSecondButtonReturn { permissions() }
    }

    @objc private func permissions() {
        NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")!)
    }

    @objc private func quit() {
        captureProcess?.terminate()
        settingsProcess?.terminate()
        NSApp.terminate(nil)
    }
}

@main
struct QuickShotLauncher {
    @MainActor static func main() {
        let app = NSApplication.shared
        // Migrate the earlier direct-launch build to the resident macOS app.
        // Ask the old application to quit gracefully; never force-kill it.
        for previous in NSRunningApplication.runningApplications(withBundleIdentifier: "dev.quickshot.QuickShot") {
            if previous.processIdentifier != ProcessInfo.processInfo.processIdentifier {
                previous.terminate()
            }
        }
        let delegate = QuickShotDelegate()
        app.setActivationPolicy(.accessory)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }
}
