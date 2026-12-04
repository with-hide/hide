import Foundation

/// A notification the phone shows now, as the cleanup reads it: its identifier, and the computer (`room`) and the line
/// (`tag`) the extension wrote into it. The fixed text of a notice the phone could not open names neither.
public struct DeliveredNotice: Equatable {
    public let identifier: String
    public let room: String?
    public let tag: String

    public init(identifier: String, room: String?, tag: String) {
        self.identifier = identifier
        self.room = room
        self.tag = tag
    }
}

/// Which delivered notifications close: those of one computer whose lines left its 내 차례. A computer names only its own
/// notices, whether in the tags a notice carries (`clear`) or in its list when the app opens, so the same tag of another
/// computer (two computers' missions can share an id) is never closed, nor a notice that names no computer.
public enum NoticeCleanup {
    public static func identifiers(of delivered: [DeliveredNotice], room: String, closing tags: [String]) -> [String] {
        let closing = Set(tags)
        return delivered.filter { $0.room == room && closing.contains($0.tag) }.map(\.identifier)
    }

    /// What closes as `notice` arrives. With its computer's whole set of what stands (`notice_state` complete), every
    /// notice of that computer that is a line's and not in the set; with a set it could not send whole, nothing; from a
    /// computer that sends no set, the tags its `clear` names. A notice that is no line's (a new phone's) never closes here.
    public static func identifiers(of delivered: [DeliveredNotice], arriving notice: Notice) -> [String] {
        guard let standing = notice.standing else {
            return identifiers(of: delivered, room: notice.room, closing: notice.clear)
        }
        guard standing.complete else { return [] }
        return delivered.filter { $0.room == notice.room && isLine($0.tag) && $0.tag != notice.tag && !standing.tags.contains($0.tag) }
            .map(\.identifier)
    }

    /// Whether `tag` is a line of 내 차례's, `device|pane` with both parts, as the page reads it (`openKey`).
    public static func isLine(_ tag: String) -> Bool {
        guard let bar = tag.firstIndex(of: "|") else { return false }
        return bar != tag.startIndex && tag.index(after: bar) != tag.endIndex
    }
}

#if canImport(UserNotifications)
import UserNotifications

public extension DeliveredNotice {
    /// A delivered notification as the extension wrote it: the line's tag in its thread, the computer in its `userInfo`.
    init(_ notification: UNNotification) {
        let content = notification.request.content
        self.init(identifier: notification.request.identifier, room: content.userInfo[NoticeInfo.room] as? String, tag: content.threadIdentifier)
    }
}
#endif
