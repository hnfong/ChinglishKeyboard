import Foundation
import ChinglishKit

func assert(_ cond: @autoclosure () -> Bool, _ msg: String) {
    if !cond() {
        fputs("FAIL: \(msg)\n", stderr)
        exit(1)
    }
}

let args = CommandLine.arguments
let dictPath = args.count > 1 ? args[1] : "data/compiled/chinglish.ckdict"
let dictURL = URL(fileURLWithPath: dictPath)

do {
    // 1. Zero-copy mmap engine test
    let engine = try ChinglishEngine(dictionaryURL: dictURL)

    let bicycle = engine.query("bicycle", limit: 5)
    assert(bicycle.first?.text == "單車", "bicycle -> 單車")
    assert(engine.query("bicycles", limit: 5).first?.text == "單車", "bicycles -> 單車")
    assert(engine.query("briefcases", limit: 5).first?.text == "公事包", "briefcases -> 公事包")
    assert(engine.query("AB", limit: 5).first?.text == "明", "AB -> 明")
    assert(engine.query("neit", limit: 5).first?.text == "你", "neit -> 你")
    assert(engine.query("daanqceq", limit: 5).first?.text == "單車", "daanqceq -> 單車")
    assert(engine.query("zxab", limit: 5).first?.text == "，", "zxab -> ，")

    let me = engine.query("me", limit: 10).map(\.text)
    assert(me.count >= 3 && me[0] == "汞" && me[1] == "我" && me[2] == "咩", "me -> 汞, 我, 咩 (got \(me))")

    let dc = engine.query("dc", limit: 12).map(\.text)
    assert(dc.first == "朳" && dc.contains("單車"), "dc -> 朳 + 單車")

    let ozf = engine.query("ozf", limit: 5)
    assert(ozf.first?.text == "你" && ozf.first?.hint == "onf", "ozf -> 你 (onf)")
    let zzzf = engine.query("zzzf", limit: 15)
    assert(zzzf.contains(where: { $0.text == "係" && $0.hint == "ohvf" }), "zzzf -> 係 (ohvf)")

    // 2. Stateful ChinglishSession test
    let session = try ChinglishSession(engine: engine)
    let st0 = session.state()
    assert(st0?.toneInputMode == .qwertyStrictDigitSelect, "default mode 2")
    assert(st0?.fullWidthPunct == true, "default fullWidthPunct true")

    // Mode 2: 'nei' + '1' commits candidate #1 ('你')
    for k in ["n", "e", "i"] { _ = session.handleKey(k) }
    assert(session.handleKey("1") == .commit("你"), "mode 2 digit 1 commits 你")

    // Direct punctuation + auto-commit ('bicycle.' -> '單車。')
    assert(session.handleKey(",") == .commit("，"), "comma -> ，")
    assert(session.handleKey("[") == .commit("【"), "[ -> 【")
    assert(session.handleKey("]") == .commit("】"), "] -> 】")
    for ch in "bicycle" { _ = session.handleKey(String(ch)) }
    assert(session.handleKey(".") == .commit("單車。"), "bicycle. -> 單車。")

    // Enter commits raw untouched input, or highlighted candidate after ArrowDown
    for ch in "me" { _ = session.handleKey(String(ch)) }
    assert(session.handleKey("Enter") == .commit("me"), "untouched me + Enter -> me")
    for ch in "me" { _ = session.handleKey(String(ch)) }
    _ = session.handleKey("ArrowDown")
    assert(session.handleKey("Enter") == .commit("我"), "me + ArrowDown + Enter -> 我")

    // Space: unambiguous Cangjie commits immediately; ambiguous/non-Cangjie opens popup then auto-commits on next Space or typing
    for ch in "ab" { _ = session.handleKey(String(ch)) }
    assert(session.handleKey(" ") == .commit("明"), "unique Cangjie ab + Space -> 明")
    _ = session.handleKey("a")
    guard case .update = session.handleKey(" ") else {
        assert(false, "ambiguous Cangjie a + Space must stay open")
        exit(1)
    }
    assert(session.handleKey(" ") == .commit("日"), "a + Space + Space -> 日")

    _ = session.handleKey("a")
    _ = session.handleKey(" ")
    guard case .commitAndUpdate(let committed, let nextState) = session.handleKey("b") else {
        assert(false, "a + Space + b must commitAndUpdate")
        exit(1)
    }
    assert(committed == "日" && nextState.rawInput == "b", "a + Space + b commits 日 and starts b")
    session.reset()

    for ch in "bicycle" { _ = session.handleKey(String(ch)) }
    guard case .update = session.handleKey(" ") else {
        assert(false, "English bicycle + Space must stay open")
        exit(1)
    }
    assert(session.handleKey(" ") == .commit("單車"), "bicycle + Space + Space -> 單車")

    // Toggle fullWidthPunct off
    session.setFullWidthPunct(false)
    assert(session.handleKey(",") == .passThrough, "half-width comma passes through")
    session.setFullWidthPunct(true)

    // Mode 1: context-aware '5' appends tone
    assert(session.setToneMode(.qwertyAndContextDigits), "set mode 1")
    for k in ["n", "e", "i", "5"] { _ = session.handleKey(k) }
    assert(session.state()?.rawInput == "nei5", "mode 1 rawInput nei5")
    assert(session.selectCandidate(at: 0) == .commit("你"), "selectCandidate commits 你")

    // Mode 0: disabled qwerty
    assert(session.setToneMode(.disabled), "set mode 0")
    for k in ["n", "e", "i", "t"] { _ = session.handleKey(k) }
    assert(!(session.state()?.candidates.contains(where: { $0.text == "你" }) ?? false), "mode 0 neit does not match 你")
    session.reset()

    // 3. Preferences persistence test (isolated suite)
    let suiteName = "com.chinglishkeyboard.tests.\(ProcessInfo.processInfo.processIdentifier)"
    let defaults = UserDefaults(suiteName: suiteName)!
    defaults.removePersistentDomain(forName: suiteName)
    let prefs = ChinglishPreferences(defaults: defaults)
    assert(prefs.toneMode == .qwertyStrictDigitSelect, "prefs default mode 2")
    assert(prefs.enabledSources == .all, "prefs default sources all")
    assert(prefs.fullWidthPunct == true, "prefs default punct true")
    assert(prefs.popupDelayMs == 200, "prefs default popupDelayMs 200")

    prefs.toneMode = .qwertyAndContextDigits
    prefs.enabledSources = [.english, .cantonese]
    prefs.fullWidthPunct = false
    prefs.popupDelayMs = 0

    let prefsReloaded = ChinglishPreferences(defaults: defaults)
    assert(prefsReloaded.toneMode == .qwertyAndContextDigits, "prefs persisted toneMode")
    assert(prefsReloaded.enabledSources == [.english, .cantonese], "prefs persisted sources")
    assert(prefsReloaded.fullWidthPunct == false, "prefs persisted punct")
    assert(prefsReloaded.popupDelayMs == 0, "prefs persisted popupDelayMs 0")
    prefsReloaded.popupDelayMs = 350
    assert(ChinglishPreferences(defaults: defaults).popupDelayMs == 350, "prefs persisted popupDelayMs 350")
    defaults.removePersistentDomain(forName: suiteName)

    // 4. Cangjie radicals conversion tests
    assert(CangjieRadicals.convert("ab") == "日月", "ab -> 日月")
    assert(CangjieRadicals.convert("AB") == "日月", "AB -> 日月")
    assert(CangjieRadicals.convert("rrwj") == "口口田十", "rrwj -> 口口田十")
    assert(CangjieRadicals.convert("zxab") == "重難日月", "zxab -> 重難日月")
    assert(CangjieRadicals.convert("bicycl") == nil, ">5 chars returns nil")
    assert(CangjieRadicals.convert("nei5") == nil, "digit returns nil")
    assert(CangjieRadicals.convert("") == nil, "empty returns nil")

    print("ChinglishKit Swift tests: all assertions passed")
} catch {
    fputs("FAIL: unexpected error: \(error)\n", stderr)
    exit(1)
}
