import Capacitor
import Foundation
import UIKit
import UserNotifications
import HidePushCore

/// The web app's way to the app's notifications: whether they are allowed, turning them on for one computer, and
/// removing a computer's key. There is no call that reads a private key, sends an action or takes a key of the caller's
/// own, and a frame that is not the app's main frame never reaches this class (`BridgeGate`). A tap on a notification
/// reaches the page as `takeOpen`, so the person answers in the conversation. Once a computer's list has arrived the page
/// reads what this phone shows (`notices`) and settles that computer's notices (`settle`): those whose lines left its
/// 내 차례 close, and its count sets the icon number with every other computer's (mission-126).
@objc(HidePushPlugin)
open class HidePushPlugin: CAPPlugin, CAPBridgedPlugin {
    public let identifier = "HidePushPlugin"
    public let jsName = "HidePush"
    public let pluginMethods: [CAPPluginMethod] = [
        CAPPluginMethod(name: "state", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "enable", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "registration", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "forget", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "takeOpen", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "demoSample", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "openSettings", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "notices", returnType: CAPPluginReturnPromise),
        CAPPluginMethod(name: "settle", returnType: CAPPluginReturnPromise),
    ]

    /// What the app asks iOS for: the banner, its sound, and the icon number, which is 내 차례's count.
    static let options: UNAuthorizationOptions = [.alert, .sound, .badge]

    private let keychain: PushKeychain
    private let counts: NoticeCounts
    private let token: PushToken
    private let inbox: PushOpenInbox
    private let center: () -> UNUserNotificationCenter
    private let defaults: UserDefaults
    private var observer: NSObjectProtocol?

    public override init() {
        keychain = PushKeychain(accessGroup: PushKeychain.sharedAccessGroup())
        counts = NoticeCounts(accessGroup: PushKeychain.sharedAccessGroup())
        token = .shared
        inbox = .shared
        center = { UNUserNotificationCenter.current() }
        defaults = .standard
        super.init()
    }

    public init(keychain: PushKeychain, counts: NoticeCounts, token: PushToken, inbox: PushOpenInbox, center: @escaping () -> UNUserNotificationCenter, defaults: UserDefaults = .standard) {
        self.keychain = keychain
        self.counts = counts
        self.token = token
        self.inbox = inbox
        self.center = center
        self.defaults = defaults
        super.init()
    }

    open override func load() {
        // Upgrade cleanup: this app no longer reads failed notification replies. Do not leave their text in
        // the Keychain after deleting its reader; the pairing and push-key services are separate and stay intact.
        do {
            try PairingKeychain(service: "me.grab.hide.ios.held-reply", accessGroup: PairingKeychain.ownAccessGroup()).removeAll()
            UserDefaults.standard.removeObject(forKey: "me.grab.hide.ios.reply-ledger.v1")
        } catch { CAPLog.print("notification reply storage cleanup failed") }
        // The event carries no target: the page asks for it with `takeOpen`.
        observer = NotificationCenter.default.addObserver(forName: .hidePushOpenArrived, object: inbox, queue: .main) { [weak self] _ in
            self?.notifyListeners("open", data: [:])
        }
    }

    deinit {
        if let observer { NotificationCenter.default.removeObserver(observer) }
    }

    private func fail(_ call: CAPPluginCall, _ code: String) { call.reject(code, code) }

    private func room(_ call: CAPPluginCall) -> String? {
        guard let room = call.getString("room"), PushKeychain.isRoom(room) else { fail(call, "invalid_room"); return nil }
        return room
    }

    /// `unknown` before the person has been asked, `denied` after a refusal, `granted` otherwise.
    static func permission(_ settings: UNNotificationSettings) -> String {
        switch settings.authorizationStatus {
        case .notDetermined: return "unknown"
        case .denied: return "denied"
        default: return "granted"
        }
    }

    @objc func state(_ call: CAPPluginCall) {
        center().getNotificationSettings { call.resolve(["permission": Self.permission($0)]) }
    }

    /// Turns notifications on for one computer: asks the system for permission only now (this is called from the person's
    /// tap), registers with Apple, makes the computer's key and answers with what the computer needs to encrypt for it.
    @objc func enable(_ call: CAPPluginCall) {
        guard let room = room(call) else { return }
        let center = center()
        center.getNotificationSettings { [weak self] settings in
            guard let self else { return }
            let proceed = { (granted: Bool) in
                guard granted else { self.fail(call, "denied"); return }
                self.registration(room: room, create: true, call: call)
            }
            switch settings.authorizationStatus {
            case .notDetermined:
                // The first question asks for the number with the banner: no later one asks again.
                self.defaults.set(Self.numberRequest, forKey: Self.numberAsked)
                center.requestAuthorization(options: Self.options) { granted, _ in proceed(granted) }
            case .denied:
                proceed(false)
            default:
                self.askForTheNumber(settings, center: center)
                proceed(true)
            }
        }
    }

    /// Where the app keeps which request for the icon number it made (`numberRequest`), so an install that allowed
    /// notifications before the app asked for the number asks once, and a person's later choice is never asked over.
    static let numberAsked = "me.grab.hide.notice-number-asked"
    static let numberRequest = 1

    /// Whether an app that already allowed notifications asks again, for the icon number: once (`asked` is the request it
    /// made last), only while notifications are allowed, and not when the number is on. Whether an alert-only grant reads
    /// as a number that is off or as none at all is iOS's; both ask.
    static func asksForTheNumber(status: UNAuthorizationStatus, number: UNNotificationSetting, asked: Int) -> Bool {
        asked < numberRequest && (status == .authorized || status == .provisional || status == .ephemeral) && number != .enabled
    }

    /// Asks for the number once when this app's permission was given without it, and remembers it asked. iOS shows no
    /// question once the person has answered one; what it grants is its own, and Settings > Hide > Notifications keeps the
    /// person's switch.
    private func askForTheNumber(_ settings: UNNotificationSettings, center: UNUserNotificationCenter) {
        guard Self.asksForTheNumber(status: settings.authorizationStatus, number: settings.badgeSetting, asked: defaults.integer(forKey: Self.numberAsked)) else { return }
        defaults.set(Self.numberRequest, forKey: Self.numberAsked)
        center.requestAuthorization(options: Self.options) { _, _ in }
    }

    /// The registration to send again on a start or when Apple changed the token: only for a computer whose key exists and
    /// only while the system still allows notifications. Nothing is created here.
    @objc func registration(_ call: CAPPluginCall) {
        guard let room = room(call) else { return }
        center().getNotificationSettings { [weak self] settings in
            guard let self, Self.permission(settings) == "granted", (try? self.keychain.read(room: room)) != nil else {
                call.resolve(["found": false])
                return
            }
            self.askForTheNumber(settings, center: self.center())
            self.registration(room: room, create: false, call: call)
        }
    }

    private func registration(room: String, create: Bool, call: CAPPluginCall) {
        token.request { [weak self] result in
            guard let self else { return }
            switch result {
            case .failure(let failure):
                self.fail(call, failure == .timedOut ? "token_timeout" : "token_unavailable")
            case .success(let hex):
                do {
                    guard let key = try (create ? self.keychain.read(room: room) ?? self.keychain.create(room: room) : self.keychain.read(room: room)) else {
                        call.resolve(["found": false])
                        return
                    }
                    call.resolve([
                        "found": true, "token": hex, "environment": PushEnvironment.current,
                        "p256dh": Base64URL.encode(key.publicKey), "auth": Base64URL.encode(key.auth),
                    ])
                } catch { self.fail(call, (error as? PushKeychainError)?.code ?? "keychain_failed") }
            }
        }
    }

    /// Deletes a computer's key: its notices open no more. Called after the unregister was sent, or without it when the
    /// computer could not be reached.
    @objc func forget(_ call: CAPPluginCall) {
        guard let room = room(call) else { return }
        do {
            try keychain.remove(room: room)
            // A key list that cannot be read is not "none left": nothing is unregistered on a guess.
            if let left = try? keychain.all().count { PushToken.shared.keysChanged(remaining: left) }
            // Its count leaves the icon number with it; a count that outlives its key adds nothing (`NoticeCounts.total`).
            try? counts.remove(room: room)
            showNumber()
            call.resolve()
        } catch { fail(call, (error as? PushKeychainError)?.code ?? "keychain_failed") }
    }

    @objc func takeOpen(_ call: CAPPluginCall) {
        guard let target = inbox.take() else { call.resolve([:]); return }
        call.resolve(["room": target.room, "device_id": target.deviceId, "pane_id": target.paneId])
    }

    /// A local notification for the demo mode: no token, no key, no network. It is worded and categorised by the same
    /// `Notice` code as a real question (the agent's title, then the status word, the sentence and the project).
    /// A tap opens the app; no computer is contacted.
    @objc func demoSample(_ call: CAPPluginCall) {
        let center = center()
        let words = call.getObject("words") ?? [:]
        let send = { (granted: Bool) in
            guard granted else { self.fail(call, "denied"); return }
            let text = { (key: String) in (words[key] as? String).map { String($0.prefix(200)) } ?? "" }
            let notice = Notice(sampleTitle: text("title"), statusCode: text("status_code"), state: text("state"), detail: text("detail"), place: text("place"))
            let content = UNMutableNotificationContent()
            content.title = notice.title
            content.body = notice.body(words: .current)
            content.categoryIdentifier = NoticeCategory.open
            content.userInfo = [:]
            let request = UNNotificationRequest(identifier: "hide.demo.sample", content: content, trigger: UNTimeIntervalNotificationTrigger(timeInterval: 2, repeats: false))
            center.add(request) { error in
                if error == nil { call.resolve() } else { self.fail(call, "notification_failed") }
            }
        }
        center.getNotificationSettings { settings in
            switch settings.authorizationStatus {
            case .notDetermined: center.requestAuthorization(options: Self.options) { granted, _ in send(granted) }
            case .denied: send(false)
            default: send(true)
            }
        }
    }

    /// The notices this phone shows of the computers whose notices it opens, each with its computer and line, and those
    /// computers: the page asks each of them for its list and closes what left it (`settle`).
    @objc func notices(_ call: CAPPluginCall) {
        guard let rooms = try? keychain.rooms() else { fail(call, "keychain_failed"); return }
        center().getDeliveredNotifications { shown in
            let delivered = shown.map(DeliveredNotice.init).compactMap { notice -> [String: String]? in
                guard let room = notice.room, rooms.contains(room), !notice.tag.isEmpty else { return nil }
                return ["room": room, "tag": notice.tag]
            }
            call.resolve(["rooms": rooms, "delivered": delivered])
        }
    }

    /// One computer's list has arrived: its notices the page names (`close`, the tags whose lines left its 내 차례) close,
    /// never another computer's, and its 내 차례 count (`count`) joins the icon number.
    @objc func settle(_ call: CAPPluginCall) {
        guard let room = room(call) else { return }
        let close = (call.getArray("close") ?? []).compactMap { $0 as? String }.filter { !$0.isEmpty && $0.count <= 768 }
        // No count where the page could not count 내 차례: the number keeps what it had.
        let count = call.getInt("count")
        if let count, count < 0 { fail(call, "invalid_count"); return }
        let center = center()
        center.getDeliveredNotifications { [weak self] shown in
            guard let self else { return }
            let ids = NoticeCleanup.identifiers(of: shown.map(DeliveredNotice.init), room: room, closing: close)
            if !ids.isEmpty { center.removeDeliveredNotifications(withIdentifiers: ids) }
            // Only a computer whose notices this phone opens counts.
            if let count, (try? self.keychain.read(room: room)) != nil { try? self.counts.set(room: room, count: count) }
            self.showNumber()
            call.resolve(["closed": ids.count])
        }
    }

    /// Sets the icon number to every computer's 내 차례 count added. With the number not allowed, iOS draws none.
    private func showNumber() {
        guard let rooms = try? keychain.rooms() else { return }
        // The counts of computers no longer paired go, so the records stay as few as the computers; the number reads each
        // paired computer's own and does not wait on it.
        do { try counts.prune(keeping: rooms) } catch { CAPLog.print("notice count cleanup failed") }
        guard let number = try? counts.total(rooms: rooms) else { return }
        if #available(iOS 16.0, *) {
            center().setBadgeCount(number) { _ in }
        } else {
            DispatchQueue.main.async { UIApplication.shared.applicationIconBadgeNumber = number }
        }
    }

    /// This app's page in iOS Settings, where a refused permission is turned on again. It opens that page only: no address
    /// comes from the caller.
    @objc func openSettings(_ call: CAPPluginCall) {
        DispatchQueue.main.async {
            guard let url = URL(string: UIApplication.openSettingsURLString) else { self.fail(call, "settings_unavailable"); return }
            UIApplication.shared.open(url) { opened in
                if opened { call.resolve() } else { self.fail(call, "settings_unavailable") }
            }
        }
    }

}
