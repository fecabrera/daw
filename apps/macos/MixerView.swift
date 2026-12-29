#if os(macOS)
import AppKit
#else
import UIKit
#endif
import SwiftUI

enum MixerStripMetrics {
    static let stripWidth: CGFloat = 120
    static let defaultFaderHeight = SoundDeskDefaults.shared.mixerFaderHeight
    private static let defaultFaderSnapDistance = 6.0
    static let footerHeight: CGFloat = 34
    static let panHeight: CGFloat = 58
    static let readoutHeight: CGFloat = 20
    static let readoutGap: CGFloat = 6
    static let routingHeight: CGFloat = 21
    static let routingGap: CGFloat = 7
    static let inputRowHeight = routingHeight + routingGap
    static let compactRowHeight: CGFloat = 22
    static let compactRowGap: CGFloat = 5
    static let sectionPadding: CGFloat = 7

    static func sendRackHeight(_ count: Int) -> CGFloat { 37 + CGFloat(count) * 30 }

    static func effectsHeight(_ count: Int) -> CGFloat {
        CGFloat(count) * (compactRowHeight + compactRowGap) + compactRowHeight
    }

    static func fixedHeight(gutter: CGFloat, fader: CGFloat) -> CGFloat {
        gutter + MixerHeader.height + 2 * inputRowHeight + 2 * sectionPadding
            + 6 + 3 + outputHeight(fader: fader)
    }

    static func outputHeight(fader: CGFloat) -> CGFloat {
        panHeight + readoutHeight + readoutGap + fader + footerHeight
    }

    static func boundedFaderHeight(_ value: Double) -> Double {
        value.isFinite ? min(480, max(48, value)) : defaultFaderHeight
    }

    static func draggedFaderHeight(_ value: Double) -> Double {
        if abs(value - defaultFaderHeight) <= defaultFaderSnapDistance { return defaultFaderHeight }
        return boundedFaderHeight(value)
    }
}

struct MixerStackLimits {
    let effects: CGFloat
    let sends: CGFloat

    init(room: CGFloat, effects: Int, sends: Int) {
        let minEffects = MixerStripMetrics.effectsHeight(0)
        let minSends = MixerStripMetrics.sendRackHeight(0)
        let extra = max(0, room - minEffects - minSends)
        let desiredEffects = MixerStripMetrics.effectsHeight(effects)
        self.sends = min(MixerStripMetrics.sendRackHeight(sends),
                         minSends + max(extra / 2, extra - (desiredEffects - minEffects)))
        self.effects = minEffects + extra - (self.sends - minSends)
    }
}

private extension EnvironmentValues {
    @Entry var mixerStackLimits: MixerStackLimits?
}

private struct MixerStackViewport<Content: View>: View {
    let natural: CGFloat
    let limit: CGFloat?
    @ViewBuilder let content: () -> Content

    var body: some View {
        if let limit, natural > limit + 0.5 {
            ScrollView(.vertical) {
                content()
                    .frame(maxWidth: .infinity)
                    .background { OverlayScrollers(hoverEntireViewport: true).accessibilityHidden(true) }
            }
            .frame(height: limit)
        } else {
            content()
        }
    }
}

struct MixerResizeHandle: View {
    let fader: CGFloat
    @Binding var height: Double
    @GestureState private var dragging = false
    @State private var start: CGFloat?
#if os(macOS)
    @State private var snapFeedback = TimelineSnapFeedback<Double>()
#endif

    var body: some View {
        let hitHeight: CGFloat = 14
        Color.clear
            .frame(height: hitHeight)
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
#if os(macOS)
            .pointerStyle(TimelineClipEdgePointer.style(.resizeUpDown))
            .gesture(DragGesture(minimumDistance: 1, coordinateSpace: .global)
                .updating($dragging) { _, active, _ in active = true }
                .onChanged { resize(by: $0.translation.height) })
            .onChange(of: dragging) { _, active in
                if !active { start = nil }
            }
#else
            .background {
                MixerResizeTouchInput(resize: resize, finish: { start = nil })
                    .accessibilityHidden(true)
            }
#endif
            .help("Resize mixer controls")
            .accessibilityLabel("Mixer controls height")
            .accessibilityValue("\(Int(fader.rounded())) points")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: height = MixerStripMetrics.boundedFaderHeight(Double(fader) + 16)
                case .decrement: height = MixerStripMetrics.boundedFaderHeight(Double(fader) - 16)
                @unknown default: break
                }
            }
            .padding(.bottom, MixerStripMetrics.outputHeight(fader: fader) + 0.5 - hitHeight / 2)
    }

    private func resize(by delta: CGFloat) {
        if start == nil {
            start = fader
#if os(macOS)
            let defaultHeight = MixerStripMetrics.defaultFaderHeight
            snapFeedback.reset(to: Double(fader) == defaultHeight ? defaultHeight : nil)
#endif
        }
        let next = MixerStripMetrics.draggedFaderHeight(Double((start ?? fader) - delta))
#if os(macOS)
        snapFeedback.update(next == MixerStripMetrics.defaultFaderHeight ? next : nil)
#endif
        height = next
    }
}

#if os(iOS)
private struct MixerResizeTouchInput: UIViewRepresentable {
    let resize: (CGFloat) -> Void
    let finish: () -> Void

    func makeUIView(context: Context) -> Surface { Surface() }

    func updateUIView(_ view: Surface, context: Context) {
        view.resize = resize
        view.finish = finish
    }

    final class Surface: UIView, UIGestureRecognizerDelegate {
        var resize: ((CGFloat) -> Void)?
        var finish: (() -> Void)?
        private lazy var pan = UIPanGestureRecognizer(target: self, action: #selector(drag(_:)))

        override func didMoveToWindow() {
            super.didMoveToWindow()
            pan.view?.removeGestureRecognizer(pan)
            guard let window else { return }
            isUserInteractionEnabled = false
            pan.delegate = self
            pan.maximumNumberOfTouches = 1
            window.addGestureRecognizer(pan)
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
            !SoundDeskInput.modal && containsTouch(at: touch.location(in: window))
        }

        func containsTouch(at point: CGPoint) -> Bool {
            guard let window, bounds.contains(convert(point, from: window)) else { return false }
            var ancestor = superview
            while let view = ancestor {
                if view.clipsToBounds && !view.bounds.contains(view.convert(point, from: window)) { return false }
                ancestor = view.superview
            }
            return true
        }

        override func gestureRecognizerShouldBegin(_ gesture: UIGestureRecognizer) -> Bool {
            let velocity = pan.velocity(in: window)
            return abs(velocity.y) > abs(velocity.x)
        }

        func gestureRecognizer(_ gesture: UIGestureRecognizer,
                               shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            // Give the divider first choice over strip reordering and scroll-view pans.
            if let scrollView = other.view as? UIScrollView, other === scrollView.panGestureRecognizer {
                return true
            }
            return other.view === window && other is UILongPressGestureRecognizer
        }

        @objc private func drag(_ gesture: UIPanGestureRecognizer) {
            switch gesture.state {
            case .began, .changed: resize?(gesture.translation(in: window).y)
            case .ended:
                resize?(gesture.translation(in: window).y)
                finish?()
            case .cancelled, .failed: finish?()
            default: break
            }
        }
    }
}
#endif

enum MixerHeader {
    static let height: CGFloat = 28
    static let gutterHeight = height / 4
    static let maximumDepth = 3

    static func inset(for depth: Int) -> CGFloat {
        CGFloat(min(depth, maximumDepth)) * gutterHeight
    }
}

@MainActor
final class MixerDropArea {
    enum Bank: Hashable { case sources, returns, master }
    enum Target: Hashable {
        case track(SoundDeskProject.Row.ID)
        case master
    }

    var viewport = CGRect.zero
    var banks: [Bank: CGRect] = [:]
    var channels: [Target: (bank: Bank, frame: CGRect)] = [:]

    func showsChannel(_ id: SoundDeskProject.Row.ID) -> Bool {
        guard let channel = channels[.track(id)], let bank = banks[channel.bank] else { return false }
        let visibleWidth = min(bank.maxX, channel.frame.maxX) - max(bank.minX, channel.frame.minX)
        return visibleWidth >= min(bank.width, channel.frame.width)
    }

    func target(at point: CGPoint) -> Target? {
        guard viewport.contains(point) else { return nil }
        return channels.first {
            banks[$0.value.bank]?.contains(point) == true && $0.value.frame.contains(point)
        }?.key
    }

#if targetEnvironment(simulator)
    func dividerAcceptsSourceAndMasterTouches() -> Bool {
        guard let window = UIApplication.shared.connectedScenes
            .compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first,
              let sourceBank = banks[.sources], let master = channels[.master]?.frame,
              let source = channels.values.lazy.filter({ $0.bank == .sources })
                  .map({ $0.frame.intersection(sourceBank).intersection(self.viewport) })
                  .first(where: { !$0.isNull && $0.width > 20 }) else { return false }
        let surfaces = window.gestureRecognizers?.compactMap { $0.delegate as? MixerResizeTouchInput.Surface } ?? []
        return surfaces.contains { surface in
            guard abs(surface.bounds.width - viewport.width) < 1 else { return false }
            let y = surface.bounds.midY
            let sourceX = source.midX - viewport.minX + surface.bounds.minX
            let masterX = master.midX - viewport.minX + surface.bounds.minX
            return surface.containsTouch(at: surface.convert(CGPoint(x: sourceX, y: y), to: window))
                && surface.containsTouch(at: surface.convert(CGPoint(x: masterX, y: y), to: window))
                && !surface.containsTouch(at: surface.convert(CGPoint(x: sourceX, y: surface.bounds.maxY + 1), to: window))
        }
    }
#endif
}

struct MixerView<Strip: View>: View {
    static var stripWidth: CGFloat { MixerStripMetrics.stripWidth }

    private struct GutterTarget: Hashable {
        let slot: Int
        let parent: UUID?
    }

    let tracks: [SoundDeskProject.Track]
    let rows: [SoundDeskProject.Row]
    let selection: Set<SoundDeskProject.Row.ID>
    let background: Color
    let border: Color
    let headerTint: (SoundDeskProject.RGB?) -> Color
    let returnsVisible: Bool
    let masterVisible: Bool
    let dropArea: MixerDropArea
    let editable: Bool
    let editPending: Bool
    let catalogDragging: Bool
    let updateDrop: () -> Void
    let clearSelection: () -> Void
    let moveTracks: ([UUID], MixerTrackDrop) -> Void
    let reorderSubtracks: (UUID, [UUID], Int) -> Void
    let reorderReturns: ([UUID]) -> Void
    @Binding var sourceScroll: ScrollPosition
    @Binding var returnScroll: ScrollPosition
    @Binding var faderHeight: Double
    let sendSlots: Int
    let effectSlots: Int
    @ViewBuilder let strip: (SoundDeskProject.Row?, [Color], CGFloat, CGFloat) -> Strip

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var sourceDrag: EffectStripDragPreview?
    @State private var sourceDragOrder: [SoundDeskProject.Row.ID] = []
    @State private var returnDrag: EffectStripDragPreview?
    @State private var returnDragOrder: [UUID] = []
#if WORKFLOW_EVIDENCE
    @Environment(\.soundDeskWorkflowScenario) private var workflowScenario
#endif

    private var verticalAnchor: UnitPoint {
#if WORKFLOW_EVIDENCE
        if workflowScenario?.showMixerEffectRows == true { return .top }
#endif
        return .bottom
    }

    var body: some View {
        GeometryReader { space in
            let returnIDs = Set(tracks.filter { $0.kind == "return" }.map(\.id))
            let sources = rows.filter { !returnIDs.contains($0.id.track) }
            let returns = returnsVisible ? rows.filter { returnIDs.contains($0.id.track) } : []
            let gutter = MixerHeader.inset(for: sources.map(\.depth).max() ?? 0)
            let fader = CGFloat(MixerStripMetrics.boundedFaderHeight(faderHeight))
            let fixed = MixerStripMetrics.fixedHeight(gutter: gutter, fader: fader)
            let limits = MixerStackLimits(room: space.size.height - fixed, effects: effectSlots, sends: sendSlots)
            let height = fixed + limits.effects + limits.sends
            let masterWidth = masterVisible ? Self.stripWidth : 0
            let available = max(0, space.size.width - masterWidth)
            let sourceReserve = sources.isEmpty ? 0 : min(Self.stripWidth, available * 0.5)
            let returnsWidth = min(CGFloat(returns.count) * Self.stripWidth, max(0, available - sourceReserve))
            let sourceWidth = available - returnsWidth

            ScrollView(.vertical) {
                HStack(alignment: .top, spacing: 0) {
                    sourceBank(sources, width: sourceWidth, height: height, fader: fader, gutter: gutter,
                               adjoiningBank: returnsWidth > 0 || masterVisible)
                    if returnsWidth > 0 {
                        returnBank(returns, width: returnsWidth, height: height, fader: fader, gutter: gutter,
                                   adjoiningBank: masterVisible)
                    }
                    if masterVisible {
                        channel(nil, bank: .master, height: height, fader: fader, gutter: gutter, endDivider: true)
                            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) {
                                dropArea.banks[.master] = $0
                            }
                    }
                }
                .frame(height: height)
                .environment(\.mixerStackLimits, limits)
                .overlay(alignment: .bottom) {
                    if !sources.isEmpty || !returns.isEmpty || masterVisible {
                        MixerResizeHandle(fader: fader, height: $faderHeight)
                    }
                }
                .background { OverlayScrollers().accessibilityHidden(true) }
            }
            .defaultScrollAnchor(verticalAnchor, for: .initialOffset)
            .defaultScrollAnchor(verticalAnchor, for: .sizeChanges)
            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { dropArea.viewport = $0 }
        }
        .background(background)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Mixer")
    }

    private func sourceBank(_ rows: [SoundDeskProject.Row], width: CGFloat, height: CGFloat,
                            fader: CGFloat, gutter: CGFloat, adjoiningBank: Bool) -> some View {
        let ids = rows.map(\.id)
        let trackIndices = Dictionary(uniqueKeysWithValues: tracks.enumerated().map { ($0.element.id, $0.offset) })
        let layout = EffectStripDragLayout(widths: Array(repeating: Self.stripWidth, count: rows.count), gap: 0)
        let orderMatches = sourceDragOrder == ids
        let drag = orderMatches && (sourceDrag?.held == true || editPending) ? sourceDrag : nil
        let scope = drag?.scope
        let destination = drag.map { destinationAncestors(for: $0, rows: rows) } ?? []
        let orderChanges = drag?.target.map { scope?.mixerOrder?.changesOrder(at: $0) == true } ?? false
        let closesSourceGutters = drag?.trackDrop != nil || orderChanges
        let gutterTarget = destination.isEmpty ? nil : drag?.target.map { GutterTarget(slot: $0, parent: drag?.trackDrop?.parent) }
        let emptyWidth = max(0, width - CGFloat(rows.count) * Self.stripWidth)
        let last = rows.last?.id
        let drawsEndDivider = emptyWidth > 0 || !adjoiningBank
        return ScrollView(.horizontal) {
            LazyHStack(spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                    let moving = scope?.mixerOrder?.containsMovingRow(index) == true
                    let offset = scope?.offset(forStationaryRow: index, target: drag?.target) ?? 0
                    channel(row, bank: .sources, height: height, fader: fader, gutter: gutter,
                            endDivider: row.id == last && drawsEndDivider, trimGutterDivider: drag != nil)
                        .overlay(alignment: .top) {
                            if let drop = drag?.trackDrop, drop.entersGroup,
                               row.id.subtrack == nil, row.id.track == drop.parent,
                               let track = trackIndices[row.id.track] {
                                let top = isEmptyGroup(at: track) ? MixerHeader.inset(for: row.depth) : gutter
                                Rectangle().fill(.tint.opacity(0.3))
                                    .frame(height: gutter + MixerHeader.height - top)
                                    .padding(.top, top)
                                    .allowsHitTesting(false)
                            }
                        }
                        .opacity(moving ? 0 : 1)
                        .background(alignment: .topLeading) {
                            if !row.ancestorColors.isEmpty {
                                MixerGutters(colors: row.ancestorColors.prefix(MixerHeader.maximumDepth)
                                    .map { headerTint($0) }, border: border)
                                    .scaleEffect(x: moving && closesSourceGutters ? 0 : 1, y: 1, anchor: .leading)
                                    .animation(reduceMotion || drag == nil ? nil : .stripSnap,
                                               value: moving && closesSourceGutters)
                                    .allowsHitTesting(false)
                            }
                        }
                        .stripOffset(offset, animate: !reduceMotion && orderMatches)
                        .zIndex(moving ? -1 : 0)
                        .id(row.id)
                }
                Color.clear.frame(width: emptyWidth, height: height)
                    .contentShape(Rectangle())
                    .onTapGesture(perform: clearSelection)
                    .accessibilityHidden(true)
            }
            .scrollTargetLayout()
            .background(alignment: .topLeading) {
                ZStack(alignment: .topLeading) {
                    Color.clear.frame(width: 0, height: 0)
                    if let gutterTarget, let scope, let order = scope.mixerOrder {
                        let start = CGFloat(order.firstRow + gutterTarget.slot) * Self.stripWidth
                        MixerGutters(colors: destination.map { headerTint($0) }, border: border)
                            .frame(width: scope.layout.widths[order.source])
                            .alignmentGuide(.leading) { _ in -start }
                            .id(gutterTarget)
                            .transition(HierarchyGutterTransition(axis: .horizontal))
                    }
                }
                .animation(reduceMotion || drag == nil ? nil : .stripSnap, value: gutterTarget)
                .allowsHitTesting(false)
            }
            .overlay(alignment: .topLeading) {
                if let drag, let scope {
                    dragOverlay(drag, scope: scope, rows: rows, height: height, fader: fader,
                                gutter: gutter, destinationDepth: closesSourceGutters ? destination.count : nil,
                                endDivider: drawsEndDivider)
                }
            }
            .effectStripMonitor(enabled: editable && !catalogDragging,
                                        strips: ids.map { $0.subtrack ?? $0.track }, layout: layout,
                                        handle: CGRect(x: 0, y: gutter, width: Self.stripWidth, height: MixerHeader.height),
                                        scopeAtPress: { index, _ in
                guard let order = MixerTrackOrder(at: index, in: rows, selected: selection) else { return nil }
                return .init(order: order, stripWidth: Self.stripWidth)
            }, resolveDrop: { point, drag in
                resolveTrackDrop(at: point, drag: drag, rows: rows, trackIndices: trackIndices, gutter: gutter)
            }, catalogDragActive: catalogDragging, allowsCrossAxisDrag: true) { preview in
                if preview != nil { sourceDragOrder = ids }
                sourceDrag = preview
            } commit: { _, _, drop in
                guard let order = drop.scope?.mixerOrder else { return }
                if let track = drop.trackDrop {
                    moveTracks(order.selection.map(\.track), track)
                } else if let source = order.selection.first, source.subtrack != nil, let target = drop.target {
                    reorderSubtracks(source.track, order.selection.compactMap(\.subtrack), target)
                }
            }
            .background { OverlayScrollers(applyOverlayOnMount: true).accessibilityHidden(true) }
        }
        .scrollPosition($sourceScroll)
        .defaultScrollAnchor(.topLeading)
        .frame(width: width, height: height)
        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { dropArea.banks[.sources] = $0 }
        .onChange(of: ids) { _, _ in sourceDrag = nil }
        .onChange(of: editable && !catalogDragging) { _, active in
            if !active && sourceDrag?.held == true { sourceDrag = nil }
        }
        .onChange(of: editPending) { _, pending in
            if !pending && sourceDrag?.held == false { sourceDrag = nil }
        }
    }

    private func dragOverlay(_ drag: EffectStripDragPreview, scope: EffectStripDragScope,
                             rows: [SoundDeskProject.Row], height: CGFloat, fader: CGFloat,
                             gutter: CGFloat, destinationDepth: Int?, endDivider: Bool) -> some View {
        HStack(alignment: .top, spacing: 0) {
            ForEach(scope.mixerOrder?.movingBranches ?? [], id: \.lowerBound) { branch in
                let rootDepth = rows[branch.lowerBound].depth
                let depth = destinationDepth ?? min(rootDepth, MixerHeader.maximumDepth)
                let inset = MixerHeader.inset(for: depth)
                HStack(spacing: 0) {
                    ForEach(rows[branch]) { row in
                        let internalAncestors = Array(row.ancestorColors.dropFirst(rootDepth)
                            .prefix(MixerHeader.maximumDepth - depth))
                        channelStrip(row, ancestors: internalAncestors, height: height - inset, fader: fader,
                                     gutter: max(0, gutter - inset), endDivider: endDivider && row.id == rows.last?.id,
                                     trimGutterDivider: true)
                    }
                }
                .padding(.top, inset)
                .animation(reduceMotion ? nil : .stripSnap, value: inset)
            }
        }
        .fixedSize(horizontal: true, vertical: false)
        .offset(x: scope.movingOrigin)
        .effectStripOffset(drag, index: drag.source, layout: scope.layout, animate: !reduceMotion)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func destinationAncestors(for drag: EffectStripDragPreview,
                                      rows: [SoundDeskProject.Row]) -> [SoundDeskProject.RGB] {
        guard let order = drag.scope?.mixerOrder else { return [] }
        let limit = MixerHeader.maximumDepth
        if let parent = drag.trackDrop?.parent,
           let row = rows.first(where: { $0.id == .init(track: parent) }), let color = row.color {
            return Array((row.ancestorColors + [color]).prefix(limit))
        }
        let pressed = rows[order.pressedRow]
        if pressed.id.subtrack != nil, let target = drag.target, order.changesOrder(at: target) {
            return Array(pressed.ancestorColors.prefix(limit))
        }
        return []
    }

    private func isEmptyGroup(at index: Int) -> Bool {
        tracks.dropFirst(index + 1).first?.groupId != tracks[index].id
    }

    private func resolveTrackDrop(at point: CGPoint, drag: EffectStripDragPreview,
                                  rows: [SoundDeskProject.Row], trackIndices: [UUID: Int],
                                  gutter: CGFloat) -> EffectStripDragPreview {
        guard let scope = drag.scope, let order = scope.mixerOrder, let target = drag.target,
              rows[order.pressedRow].id.subtrack == nil else { return drag }
        let groupCenter: ClosedRange<CGFloat> = 0.25...0.75
        let previous = sourceDragOrder == rows.map(\.id) ? sourceDrag : nil
        let groupPosition = rows.indices.lazy.compactMap { index -> CGFloat? in
            let row = rows[index]
            guard !order.containsMovingRow(index), row.id.subtrack == nil,
                  let track = trackIndices[row.id.track], tracks[track].kind == "group" else { return nil }
            let empty = isEmptyGroup(at: track)
            let top = empty ? MixerHeader.inset(for: row.depth) : gutter
            guard (top..<(gutter + MixerHeader.height)).contains(point.y) else { return nil }
            let hit: ClosedRange<CGFloat> = empty ? 0...1 : groupCenter
            let start = CGFloat(index) * Self.stripWidth
            let offset = scope.offset(forStationaryRow: index, target: previous?.target)
            let fraction = (point.x - start - offset) / Self.stripWidth
            let original = (point.x - start) / Self.stripWidth
            return hit.contains(fraction) ||
                (previous?.trackDrop?.parent == row.id.track && hit.contains(original))
                ? start + Self.stripWidth / 2 : nil
        }.first ?? -Self.stripWidth
        let result = order.resolveProjectDrop(in: rows, tracks: tracks, trackIndices: trackIndices,
                                              target: target, position: point.x, rowExtent: Self.stripWidth,
                                              desiredDepth: Int(max(0, point.y) / MixerHeader.gutterHeight),
                                              forward: drag.translation >= 0, groupCenter: groupCenter,
                                              insertsAtGroupStart: false, groupPosition: groupPosition) { depth, includeChild in
            !includeChild || (MixerHeader.inset(for: depth + 1)..<(gutter + MixerHeader.height)).contains(point.y)
        }
        var preview = drag
        preview.target = result.slot
        preview.trackDrop = result.drop
        return preview
    }

    private func returnBank(_ rows: [SoundDeskProject.Row], width: CGFloat, height: CGFloat,
                            fader: CGFloat, gutter: CGFloat, adjoiningBank: Bool) -> some View {
        let ids = rows.map(\.id.track)
        let layout = EffectStripDragLayout(widths: Array(repeating: Self.stripWidth, count: rows.count), gap: 0)
        let drag = returnDragOrder == ids && (returnDrag?.held == true || editPending) ? returnDrag : nil
        return ScrollView(.horizontal) {
            HStack(spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                    channel(row, bank: .returns, height: height, fader: fader, gutter: gutter,
                            endDivider: index == rows.count - 1 && !adjoiningBank)
                        .effectStripOffset(drag, index: index, layout: layout, animate: !reduceMotion)
                        .id(row.id)
                }
            }
            .scrollTargetLayout()
            .effectStripMonitor(enabled: editable, strips: ids, layout: layout,
                                        handle: CGRect(x: 0, y: gutter, width: Self.stripWidth, height: MixerHeader.height + 1),
                                        catalogDragActive: catalogDragging) { preview in
                if preview != nil { returnDragOrder = ids }
                returnDrag = preview
            } commit: { _, source, drop in
                guard let target = drop.target else { return }
                var order = ids
                let moved = order.remove(at: source)
                order.insert(moved, at: target)
                reorderReturns(order)
            }
            .background { OverlayScrollers(applyOverlayOnMount: true).accessibilityHidden(true) }
        }
        .scrollPosition($returnScroll)
        .defaultScrollAnchor(.topLeading)
        .frame(width: width, height: height)
        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { dropArea.banks[.returns] = $0 }
        .onChange(of: ids) { _, _ in returnDrag = nil }
        .onChange(of: editPending) { _, pending in
            if !pending && returnDrag?.held == false { returnDrag = nil }
        }
        .onDisappear { dropArea.banks[.returns] = nil; returnDrag = nil }
    }

    private func channel(_ row: SoundDeskProject.Row?, bank: MixerDropArea.Bank, height: CGFloat,
                         fader: CGFloat, gutter: CGFloat, endDivider: Bool, trimGutterDivider: Bool = false) -> some View {
        let target = row.map { MixerDropArea.Target.track($0.id) } ?? .master
        return channelStrip(row, height: height, fader: fader, gutter: gutter,
                            endDivider: endDivider, trimGutterDivider: trimGutterDivider)
            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) {
                dropArea.channels[target] = (bank, $0)
                if catalogDragging { updateDrop() }
            }
            .onDisappear { dropArea.channels[target] = nil }
    }

    private func channelStrip(_ row: SoundDeskProject.Row?, ancestors: [SoundDeskProject.RGB]? = nil,
                              height: CGFloat, fader: CGFloat,
                              gutter: CGFloat, endDivider: Bool, trimGutterDivider: Bool = false) -> some View {
        let colors = (ancestors ?? row?.ancestorColors ?? []).prefix(MixerHeader.maximumDepth)
        let inset = MixerHeader.inset(for: colors.count)
        return strip(row, colors.map { headerTint($0) }, fader, gutter)
            .frame(width: Self.stripWidth, height: height)
            .overlay(alignment: .leading) {
                Rectangle().fill(border).frame(width: 1)
                    .padding(.top, inset)
                    .allowsHitTesting(false)
            }
            .overlay(alignment: .trailing) {
                if endDivider {
                    Rectangle().fill(border).frame(width: 1)
                        .padding(.top, trimGutterDivider ? inset : 0)
                        .allowsHitTesting(false)
                }
            }
    }
}

private struct MixerGutters: View {
    let colors: [Color]
    let border: Color

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(colors.enumerated()), id: \.offset) { level, color in
                Rectangle().fill(color).frame(height: MixerHeader.gutterHeight)
                    .overlay(alignment: .top) {
                        if level > 0 {
                            Rectangle().fill(border).frame(height: 1).allowsHitTesting(false)
                        }
                    }
                    .accessibilityHidden(true)
            }
        }
    }
}

struct HierarchyGutterTransition: Transition {
    let axis: Axis

    func body(content: Content, phase: TransitionPhase) -> some View {
        let scale: CGFloat = phase.isIdentity ? 1 : 0
        content.scaleEffect(x: axis == .horizontal ? scale : 1,
                            y: axis == .vertical ? scale : 1,
                            anchor: axis == .horizontal ? .leading : .top)
    }
}

struct MixerStrip<Header: View, Input: View, Effects: View, Rack: View, Pan: View, Footer: View>: View {
    let name: String
    let destination: String?
    let ancestors: [Color]
    let headerTint: Color
    let panel: Color
    let selected: Bool
    let dropTarget: Bool
    let accent: Color
    let border: Color
    let rail: Color
    let faderHeight: CGFloat
    let gutter: CGFloat
    let editable: Bool
    let acceptsEdits: Bool
    let gain: Double
    let gainChanged: (Double) -> Void
    let gainGesture: (Bool) -> Void
    let levels: () -> SoundDeskPlayback.Levels
    let resetPeaks: () -> Void
    let select: () -> Void
    let sendSlots: Int
    let effectCount: Int
    let sendCount: Int
    @Environment(\.mixerStackLimits) private var stackLimits
    @ViewBuilder let header: () -> Header
    @ViewBuilder let input: () -> Input
    @ViewBuilder let effects: () -> Effects
    @ViewBuilder let rack: () -> Rack
    @ViewBuilder let pan: () -> Pan
    @ViewBuilder let footer: () -> Footer

    var body: some View {
        let gutterInset = MixerHeader.inset(for: ancestors.count)
        let headerPadding = max(0, gutter - gutterInset)
        let effectsLimit = stackLimits.map { $0.effects + 6 - max(0, gutterInset - gutter) }
        VStack(spacing: 0) {
            MixerGutters(colors: ancestors, border: border)
            header()
                .padding(.horizontal, 5)
                .frame(maxWidth: .infinity)
                .frame(height: MixerHeader.height)
                .padding(.top, headerPadding)
                .background(headerTint)
                .overlay(alignment: .top) {
                    if !ancestors.isEmpty {
                        Rectangle().fill(border).frame(height: 1).allowsHitTesting(false)
                    }
                }
            input()
                .frame(maxWidth: .infinity)
                .frame(height: MixerStripMetrics.routingHeight)
                .background(SoundDeskControlStyle.surface, in: .rect(cornerRadius: 5))
                .padding(.horizontal, 8)
                .padding(.top, MixerStripMetrics.routingGap)
            if let destination {
                Label(destination, systemImage: "arrow.right")
                    .labelStyle(.titleAndIcon)
                    .font(.system(size: 11, weight: .medium))
                    .lineLimit(1)
                    .frame(maxWidth: .infinity)
                    .frame(height: MixerStripMetrics.routingHeight)
                    .background(.quaternary, in: .rect(cornerRadius: 5))
                    .overlay { RoundedRectangle(cornerRadius: 5).strokeBorder(border, lineWidth: 1) }
                    .padding(.horizontal, 8)
                    .padding(.top, MixerStripMetrics.routingGap)
                    .help("Output to \(destination)")
                    .accessibilityLabel("Output to \(destination)")
            } else {
                Color.clear.frame(height: MixerStripMetrics.inputRowHeight).accessibilityHidden(true)
            }
            Rectangle().fill(border).frame(height: 1).padding(.top, MixerStripMetrics.sectionPadding)
            MixerStackViewport(natural: MixerStripMetrics.effectsHeight(effectCount), limit: effectsLimit) {
                effects().padding(.horizontal, 8)
            }
            .padding(.top, MixerStripMetrics.sectionPadding)
            Spacer(minLength: effectsLimit == nil ? 6 : 0)
            Rectangle().fill(border).frame(height: 1)
            ZStack(alignment: .bottom) {
                Color.clear.allowsHitTesting(false)
                let padding = 2 * MixerStripMetrics.sectionPadding
                MixerStackViewport(natural: MixerStripMetrics.sendRackHeight(sendCount) - padding,
                                   limit: stackLimits.map { $0.sends - padding }) {
                    rack().padding(.horizontal, 7)
                }
                .padding(.vertical, MixerStripMetrics.sectionPadding)
            }
            .frame(height: stackLimits?.sends ?? MixerStripMetrics.sendRackHeight(sendSlots))
            Rectangle().fill(border).frame(height: 1)
            Color.clear.frame(height: MixerStripMetrics.panHeight).overlay { pan() }
            HStack(alignment: .bottom, spacing: 6) {
                VStack(spacing: MixerStripMetrics.readoutGap) {
                    MixerNumber(label: "Gain for \(name)", value: gain,
                                        style: destination == nil ? .master : .gain, commit: gainChanged)
                        .frame(width: 43)
                        .disabled(!editable)
                        .allowsHitTesting(acceptsEdits)
                    HStack(spacing: 0) {
                        MixerScale(gain: true)
                            .frame(width: 25)
                        MixerFader(name: name, gain: gain, enabled: editable, accent: accent,
                                           change: gainChanged, gesture: gainGesture)
                            .frame(width: 20)
                            .allowsHitTesting(acceptsEdits)
                    }
                    .frame(height: faderHeight)
                }
                SoundDeskLiveView {
                    MixerMeter(name: name, levels: levels(), height: faderHeight, rail: rail, reset: resetPeaks)
                }
            }
            .padding(.horizontal, 6)
            Color.clear.frame(height: MixerStripMetrics.footerHeight).overlay { footer() }
        }
        .frame(maxHeight: .infinity)
        .background {
            Rectangle()
                .fill(dropTarget ? panel.mix(with: accent, by: 0.24)
                      : selected ? panel.mix(with: accent, by: 0.12) : panel)
                .contentShape(Rectangle())
                .onTapGesture(perform: select)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(name) channel strip")
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

struct MixerMeter: View {
    let name: String
    let levels: SoundDeskPlayback.Levels
    let height: CGFloat
    let rail: Color
    let reset: () -> Void

    var body: some View {
        let peak = max(levels.heldLeft, levels.heldRight)
        Button(action: reset) {
            VStack(spacing: MixerStripMetrics.readoutGap) {
                Text(peak > 0 ? (20 * log10(peak)).formatted(.number.precision(.fractionLength(1))) : "−∞")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(levels.clipped ? Color.red : .secondary)
                    .frame(width: 46, height: MixerStripMetrics.readoutHeight)
                    .background(.quaternary, in: .rect(cornerRadius: 5))
                HStack(spacing: 3) {
                    MixerScale(gain: false).frame(width: 23)
                    StereoMeterBars(levels: levels, height: height, rail: rail, width: 7, spacing: 3)
                }
                .frame(height: height)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("Reset held peaks and clipping")
        .accessibilityLabel("Stereo meter for \(name)")
        .accessibilityValue(peak > 0 ? (20 * log10(peak)).formatted(.number.precision(.fractionLength(1))) + " dBFS" : "Silence")
    }
}

struct TrackHeaderMeter: View {
    static let width: CGFloat = 20

    let name: String
    let levels: SoundDeskPlayback.Levels
    let height: CGFloat
    let rail: Color
    let reset: () -> Void

    var body: some View {
        let left = "Left \(decibels(levels.left)), peak \(decibels(levels.heldLeft))"
        let right = "Right \(decibels(levels.right)), peak \(decibels(levels.heldRight))"
        let description = "\(left)\n\(right)" + (levels.clipped ? "\nClipping" : "")
        Button(action: reset) {
            StereoMeterBars(levels: levels, height: height, rail: rail)
                .frame(width: Self.width)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help("\(description)\nClick to reset peaks and clipping")
        .accessibilityLabel("Stereo level meter for \(name)")
        .accessibilityValue(description)
        .accessibilityHint("Resets held peaks and clipping")
    }

    private func decibels(_ amplitude: Float) -> String {
        guard amplitude > 0 else { return "−∞ dBFS" }
        let value = 20 * log10(amplitude)
        return value.formatted(.number.precision(.fractionLength(1)).sign(strategy: .always(includingZero: false)))
            + " dBFS"
    }
}

struct StereoMeterBars: View {
    let levels: SoundDeskPlayback.Levels
    let height: CGFloat
    let rail: Color
    var width: CGFloat = 8
    var spacing: CGFloat = 4

    static func position(db: Double) -> Double { min(1, max(0, 1 + db / 60)) }

    private func fraction(_ amplitude: Float) -> CGFloat {
        amplitude > 0 ? Self.position(db: Double(20 * log10(amplitude))) : 0
    }

    var body: some View {
        Canvas { context, _ in
            drawBar(in: context, x: 0, amplitude: levels.left, peak: levels.heldLeft)
            drawBar(in: context, x: width + spacing, amplitude: levels.right, peak: levels.heldRight)
        }
        .frame(width: width * 2 + spacing, height: height)
    }

    private func drawBar(in context: GraphicsContext, x: CGFloat, amplitude: Float, peak: Float) {
        let bounds = CGRect(x: x, y: 0, width: width, height: height)
        let outline = Path(roundedRect: bounds, cornerRadius: 2)
        var bar = context
        bar.clip(to: outline)
        bar.fill(Path(bounds), with: .color(rail))
        let fill = height * fraction(amplitude)
        bar.fill(Path(CGRect(x: x, y: height - fill, width: width, height: fill)),
                 with: .color(levels.clipped ? .red : .green))
        if levels.clipped {
            bar.fill(Path(CGRect(x: x, y: 0, width: width, height: 3)), with: .color(.red))
        }
        if peak > 0 {
            let y = min(height - 1, max(0, height * (1 - fraction(peak)) - 0.5))
            bar.fill(Path(CGRect(x: x, y: y, width: width, height: 1)), with: .color(.secondary))
        }
    }
}

private struct MixerScale: View {
    let gain: Bool

    var body: some View {
        Canvas { context, size in
            let marks: [Double] = gain
                ? MixerGain.scaleValues
                : [0, -3, -6, -9, -12, -15, -18, -21, -24, -30, -35, -40, -45, -50, -60]
            let inset = gain ? 7.0 : 4.0
            var last = -16.0
            for db in marks {
                let position = gain ? MixerGain.position(db) : StereoMeterBars.position(db: db)
                let y = inset + (size.height - inset * 2) * (1 - position)
                let tick = Path {
                    $0.move(to: CGPoint(x: size.width - 5, y: y))
                    $0.addLine(to: CGPoint(x: size.width - 1, y: y))
                }
                context.stroke(tick, with: .color(.secondary.opacity(0.65)), lineWidth: db == 0 ? 1.5 : 1)
                if y - last >= 13 || position == 0 {
                    let label = db == -1000 ? "−∞" : db > 0 ? "+\(Int(db))" : "\(Int(db))"
                    let text = Text(label).font(.system(size: 8, design: .monospaced)).foregroundStyle(.secondary)
                    context.draw(text, at: CGPoint(x: size.width - 7, y: y), anchor: .trailing)
                    last = y
                }
            }
        }
        .accessibilityHidden(true)
    }
}

struct MixerNumber: View {
    enum Style { case pan, gain, master }

    let label: String
    let value: Double
    let style: Style
    let commit: (Double) -> Void
    @FocusState private var focused: Bool
    @State private var draft: String?

    var body: some View {
        TextField(label, text: Binding(get: { draft ?? formatted }, set: { draft = $0 }))
#if os(iOS)
            .textFieldStyle(.plain)
            .padding(.horizontal, 4)
            .frame(height: MixerStripMetrics.readoutHeight)
            .background(SoundDeskControlStyle.surface, in: .rect(cornerRadius: 4))
#else
            .textFieldStyle(.roundedBorder)
#endif
            .controlSize(.small)
            .font(.system(size: 11, design: .monospaced))
            .multilineTextAlignment(.center)
            .focused($focused)
            .focusedValue(\.soundDeskTextEditing, true)
            .help(label)
            .stripDragControl()
            .onSubmit { focused = false }
            .onChange(of: focused) { _, editing in
                guard !editing, let input = draft else { return }
                draft = nil
                if input != formatted, let adjusted = parse(input), value != adjusted {
                    commit(adjusted)
                }
            }
            .onExitCommand {
                draft = nil
                focused = false
            }
    }

    private var formatted: String {
        if style != .pan && value <= -1000 { return "−∞" }
        if style != .pan && value < -999.9 { return value.formatted(.number.precision(.fractionLength(5))) }
        return value.formatted(.number.precision(.fractionLength(style == .pan ? 2 : 1)))
    }

    private func parse(_ text: String) -> Double? {
        let input = text.trimmingCharacters(in: .whitespacesAndNewlines).replacingOccurrences(of: "−", with: "-")
        if style != .pan && ["-∞", "-inf", "-infinity"].contains(input.lowercased()) { return -1000 }
        guard let number = (try? Double(input, format: .number)) ?? Double(input), number.isFinite else { return nil }
        switch style {
        case .pan: return min(1, max(-1, number))
        case .master: return MixerGain.finite(min(12, max(-1000, number)))
        case .gain:
            let value = Float(number)
            guard value.isFinite, powf(10, value / 20).isFinite else { return nil }
            return MixerGain.finite(number)
        }
    }
}

private struct MixerAddMenu<Items: View>: View {
    let title: String
    @ViewBuilder let items: () -> Items

    var body: some View {
        Menu(content: items) {
            Label(title, systemImage: "plus")
                .frame(maxWidth: .infinity)
                .frame(height: 20)
                .contentShape(Rectangle())
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .frame(maxWidth: .infinity)
        .frame(height: 20)
        .background(SoundDeskControlStyle.surface, in: .rect(cornerRadius: 5))
        .overlay(alignment: .trailing) {
            Image(systemName: "chevron.down")
                .font(.system(size: 8, weight: .semibold))
                .padding(.trailing, 8)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
        .environment(\.appearsActive, true)
        .tint(.primary)
        .help("Add \(title)")
        .accessibilityLabel("Add \(title)")
    }
}

private struct MixerPowerRow<Controls: View>: View {
    let label: String
    let enabled: Bool?
    let accent: Color
    let toggle: () -> Void
    @ViewBuilder let controls: () -> Controls

    var body: some View {
        HStack(spacing: 0) {
            Toggle(isOn: Binding(get: { enabled == true }, set: { _ in toggle() })) {
                Image(systemName: "power")
                    .frame(width: 21, height: MixerStripMetrics.compactRowHeight)
                    .contentShape(Rectangle())
                    .background(enabled == true ? accent.opacity(0.21) : .clear)
            }
            .toggleStyle(.button)
            .buttonStyle(.plain)
            .disabled(enabled == nil)
            .help(enabled == true ? "Bypass \(label)" : "Enable \(label)")
            .accessibilityLabel(label)
            .stripDragControl()

            Rectangle().fill(.secondary.opacity(0.35))
                .frame(width: 1, height: 12)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            controls()
        }
        .frame(height: MixerStripMetrics.compactRowHeight)
        .background(.quaternary)
        .clipShape(.rect(cornerRadius: 5))
    }
}

struct MixerEffectsStack: View {
    let effects: [SoundDeskProject.Effect]
    let catalog: [CatalogLibrary.Folder]
    let accent: Color
    let editable: Bool
    let power: (UUID, Bool) -> Void
    let focus: (UUID) -> Void
    let add: (String) -> Void
    let replace: (UUID, String) -> Void
    let reorder: (UUID, UUID?) -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var drag: EffectStripDragPreview?
    @State private var width: CGFloat = 0

    var body: some View {
        let ids = effects.map(\.id)
        let layout = EffectStripDragLayout(widths: Array(repeating: MixerStripMetrics.compactRowHeight, count: ids.count),
                                             gap: MixerStripMetrics.compactRowGap)
        VStack(spacing: MixerStripMetrics.compactRowGap) {
            if !effects.isEmpty {
                effectRows(ids: ids, layout: layout)
            }
            MixerAddMenu(title: "Effect") {
                EffectCatalogMenu(folders: catalog, choose: add)
            }
            .frame(height: MixerStripMetrics.compactRowHeight)
        }
        .environment(\.appearsActive, true)
        .controlSize(.small)
        .font(.system(size: 10))
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Effects Stack")
    }

    private func effectRows(ids: [UUID], layout: EffectStripDragLayout) -> some View {
        let canDrag = editable && ids.count > 1
        return VStack(spacing: MixerStripMetrics.compactRowGap) {
            ForEach(Array(effects.enumerated()), id: \.element.id) { index, effect in
                let name = effect.unit.displayName(in: catalog)
                let known = effect.unit.state["plugin"]?.object?["name"]?.choice != nil
                    || catalog.contains { $0.entries.contains { $0.id == effect.unit.typeId } }
                let enabled = known ? effect.unit.state["enabled"]?.flag : nil
                MixerPowerRow(label: name, enabled: enabled, accent: accent, toggle: {
                    if let enabled { power(effect.id, !enabled) }
                }) {
                    Button { focus(effect.id) } label: {
                        Text(name).lineLimit(1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.leading, 4)
                            .frame(height: MixerStripMetrics.compactRowHeight)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help("Click to focus \(name). Drag to reorder.")
                    .accessibilityLabel("Focus \(name)")
                    Menu {
                        EffectCatalogMenu(folders: catalog) { replace(effect.id, $0) }
                    } label: {
                        Image(systemName: "chevron.up.chevron.down")
                            .font(.system(size: 9, weight: .medium))
                            .frame(width: 19, height: MixerStripMetrics.compactRowHeight)
                            .contentShape(Rectangle())
                    }
                    .menuStyle(.borderlessButton)
                    .menuIndicator(.hidden)
                    .tint(.primary)
                    .fixedSize()
                    .help("Replace \(name)")
                    .accessibilityLabel("Replace \(name)")
                    .stripDragControl()
                }
                .effectStripOffset(drag, index: index, layout: layout, axis: .vertical, animate: !reduceMotion)
            }
        }
        .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { width = $0 }
        .effectStripMonitor(enabled: canDrag, strips: ids, layout: layout, axis: .vertical,
                            resolveDrop: { point, draft in
            guard (0..<width).contains(point.x), (0..<layout.insertionOffset(at: ids.count)).contains(point.y) else {
                var outside = draft
                outside.target = nil
                return outside
            }
            return draft
        }, click: canDrag ? { id, _, _ in focus(id) } : nil) { preview in
            drag = preview?.held == true ? preview : nil
        } commit: { id, source, draft in
            guard let target = draft.target, source != target else { return }
            let boundary = target > source ? target + 1 : target
            reorder(id, ids.indices.contains(boundary) ? ids[boundary] : nil)
        }
        .onChange(of: ids) { _, _ in drag = nil }
        .onChange(of: canDrag) { _, enabled in
            if !enabled { drag = nil }
        }
    }
}

struct MixerSendRack: View {
    let sends: [SoundDeskProject.Send]
    let returns: [SoundDeskProject.Track]
    let accent: Color
    let rail: Color
    let edit: (MixerSendEdit) -> Void

    var body: some View {
        VStack(spacing: 5) {
            ForEach(sends) { send in
                let name = returns.first { $0.id == send.returnId }?.name ?? "Return"
                HStack(spacing: 4) {
                    sendRoutingControls(send, name: name)
                    SendGain(send: send, name: name, accent: accent, rail: rail) {
                        edit(.init(operation: .update, id: send.id, gainDb: $0))
                    }
                    .disabled(!send.enabled)
                    .allowsHitTesting(send.enabled)
                }
                .frame(height: 25)
            }
            MixerAddMenu(title: "Send") {
                ForEach(returns) { route in
                    Button(route.name) { edit(.init(operation: .add, returnId: route.id)) }
                        .disabled(sends.contains { $0.returnId == route.id })
                }
                if !returns.isEmpty { Divider() }
                Button("New Return") { edit(.init(operation: .add)) }
            }
            .padding(.horizontal, 1)
        }
        .controlSize(.small)
        .font(.system(size: 10))
    }

    private func sendRoutingControls(_ send: SoundDeskProject.Send, name: String) -> some View {
        MixerPowerRow(label: "Send to \(name)", enabled: send.enabled, accent: accent, toggle: {
            edit(.init(operation: .update, id: send.id, enabled: !send.enabled))
        }) {
            Menu {
                ForEach(returns) { route in
                    Button {
                        edit(.init(operation: .update, id: send.id, returnId: route.id))
                    } label: {
                        if route.id == send.returnId { Label(route.name, systemImage: "checkmark") }
                        else { Text(route.name) }
                    }
                    .disabled(sends.contains { $0.id != send.id && $0.returnId == route.id })
                }
                Divider()
                Picker("Send Tap", selection: Binding(get: { send.tap }, set: {
                    edit(.init(operation: .update, id: send.id, tap: $0))
                })) {
                    ForEach(SoundDeskProject.Send.Tap.allCases, id: \.self) { tap in
                        Text(tap.title).tag(tap)
                    }
                }
                Button("Remove Send", role: .destructive) { edit(.init(operation: .remove, id: send.id)) }
            } label: {
                Text(name).lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
            }
            .menuStyle(.borderlessButton)
            .tint(.primary)
            .frame(maxWidth: .infinity)
            .padding(.horizontal, 3)
            .help("Route send to \(name)")
            .accessibilityLabel("Send destination \(name)")
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Send routing to \(name)")
    }

    private struct SendGain: View {
        let send: SoundDeskProject.Send
        let name: String
        let accent: Color
        let rail: Color
        let change: (Double) -> Void
        @State private var draft: Double?

        var body: some View {
            TrackKnob(kind: .gain, trackName: "send to \(name)", accent: accent, railColor: rail,
                              value: Binding(get: { draft ?? send.gainDb }, set: { draft = $0 }), onCommit: change)
                .onChange(of: send.gainDb) { _, _ in draft = nil }
        }
    }
}

enum MixerGain {
    static let scaleValues: [Double] = [12, 6, 3, 0, -3, -6, -10, -15, -20, -30, -40, -1000]
    static let indicators = scaleValues.map(position)
    static let unity = position(0)

    private static let marks: [(db: Double, position: Double)] = [
        (-60, 0.08), (-40, 0.16), (-30, 0.28), (-20, 0.40), (-15, 0.48),
        (-10, 0.56), (-6, 0.64), (-3, 0.72), (0, 0.8), (12, 1)
    ]

    static func finite(_ db: Double) -> Double {
        db > -1000 ? max(Double(Float(-1000).nextUp), db) : db
    }

    static func position(_ db: Double) -> Double {
        if db <= -1000 { return 0 }
        if db < -60 { return 0.08 * pow(10, (db + 60) / 20) }
        for (lo, hi) in zip(marks, marks.dropFirst()) where db <= hi.db {
            return lo.position + (hi.position - lo.position) * (db - lo.db) / (hi.db - lo.db)
        }
        return 1
    }

    static func value(_ position: Double) -> Double {
        if position <= 0 { return -1000 }
        if position < 0.08 { return max(Double(Float(-1000).nextUp), -60 + 20 * log10(position / 0.08)) }
        for (lo, hi) in zip(marks, marks.dropFirst()) where position <= hi.position {
            return lo.db + (hi.db - lo.db) * (position - lo.position) / (hi.position - lo.position)
        }
        return 12
    }
}

#if os(macOS)
private struct MixerFader: NSViewRepresentable {
    let name: String
    let gain: Double
    let enabled: Bool
    let accent: Color
    let change: (Double) -> Void
    let gesture: (Bool) -> Void

    func makeNSView(context: Context) -> Fader {
        let slider = Fader()
        slider.isVertical = true
        slider.controlSize = .small
        slider.isContinuous = true
        slider.minValue = 0
        slider.maxValue = 1
        slider.target = slider
        slider.action = #selector(Fader.changed)
        return slider
    }

    func updateNSView(_ slider: Fader, context: Context) {
        if !slider.tracking { slider.displayPosition(MixerGain.position(gain)) }
        slider.change = change
        slider.gesture = gesture
        if slider.isEnabled != enabled { slider.isEnabled = enabled }
        let tint = NSColor(accent)
        if slider.trackFillColor != tint { slider.trackFillColor = tint }
        let label = "Gain fader for \(name)"
        if slider.accessibilityLabel() != label { slider.setAccessibilityLabel(label) }
        let toolTip = TrackKnob.Kind.gain.description(of: gain)
        if slider.toolTip != toolTip { slider.toolTip = toolTip }
    }

    final class Fader: NSSlider {
        var change: ((Double) -> Void)?
        var gesture: ((Bool) -> Void)?
        private(set) var tracking = false
        private var displayedPosition = 0.0

        func displayPosition(_ position: Double) {
            if doubleValue != position { doubleValue = position }
            displayedPosition = position
        }

        @objc func changed() { setPosition(doubleValue) }

        override func mouseDown(with event: NSEvent) {
            guard isEnabled, let window else { return }
            if event.clickCount == 2 {
                setPosition(MixerGain.unity)
                return
            }
            window.makeFirstResponder(self)
            let point = convert(event.locationInWindow, from: nil)
            var previous = point.y
            let initial = doubleValue
            var rawPosition = initial
            let knob = (cell as? NSSliderCell)?.knobRect(flipped: isFlipped) ?? .zero
            let inset = max(5, knob.height / 2)
            let travel = max(1, bounds.height - 2 * inset)
            let direction: Double = isFlipped ? -1 : 1
            func move(to position: Double, sensitivity: Double = 1) {
                rawPosition = min(1, max(0, position))
                setPosition(ControlDetents.snappedPosition(rawPosition, to: MixerGain.unity,
                                                                  travel: travel / sensitivity))
            }
            tracking = true
            gesture?(true)
            defer {
                tracking = false
                gesture?(false)
            }
            if !knob.contains(point) && !event.modifierFlags.contains(.shift) {
                let relative = (point.y - bounds.minY - inset) / travel
                move(to: isFlipped ? 1 - relative : relative)
            }
            while window.isKeyWindow {
                guard let next = window.nextEvent(matching: [.leftMouseDragged, .leftMouseUp, .keyDown],
                                                   until: Date(timeIntervalSinceNow: 0.15), inMode: .eventTracking,
                                                   dequeue: true) else {
                    if NSEvent.pressedMouseButtons & 1 == 0 { break }
                    continue
                }
                if next.type == .keyDown {
                    if next.keyCode == 53 {
                        setPosition(initial, feedback: false)
                        break
                    }
                    continue
                }
                let y = convert(next.locationInWindow, from: nil).y
                let fine = next.modifierFlags.contains(.shift) ? 0.1 : 1.0
                move(to: rawPosition + direction * (y - previous) * fine / travel, sensitivity: fine)
                previous = y
                if next.type == .leftMouseUp { break }
            }
        }

        private func setPosition(_ position: Double, feedback: Bool = true) {
            guard displayedPosition != position else { return }
            if feedback, ControlDetents.reachesIndicator(from: displayedPosition, to: position,
                                                                 at: MixerGain.indicators) {
                TimelineSnapFeedback<Double>.pulse()
            }
            displayPosition(position)
            change?(MixerGain.value(position))
        }
    }
}
#else
private struct MixerFader: View {
    let name: String
    let gain: Double
    let enabled: Bool
    let accent: Color
    let change: (Double) -> Void
    let gesture: (Bool) -> Void
    var body: some View {
        GeometryReader { area in
            Slider(value: Binding(get: { MixerGain.position(gain) },
                                  set: { change(MixerGain.value($0)) }), onEditingChanged: gesture)
                .tint(accent).frame(width: area.size.height)
                .rotationEffect(.degrees(-90))
                .position(x: area.size.width / 2, y: area.size.height / 2)
                .disabled(!enabled).accessibilityLabel(name)
        }
    }
}
#endif
