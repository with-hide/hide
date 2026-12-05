import Foundation
import Security

/// How many lines each computer's 내 차례 had when this phone last heard: from a notice as it arrives
/// (`needs_you_lines`) and from the computer's list when the app opens. The app's icon number is their sum over the
/// computers whose notices this phone opens, so one computer's count never replaces another's. Keychain items in the
/// group the app and its notification extension share (they share no other storage), readable after the first unlock
/// since boot, never synchronized.
///
/// The cap is the Keychain's own: an item's account is one of `maxRecords` slot names, which the Keychain keeps unique,
/// and the computer it counts for is its label. A new count is added into a free slot, and an add into a slot the other
/// process took meanwhile is refused by the Keychain itself, so the app and the extension, which write from two
/// processes with no lock between them, can never keep more than `maxRecords` counts, whatever delete fails or whichever
/// writer is cut short. Each computer's count is still read by its own label, never by walking the others, and no pass
/// reads or removes more than `maxRecords` names, so the extension's work stays bounded.
public final class NoticeCounts {
    public static let service = "me.grab.hide.ios.notice-counts"
    /// The service of the first form of this store (one item per computer, its room as the account, no cap), which only
    /// builds of main made: its items go in one delete each time a new count is added.
    static let firstFormService = "me.grab.hide.ios.notice-count"
    /// Above any count a person can read on an icon; a larger one from a computer is kept as this.
    static let maxCount = 9999
    /// Room for every computer a phone can pair (`PushKeychain.maxItems`) and as many records again that a computer
    /// left behind (a count written while it was being removed, a delete that failed), before a new count is refused.
    /// It is also the most names one cleanup pass reads and removes.
    public static let maxRecords = PushKeychain.maxItems * 2
    private let accessGroup: String?
    private let itemService: String
    private let addItem: (CFDictionary) -> OSStatus
    private let deleteItem: (CFDictionary) -> OSStatus

    /// `add` and `delete` are Security's `SecItemAdd` and `SecItemDelete`; a test passes others to fail them or to land
    /// another writer's count in a slot between this write's read and its add.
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

    /// The account of the `index`th slot.
    public static func slot(_ index: Int) -> String { "slot-\(index)" }

    private func base(service: String? = nil) -> [String: Any] {
        var query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service ?? itemService,
            kSecAttrSynchronizable as String: kCFBooleanFalse as Any,
        ]
        if let accessGroup { query[kSecAttrAccessGroup as String] = accessGroup }
        return query
    }

    private func of(room: String) -> [String: Any] {
        var query = base()
        query[kSecAttrLabel as String] = room
        return query
    }

    /// Keeps `room`'s count: in place where it has one, else in a free slot. With every slot taken, the counts of
    /// computers not in `keeping` (those whose notices this phone opens) go first, and when no slot is free after that the
    /// write is refused (`PushKeychainError.tooMany`) and every count stays as it was.
    public func set(room: String, count: Int, keeping rooms: [String]) throws {
        guard PushKeychain.isRoom(room) else { throw PushKeychainError.invalidRoom }
        let data = Data(String(min(max(0, count), Self.maxCount)).utf8)
        // Every item of this room, so two that two writers added at once stay equal.
        let updated = SecItemUpdate(of(room: room) as CFDictionary, [kSecValueData as String: data] as CFDictionary)
        if updated == errSecSuccess { return }
        guard updated == errSecItemNotFound else { throw PushKeychainError.status(updated) }
        dropFirstForm()
        if try addIntoFreeSlot(room: room, data: data) { return }
        // A prune that fails, or fails partway, has removed only counts of computers not kept; the slots after it decide.
        _ = try? prune(keeping: rooms + [room])
        if try addIntoFreeSlot(room: room, data: data) { return }
        throw PushKeychainError.tooMany
    }

    /// Adds `room`'s count into the first slot not taken, trying the next one when the other process took it meanwhile;
    /// false when no slot is free.
    private func addIntoFreeSlot(room: String, data: Data) throws -> Bool {
        let taken = Set(try records().map(\.slot))
        for index in 0..<Self.maxRecords where !taken.contains(Self.slot(index)) {
            var add = base()
            add[kSecAttrAccount as String] = Self.slot(index)
            add[kSecAttrLabel as String] = room
            add[kSecValueData as String] = data
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            let added = addItem(add as CFDictionary)
            if added == errSecSuccess { return true }
            guard added == errSecDuplicateItem else { throw PushKeychainError.status(added) }
        }
        return false
    }

    /// The first form's items, every one in one delete: a failure leaves them to the next new count and touches no count
    /// of this form.
    private func dropFirstForm() {
        guard itemService == Self.service else { return }
        _ = deleteItem(base(service: Self.firstFormService) as CFDictionary)
    }

    public func remove(room: String) throws {
        let status = deleteItem(of(room: room) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw PushKeychainError.status(status) }
    }

    /// One computer's count, read by its own label: none where it has not said one. However many counts others left
    /// behind, a paired computer's count is read whole.
    public func count(room: String) throws -> Int? {
        var query = of(room: room)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = result as? Data else { throw PushKeychainError.status(status) }
        return Int(String(decoding: data, as: UTF8.self))
    }

    /// The icon number for the computers in `rooms` (those whose notices this phone opens, at most
    /// `PushKeychain.maxItems`), each count read by its own label.
    public func total(rooms: [String]) throws -> Int {
        var counts: [String: Int] = [:]
        for room in Set(rooms) { counts[room] = try count(room: room) }
        return Self.total(counts, rooms: rooms)
    }

    /// The rooms that have a count kept, read by name only: at most `maxRecords`, as many as there are slots.
    public func rooms() throws -> [String] {
        try records().map(\.room)
    }

    /// Each kept count's slot and room, by name only, at most `maxRecords` of them.
    private func records() throws -> [(slot: String, room: String)] {
        var query = base()
        query[kSecReturnAttributes as String] = true
        query[kSecMatchLimit as String] = Self.maxRecords
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound { return [] }
        guard status == errSecSuccess, let rows = result as? [[String: Any]] else { throw PushKeychainError.status(status) }
        return rows.compactMap { row in
            guard let slot = row[kSecAttrAccount as String] as? String else { return nil }
            return (slot, row[kSecAttrLabel as String] as? String ?? "")
        }
    }

    /// Removes the counts of computers not in `rooms`, those whose notices this phone opens, among the at most
    /// `maxRecords` names one read returns; what a failed or interrupted pass leaves goes with a later one, and no count
    /// of a paired computer depends on it. Returns how many went.
    @discardableResult
    public func prune(keeping rooms: [String]) throws -> Int {
        let kept = Set(rooms)
        let stale = try records().filter { !kept.contains($0.room) }
        for record in stale {
            var query = base()
            query[kSecAttrAccount as String] = record.slot
            let status = deleteItem(query as CFDictionary)
            guard status == errSecSuccess || status == errSecItemNotFound else { throw PushKeychainError.status(status) }
        }
        return stale.count
    }

    /// The icon number: the counts of the computers in `rooms` (those whose notices this phone opens) added; a computer
    /// removed from the phone, whose count may outlive its key by a failed delete, adds nothing.
    public static func total(_ counts: [String: Int], rooms: [String]) -> Int {
        min(Set(rooms).reduce(0) { $0 + (counts[$1] ?? 0) }, maxCount)
    }
}
