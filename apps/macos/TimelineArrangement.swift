#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

struct TimelineArrangementVisibility {
    let expanded: Binding<Bool>
    let visible: (TimelineArrangementEdit.Lane) -> Binding<Bool>
}

struct TimelineArrangementVisibilityItems: View {
    let visibility: TimelineArrangementVisibility

    var body: some View {
        Toggle("Show Arrangement Lanes", isOn: visibility.expanded)
        Divider()
        ForEach(TimelineArrangementEdit.Lane.allCases, id: \.self) { lane in
            Toggle(lane.title, isOn: visibility.visible(lane))
        }
    }
}

struct TimelineArrangement: View {
    typealias Lane = TimelineArrangementEdit.Lane
    typealias Key = TimelineArrangementEdit.Item

    private enum ClickTarget: Equatable {
        case event(Key)
        case space(Lane)
    }

    struct Event: Identifiable {
        let id: Key
        var frame: UInt64
        var end: UInt64?
        var name: String = ""
        var bpm: Double?
        var signature: SoundDeskProject.Signature?
        var tempoOrigin = false

        var title: String {
            if let bpm { return bpm.formatted(.number.precision(.fractionLength(0...6))) + " BPM" }
            if let signature { return "\(signature.numerator)/\(signature.denominator)" }
            return name
        }

        var isProtected: Bool { tempoOrigin || (id.lane == .signature && frame == 0) }
    }

    private enum TempoHover: Equatable {
        case point(Key)
        case insertion(CGPoint)
    }

    private struct Draft: Identifiable {
        let event: Event
        let adding: Bool
        var tempo: String
        var numerator: String
        var denominator: String
        var id: Key { event.id }

        init(_ event: Event, adding: Bool = false) {
            self.event = event
            self.adding = adding
            tempo = event.bpm.map { String(Float($0)) } ?? ""
            numerator = event.signature.map { String($0.numerator) } ?? ""
            denominator = event.signature.map { String($0.denominator) } ?? ""
        }
    }

    private struct Drag {
        let event: Event
        let edge: TimelineArrangementEdit.Edge?
        let linkedEvent: Event?
        let initialOffset: CGFloat
        var copyID: UUID?
        var tempoMotion: TempoDragMotion?
        var rawBPM: Double?
        var previousY: CGFloat = 0
        var delta: Int64 = 0
        var bpm: Double?
    }

    let project: SoundDeskProject
    let pendingTempo: SoundDeskPlayback.TempoPreview?
    let lanes: [Lane]
    let visibility: TimelineArrangementVisibility
    let grid: TimelineGrid
    let headerWidth: CGFloat
    let gutter: CGFloat
    let trackBackground: Color
    let laneBackground: Color
    let trackBorder: Color
    let accent: Color
    let playhead: () -> UInt64
    let frameLimit: UInt64
    let editable: Bool
    let addButtonsAvailable: Bool
    let shiftHeld: Bool
    let optionHeld: Bool
    let cancellation: Int
    @Binding var selection: Set<Key>
    @Binding var dragging: Bool
    let apply: (TimelineArrangementEdit) -> Void
    let seek: (UInt64) -> Void

    @State private var draft: Draft?
    @State private var renameKey: Key?
    @State private var hover: (lane: Lane, x: CGFloat)?
    @State private var tempoPointer: CGPoint?
    @State private var drag: Drag?
    @State private var clicks = PointerClickSequence<ClickTarget>()
    @GestureState private var pointerDragging = false
    @State private var snapFeedback = TimelineSnapFeedback<UInt64>()
    @State private var tempoContactFeedback = TimelineSnapFeedback<Key>()
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowScenario) private var workflowScenario
    @Environment(\.soundDeskWorkflowDisplay) private var workflowDisplay
#endif

    private static let rowHeight = TimelineRulerMetrics.loopBandHeight
    private static let blockHeight = rowHeight - 2 * TimelineRulerMetrics.rangeVerticalInset
    private static let tempoHitRadius: CGFloat = 6
    static func rowHeight(for lane: Lane) -> CGFloat { lane == .tempo ? 2 * rowHeight : rowHeight }

    static func height(lanes: some Sequence<Lane>) -> CGFloat {
        lanes.reduce(0) { $0 + rowHeight(for: $1) }
    }

    static func events(in project: SoundDeskProject, lane: Lane,
                       pendingTempo: SoundDeskPlayback.TempoPreview? = nil) -> [Event] {
        switch lane {
        case .marker:
            return (project.markers ?? []).compactMap { marker in
                guard let id = marker.id else { return nil }
                let end = project.clock.markerEnd(marker)
                return Event(id: .init(lane: lane, id: id), frame: marker.startFrame,
                             end: end >= Double(UInt64.max) ? UInt64.max : UInt64(end), name: marker.name)
            }
        case .tempo:
            let events = pendingTempo?.events ?? project.timing?.tempos ?? []
            if events.isEmpty {
                return [Event(id: .init(lane: lane, id: nil), frame: 0,
                              bpm: pendingTempo?.bpm ?? project.tempoBpm ?? 120, tempoOrigin: true)]
            }
            return events.enumerated().map { index, tempo in
                Event(id: .init(lane: lane, id: tempo.id), frame: tempo.startFrame, bpm: tempo.bpm, tempoOrigin: index == 0)
            }
        case .signature:
            let events = project.timing?.signatures ?? []
            if events.isEmpty {
                return [Event(id: .init(lane: lane, id: nil), frame: 0, signature: project.timeSignature ?? .commonTime)]
            }
            return events.enumerated().map { index, event in
                Event(id: .init(lane: lane, id: event.id), frame: event.startFrame,
                      end: events.indices.contains(index + 1) ? events[index + 1].startFrame : nil,
                      signature: event.signature)
            }
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            ForEach(lanes, id: \.self) { lane in
                HStack(spacing: 0) {
                    HStack {
                        Text(lane.title).font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                        Spacer()
                        Button { add(lane, at: playhead(), editValue: false) } label: {
                            Image(systemName: "plus")
                                .font(.system(size: 10, weight: .semibold))
                                .frame(width: 22, height: 22)
#if WORKFLOW_EVIDENCE
                                .background {
                                    ArrangementAddButtonCheck(previewing: workflowScenario?.arrangementPreview == true && dragging)
                                }
#endif
                        }
                        .buttonStyle(SoundDeskControlStyle(cornerRadius: MixToggle.cornerRadius))
                        .disabled(!addButtonsAvailable)
                        .allowsHitTesting(editable && !dragging)
                        .help("Add \(lane.eventName) at playhead")
                        .accessibilityLabel("Add \(lane.eventName) at playhead")
                    }
                    .padding(.leading, 12).padding(.trailing, 8)
                    .frame(width: headerWidth, height: Self.rowHeight(for: lane), alignment: .leading)
                    .background(trackBackground)
                    .contextMenu {
                        Button("Add \(lane.eventName.capitalized)") { add(lane, at: playhead(), editValue: false) }
                            .disabled(!editable || dragging)
                        Divider()
                        TimelineArrangementVisibilityItems(visibility: visibility)
                    }
                    .overlay(alignment: .trailing) { Rectangle().fill(trackBorder).frame(width: 1) }
                    Color.clear.frame(width: gutter)
                    laneView(lane)
                }
                .frame(height: Self.rowHeight(for: lane))
                .overlay(alignment: .bottom) {
                    Rectangle().fill(trackBorder).frame(height: 1).allowsHitTesting(false)
                }
            }
        }
        .background(laneBackground)
#if WORKFLOW_EVIDENCE
        .onChange(of: workflowScenario?.arrangementPreview) { _, preview in
            guard preview == true, let marker = Self.events(in: project, lane: .marker).first else {
                cancelDrag()
                return
            }
            let midpoint = (x(at: marker.frame) + (marker.end.map(x(at:)) ?? grid.viewport)) / 2
            move(marker, events: Self.events(in: project, lane: .marker),
                 startX: midpoint, translation: CGSize(width: grid.scale, height: 0))
            precondition(drag?.delta != nil && drag?.delta != 0, "The Marker must preview a move.")
        }
#endif
        .onChange(of: cancellation) { _, _ in
            clicks = .init()
            cancelDrag()
        }
        .onChange(of: editable) { _, enabled in if !enabled { cancelDrag() } }
        .onChange(of: pointerDragging) { _, active in if !active { cancelDrag() } }
        .onDisappear { cancelDrag() }
        .sheet(item: $draft) { draft in
            eventEditor(draft).tint(accent)
        }
    }

    private func x(at frame: UInt64) -> CGFloat {
        Double(frame) / Double(project.sampleRateHz) * grid.scale - grid.offset
    }

    private func placement(at x: CGFloat, snap: Bool = true) -> (frame: UInt64, target: UInt64?) {
        let position = (x + grid.offset) / grid.scale * Double(project.sampleRateHz)
        return project.clock.framePlacement(position, within: 0...frameLimit, scale: grid.scale, snap: snap && !shiftHeld)
    }

    private func laneView(_ lane: Lane) -> some View {
        let events = Self.events(in: project, lane: lane, pendingTempo: pendingTempo)
        let originals = Dictionary(uniqueKeysWithValues: events.map { ($0.id, $0) })
        let display = displayedEvents(events)
        let tempoGroups = lane == .tempo ? Dictionary(grouping: display, by: \.frame) : [:]
        let tempoRange = tempoRange(of: events)
        let tempoHover = lane == .tempo ? tempoHover(events, groups: tempoGroups, range: tempoRange) : nil
#if WORKFLOW_EVIDENCE
        let workflowTargets: DisplaySnapshot.TempoTargets? = if lane == .tempo,
            workflowScenario?.tempoEvidence == true, let event = events.dropFirst().first {
            tempoTargets(event, range: tempoRange)
        } else {
            nil
        }
        let workflowPresentation: DisplaySnapshot.TempoPresentation? = if lane == .tempo, workflowScenario?.tempoEvidence == true {
            .init(points: display.map { .init(id: $0.id.id, frame: $0.frame, bpm: $0.bpm ?? 120) },
                  pending: pendingTempo != nil)
        } else { nil }
#endif
        return ZStack(alignment: .topLeading) {
            Color.clear
                .contentShape(Rectangle())
                .onTapGesture(coordinateSpace: .local) { point in
                    if clicks.isDoubleClick(on: .space(lane), event: SoundDeskInput.event) {
                        addAtPointer(lane, x: point.x)
                    } else {
                        selection.removeAll()
                    }
                }
                .contextMenu {
                    Button("Add \(lane.eventName.capitalized)") {
                        if let hover, hover.lane == lane { addAtPointer(lane, x: hover.x) }
                        else { add(lane, at: playhead(), editValue: true) }
                    }
                    .disabled(!editable || dragging)
                }
            if lane == .tempo {
                tempoLine(display, range: tempoRange, hover: tempoHover)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
                ForEach(display) { event in
                    tempoLabel(event, coincident: tempoGroups[event.frame] ?? [], range: tempoRange)
                }
            }
            ForEach(display) { event in
                if let original = originals[event.id] {
                    eventBlock(event, original: original, events: events, coincident: tempoGroups[event.frame] ?? [],
                               tempoRange: tempoRange)
                }
            }
        }
        .frame(width: grid.viewport, height: Self.rowHeight(for: lane))
        .background { grid.lines(.lanes) }
        .coordinateSpace(.named(lane))
#if os(macOS)
        .background {
            if lane == .tempo {
                WorkspaceZoomInput(pointerHover: { point in
                    if tempoPointer != point { tempoPointer = point }
                }) { _, _ in false }
                    .accessibilityHidden(true)
            }
        }
#endif
        .onContinuousHover { phase in
            switch phase {
            case .active(let point):
                hover = (lane, point.x)
#if !os(macOS)
                if lane == .tempo { tempoPointer = point }
#endif
            case .ended:
                if lane == .tempo { tempoPointer = nil }
            }
        }
#if WORKFLOW_EVIDENCE
        .onGeometryChange(for: DisplaySnapshot.TempoTargets?.self, of: { geometry in
            guard let workflowTargets else { return nil }
            precondition(abs(geometry.size.height - 2 * TimelineRulerMetrics.loopBandHeight) < 0.01,
                         "The Tempo lane must be twice the other arrangement lanes' height.")
            let bounds = CGRect(origin: .zero, size: geometry.size)
            guard bounds.contains(workflowTargets.point), bounds.contains(workflowTargets.space) else { return nil }
            let origin = geometry.frame(in: .global).origin
            return .init(point: CGPoint(x: origin.x + workflowTargets.point.x, y: origin.y + workflowTargets.point.y),
                         space: CGPoint(x: origin.x + workflowTargets.space.x, y: origin.y + workflowTargets.space.y),
                         insertion: CGPoint(x: origin.x + workflowTargets.insertion.x, y: origin.y + workflowTargets.insertion.y),
                         frame: workflowTargets.frame)
        }) { targets in
            if lane == .tempo { workflowDisplay?.workflowTempoTargets = targets }
        }
        .onChange(of: tempoHover, initial: true) { _, value in
            if lane == .tempo, workflowScenario?.tempoEvidence == true {
                workflowDisplay?.workflowTempoHover = switch value {
                case .point: "point"
                case .insertion: "preview"
                case nil: nil
                }
            }
        }
        .onChange(of: drag?.copyID, initial: true) { _, id in
            if lane == .tempo, workflowScenario?.tempoEvidence == true {
                workflowDisplay?.workflowTempoCopyPreview = id != nil
            }
        }
        .onChange(of: drag?.bpm, initial: true) { _, bpm in
            if lane == .tempo, workflowScenario?.tempoEvidence == true {
                workflowDisplay?.workflowTempoDropBPM = bpm
            }
        }
        .onChange(of: workflowPresentation, initial: true) { _, presentation in
            if lane == .tempo { workflowDisplay?.workflowTempoPresentation = presentation }
        }
#endif
        .clipped()
    }

    private func eventBlock(_ event: Event, original: Event, events: [Event], coincident: [Event],
                            tempoRange: ClosedRange<Double>) -> some View {
        let tempo = event.id.lane == .tempo
        let point = tempoPosition(event, range: tempoRange)
        let start = tempo ? point.x - Self.tempoHitRadius : x(at: event.frame)
        let hit = tempo ? tempoHit(event, in: coincident, range: tempoRange) : .zero
        let verticalInset = tempo ? hit.minY : TimelineRulerMetrics.rangeVerticalInset
        let end = tempo ? point.x + Self.tempoHitRadius : event.end.map(x(at:)) ?? grid.viewport
        let left = max(0, start)
        let width = max(0, min(grid.viewport, end) - left)
        let selected = selection.contains(event.id)
        let leadingHandle = !tempo && start >= 0
        let trailingHandle = !tempo && end <= grid.viewport
        let handleTint: Color = selected ? .primary : .secondary
        return ZStack(alignment: .leading) {
            if !tempo, width > 0 {
                // Leave the real edges outside the clip when a section runs offscreen.
                let bleed = TimelineRangeSurface.cornerRadius + 1
                let surfaceStart = max(-bleed, start)
                let surfaceEnd = min(grid.viewport + bleed, end)
                Color.clear
                    .overlay(alignment: .leading) {
                        TimelineRangeSurface(fill: selected ? Color.primary.opacity(0.16) : trackBorder.opacity(0.35),
                                             border: selected ? Color.primary.opacity(0.55) : Color.secondary.opacity(0.65),
                                             leadingHandle: leadingHandle ? handleTint.opacity(original.isProtected ? 0.45 : 1) : nil,
                                             trailingHandle: trailingHandle ? handleTint.opacity(event.end == nil ? 0.45 : 1) : nil)
                            .frame(width: surfaceEnd - surfaceStart)
                            .offset(x: surfaceStart - left)
                    }
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
            if renameKey == event.id {
                InlineNameField(label: "Section name", name: event.name, fontSize: 11,
                                        commit: { commitRename(event.id, name: $0) }, cancel: { renameKey = nil })
                    .frame(height: Self.blockHeight)
                    .focusedValue(\.soundDeskTextEditing, true)
                    .padding(.leading, leadingHandle ? 6 : 3)
                    .padding(.trailing, trailingHandle ? 6 : 3)
            } else if tempo {
                Color.clear
            } else {
                Text(event.title)
                    .font(.caption)
                    .lineLimit(1)
                    .padding(.leading, 6)
                    .padding(.trailing, trailingHandle ? 6 : 0)
            }
        }
        .frame(width: width, height: tempo ? hit.height : Self.blockHeight, alignment: .leading)
        .clipped()
        .contentShape(Rectangle())
        .modifier(TimelineClipHoverPointer { point in
            guard editable, renameKey == nil, !tempo else { return nil }
            let edge = if let drag {
                drag.event.id == original.id ? drag.edge : nil
            } else {
                trimEdge(of: event, at: left + point.x)
            }
            guard let edge else { return nil }
            return TimelineClipEdgePointer.style(
                TimelineClipEdgePointer.cursor(for: .trim, left: edge == .left, option: false, shift: shiftHeld))
        })
        .offset(x: left, y: verticalInset)
        .allowsHitTesting(width > 0)
        .accessibilityHidden(width == 0)
        .accessibilityElement(children: renameKey == event.id ? .contain : .ignore)
        .accessibilityLabel(event.title)
        .accessibilityValue("Frame \(event.frame)")
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { select(event.id, extending: false) }
        .onTapGesture {
            let event = SoundDeskInput.event
            if clicks.isDoubleClick(on: .event(original.id), event: event) {
                if !tempo {
                    edit(original)
                } else if !original.isProtected {
                    remove([original.id])
                } else {
                    select(original.id, extending: false)
                }
            } else {
                let modifiers = event?.modifierFlags ?? SoundDeskEvent.modifierFlags
                select(original.id, extending: !modifiers.intersection([.shift, .command]).isEmpty)
            }
        }
        .gesture(DragGesture(minimumDistance: 4, coordinateSpace: .named(event.id.lane))
            .updating($pointerDragging) { _, active, _ in active = true }
            .onChanged { gesture in
                move(original, events: events, startX: gesture.startLocation.x, translation: gesture.translation)
            }
            .onEnded { gesture in
                defer { cancelDrag() }
                guard drag?.event.id == original.id else { return }
                let inside = (0...grid.viewport).contains(gesture.location.x)
                    && (original.id.lane == .tempo || (0...Self.rowHeight).contains(gesture.location.y))
                guard inside else { return }
                move(original, events: events, startX: gesture.startLocation.x, translation: gesture.translation)
                guard let drag, drag.delta != 0 || drag.bpm != nil else { return }
                let ids = selection.filter { $0.lane == original.id.lane }.compactMap(\.id)
                if tempo {
                    if let matching = matchingTempoPoint(for: drag, in: events), !original.isProtected || drag.copyID != nil {
                        select(matching.id, extending: false)
                    } else if let id = drag.copyID {
                        select(.init(lane: .tempo, id: id), extending: false)
                    }
                }
                apply(.init(operation: .move, item: original.id, bpm: drag.bpm, selected: ids,
                            delta: drag.delta, edge: drag.edge, linked: drag.linkedEvent != nil, copyId: drag.copyID))
            }, isEnabled: editable && renameKey == nil)
        .contextMenu {
            if event.id.lane == .marker { Button("Seek here") { seek(event.frame) } }
            if event.id.lane == .signature, let hover, hover.lane == .signature {
                Button("Add Time Signature Here") { addAtPointer(.signature, x: hover.x) }
                    .disabled(!editable || dragging)
            }
            Button("Edit…") { edit(original) }.disabled(!editable)
            if event.id.lane != .signature {
                ForEach(events.filter { $0.frame == event.frame && $0.id != event.id }) { coincident in
                    Button("Edit \(coincident.title)…") { edit(coincident) }.disabled(!editable)
                }
            }
            Button("Delete", role: .destructive) {
                remove(selection.contains(event.id) ? Array(selection) : [event.id])
            }
            .disabled(!editable || original.isProtected)
        }
    }

    private func tempoRange(of events: [Event]) -> ClosedRange<Double> {
        let values = events.compactMap(\.bpm)
        let low = values.min() ?? 120
        let high = values.max() ?? 120
        let padding = max(10, (high - low) * 0.1)
        return max(0.01, low - padding)...(high + padding)
    }

    private func tempoY(_ bpm: Double, range: ClosedRange<Double>) -> CGFloat {
        let fraction = min(1, max(0, (bpm - range.lowerBound) / (range.upperBound - range.lowerBound)))
        let height = Self.rowHeight(for: .tempo)
        return height - 5 - fraction * (height - 10)
    }

    private func tempoPosition(_ event: Event, range: ClosedRange<Double>) -> CGPoint {
        CGPoint(x: x(at: event.frame), y: tempoY(event.bpm ?? 120, range: range))
    }

    private func tempoHit(_ event: Event, in events: [Event], range: ClosedRange<Double>) -> CGRect {
        let point = tempoPosition(event, range: range)
        var top = point.y - Self.tempoHitRadius
        var bottom = point.y + Self.tempoHitRadius
        for other in events where other.frame == event.frame && other.id != event.id {
            let y = tempoPosition(other, range: range).y
            let midpoint = (point.y + y) / 2
            if y < point.y { top = max(top, midpoint) }
            if y > point.y { bottom = min(bottom, midpoint) }
        }
        return CGRect(x: point.x - Self.tempoHitRadius, y: top, width: 2 * Self.tempoHitRadius, height: bottom - top)
    }

    private func tempoLabel(_ event: Event, coincident: [Event], range: ClosedRange<Double>) -> some View {
        let point = tempoPosition(event, range: range)
        let inset: CGFloat = 8
        let labelHeight = Self.rowHeight
        let left = max(0, point.x)
        let width = max(0, min(grid.viewport, point.x + 84) - left)
        let gap: CGFloat = 14
        let siblings = coincident.sorted { ($0.bpm ?? 120) > ($1.bpm ?? 120) }
        var center = 8 - gap
        for (index, sibling) in siblings.enumerated() {
            let lowest = Self.rowHeight(for: .tempo) - 8 - CGFloat(siblings.count - index - 1) * gap
            center = min(lowest, max(center + gap, tempoPosition(sibling, range: range).y))
            if sibling.id == event.id { break }
        }
        return Text(event.title)
            .font(.caption)
            .lineLimit(1)
            .padding(.leading, inset)
            .frame(width: width, height: labelHeight, alignment: .leading)
            .clipped()
            .offset(x: left, y: center - labelHeight / 2)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    private func tempoHover(_ events: [Event], groups: [UInt64: [Event]], range: ClosedRange<Double>) -> TempoHover? {
        guard let pointer = tempoPointer, !dragging else { return nil }
        if let event = events.last(where: { tempoHit($0, in: groups[$0.frame] ?? [], range: range).contains(pointer) }) {
            return .point(event.id)
        }
        guard editable else { return nil }
        let clock = project.clock
        let current = clock.timing(at: placement(at: pointer.x, snap: false).frame).bpm
        guard abs(pointer.y - tempoY(current, range: range)) <= Self.tempoHitRadius else { return nil }
        let frame = placement(at: pointer.x).frame
        if let event = events.last(where: { $0.frame == frame }) {
            return .point(event.id)
        }
        let point = CGPoint(x: x(at: frame), y: tempoY(clock.timing(at: frame).bpm, range: range))
        return (0...grid.viewport).contains(point.x) ? .insertion(point) : nil
    }

    private func tempoLine(_ events: [Event], range: ClosedRange<Double>, hover: TempoHover?) -> some View {
        Canvas { context, size in
            for (index, event) in events.enumerated() {
                let start = x(at: event.frame)
                let y = tempoY(event.bpm ?? 120, range: range)
                let next = events.indices.contains(index + 1) ? events[index + 1] : nil
                let end = next.map { x(at: $0.frame) } ?? size.width
                guard end >= 0, start <= size.width else { continue }
                let nextY = next.map { tempoY($0.bpm ?? 120, range: range) } ?? y
                func height(at x: CGFloat) -> CGFloat {
                    end == start ? y : y + (nextY - y) * (x - start) / (end - start)
                }
                let left = max(0, start)
                let right = min(end, size.width)
                let line = Path {
                    $0.move(to: CGPoint(x: left, y: height(at: left)))
                    $0.addLine(to: CGPoint(x: right, y: start == end ? nextY : height(at: right)))
                }
                context.stroke(line, with: .color(.secondary), lineWidth: 1)
                if start >= 0 {
                    let dot = Path(ellipseIn: CGRect(x: start - 3, y: y - 3, width: 6, height: 6))
                    context.fill(dot, with: .color(selection.contains(event.id) ? accent : .primary))
                }
            }
            switch hover {
            case .point(let id):
                if let event = events.first(where: { $0.id == id }) {
                    let center = tempoPosition(event, range: range)
                    let ring = Path(ellipseIn: CGRect(x: center.x - 5, y: center.y - 5, width: 10, height: 10))
                    context.stroke(ring, with: .color(accent), lineWidth: 1)
                }
            case .insertion(let center):
                let dot = Path(ellipseIn: CGRect(x: center.x - 3, y: center.y - 3, width: 6, height: 6))
                context.fill(dot, with: .color(accent.opacity(0.35)))
                context.stroke(dot, with: .color(accent), lineWidth: 1)
            case nil: break
            }
        }
    }

    private func addAtPointer(_ lane: Lane, x: CGFloat) {
        guard editable else { return }
        let snapped = placement(at: x)
        snapFeedback.update(snapped.target)
        snapFeedback.reset()
        add(lane, at: snapped.frame, editValue: lane == .signature)
    }

    private func add(_ lane: Lane, at frame: UInt64, editValue: Bool) {
        guard editable, !dragging else { return }
        if lane != .marker, let event = Self.events(in: project, lane: lane).last(where: { $0.frame == frame }) {
            select(event.id, extending: false)
            return
        }
        let id = UUID()
        let timing = project.clock.timing(at: frame)
        let event = Event(id: .init(lane: lane, id: id), frame: frame,
                          signature: lane == .signature ? timing.signature : nil)
        if lane == .signature, editValue {
            draft = Draft(event, adding: true)
        } else {
            select(event.id, extending: false)
            apply(.init(operation: .add, lane: lane, id: id, frame: frame))
        }
    }

    private func select(_ key: Key, extending: Bool) {
        if extending {
            if selection.remove(key) == nil { selection.insert(key) }
        } else {
            selection = [key]
        }
    }

    private func remove(_ items: [Key]) {
        guard editable, !dragging else { return }
        apply(.init(operation: .delete, items: items))
        selection.removeAll()
    }

    private func edit(_ event: Event) {
        guard editable else { return }
        select(event.id, extending: false)
        if event.id.lane == .marker {
            renameKey = event.id
        } else {
            draft = Draft(event)
        }
    }

    private func commitRename(_ key: Key, name: String) {
        renameKey = nil
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        apply(.init(operation: .edit, item: key, name: name))
    }


    private func eventEditor(_ initial: Draft) -> some View {
        ArrangementEventEditor(initial: initial, cancel: { draft = nil }) { edit in
            select(initial.event.id, extending: false)
            draft = nil
            apply(edit)
        }
    }

    private func trimEdge(of event: Event, at point: CGFloat) -> TimelineArrangementEdit.Edge? {
        guard event.id.lane != .tempo else { return nil }
        if !event.isProtected, abs(point - x(at: event.frame)) <= 5 { return .left }
        if let end = event.end, abs(point - x(at: end)) <= 5 { return .right }
        return nil
    }

    private func move(_ event: Event, events: [Event], startX: CGFloat, translation: CGSize) {
        guard editable else { return }
        if drag == nil {
            clicks = .init()
            let tempo = event.id.lane == .tempo
            let copyID = tempo && (SoundDeskInput.event?.modifierFlags.contains(.option) ?? optionHeld) ? UUID() : nil
            let edge = trimEdge(of: event, at: startX)
            guard !event.isProtected || tempo || edge == .right else { return }
            let linkedEvent: Event? = switch edge {
            case .left: events.last { $0.id != event.id && $0.end == event.frame }
            case .right: events.first { $0.id != event.id && $0.frame == event.end }
            case nil: nil
            }
            if !selection.contains(event.id) { select(event.id, extending: false) }
            drag = Drag(event: event, edge: edge, linkedEvent: linkedEvent,
                        initialOffset: grid.offset,
                        copyID: copyID,
                        tempoMotion: tempo ? .init(allowsTimeMove: !event.isProtected || copyID != nil) : nil,
                        rawBPM: event.bpm)
            dragging = true
        }
        guard var cursor = drag, cursor.event.id == event.id else { return }
        let tempoTranslation = cursor.tempoMotion?.move(to: translation)
        if let tempoTranslation, let bpm = cursor.rawBPM {
            let y = tempoTranslation.height
            let change = Double(y - cursor.previousY) * (shiftHeld ? 0.1 : 1)
            if change != 0 {
                let raw = min(Double(Float.greatestFiniteMagnitude), max(1, bpm - change))
                cursor.rawBPM = raw
                let revised = raw.rounded()
                cursor.bpm = revised == cursor.event.bpm ? nil : revised
            }
            cursor.previousY = y
        }
        let horizontal = tempoTranslation?.width ?? (translation.width + grid.offset - cursor.initialOffset)
        var frameTarget: UInt64?
        if tempoTranslation != nil && horizontal == 0 {
            cursor.delta = 0
        } else {
            let anchor = cursor.edge == .right ? event.end ?? event.frame : event.frame
            let delta = horizontal / grid.scale * Double(project.sampleRateHz)
            let minimum: UInt64 = cursor.edge == .right ? event.frame + 1 : (event.id.lane == .signature ? 1 : 0)
            var maximum = max(frameLimit, anchor)
            if let end = event.end, cursor.linkedEvent == nil,
               cursor.edge == .left || (event.id.lane == .signature && cursor.edge == nil) {
                maximum = min(maximum, end - 1)
            }
            guard minimum <= maximum else { return }
            let destination = snappedDestination(Double(anchor) + delta, bounds: minimum...maximum,
                                                 events: events, key: event.id)
            let displacement = Double(destination.frame) - Double(anchor)
            cursor.delta = Int64(min(Double(Int64.max).nextDown, max(Double(Int64.min), displacement)))
            if cursor.delta != 0 { frameTarget = destination.target }
        }
        let contact = matchingTempoPoint(for: cursor, in: events)
        let reachedContact = tempoContactFeedback.reached(contact?.id)
        let reachedFrame = snapFeedback.reached(frameTarget)
        if reachedContact || reachedFrame { TimelineSnapFeedback<UInt64>.pulse() }
#if WORKFLOW_EVIDENCE
        if reachedContact, workflowScenario?.tempoEvidence == true {
            workflowDisplay?.workflowTempoContactPulses += 1
        }
#endif
        drag = cursor
    }

    private func matchingTempoPoint(for drag: Drag, in events: [Event]) -> Event? {
        let source = drag.event
        guard source.id.lane == .tempo, drag.delta != 0 || drag.bpm != nil,
              let bpm = drag.bpm ?? source.bpm else { return nil }
        let frame = source.isProtected && drag.copyID == nil ? source.frame : shifted(source.frame, by: drag.delta)
        return events.first { candidate in
            (candidate.id != source.id || drag.copyID != nil)
                && candidate.frame == frame && candidate.bpm.map { Float($0) } == Float(bpm)
        }
    }

    private func snappedDestination(_ position: Double, bounds: ClosedRange<UInt64>, events: [Event], key: Key)
        -> (frame: UInt64, target: UInt64?) {
        let clock = project.clock
        let raw = clock.boundedFrame(position, within: bounds, scale: grid.scale, snap: false)
        guard !shiftHeld, Double(raw) == position.rounded() else { return (raw, nil) }
        let radius = 6 * Double(project.sampleRateHz) / grid.scale
        let anchors = events.filter { $0.id != key }.flatMap { [$0.frame, $0.end].compactMap { $0 } }
        let target = anchors.filter { bounds.contains($0) && abs(Double($0) - Double(raw)) <= radius }
            .min { abs(Double($0) - Double(raw)) < abs(Double($1) - Double(raw)) }
        if key.lane == .tempo, let target { return (target, target) }
        if let gridFrame = clock.nearestGridFrame(to: raw, within: bounds, scale: grid.scale),
           abs(Double(gridFrame) - Double(raw)) <= radius { return (gridFrame, gridFrame) }
        return (target ?? raw, target)
    }

    private func displayedEvents(_ events: [Event]) -> [Event] {
        guard let drag, events.contains(where: { $0.id == drag.event.id }) else { return events }
        var result = events.map { original in
            var event = original
            if drag.copyID != nil { return event }
            if event.id == drag.event.id || (drag.event.id.lane != .tempo && selection.contains(event.id)) {
                if event.id.lane != .tempo || !event.isProtected {
                    if drag.edge != .right { event.frame = shifted(event.frame, by: drag.delta) }
                    if drag.edge != .left { event.end = event.end.map { shifted($0, by: drag.delta) } }
                } else if drag.edge == .right {
                    event.end = event.end.map { shifted($0, by: drag.delta) }
                }
                if event.id == drag.event.id, let bpm = drag.bpm { event.bpm = bpm }
            } else if event.id == drag.linkedEvent?.id {
                if drag.edge == .right { event.frame = shifted(event.frame, by: drag.delta) }
                if drag.edge == .left { event.end = event.end.map { shifted($0, by: drag.delta) } }
            }
            return event
        }
        if let id = drag.copyID {
            result.append(Event(id: .init(lane: .tempo, id: id), frame: shifted(drag.event.frame, by: drag.delta),
                                bpm: drag.bpm ?? drag.event.bpm))
        }
        result.sort { $0.frame < $1.frame }
        if drag.event.id.lane == .signature {
            for index in result.indices {
                result[index].end = result.indices.contains(index + 1) ? result[index + 1].frame : nil
            }
        }
        return result
    }

    private func shifted(_ frame: UInt64, by delta: Int64) -> UInt64 {
        if delta < 0 { return frame - min(frame, delta.magnitude) }
        return frame + min(UInt64.max - frame, UInt64(delta))
    }

    private func cancelDrag() {
        drag = nil
        dragging = false
        snapFeedback.reset()
        tempoContactFeedback.reset()
    }

#if WORKFLOW_EVIDENCE
    private func tempoTargets(_ event: Event, range: ClosedRange<Double>) -> DisplaySnapshot.TempoTargets {
        let point = tempoPosition(event, range: range)
        let space = CGPoint(x: x(at: event.frame + UInt64(project.sampleRateHz)), y: point.y)
        let frame = placement(at: space.x).frame
        return .init(point: point, space: space, insertion: CGPoint(x: x(at: frame), y: space.y), frame: frame)
    }

    private struct ArrangementAddButtonCheck: View {
        let previewing: Bool
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            Color.clear.onChange(of: previewing && !enabled, initial: true) { _, disabledDuringPreview in
                precondition(!disabledDuringPreview, "An arrangement preview disabled a lane Add button.")
            }
        }
    }
#endif

    private struct ArrangementEventEditor: View {
        @State var initial: Draft
        let cancel: () -> Void
        let apply: (TimelineArrangementEdit) -> Void

        var body: some View {
            VStack(alignment: .leading, spacing: 16) {
                Text(initial.adding ? "Add time signature" : "Edit \(initial.event.id.lane.eventName)")
                    .font(.headline)
                if initial.event.id.lane == .tempo {
                    TextField("Tempo (BPM)", text: $initial.tempo)
                        .focusedValue(\.soundDeskTextEditing, true)
                } else {
                    HStack {
                        TextField("Beats", text: $initial.numerator).accessibilityLabel("Numerator")
                        Text("/")
                        TextField("Note value", text: $initial.denominator).accessibilityLabel("Denominator")
                    }
                    .focusedValue(\.soundDeskTextEditing, true)
                }
                HStack {
                    Spacer()
                    Button("Cancel", role: .cancel, action: cancel)
                        .tint(.primary)
                        .keyboardShortcut(.cancelAction)
                    Button("Apply") { if let request { apply(request) } }
                        .buttonStyle(.borderedProminent)
                        .keyboardShortcut(.defaultAction)
                        .disabled(request == nil)
                }
            }
            .padding(20)
            .frame(width: 310)
        }

        private var request: TimelineArrangementEdit? {
            let event = initial.event
            if event.id.lane == .tempo {
                guard let bpm = Float(initial.tempo.trimmingCharacters(in: .whitespaces)),
                      bpm.isFinite, bpm > 0 else { return nil }
                return .init(operation: .edit, item: event.id, bpm: Double(bpm))
            }
            guard let numerator = UInt16(initial.numerator), numerator > 0,
                  let denominator = UInt16(initial.denominator), denominator > 0 else { return nil }
            let signature = SoundDeskProject.Signature(numerator: numerator, denominator: denominator)
            if initial.adding {
                return .init(operation: .add, lane: .signature, id: event.id.id,
                             frame: event.frame, signature: signature)
            }
            return .init(operation: .edit, item: event.id, signature: signature)
        }
    }
}
