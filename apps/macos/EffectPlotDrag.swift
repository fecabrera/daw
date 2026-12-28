#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct EffectPlotControl: Equatable {
    enum Kind: Hashable {
        case equalizer, dynamics, threshold, crossover

        var cursor: SoundDeskCursor {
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

    func edit(effect: UUID, values: [String: Double]) -> EffectEdit {
        .init(operation: .parameter, id: effect, band: band, bandId: bandID, parameters: values.mapValues(EffectValue.number))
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

struct EffectPlotDrag {
    private enum Axis { case horizontal, vertical }

    let control: EffectPlotControl
    private(set) var values: [String: Double]
    private var anchor: [String: Double]
    private var offset = CGPoint.zero
    private var previous: CGPoint
    private var axis: Axis?
    private var axisAnchor: CGPoint
    private var command: Bool

    init(control: EffectPlotControl, point: CGPoint, command: Bool) {
        self.control = control
        values = control.values
        anchor = control.values
        previous = point
        axisAnchor = point
        self.command = command
    }

    mutating func updateModifiers(_ modifiers: SoundDeskEvent.ModifierFlags, size: CGSize) {
        move(to: previous, size: size, modifiers: modifiers)
    }

    mutating func move(to point: CGPoint, size: CGSize, modifiers: SoundDeskEvent.ModifierFlags) {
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

struct EffectPlotRegion: Equatable {
    let control: EffectPlotControl
    let rect: CGRect
    let help: String
}

struct EffectPlotBandActions: Sendable {
    let enabled: [UUID: Bool]
    let setEnabled: @MainActor @Sendable ([UUID], Bool) -> Void
    let remove: @MainActor @Sendable ([UUID]) -> Void
}

private struct EffectPlotMarquee {
    let origin: CGPoint
    let previous: [EffectPlotControl.ID]
    let toggle: Bool
    private(set) var active = false

    mutating func move(to point: CGPoint, chart: CGRect, regions: [EffectPlotRegion])
        -> (rect: CGRect, selection: [EffectPlotControl.ID])? {
        active = active || hypot(point.x - origin.x, point.y - origin.y) > 6
        guard active else { return nil }
        let rect = CGRect(x: min(origin.x, point.x), y: min(origin.y, point.y),
                          width: max(1, abs(point.x - origin.x)), height: max(1, abs(point.y - origin.y)))
            .intersection(chart)
        let hits = regions.compactMap { region in
            region.control.kind == .equalizer && rect.contains(CGPoint(x: region.rect.midX, y: region.rect.midY))
                ? region.control.id : nil
        }
        guard toggle else { return (rect, hits) }
        let previousIDs = Set(previous)
        let enclosed = Set(hits)
        return (rect, previous.filter { !enclosed.contains($0) } + hits.filter { !previousIDs.contains($0) })
    }
}

#if os(macOS)
struct EffectPlotInput: NSViewRepresentable {
    typealias ControlID = EffectPlotControl.ID

    let chart: CGRect
    let regions: [EffectPlotRegion]
    let editable: Bool
    let editPending: Bool
    let canRemoveBand: Bool
    let selected: [ControlID]
    let select: ([ControlID]) -> Void
    let hover: (ControlID?) -> Void
    let preview: (EffectPlotDrag?) -> Void
    let commit: (EffectPlotDrag) -> Void
    let removeBand: (UUID) -> Void
    var bandActions: EffectPlotBandActions? = nil
    var marqueePreview: (CGRect?) -> Void = { _ in }

    func makeNSView(context: Context) -> Monitor { Monitor() }

    func updateNSView(_ view: Monitor, context: Context) {
        view.input = self
    }

    static func dismantleNSView(_ view: Monitor, coordinator: ()) {
        view.stop()
    }

    final class Monitor: NSView, NSViewToolTipOwner {
        var input: EffectPlotInput? {
            didSet {
                if let drag, input?.editable != true || input?.editPending == true
                    || input?.regions.contains(where: { $0.control == drag.control }) != true {
                    cancel()
                }
                if marquee != nil && (input?.editable != true || input?.editPending == true
                    || input?.bandActions == nil || input?.regions.map({ $0.control.id }) != oldValue?.regions.map({ $0.control.id })) {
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
        private var drag: EffectPlotDrag?
        private var marquee: EffectPlotMarquee?
        private var pressOrigin: CGPoint?
        private var ownsPress = false
#if WORKFLOW_EVIDENCE
        var workflowOwnsPress: Bool { ownsPress }
#endif

        override var isFlipped: Bool { true }
        override var acceptsFirstResponder: Bool { true }
        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        override func resignFirstResponder() -> Bool {
            cancel()
            input?.select([])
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
                    self?.input?.select([])
                }
            }
            events = SoundDeskEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .leftMouseDragged, .leftMouseUp, .keyDown, .flagsChanged]) {
                [weak self] event in
                guard let self, event.window === self.window else { return event }
                let mouseButtonDown = event.type == .keyDown && SoundDeskEvent.pressedMouseButtons != 0
                return self.handle(event, mouseButtonDown: mouseButtonDown)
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

        override func mouseEntered(with event: SoundDeskEvent) { track(event) }
        override func mouseMoved(with event: SoundDeskEvent) { track(event) }
        override func cursorUpdate(with event: SoundDeskEvent) { track(event) }
        override func mouseExited(with event: SoundDeskEvent) { clearHover() }

        func view(_ view: NSView, stringForToolTip tag: NSView.ToolTipTag, point: NSPoint, userData data: UnsafeMutableRawPointer?) -> String {
            region(at: point)?.help ?? ""
        }

        private func region(at point: CGPoint) -> EffectPlotRegion? {
            guard let input, input.editable, visibleRect.contains(point) else { return nil }
            return input.regions.last { $0.rect.contains(point) }
        }

        func bandContextMenu(at point: CGPoint) -> NSMenu? {
            guard let input, !input.editPending, !ownsPress,
                  let control = region(at: point)?.control, control.kind == .equalizer,
                  let band = control.id.band, let enabled = input.bandActions?.enabled[band] else { return nil }
            let menu = NSMenu()
            menu.autoenablesItems = false
            let power = NSMenuItem(title: enabled ? "Disable" : "Enable",
                                   action: #selector(setBandEnabled(_:)), keyEquivalent: "")
            power.tag = enabled ? 0 : 1
            let remove = NSMenuItem(title: "Remove", action: #selector(removeMenuBand(_:)), keyEquivalent: "")
            remove.isEnabled = input.canRemoveBand
            let targets = input.selected.contains(control.id) ? input.selected.compactMap(\.band) : [band]
            for item in [power, remove] {
                item.target = self
                item.representedObject = targets
                menu.addItem(item)
            }
            return menu
        }

        @objc private func setBandEnabled(_ item: NSMenuItem) {
            guard let input, input.editable, !input.editPending, !ownsPress,
                  let bands = item.representedObject as? [UUID], let actions = input.bandActions,
                  !bands.isEmpty, bands.allSatisfy({ actions.enabled[$0] != nil }) else { return }
            actions.setEnabled(bands, item.tag == 1)
        }

        @objc private func removeMenuBand(_ item: NSMenuItem) {
            guard let input, input.editable, !input.editPending, !ownsPress, input.canRemoveBand,
                  let bands = item.representedObject as? [UUID], let actions = input.bandActions,
                  !bands.isEmpty, bands.allSatisfy({ actions.enabled[$0] != nil }) else { return }
            actions.remove(bands)
        }

        private func track(_ event: SoundDeskEvent) {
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
            if !ownsPress { SoundDeskCursor.arrow.set() }
        }

        func handle(_ event: SoundDeskEvent, mouseButtonDown: Bool) -> SoundDeskEvent? {
            guard let input else { return event }
            let point = convert(event.locationInWindow, from: nil)
            switch event.type {
            case .leftMouseDown, .rightMouseDown:
                if event.type == .rightMouseDown || event.modifierFlags.contains(.control) {
                    if let window, window.isKeyWindow, window.attachedSheet == nil, !SoundDeskInput.modal,
                       let menu = bandContextMenu(at: point) {
                        NSMenu.popUpContextMenu(menu, with: event, for: self)
                        return nil
                    }
                }
                if event.type == .leftMouseDown, !event.modifierFlags.contains(.control),
                   !input.editPending, let control = region(at: point)?.control,
                   window?.makeFirstResponder(self) == true {
                    if !allowsMultipleSelection(control, in: input) { input.select([control.id]) }
                    drag = EffectPlotDrag(control: control, point: point, command: event.modifierFlags.contains(.command))
                    pressOrigin = control.kind == .equalizer ? point : nil
                    ownsPress = true
                    removeAllToolTips()
                    return nil
                }
                if event.type == .leftMouseDown, !event.modifierFlags.contains(.control),
                   input.editable, !input.editPending, input.bandActions != nil,
                   region(at: point) == nil, input.chart.contains(point), visibleRect.contains(point),
                   window?.makeFirstResponder(self) == true {
                    marquee = .init(origin: point, previous: input.selected, toggle: event.modifierFlags.contains(.shift))
                    ownsPress = true
                    clearHover()
                    removeAllToolTips()
                    return nil
                }
                if window?.firstResponder === self {
                    _ = window?.makeFirstResponder(nil)
                } else if !input.selected.isEmpty {
                    input.select([])
                }
            case .flagsChanged where drag != nil:
                update(with: nil, modifiers: event.modifierFlags)
            case .leftMouseDragged where ownsPress:
                updateMarquee(to: point)
                update(with: point, modifiers: event.modifierFlags)
                if let drag {
                    (drag.control.kind == .equalizer || drag.control.kind == .dynamics
                        ? SoundDeskCursor.closedHand : drag.control.kind.cursor).set()
                }
                return nil
            case .leftMouseUp where ownsPress:
                updateMarquee(to: point)
                if let marquee, !marquee.active && !marquee.toggle { input.select([]) }
                update(with: point, modifiers: event.modifierFlags)
                let released = drag
                if pressOrigin != nil, let released, allowsMultipleSelection(released.control, in: input),
                   region(at: point)?.control.id == released.control.id {
                    selectHandle(released.control.id, in: input, shift: event.modifierFlags.contains(.shift), toggling: true)
                }
                finish()
                if let released, released.values != released.control.values { input.commit(released) }
                track(event)
                for region in input.regions { addToolTip(region.rect, owner: self, userData: nil) }
                return nil
            case .keyDown where event.keyCode == 53 && ownsPress:
                cancel()
                return nil
            case .keyDown where window?.firstResponder === self && event.isUnmodifiedDelete:
                if !event.isARepeat, !ownsPress, !mouseButtonDown,
                   let window, window.isKeyWindow, window.attachedSheet == nil, !SoundDeskInput.modal,
                   input.editable, !input.editPending, input.canRemoveBand,
                   let selected = input.selected.last, let band = selected.band,
                   input.regions.contains(where: { $0.control.id == selected && visibleRect.intersects($0.rect) }) {
                    if selected.kind == .equalizer, let actions = input.bandActions {
                        let bands = input.selected.compactMap(\.band)
                        if bands.allSatisfy({ actions.enabled[$0] != nil }) { actions.remove(bands) }
                    } else {
                        input.removeBand(band)
                    }
                }
                return nil
            default: break
            }
            return event
        }

        private func allowsMultipleSelection(_ control: EffectPlotControl, in input: EffectPlotInput) -> Bool {
            control.kind == .equalizer && input.bandActions != nil
        }

        private func selectHandle(_ id: ControlID, in input: EffectPlotInput, shift: Bool, toggling: Bool) {
            guard shift else { input.select([id]); return }
            var selection = input.selected
            if let index = selection.firstIndex(of: id) {
                selection.remove(at: index)
                if !toggling { selection.append(id) }
            } else {
                selection.append(id)
            }
            input.select(selection)
        }

        private func update(with point: CGPoint?, modifiers: SoundDeskEvent.ModifierFlags) {
            guard let input, var drag else { return }
            let before = drag.values
            if let point {
                if let origin = pressOrigin {
                    guard hypot(point.x - origin.x, point.y - origin.y) > 6 else { return }
                    pressOrigin = nil
                    if allowsMultipleSelection(drag.control, in: input) {
                        selectHandle(drag.control.id, in: input, shift: modifiers.contains(.shift), toggling: false)
                    }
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

        private func updateMarquee(to point: CGPoint) {
            guard let input, var marquee else { return }
            if let update = marquee.move(to: point, chart: input.chart.intersection(visibleRect), regions: input.regions) {
                input.marqueePreview(update.rect)
                if update.selection != input.selected { input.select(update.selection) }
            }
            self.marquee = marquee
        }

        private func cancel() {
            if let drag, drag.values != drag.control.values { input?.preview(nil) }
            if let marquee { input?.select(marquee.previous) }
            finish()
        }

        private func finish() {
            if marquee != nil { input?.marqueePreview(nil) }
            marquee = nil
            drag = nil
            pressOrigin = nil
            ownsPress = false
            clearHover()
            SoundDeskCursor.arrow.set()
        }

        func stop() {
            if let events { SoundDeskEvent.removeMonitor(events) }
            if let lostFocus { NotificationCenter.default.removeObserver(lostFocus) }
            events = nil
            lostFocus = nil
            if ownsPress { cancel() }
        }
    }
}
#else
struct EffectPlotInput: View {
    typealias ControlID = EffectPlotControl.ID

    let chart: CGRect
    let regions: [EffectPlotRegion]
    let editable: Bool
    let editPending: Bool
    let canRemoveBand: Bool
    let selected: [ControlID]
    let select: ([ControlID]) -> Void
    let hover: (ControlID?) -> Void
    let preview: (EffectPlotDrag?) -> Void
    let commit: (EffectPlotDrag) -> Void
    let removeBand: (UUID) -> Void
    var bandActions: EffectPlotBandActions? = nil
    var marqueePreview: (CGRect?) -> Void = { _ in }
    @State private var drag: EffectPlotDrag?
    @State private var marquee: EffectPlotMarquee?

    var body: some View {
        Color.clear.contentShape(Rectangle()).gesture(DragGesture(minimumDistance: 0)
            .onChanged { move in
                guard editable, !editPending else { return }
                if drag == nil && marquee == nil {
                    if let region = regions.last(where: { $0.rect.insetBy(dx: -6, dy: -6).contains(move.startLocation) }) {
                        select([region.control.id])
                        drag = .init(control: region.control, point: move.startLocation, command: false)
                    } else if bandActions != nil && chart.contains(move.startLocation) {
                        marquee = .init(origin: move.startLocation, previous: selected,
                                         toggle: SoundDeskEvent.modifierFlags.contains(.shift))
                    }
                }
                if drag != nil {
                    drag?.move(to: move.location, size: chart.size, modifiers: [])
                    preview(drag)
                } else {
                    updateMarquee(to: move.location)
                }
            }
            .onEnded { move in
                if editable && !editPending {
                    updateMarquee(to: move.location)
                    if let marquee, !marquee.active && !marquee.toggle { select([]) }
                    if let drag, drag.values != drag.control.values { commit(drag) }
                }
                resetGesture()
            })
            .onChange(of: editable && !editPending) { _, available in
                if !available {
                    if let marquee { select(marquee.previous) }
                    resetGesture()
                }
            }
    }

    private func updateMarquee(to point: CGPoint) {
        if let update = marquee?.move(to: point, chart: chart, regions: regions) {
            marqueePreview(update.rect)
            select(update.selection)
        }
    }

    private func resetGesture() {
        if drag != nil { preview(nil) }
        if marquee != nil { marqueePreview(nil) }
        drag = nil
        marquee = nil
    }
}
#endif
