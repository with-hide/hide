import Capacitor
import SafariServices
import UIKit
import WebKit
import XCTest
@testable import HideShell

/// A plugin that records each call that reaches it, in place of one the app will link.
@objc(ProbePlugin)
public final class ProbePlugin: CAPPlugin, CAPBridgedPlugin {
    public let identifier = "ProbePlugin"
    public let jsName = "Probe"
    public let pluginMethods: [CAPPluginMethod] = [CAPPluginMethod(name: "ping", returnType: CAPPluginReturnPromise)]
    private let lock = NSLock()
    private var ids: [String] = []
    var onPing: ((String) -> Void)?

    var calls: [String] { lock.lock(); defer { lock.unlock() }; return ids }

    @objc func ping(_ call: CAPPluginCall) {
        lock.lock(); ids.append(call.callbackId); lock.unlock()
        onPing?(call.callbackId)
        call.resolve()
    }
}

/// The app's own controller, over a folder of test pages instead of the app's bundle, exposing the probe alone.
final class TestShell: ShellViewController {
    let probe = ProbePlugin()
    var folder: URL!

    override var exposedPlugins: Set<String> { ["Probe"] }
    override func appPlugins() -> [CAPPlugin] { [probe] }

    override func instanceDescriptor() -> InstanceDescriptor {
        let descriptor = super.instanceDescriptor()
        descriptor.appLocation = folder
        return descriptor
    }

}

/// The app's real Keychain plugin over a service of its own, recording each call that reaches it.
@objc(RecordingKeychain)
final class RecordingKeychain: HideKeychainPlugin {
    private let lock = NSLock()
    private var ids: [String] = []
    var onRead: ((String) -> Void)?
    var calls: [String] { lock.lock(); defer { lock.unlock() }; return ids }

    @objc override func read(_ call: CAPPluginCall) {
        lock.lock(); ids.append(call.callbackId); lock.unlock()
        onRead?(call.callbackId)
        super.read(call)
    }
}

/// The app's own controller with its real exposed list (`BridgeGate.appPlugins`) and the real Keychain plugin.
final class KeychainShell: ShellViewController {
    let keychain = RecordingKeychain(keychain: PairingKeychain(service: "me.grab.hide.ios.tests.\(UUID().uuidString)"))
    var folder: URL!

    override func appPlugins() -> [CAPPlugin] { [keychain] }

    override func instanceDescriptor() -> InstanceDescriptor {
        let descriptor = super.instanceDescriptor()
        descriptor.appLocation = folder
        return descriptor
    }
}

/// The app's own controller with its real plugins (`appPlugins()` as the app has them), over a folder of test pages.
final class AppPluginShell: ShellViewController {
    var folder: URL!

    override func instanceDescriptor() -> InstanceDescriptor {
        let descriptor = super.instanceDescriptor()
        descriptor.appLocation = folder
        return descriptor
    }
}

final class ShellViewControllerTests: XCTestCase {
    private static func call(_ id: String) -> String {
        "webkit.messageHandlers.bridge.postMessage({type:'message',pluginId:'Probe',methodName:'ping',callbackId:'\(id)',options:{}})"
    }

    private var folder: URL!
    private var retained: [AnyObject] = []

    override func setUpWithError() throws {
        folder = FileManager.default.temporaryDirectory.appendingPathComponent("shell-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // What the phone app does with agent-made HTML: a sandboxed frame of its own scheme; the same-origin frame is
        // the worse case, a frame that is not sandboxed at all.
        let pages = [
            "index.html": """
            <!doctype html><body><script>
            \(Self.call("main"))
            let done = 0;
            addEventListener('message', () => { if (++done === 2) setTimeout(() => { \(Self.call("main-final")) }, 400); });
            </script>
            <iframe sandbox="allow-scripts" src="/sandboxed.html"></iframe>
            <iframe src="/plain.html"></iframe></body>
            """,
            "sandboxed.html": "<!doctype html><script>\(Self.call("sandboxed-frame")); parent.postMessage('done', '*')</script>",
            "plain.html": "<!doctype html><script>\(Self.call("same-origin-frame")); parent.postMessage('done', '*')</script>",
        ]
        for (name, text) in pages { try text.write(to: folder.appendingPathComponent(name), atomically: true, encoding: .utf8) }
    }

    override func tearDownWithError() throws {
        try? FileManager.default.removeItem(at: folder)
        retained = []
    }

    /// What reached a plugin through the app's own controller, once the page ran to its last call.
    func testTheControllerRefusesFramesAndServesTheMainFrame() throws {
        let shell = TestShell()
        shell.folder = folder
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        let finished = expectation(description: "page ran to its last call")
        shell.probe.onPing = { if $0 == "main-final" { finished.fulfill() } }
        wait(for: [finished], timeout: 30)
        XCTAssertEqual(shell.probe.calls.sorted(), ["main", "main-final"])
    }

    /// The web view makes room for the keyboard once and gives it back: Capacitor makes the web view the controller's own
    /// view, so a frame measured from the view's bounds shrank again on every layout pass and stayed small after the
    /// keyboard hid, which left most of the screen black on a phone. Measure from the bounds again and this fails.
    func testTheWebViewMakesRoomForTheKeyboardOnceAndGivesItBack() throws {
        let shell = TestShell()
        shell.folder = folder
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        let keyboard = CGRect(x: 0, y: 280, width: 320, height: 200)
        let post = { (name: Notification.Name, end: CGRect) in
            NotificationCenter.default.post(name: name, object: nil, userInfo: [
                UIResponder.keyboardFrameEndUserInfoKey: NSValue(cgRect: end), UIResponder.keyboardAnimationDurationUserInfoKey: 0.0,
            ])
        }
        post(UIResponder.keyboardWillChangeFrameNotification, keyboard)
        for _ in 0..<3 { shell.view.setNeedsLayout(); shell.view.layoutIfNeeded(); shell.viewDidLayoutSubviews() }
        XCTAssertEqual(shell.view.frame, CGRect(x: 0, y: 0, width: 320, height: 280))
        post(UIResponder.keyboardWillChangeFrameNotification, keyboard)
        XCTAssertEqual(shell.view.frame.height, 280)
        post(UIResponder.keyboardWillHideNotification, CGRect(x: 0, y: 480, width: 320, height: 200))
        shell.viewDidLayoutSubviews()
        XCTAssertEqual(shell.view.frame, CGRect(x: 0, y: 0, width: 320, height: 480))
    }

    /// The web view's foot rises with the keyboard and takes all the room at once as the keyboard leaves. Set the frame inside
    /// the rising keyboard's animation, whatever its curve, and it is short at once while the page is still tall: WebKit scrolls
    /// the page to its field, and the head drops and slides back. This then fails on the first height.
    func testTheWebViewRisesWithTheKeyboardAndHasAllTheRoomAsItLeaves() throws {
        let shell = TestShell()
        shell.folder = folder
        // Nothing moves in a window of no scene.
        let window = UIWindow(windowScene: try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first))
        window.frame = CGRect(x: 0, y: 0, width: 320, height: 480)
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        shell.view.layoutIfNeeded()
        let web = try XCTUnwrap(shell.webView)
        /// Posts the notices of one move as iOS does, inside its own animation, and gives every height until `end`.
        let heights = { (names: [Notification.Name], end: CGRect, height: CGFloat, orLess: Bool) -> [CGFloat] in
            UIView.animate(withDuration: 0.3) {
                for name in names {
                    NotificationCenter.default.post(name: name, object: nil, userInfo: [
                        UIResponder.keyboardFrameEndUserInfoKey: NSValue(cgRect: end), UIResponder.keyboardAnimationDurationUserInfoKey: 0.3,
                        UIResponder.keyboardAnimationCurveUserInfoKey: UInt(7),
                    ])
                }
            }
            var seen = [web.frame.height]
            let limit = Date().addingTimeInterval(5)
            while orLess ? web.frame.height > height : web.frame.height != height, Date() < limit {
                RunLoop.main.run(until: Date().addingTimeInterval(0.01))
                shell.view.setNeedsLayout()
                shell.view.layoutIfNeeded()
                XCTAssertEqual(web.frame.minY, 0)
                XCTAssertNil(web.layer.animation(forKey: "bounds.size"), "the web view is animated")
                seen.append(web.frame.height)
            }
            return seen
        }
        // Every rise is as the first one: a mark used again would say at once where the last one ended.
        for _ in 0..<3 {
            let up = heights([UIResponder.keyboardWillChangeFrameNotification], CGRect(x: 0, y: 280, width: 320, height: 200), 280, false)
            XCTAssertEqual(up.first, 480)
            XCTAssertEqual(up.last, 280)
            XCTAssertEqual(up, up.sorted(by: >), "it rises and never turns back")
            XCTAssertGreaterThan(up.first { $0 < 480 } ?? 0, 400, "it starts where it stands")
            XCTAssertGreaterThan(Set(up).count, 3, "it goes with the keyboard")
            let down = heights([UIResponder.keyboardWillChangeFrameNotification, UIResponder.keyboardWillHideNotification], CGRect(x: 0, y: 480, width: 320, height: 200), 480, false)
            XCTAssertEqual(down, [480], "it has all the room from the first")
        }
        // Taken back halfway up, it does the same.
        _ = heights([UIResponder.keyboardWillChangeFrameNotification], CGRect(x: 0, y: 280, width: 320, height: 200), 400, true)
        XCTAssertEqual(heights([UIResponder.keyboardWillHideNotification], CGRect(x: 0, y: 480, width: 320, height: 200), 480, false), [480])
        // And nothing that followed the rise takes the room back.
        for _ in 0..<20 {
            RunLoop.main.run(until: Date().addingTimeInterval(0.02))
            XCTAssertEqual(web.frame.height, 480)
        }
    }

    /// What the page says rides goes in the keyboard's own animation, over the page, and is gone once the page stands there itself. Leave
    /// it to the page and the reply box is behind the keyboard until the page is drawn anew. A sheet, which the page keeps on the
    /// web view's foot, has that go down with the keyboard instead of at once.
    func testWhatRidesGoesWithTheKeyboardAndASheetGoesDownOnTheWebViewsFoot() throws {
        let page = "<!doctype html><body style='margin:0;background:#123'><div style='position:fixed;bottom:0;height:60px;width:100%;background:#fff'></div></body>"
        try page.write(to: folder.appendingPathComponent("index.html"), atomically: true, encoding: .utf8)
        let shell = TestShell()
        shell.folder = folder
        let window = UIWindow(windowScene: try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first))
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        let web = try XCTUnwrap(shell.webView)
        let until = { (what: String, done: () -> Bool) in
            let limit = Date().addingTimeInterval(20)
            while !done(), Date() < limit { RunLoop.main.run(until: Date().addingTimeInterval(0.01)) }
            XCTAssertTrue(done(), what)
        }
        until("the page is loaded") { !web.isLoading && web.url != nil }
        let whole = window.bounds
        let top = whole.maxY - 300
        let move = { (name: Notification.Name, top: CGFloat) in
            UIView.animate(withDuration: 0.3) {
                NotificationCenter.default.post(name: name, object: nil, userInfo: [
                    UIResponder.keyboardFrameEndUserInfoKey: NSValue(cgRect: CGRect(x: 0, y: top, width: whole.width, height: 300)),
                    UIResponder.keyboardAnimationDurationUserInfoKey: 0.3, UIResponder.keyboardAnimationCurveUserInfoKey: UInt(7),
                ])
            }
        }
        /// What stands over the page, and how far down the last of it reaches.
        let own = window.subviews
        let over = { window.subviews.filter { view in !view.isHidden && !own.contains { $0 === view } } }
        let foot = { (view: UIView) in view.subviews.last.map { $0.convert($0.bounds, to: window).maxY } }

        shell.riding = .foot(under: 100, from: whole.maxY - 60)
        move(UIResponder.keyboardWillChangeFrameNotification, top)
        let stage = try XCTUnwrap(over().first, "nothing is carried")
        XCTAssertEqual(stage.frame.minY, 100)
        XCTAssertEqual(try XCTUnwrap(foot(stage)), top + window.safeAreaInsets.bottom, accuracy: 0.5, "it ends over the keyboard, the home bar's room behind it")
        until("it is put down") { over().isEmpty }
        XCTAssertEqual(web.frame.height, top)

        shell.riding = .foot(under: 100, from: top - 60)
        move(UIResponder.keyboardWillChangeFrameNotification, whole.maxY)
        move(UIResponder.keyboardWillHideNotification, whole.maxY)
        XCTAssertEqual(web.frame, whole)
        XCTAssertEqual(try XCTUnwrap(foot(try XCTUnwrap(over().first))), whole.maxY - window.safeAreaInsets.bottom, accuracy: 0.5, "it ends clear of the home bar")
        until("it is put down again") { over().isEmpty }

        // Told once, it rides once.
        move(UIResponder.keyboardWillChangeFrameNotification, top)
        XCTAssertTrue(over().isEmpty)
        until("the keyboard is up") { web.frame.height == top }
        shell.riding = .sheet
        move(UIResponder.keyboardWillHideNotification, whole.maxY)
        XCTAssertTrue(over().isEmpty)
        XCTAssertLessThan(web.frame.height, top + 100, "a sheet's web view is as tall as the screen at once")
        until("it has all the room") { web.frame == whole }
    }

    /// WebKit scrolls a page taller than its web view to the field and back, inside the keyboard's animation.
    func testAPageNoTallerThanTheWindowIsNeverScrolledAsAWhole() throws {
        let shell = TestShell()
        shell.folder = folder
        shell.loadViewIfNeeded()
        shell.view.frame = CGRect(x: 0, y: 0, width: 320, height: 480)
        let scroll = try XCTUnwrap(shell.webView?.scrollView)
        let window = UIScreen.main.bounds.height
        scroll.contentSize = CGSize(width: 320, height: window)
        UIView.animate(withDuration: 0.3) { scroll.contentOffset = CGPoint(x: 0, y: 200) }
        XCTAssertEqual(scroll.contentOffset, .zero)
        XCTAssertNil(scroll.layer.animationKeys(), "the way back is drawn")
        // An older bundle's page is as long as its list.
        scroll.contentSize = CGSize(width: 320, height: window * 3)
        scroll.contentOffset = CGPoint(x: 0, y: 200)
        XCTAssertEqual(scroll.contentOffset.y, 200)
    }

    func testTheWebFrameIsTheWindowLessWhatTheKeyboardCovers() {
        let window = CGRect(x: 0, y: 0, width: 390, height: 844)
        XCTAssertEqual(ShellViewController.webFrame(in: window, keyboard: nil), window)
        XCTAssertEqual(ShellViewController.webFrame(in: window, keyboard: CGRect(x: 0, y: 508, width: 390, height: 336)).height, 508)
        // A keyboard that ends below the screen, or a floating one off it, covers nothing; one above the top covers no more than all.
        XCTAssertEqual(ShellViewController.webFrame(in: window, keyboard: CGRect(x: 0, y: 844, width: 390, height: 336)), window)
        XCTAssertEqual(ShellViewController.webFrame(in: window, keyboard: CGRect(x: 0, y: -50, width: 390, height: 900)).height, 0)
    }

    /// The first page script sees the saved mode already applied, before the phone's module can load. The opposite
    /// system appearance must not paint a light frame between the loader and its protocol page (or the reverse).
    func testTheFirstPageScriptSeesTheStoredAppearance() throws {
        for mode in ["dark", "light"] {
            try """
            <!doctype html><script>
            localStorage.setItem('hide.phone.settings', JSON.stringify({theme:'\(mode)'}));
            location.replace('/theme.html');
            </script>
            """.write(to: folder.appendingPathComponent("index.html"), atomically: true, encoding: .utf8)
            try """
            <!doctype html><script>
            const mode = document.documentElement.classList.contains('dark') ? 'dark' : 'light';
            localStorage.removeItem('hide.phone.settings');
            webkit.messageHandlers.bridge.postMessage({type:'message',pluginId:'Probe',methodName:'ping',callbackId:mode,options:{}});
            </script>
            """.write(to: folder.appendingPathComponent("theme.html"), atomically: true, encoding: .utf8)
            let shell = TestShell()
            shell.folder = folder
            shell.overrideUserInterfaceStyle = mode == "dark" ? .light : .dark
            let finished = expectation(description: "the first script reports its mode")
            shell.probe.onPing = { actual in XCTAssertEqual(actual, mode); finished.fulfill() }
            let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
            window.rootViewController = shell
            window.makeKeyAndVisible()
            retained.append(contentsOf: [shell, window])
            wait(for: [finished], timeout: 30)
        }
    }

    /// The phone's secret is only for the app's own main frame: a sandboxed frame, which is what agent-made HTML runs
    /// in, and a frame of the app's own origin both ask the Keychain plugin for an item and are never heard; the main
    /// frame is. Take the gate out of `ShellViewController` and the frames' calls arrive, and this fails.
    func testTheKeychainPluginIsReachableFromTheMainFrameOnly() throws {
        func read(_ id: String) -> String {
            "webkit.messageHandlers.bridge.postMessage({type:'message',pluginId:'HideKeychain',methodName:'read',callbackId:'\(id)',options:{room:'\(String(repeating: "a", count: 43))'}})"
        }
        let pages = [
            "index.html": """
            <!doctype html><body><script>
            \(read("main"))
            let done = 0;
            addEventListener('message', () => { if (++done === 2) setTimeout(() => { \(read("main-final")) }, 400); });
            </script>
            <iframe sandbox="allow-scripts" src="/sandboxed.html"></iframe>
            <iframe src="/plain.html"></iframe></body>
            """,
            "sandboxed.html": "<!doctype html><script>\(read("sandboxed-frame")); parent.postMessage('done', '*')</script>",
            "plain.html": "<!doctype html><script>\(read("same-origin-frame")); parent.postMessage('done', '*')</script>",
        ]
        for (name, text) in pages { try text.write(to: folder.appendingPathComponent(name), atomically: true, encoding: .utf8) }
        let shell = KeychainShell()
        shell.folder = folder
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        let finished = expectation(description: "page ran to its last call")
        shell.keychain.onRead = { if $0 == "main-final" { finished.fulfill() } }
        wait(for: [finished], timeout: 30)
        XCTAssertEqual(shell.keychain.calls.sorted(), ["main", "main-final"])
        XCTAssertTrue(BridgeGate.appPlugins.isSuperset(of: ["HideKeychain", "HideScanner", "HideApp", "HidePush"]))
    }

    /// The page turns the app's notifications on only where Capacitor reports a `HidePush` plugin (`appPushAvailable` in
    /// web/src/mobile/appHost.ts), and draws 🎤 only where it reports `HideSpeech` (`appSpeechAvailable`), which an
    /// app built before them does not have: the iOS app's real web view must report both,
    /// and must not report a plugin the app does not register. Each name is asked both ways the page can ask: the
    /// native bridge's `isPluginAvailable` (the plugin's object) and the plugin header that `@capacitor/core`'s
    /// `isPluginAvailable` reads once the page's own Capacitor is loaded. Drop `HidePushPlugin` or `HideSpeechPlugin` from
    /// `appPlugins()` and this fails.
    func testThePageSeesTheAppsNotificationPlugin() throws {
        try "<!doctype html><body>plugins</body>".write(to: folder.appendingPathComponent("index.html"), atomically: true, encoding: .utf8)
        let shell = AppPluginShell()
        shell.folder = folder
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        let answered = expectation(description: "the page reported the plugins it sees")
        var seen: [Bool]?
        let question = """
        document.readyState === 'complete' && typeof Capacitor === 'object'
          ? ['HidePush', 'HideSpeech', 'HideKeychain', 'NoSuchPlugin'].flatMap((name) => [
              Capacitor.isPluginAvailable(name),
              (Capacitor.PluginHeaders || []).some((header) => header.name === name),
            ])
          : null
        """
        func ask() {
            shell.webView?.evaluateJavaScript(question) { value, _ in
                if let flags = value as? [Bool] { seen = flags; answered.fulfill(); return }
                // The page has not loaded yet: ask again.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { ask() }
            }
            if shell.webView == nil { DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { ask() } }
        }
        ask()
        wait(for: [answered], timeout: 30)
        XCTAssertEqual(seen, [true, true, true, true, true, true, false, false])
    }

    /// The page scrolls its lists in boxes of its own, so it is told of a tap on the status bar, and it draws its own swipe
    /// from the edge, which the app leaves alone but for the bundles published before that. Its tap under the finger is
    /// answered; whether a finger feels it only a phone tells.
    func testThePageHearsTheStatusBarAndOnlyAnOlderBundleLeavesTheSwipeToTheApp() throws {
        try "<!doctype html><body><script>addEventListener('statusTap', () => { window.tapped = true; }); Capacitor.nativePromise('HideApp', 'tapFelt').then(() => { window.felt = true; })</script></body>"
            .write(to: folder.appendingPathComponent("index.html"), atomically: true, encoding: .utf8)
        let shell = AppPluginShell()
        shell.folder = folder
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        let heard = expectation(description: "the page heard the tap")
        func ask() {
            // The page may not have loaded yet: tapped again, asked again.
            NotificationCenter.default.post(name: .capacitorStatusBarTapped, object: nil)
            guard let webView = shell.webView else { DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { ask() }; return }
            webView.evaluateJavaScript("window.tapped === true && window.felt === true") { value, _ in
                if value as? Bool == true { heard.fulfill(); return }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { ask() }
            }
        }
        ask()
        wait(for: [heard], timeout: 30)
        let leaves = ["capacitor://localhost/p/5/?host=a", "capacitor://localhost/p/1/", "capacitor://localhost/p/6/?demo=1", "capacitor://localhost/", "capacitor://localhost/?add=1"]
            .map { ShellViewController.leavesSwipeToTheApp(URL(string: $0)) }
        XCTAssertEqual(leaves, [true, true, false, false, false])
    }

    /// The page finds `openWeb` in the header Capacitor writes for `HideApp`, an address that is not an https page is
    /// refused with nothing shown, an https one is up in Safari's view when the call answers, a second one meanwhile is
    /// `busy`, the page hears that the app was left from the view and came back, and a tapped notification closes the
    /// view, so the page, where it was, can show the agent it names.
    func testThePageOpensAWebPageOverItselfAndIsThereAfterwards() throws {
        try """
        <!doctype html><body><script>
        window.heard = [];
        for (const event of ['pause', 'resume']) document.addEventListener(event, () => heard.push(event));
        const open = (url) => Capacitor.nativePromise('HideApp', 'openWeb', { url }).then(() => 'opened', (error) => error.code);
        (async () => {
          const header = Capacitor.PluginHeaders.find((one) => one.name === 'HideApp');
          window.result = ['openWeb', 'noSuchMethod'].map((name) => String(header.methods.some((one) => one.name === name)));
          for (const url of ['http://example.com/', 'tel:+15550100', 'capacitor://localhost/', 'javascript:alert(1)', 'https:', '', undefined]) result.push(await open(url));
          result.push(await open('https://localhost:9/page'), await open('https://localhost:9/second'));
          window.done = true;
        })();
        </script></body>
        """.write(to: folder.appendingPathComponent("index.html"), atomically: true, encoding: .utf8)
        let shell = AppPluginShell()
        shell.folder = folder
        shell.overrideUserInterfaceStyle = .dark
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        func page(_ script: String) -> [String]? {
            let answered = expectation(description: "the page answered")
            var result: [String]?
            guard let webView = shell.webView else { return nil }
            webView.evaluateJavaScript(script) { value, _ in result = value as? [String]; answered.fulfill() }
            wait(for: [answered], timeout: 10)
            return result
        }
        func settled(_ script: String, _ expected: [String], line: UInt = #line) {
            var result: [String]?
            let deadline = Date().addingTimeInterval(30)
            while result != expected, Date() < deadline {
                RunLoop.main.run(until: Date().addingTimeInterval(0.1)) // wait-ok: the next look at the page's answers
                result = page(script)
            }
            XCTAssertEqual(result, expected, line: line)
        }
        let answers = "window.done ? result : null"
        let expected = ["true", "false"] + Array(repeating: "refused_address", count: 7) + ["opened", "busy"]
        settled(answers, expected)
        let browser = try XCTUnwrap(shell.presentedViewController as? SFSafariViewController)
        XCTAssertEqual(browser.traitCollection.userInterfaceStyle, .dark)
        let covered = expectation(for: NSPredicate { _, _ in shell.view.window == nil }, evaluatedWith: nil)
        wait(for: [covered], timeout: 10)
        NotificationCenter.default.post(name: UIApplication.didEnterBackgroundNotification, object: UIApplication.shared)
        settled("heard", ["pause"])
        NotificationCenter.default.post(name: UIApplication.willEnterForegroundNotification, object: UIApplication.shared)
        settled("heard", ["pause", "resume"])
        PushOpenInbox.shared.offer(["room": String(repeating: "r", count: 43), "device_id": "d", "pane_id": "p"])
        XCTAssertNotNil(PushOpenInbox.shared.take())
        let closed = expectation(for: NSPredicate { _, _ in shell.presentedViewController == nil }, evaluatedWith: nil)
        wait(for: [closed], timeout: 10)
        XCTAssertEqual(page(answers), expected)
    }

    /// WKWebView's default form accessory bar (`^ v ✓`) has no use on a single-composer phone screen and takes a row
    /// above the keyboard; the shell strips it from WKContentView.
    func testTheWebViewHidesTheFormAccessoryBar() throws {
        let shell = TestShell()
        shell.folder = folder
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        window.rootViewController = shell
        window.makeKeyAndVisible()
        retained = [shell, window]
        let contentView = try XCTUnwrap(shell.webView?.scrollView.subviews.first {
            String(describing: type(of: $0)).hasPrefix("WKContent")
        })
        XCTAssertNil(contentView.inputAccessoryView)
    }
}
