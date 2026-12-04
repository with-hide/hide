import Foundation
import Security

/// How many lines each computer's 내 차례 had when this phone last heard: from a notice as it arrives
/// (`needs_you_lines`) and from the computer's list when the app opens. The app's icon number is their sum over the
/// computers whose notices this phone opens, so one computer's count never replaces another's. One Keychain item per
/// computer, in the group the app and its notification extension share (they share no other storage), readable after
/// the first unlock since boot, never synchronized.
public final class NoticeCounts {
    public static let service = "me.grab.hide.ios.notice-count"
    /// Above any count a person can read on an icon; a larger one from a computer is kept as this.
    static let maxCount = 9999
    private let accessGroup: String?
    private let itemService: String

    public init(accessGroup: String?, service: String = NoticeCounts.service) {
        self.accessGroup = accessGroup
        itemService = service
    }

    private func base(_ room: String?) -> [String: Any] {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: itemService,
            kSecAttrSynchronizable as String: kCFBooleanFalse as Any,
        ]
        if let accessGroup { query[kSecAttrAccessGroup as String] = accessGroup }
        if let room { query[kSecAttrAccount as String] = room }
        return query
    }

    public func set(room: String, count: Int) throws {
        guard PushKeychain.isRoom(room) else { throw PushKeychainError.invalidRoom }
        let data = Data(String(min(max(0, count), Self.maxCount)).utf8)
        let updated = SecItemUpdate(base(room) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if updated == errSecSuccess { return }
        guard updated == errSecItemNotFound else { throw PushKeychainError.status(updated) }
        var add = base(room)
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let added = SecItemAdd(add as CFDictionary, nil)
        guard added == errSecSuccess else { throw PushKeychainError.status(added) }
    }

    public func remove(room: String) throws {
        let status = SecItemDelete(base(room) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw PushKeychainError.status(status) }
    }

    /// One computer's count, read by its own key: none where it has not said one. However many records others left
    /// behind, a paired computer's count is read whole.
    public func count(room: String) throws -> Int? {
        var query = base(room)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = result as? Data else { throw PushKeychainError.status(status) }
        return Int(String(decoding: data, as: UTF8.self))
    }

    /// The icon number for the computers in `rooms` (those whose notices this phone opens, at most
    /// `PushKeychain.maxItems`), each count read by its own key.
    public func total(rooms: [String]) throws -> Int {
        var counts: [String: Int] = [:]
        for room in Set(rooms) { counts[room] = try count(room: room) }
        return Self.total(counts, rooms: rooms)
    }

    /// The rooms that have a count kept, read by name only.
    public func rooms() throws -> [String] {
        var query = base(nil)
        query[kSecReturnAttributes as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitAll
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return [] }
        guard status == errSecSuccess, let rows = result as? [[String: Any]] else { throw PushKeychainError.status(status) }
        return rows.compactMap { $0[kSecAttrAccount as String] as? String }
    }

    /// Removes the counts of computers not in `rooms`, those whose notices this phone opens. Every writer calls it after its
    /// write, so the records stay the paired computers' and those a write racing a computer's removal, or a failed delete,
    /// left since the last write; a failed prune leaves them to the next one, and no count of a paired computer depends on
    /// it. Returns how many went.
    @discardableResult
    public func prune(keeping rooms: [String]) throws -> Int {
        let kept = Set(rooms)
        let stale = try self.rooms().filter { !kept.contains($0) }
        for room in stale { try remove(room: room) }
        return stale.count
    }

    /// The icon number: the counts of the computers in `rooms` (those whose notices this phone opens) added; a computer
    /// removed from the phone, whose count may outlive its key by a failed delete, adds nothing.
    public static func total(_ counts: [String: Int], rooms: [String]) -> Int {
        min(Set(rooms).reduce(0) { $0 + (counts[$1] ?? 0) }, maxCount)
    }
}
