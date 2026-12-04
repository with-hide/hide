import Foundation

/// What hided sends the phone about one line of 내 차례, as `push::payload` builds it (`hided/src/mobile/push.rs`), read for
/// the parts a notification uses: what it shows, what a tap opens, which of its computer's notices still stand
/// (`notice_state`) or, from a computer that does not say, the tags of the notices it closes (`clear`), and how many lines
/// 내 차례 has (`needs_you_lines`, for the icon number). The rest of the JSON (the subject) is not kept. A notice
/// about the computer itself, such as a new phone paired with it, names no agent: its device and pane are both empty,
/// never one. Several lines that came at once are one notice (`kind` `list`, `count` lines), which opens 내 차례.
public struct Notice: Equatable {
    public let title: String
    public let state: String
    public let statusCode: String?
    public let detail: String?
    public let place: String
    public let tag: String
    public let deviceId: String
    public let paneId: String
    public let room: String
    /// The tags of this computer's notices whose lines left 내 차례 since its last notice: closed when this one arrives.
    public let clear: [String]
    /// How many lines this notice stands for: one, or the count of a batch (`kind` `list`).
    public let count: Int
    /// How many lines 내 차례 has on this computer as the notice left it; nil from a computer that does not say.
    public let needsYouLines: Int?
    /// The tags of this computer's notices that still stand as this one left it, and whether the set is whole; nil from a
    /// computer that does not say, whose notice closes by `clear`.
    public let standing: NoticeState?
    /// The largest notice the app reads: hided's own plaintext bound is 2,897 bytes (`push::MAX_APP_PLAINTEXT`).
    static let maxBytes = 4096

    /// The notice of the demo's sample question: the shape a real one has, for a computer that does not exist, so the
    /// title, the body and the category come from the same code (`body(words:)`, `NoticeCategory`) as a real notification's.
    public init(sampleTitle title: String, statusCode: String, state: String, detail: String, place: String) {
        self.title = title
        self.state = state
        self.statusCode = statusCode
        self.detail = detail
        self.place = place
        self.tag = "demo"
        self.deviceId = "demo"
        self.paneId = "demo"
        self.room = ""
        self.clear = []
        self.count = 1
        self.needsYouLines = nil
        self.standing = nil
    }

    public init?(json: Data) {
        guard json.count <= Self.maxBytes,
              let object = (try? JSONSerialization.jsonObject(with: json)) as? [String: Any],
              let title = object["title"] as? String, !title.isEmpty, title.count <= 512,
              let state = object["state"] as? String, state.count <= 64,
              let tag = object["tag"] as? String, !tag.isEmpty, tag.count <= 768,
              let deviceId = object["device_id"] as? String, deviceId.count <= 256,
              let paneId = object["pane_id"] as? String, paneId.count <= 512, deviceId.isEmpty == paneId.isEmpty,
              let room = object["room"] as? String, PushKeychain.isRoom(room) else { return nil }
        self.title = title
        self.state = state
        self.statusCode = (object["status_code"] as? String).flatMap { $0.count <= 64 ? $0 : nil }
        self.detail = (object["detail"] as? String).flatMap { $0.isEmpty || $0.count > 1024 ? nil : $0 }
        self.place = (object["place"] as? String).flatMap { $0.count <= 512 ? $0 : nil } ?? ""
        self.tag = tag
        self.deviceId = deviceId
        self.paneId = paneId
        self.room = room
        self.clear = ((object["clear"] as? [Any]) ?? []).compactMap { $0 as? String }.filter { !$0.isEmpty && $0.count <= 768 }
        let count = (object["kind"] as? String) == "list" ? object["count"] as? Int : nil
        self.count = count.map { max(1, $0) } ?? 1
        self.needsYouLines = (object["needs_you_lines"] as? Int).flatMap { $0 >= 0 ? $0 : nil }
        self.standing = NoticeState(object["notice_state"])
    }
}

/// What a computer says stands of its notices (`notice_state`): the tags that should still show, and whether that is all
/// of them (`complete`); a set it could not send whole closes nothing.
public struct NoticeState: Equatable {
    public let tags: Set<String>
    public let complete: Bool

    public init(tags: Set<String>, complete: Bool) {
        self.tags = tags
        self.complete = complete
    }

    /// The set in `value`, or nil when it is not one of the shape hided sends: a set the app cannot read closes as an
    /// older computer's notice does.
    init?(_ value: Any?) {
        guard let object = value as? [String: Any], let complete = object["complete"] as? Bool,
              let tags = object["tags"] as? [Any] else { return nil }
        let read = tags.compactMap { $0 as? String }.filter { !$0.isEmpty && $0.count <= 768 }
        guard read.count == tags.count else { return nil }
        self.init(tags: Set(read), complete: complete)
    }
}

/// The notification category the app registers and the extension names.
public enum NoticeCategory {
    /// A tap opens the conversation; all notices have no actions.
    public static let open = "hide.open"
}

/// The keys of the `userInfo` a decrypted notification carries: what a tap needs to find the agent,
/// and nothing the computer sent besides.
public enum NoticeInfo {
    public static let room = "room"
    public static let deviceId = "device_id"
    public static let paneId = "pane_id"

    public static func of(_ notice: Notice) -> [String: String] {
        [room: notice.room, deviceId: notice.deviceId, paneId: notice.paneId]
    }
}

public extension Notice {
    /// The title: the line's, or for several lines at once `내 차례 N건`, as the web app's worker and the desktop word it.
    func headline(words: NoticeWords) -> String {
        guard count > 1, let batch = words.table["notice_batch_title"] else { return title }
        return batch.replacingOccurrences(of: "{{count}}", with: String(count))
    }

    /// The body: the lead word, then the computer's sentence, then the project, as the web app's worker joins them; for
    /// several lines at once, `<first line> 외 N-1건`.
    func body(words: NoticeWords) -> String {
        if count > 1, let batch = words.table["notice_batch_body"] {
            return batch.replacingOccurrences(of: "{{first}}", with: title).replacingOccurrences(of: "{{rest}}", with: String(count - 1))
        }
        return [words.lead(statusCode: statusCode, state: state), detail, place.isEmpty ? nil : place]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }
}
