import Cocoa
import InputMethodKit
import ChinglishKit

@objc(ChinglishInputController)
final class ChinglishInputController: IMKInputController {
    private let preferences = ChinglishPreferences()
    private var session: ChinglishSession?
    private weak var activeClient: (any IMKTextInput)?
    private var cachedCaretRect: NSRect?
    private var popupTimer: DispatchWorkItem?
    private var pendingState: CompositionState?

    override init!(server: IMKServer!, delegate: Any!, client inputClient: Any!) {
        super.init(server: server, delegate: delegate, client: inputClient)
        if let engine = AppContext.engine, let created = try? ChinglishSession(engine: engine) {
            created.apply(preferences)
            self.session = created
        }
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        session?.apply(preferences)
        activeClient = sender as? any IMKTextInput
    }

    override func deactivateServer(_ sender: Any!) {
        cancelPendingPopup()
        session?.reset()
        cachedCaretRect = nil
        CandidatePanel.shared.hide()
        if let client = (sender as? any IMKTextInput) ?? activeClient {
            client.setMarkedText(
                "",
                selectionRange: NSRange(location: 0, length: 0),
                replacementRange: NSRange(location: NSNotFound, length: 0)
            )
        }
        activeClient = nil
        super.deactivateServer(sender)
    }

    override func commitComposition(_ sender: Any!) {
        cancelPendingPopup()
        cachedCaretRect = nil
        guard let session, let state = session.state(), !state.rawInput.isEmpty else {
            CandidatePanel.shared.hide()
            return
        }
        let text = state.candidates.indices.contains(state.highlighted)
            ? state.candidates[state.highlighted].text
            : state.rawInput
        session.reset()
        CandidatePanel.shared.hide()
        if let client = (sender as? any IMKTextInput) ?? activeClient {
            client.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
        }
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        guard let event, event.type == .keyDown, let session else {
            return false
        }
        let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
        if flags.contains(.command) || flags.contains(.control) || flags.contains(.option) {
            return false
        }

        let client = (sender as? any IMKTextInput) ?? activeClient
        activeClient = client

        guard let keyName = mappedKeyName(for: event) else {
            return false
        }

        let shift = flags.contains(.shift)
        let action = session.handleKey(keyName, shift: shift)
        return applyAction(action, client: client, forceShowPopup: isNavigationKey(keyName))
    }

    override func menu() -> NSMenu! {
        let menu = NSMenu(title: "ChinglishKeyboard")

        for mode in [
            ToneInputMode.qwertyStrictDigitSelect,
            ToneInputMode.qwertyAndContextDigits,
            ToneInputMode.disabled,
        ] {
            let item = NSMenuItem(
                title: mode.displayName,
                action: #selector(selectToneMode(_:)),
                keyEquivalent: ""
            )
            item.target = self
            item.tag = Int(mode.rawValue)
            item.state = (preferences.toneMode == mode) ? .on : .off
            menu.addItem(item)
        }

        menu.addItem(.separator())

        let sourceItems: [(String, SourceMask)] = [
            ("English (EN)", .english),
            ("Cangjie (倉)", .cangjie),
            ("Cantonese (粵)", .cantonese),
        ]
        for (title, bit) in sourceItems {
            let item = NSMenuItem(
                title: title,
                action: #selector(toggleSource(_:)),
                keyEquivalent: ""
            )
            item.target = self
            item.tag = Int(bit.rawValue)
            item.state = preferences.enabledSources.contains(bit) ? .on : .off
            menu.addItem(item)
        }

        menu.addItem(.separator())

        let punctItem = NSMenuItem(
            title: "Full-width Punctuation (，。)",
            action: #selector(toggleFullWidthPunct(_:)),
            keyEquivalent: ""
        )
        punctItem.target = self
        punctItem.state = preferences.fullWidthPunct ? .on : .off
        menu.addItem(punctItem)

        let delayMenu = NSMenu(title: "Popup Delay")
        let delayOptions: [(String, Int)] = [
            ("Instant (0 ms)", 0),
            ("100 ms", 100),
            ("200 ms (Default)", 200),
            ("350 ms", 350),
            ("500 ms", 500),
        ]
        for (title, ms) in delayOptions {
            let item = NSMenuItem(
                title: title,
                action: #selector(selectPopupDelay(_:)),
                keyEquivalent: ""
            )
            item.target = self
            item.tag = ms
            item.state = (preferences.popupDelayMs == ms) ? .on : .off
            delayMenu.addItem(item)
        }
        let delayRoot = NSMenuItem(title: "Candidate Popup Delay", action: nil, keyEquivalent: "")
        delayRoot.submenu = delayMenu
        menu.addItem(delayRoot)

        return menu
    }

    @objc private func selectToneMode(_ sender: NSMenuItem) {
        guard let mode = ToneInputMode(rawValue: UInt8(clamping: sender.tag)) else { return }
        preferences.toneMode = mode
        session?.setToneMode(mode)
    }

    @objc private func toggleSource(_ sender: NSMenuItem) {
        let bit = SourceMask(rawValue: UInt8(clamping: sender.tag))
        var next = preferences.enabledSources
        if next.contains(bit) {
            next.remove(bit)
        } else {
            next.insert(bit)
        }
        if next.isEmpty {
            next = bit
        }
        preferences.enabledSources = next
        session?.setSources(next)
    }

    @objc private func toggleFullWidthPunct(_ sender: NSMenuItem) {
        let next = !preferences.fullWidthPunct
        preferences.fullWidthPunct = next
        session?.setFullWidthPunct(next)
    }

    @objc private func selectPopupDelay(_ sender: NSMenuItem) {
        preferences.popupDelayMs = sender.tag
    }

    private func cancelPendingPopup() {
        popupTimer?.cancel()
        popupTimer = nil
        pendingState = nil
    }

    private func isNavigationKey(_ key: String) -> Bool {
        switch key {
        case "ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight", "Tab", "PageUp", "PageDown", "-", "=":
            return true
        default:
            return false
        }
    }

    private func setMarkedText(_ text: String, client: (any IMKTextInput)?) {
        let len = text.utf16.count
        client?.setMarkedText(
            text,
            selectionRange: NSRange(location: len, length: 0),
            replacementRange: NSRange(location: NSNotFound, length: 0)
        )
    }

    private func inlineMarkedText(for state: CompositionState, popupVisible: Bool) -> String {
        if !popupVisible && preferences.enabledSources.contains(.cangjie) {
            return CangjieRadicals.convert(state.rawInput) ?? state.rawInput
        }
        return state.rawInput
    }

    private func showPanel(state: CompositionState, client: (any IMKTextInput)?) {
        let rect = caretRect(for: client)
        CandidatePanel.shared.update(state: state, caretRect: rect) { [weak self] idx in
            guard let self, let session = self.session else { return }
            let act = session.selectCandidate(at: idx)
            _ = self.applyAction(act, client: self.activeClient)
        }
    }

    private func applyAction(
        _ action: KeyAction,
        client: (any IMKTextInput)?,
        forceShowPopup: Bool = false
    ) -> Bool {
        switch action {
        case .passThrough:
            return false

        case .commit(let text):
            cancelPendingPopup()
            cachedCaretRect = nil
            CandidatePanel.shared.hide()
            client?.insertText(text, replacementRange: NSRange(location: NSNotFound, length: 0))
            return true

        case .update(let state):
            if state.rawInput.isEmpty {
                cancelPendingPopup()
                cachedCaretRect = nil
                CandidatePanel.shared.hide()
                setMarkedText("", client: client)
            } else if CandidatePanel.shared.isVisible || forceShowPopup || preferences.popupDelayMs <= 0 {
                cancelPendingPopup()
                setMarkedText(state.rawInput, client: client)
                showPanel(state: state, client: client)
            } else {
                // Show Cangjie radicals inline while <= 5 ASCII letters and before popup opens;
                // automatically switches to Latin when input > 5 chars or when popup triggers.
                setMarkedText(inlineMarkedText(for: state, popupVisible: false), client: client)
                popupTimer?.cancel()
                pendingState = state
                let delayMs = preferences.popupDelayMs
                let work = DispatchWorkItem { [weak self] in
                    guard let self, let st = self.pendingState else { return }
                    self.pendingState = nil
                    self.popupTimer = nil
                    self.setMarkedText(st.rawInput, client: self.activeClient)
                    self.showPanel(state: st, client: self.activeClient)
                }
                popupTimer = work
                DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(delayMs), execute: work)
            }
            return true
        }
    }

    private func caretRect(for client: (any IMKTextInput)?) -> NSRect {
        if let cached = cachedCaretRect {
            return cached
        }
        var rect = NSRect(x: 200, y: 400, width: 2, height: 18)
        if let client {
            _ = client.attributes(forCharacterIndex: 0, lineHeightRectangle: &rect)
        }
        cachedCaretRect = rect
        return rect
    }

    private func mappedKeyName(for event: NSEvent) -> String? {
        switch event.keyCode {
        case 36, 76: return "Enter"
        case 51: return "Backspace"
        case 53: return "Escape"
        case 48: return "Tab"
        case 49: return " "
        case 125: return "ArrowDown"
        case 126: return "ArrowUp"
        case 124: return "ArrowRight"
        case 123: return "ArrowLeft"
        case 116: return "PageUp"
        case 121: return "PageDown"
        default:
            break
        }

        if let chars = event.characters, chars.count == 1, let scalar = chars.unicodeScalars.first, scalar.isASCII {
            return chars
        }
        if let chars = event.charactersIgnoringModifiers, chars.count == 1, let scalar = chars.unicodeScalars.first, scalar.isASCII {
            return chars
        }
        return nil
    }
}
