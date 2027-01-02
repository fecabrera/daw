import SwiftUI

struct TimelineRangeSurface: View {
    static let cornerRadius: CGFloat = 3

    let fill: Color
    let border: Color
    let leadingHandle: Color?
    let trailingHandle: Color?

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Self.cornerRadius)
        shape.fill(fill)
            .overlay { shape.strokeBorder(border, lineWidth: 1) }
            .overlay(alignment: .leading) {
                if let leadingHandle { handle(leadingHandle).padding(.leading, 2) }
            }
            .overlay(alignment: .trailing) {
                if let trailingHandle { handle(trailingHandle).padding(.trailing, 2) }
            }
    }

    private func handle(_ tint: Color) -> some View {
        Capsule()
            .fill(tint)
            .frame(width: 2, height: 8)
    }
}

struct EditorRuler: View {
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowDisplay) private var workflowDisplay
#endif
    struct PlayheadDrag {
        private(set) var preview: UInt64?
        private var cancelled = false

        mutating func update(_ frame: UInt64) {
            if !cancelled { preview = frame }
        }

        mutating func finish(at frame: UInt64) -> UInt64? {
            defer { self = Self() }
            return cancelled ? nil : frame
        }

        mutating func cancel() -> Bool {
            guard preview != nil else { return false }
            preview = nil
            cancelled = true
            return true
        }
    }

    let label: String
    let grid: TimelineGrid
    let clock: ProjectClock
    let framesPerPoint: Double
    let limit: UInt64
    let border: Color
    @Binding var loopRange: ClosedRange<UInt64>
    @Binding var shiftHeld: Bool
    @Binding var loopEnabled: Bool
    let loopTint: Color
    let seek: (UInt64) -> Void
    @Binding var playheadDrag: PlayheadDrag
    var projection: TimelineLoopBand.Projection? = nil
    @GestureState private var pointer: CGFloat?
    @Environment(\.appearsActive) private var appearsActive
    @State private var snapFeedback = TimelineSnapFeedback<UInt64>()

    var body: some View {
        let band = TimelineRulerMetrics.loopBandHeight
        VStack(spacing: 0) {
            TimelineLoopBand(range: $loopRange, enabled: $loopEnabled, shiftHeld: $shiftHeld, activeTint: loopTint,
                             framesPerPoint: framesPerPoint, offset: grid.offset, limit: limit, grid: grid, clock: clock,
                             seek: { seek(placement($0).frame) }, projection: projection)
                .frame(height: band)
                .overlay(alignment: .bottom) { Rectangle().fill(border).frame(height: 1).allowsHitTesting(false) }
            Color.clear.frame(height: TimelineRulerMetrics.height - band).contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0)
                    .updating($pointer) { value, point, _ in point = value.location.x }
                    .onChanged { updatePlayhead(at: $0.location.x) }
                    .onEnded {
                        let destination = placement($0.location.x).frame
                        if let frame = playheadDrag.finish(at: destination), appearsActive { seek(frame) }
                        snapFeedback.reset()
                    })
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(label)
        }
        .background { grid.lines(.ruler(loopBandHeight: band)) }
        .frame(width: grid.viewport, height: TimelineRulerMetrics.height)
#if WORKFLOW_EVIDENCE
        .onChange(of: DisplaySnapshot.EditorRulerReading(label: label, width: grid.viewport, offset: grid.offset,
                                                         framesPerPoint: framesPerPoint), initial: true) { _, value in
            workflowDisplay?.workflowEditorRuler = value
        }
#endif
        .onChange(of: shiftHeld) { _, _ in
            if let pointer { updatePlayhead(at: pointer) }
        }
        .onChange(of: pointer == nil) { _, inactive in
            if inactive {
                playheadDrag = .init()
                snapFeedback.reset()
            }
        }
        .onChange(of: appearsActive) { _, active in
            if !active { _ = playheadDrag.cancel() }
        }
        .onDisappear { playheadDrag = .init() }
    }

    private func updatePlayhead(at x: CGFloat) {
        guard appearsActive else { return }
        let target = placement(x)
        playheadDrag.update(target.frame)
        if playheadDrag.preview != nil { snapFeedback.update(target.target) }
    }

    private func placement(_ x: CGFloat) -> (frame: UInt64, target: UInt64?) {
        clock.framePlacement(projection?.frame(x) ?? (x + grid.offset) * framesPerPoint, within: 0...limit,
                             scale: grid.scale, snap: !shiftHeld)
    }
}

struct TimelineLoopBand: View {
    struct Projection {
        let point: (UInt64) -> CGFloat
        let frame: (CGFloat) -> Double
    }

    enum Hit {
        case leadingHandle, trailingHandle, body, empty

        init(at x: CGFloat, start: CGFloat, end: CGFloat) {
            let slop = min(6, (end - start) / 2)
            if abs(x - start) <= slop { self = .leadingHandle }
            else if abs(x - end) <= slop { self = .trailingHandle }
            else if start <= x, x <= end { self = .body }
            else { self = .empty }
        }
    }

    struct Pointer {
        enum Release { case editRange, toggle, seek }

        private(set) var dragged = false

        mutating func move(_ translation: CGSize) {
            dragged = dragged || hypot(translation.width, translation.height) >= 2
        }

        mutating func release(_ translation: CGSize, hit: Hit) -> Release {
            move(translation)
            defer { self = Pointer() }
            if dragged { return .editRange }
            return hit == .empty ? .seek : .toggle
        }
    }

    @Binding var range: ClosedRange<UInt64>
    @Binding var enabled: Bool
    @Binding var shiftHeld: Bool
    let activeTint: Color
    let framesPerPoint: Double
    let offset: CGFloat
    let limit: UInt64
    let grid: TimelineGrid
    let clock: ProjectClock
    let seek: (CGFloat) -> Void
    var projection: Projection? = nil

    @GestureState private var drag: DragGesture.Value?
    @State private var pointer = Pointer()
    @State private var snapFeedback = TimelineSnapFeedback<UInt64>()

    var body: some View {
        GeometryReader { geometry in
            let current = pointer.dragged ? drag.map { draggedRange($0, free: shiftHeld).range } ?? range : range
            let start = point(current.lowerBound)
            let end = point(current.upperBound)
            let tint = enabled ? activeTint : Color.secondary

            ZStack(alignment: .topLeading) {
                Color.clear
                if start < geometry.size.width, end >= 0 {
                    TimelineRangeSurface(fill: tint.opacity(enabled ? 0.32 : 0.12),
                                         border: tint.opacity(0.65),
                                         leadingHandle: tint, trailingHandle: tint)
                        .frame(width: max(1, end - start))
                        .padding(.vertical, TimelineRulerMetrics.rangeVerticalInset)
                        .offset(x: start)
                }
                grid.lines(.labels(highlight: enabled ? start..<end : nil))
            }
            .clipped()
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .updating($drag) { drag, value, _ in value = drag }
                .onChanged { drag in
                    pointer.move(drag.translation)
                    if pointer.dragged { snapFeedback.update(draggedRange(drag, free: shiftHeld).target) }
                }
                .onEnded { drag in
                    defer { snapFeedback.reset() }
                    switch pointer.release(drag.translation, hit: hit(at: drag.startLocation.x)) {
                    case .editRange:
                        let placement = draggedRange(drag, free: shiftHeld)
                        snapFeedback.update(placement.target)
                        if placement.range != range { range = placement.range }
                    case .toggle:
                        enabled.toggle()
                    case .seek:
                        seek(drag.location.x)
                    }
                })
        }
        .onChange(of: shiftHeld) { _, free in
            if pointer.dragged, let drag { snapFeedback.update(draggedRange(drag, free: free).target) }
        }
        .onChange(of: drag == nil) { _, inactive in
            if inactive {
                pointer = Pointer()
                snapFeedback.reset()
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Loop selection")
        .accessibilityValue(enabled ? "On" : "Off")
        .accessibilityAction(named: "Toggle Loop") { enabled.toggle() }
        .accessibilityChildren {
            VStack {
                endpoint("Loop start", frame: range.lowerBound, bounds: 0...(range.upperBound - 1)) {
                    range = $0...range.upperBound
                }
                endpoint(
                    "Loop end", frame: range.upperBound, bounds: (range.lowerBound + 1)...max(limit, range.upperBound)
                ) {
                    range = range.lowerBound...$0
                }
            }
            .accessibilityElement(children: .contain)
        }
    }

    private func point(_ frame: UInt64) -> CGFloat {
        projection?.point(frame) ?? Double(frame) / framesPerPoint - offset
    }

    private func frame(at point: CGFloat) -> Double {
        projection?.frame(point) ?? (point + offset) * framesPerPoint
    }

    private func hit(at x: CGFloat) -> Hit {
        Hit(at: x, start: point(range.lowerBound), end: point(range.upperBound))
    }

    private func draggedRange(_ drag: DragGesture.Value, free: Bool)
        -> (range: ClosedRange<UInt64>, target: UInt64?) {
        let delta = drag.translation.width
        guard delta != 0 else { return (range, nil) }
        let start = point(range.lowerBound)
        let end = point(range.upperBound)
        let origin = drag.startLocation.x
        let maximum = max(limit, range.upperBound)
        func frame(_ position: Double, within bounds: ClosedRange<UInt64>) -> (frame: UInt64, target: UInt64?) {
            clock.framePlacement(position, within: bounds, scale: grid.scale, snap: !free)
        }
        switch Hit(at: origin, start: start, end: end) {
        case .leadingHandle:
            let left = frame(self.frame(at: start + delta), within: 0...(range.upperBound - 1))
            return (left.frame...range.upperBound, left.target)
        case .trailingHandle:
            let right = frame(self.frame(at: end + delta), within: (range.lowerBound + 1)...maximum)
            return (range.lowerBound...right.frame, right.target)
        case .body:
            let length = range.upperBound - range.lowerBound
            let movedStart = frame(self.frame(at: start + delta), within: 0...(maximum - length))
            return (movedStart.frame...(movedStart.frame + length), movedStart.target)
        case .empty:
            let anchor = frame(self.frame(at: origin), within: 0...maximum)
            let target = frame(self.frame(at: drag.location.x), within: 0...maximum)
            if anchor.frame == target.frame { return (range, nil) }
            return (min(anchor.frame, target.frame)...max(anchor.frame, target.frame), target.target)
        }
    }

    private func endpoint(
        _ label: String, frame: UInt64, bounds: ClosedRange<UInt64>, update: @escaping (UInt64) -> Void
    ) -> some View {
        Color.clear
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
            .accessibilityValue("\(frame) frames")
            .accessibilityAdjustableAction {
                switch $0 {
                case .increment where frame < bounds.upperBound:
                    let next = frame + 1
                    let target = clock.nearestGridFrame(to: next, within: next...bounds.upperBound, scale: grid.scale)
                    snapFeedback.update(target)
                    snapFeedback.reset()
                    update(target ?? bounds.upperBound)
                case .decrement where frame > bounds.lowerBound:
                    let previous = frame - 1
                    let target = clock.nearestGridFrame(to: previous, within: bounds.lowerBound...previous, scale: grid.scale)
                    snapFeedback.update(target)
                    snapFeedback.reset()
                    update(target ?? bounds.lowerBound)
                default: break
                }
            }
    }
}
