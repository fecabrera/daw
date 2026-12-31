#if os(macOS)
import AppKit
#else
import UIKit
#endif
import Observation
import SwiftUI

struct EffectCatalogMenu: View {
    let folders: [CatalogLibrary.Folder]
    let choose: (String) -> Void

    var body: some View {
        ForEach(folders) { folder in
            if folder.name == "VST3", folder.id != folders.first?.id {
                Divider()
            }
            Menu(folder.name) {
                ForEach(folder.entries) { entry in
                    Button(entry.name) { choose(entry.id) }
                }
            }
        }
    }
}

struct EffectInsertPosition: Equatable {
    let index: Int
    let before: UUID?
}

@MainActor @Observable
final class EffectDropArea {
    @ObservationIgnored var frame = CGRect.zero
    @ObservationIgnored var offset: CGFloat = 0
    @ObservationIgnored var inset: CGFloat = 0
    @ObservationIgnored var gripX: CGFloat = 0
    @ObservationIgnored var owner: SoundDeskProject.Row.ID?
    @ObservationIgnored var ids: [UUID] = []
    @ObservationIgnored var layout = EffectStripDragLayout(widths: [], gap: 0)
    private(set) var ghostX: CGFloat?

    func updatePointer(_ point: CGPoint?, heldGrip: CGFloat? = nil) -> EffectInsertPosition? {
        guard let point, frame.contains(point), layout.widths.count == ids.count else {
            ghostX = nil
            return nil
        }
        let x = point.x - frame.minX + offset - inset - (heldGrip ?? gripX)
        ghostX = x
        let index = layout.insertionIndex(at: x)
        return .init(index: index, before: ids.indices.contains(index) ? ids[index] : nil)
    }
}

struct EffectsLane: View {
    // Match PanelStyle::unit in the egui host.
    enum Shell {
        static let leadingWidth: CGFloat = 26
        static let capHeight: CGFloat = 24
        static let cornerRadius: CGFloat = 7
    }

    private static let dragHandle = CGRect(x: 0, y: Shell.capHeight, width: Shell.leadingWidth,
                                           height: TimelineLaneMetrics.unitHeight - Shell.capHeight)
    static let icon = "sparkles.rectangle.stack"

    let name: String?
    var title = "Effects Lane"
    let effects: [SoundDeskProject.Effect]
    let sampleRate: UInt32
    let catalog: [CatalogLibrary.Folder]
    let background: Color
    let headerBackground: Color
    let border: Color
    let accent: Color
    let editable: Bool
    let editPending: Bool
    let playing: Bool
    let effectMovePending: Bool
    let pendingBandMoves: Set<UUID>
    let pendingModulationMoves: Set<UUID>
    let dropArea: EffectDropArea
    let owner: SoundDeskProject.Row.ID?
    let input: InputTarget?
    let insertion: EffectInsertPosition?
    let incoming: [SoundDeskProject.Effect]
    let catalogDragActive: Bool
    let updateDrop: () -> Void
    var transferDrag: EffectStripDragRedirect?
    var dragActive = false
    var liftedEffects: Set<UUID> = []
    var revealEffects: [UUID]?
    var didRevealEffects: () -> Void = {}
    let response: (UUID, UUID?, EffectEdit?) async -> EffectResponse
    let previewEffect: (EffectEdit?) -> Void
    let knobSession: EffectKnobSession
    let commitEffectPreview: (EffectEdit) -> Bool
    let plots: ([EffectTelemetry.Request]) async -> [String: EffectTelemetry]?
    let loudnessAction: (UUID, Bool) -> Void
    let toggleBandSolo: (UUID, UUID) -> Void
    let resetEffectOutput: (UUID) -> Void
    let modulation: (UUID) async -> ParameterModulation?
    let modulationRevision: UInt64
    let sidechainPlayback: SoundDeskPlayback
    let railColor: Color
    var focusOnOpen = false
    var close: (() -> Void)?
    let add: (String, UUID?) -> Void
    let edit: (EffectEdit) -> Void
    let reorder: ([UUID], UUID?) -> Void
    let remove: ([UUID]) -> Void

    private enum Focus: Hashable {
        case lane, effect(UUID)
    }

    struct InputTarget: Hashable {
        let track: UUID?
        let layer: UUID?
    }

    @FocusState private var focus: Focus?
    @State private var selection: Set<UUID> = []
    @State private var keyboardReveal: UUID?
    @State private var monitors: [UUID: EffectMonitor] = [:]
    @State private var meterViewport = MeterViewport()
    @State private var effectWidths: [UUID: CGFloat] = [:]
    @State private var incomingWidth: CGFloat = 0
    @State private var effectDrag: EffectStripDragPreview?
    @State private var effectDragOrder: [UUID] = []
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowScenario) private var workflowScenario
    @Environment(\.soundDeskWorkflowDisplay) private var workflowDisplay
    @State private var handledWorkflowEffect: SoundDeskWorkflowScenario.EffectAction?

    private struct WorkflowEffectRequest: Equatable {
        let action: SoundDeskWorkflowScenario.EffectAction?
        let ready: Bool
    }

    private var workflowEffectRequest: WorkflowEffectRequest {
        .init(action: workflowScenario?.effects, ready: close != nil && acceptsEdits)
    }
#endif

    private var acceptsEdits: Bool { editable && !editPending }

    @MainActor private final class MeterViewport {
        // The meter task reads this without invalidating the scroll view during a swipe.
        var visible = EffectViewport(.zero)
    }

    private struct MeterSpan: Equatable {
        let range: Range<CGFloat>
        let request: EffectTelemetry.Request
    }

    private struct MeterRefresh: Equatable {
        let spans: [MeterSpan]
        let playing: Bool
    }

    private var meterRefresh: MeterRefresh {
        var leading = TimelineLaneMetrics.horizontalInset
        let spans = effects.compactMap { effect -> MeterSpan? in
            guard let width = effectWidths[effect.id] else { return nil }
            defer { leading += width }
            guard let request = EffectTelemetry.Request.monitoring(effect) else { return nil }
            return MeterSpan(range: leading..<(leading + width), request: request)
        }
        return .init(spans: spans, playing: playing)
    }

    var body: some View {
        let refresh = meterRefresh
        let target: EditTarget? = focus == nil ? nil : editTarget
        TimelineLaneFrame(title: title, subtitle: name, icon: Self.icon, background: background, border: border,
                          outlined: close == nil, reveal: revealEffects?.first ?? keyboardReveal, onScroll: { visible in
            meterViewport.visible = EffectViewport(visible)
            dropArea.offset = visible.minX
            if catalogDragActive { updateDrop() }
        }, leadingInset: input == nil ? TimelineLaneMetrics.horizontalInset : 0) {
            TimelineLaneAction(title: "Add Effect", enabled: editable) {
                EffectCatalogMenu(folders: catalog) { add($0, nil) }
            }
            .allowsHitTesting(!editPending)
            if let close {
                TimelineLaneAction("Close Effects Lane", symbol: "xmark", action: close)
            }
        } content: { contentWidth in
            HStack(spacing: 0) {
                if let input {
                    LaneInputMeter(target: input, playback: sidechainPlayback, playing: playing, rail: railColor)
                        .id(input)
                }
                effectChain(contentWidth: contentWidth)
            }
        }
#if WORKFLOW_EVIDENCE
        .onChange(of: DisplaySnapshot.EffectsLaneState(name: name, effects: effects.map(\.id), editable: editable),
                  initial: true) { _, state in
            if close != nil, workflowScenario?.timelineSelectionEffects == true {
                workflowDisplay?.workflowEffectsLane = state
            }
        }
        .onChange(of: selection, initial: true) { _, ids in
            workflowDisplay?.workflowEffectSelection = ids
        }
        .onChange(of: workflowEffectRequest, initial: true) { _, request in
            guard let action = request.action else {
                handledWorkflowEffect = nil
                return
            }
            guard request.ready, handledWorkflowEffect != action else { return }
            handledWorkflowEffect = action
            switch action {
            case .add(let entry): add(entry, nil)
            case .select(let ids):
                for (index, id) in ids.enumerated() {
                    selectEffect(id, modifiers: index == 0 ? [] : .shift, clickCount: 1)
                }
            case .reorder(let id, let before): reorder([id], before)
            case .remove(let id): removeFromMenu(id)
            case .edit(let request): edit(request)
            }
        }
#endif
        .focusedValue(\.soundDeskFocusedEditTarget, target)
        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { dropArea.frame = $0 }
        .onChange(of: insertion == nil) { _, inactive in
            if inactive { incomingWidth = 0 }
        }
        .onChange(of: effects.map(\.id), initial: true) { _, ids in
            monitors = Dictionary(uniqueKeysWithValues: ids.map { ($0, monitors[$0] ?? EffectMonitor()) })
            selection.formIntersection(ids)
        }
        .onChange(of: revealEffects, initial: true) { _, ids in
            if let ids, let first = ids.first {
                selection = Set(ids)
                focus = .effect(first)
                didRevealEffects()
            }
        }
        .onAppear {
            if focusOnOpen && focus == nil && revealEffects == nil { focus = .lane }
        }
        .onChange(of: focus) { _, current in
            if current == nil { selection.removeAll() }
        }
        .task(id: refresh) {
            var monitored = Set(monitors.keys)
            let clock = ContinuousClock()
            let interval: Duration = refresh.playing ? .milliseconds(33) : .milliseconds(140)
            while !Task.isCancelled {
                let deadline = clock.now + interval
                let visible = meterViewport.visible
                let requests = refresh.spans.filter { visible.intersects($0.range) }.map(\.request)
                let requested = Set(requests.map(\.id))
                for id in monitored.subtracting(requested) { monitors[id]?.update(nil) }
                monitored = requested
                if !requests.isEmpty, let readings = await plots(requests), !Task.isCancelled {
                    for id in requested { monitors[id]?.update(readings[id.uuidString.lowercased()]) }
                }
                if refresh.spans.isEmpty { return }
                try? await clock.sleep(until: max(deadline, clock.now + .milliseconds(5)), tolerance: .milliseconds(2))
            }
        }
        .onUnitDelete(focused: focus != nil, workflowState: { (selection, canEditSelection) }) {
            guard canEditSelection else { return }
            removeUnits(selection)
        }
    }

    private func removeFromMenu(_ id: UUID) {
        removeUnits(selection.contains(id) ? selection : [id])
    }

    private func removeUnits(_ ids: Set<UUID>) {
        guard acceptsEdits else { return }
        let ordered = effects.map(\.id).filter(ids.contains)
        guard !ordered.isEmpty else { return }
        focus = .lane
        remove(ordered)
    }

    private var canEditSelection: Bool {
        acceptsEdits && focus != nil && !dragActive && !catalogDragActive
            && !SoundDeskInput.editingText
    }

    private func navigateSelection(forward: Bool) -> KeyPress.Result {
        guard canEditSelection, !selection.isEmpty else { return .ignored }
        if let id = adjacentUnit(in: effects.map(\.id), selected: selection, forward: forward) {
            selectEffect(id, modifiers: [], clickCount: 1)
            keyboardReveal = id
        }
        return .handled
    }

    private var editTarget: EditTarget {
        .init(canPerform: { $0 == .selectAll && canEditSelection }, perform: { action in
            if action == .selectAll && canEditSelection { selection = Set(effects.map(\.id)) }
        })
    }

    private func effectChain(contentWidth: CGFloat) -> some View {
        let ids = effects.map(\.id)
        let layout = EffectStripDragLayout(widths: ids.compactMap { effectWidths[$0] }, gap: 0)
        let ready = layout.widths.count == ids.count
        let orderMatches = effectDragOrder == ids
        let drag = ready && orderMatches && (effectDrag?.held == true || effectMovePending) ? effectDrag : nil
        let gap = insertion == nil ? 0 : incomingWidth
        let animation: Animation? = reduceMotion ? nil : .easeOut(duration: 0.16)
        let click: ((UUID, SoundDeskEvent.ModifierFlags, Int) -> Void)? = acceptsEdits && ready ? { id, modifiers, count in
            selectEffect(id, modifiers: modifiers, clickCount: count)
        } : nil
        let chain = HStack(alignment: .top, spacing: 0) {
            ForEach(Array(effects.enumerated()), id: \.element.id) { index, effect in
                HStack(spacing: 0) {
                    effectCard(effect)
                    SoundDeskLiveView { outputMeter(effect, monitor: monitors[effect.id]) }
                }
                .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { effectWidths[effect.id] = $0 }
                .groupStripOffset(drag, index: index, animate: !reduceMotion && orderMatches)
                .offset(x: insertion.map { index >= $0.index ? gap : 0 } ?? 0)
                .animation(insertion == nil ? nil : animation, value: insertion)
                .animation(insertion == nil ? nil : animation, value: gap)
                .opacity(liftedEffects.contains(effect.id) ? 0.4 : 1)
                .id(effect.id)
            }
        }
        .frame(minWidth: max(0, contentWidth - gap), minHeight: TimelineLaneMetrics.unitHeight, alignment: .topLeading)
        .background {
            Color.clear.contentShape(Rectangle())
                .onTapGesture {
                    selection.removeAll()
                    focus = .lane
                }
                .focusable()
                .focusEffectDisabled()
                .focused($focus, equals: .lane)
                .onUnitArrowPress(navigateSelection)
                .accessibilityLabel(title)
        }
        .overlay(alignment: .topLeading) {
            if ready, let insertion {
                let ghost = HStack(spacing: 0) {
                    ForEach(incoming) { effect in
                        effectCard(effect, ghost: true)
                            .unitDragGhost()
                            .padding(.trailing, TimelineLaneMetrics.horizontalInset)
                    }
                }
                .fixedSize(horizontal: true, vertical: false)
                .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { width in
                    incomingWidth = width
                }
                SoundDeskLiveView {
                    let heldX = catalogDragActive ? dropArea.ghostX : nil
                    ghost
                        .offset(x: heldX ?? layout.insertionOffset(at: insertion.index))
                        .animation(animation, value: catalogDragActive)
                }
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
        }
        .padding(.trailing, gap)
        return chain.effectStripMonitor(enabled: acceptsEdits && ready, strips: ids, layout: layout, handle: Self.dragHandle,
                                    scopeAtPress: { index, _ in
                                        .init(pressed: index, ids: ids, selection: selection, layout: layout)
                                    },
                                    catalogDragActive: catalogDragActive, allowsCrossAxisDrag: transferDrag != nil,
                                    redirect: selectionDrag,
                                    click: click) { preview in
            if preview != nil { effectDragOrder = ids }
            effectDrag = preview
        } commit: { id, _, drop in
            guard let target = drop.target, let scope = drop.scope else { return }
            focus = .effect(id)
            let before = scope.remainingRows.indices.contains(target) ? ids[scope.remainingRows[target]] : nil
            reorder(scope.movingRows.map { ids[$0] }, before)
        }
        .onChange(of: ids, initial: true) { _, ids in
            dropArea.ids = ids
            dropArea.owner = owner
            dropArea.inset = TimelineLaneMetrics.horizontalInset
            dropArea.gripX = Self.dragHandle.midX
            effectDrag = nil
            effectWidths = effectWidths.filter { ids.contains($0.key) }
        }
        .onChange(of: layout, initial: true) { _, layout in
            dropArea.layout = layout
            effectDrag = nil
            if catalogDragActive { updateDrop() }
        }
        .onChange(of: acceptsEdits) { _, active in
            if !active && effectDrag?.held == true { effectDrag = nil }
        }
        .onChange(of: effectMovePending) { _, pending in
            if !pending && effectDrag?.held == false { effectDrag = nil }
        }
    }

    private var selectionDrag: EffectStripDragRedirect? {
        guard let transferDrag else { return nil }
        return .init(route: { pointer in
            if selection.count != pointer.ids.count || !pointer.ids.allSatisfy(selection.contains) {
                selection = Set(pointer.ids)
            }
            if focus != .effect(pointer.id) { focus = .effect(pointer.id) }
            return transferDrag.route(pointer)
        }, cancel: transferDrag.cancel)
    }

    private func selectEffect(_ id: UUID, modifiers: SoundDeskEvent.ModifierFlags, clickCount: Int) {
        keyboardReveal = nil
        focus = .effect(id)
        if clickCount == 2 {
            if let unit = effects.first(where: { $0.id == id })?.unit,
               unit.state["plugin"] != nil || catalog.contains(where: { $0.entries.contains { $0.id == unit.typeId } }) {
                edit(.init(operation: .collapse, id: id, enabled: unit.state["collapsed"]?.flag != true))
            }
        } else if modifiers.contains(.shift) {
            if !selection.insert(id).inserted { selection.remove(id) }
        } else {
            selection = [id]
        }
    }

    private func effectCard(_ effect: SoundDeskProject.Effect, ghost: Bool = false) -> some View {
        let unit = effect.unit
        let entry = catalog.lazy.flatMap(\.entries).first { $0.id == unit.typeId }
        let plugin = unit.state["plugin"]?.object?["name"]?.choice
        let title = unit.displayName(in: catalog)
        let enabled = unit.state["enabled"]?.flag
        let known = entry != nil || plugin != nil
        let collapsed = unit.state["collapsed"]?.flag ?? false
        let selected = ghost || selection.contains(effect.id)
        let modulationOpen = unit.state["modulation_open"]?.flag
        let modulationEdit: (ModulationEdit) -> EffectEdit = {
            .init(operation: .modulation, id: effect.id, modulation: $0)
        }
        return HStack(spacing: 0) {
            VStack(spacing: 0) {
                Group {
                    if known, let enabled {
                        UnitDotButton(title: enabled ? "Bypass \(title)" : "Enable \(title)",
                                              on: enabled, color: UnitStyle.power) {
                            edit(.init(operation: .power, id: effect.id, enabled: !enabled))
                        }
                        .disabled(!editable || ghost)
                        .allowsHitTesting(!editPending)
                    }
                }
                .frame(width: Shell.leadingWidth, height: Shell.capHeight)
                Button { selectEffect(effect.id, modifiers: [], clickCount: 1) } label: {
                    UnitRailLabel(title: title, emphasized: selected)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(title)
                .accessibilityAddTraits(selected ? .isSelected : [])
                .help(title)
            }
            .frame(width: Shell.leadingWidth)
            .background(border)
            .focusable(!ghost)
            .focusEffectDisabled()
            .focused($focus, equals: .effect(effect.id))
            .onUnitArrowPress(navigateSelection)
            .contextMenu {
                unitContextMenu(enabled: known ? enabled : nil, collapsed: known ? collapsed : nil,
                                editable: editable && !ghost,
                                power: { edit(.init(operation: .power, id: effect.id, enabled: $0)) },
                                collapse: { edit(.init(operation: .collapse, id: effect.id, enabled: $0)) },
                                remove: { removeFromMenu(effect.id) }) {
                    EmptyView()
                }
            }
            if !collapsed {
                if plugin != nil {
                    HostedControls(values: unit.state, playback: sidechainPlayback, accent: accent,
                                       railColor: railColor, knobSession: knobSession,
                                           background: headerBackground, editable: editable && !ghost, editPending: editPending,
                                           modulation: { target in ghost ? nil : monitors[effect.id]?.modulation?[target] })
                        .environment(\.soundDeskOpenModulation,
                                     editable && !ghost && !editPending && modulationOpen == false
                            ? ModulationAction(id: effect.id.uuidString) {
                                edit(modulationEdit(.init(operation: .open, enabled: true)))
                            } : nil)
                        .padding(4)
                } else if let entry {
                    EffectControls(effect: effect, defaults: entry.effectPreview?.unit.state ?? [:],
                                           sampleRate: sampleRate,
                                           editable: editable && !ghost, editPending: editPending,
                                           pendingBandMoves: pendingBandMoves, accent: accent,
                                           stripBackground: headerBackground, railColor: railColor,
                                           response: { ghost ? .init() : await response(effect.id, $0, $1) },
                                           monitor: ghost ? nil : monitors[effect.id],
                                           previewEffect: { if !ghost { previewEffect($0) } },
                                           knobSession: knobSession, commitEffectPreview: { !ghost && commitEffectPreview($0) },
                                           loudnessAction: { loudnessAction(effect.id, $0) },
                                           toggleBandSolo: { toggleBandSolo(effect.id, $0) }, edit: edit)
                }
                if modulationOpen == true {
                    EffectModulation(state: unit.state, accent: accent, railColor: railColor,
                                             background: headerBackground, border: border, editable: editable && !ghost,
                                             editPending: editPending,
                                             movePending: pendingModulationMoves.contains(effect.id),
                                             projectRevision: modulationRevision, sidechainPlayback: sidechainPlayback,
                                             monitorSidechain: !ghost,
                                             load: { await modulation(effect.id) },
                                             liveEdit: .init(session: knobSession, pending: editPending,
                                                             preview: { if !ghost { previewEffect($0.map(modulationEdit)) } },
                                                             commit: { !ghost && commitEffectPreview(modulationEdit($0)) }),
                                             edit: { edit(modulationEdit($0)) })
                }
                VStack(spacing: 0) {
                    if known, let modulationOpen {
                        UnitDotButton(title: "\(modulationOpen ? "Hide" : "Show") modulation for \(title)",
                                              on: modulationOpen, color: accent) {
                            edit(modulationEdit(.init(operation: .open, enabled: !modulationOpen)))
                        }
                        .disabled(!editable)
                        .allowsHitTesting(!editPending)
                    }
                    Spacer(minLength: 0)
                }
                .frame(width: Shell.capHeight)
                .background(border)
            }
        }
        .disabled(ghost)
        .unitShell(background: headerBackground, border: border, selection: selected ? accent : nil)
    }

    private func outputMeter(_ effect: SoundDeskProject.Effect, monitor: EffectMonitor?) -> some View {
        let reading = monitor?.output
        let metering = effect.unit.state["enabled"]?.flag != false
        let left = metering ? reading?.first ?? .init(value: 0) : .init(value: 0)
        let right = metering && reading?.count == 2 ? reading?[1] ?? .init(value: 0) : .init(value: 0)
        return StereoLaneMeter(label: "Stereo effect output", left: left, right: right, rail: railColor) {
            resetEffectOutput(effect.id)
        }
        .disabled(!metering || reading == nil)
    }
}

private struct LaneInputMeter: View {
    let target: EffectsLane.InputTarget
    let playback: SoundDeskPlayback
    let playing: Bool
    let rail: Color
    @State private var levels = SoundDeskPlayback.Levels()

    var body: some View {
        StereoLaneMeter(
            label: "Stereo effect input",
            left: .init(value: Double(levels.left), peak: Double(levels.heldLeft)),
            right: .init(value: Double(levels.right), peak: Double(levels.heldRight)),
            rail: rail
        ) {
            playback.resetEffectInputMeter(track: target.track, layer: target.layer)
        }
        .task(id: playing) {
            while !Task.isCancelled {
                let next = playback.effectInputMeter(track: target.track, layer: target.layer)
                if levels != next { levels = next }
                try? await Task.sleep(for: playing ? .milliseconds(33) : .milliseconds(140))
            }
        }
    }
}

private struct StereoLaneMeter: View {
    let label: String
    let left: EffectTelemetry.Meter
    let right: EffectTelemetry.Meter
    let rail: Color
    let reset: () -> Void

    var body: some View {
        let value = "Left \(EffectMeter.levelDescription(left)) · Right \(EffectMeter.levelDescription(right))"
        Button(action: reset) {
            HStack(spacing: 2) {
                EffectMeter(label: "Left", reading: left, scale: .level, rail: rail, vertical: true)
                EffectMeter(label: "Right", reading: right, scale: .level, rail: rail, vertical: true)
            }
            .frame(width: 8, height: 64)
            .frame(width: TimelineLaneMetrics.horizontalInset)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
        .accessibilityValue(value)
        .help(value + " · Click to reset peaks")
        .frame(height: TimelineLaneMetrics.unitHeight)
    }
}

@MainActor @ViewBuilder
func unitContextMenu<Extra: View>(enabled: Bool?, collapsed: Bool?, editable: Bool,
                                  power: @escaping (Bool) -> Void, collapse: @escaping (Bool) -> Void,
                                  remove: (() -> Void)?, @ViewBuilder extra: () -> Extra) -> some View {
    Button(enabled == false ? "Enable" : "Disable") {
        if let enabled { power(!enabled) }
    }
    .disabled(!editable || enabled == nil)
    Button(collapsed == true ? "Expand" : "Collapse") {
        if let collapsed { collapse(!collapsed) }
    }
    .disabled(!editable || collapsed == nil)
    extra()
    if let remove {
        Divider()
        Button("Remove", role: .destructive, action: remove)
            .disabled(!editable)
    }
}

struct SoundDeskLiveView<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View { content() }
}

struct EffectMeter: View {
    enum Scale { case level, reduction, change }

    let label: String
    let reading: EffectTelemetry.Meter
    let scale: Scale
    let rail: Color
    var vertical = false

    private func decibels(_ value: Double) -> Double {
        scale == .level ? 20 * log10(max(value, 0.000001)) : value
    }

    static func levelDescription(_ reading: EffectTelemetry.Meter) -> String {
        func db(_ value: Double) -> String {
            (value > 0 ? (20 * log10(value)).formatted(.number.precision(.fractionLength(1))) : "−∞") + " dBFS"
        }
        return db(reading.value) + ", peak " + db(reading.peak ?? 0)
    }

    private func fraction(_ value: Double) -> Double {
        let db = decibels(value)
        return switch scale {
        case .level: min(1, max(0, (db + 60) / 60))
        case .reduction: min(1, abs(db) / 24)
        case .change: min(1, max(0, (db + 24) / 48))
        }
    }

    var body: some View {
        GeometryReader { geometry in
            let length = vertical ? geometry.size.height : geometry.size.width
            let end = fraction(reading.value)
            let start = scale == .change ? 0.5 : 0.0
            let color: Color = switch scale {
            case .reduction: .orange
            case .change: reading.value < 0 ? .orange : .green
            case .level: reading.value > 1 ? .red : .green
            }
            ZStack(alignment: vertical ? .bottomLeading : .topLeading) {
                Capsule().fill(rail)
                Rectangle().fill(color)
                    .frame(width: vertical ? nil : abs(end - start) * length,
                           height: vertical ? abs(end - start) * length : nil)
                    .offset(x: vertical ? 0 : min(start, end) * length,
                            y: vertical ? -min(start, end) * length : 0)
                if let peak = reading.peak, fraction(peak) > 0 {
                    Rectangle().fill(.secondary)
                        .frame(width: vertical ? nil : 1, height: vertical ? 1 : nil)
                        .offset(x: vertical ? 0 : min(max(0, length - 1), fraction(peak) * length),
                                y: vertical ? -min(max(0, length - 1), fraction(peak) * length) : 0)
                }
            }
            .clipShape(.capsule)
        }
        .accessibilityLabel(label)
        .accessibilityValue(scale == .level ? Self.levelDescription(reading) :
            decibels(reading.value).formatted(.number.precision(.fractionLength(1))) + " dB")
    }
}

private struct EffectControls: View {
    let effect: SoundDeskProject.Effect
    let defaults: [String: EffectValue]
    let sampleRate: UInt32
    let editable: Bool
    let editPending: Bool
    let pendingBandMoves: Set<UUID>
    let accent: Color
    let stripBackground: Color
    let railColor: Color
    let response: (UUID?, EffectEdit?) async -> EffectResponse
    let monitor: EffectMonitor?
    let previewEffect: (EffectEdit?) -> Void
    let knobSession: EffectKnobSession
    let commitEffectPreview: (EffectEdit) -> Bool
    let loudnessAction: (Bool) -> Void
    let toggleBandSolo: (UUID) -> Void
    let edit: (EffectEdit) -> Void
    @State private var responseLoader = EffectResponseLoader()
    @State private var viewedBand: UUID?
    @State private var shortTermHistory = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var bandDrag: EffectStripDragPreview?
    @State private var bandDragOrder: [UUID] = []
    @State private var bandDragFromSelector = false
    @State private var plotDraft: EffectPlotDrag?
    @State private var plotCommitPending = false
    @State private var knobDraft: EffectEdit?

    private var visibleBandOrder: [Int] {
        let presentation = state["presentation"]?.array ?? []
        guard type == "daw.multiband-compressor", !presentation.isEmpty else { return Array(bands.indices) }
        return presentation.compactMap { item in bands.firstIndex { $0["id"]?.choice == item.choice } }
    }

    private var selectedBand: UUID? {
        viewedBand.flatMap { id in
            bands.contains { $0["id"]?.choice.flatMap(UUID.init(uuidString:)) == id } ? id : nil
        }
    }

    private var unitEnabled: Bool { state["enabled"]?.flag != false }

    private var plotEdit: EffectEdit? {
        plotDraft.map { $0.control.edit(effect: effect.id, values: $0.values) }
    }

    private var plotPreview: EffectEdit? { plotEdit ?? knobDraft }

    private var state: [String: EffectValue] {
        settings(applying: plotEdit)
    }

    private func settings(applying edit: EffectEdit?) -> [String: EffectValue] {
        edit?.applyingParameters(to: effect.unit.state) ?? effect.unit.state
    }
    private var type: String { effect.unit.typeId }
    private var bands: [[String: EffectValue]] { state["bands"]?.array?.compactMap(\.object) ?? [] }
    private var defaultBands: [EffectValue] { defaults["bands"]?.array ?? [] }
    private var variableBands: Bool { ["daw.multiband-eq", "daw.multiband-compressor", "daw.exciter"].contains(type) }
    private var canRemoveBand: Bool { variableBands && (type == "daw.multiband-eq" || bands.count > 1) }
    private var dynamicsCurve: Bool { type == "daw.compressor" || type == "daw.expander" }
    private var acceptsEdits: Bool { editable && !editPending }
    private let harmonicTitles = ["Low", "Low Mid", "Mid", "High Mid", "Presence", "High"]

    private func defaultValue(for field: String, band: Int?) -> EffectValue? {
        guard let band else { return defaults[field] }
        if defaultBands.indices.contains(band) { return defaultBands[band].object?[field] }
        return variableBands ? defaultBands.first?.object?[field] : nil
    }

    var body: some View {
        HStack(spacing: UnitStyle.stripGap) {
            if type == "daw.eq3" || type == "daw.multiband-eq" {
                responsePlot(.equalizer, title: "Response", width: 266)
            }
            if dynamicsCurve {
                responsePlot(.dynamics, title: "Curve", width: 266)
            }
            if type == "daw.transient-shaper" {
                responsePlot(.transient, title: "Gain preview", width: 216)
            }
            if type == "daw.multiband-compressor" { multibandPlot }
            if type == "daw.multiband-compressor" { crossoverStrip }
            let layout = EffectLayout(type: type)
            ForEach(layout.before) { column in
                strip(title: column.title, columns: column.rows, in: state, width: column.width)
            }
            if type == "daw.loudness-meter" { loudnessStrips }
            bandBank
            if variableBands {
                UnitAddStrip(title: type == "daw.multiband-eq" ? "Add EQ Band" : "Add Band") {
                    guard acceptsEdits else { return }
                    edit(.init(operation: .addBand, id: effect.id))
                }
                .allowsHitTesting(acceptsEdits)
            }
            ForEach(layout.after) { column in
                strip(title: column.title, columns: column.rows, in: state, width: column.width)
            }
        }
        .padding(UnitStyle.inset)
        .disabled(!editable)
        .onDisappear { responseLoader.stop() }
        .onChange(of: acceptsEdits) { _, active in
            if active { knobDraft = nil }
            if active && plotCommitPending {
                plotCommitPending = false
                plotDraft = nil
            }
        }
        .onChange(of: effect.unit.state) { _, _ in
            knobDraft = nil
            if plotCommitPending {
                plotCommitPending = false
                plotDraft = nil
            }
        }
    }

    private var crossoverStrip: some View {
        let crossoverCount = max(0, bands.count - 1)
        let rowsPerStrip = 3
        return ForEach(Array(stride(from: 0, to: max(1, crossoverCount), by: rowsPerStrip)), id: \.self) { start in
            plotStrip("Split", width: EffectLayout.stripWidth) {
                VStack(spacing: 5) {
                    ForEach(start..<min(start + rowsPerStrip, crossoverCount), id: \.self) { index in
                        if let value = bands[index]["upper_hz"]?.number,
                           let id = bands[index]["id"]?.choice.flatMap(UUID.init(uuidString:)) {
                            let minimum = (index > 0 ? bands[index - 1]["upper_hz"]?.number ?? 19 : 19) + 1
                            let maximum = (bands[index + 1]["upper_hz"]?.number ?? 20_000) - 1
                            if minimum < maximum {
                                let defaultSplits = defaultBands.dropLast()
                                let reset = defaultSplits.indices.contains(index)
                                    ? defaultSplits[index].object?["upper_hz"]?.number : nil
                                EffectNumber(name: "Crossover \(index + 1)–\(index + 2)", value: value,
                                                     spec: .frequency(reset: reset ?? sqrt(minimum * maximum),
                                                                      editRange: minimum...maximum),
                                                     accent: accent, railColor: railColor, knobSize: KnobFace.compactSize,
                                                     readout: .audioFrequency,
                                                     liveEdit: knobEdit("upper_hz", band: index, bandId: id).map(EffectValue.number)) { newValue in
                                    edit(.init(operation: .parameter, id: effect.id, band: index, bandId: id,
                                               field: "upper_hz", value: .number(newValue)))
                                }
                            }
                        }
                    }
                }
                .padding(8)
                .frame(maxHeight: .infinity, alignment: .top)
            }
        }
    }

    private func plotStrip<Content: View>(_ title: String, width: CGFloat,
                                          @ViewBuilder content: () -> Content) -> some View {
        VStack(spacing: 4) {
            content().frame(maxHeight: .infinity)
            StripLabel(title: title).stripFooter()
        }
        .stripSurface(width: width, background: stripBackground)
        .controlSize(.small)
    }

    private var multibandPlot: some View {
        HStack(spacing: 4) {
            bandViewSelector
            if let selectedBand {
                responsePlot(.dynamics, title: "Curve", width: 266, band: selectedBand)
                    .id(selectedBand)
            } else {
                plotStrip("Response", width: 266) {
                    EffectPlot(kind: .crossover, accent: accent, monitor: monitor,
                                       bands: frequencyBands, enabled: unitEnabled, liveCurve: plotPreview != nil,
                                       controls: crossoverControls,
                                       draft: plotDraft, editable: editable, editPending: editPending, canRemoveBand: canRemoveBand,
                                       preview: previewPlot, commit: commitPlot, removeBand: removeBand)
                        .equatable()
                }
            }
        }
    }

    private var bandViewSelector: some View {
        let size: CGFloat = 22
        let gap: CGFloat = 1
        let layout = EffectStripDragLayout(widths: Array(repeating: size, count: bands.count), gap: gap)
        let vertical = bands.count <= 7
        let axis: Axis = vertical ? .vertical : .horizontal
        let stack = vertical ? AnyLayout(VStackLayout(spacing: gap)) : AnyLayout(HStackLayout(spacing: gap))
        let preview = bandPreview(fromSelector: true, layout: layout)
        let shape = RoundedRectangle(cornerRadius: 5)
        let selectorWidth = vertical ? 42 : 20 + CGFloat(bands.count + 1) * (size + gap) - gap
        return stack {
            bandViewButton("A", name: "All bands", id: nil, size: size)
                .overlay(alignment: vertical ? .bottom : .trailing) {
                    if !bands.isEmpty { bandViewDivider(axis) }
                }
            if !bands.isEmpty {
                bandDragMonitor(layout: layout, axis: axis, fromSelector: true,
                                click: editable ? { id, _, _ in selectBandView(id) } : nil) {
                    stack {
                        ForEach(Array(bandEntries.enumerated()), id: \.element.id) { position, entry in
                            if let id = UUID(uuidString: entry.id) {
                                let number = entry.index + 1
                                bandViewButton("\(number)", name: "Band \(number) curve", id: id, size: size,
                                               lifted: preview?.source == position)
                                    .overlay(alignment: vertical ? .bottom : .trailing) {
                                        if position + 1 < bands.count { bandViewDivider(axis) }
                                    }
                                    .effectStripOffset(preview, index: position, layout: layout, axis: axis,
                                                       animate: !reduceMotion && bandDragOrder == bandIDs)
                            }
                        }
                    }
                }
            }
        }
        .background(SoundDeskControlStyle.surface, in: shape)
        .clipShape(shape)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Band Views")
        .padding(.vertical, 6)
        .frame(maxHeight: .infinity, alignment: .top)
        .stripSurface(width: selectorWidth, background: stripBackground)
    }

    private func bandViewDivider(_ axis: Axis) -> some View {
        Rectangle().fill(.primary.opacity(0.28))
            .frame(width: axis == .vertical ? 10 : 1, height: axis == .vertical ? 1 : 10)
            .offset(x: axis == .horizontal ? 1 : 0, y: axis == .vertical ? 1 : 0)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    private func bandViewButton(_ text: String, name: String, id: UUID?, size: CGFloat, lifted: Bool = false) -> some View {
        let selected = selectedBand == id
        return Button {
            selectBandView(id)
        } label: {
            Text(text)
                .font(.system(size: SoundDeskControlStyle.segmentLabelSize, weight: selected ? .semibold : .medium))
                .frame(width: size, height: size)
        }
        .buttonStyle(SoundDeskControlStyle(cornerRadius: 0, selectionFill: selected ? accent.opacity(0.24) : nil,
                                         drawsSurface: false))
        .background {
            if lifted { stripBackground.overlay(SoundDeskControlStyle.surface) }
        }
        .accessibilityLabel(name)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .help(name)
    }

    private func selectBandView(_ id: UUID?) {
        viewedBand = selectedBand == id ? nil : id
    }

    private var frequencyBands: [EffectPlot.Band] {
        let bands = settings(applying: plotPreview)["bands"]?.array?.compactMap(\.object) ?? []
        return bands.indices.map { index in
            let low = index == 0 ? 20 : bands[index - 1]["upper_hz"]?.number ?? 20
            let high = bands[index]["upper_hz"]?.number ?? 20_000
            let id = bands[index]["id"]?.choice.flatMap(UUID.init(uuidString:))
            return .init(start: EffectPlot.frequencyPosition(low),
                         end: EffectPlot.frequencyPosition(high),
                         threshold: bands[index]["threshold_db"]?.number ?? 0,
                         enabled: bands[index]["enabled"]?.flag != false,
                         thresholdControl: .init(kind: .threshold, band: id, fixedIndex: id == nil ? index : nil),
                         crossoverControl: index + 1 < bands.count
                            ? .init(kind: .crossover, band: id, fixedIndex: id == nil ? index : nil) : nil)
        }
    }

    private var crossoverControls: [EffectPlotControl] {
        let bands = effect.unit.state["bands"]?.array?.compactMap(\.object) ?? []
        return bands.enumerated().flatMap { index, band -> [EffectPlotControl] in
            guard let id = band["id"]?.choice.flatMap(UUID.init(uuidString:)),
                  let threshold = band["threshold_db"]?.number else { return [] }
            let name = "Band \(index + 1)"
            var controls: [EffectPlotControl] = [
                .init(kind: .threshold, band: index, bandID: id, name: name, values: ["threshold_db": threshold])
            ]
            if index + 1 < bands.count, let frequency = band["upper_hz"]?.number,
               let next = bands[index + 1]["upper_hz"]?.number {
                let minimum = index > 0 ? (bands[index - 1]["upper_hz"]?.number ?? 19) + 1 : 20
                let maximum = next - 1
                if minimum <= maximum {
                    controls.append(.init(kind: .crossover, band: index, bandID: id, name: "Crossover \(index + 1)–\(index + 2)",
                                          values: ["upper_hz": frequency], frequencyBounds: minimum...maximum))
                }
            }
            return controls
        }
    }

    private func usesEqualizerGain(_ band: [String: EffectValue]) -> Bool {
        band["mode"]?.choice.map { ["Bell", "LowShelf", "HighShelf"].contains($0) } ?? true
    }

    private var equalizerControls: [EffectPlotControl] {
        let bands = effect.unit.state["bands"]?.array?.compactMap(\.object) ?? []
        return bands.enumerated().map { index, band in
            var values = [String: Double]()
            if type != "daw.eq3" || index != 1 {
                values["frequency_hz"] = band["frequency_hz"]?.number
                values["q"] = band["q"]?.number
            }
            if usesEqualizerGain(band) { values["gain_db"] = band["gain_db"]?.number }
            let title = type == "daw.eq3" && index < 3 ? ["Low", "Mid", "High"][index] : "Band \(index + 1)"
            return .init(kind: .equalizer, band: index, bandID: band["id"]?.choice.flatMap(UUID.init(uuidString:)),
                         name: title, values: values)
        }
    }

    private func equalizerMarkers(in bands: [[String: EffectValue]]) -> [EffectPlot.Marker] {
        let controls = equalizerControls
        return bands.enumerated().compactMap { index, band in
            let frequency: Double
            if type == "daw.eq3" && index == 1, bands.count == 3 {
                frequency = sqrt((bands[0]["frequency_hz"]?.number ?? 250)
                                 * (bands[2]["frequency_hz"]?.number ?? 2500))
            } else if let value = band["frequency_hz"]?.number {
                frequency = value
            } else {
                return nil
            }
            return .init(x: EffectPlot.frequencyPosition(frequency),
                         value: usesEqualizerGain(band) ? band["gain_db"]?.number ?? 0 : 0,
                         name: String(index + 1), enabled: band["enabled"]?.flag != false,
                         control: controls[index].id)
        }
    }

    private func dynamicsControl(_ band: UUID?) -> EffectPlotControl? {
        let saved = effect.unit.state
        let bands = saved["bands"]?.array?.compactMap(\.object) ?? []
        let index = band.flatMap { id in bands.firstIndex { $0["id"]?.choice.flatMap(UUID.init(uuidString:)) == id } }
        if band != nil && index == nil { return nil }
        let values = index.map { bands[$0] } ?? saved
        guard let threshold = values["threshold_db"]?.number, let ratio = values["ratio"]?.number else { return nil }
        return .init(kind: .dynamics, band: index, bandID: band,
                     name: type == "daw.expander" ? "Expander curve" : "Compressor curve",
                     values: ["threshold_db": threshold, "ratio": ratio])
    }

    private func previewPlot(_ drag: EffectPlotDrag?) {
        plotDraft = drag
        previewEffect(drag.map { $0.control.edit(effect: effect.id, values: $0.values) })
    }

    private func commitPlot(_ drag: EffectPlotDrag) {
        plotCommitPending = commitEffectPreview(drag.control.edit(effect: effect.id, values: drag.values))
        if plotCommitPending {
            plotDraft = drag
        } else {
            previewPlot(nil)
        }
    }

    private func responsePlot(_ kind: EffectPlot.Kind, title: String, width: CGFloat,
                              band: UUID? = nil) -> some View {
        let preview = plotPreview
        let request = EffectResponseLoader.Request(band: band, settings: effect.unit.state, preview: preview)
        let responseState = settings(applying: preview)
        let responseBands = responseState["bands"]?.array?.compactMap(\.object) ?? []
        let bandState = band.flatMap { id in responseBands.first { $0["id"]?.choice.flatMap(UUID.init(uuidString:)) == id } }
        let enabled = unitEnabled && bandState?["enabled"]?.flag != false
        let settings = bandState ?? responseState
        let immediateCurve = kind == .dynamics || type == "daw.multiband-eq"
        let dynamics = kind == .dynamics ? dynamicsControl(band) : nil
        let controls = kind == .equalizer ? equalizerControls : dynamics.map { [$0] } ?? []
        let bandActions: EffectPlotBandActions? = if kind == .equalizer, type == "daw.multiband-eq" {
            .init(enabled: Dictionary(bands.compactMap { band -> (UUID, Bool)? in
                guard let id = band["id"]?.choice.flatMap(UUID.init(uuidString:)) else { return nil }
                return (id, band["enabled"]?.flag != false)
            }, uniquingKeysWith: { first, _ in first }), setEnabled: { ids, enabled in
                guard acceptsEdits else { return }
                edit(.init(operation: .parameter, id: effect.id, bandIds: ids,
                           field: "enabled", value: .flag(enabled)))
            }, remove: { ids in
                guard acceptsEdits, canRemoveBand else { return }
                edit(.init(operation: .removeBand, id: effect.id, bandIds: ids))
            })
        } else { nil }
        let markers: [EffectPlot.Marker] = switch kind {
        case .equalizer: equalizerMarkers(in: responseBands)
        case .dynamics: settings["threshold_db"]?.number.map {
            [.init(x: min(1, max(0, ($0 + 72) / 84)), value: $0, name: "", enabled: true, control: dynamics?.id)]
        } ?? []
        default: []
        }
        return plotStrip(title, width: width) {
            SoundDeskLiveView {
                let sampled = switch (kind, type) {
                case (.dynamics, _):
                    SoundDeskPlayback.dynamicsCurve(settings, expanding: type == "daw.expander")
                case (.equalizer, "daw.multiband-eq"):
                    SoundDeskPlayback.multibandEQResponse(settings, sampleRate: sampleRate)
                default:
                    responseLoader.response(for: request)
                }
                EffectPlot(kind: kind, accent: accent, points: sampled.points.map(Optional.some), bandCurves: sampled.bands,
                                   monitor: monitor, band: band, markers: markers, enabled: enabled,
                                   dynamicsGeometry: sampled.dynamics, liveCurve: preview != nil, controls: controls,
                                   draft: plotDraft, editable: editable, editPending: editPending, canRemoveBand: canRemoveBand,
                                   preview: previewPlot, commit: commitPlot, removeBand: removeBand, bandActions: bandActions)
                    .equatable()
            }
        }
        .onChange(of: request, initial: true) { _, request in
            if !immediateCurve { responseLoader.update(request, load: response) }
        }
    }

    @ViewBuilder private var loudnessStrips: some View {
        loudnessReadouts("Loudness", start: 0, labels: ["Momentary", "Short term", "Integrated"], units: ["LUFS", "LUFS", "LUFS"])
        loudnessReadouts("Maxima", start: 3, labels: ["Max M", "Max S", "Max TP"], units: ["LUFS", "LUFS", "dBTP"])
        loudnessReadouts("Range", start: 6, labels: ["LRA", "Low", "High"], units: ["LU", "LUFS", "LUFS"])
        loudnessReadouts("Dynamics", start: 9, labels: ["True peak", "PSR", "PLR"], units: ["dBTP", "LU", "LU"])
        let historyWidth: CGFloat = 176
        let historyInset: CGFloat = 8
        plotStrip("History", width: historyWidth) {
            VStack(spacing: 4) {
                BinaryPicker(label: "History metric", titles: ("Momentary", "Short term"), selection: $shortTermHistory)
                    .frame(width: historyWidth - 2 * historyInset)
                    .padding(.top, 6)
                let target = state["target"]?.number
                EffectPlot(kind: .loudness, accent: accent, monitor: monitor, shortTermHistory: shortTermHistory,
                                   reference: unitEnabled ? (target == 1 ? -14 : target == 2 ? -23 : nil) : nil,
                                   enabled: unitEnabled)
                    .equatable()
            }
        }
        plotStrip("Out", width: EffectLayout.stripWidth) {
            SoundDeskLiveView {
                VStack(spacing: 8) {
                    let incomplete = (loudnessValue(13) ?? 0) > 0
                    VStack(spacing: 4) {
                        Text(incomplete ? "Incomplete" : "Elapsed")
                            .font(.caption2).foregroundStyle(incomplete ? Color.red : .secondary)
                        Text(Duration.seconds(loudnessValue(12) ?? 0).formatted(.time(pattern: .minuteSecond)))
                            .font(.caption.monospacedDigit())
                    }
                    .frame(height: 52)
                    loudnessButton(monitor?.loudness?.held == true ? "Resume" : "Hold") { loudnessAction(false) }
                    loudnessButton("Reset") { loudnessAction(true) }
                }
                .disabled(!unitEnabled || monitor?.loudness == nil)
                .padding(.horizontal, 8)
                .padding(.top, 4)
                .frame(maxHeight: .infinity, alignment: .top)
            }
        }
    }

    private func loudnessButton(_ title: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .frame(maxWidth: .infinity)
                .frame(height: 22)
        }
        .buttonStyle(SoundDeskControlStyle())
        .frame(height: 52)
    }

    private func loudnessValue(_ index: Int) -> Double? {
        guard unitEnabled, let summary = monitor?.loudness?.summary, summary.indices.contains(index),
              summary.indices.contains(12), (summary[12] ?? 0) > 0 else { return nil }
        return summary[index]
    }

    private func loudnessReadouts(_ title: String, start: Int, labels: [String], units: [String]) -> some View {
        plotStrip(title, width: EffectLayout.stripWidth) {
            SoundDeskLiveView {
                VStack(spacing: 8) {
                    ForEach(labels.indices, id: \.self) { index in
                        let value = loudnessValue(start + index)
                        VStack(spacing: 4) {
                            Text(labels[index]).font(.caption2).foregroundStyle(.secondary)
                            Text(value.map {
                                $0.formatted(.number.precision(.fractionLength(1))) + " " + units[index]
                            } ?? (unitEnabled && [0, 1, 2, 3, 4, 5, 7, 8, 9].contains(start + index) ? "−∞ " + units[index] : "—"))
                            .font(.caption.monospacedDigit())
                        }
                        .frame(maxHeight: .infinity)
                    }
                }
                .padding(.vertical, 6)
            }
        }
    }

    private var bandIDs: [UUID] {
        visibleBandOrder.compactMap { bands[$0]["id"]?.choice.flatMap(UUID.init(uuidString:)) }
    }

    private var bandStripWidth: CGFloat {
        EffectLayout(type: type).bandWidth(index: 0)
    }

    private var bandStripLayout: EffectStripDragLayout {
        .init(widths: Array(repeating: bandStripWidth, count: bands.count), gap: 4)
    }

    @ViewBuilder private var bandBank: some View {
        let layout = bandStripLayout
        if variableBands && !bands.isEmpty {
            let ids = bandIDs
            bandDragMonitor(layout: layout, axis: .horizontal) {
                HStack(spacing: 4) { bandStrips(layout: layout) }
            }
                .onChange(of: ids) { _, _ in bandDrag = nil }
                .onChange(of: acceptsEdits) { _, active in if !active && bandDrag?.held == true { bandDrag = nil } }
                .onChange(of: pendingBandMoves.contains(effect.id)) { _, pending in
                    if !pending && bandDrag?.held == false { bandDrag = nil }
                }
        } else {
            bandStrips(layout: layout)
        }
    }

    private func bandDragMonitor<Content: View>(layout: EffectStripDragLayout, axis: Axis,
                                                fromSelector: Bool = false,
                                                click: ((UUID, SoundDeskEvent.ModifierFlags, Int) -> Void)? = nil,
                                                @ViewBuilder content: () -> Content) -> some View {
        let ids = bandIDs
        return content().effectStripMonitor(enabled: acceptsEdits && ids.count == bands.count,
                                                     strips: ids, layout: layout, axis: axis, click: click) { preview in
            if let preview {
                if bandDrag == nil || bandDragFromSelector != fromSelector {
                    bandDragOrder = ids
                    bandDragFromSelector = fromSelector
                }
                bandDrag = preview
            } else if bandDragFromSelector == fromSelector {
                bandDrag = nil
            }
        } commit: { id, source, drop in
            guard let target = drop.target else { return }
            moveBand(id, from: source, to: target)
        }
    }

    private func bandPreview(fromSelector: Bool = false, layout: EffectStripDragLayout) -> EffectStripDragPreview? {
        guard bandDragOrder == bandIDs, var preview = bandDrag,
              preview.held || pendingBandMoves.contains(effect.id) else { return nil }
        if fromSelector != bandDragFromSelector {
            guard let target = preview.target else { return nil }
            preview.translation = layout.snappedOffset(from: preview.source, to: target)
            preview.held = false
        }
        return preview
    }

    private struct BandStrip: Identifiable {
        let index: Int
        let id: String
    }

    private var bandEntries: [BandStrip] {
        visibleBandOrder.map { BandStrip(index: $0, id: bands[$0]["id"]?.choice ?? String($0)) }
    }

    private func bandStrips(layout dragLayout: EffectStripDragLayout) -> some View {
        ForEach(bandEntries) { strip in
            let band = strip.index
            let values = bandValues(band)
            let bandId = values["id"]?.choice.flatMap(UUID.init(uuidString:))
            let title: String = switch type {
            case "daw.harmonic-lift" where harmonicTitles.indices.contains(band): harmonicTitles[band]
            case "daw.eq3" where band < 3, "daw.ott" where band < 3: ["Low", "Mid", "High"][band]
            case "daw.multiband-eq": "B\(band + 1)"
            default: "Band \(band + 1)"
            }
            let layout = EffectLayout(type: type)
            let content = self.strip(title: title, columns: layout.bandFields(index: band), in: values,
                                     width: layout.bandWidth(index: band), band: band, bandId: bandId)
            if variableBands, let bandId {
                reorderableBand(content, id: bandId, band: band, title: title, layout: dragLayout)
            } else {
                content
            }
        }
    }

    private func bandValues(_ index: Int) -> [String: EffectValue] {
        var values = bands[index]
        guard type == "daw.exciter", values["shape"]?.choice == "mid_shelf" else { return values }
        let current = settings(applying: knobDraft)["bands"]?.array?.compactMap(\.object) ?? bands
        let left = index > 0 ? current[index - 1]["frequency_hz"]?.number ?? 20 : 20
        let right = index + 1 < current.count ? current[index + 1]["frequency_hz"]?.number ?? 20_000 : 20_000
        values["frequency_hz"] = .number(sqrt(left * right))
        return values
    }

    private func bandID(at visibleIndex: Int) -> UUID? {
        let order = visibleBandOrder
        guard order.indices.contains(visibleIndex) else { return nil }
        return bands[order[visibleIndex]]["id"]?.choice.flatMap(UUID.init(uuidString:))
    }

    private func moveBand(_ id: UUID, from source: Int, to target: Int) {
        guard acceptsEdits, source != target, visibleBandOrder.indices.contains(target) else { return }
        let before = bandID(at: target > source ? target + 1 : target)
        edit(.init(operation: .moveBand, id: effect.id, before: before, bandId: id))
    }

    private func reorderableBand<Content: View>(_ content: Content, id: UUID, band: Int,
                                               title: String, layout: EffectStripDragLayout) -> some View {
        let order = visibleBandOrder
        let index = order.firstIndex(of: band) ?? 0
        let orderMatches = bandDragOrder == bandIDs
        let drag = bandPreview(layout: layout)
        return content
            .effectStripOffset(drag, index: index, layout: layout, animate: !reduceMotion && orderMatches)
            .contextMenu {
                Button("Move \(title) Left") { moveBand(id, from: index, to: index - 1) }
                    .disabled(!editable || index == 0)
                Button("Move \(title) Right") { moveBand(id, from: index, to: index + 1) }
                    .disabled(!editable || index >= order.count - 1)
                if canRemoveBand {
                    Divider()
                    Button("Remove \(title)", role: .destructive) {
                        removeBand(id)
                    }
                    .disabled(!editable)
                }
            }
    }

    private func removeBand(_ id: UUID) {
        guard acceptsEdits, canRemoveBand, bandIDs.contains(id) else { return }
        edit(.init(operation: .removeBand, id: effect.id, bandId: id))
    }

    private func strip(title: String, columns: [[String?]], in values: [String: EffectValue],
                       width: CGFloat? = nil, band: Int? = nil, bandId: UUID? = nil) -> some View {
        let variableBand = band != nil && variableBands
        let exciterBand = type == "daw.exciter" && band != nil
        let footerTitle = if exciterBand, let band { "B\(band + 1)" } else { title }
        let compactBand = variableBand && !exciterBand
        let rowHeight: CGFloat = compactBand ? 42 : UnitStyle.regularRowHeight
        let powerField: String? = switch (type, title) {
        case ("daw.auto-filter", "LFO"): "lfo_enabled"
        case ("daw.drive-v2", "Color"): "color_enabled"
        case ("daw.plate-reverb", "Drive"): "drive_enabled"
        case ("daw.plate-reverb", "High-pass"), ("daw.ambient-reverb", "High-pass"): "highpass_enabled"
        case ("daw.plate-reverb", "Low-pass"), ("daw.ambient-reverb", "Low-pass"): "lowpass_enabled"
        default: nil
        }
        let stripEnabled = powerField.flatMap { values[$0]?.flag } ?? true
        let reductionRail = (type == "daw.harmonic-lift" && title == "Maximizer") || (type == "daw.limiter" && title == "Out")
        let levelRail = band != nil && (variableBands || ["daw.eq3", "daw.harmonic-lift", "daw.ott"].contains(type))
        let alignTopRail = levelRail || reductionRail ||
            ["daw.eq3", "daw.harmonic-lift", "daw.ott", "daw.limiter"].contains(type)
        return VStack(spacing: 0) {
            HStack(alignment: .top, spacing: 8) {
                ForEach(columns.indices, id: \.self) { column in
                    VStack(spacing: compactBand ? 3 : UnitStyle.regularRowSpacing) {
                        ForEach(columns[column].indices, id: \.self) { row in
                            let slot = columns[column][row]
                            let field = switch slot {
                            case "predelay_ms" where type == "daw.shimmer-reverb" && values["sync"]?.flag == true: "note"
                            case "rate_hz" where values["rate_mode"]?.choice == "note": "note_rate"
                            default: slot
                            }
                            Group {
                                if let field {
                                    let isCrossover = type == "daw.ott" && ["low_frequency_hz", "high_frequency_hz"].contains(field)
                                    let settings = isCrossover ? state : values
                                    if let value = settings[field] {
                                        control(field, value: value, band: isCrossover ? nil : band,
                                                bandId: isCrossover ? nil : bandId, values: settings)
                                            .disabled(!stripEnabled || (type == "daw.plate-reverb" && field == "hq" &&
                                                                       values["gated"]?.flag == true) ||
                                                      (type == "daw.drive" && title == "Color" && field != "color_shape" &&
                                                                       values["color_shape"]?.choice == "off"))
                                            .allowsHitTesting(!editPending)
                                    } else if field == "reduction", let bandId {
                                        bandReduction(bandId)
                                    }
                                } else {
                                    Color.clear.accessibilityHidden(true)
                                }
                            }
                            .frame(height: rowHeight, alignment: exciterBand && row == 0 ? .top : .center)
                        }
                    }
                    .frame(maxWidth: .infinity)
                }
            }
            .padding(.horizontal, 8)
            .padding(.top, alignTopRail ? 9 : 4)
            .padding(.bottom, compactBand ? 0 : 4)
            Spacer(minLength: 0)
            HStack(alignment: .center, spacing: variableBand ? UnitStyle.stripGap : 5) {
                if let band, let enabled = values["enabled"]?.flag {
                    bandPower(title: title, enabled: enabled, band: band, id: bandId)
                        .stripDragControl(variableBand)
                } else if let powerField {
                    effectPower(title: title, enabled: stripEnabled) {
                        edit(.init(operation: .parameter, id: effect.id, field: powerField, value: .flag(!stripEnabled)))
                    }
                }
                StripLabel(title: footerTitle, active: stripEnabled && values["enabled"]?.flag != false)
                    .accessibilityLabel(title)
                    .layoutPriority(1)
                if variableBand, let bandId {
                    let soloed = monitor?.soloBands?.contains(bandId) == true
                    Button { toggleBandSolo(bandId) } label: {
                        Text("S").font(.system(size: 10, weight: .semibold))
                            .frame(width: EffectLayout.footerHeight, height: EffectLayout.footerHeight)
                    }
                    .buttonStyle(SoundDeskControlStyle(cornerRadius: UnitStyle.stripCornerRadius,
                                                      selectionFill: soloed ? MixToggle.soloFill : nil))
                    .accessibilityLabel(soloed ? "Unsolo \(title)" : "Solo \(title)")
                    .accessibilityAddTraits(soloed ? .isSelected : [])
                    .disabled(!unitEnabled)
                    .allowsHitTesting(!editPending)
                    .stripDragControl()
                }
            }
            .stripFooter()
            .help(variableBand ? "Drag to reorder \(title)" : "")
        }
        .stripSurface(width: width ?? EffectLayout.stripWidth, background: stripBackground)
        .overlay(alignment: .top) {
            SoundDeskLiveView {
                Group {
                    if levelRail, let band {
                        let fixed = monitor?.fixedLevels.flatMap { $0.indices.contains(band) ? $0[band] : nil }
                        let meter = bandId.flatMap { monitor?.bandLevels?[$0.uuidString.lowercased()] } ?? .init(value: fixed ?? 0)
                        let reading = exciterBand ? EffectTelemetry.Meter(value: meter.value) : meter
                        EffectMeter(label: type == "daw.ott" ? "Gain change" : "Band level",
                                            reading: unitEnabled && values["enabled"]?.flag != false ? reading : .init(value: 0),
                                            scale: type == "daw.ott" ? .change : .level, rail: railColor)
                    } else if reductionRail {
                        EffectMeter(label: "Gain reduction", reading: unitEnabled ? monitor?.reduction ?? .init(value: 0) : .init(value: 0),
                                            scale: .reduction, rail: railColor)
                    }
                }
                .frame(height: exciterBand ? 4 : 3)
                .padding(.horizontal, 10)
                .padding(.top, 2)
                .allowsHitTesting(false)
            }
        }
        .controlSize(.small)
    }

    private func bandPower(title: String, enabled: Bool, band: Int, id: UUID?) -> some View {
        effectPower(title: title, enabled: enabled) {
            setBandEnabled(!enabled, band: band, id: id)
        }
    }

    private func setBandEnabled(_ enabled: Bool, band: Int? = nil, id: UUID?) {
        guard acceptsEdits else { return }
        let index = if let id {
            bands.firstIndex { $0["id"]?.choice.flatMap(UUID.init(uuidString:)) == id }
        } else { band }
        guard let index else { return }
        edit(.init(operation: .parameter, id: effect.id, band: index, bandId: id,
                   field: "enabled", value: .flag(enabled)))
    }

    private func effectPower(title: String, enabled: Bool, action: @escaping () -> Void) -> some View {
        StripPowerButton(title: title, enabled: enabled) {
            if acceptsEdits { action() }
        }
        .allowsHitTesting(!editPending)
    }

    private func bandReduction(_ band: UUID) -> some View {
        SoundDeskLiveView {
            let reduction = unitEnabled ? monitor?.bands?[band.uuidString.lowercased()]?.reduction ?? 0 : 0
            VStack(spacing: 4) {
                Text(reduction.formatted(.number.precision(.fractionLength(1))) + " dB")
                    .font(.system(size: 9).monospacedDigit())
                ProgressView(value: min(reduction, 24), total: 24)
                    .progressViewStyle(.linear).tint(.orange)
                    .padding(.horizontal, 4)
            }
            .accessibilityLabel("Gain reduction")
        }
    }

    private func knobEdit(_ field: String, band: Int?, bandId: UUID?) -> EffectKnobEdit<EffectValue> {
        func edit(_ value: EffectValue) -> EffectEdit {
            .init(operation: .parameter, id: effect.id, band: band, bandId: bandId, parameters: [field: value])
        }
        return .init(session: knobSession, pending: editPending, preview: { value in
            knobDraft = value.map(edit)
            previewEffect(knobDraft)
        }, commit: { commitEffectPreview(edit($0)) })
    }

    @ViewBuilder private func control(_ field: String, value: EffectValue, band: Int?, bandId: UUID?,
                                      values: [String: EffectValue]) -> some View {
        let name = fieldLabel(field)
        let factoryValue = defaultValue(for: field, band: band)
        let submit: (EffectValue) -> Void = { newValue in
            guard acceptsEdits, newValue != value else { return }
            edit(.init(operation: .parameter, id: effect.id, band: band, bandId: bandId, field: field, value: newValue))
        }
        switch value {
        case .flag(let enabled):
            let binding = Binding(get: { enabled }, set: { submit(.flag($0)) })
            let modes: (String, String, String)? = switch (type, field) {
            case ("daw.shimmer-reverb", "sync"): ("Mode", "Time", "Sync")
            case ("daw.shimmer-reverb", "warm"): ("Warm", "Off", "On")
            case ("daw.loudness-meter", "hq"): ("TP quality", "ECO", "HQ")
            case ("daw.loudness-meter", "continuous"): ("Clock", "Transport", "Continuous")
            case ("daw.plate-reverb", "hq"), ("daw.ambient-reverb", "hq"): ("Quality", "ECO", "HQ")
            case ("daw.plate-reverb", "gated"): ("Tail", "Normal", "Gated")
            case ("daw.plate-reverb", "dark"): ("Color", "Bright", "Dark")
            default: nil
            }
            if let (label, off, on) = modes {
                selectorRow(label) {
                    UnitPicker(title: label, selection: binding, options: [false, true]) { $0 ? on : off }
                }
            } else {
                Toggle(name, isOn: binding)
#if os(macOS)
                    .toggleStyle(.checkbox)
#else
                    .toggleStyle(.button)
#endif
            }
        case .number(let number):
            if field == "note_rate", ["daw.auto-filter", "daw.chorus"].contains(type),
               let labels = numberChoices(field) {
                let order = [1, 0, 4, 2, 3, 7, 5, 6, 10, 8, 9, 13, 11, 12, 16, 14, 15,
                             19, 17, 18, 22, 20, 21, 25, 23, 24, 26]
                let reset = factoryValue?.number.flatMap { order.firstIndex(of: Int($0)) } ?? 13
                EffectChoice(name: name, labels: order.map { labels[$0] },
                                     selection: order.firstIndex(of: Int(number)) ?? 0, style: .rate,
                                     accent: accent, railColor: railColor, reset: reset,
                                     liveEdit: knobEdit(field, band: band, bandId: bandId).map { .number(Double(order[$0])) }) {
                    submit(.number(Double(order[$0])))
                }
            } else if let labels = numberChoices(field) {
                selectorRow(name) {
                    UnitPicker(title: name, selection: Binding(get: { Int(number) }, set: { submit(.number(Double($0))) }),
                               options: Array(labels.indices)) { labels[$0] }
                }
            } else {
                let layout = EffectLayout(type: type)
                let exciterFrequency = type == "daw.exciter" && field == "frequency_hz"
                let shape = values["shape"]?.choice
                let reset = exciterFrequency ? (shape == "low_shelf" ? 250.0 : 2500.0) : factoryValue?.number
                let spec = layout.knob(field, band: band, values: values)?.withReset(reset)
                EffectNumber(name: name, value: number, spec: spec,
                                     accent: accent, railColor: railColor,
                                     knobSize: variableBands && band != nil && type != "daw.exciter"
                                         ? KnobFace.compactSize : KnobFace.regularSize,
                                     readout: layout.readout(field, spec: spec),
                                     stripControl: variableBands && bandId != nil,
                                     modulation: {
                                         let key = bandId.map { "\($0.uuidString.lowercased()):\(field)" }
                                             ?? band.map { "\($0):\(field)" } ?? field
                                         return monitor?.modulation?[key]
                                     },
                                     liveEdit: knobEdit(field, band: band, bandId: bandId).map(EffectValue.number),
                                     submit: { submit(.number($0)) })
                    .disabled((exciterFrequency && (shape == "mid_shelf" || shape == "full_range")) ||
                              (field == "gain_db" && type == "daw.multiband-eq" &&
                               !(values["mode"]?.choice.map { ["Bell", "LowShelf", "HighShelf"].contains($0) } ?? true)))
            }
        case .choice(let selected):
            let options = choices(field, selected: selected)
            if let style = choiceStyle(field), options.count > 1, let index = options.firstIndex(of: selected) {
                let labels = field == "mode" && type == "daw.limiter" ? ["Peak", "True"] : options.map(fieldLabel)
                let reset = factoryValue?.choice.flatMap { options.firstIndex(of: $0) } ?? (field == "rate_mode" ? 1 : 0)
                EffectChoice(name: name, labels: labels, selection: index, style: style,
                                     accent: accent, railColor: railColor,
                                     diagrams: style == .diagrams ? options.map(EffectChoice.diagram) : [],
                                     reset: reset, stripControl: variableBands && bandId != nil,
                                     liveEdit: knobEdit(field, band: band, bandId: bandId).map { .choice(options[$0]) }) {
                    submit(.choice(options[$0]))
                }
            } else {
                let picker = UnitPicker(title: name, selection: Binding(get: { selected }, set: { submit(.choice($0)) }),
                                        options: options, optionLabel: fieldLabel)
                .stripDragControl(variableBands && bandId != nil)
                if (type == "daw.multiband-eq" && field == "mode") ||
                    (type == "daw.harmonic-lift" && field == "quality") {
                    picker.labelsHidden().tint(.primary)
                } else {
                    selectorRow(name) { picker }
                }
            }
        default: EmptyView()
        }
    }

    private func choiceStyle(_ field: String) -> EffectChoice.Style? {
        switch (type, field) {
        case ("daw.filter", "shape"), ("daw.auto-filter", "shape"), ("daw.auto-filter", "wave"),
             ("daw.drive", "color_shape"), ("daw.drive-v2", "color_shape"):
            .diagrams
        case ("daw.auto-filter", "rate_mode"), ("daw.chorus", "rate_mode"),
             ("daw.compressor", "detection"), ("daw.expander", "detection"),
             ("daw.multiband-compressor", "detection"), ("daw.ott", "detection"),
             ("daw.direction-mixer", "input"), ("daw.limiter", "mode"), ("daw.limiter", "routing"):
            .twoWay
        default: nil
        }
    }

    private func selectorRow<Control: View>(_ title: String, @ViewBuilder control: () -> Control) -> some View {
        VStack(spacing: 3) {
            Text(title).font(.caption2).foregroundStyle(.secondary)
            control().labelsHidden().tint(.primary)
        }
        .frame(maxWidth: .infinity)
    }

    private func numberChoices(_ field: String) -> [String]? {
        switch (type, field) {
        case (_, "note_rate"):
            ["4 bars", "2 bars", "1 bar", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64"].flatMap { note in
                [note, "\(note) D", "\(note) T"]
            }
        case ("daw.shimmer-reverb", "note"):
            ["1/64", "1/32", "1/16T", "1/32D", "1/16", "1/8T", "1/16D", "1/8", "1/4T", "1/8D", "1/4",
             "1/2T", "1/4D", "1/2", "1/1T", "1/2D"]
        case ("daw.loudness-meter", "target"): ["Off", "−14 LUFS", "−23 LUFS"]
        default: nil
        }
    }

    private func choices(_ field: String, selected: String) -> [String] {
        let options: [String] = switch field {
        case "mode" where type == "daw.multiband-eq":
            ["Bell", "LowShelf", "HighShelf", "LowPass", "HighPass", "Notch", "HighPass4", "LowPass4", "HighPass8", "LowPass8"]
        case "mode" where type == "daw.exciter": ["soft", "tube", "tape", "hard"]
        case "mode": ["peak", "true_peak"]
        case "input", "routing": ["left_right", "mid_side"]
        case "detection": ["peak", "rms"]
        case "rate_mode": ["hz", "note"]
        case "wave": ["sine", "triangle", "saw_up", "saw_down", "square"]
        case "quality": ["normal", "hq"]
        case "shape" where type == "daw.saturator": ["analog_clip", "soft_sine", "bass_shaper", "medium_curve", "hard_curve"]
        case "shape" where type == "daw.exciter": ["low_shelf", "mid_shelf", "high_shelf", "full_range"]
        case "shape": ["low_pass", "high_pass", "band_pass", "notch"]
        case "clip_mode" where type == "daw.saturator": ["no_clip", "soft_clip", "hard_clip", "tube_clip"]
        case "clip_mode": ["none", "soft", "hard", "tube"]
        case "clip": ["soft", "hard", "tube"]
        case "drive_mode": ["Soft", "Hard", "Tube"]
        case "color_shape" where type == "daw.drive": ["off", "mid_scoop", "mid_hump", "mid_hump_bass_cut"]
        case "color_shape": ["mid_scoop", "mid_hump", "mid_hump_bass_cut"]
        case "highpass_slope", "lowpass_slope": ["Db6", "Db12", "Db24"]
        default: []
        }
        return options.contains(selected) ? options : [selected]
    }

    private func fieldLabel(_ field: String) -> String {
        switch field {
        case "q": "Q"
        case "hq" where type == "daw.harmonic-lift": "HQ 2×"
        case "hq": "HQ"
        case "clip" where type == "daw.drive-v2": "Clip mode"
        case "gain" where type == "daw.drive-v2": "Drive Gain"
        case "tone" where type == "daw.drive-v2": "Drive Tone"
        case "level_db" where type == "daw.drive-v2": "Output Level"
        case "mode" where type == "daw.exciter": "Clip mode"
        case "frequency_hz" where type == "daw.exciter": "Frequency"
        case "level_db" where type == "daw.exciter": "Level"
        case "Db6": "6 dB/oct"
        case "Db12": "12 dB/oct"
        case "Db24": "24 dB/oct"
        case "hz": "Hz"
        case "rms": "RMS"
        case "left_right": "L/R"
        case "mid_side": "M/S"
        case "enabled": "On"
        case "drive_db" where type == "daw.saturator": "Drive"
        case "level_db" where ["daw.saturator", "daw.shimmer-reverb", "daw.harmonic-lift"].contains(type): "Level"
        case "predelay_ms" where type == "daw.shimmer-reverb", "note" where type == "daw.shimmer-reverb": "Pre-delay"
        case "dry_wet": "Dry/Wet"
        case "frequency_hz": "Freq. (Hz)"
        case "tone" where type == "daw.ambient-reverb": "High-pass frequency"
        case "highpass_slope", "lowpass_slope": "Slope"
        case "output_gain_db", "level_db": "Gain (dB)"
        default:
            field.replacingOccurrences(of: "([a-z])([A-Z])", with: "$1 $2", options: .regularExpression)
                .replacingOccurrences(of: "_db", with: " (dB)")
                .replacingOccurrences(of: "_hz", with: " (Hz)")
                .replacingOccurrences(of: "_ms", with: " (ms)")
                .replacingOccurrences(of: "_degrees", with: " (°)")
                .replacingOccurrences(of: "_", with: " ")
                .capitalized.replacingOccurrences(of: "(Db)", with: "(dB)")
        }
    }

}


enum UnitStyle {
    static let inset: CGFloat = 4
    static let unitHeight: CGFloat = 218
    static let stripHeight = unitHeight - 2 * inset
    static let stripCornerRadius: CGFloat = 5
    static let stripGap: CGFloat = 4
    static let regularRowHeight: CGFloat = 52
    static let regularRowSpacing: CGFloat = 8
    static let rowPitch = regularRowHeight + regularRowSpacing
    static let power = Color(red: 197.0 / 255, green: 78.0 / 255, blue: 88.0 / 255)
}

private extension EnvironmentValues {
    @Entry var isUnitDragGhost = false
}

extension View {
    func unitShell(background: Color, border: Color, selection: Color? = nil) -> some View {
        let shell = RoundedRectangle(cornerRadius: EffectsLane.Shell.cornerRadius)
        return frame(height: UnitStyle.unitHeight)
            .background(background.mix(with: border, by: 0.5))
            .clipShape(shell)
            .unitSelectionOutline(selection)
    }

    func unitSelectionOutline(_ selection: Color?) -> some View {
        overlay {
            if let selection {
                RoundedRectangle(cornerRadius: EffectsLane.Shell.cornerRadius)
                    .strokeBorder(selection, lineWidth: 2)
                    .allowsHitTesting(false)
            }
        }
    }

    func unitDragGhost() -> some View {
        shadow(color: .black.opacity(0.24), radius: 5)
            .opacity(0.55)
            .environment(\.isUnitDragGhost, true)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    func stripSurface(width: CGFloat, background: Color) -> some View {
        frame(width: width, height: UnitStyle.stripHeight)
            .background(background, in: .rect(cornerRadius: UnitStyle.stripCornerRadius))
    }

    func stripFooter() -> some View {
        frame(maxWidth: .infinity)
            .frame(height: EffectLayout.footerHeight)
            .padding(.bottom, 6)
    }
}

struct StripLabel: View {
    let title: String
    var active = true

    var body: some View {
        Text(title).font(.system(size: 11, weight: .semibold)).lineLimit(1)
            .foregroundStyle(active ? .primary : .secondary)
    }
}

struct UnitRailLabel: View {
    let title: String
    var emphasized = false
    @Environment(\.isUnitDragGhost) private var ghost

    var body: some View {
        GeometryReader { geometry in
            StripLabel(title: title, active: emphasized || ghost)
                .minimumScaleFactor(0.35)
                .frame(width: max(0, geometry.size.height - 2))
                .rotationEffect(.degrees(-90))
                .position(x: geometry.size.width / 2, y: geometry.size.height / 2)
        }
        .accessibilityLabel(title)
        .help(title)
    }
}

struct UnitDotButton: View {
    let title: String
    let on: Bool
    let color: Color
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Circle().fill(on ? color : .clear)
                .strokeBorder(on ? color : .secondary)
                .frame(width: 10, height: 10)
                .frame(width: 22, height: EffectsLane.Shell.capHeight)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(title)
        .accessibilityLabel(title)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

struct UnitPicker<Value: Hashable>: View {
    let title: String
    @Binding var selection: Value
    let options: [Value]
    var drawsSurface = true
    var fillsWidth = false
    let optionLabel: (Value) -> String

    @ViewBuilder var body: some View {
#if os(iOS)
        compactMenu
#else
        if fillsWidth {
            compactMenu
        } else {
            Picker(title, selection: $selection) {
                ForEach(options, id: \.self) { Text(optionLabel($0)).tag($0) }
            }
        }
#endif
    }

    private var compactMenu: some View {
        UnitMenu(title: title, value: options.contains(selection) ? optionLabel(selection) : "Unavailable",
                 drawsSurface: drawsSurface, fillsWidth: fillsWidth) {
            ForEach(options, id: \.self) { option in
                Button {
                    selection = option
                } label: {
                    if selection == option {
                        Label(optionLabel(option), systemImage: "checkmark")
                    } else {
                        Text(optionLabel(option))
                    }
                }
            }
        }
    }
}

struct UnitMenu<Content: View>: View {
    let title: String
    let value: String
    var drawsSurface = true
    var fillsWidth = false
    @ViewBuilder let content: () -> Content
    @Environment(\.isEnabled) private var enabled

    @ViewBuilder
    var body: some View {
#if os(iOS)
        compactMenu
#else
        if fillsWidth {
            compactMenu
        } else {
            Menu(content: content) {
                Text(value).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
            }
            .menuStyle(.button)
            .controlSize(.small)
            .tint(.primary)
            .accessibilityLabel(title)
            .accessibilityValue(value)
            .help(value)
        }
#endif
    }

    private var compactMenu: some View {
        Menu(content: content) {
            HStack(spacing: 4) {
                Text(value)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 8, weight: .semibold))
            }
            .font(.system(size: 11))
            .foregroundStyle(fillsWidth && !enabled ? .tertiary : .primary)
            .padding(.horizontal, 6)
            .frame(height: 20)
            .background(drawsSurface && !fillsWidth ? SoundDeskControlStyle.surface : Color.clear, in: .rect(cornerRadius: 4))
            .contentShape(Rectangle())
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .frame(maxWidth: fillsWidth ? .infinity : nil)
        .background(fillsWidth && drawsSurface ? SoundDeskControlStyle.surface : Color.clear, in: .rect(cornerRadius: 4))
        .accessibilityLabel(title)
        .accessibilityValue(value)
        .help(value)
    }
}

struct UnitAddStrip: View {
    let title: String
    let action: () -> Void

    @Environment(\.isEnabled) private var enabled
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            let ink: Color = enabled && hovered ? .primary : .secondary
            Image(systemName: "plus")
                .font(.system(size: 9))
                .frame(width: 18, height: 18)
                .overlay { Circle().strokeBorder(ink) }
                .foregroundStyle(ink)
                .opacity(enabled ? 1 : 0.45)
                .frame(width: 34, height: UnitStyle.stripHeight)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovered = $0 }
        .help(title)
        .accessibilityLabel(title)
    }
}

struct StripPowerButton: View {
    let title: String
    let enabled: Bool
    let action: () -> Void

    var body: some View {
        let ink = enabled ? UnitStyle.power : .secondary
        Button(action: action) {
            StripPowerGlyph()
                .stroke(ink, style: StrokeStyle(lineWidth: 1.1, lineCap: .round))
                .frame(width: EffectLayout.footerHeight, height: EffectLayout.footerHeight)
                .background(ink.opacity(enabled ? 0.13 : 0), in: .circle)
                .overlay { Circle().strokeBorder(ink.opacity(0.7)) }
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(enabled ? "Bypass \(title)" : "Enable \(title)")
    }

    private struct StripPowerGlyph: Shape {
        func path(in rect: CGRect) -> Path {
            let center = CGPoint(x: rect.midX, y: rect.midY)
            let radius = min(rect.width, rect.height) * 0.21
            return Path { path in
                path.addArc(center: center, radius: radius, startAngle: .degrees(-50),
                            endAngle: .degrees(230), clockwise: false)
                path.move(to: CGPoint(x: center.x, y: center.y - radius))
                path.addLine(to: center)
            }
        }
    }
}
