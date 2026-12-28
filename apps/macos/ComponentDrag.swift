#if os(macOS)
import AppKit
#else
import UIKit
#endif
import Observation
import SwiftUI

func adjacentUnit<Unit: Hashable>(in order: [Unit], selected: Set<Unit>, forward: Bool) -> Unit? {
    let edge = forward ? order.lastIndex(where: selected.contains) : order.firstIndex(where: selected.contains)
    guard let edge else { return nil }
    let next = edge + (forward ? 1 : -1)
    return order.indices.contains(next) ? order[next] : nil
}

#if os(macOS)
/// Window-local owner read by the workspace input monitor only during Delete dispatch.
@MainActor
final class UnitDeleteInput {
    private weak var owner: UnitDeleteRegistration.Attachment?

    fileprivate func register(_ view: UnitDeleteRegistration.Attachment) { owner = view }

    fileprivate func unregister(_ view: UnitDeleteRegistration.Attachment) {
        if owner === view { owner = nil }
    }

#if WORKFLOW_EVIDENCE
    static func workflowOwner(in view: NSView) -> (selection: Set<UUID>, editable: Bool)? {
        if let attachment = view as? UnitDeleteRegistration.Attachment,
           attachment.input?.owner === attachment, attachment.window?.isKeyWindow == true,
           !attachment.isHiddenOrHasHiddenAncestor {
            return attachment.workflowState?()
        }
        return view.subviews.lazy.compactMap { workflowOwner(in: $0) }.first
    }
#endif

    func handle(unmodified: Bool) -> Bool {
        guard let owner, owner.window?.isKeyWindow == true, !owner.isHiddenOrHasHiddenAncestor,
              let remove = owner.remove else { return false }
        if unmodified && SoundDeskEvent.pressedMouseButtons == 0 { remove() }
        return true
    }
}

extension EnvironmentValues {
    @Entry var unitDeleteInput: UnitDeleteInput? = nil
}

private struct UnitDeleteRegistration: NSViewRepresentable {
    @Environment(\.unitDeleteInput) private var input
    let workflowState: () -> (Set<UUID>, Bool)
    let remove: () -> Void

    func makeNSView(context: Context) -> Attachment { Attachment() }

    func updateNSView(_ view: Attachment, context: Context) {
        view.remove = remove
#if WORKFLOW_EVIDENCE
        view.workflowState = workflowState
#endif
        view.bind(input)
    }

    static func dismantleNSView(_ view: Attachment, coordinator: ()) {
        view.bind(nil)
        view.remove = nil
    }

    final class Attachment: NSView {
        fileprivate weak var input: UnitDeleteInput?
#if WORKFLOW_EVIDENCE
        var workflowState: (() -> (Set<UUID>, Bool))?
#endif
        var remove: (() -> Void)?

        override func hitTest(_ point: NSPoint) -> NSView? { nil }

        func bind(_ input: UnitDeleteInput?) {
            guard self.input !== input else { return }
            self.input?.unregister(self)
            self.input = input
            if window != nil { input?.register(self) }
        }

        override func viewWillMove(toWindow newWindow: NSWindow?) {
            input?.unregister(self)
            super.viewWillMove(toWindow: newWindow)
        }

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if window != nil { input?.register(self) }
        }
    }
}
#endif

extension View {
    func onUnitArrowPress(_ navigate: @escaping (Bool) -> KeyPress.Result) -> some View {
        onKeyPress(keys: [.leftArrow, .rightArrow, .upArrow, .downArrow], phases: [.down, .repeat]) { press in
            guard press.modifiers.intersection([.shift, .control, .option, .command]).isEmpty,
                  !SoundDeskInput.editingText else { return .ignored }
            return navigate(press.key == .rightArrow || press.key == .downArrow)
        }
    }

    @ViewBuilder
    func onUnitDelete(focused: Bool, workflowState: @escaping () -> (Set<UUID>, Bool),
                      remove: @escaping () -> Void) -> some View {
#if os(macOS)
        background {
            if focused {
                UnitDeleteRegistration(workflowState: workflowState, remove: remove).accessibilityHidden(true)
            }
        }
#else
        onKeyPress(keys: [.delete, .deleteForward], phases: .down) { press in
            guard focused, press.modifiers.intersection([.shift, .control, .option, .command]).isEmpty else {
                return .ignored
            }
            remove()
            return .handled
        }
#endif
    }
}

extension InstrumentEdit.Component {
    var isSource: Bool { ["oscillators", "sampler", "noise", "hosted"].contains(kind) }

    var dragID: UUID {
        if let id { return id }
        let kinds = ["oscillators", "sampler", "noise", "hosted", "amplitude", "macros"]
        let slot = kinds.firstIndex(of: kind).map { UInt8($0 + 1) } ?? 0
        return UUID(uuid: (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, slot))
    }
}

@MainActor @Observable
final class ComponentDragState {
    typealias Component = InstrumentEdit.Component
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

struct ComponentBank<Content: View>: View {
    typealias Component = InstrumentEdit.Component
    typealias Drop = InstrumentEdit.ComponentDrop

    let owner: UUID
    let components: [Component]
    let dragState: ComponentDragState
    let destination: (CGPoint) -> UUID?
    let editable: Bool
    let editPending: Bool
    let canTransfer: (Drop) -> Bool
    let commit: (Drop) -> Bool
    let remove: ([Component]) -> Void
    let toggleCollapse: (Component) -> Void
    var revealSelection: (UUID) -> Void = { _ in }
    @ViewBuilder let component: (Component) -> Content

    @State private var widths: [Component: CGFloat] = [:]
    @State private var drag: EffectStripDragPreview?
    @FocusState private var focused: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let gap = TimelineLaneMetrics.horizontalInset
        let ids = components.map(\.dragID)
        let ready = components.allSatisfy { widths[$0] != nil }
        let layout = EffectStripDragLayout(widths: components.compactMap { widths[$0] }, gap: gap)
        let preview = drag?.held == true || editPending ? drag : nil
        let selected = dragState.owner == owner ? Set(dragState.selection.map(\.dragID)) : []
        HStack(spacing: gap) {
            ForEach(Array(components.enumerated()), id: \.element) { index, unit in
                component(unit)
                    .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { widths[unit] = $0 }
                    .groupStripOffset(preview, index: index, animate: !reduceMotion)
                    .opacity(dragState.target != nil && selected.contains(unit.dragID) ? 0.55 : 1)
                    .id(unit.dragID)
            }
        }
        .background {
            Color.clear
                .contentShape(Rectangle())
                .focusable()
                .focused($focused)
                .focusEffectDisabled()
                .onUnitArrowPress { forward in
                    guard canEditSelection, !selected.isEmpty else { return .ignored }
                    if let id = adjacentUnit(in: ids, selected: selected, forward: forward),
                       let unit = components.first(where: { $0.dragID == id }) {
                        dragState.select([unit], owner: owner)
                        revealSelection(id)
                    }
                    return .handled
                }
                .onTapGesture {
                    focused = true
                    dragState.select([], owner: owner)
                }
        }
        .effectStripMonitor(enabled: editable && ready, strips: ids, layout: layout,
            handle: CGRect(x: 0, y: EffectsLane.Shell.capHeight, width: EffectsLane.Shell.leadingWidth,
                           height: TimelineLaneMetrics.unitHeight - EffectsLane.Shell.capHeight),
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
        .onUnitDelete(focused: focused && dragState.owner == owner,
                      workflowState: { (selected, canEditSelection) }) {
            guard canEditSelection else { return }
            let selection = components.filter(dragState.selection.contains)
            if !selection.isEmpty { remove(selection) }
        }
    }

    private var canEditSelection: Bool {
        focused && editable && drag?.held != true && dragState.target == nil
            && !SoundDeskInput.editingText
    }

    private func localDrop(_ drop: EffectStripDragPreview) -> Drop? {
        guard let scope = drop.scope, let index = drop.target else { return nil }
        let moving = scope.movingRows.map { components[$0] }
        let rest = scope.remainingRows.map { components[$0] }
        let first = rest.prefix(while: \.isSource).count
        let target = max(first, index)
        return .init(source: owner, destination: owner, components: moving,
                     before: rest.indices.contains(target) ? rest[target] : nil, duplicate: drop.copying)
    }

    private func route(_ pointer: EffectStripDragRedirect.Pointer) -> Bool {
        guard let target = destination(pointer.position), target != owner else {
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
            (accepted ? (pointer.copying ? SoundDeskCursor.dragCopy : .closedHand) : .operationNotAllowed).set()
        }
        return true
    }
}
