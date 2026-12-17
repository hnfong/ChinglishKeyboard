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
    case commitAndUpdate(String, CompositionState)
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
        case "commit_and_update":
            if let state {
                return .commitAndUpdate(text ?? "", state)
            }
            return .commit(text ?? "")
        default:
            return .passThrough
        }
    }
}

public enum CangjieRadicals {
    private static let table: [UInt8: Character] = [
        UInt8(ascii: "a"): "日", UInt8(ascii: "b"): "月", UInt8(ascii: "c"): "金",
        UInt8(ascii: "d"): "木", UInt8(ascii: "e"): "水", UInt8(ascii: "f"): "火",
        UInt8(ascii: "g"): "土", UInt8(ascii: "h"): "竹", UInt8(ascii: "i"): "戈",
        UInt8(ascii: "j"): "十", UInt8(ascii: "k"): "大", UInt8(ascii: "l"): "中",
        UInt8(ascii: "m"): "一", UInt8(ascii: "n"): "弓", UInt8(ascii: "o"): "人",
        UInt8(ascii: "p"): "心", UInt8(ascii: "q"): "手", UInt8(ascii: "r"): "口",
        UInt8(ascii: "s"): "尸", UInt8(ascii: "t"): "廿", UInt8(ascii: "u"): "山",
        UInt8(ascii: "v"): "女", UInt8(ascii: "w"): "田", UInt8(ascii: "x"): "難",
        UInt8(ascii: "y"): "卜", UInt8(ascii: "z"): "重",
    ]

    /// Converts 1..5 ASCII letters into Cangjie radicals, or returns `nil` if empty, `> 5` chars, or non-letter.
    public static func convert(_ rawInput: String) -> String? {
        let utf8 = rawInput.utf8
        let count = utf8.count
        guard count >= 1, count <= 5 else { return nil }
        var out = ""
        out.reserveCapacity(count)
        for byte in utf8 {
            let lower = (byte >= UInt8(ascii: "A") && byte <= UInt8(ascii: "Z")) ? byte + 32 : byte
            guard let ch = table[lower] else { return nil }
            out.append(ch)
        }
        return out
    }
}
