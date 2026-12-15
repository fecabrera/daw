import AppKit
import SwiftUI

struct TimelineEffectPlotControl: Equatable {
    enum Kind: Hashable {
        case equalizer, dynamics, threshold, crossover

        var cursor: NSCursor {
            switch self {
            case .equalizer, .dynamics: .openHand
            case .threshold: .resizeUpDown
            case .crossover: .resizeLeftRight
            }
        }
    }

    struct ID: Hashable {
        let kind: Kind
        let band: UUID?
        let fixedIndex: Int?
    }

    let kind: Kind
    var band: Int?
    var bandID: UUID?
    let name: String
    let values: [String: Double]
    var frequencyBounds: ClosedRange<Double> = 20...20_000

    var id: ID { .init(kind: kind, band: bandID, fixedIndex: bandID == nil ? band : nil) }

    func edit(effect: UUID, values: [String: Double]) -> TimelineEffectEdit {
        .init(operation: .parameter, id: effect, band: band, bandId: bandID, parameters: values.mapValues(TimelineEffectValue.number))
    }

    func help(_ shown: [String: Double]) -> String {
        let fields: [(String, String, String, Int)] = [
            ("frequency_hz", "Frequency", "Hz", 1), ("upper_hz", "Frequency", "Hz", 1),
            ("gain_db", "Gain", "dB", 1), ("q", "Q", "", 2),
            ("threshold_db", "Threshold", "dBFS", 1), ("ratio", "Ratio", ":1", 2)
        ]
        let parts = fields.compactMap { key, label, unit, digits -> String? in
            guard let value = shown[key] else { return nil }
            return "\(label) \(value.formatted(.number.precision(.fractionLength(digits))))\(unit == ":1" ? unit : " " + unit)"
                .trimmingCharacters(in: .whitespaces)
        }
        return ([name] + parts).joined(separator: " · ")
    }
}

struct TimelineEffectPlotDrag {
    private enum Axis { case horizontal, vertical }

    let control: TimelineEffectPlotControl
    private(set) var values: [String: Double]
    private var anchor: [String: Double]
    private var offset = CGPoint.zero
    private var previous: CGPoint
    private var axis: Axis?
    private var axisAnchor: CGPoint
    private var command: Bool

    init(control: TimelineEffectPlotControl, point: CGPoint, command: Bool) {
        self.control = control
        values = control.values
        anchor = control.values
        previous = point
        axisAnchor = point
        self.command = command
    }

    mutating func updateModifiers(_ modifiers: NSEvent.ModifierFlags, size: CGSize) {
        move(to: previous, size: size, modifiers: modifiers)
    }

    mutating func move(to point: CGPoint, size: CGSize, modifiers: NSEvent.ModifierFlags) {
        let delta = CGPoint(x: point.x - previous.x, y: point.y - previous.y)
        let command = modifiers.contains(.command)
        let fine = modifiers.contains(.shift) ? 0.1 : 1.0
        let width = max(1, size.width)
        let height = max(1, size.height)
        if control.kind == .equalizer {
            if command != self.command {
                anchor = values
                offset = .zero
                axis = nil
                axisAnchor = previous
            }
            if delta != .zero {
                let motion = !command && anchor["frequency_hz"] != nil && anchor["gain_db"] != nil
                    ? lockedDelta(delta, at: point) : delta
                offset.x += motion.x * fine
                offset.y += motion.y * fine
                if command {
                    if let q = anchor["q"] {
                        values["q"] = clamp(q * pow(100, offset.x / width - offset.y / height), to: 0.1...10)
                    }
                } else {
                    if let frequency = anchor["frequency_hz"] {
                        values["frequency_hz"] = clamp(frequency * pow(1000, offset.x / width), to: 20...20_000)
                    }
                    if let gain = anchor["gain_db"] {
                        values["gain_db"] = clamp(gain - 48 * offset.y / height, to: -24...24)
                    }
                }
            }
        } else {
            switch control.kind {
            case .dynamics:
                if !command, delta.x != 0, let threshold = values["threshold_db"] {
                    values["threshold_db"] = clamp(threshold + 84 * delta.x * fine / width, to: -60...0)
                }
                if !modifiers.contains(.option), delta.y != 0, let ratio = values["ratio"] {
                    values["ratio"] = clamp(ratio * pow(20, delta.y * fine / height), to: 1...20)
                }
            case .threshold:
                if delta.y != 0, let threshold = values["threshold_db"] {
                    values["threshold_db"] = clamp(threshold - 90 * delta.y * fine / height, to: -60...0)
                }
            case .crossover:
                if delta.x != 0, let frequency = values["upper_hz"] {
                    values["upper_hz"] = clamp(frequency * pow(1000, delta.x * fine / width), to: control.frequencyBounds)
                }
            case .equalizer: break
            }
        }
        self.command = command
        previous = point
    }

    private mutating func lockedDelta(_ delta: CGPoint, at point: CGPoint) -> CGPoint {
        guard let axis else {
            self.axis = abs(delta.x) > abs(delta.y) ? .horizontal : .vertical
            axisAnchor = point
            return self.axis == .horizontal ? CGPoint(x: delta.x, y: 0) : CGPoint(x: 0, y: delta.y)
        }
        let cross = axis == .horizontal ? point.y - axisAnchor.y : point.x - axisAnchor.x
        if abs(cross) >= 12 {
            let excess = cross - (cross < 0 ? -12 : 12)
            self.axis = axis == .horizontal ? .vertical : .horizontal
            axisAnchor = point
            return axis == .horizontal ? CGPoint(x: 0, y: excess) : CGPoint(x: excess, y: 0)
        }
        return axis == .horizontal ? CGPoint(x: delta.x, y: 0) : CGPoint(x: 0, y: delta.y)
    }

    private func clamp(_ value: Double, to bounds: ClosedRange<Double>) -> Double {
        min(bounds.upperBound, max(bounds.lowerBound, value))
    }
}

struct TimelineEffectPlotRegion: Equatable {
    let control: TimelineEffectPlotControl
    let rect: CGRect
    let help: String
}

struct TimelineEffectPlotInput: NSViewRepresentable {
    typealias ControlID = TimelineEffectPlotControl.ID

    let chart: CGRect
    let regions: [TimelineEffectPlotRegion]
    let editable: Bool
    let editPending: Bool
    let canRemoveBand: Bool
    let selected: ControlID?
    let select: (ControlID?) -> Void
    let hover: (ControlID?) -> Void
    let preview: (TimelineEffectPlotDrag?) -> Void
    let commit: (TimelineEffectPlotDrag) -> Void
    let removeBand: (UUID) -> Void

    func makeNSView(context: Context) -> Monitor { Monitor() }

    func updateNSView(_ view: Monitor, context: Context) {
        view.input = self
    }

    static func dismantleNSView(_ view: Monitor, coordinator: ()) {
        view.stop()
    }

    final class Monitor: NSView, NSViewToolTipOwner {
        var input: TimelineEffectPlotInput? {
            didSet {
                if let drag, input?.editable != true || input?.editPending == true
                    || input?.regions.contains(where: { $0.control == drag.control }) != true {
                    cancel()
                }
                if input?.regions != oldValue?.regions || input?.editable != oldValue?.editable {
                    removeAllToolTips()
                    if let input, input.editable, !ownsPress {
                        for region in input.regions { addToolTip(region.rect, owner: self, userData: nil) }
                    }
                }
            }
        }
        private var events: Any?
        private var lostFocus: NSObjectProtocol?
        private var tracking: NSTrackingArea?
        private var hovered: ControlID?
        private var drag: TimelineEffectPlotDrag?
        private var pressOrigin: CGPoint?
        private var ownsPress = false

        override var isFlipped: Bool { true }
        override var acceptsFirstResponder: Bool { true }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func resignFirstResponder() -> Bool {
            cancel()
            input?.select(nil)
            return super.resignFirstResponder()
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            stop()
            guard let window else { return }
            lostFocus = NotificationCenter.default.addObserver(
                forName: NSWindow.didResignKeyNotification, object: window, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.cancel()
                    self?.input?.select(nil)
                }
            }
            events = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .leftMouseDragged, .leftMouseUp, .keyDown, .flagsChanged]) {
                [weak self] event in
                guard let self, event.window === self.window else { return event }
                return self.handle(event)
            }
        }

        override func updateTrackingAreas() {
            super.updateTrackingAreas()
            if let tracking { removeTrackingArea(tracking) }
            let area = NSTrackingArea(rect: .zero, options: [.activeInKeyWindow, .inVisibleRect, .mouseMoved, .mouseEnteredAndExited, .cursorUpdate],
                                      owner: self)
            addTrackingArea(area)
            tracking = area
        }

        override func mouseEntered(with event: NSEvent) { track(event) }
        override func mouseMoved(with event: NSEvent) { track(event) }
        override func cursorUpdate(with event: NSEvent) { track(event) }
        override func mouseExited(with event: NSEvent) { clearHover() }

        func view(_ view: NSView, stringForToolTip tag: NSView.ToolTipTag, point: NSPoint, userData data: UnsafeMutableRawPointer?) -> String {
            region(at: point)?.help ?? ""
        }

        private func region(at point: CGPoint) -> TimelineEffectPlotRegion? {
            guard let input, input.editable, visibleRect.contains(point) else { return nil }
            return input.regions.last { $0.rect.contains(point) }
        }

        private func track(_ event: NSEvent) {
            guard !ownsPress else { return }
            guard let control = region(at: convert(event.locationInWindow, from: nil))?.control else {
                clearHover()
                return
            }
            control.kind.cursor.set()
            if hovered != control.id {
                hovered = control.id
                input?.hover(hovered)
            }
        }

        private func clearHover() {
            guard hovered != nil else { return }
            hovered = nil
            input?.hover(nil)
            if !ownsPress { NSCursor.arrow.set() }
        }

        func handle(_ event: NSEvent) -> NSEvent? {
            guard let input else { return event }
            let point = convert(event.locationInWindow, from: nil)
            switch event.type {
            case .leftMouseDown, .rightMouseDown:
                if event.type == .leftMouseDown, !event.modifierFlags.contains(.control),
                   !input.editPending, let control = region(at: point)?.control,
                   window?.makeFirstResponder(self) == true {
                    input.select(control.id)
                    drag = TimelineEffectPlotDrag(control: control, point: point, command: event.modifierFlags.contains(.command))
                    pressOrigin = control.kind == .equalizer ? point : nil
                    ownsPress = true
                    removeAllToolTips()
                    return nil
                }
                if window?.firstResponder === self {
                    _ = window?.makeFirstResponder(nil)
                } else if input.selected != nil {
                    input.select(nil)
                }
            case .flagsChanged where drag != nil:
                update(with: nil, modifiers: event.modifierFlags)
            case .leftMouseDragged where ownsPress:
                update(with: point, modifiers: event.modifierFlags)
                if let drag {
                    (drag.control.kind == .equalizer || drag.control.kind == .dynamics
                        ? NSCursor.closedHand : drag.control.kind.cursor).set()
                }
                return nil
            case .leftMouseUp where ownsPress:
                update(with: point, modifiers: event.modifierFlags)
                let released = drag
                finish()
                if let released, released.values != released.control.values { input.commit(released) }
                track(event)
                for region in input.regions { addToolTip(region.rect, owner: self, userData: nil) }
                return nil
            case .keyDown where event.keyCode == 53 && ownsPress:
                cancel()
                return nil
            case .keyDown where window?.firstResponder === self && event.isUnmodifiedDelete:
                if !event.isARepeat, !ownsPress, NSEvent.pressedMouseButtons == 0,
                   let window, window.isKeyWindow, window.attachedSheet == nil, NSApp.modalWindow == nil,
                   input.editable, !input.editPending, input.canRemoveBand,
                   let selected = input.selected, let band = selected.band,
                   input.regions.contains(where: { $0.control.id == selected && visibleRect.intersects($0.rect) }) {
                    input.removeBand(band)
                }
                return nil
            default: break
            }
            return event
        }

        private func update(with point: CGPoint?, modifiers: NSEvent.ModifierFlags) {
            guard let input, var drag else { return }
            let before = drag.values
            if let point {
                if let origin = pressOrigin {
                    guard hypot(point.x - origin.x, point.y - origin.y) > 6 else { return }
                    pressOrigin = nil
                }
                drag.move(to: point, size: input.chart.size, modifiers: modifiers)
            } else {
                drag.updateModifiers(modifiers, size: input.chart.size)
            }
            self.drag = drag
            if before != drag.values {
                input.preview(drag.values == drag.control.values ? nil : drag)
            }
        }

        private func cancel() {
            if let drag, drag.values != drag.control.values { input?.preview(nil) }
            finish()
        }

        private func finish() {
            drag = nil
            pressOrigin = nil
            ownsPress = false
            clearHover()
            NSCursor.arrow.set()
        }

        func stop() {
            if let events { NSEvent.removeMonitor(events) }
            if let lostFocus { NotificationCenter.default.removeObserver(lostFocus) }
            events = nil
            lostFocus = nil
            if ownsPress { cancel() }
        }
    }
}
