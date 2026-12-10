import UIKit
import WebKit
import XCTest

/// Starts WebKit's own processes (content, GPU, networking) once per test process, before a web view test's limit runs.
/// The first web view in the new simulator each build creates waits for them: 11 to 13 s on the build machine, and 22 s
/// once while it ran other work, which the first test's 20 s for its page was paying; later web views started in 2 to 4 s.
/// A test's time limit does not pay for loading the runtime it runs on (docs/testing/strategy.md, Wait for state, not time).
enum WebKitStart {
    private static var tried = false

    static func once(file: StaticString = #filePath, line: UInt = #line) {
        guard !tried else { return }
        tried = true
        let loaded = XCTestExpectation(description: "an empty page loaded")
        let watcher = Loaded { loaded.fulfill() }
        let webView = WKWebView(frame: CGRect(x: 0, y: 0, width: 320, height: 480))
        webView.navigationDelegate = watcher
        let window = UIWindow(frame: webView.frame)
        window.addSubview(webView)
        window.isHidden = false
        webView.loadHTMLString("<!doctype html>", baseURL: nil)
        // A guard against a WebKit that never starts, not a schedule: the wait ends at the first load.
        XCTAssertEqual(XCTWaiter.wait(for: [loaded], timeout: 120), .completed, "WebKit's processes did not start", file: file, line: line)
        withExtendedLifetime((window, webView, watcher)) {}
    }
}

private final class Loaded: NSObject, WKNavigationDelegate {
    private let done: () -> Void
    init(_ done: @escaping () -> Void) { self.done = done }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { done() }
}
