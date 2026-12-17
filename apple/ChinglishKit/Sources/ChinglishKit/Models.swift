import Foundation

public enum ToneInputMode: UInt8, Codable, CaseIterable, Sendable {
    case disabled = 0
    case qwertyAndContextDigits = 1
    case qwertyStrictDigitSelect = 2

    public var displayName: String {
        switch self {
        case .qwertyStrictDigitSelect:
            return "QWERTY Tones (1-9 Select)"
        case .qwertyAndContextDigits:
            return "QWERTY + Context 1-6"
        case .disabled:
            return "1-6 Tones Only (No QWERTY)"
        }
    }
}

public struct SourceMask: OptionSet, Codable, Sendable {
    public let rawValue: UInt8

    public init(rawValue: UInt8) {
        self.rawValue = rawValue
    }

    public static let english = SourceMask(rawValue: 1 << 0)
    public static let cangjie = SourceMask(rawValue: 1 << 1)
    public static let cantonese = SourceMask(rawValue: 1 << 2)
    public static let all: SourceMask = [.english, .cangjie, .cantonese]
}

public struct Candidate: Codable, Equatable, Sendable {
    public let outputId: UInt32
    public let text: String
    public let sources: UInt8
    public let matchedKey: String
    public let hint: String
    public let score: UInt64
    public let exact: Bool

    enum CodingKeys: String, CodingKey {
        case outputId = "output_id"
        case text
        case sources
        case matchedKey = "matched_key"
        case hint
        case score
        case exact
    }

    public var sourceMask: SourceMask {
        SourceMask(rawValue: sources)
    }

    public var sourceLabel: String {
        var tags: [String] = []
        if sourceMask.contains(.english) { tags.append("EN") }
        if sourceMask.contains(.cangjie) { tags.append("倉") }
        if sourceMask.contains(.cantonese) { tags.append("粵") }
        return tags.joined(separator: "·")
    }
}

public struct CompositionState: Codable, Equatable, Sendable {
    public let rawInput: String
    public let page: Int
    public let totalPages: Int
    public let highlighted: Int
    public let candidates: [Candidate]
    public let enabled: Bool
    public let toneMode: UInt8
    public let enabledSources: UInt8
    public let fullWidthPunct: Bool

    enum CodingKeys: String, CodingKey {
        case rawInput = "raw_input"
        case page
        case totalPages = "total_pages"
        case highlighted
        case candidates
        case enabled
        case toneMode = "tone_mode"
        case enabledSources = "enabled_sources"
        case fullWidthPunct = "full_width_punct"
    }

    public var toneInputMode: ToneInputMode {
        ToneInputMode(rawValue: toneMode) ?? .qwertyStrictDigitSelect
    }

    public var sourceMask: SourceMask {
        SourceMask(rawValue: enabledSources)
    }
}

public enum KeyAction: Equatable, Sendable {
    case passThrough
    case commit(String)
    case update(CompositionState)
}

struct RawKeyAction: Decodable {
    let type: String
    let text: String?
    let state: CompositionState?

    func toKeyAction() -> KeyAction {
        switch type {
        case "commit":
            return .commit(text ?? "")
        case "update":
            if let state {
                return .update(state)
            }
            return .passThrough
        default:
            return .passThrough
        }
    }
}
