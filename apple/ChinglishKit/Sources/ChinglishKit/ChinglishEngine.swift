import Foundation
import CChinglish

public enum ChinglishError: Error, CustomStringConvertible {
    case invalidDictionary(String)
    case allocationFailed

    public var description: String {
        switch self {
        case .invalidDictionary(let msg):
            return "Invalid dictionary: \(msg)"
        case .allocationFailed:
            return "Failed to initialize native FFI handle"
        }
    }
}

/// Thread-safe wrapper over `CkEngine*`. Retains any memory-mapped `NSData` buffer
/// for the lifetime of the native engine so `.ckdict` reads stay zero-copy.
public final class ChinglishEngine {
    let handle: OpaquePointer
    private let mappedData: NSData?

    /// Opens a `.ckdict` file via `mmap` (`Data.mappedIfSafe`) with minimal dirty RAM.
    public init(dictionaryURL: URL) throws {
        let data = try NSData(contentsOf: dictionaryURL, options: [.mappedIfSafe])
        guard data.length > 0 else {
            throw ChinglishError.invalidDictionary("empty file at \(dictionaryURL.path)")
        }
        let ptr = data.bytes.assumingMemoryBound(to: UInt8.self)
        guard let engine = ck_engine_from_borrowed_bytes(ptr, data.length) else {
            throw ChinglishError.invalidDictionary("failed to parse \(dictionaryURL.path)")
        }
        self.mappedData = data
        self.handle = engine
    }

    /// Creates an engine by copying an in-memory `.ckdict` buffer.
    public init(copiedData data: Data) throws {
        guard !data.isEmpty else {
            throw ChinglishError.invalidDictionary("empty data")
        }
        let engine: OpaquePointer? = data.withUnsafeBytes { rawBuf in
            guard let base = rawBuf.baseAddress?.assumingMemoryBound(to: UInt8.self) else {
                return nil
            }
            return ck_engine_from_owned_bytes(base, data.count)
        }
        guard let engine else {
            throw ChinglishError.invalidDictionary("failed to parse copied bytes")
        }
        self.mappedData = nil
        self.handle = engine
    }

    deinit {
        ck_engine_free(handle)
        _ = mappedData
    }

    public func query(_ prefix: String, limit: UInt32 = 15) -> [Candidate] {
        let utf8 = Array(prefix.utf8)
        let cStr: UnsafeMutablePointer<CChar>? = utf8.withUnsafeBufferPointer { buf in
            guard let ptr = buf.baseAddress else { return nil }
            return ck_engine_query_json(handle, ptr, utf8.count, limit)
        }
        guard let cStr else { return [] }
        defer { ck_string_free(cStr) }
        let jsonData = Data(bytes: cStr, count: strlen(cStr))
        return (try? JSONDecoder().decode([Candidate].self, from: jsonData)) ?? []
    }
}

/// Stateful IME session wrapping `CkSession*` and retaining its parent `ChinglishEngine`.
public final class ChinglishSession {
    public let engine: ChinglishEngine
    private let handle: OpaquePointer
    private let decoder = JSONDecoder()

    public init(engine: ChinglishEngine) throws {
        guard let session = ck_session_new(engine.handle) else {
            throw ChinglishError.allocationFailed
        }
        self.engine = engine
        self.handle = session
    }

    deinit {
        ck_session_free(handle)
    }

    public func handleKey(
        _ key: String,
        shift: Bool = false,
        ctrl: Bool = false,
        alt: Bool = false,
        meta: Bool = false
    ) -> KeyAction {
        let utf8 = Array(key.utf8)
        let cStr: UnsafeMutablePointer<CChar>? = utf8.withUnsafeBufferPointer { buf in
            // Pass non-null dummy pointer if empty, though key is always non-empty here.
            let dummy: UInt8 = 0
            return withUnsafePointer(to: dummy) { dummyPtr in
                let ptr = buf.baseAddress ?? dummyPtr
                return ck_session_handle_key_json(handle, ptr, utf8.count, shift, ctrl, alt, meta)
            }
        }
        return decodeAction(cStr)
    }

    public func selectCandidate(at pageIndex: Int) -> KeyAction {
        guard pageIndex >= 0 else { return .passThrough }
        return decodeAction(ck_session_select_candidate_json(handle, pageIndex))
    }

    public func state() -> CompositionState? {
        guard let cStr = ck_session_state_json(handle) else { return nil }
        defer { ck_string_free(cStr) }
        let data = Data(bytes: cStr, count: strlen(cStr))
        return try? decoder.decode(CompositionState.self, from: data)
    }

    @discardableResult
    public func setToneMode(_ mode: ToneInputMode) -> Bool {
        ck_session_set_tone_mode(handle, mode.rawValue)
    }

    public func setEnabled(_ enabled: Bool) {
        ck_session_set_enabled(handle, enabled)
    }

    public func setSources(_ mask: SourceMask) {
        let clamped = mask.isEmpty ? SourceMask.all : mask
        ck_session_set_sources(handle, clamped.rawValue)
    }

    public func setFullWidthPunct(_ enabled: Bool) {
        ck_session_set_full_width_punct(handle, enabled)
    }

    public func reset() {
        ck_session_reset(handle)
    }

    public func apply(_ preferences: ChinglishPreferences) {
        setToneMode(preferences.toneMode)
        setSources(preferences.enabledSources)
        setFullWidthPunct(preferences.fullWidthPunct)
    }

    private func decodeAction(_ cStr: UnsafeMutablePointer<CChar>?) -> KeyAction {
        guard let cStr else { return .passThrough }
        defer { ck_string_free(cStr) }
        let data = Data(bytes: cStr, count: strlen(cStr))
        guard let raw = try? decoder.decode(RawKeyAction.self, from: data) else {
            return .passThrough
        }
        return raw.toKeyAction()
    }
}
