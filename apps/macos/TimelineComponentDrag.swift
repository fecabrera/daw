import AppKit
import Observation
import SwiftUI

extension TimelineInstrumentEdit.Component {
    var isSource: Bool { ["oscillators", "sampler", "noise", "hosted"].contains(kind) }

    var dragID: UUID {
        if let id { return id }
        let kinds = ["oscillators", "sampler", "noise", "hosted", "amplitude", "macros"]
        let slot = kinds.firstIndex(of: kind).map { UInt8($0 + 1) } ?? 0
        return UUID(uuid: (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, slot))
    }
}

@MainActor @Observable
final class TimelineComponentDragState {
    typealias Component = TimelineInstrumentEdit.Component
    @ObservationIgnored var tabs: [UUID: CGRect] = [:]
    private(set) var owner: UUID?
    private(set) var selection = Set<Component>()
    private(set) var target: UUID?
    private var snap = TimelineSnapFeedback<UUID>()

    func select(_ units: [Component], owner: UUID, extending: Bool = false) {
        if !extending || self.owner != owner { selection = Set(units) }
        else { for unit in units where !selection.insert(unit).inserted { selection.remove(unit) } }
        self.owner = owner
    }

    func aim(at target: UUID?) {
        if self.target != target { self.target = target }
        snap.update(target)
    }

    func clearTarget() {
        if target != nil { target = nil }
        snap.reset()
    }
}

struct TimelineComponentBank<Content: View>: View {
    typealias Component = TimelineInstrumentEdit.Component
    typealias Drop = TimelineInstrumentEdit.ComponentDrop

    let owner: UUID
    let components: [Component]
    let dragState: TimelineComponentDragState
    let editable: Bool
    let editPending: Bool
    let canTransfer: (Drop) -> Bool
    let commit: (Drop) -> Bool
    let remove: ([Component]) -> Void
    let toggleCollapse: (Component) -> Void
    @ViewBuilder let component: (Component) -> Content

    @State private var widths: [Component: CGFloat] = [:]
    @State private var drag: TimelineEffectStripDragPreview?
    @FocusState private var focused: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let gap = TimelineLaneMetrics.horizontalInset
        let ids = components.map(\.dragID)
        let ready = components.allSatisfy { widths[$0] != nil }
        let layout = TimelineEffectStripDragLayout(widths: components.compactMap { widths[$0] }, gap: gap)
        let preview = drag?.held == true || editPending ? drag : nil
        let selected = dragState.owner == owner ? Set(dragState.selection.map(\.dragID)) : []
        HStack(spacing: gap) {
            ForEach(Array(components.enumerated()), id: \.element) { index, unit in
                component(unit)
                    .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { widths[unit] = $0 }
                    .timelineGroupStripOffset(preview, index: index, animate: !reduceMotion)
                    .opacity(dragState.target != nil && selected.contains(unit.dragID) ? 0.55 : 1)
            }
        }
        .background {
            Color.clear
                .contentShape(Rectangle())
                .focusable()
                .focused($focused)
                .focusEffectDisabled()
                .onTapGesture {
                    focused = true
                    dragState.select([], owner: owner)
                }
        }
        .timelineEffectStripMonitor(enabled: editable && ready, strips: ids, layout: layout,
            handle: CGRect(x: 0, y: TimelineEffectsLane.Shell.capHeight, width: TimelineEffectsLane.Shell.leadingWidth,
                           height: TimelineLaneMetrics.unitHeight - TimelineEffectsLane.Shell.capHeight),
            scopeAtPress: { index, _ in .init(pressed: index, ids: ids, selection: selected, layout: layout) },
            resolveDrop: { _, drop in
                guard let command = localDrop(drop), canTransfer(command) else {
                    var invalid = drop
                    invalid.target = nil
                    return invalid
                }
                return drop
            }, allowsCopy: true, allowsCrossAxisDrag: true,
            redirect: .init(route: route, cancel: dragState.clearTarget),
            click: { id, flags, count in
                guard let unit = components.first(where: { $0.dragID == id }) else { return }
                focused = true
                dragState.select([unit], owner: owner, extending: flags.contains(.shift))
                if count == 2 { toggleCollapse(unit) }
            }) { next in
                if let scope = next?.scope, drag?.held != true {
                    dragState.select(scope.movingRows.map { components[$0] }, owner: owner)
                }
                drag = next
            } commit: { _, _, drop in
                if let command = localDrop(drop), canTransfer(command), commit(command) { drag = drop }
                else { drag = nil }
            }
        .onChange(of: components) { _, _ in drag = nil }
        .onChange(of: editPending) { _, pending in if !pending { drag = nil } }
        .onKeyPress(keys: ["a"], phases: .down) { press in
            guard canEditSelection, press.modifiers == .command else { return .ignored }
            dragState.select(components, owner: owner)
            return .handled
        }
        .onKeyPress(keys: [.delete, .deleteForward], phases: .down) { press in
            guard canEditSelection, press.modifiers.isEmpty, dragState.owner == owner else { return .ignored }
            let selection = components.filter(dragState.selection.contains)
            guard !selection.isEmpty else { return .ignored }
            remove(selection)
            return .handled
        }
    }

    private var canEditSelection: Bool {
        focused && editable && drag?.held != true && dragState.target == nil
            && !(NSApp.keyWindow?.firstResponder is NSTextView)
    }

    private func localDrop(_ drop: TimelineEffectStripDragPreview) -> Drop? {
        guard let scope = drop.scope, let index = drop.target else { return nil }
        let moving = scope.movingRows.map { components[$0] }
        let rest = scope.remainingRows.map { components[$0] }
        let first = rest.prefix(while: \.isSource).count
        let target = max(first, index)
        return .init(source: owner, destination: owner, components: moving,
                     before: rest.indices.contains(target) ? rest[target] : nil, duplicate: drop.copying)
    }

    private func route(_ pointer: TimelineEffectStripDragRedirect.Pointer) -> Bool {
        guard let target = dragState.tabs.first(where: { $0.key != owner && $0.value.contains(pointer.position) })?.key else {
            dragState.clearTarget()
            return false
        }
        let moving = components.filter { pointer.ids.contains($0.dragID) }
        let drop = Drop(source: owner, destination: target, components: moving, duplicate: pointer.copying)
        let accepted = canTransfer(drop)
        if pointer.released {
            if accepted { _ = commit(drop) }
            dragState.clearTarget()
        } else {
            dragState.select(moving, owner: owner)
            dragState.aim(at: accepted ? target : nil)
            (accepted ? (pointer.copying ? NSCursor.dragCopy : .closedHand) : .operationNotAllowed).set()
        }
        return true
    }
}
