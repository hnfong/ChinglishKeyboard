import Cocoa
import ChinglishKit

private final class CandidateRowView: NSView {
    private let index: Int
    private let onClick: (Int) -> Void

    init(index: Int, candidate: Candidate, highlighted: Bool, onClick: @escaping (Int) -> Void) {
        self.index = index
        self.onClick = onClick
        super.init(frame: .zero)
        wantsLayer = true
        if highlighted {
            layer?.backgroundColor = NSColor.controlAccentColor.withAlphaComponent(0.18).cgColor
            layer?.cornerRadius = 5
        }

        let numLabel = NSTextField(labelWithString: "\(index + 1).")
        numLabel.font = NSFont.monospacedDigitSystemFont(ofSize: 12, weight: .regular)
        numLabel.textColor = .secondaryLabelColor
        numLabel.setContentHuggingPriority(.required, for: .horizontal)

        let textLabel = NSTextField(labelWithString: candidate.text)
        textLabel.font = NSFont.systemFont(ofSize: 15, weight: highlighted ? .semibold : .regular)
        textLabel.textColor = .labelColor
        textLabel.lineBreakMode = .byTruncatingTail

        let meta = candidate.hint.isEmpty
            ? candidate.sourceLabel
            : "\(candidate.hint) · \(candidate.sourceLabel)"
        let metaLabel = NSTextField(labelWithString: meta)
        metaLabel.font = NSFont.monospacedSystemFont(ofSize: 11, weight: .regular)
        metaLabel.textColor = .secondaryLabelColor
        metaLabel.alignment = .right
        metaLabel.setContentHuggingPriority(.required, for: .horizontal)
        metaLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

        let row = NSStackView(views: [numLabel, textLabel, NSView(), metaLabel])
        row.orientation = .horizontal
        row.alignment = .firstBaseline
        row.spacing = 6
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)

        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            row.topAnchor.constraint(equalTo: topAnchor, constant: 3),
            row.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -3),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) unused")
    }

    override func mouseDown(with event: NSEvent) {
        onClick(index)
    }
}

/// Native non-activating floating NSPanel using macOS `.popover` vibrancy.
final class CandidatePanel {
    static let shared = CandidatePanel()

    private let panel: NSPanel
    private let effectView: NSVisualEffectView
    private let stackView: NSStackView
    private var onSelect: ((Int) -> Void)?

    private init() {
        panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: 260, height: 120),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: true
        )
        panel.level = .popUpMenu
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = true
        panel.hidesOnDeactivate = false

        effectView = NSVisualEffectView()
        effectView.material = .popover
        effectView.blendingMode = .behindWindow
        effectView.state = .active
        effectView.wantsLayer = true
        effectView.layer?.cornerRadius = 9
        effectView.layer?.masksToBounds = true
        effectView.layer?.borderWidth = 0.5
        effectView.layer?.borderColor = NSColor.separatorColor.cgColor

        stackView = NSStackView()
        stackView.orientation = .vertical
        stackView.alignment = .leading
        stackView.spacing = 2
        stackView.translatesAutoresizingMaskIntoConstraints = false

        effectView.addSubview(stackView)
        NSLayoutConstraint.activate([
            stackView.leadingAnchor.constraint(equalTo: effectView.leadingAnchor, constant: 6),
            stackView.trailingAnchor.constraint(equalTo: effectView.trailingAnchor, constant: -6),
            stackView.topAnchor.constraint(equalTo: effectView.topAnchor, constant: 6),
            stackView.bottomAnchor.constraint(equalTo: effectView.bottomAnchor, constant: -6),
            stackView.widthAnchor.constraint(greaterThanOrEqualToConstant: 240),
            stackView.widthAnchor.constraint(lessThanOrEqualToConstant: 360),
        ])

        panel.contentView = effectView
    }

    func update(state: CompositionState, caretRect: NSRect, onSelect: @escaping (Int) -> Void) {
        self.onSelect = onSelect
        guard state.enabled, !state.rawInput.isEmpty else {
            hide()
            return
        }

        for view in stackView.arrangedSubviews {
            stackView.removeArrangedSubview(view)
            view.removeFromSuperview()
        }

        // Header: preedit + page indicator
        let preeditLabel = NSTextField(labelWithString: state.rawInput)
        preeditLabel.font = NSFont.monospacedSystemFont(ofSize: 13, weight: .semibold)
        preeditLabel.textColor = .controlAccentColor

        let pageStr = state.totalPages > 0 ? "\(state.page + 1)/\(state.totalPages)" : "0/0"
        let pageLabel = NSTextField(labelWithString: pageStr)
        pageLabel.font = NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        pageLabel.textColor = .secondaryLabelColor
        pageLabel.alignment = .right

        let header = NSStackView(views: [preeditLabel, NSView(), pageLabel])
        header.orientation = .horizontal
        header.alignment = .firstBaseline
        header.translatesAutoresizingMaskIntoConstraints = false
        stackView.addArrangedSubview(header)
        header.widthAnchor.constraint(equalTo: stackView.widthAnchor).isActive = true

        let divider = NSBox()
        divider.boxType = .separator
        stackView.addArrangedSubview(divider)
        divider.widthAnchor.constraint(equalTo: stackView.widthAnchor).isActive = true

        if state.candidates.isEmpty {
            let emptyLabel = NSTextField(labelWithString: "Enter: \(state.rawInput)")
            emptyLabel.font = NSFont.systemFont(ofSize: 12)
            emptyLabel.textColor = .secondaryLabelColor
            stackView.addArrangedSubview(emptyLabel)
        } else {
            for (idx, cand) in state.candidates.enumerated() {
                let row = CandidateRowView(
                    index: idx,
                    candidate: cand,
                    highlighted: idx == state.highlighted
                ) { [weak self] selectedIdx in
                    self?.onSelect?(selectedIdx)
                }
                stackView.addArrangedSubview(row)
                row.widthAnchor.constraint(equalTo: stackView.widthAnchor).isActive = true
            }
        }

        effectView.layoutSubtreeIfNeeded()
        let size = effectView.fittingSize
        positionPanel(size: size, caretRect: caretRect)
        panel.orderFront(nil)
    }

    func hide() {
        panel.orderOut(nil)
    }

    private func positionPanel(size: NSSize, caretRect: NSRect) {
        let screen = NSScreen.screens.first(where: { $0.frame.contains(caretRect.origin) })
            ?? NSScreen.main
        let visible = screen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)

        var x = caretRect.minX
        var y = caretRect.minY - size.height - 4

        if x + size.width > visible.maxX - 4 {
            x = max(visible.minX + 4, visible.maxX - size.width - 4)
        }
        if x < visible.minX + 4 {
            x = visible.minX + 4
        }

        // Flip above caret if below visible bottom
        if y < visible.minY + 4 {
            let aboveY = caretRect.maxY + 4
            if aboveY + size.height <= visible.maxY - 4 {
                y = aboveY
            } else {
                y = visible.minY + 4
            }
        }

        panel.setFrame(NSRect(origin: NSPoint(x: x, y: y), size: size), display: true)
    }
}
