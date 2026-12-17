import Foundation

/// Persists user IME preferences in `UserDefaults` (supports standard or App Group suite).
public final class ChinglishPreferences {
    private enum Keys {
        static let toneMode = "ck.toneMode"
        static let enabledSources = "ck.enabledSources"
        static let fullWidthPunct = "ck.fullWidthPunct"
    }

    private let defaults: UserDefaults

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
    }

    public var toneMode: ToneInputMode {
        get {
            guard defaults.object(forKey: Keys.toneMode) != nil else {
                return .qwertyStrictDigitSelect
            }
            let raw = UInt8(clamping: defaults.integer(forKey: Keys.toneMode))
            return ToneInputMode(rawValue: raw) ?? .qwertyStrictDigitSelect
        }
        set {
            defaults.set(Int(newValue.rawValue), forKey: Keys.toneMode)
        }
    }

    public var enabledSources: SourceMask {
        get {
            guard defaults.object(forKey: Keys.enabledSources) != nil else {
                return .all
            }
            let raw = UInt8(clamping: defaults.integer(forKey: Keys.enabledSources))
            let mask = SourceMask(rawValue: raw & SourceMask.all.rawValue)
            return mask.isEmpty ? .all : mask
        }
        set {
            let clamped = newValue.isEmpty ? SourceMask.all : newValue
            defaults.set(Int(clamped.rawValue), forKey: Keys.enabledSources)
        }
    }

    public var fullWidthPunct: Bool {
        get {
            guard defaults.object(forKey: Keys.fullWidthPunct) != nil else {
                return true
            }
            return defaults.bool(forKey: Keys.fullWidthPunct)
        }
        set {
            defaults.set(newValue, forKey: Keys.fullWidthPunct)
        }
    }
}
