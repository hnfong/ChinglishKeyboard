import Cocoa
import ChinglishKit

@objc(ChinglishPreferencesWindowController)
final class PreferencesWindowController: NSWindowController {
    static let shared = PreferencesWindowController()

    private let preferences = ChinglishPreferences()
    private let tonePopUp = NSPopUpButton(frame: .zero, pullsDown: false)
    private let englishCheck = NSButton(checkboxWithTitle: "English (EN)", target: nil, action: nil)
    private let cangjieCheck = NSButton(checkboxWithTitle: "Cangjie (倉)", target: nil, action: nil)
    private let cantoneseCheck = NSButton(checkboxWithTitle: "Cantonese Jyutping (粵)", target: nil, action: nil)
    private let punctCheck = NSButton(checkboxWithTitle: "Full-width Chinese punctuation (，。？！)", target: nil, action: nil)
    private let delayPopUp = NSPopUpButton(frame: .zero, pullsDown: false)
    private var hasCentered = false

    private let toneModes: [ToneInputMode] = [
        .qwertyStrictDigitSelect,
        .qwertyAndContextDigits,
        .disabled,
    ]

    private let baseDelayOptions: [(String, Int)] = [
        ("Instant (0 ms)", 0),
        ("100 ms", 100),
        ("200 ms (Default)", 200),
        ("350 ms", 350),
        ("500 ms", 500),
        ("1000 ms", 1000),
    ]

    private convenience init() {
        let win = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 460, height: 280),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: false
        )
        win.title = "ChinglishKeyboard Settings"
        win.isReleasedWhenClosed = false
        win.level = .floating
        self.init(window: win)
        setupUI()
        syncFromPreferences()
    }

    override init(window: NSWindow?) {
        super.init(window: window)
        if let window {
            window.title = "ChinglishKeyboard Settings"
            window.isReleasedWhenClosed = false
            window.level = .floating
            setupUI()
            syncFromPreferences()
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func show() {
        syncFromPreferences()
        if !hasCentered {
            window?.center()
            hasCentered = true
        }
        NSApp.activate(ignoringOtherApps: true)
        showWindow(nil)
        window?.makeKeyAndOrderFront(nil)
    }

    private func setupUI() {
        guard let contentView = window?.contentView else { return }

        tonePopUp.target = self
        tonePopUp.action = #selector(toneModeChanged(_:))
        tonePopUp.removeAllItems()
        for mode in toneModes {
            let item = NSMenuItem(title: mode.displayName, action: nil, keyEquivalent: "")
            item.tag = Int(mode.rawValue)
            tonePopUp.menu?.addItem(item)
        }

        for (check, bit) in [
            (englishCheck, SourceMask.english),
            (cangjieCheck, SourceMask.cangjie),
            (cantoneseCheck, SourceMask.cantonese),
        ] {
            check.target = self
            check.action = #selector(sourceToggled(_:))
            check.tag = Int(bit.rawValue)
        }

        punctCheck.target = self
        punctCheck.action = #selector(punctToggled(_:))

        delayPopUp.target = self
        delayPopUp.action = #selector(delayChanged(_:))

        let sourcesStack = NSStackView(views: [englishCheck, cangjieCheck, cantoneseCheck])
        sourcesStack.orientation = .vertical
        sourcesStack.alignment = .leading
        sourcesStack.spacing = 6

        let grid = NSGridView(views: [
            [makeLabel("Cantonese Tone Input:"), tonePopUp],
            [makeLabel("Enabled Dictionaries:"), sourcesStack],
            [makeLabel("Punctuation:"), punctCheck],
            [makeLabel("Candidate Popup Delay:"), delayPopUp],
        ])
        grid.rowSpacing = 14
        grid.columnSpacing = 12
        grid.column(at: 0).xPlacement = .trailing
        grid.column(at: 1).xPlacement = .leading
        grid.setContentHuggingPriority(.required, for: .vertical)

        let helperLabel = NSTextField(wrappingLabelWithString:
            "When popup delay is > 0 ms, typing <= 5 letters shows Cangjie radicals inline until the popup appears."
        )
        helperLabel.font = NSFont.systemFont(ofSize: NSFont.smallSystemFontSize)
        helperLabel.textColor = .secondaryLabelColor

        let resetBtn = NSButton(title: "Reset to Defaults", target: self, action: #selector(resetDefaults(_:)))
        let doneBtn = NSButton(title: "Done", target: self, action: #selector(closeSettings(_:)))
        doneBtn.keyEquivalent = "\r"

        let spacer = NSView()
        spacer.setContentHuggingPriority(.defaultLow, for: .horizontal)

        let buttonRow = NSStackView(views: [resetBtn, spacer, doneBtn])
        buttonRow.orientation = .horizontal
        buttonRow.alignment = .centerY

        let separator = NSBox()
        separator.boxType = .separator

        let rootStack = NSStackView(views: [grid, helperLabel, separator, buttonRow])
        rootStack.orientation = .vertical
        rootStack.alignment = .leading
        rootStack.spacing = 14
        rootStack.translatesAutoresizingMaskIntoConstraints = false

        contentView.addSubview(rootStack)

        NSLayoutConstraint.activate([
            rootStack.topAnchor.constraint(equalTo: contentView.topAnchor, constant: 20),
            rootStack.leadingAnchor.constraint(equalTo: contentView.leadingAnchor, constant: 22),
            rootStack.trailingAnchor.constraint(equalTo: contentView.trailingAnchor, constant: -22),
            rootStack.bottomAnchor.constraint(equalTo: contentView.bottomAnchor, constant: -18),
            helperLabel.widthAnchor.constraint(lessThanOrEqualToConstant: 420),
            separator.widthAnchor.constraint(equalTo: rootStack.widthAnchor),
            buttonRow.widthAnchor.constraint(equalTo: rootStack.widthAnchor),
        ])
    }

    private func makeLabel(_ text: String) -> NSTextField {
        let label = NSTextField(labelWithString: text)
        label.font = NSFont.systemFont(ofSize: NSFont.systemFontSize)
        label.alignment = .right
        return label
    }

    private func rebuildDelayMenu(selectedMs: Int) {
        delayPopUp.removeAllItems()
        var options = baseDelayOptions
        if !options.contains(where: { $0.1 == selectedMs }) {
            options.append(("\(selectedMs) ms (Custom)", selectedMs))
            options.sort { $0.1 < $1.1 }
        }
        for (title, ms) in options {
            let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
            item.tag = ms
            delayPopUp.menu?.addItem(item)
        }
        delayPopUp.selectItem(withTag: selectedMs)
    }

    private func syncFromPreferences() {
        tonePopUp.selectItem(withTag: Int(preferences.toneMode.rawValue))
        let sources = preferences.enabledSources
        englishCheck.state = sources.contains(.english) ? .on : .off
        cangjieCheck.state = sources.contains(.cangjie) ? .on : .off
        cantoneseCheck.state = sources.contains(.cantonese) ? .on : .off
        punctCheck.state = preferences.fullWidthPunct ? .on : .off
        rebuildDelayMenu(selectedMs: preferences.popupDelayMs)
    }

    @objc private func toneModeChanged(_ sender: NSPopUpButton) {
        guard let item = sender.selectedItem,
              let mode = ToneInputMode(rawValue: UInt8(clamping: item.tag)) else {
            return
        }
        preferences.toneMode = mode
        NotificationCenter.default.post(name: .chinglishPreferencesDidChange, object: nil)
    }

    @objc private func sourceToggled(_ sender: NSButton) {
        var next: SourceMask = []
        if englishCheck.state == .on { next.insert(.english) }
        if cangjieCheck.state == .on { next.insert(.cangjie) }
        if cantoneseCheck.state == .on { next.insert(.cantonese) }
        // At least one dictionary source must remain active.
        if next.isEmpty {
            sender.state = .on
            next.insert(SourceMask(rawValue: UInt8(clamping: sender.tag)))
        }
        preferences.enabledSources = next
        NotificationCenter.default.post(name: .chinglishPreferencesDidChange, object: nil)
    }

    @objc private func punctToggled(_ sender: NSButton) {
        preferences.fullWidthPunct = (sender.state == .on)
        NotificationCenter.default.post(name: .chinglishPreferencesDidChange, object: nil)
    }

    @objc private func delayChanged(_ sender: NSPopUpButton) {
        guard let item = sender.selectedItem else { return }
        preferences.popupDelayMs = item.tag
        NotificationCenter.default.post(name: .chinglishPreferencesDidChange, object: nil)
    }

    @objc private func resetDefaults(_ sender: Any?) {
        preferences.toneMode = .qwertyStrictDigitSelect
        preferences.enabledSources = .all
        preferences.fullWidthPunct = true
        preferences.popupDelayMs = ChinglishPreferences.defaultPopupDelayMs
        syncFromPreferences()
        NotificationCenter.default.post(name: .chinglishPreferencesDidChange, object: nil)
    }

    @objc private func closeSettings(_ sender: Any?) {
        window?.performClose(nil)
    }
}
