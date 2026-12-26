import Capacitor
import SafariServices
import UIKit

/// What the web app asks of the app itself: its version, the pairing link that opened it, the light or dark the page
/// shows (which the status bar, the keyboard and the system's own colors follow), a web page opened over the app, and a
/// light tap under the finger. The page hears a tap on the status bar as the window's `statusTap`.
@objc(HideAppPlugin)
open class HideAppPlugin: CAPPlugin, CAPBridgedPlugin {
    public let identifier = "HideAppPlugin"
    public let jsName = "HideApp"
    public let pluginMethods: [CAPPluginMethod] = [
        CAPPluginMethod(name: "info", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "takeLink", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "appearance", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "openWeb", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "tapFelt", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "ride", returnType: CAPPluginReturnPromise),
    ]

    private let inbox: PairLinkInbox
    private var observers: [NSObjectProtocol] = []
    /// The web page `openWeb` shows; the presentation owns it.
    private weak var web: SFSafariViewController?

    public override init() {
        inbox = .shared
        super.init()
    }

    public init(inbox: PairLinkInbox) {
        self.inbox = inbox
        super.init()
    }

    open override func load() {
        // The event carries no link: the page asks for it with `takeLink`, so a secret never travels in an event.
        let center = NotificationCenter.default
        observers = [center.addObserver(forName: .hidePairLinkArrived, object: inbox, queue: .main) { [weak self] _ in
            self?.notifyListeners("link", data: [:])
        }]
        // The lists scroll in boxes of the page's own, which the system's scroll to the top knows nothing of.
        observers.append(center.addObserver(forName: .capacitorStatusBarTapped, object: nil, queue: .main) { [weak self] _ in
            self?.bridge?.triggerWindowJSEvent(eventName: "statusTap")
        })
        // A tapped notification or a pairing link opens something in the page, which a web page over it would hide.
        observers += [Notification.Name.hidePairLinkArrived, .hidePushOpenArrived].map { name in
            center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in self?.web?.dismiss(animated: true) }
        }
        // Capacitor tells the page that the app left the front and came back (`pause`, `resume`) only while the page's view
        // is in a window, which it is not under a web page.
        observers += [(UIApplication.didEnterBackgroundNotification, "pause"), (UIApplication.willEnterForegroundNotification, "resume")].map { name, event in
            center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                guard let self, self.web != nil, self.bridge?.viewController?.viewIfLoaded?.window == nil else { return }
                self.bridge?.triggerDocumentJSEvent(eventName: event)
            }
        }
    }

    deinit {
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
    }

    @objc func info(_ call: CAPPluginCall) {
        let bundle = Bundle.main
        call.resolve([
            "version": bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "",
            "build": bundle.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "",
        ])
    }

    @objc func takeLink(_ call: CAPPluginCall) {
        if let link = inbox.take() { call.resolve(["link": link]) } else { call.resolve([:]) }
    }

    @objc func appearance(_ call: CAPPluginCall) {
        let style: UIUserInterfaceStyle
        switch call.getString("scheme") {
        case "dark": style = .dark
        case "light": style = .light
        case "system": style = .unspecified
        default: call.reject("invalid_scheme", "invalid_scheme"); return
        }
        DispatchQueue.main.async { [weak self] in
            self?.bridge?.viewController?.overrideUserInterfaceStyle = style
            call.resolve()
        }
    }

    /// One light tap under the finger; iOS makes none where the person turned them off.
    @objc func tapFelt(_ call: CAPPluginCall) {
        DispatchQueue.main.async {
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
            call.resolve()
        }
    }

    /// What goes with the keyboard if it comes or goes now, told as a finger comes down: `sheet`, or `from` and `under`; neither, nothing.
    @objc func ride(_ call: CAPPluginCall) {
        let riding: ShellViewController.Riding?
        if call.getBool("sheet") == true {
            riding = .sheet
        } else if let under = call.getDouble("under"), let from = call.getDouble("from") {
            riding = .foot(under: under, from: from)
        } else {
            riding = nil
        }
        DispatchQueue.main.async { [weak self] in
            (self?.bridge?.viewController as? ShellViewController)?.riding = riding
            call.resolve()
        }
    }

    /// Opens an https page in Safari's own view over the app and answers once that view is up. Its Done button closes
    /// it, and the page underneath was never left. Rejects `refused_address` for an address `NavigationPolicy` does not
    /// let outside and `busy` while something already covers the page.
    @objc func openWeb(_ call: CAPPluginCall) {
        guard let url = call.getString("url").flatMap(URL.init(string:)), NavigationPolicy.opensOutside(url) else {
            call.reject("refused_address", "refused_address")
            return
        }
        DispatchQueue.main.async { [weak self] in
            guard let presenter = self?.bridge?.viewController, presenter.presentedViewController == nil else {
                call.reject("busy", "busy")
                return
            }
            let browser = SFSafariViewController(url: url)
            // A presented controller does not take its presenter's own style.
            browser.overrideUserInterfaceStyle = presenter.overrideUserInterfaceStyle
            self?.web = browser
            presenter.present(browser, animated: true) { call.resolve() }
        }
    }
}
