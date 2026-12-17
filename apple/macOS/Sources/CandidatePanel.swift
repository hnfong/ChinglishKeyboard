import Cocoa
import QuartzCore
import ChinglishKit

private final class CandidateRowView: NSView {
    private let index: Int
    private let onClick: (Int) -> Void
    private let numLabel: NSTextField
    private let textLabel: NSTextField
    private let metaLabel: NSTextField

    private static let normalFont = NSFont.systemFont(ofSize: 15, weight: .regular)
    private static let boldFont = NSFont.systemFont(ofSize: 15, weight: .semibold)
    private static let numFont = NSFont.monospacedDigitSystemFont(ofSize: 12, weight: .regular)
    private static let metaFont = NSFont.monospacedSystemFont(ofSize: 11, weight: .regular)

    init(index: Int, onClick: @escaping (Int) -> Void) {
        self.index = index
        self.onClick = onClick

        numLabel = NSTextField(labelWithString: "\(index + 1).")
        numLabel.font = Self.numFont
        numLabel.textColor = .secondaryLabelColor
        numLabel.setContentHuggingPriority(.required, for: .horizontal)

        textLabel = NSTextField(labelWithString: "")
        textLabel.font = Self.normalFont
        textLabel.textColor = .labelColor
        textLabel.lineBreakMode = .byTruncatingTail

        metaLabel = NSTextField(labelWithString: "")
        metaLabel.font = Self.metaFont
        metaLabel.textColor = .secondaryLabelColor
        metaLabel.alignment = .right
        metaLabel.setContentHuggingPriority(.required, for: .horizontal)
        metaLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 5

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

    func configure(candidate: Candidate, highlighted: Bool) {
        textLabel.stringValue = candidate.text
        textLabel.font = highlighted ? Self.boldFont : Self.normalFont
        metaLabel.stringValue = candidate.hint.isEmpty
            ? candidate.sourceLabel
            : "\(candidate.hint) · \(candidate.sourceLabel)"
        layer?.backgroundColor = highlighted
            ? NSColor.controlAccentColor.withAlphaComponent(0.18).cgColor
            : nil
    }

    override func mouseDown(with event: NSEvent) {
        onClick(index)
    }
}

/// Native non-activating floating NSPanel with pooled views and zero-animation updates.
final class CandidatePanel {
    static let shared = CandidatePanel()
    private static let maxRows = 9

    private let panel: NSPanel
    private let effectView: NSVisualEffectView
    private let stackView: NSStackView
    private let preeditLabel: NSTextField
    private let pageLabel: NSTextField
    private let emptyLabel: NSTextField
    private let rowPool: [CandidateRowView]
    private var lastFrame: NSRect = .zero
    private(set) var isVisible: Bool = false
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

        preeditLabel = NSTextField(labelWithString: "")
        preeditLabel.font = NSFont.monospacedSystemFont(ofSize: 13, weight: .semibold)
        preeditLabel.textColor = .controlAccentColor

        pageLabel = NSTextField(labelWithString: "")
        pageLabel.font = NSFont.monospacedDigitSystemFont(ofSize: 11, weight: .regular)
        pageLabel.textColor = .secondaryLabelColor
        pageLabel.alignment = .right

        let header = NSStackView(views: [preeditLabel, NSView(), pageLabel])
        header.orientation = .horizontal
        header.alignment = .firstBaseline
        header.translatesAutoresizingMaskIntoConstraints = false

        let divider = NSBox()
        divider.boxType = .separator

        emptyLabel = NSTextField(labelWithString: "")
        emptyLabel.font = NSFont.systemFont(ofSize: 12)
        emptyLabel.textColor = .secondaryLabelColor
        emptyLabel.isHidden = true

        stackView.addArrangedSubview(header)
        stackView.addArrangedSubview(divider)
        stackView.addArrangedSubview(emptyLabel)

        var rows: [CandidateRowView] = []
        rows.reserveCapacity(Self.maxRows)
        var clickHandler: ((Int) -> Void)?
        for i in 0..<Self.maxRows {
            let row = CandidateRowView(index: i) { idx in
                clickHandler?(idx)
            }
            row.isHidden = true
            rows.append(row)
            stackView.addArrangedSubview(row)
        }
        self.rowPool = rows

        effectView.addSubview(stackView)
        NSLayoutConstraint.activate([
            stackView.leadingAnchor.constraint(equalTo: effectView.leadingAnchor, constant: 6),
            stackView.trailingAnchor.constraint(equalTo: effectView.trailingAnchor, constant: -6),
            stackView.topAnchor.constraint(equalTo: effectView.topAnchor, constant: 6),
            stackView.bottomAnchor.constraint(equalTo: effectView.bottomAnchor, constant: -6),
            stackView.widthAnchor.constraint(greaterThanOrEqualToConstant: 240),
            stackView.widthAnchor.constraint(lessThanOrEqualToConstant: 360),
            header.widthAnchor.constraint(equalTo: stackView.widthAnchor),
            divider.widthAnchor.constraint(equalTo: stackView.widthAnchor),
        ])
        for row in rows {
            row.widthAnchor.constraint(equalTo: stackView.widthAnchor).isActive = true
        }

        panel.contentView = effectView

        clickHandler = { [weak self] selectedIdx in
            self?.onSelect?(selectedIdx)
        }
    }

    func update(state: CompositionState, caretRect: NSRect, onSelect: @escaping (Int) -> Void) {
        self.onSelect = onSelect
        guard state.enabled, !state.rawInput.isEmpty else {
            hide()
            return
        }

        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        preeditLabel.stringValue = state.rawInput
        pageLabel.stringValue = state.totalPages > 0 ? "\(state.page + 1)/\(state.totalPages)" : "0/0"

        if state.candidates.isEmpty {
            emptyLabel.stringValue = "Enter: \(state.rawInput)"
            emptyLabel.isHidden = false
            for row in rowPool {
                row.isHidden = true
            }
        } else {
            emptyLabel.isHidden = true
            let count = min(state.candidates.count, Self.maxRows)
            for i in 0..<Self.maxRows {
                let row = rowPool[i]
                if i < count {
                    row.configure(candidate: state.candidates[i], highlighted: i == state.highlighted)
                    row.isHidden = false
                } else {
                    row.isHidden = true
                }
            }
        }

        effectView.layoutSubtreeIfNeeded()
        let size = effectView.fittingSize
        positionPanel(size: size, caretRect: caretRect)
        if !isVisible {
            panel.orderFront(nil)
            isVisible = true
        }
    }

    func hide() {
        if isVisible {
            panel.orderOut(nil)
            isVisible = false
            lastFrame = .zero
        }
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

        if y < visible.minY + 4 {
            let aboveY = caretRect.maxY + 4
            if aboveY + size.height <= visible.maxY - 4 {
                y = aboveY
            } else {
                y = visible.minY + 4
            }
        }

        let target = NSRect(origin: NSPoint(x: x.rounded(), y: y.rounded()), size: size)
        if target != lastFrame {
            panel.setFrame(target, display: true)
            lastFrame = target
        }
    }
}
