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
    /// The most records one read returns: the paired computers' (`PushKeychain.maxItems`) with room for those a failed
    /// delete or an extension's write racing a computer's removal left behind, which the app's next `prune` removes.
    public static let maxRecords = PushKeychain.maxItems * 4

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

    /// Every computer's count, by room, at most `maxRecords` of them.
    public func all() throws -> [String: Int] {
        var query = base(nil)
        query[kSecReturnAttributes as String] = true
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = Self.maxRecords
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return [:] }
        guard status == errSecSuccess, let rows = result as? [[String: Any]] else { throw PushKeychainError.status(status) }
        var counts: [String: Int] = [:]
        for row in rows {
            guard let room = row[kSecAttrAccount as String] as? String, let data = row[kSecValueData as String] as? Data,
                  let count = Int(String(decoding: data, as: UTF8.self)) else { continue }
            counts[room] = count
        }
        return counts
    }

    /// Removes the counts of computers not in `rooms`, those whose notices this phone opens, up to `maxRecords` at a
    /// time: what a failed delete or a late write left behind goes the next time the app sets the number. Returns how many went.
    @discardableResult
    public func prune(keeping rooms: [String]) throws -> Int {
        var query = base(nil)
        query[kSecReturnAttributes as String] = true
        query[kSecMatchLimit as String] = Self.maxRecords
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return 0 }
        guard status == errSecSuccess, let rows = result as? [[String: Any]] else { throw PushKeychainError.status(status) }
        let kept = Set(rooms)
        let stale = rows.compactMap { $0[kSecAttrAccount as String] as? String }.filter { !kept.contains($0) }
        for room in stale { try remove(room: room) }
        return stale.count
    }

    /// The icon number: the counts of the computers in `rooms` (those whose notices this phone opens) added; a computer
    /// removed from the phone, whose count may outlive its key by a failed delete, adds nothing.
    public static func total(_ counts: [String: Int], rooms: [String]) -> Int {
        min(Set(rooms).reduce(0) { $0 + (counts[$1] ?? 0) }, maxCount)
    }
}
