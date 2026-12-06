import Foundation
import Security

/// How many lines each computer's 내 차례 had when this phone last heard: from a notice as it arrives
/// (`needs_you_lines`) and from the computer's list when the app opens. The app's icon number is their sum over the
/// computers whose notices this phone opens, so one computer's count never replaces another's. One Keychain item per
/// computer, in the group the app and its notification extension share (they share no other storage), readable after
/// the first unlock since boot, never synchronized.
/// The cap counts records, one per computer. The app and its notification extension add from two processes with no lock
/// between them, so the store holds at most `maxRecords` plus one per writer adding at the same moment (33 with the two
/// of them); the next new record past that prunes first and is refused if the records are still at the cap. A delete
/// that fails never adds a record, so it cannot pass that bound. No pass over the records reads or removes more names
/// than `maxRecords`, so the extension's work stays bounded whatever cleanup failed or was cut short before it.
public final class NoticeCounts {
    public static let service = "me.grab.hide.ios.notice-count"
    /// Above any count a person can read on an icon; a larger one from a computer is kept as this.
    static let maxCount = 9999
    /// Room for every computer a phone can pair (`PushKeychain.maxItems`) and as many records again that a computer
    /// left behind (a count written while it was being removed, a delete that failed), before a new record is refused.
    /// It is also the most names one cleanup pass reads and removes.
    public static let maxRecords = PushKeychain.maxItems * 2
    private let accessGroup: String?
    private let itemService: String
    private let addItem: (CFDictionary) -> OSStatus
    private let deleteItem: (CFDictionary) -> OSStatus

    /// `add` and `delete` are Security's `SecItemAdd` and `SecItemDelete`; a test passes others to fail them or to land
    /// another writer's record between this write's check and its add.
    public init(
        accessGroup: String?,
        service: String = NoticeCounts.service,
        add: @escaping (CFDictionary) -> OSStatus = { SecItemAdd($0, nil) },
        delete: @escaping (CFDictionary) -> OSStatus = SecItemDelete
    ) {
        self.accessGroup = accessGroup
        itemService = service
        addItem = add
        deleteItem = delete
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

    /// Keeps `room`'s count. A computer that has none yet adds a record; at `maxRecords` the counts of computers not in
    /// `keeping` (those whose notices this phone opens) go first, and when the records are still at the cap the write is
    /// refused (`PushKeychainError.tooMany`) and every count stays as it was. When the other writer adds the same
    /// computer's first record between this write's update and its add, the add finds it there and this count is written
    /// into it, so the later of the two stays.
    public func set(room: String, count: Int, keeping rooms: [String]) throws {
        guard PushKeychain.isRoom(room) else { throw PushKeychainError.invalidRoom }
        let data = Data(String(min(max(0, count), Self.maxCount)).utf8)
        let updated = SecItemUpdate(base(room) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if updated == errSecSuccess { return }
        guard updated == errSecItemNotFound else { throw PushKeychainError.status(updated) }
        if try self.rooms().count >= Self.maxRecords {
            // A prune that fails partway has removed only counts of computers not kept; the count below decides.
            _ = try? prune(keeping: rooms + [room])
            if try self.rooms().count >= Self.maxRecords { throw PushKeychainError.tooMany }
        }
        var add = base(room)
        add[kSecValueData as String] = data
        add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let added = addItem(add as CFDictionary)
        if added == errSecDuplicateItem {
            let rewritten = SecItemUpdate(base(room) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
            guard rewritten == errSecSuccess else { throw PushKeychainError.status(rewritten) }
            return
        }
        guard added == errSecSuccess else { throw PushKeychainError.status(added) }
    }

    public func remove(room: String) throws {
        let status = deleteItem(base(room) as CFDictionary)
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

    /// The rooms that have a count kept, read by name only and at most `maxRecords` of them.
    public func rooms() throws -> [String] {
        var query = base(nil)
        query[kSecReturnAttributes as String] = true
        query[kSecMatchLimit as String] = Self.maxRecords
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return [] }
        guard status == errSecSuccess, let rows = result as? [[String: Any]] else { throw PushKeychainError.status(status) }
        return rows.compactMap { $0[kSecAttrAccount as String] as? String }
    }

    /// Removes the counts of computers not in `rooms`, those whose notices this phone opens, among the at most
    /// `maxRecords` names one read returns; what a pass leaves, or a failed or interrupted one, goes with a later pass, and
    /// no count of a paired computer depends on it. Returns how many went.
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
