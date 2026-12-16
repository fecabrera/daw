import AppKit
import SwiftUI

enum TimelineInstrumentPage: Hashable {
    case all, layer(UUID), lfos, envelopes

    var layer: UUID? {
        if case .layer(let id) = self { return id }
        return nil
    }

    func owner(in instrument: TimelineProject.Instrument) -> UUID? {
        switch self {
        case .all: instrument.output?.id
        case .layer(let id): id
        case .lfos: instrument.lfoLane?.id
        case .envelopes: instrument.envelopeLane?.id
        }
    }

    func accepts(_ entry: String, midi: Bool) -> Bool {
        switch self {
        case .all: entry == "daw.macro"
        case .lfos: entry == "daw.lfo"
        case .envelopes: entry == "daw.envelope"
        case .layer:
            entry != "daw.lfo" && entry != "daw.envelope" && (midi || entry != "daw.amplitude-envelope")
        }
    }
}

private struct TimelineLayerStripDropArea: Equatable {
    let frame: CGRect
    let visible: CGRect

    init(_ geometry: GeometryProxy) {
        frame = geometry.frame(in: .global)
        var bounds = CGRect(origin: .zero, size: frame.size)
        for axis in [Axis.horizontal, .vertical] {
            if let viewport = geometry.bounds(of: .scrollView(axis: axis)) { bounds = bounds.intersection(viewport) }
        }
        visible = bounds
    }
}

@MainActor
private final class TimelineLayerDropGeometry {
    var tabs = CGRect.null
    var addTab = CGRect.null
    var strips: TimelineLayerStripDropArea?
}

private enum TimelineLayerBank { case tabs, strips }

@MainActor @Observable
private final class TimelineLayerOrderPreview {
    struct Placement {
        let bank: TimelineLayerBank
        let order: [UUID]
        let scope: TimelineEffectStripDragScope
        let target: Int
    }

    private(set) var placement: Placement?

    func update(from bank: TimelineLayerBank, order: [UUID], drag: TimelineEffectStripDragPreview?) {
        guard let scope = drag?.scope, let target = drag?.target else { clear(from: bank); return }
        if placement?.bank == bank, placement?.order == order, placement?.target == target { return }
        placement = Placement(bank: bank, order: order, scope: scope, target: target)
    }

    func clear(from bank: TimelineLayerBank) {
        if placement?.bank == bank { placement = nil }
    }

    func clear() { placement = nil }
}

private struct TimelineLayerReorderBank<Content: View>: View {
    let bank: TimelineLayerBank
    let ids: [UUID]
    let width: CGFloat
    let gap: CGFloat
    let acceptsEdits: Bool
    let editPending: Bool
    let sharedPreview: TimelineLayerOrderPreview?
    @Binding var selection: Set<UUID>
    var resolveDrop: ((CGPoint, TimelineEffectStripDragPreview) -> TimelineEffectStripDragPreview)?
    var click: ((UUID, NSEvent.ModifierFlags, Int) -> Void)?
    let commit: (TimelineInstrumentEdit) -> Bool
    @ViewBuilder let content: (TimelineEffectStripDragPreview?, Bool) -> Content

    @State private var drag: TimelineEffectStripDragPreview?
    @State private var dragOrder: [UUID] = []
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let orderMatches = dragOrder == ids
        let local = orderMatches && (drag?.held == true || editPending) ? drag : nil
        let placement = sharedPreview?.placement
        let mirrored = placement?.bank == bank ? nil : placement
        let preview = local ?? mirrored.flatMap { placement in
            placement.order == ids ? placement.scope.snappedPreview(at: placement.target, stripWidth: width, gap: gap) : nil
        }
        let animate = !reduceMotion && (drag == nil || orderMatches) && (mirrored == nil || mirrored?.order == ids)
        let layout = TimelineEffectStripDragLayout(widths: Array(repeating: width, count: ids.count), gap: gap)
        content(preview, animate)
            .timelineEffectStripMonitor(enabled: acceptsEdits, strips: ids, layout: layout, scopeAtPress: { index, _ in
                .init(pressed: index, ids: ids, selection: selection, stripWidth: width, gap: gap)
            }, resolveDrop: resolveDrop, allowsCopy: true, allowsCrossAxisDrag: resolveDrop != nil, click: click) { next in
                if let next, let scope = next.scope, drag?.held != true {
                    dragOrder = ids
                    let moving = Set(scope.movingRows.map { ids[$0] })
                    if selection != moving { selection = moving }
                }
                drag = next
                sharedPreview?.update(from: bank, order: ids, drag: next)
            } commit: { _, _, drop in
                guard acceptsEdits, let scope = drop.scope, let target = drop.target else { clearDrag(); return }
                let before = scope.remainingRows.indices.contains(target) ? ids[scope.remainingRows[target]] : nil
                let move = TimelineInstrumentEdit(operation: .placeLayers, layers: scope.movingRows.map { ids[$0] },
                                                  before: before, duplicate: drop.copying)
                if !commit(move) || drop.copying { clearDrag() }
            }
            .onChange(of: ids) { _, _ in clearDrag() }
            .onChange(of: acceptsEdits) { _, active in
                if active || drag?.held == true { clearDrag() }
            }
    }

    private func clearDrag() {
        drag = nil
        sharedPreview?.clear(from: bank)
    }
}

@MainActor
final class TimelineInstrumentEffectTabs {
    var viewport = CGRect.zero
    var frames: [UUID: CGRect] = [:]
    var modulationTabs: [TimelineInstrumentPage: CGRect] = [:]
    var layerStrips: [UUID: CGRect] = [:]
    var componentLanes: [UUID: CGRect] = [:]

    func layer(at point: CGPoint, among layers: [UUID]) -> UUID? {
        if viewport.contains(point), let tab = layers.first(where: { frames[$0]?.contains(point) == true }) { return tab }
        return layers.first { layerStrips[$0]?.contains(point) == true }
    }
}

private enum TimelineSamplerLayout {
    static let previewWidth: CGFloat = 270
    static let previewHeight: CGFloat = 168
    static let controlHeight: CGFloat = 22
    static let padding: CGFloat = 6
    static let gap: CGFloat = 4
}

struct TimelineInstrumentView<LayerEffects: View>: View {
    typealias Instrument = TimelineProject.Instrument
    typealias StateValues = [String: TimelineEffectValue]
    typealias Shell = TimelineEffectsLane.Shell

    let instrument: Instrument?
    let assets: [TimelineProject.Asset]
    var waveforms: [UUID: TimelineProject.Waveform] = [:]
    var sampleRate: UInt32 = 48_000
    var tempo: Double = 120
    let components: [TimelineCatalogLibrary.Folder]
    let midi: Bool
    @Binding var page: TimelineInstrumentPage
    let background: Color
    let stripBackground: Color
    let border: Color
    let accent: Color
    let railColor: Color
    let editable: Bool
    let editPending: Bool
    let modulationRevision: UInt64
    let sidechainPlayback: TimelinePlayback
    let levels: (UUID) -> TimelinePlayback.Levels
    var plotPosition: (UUID) -> TimelinePlayback.InstrumentPlotPosition? = { _ in nil }
    var modulationIndicator: (String) -> TimelineModulationIndicator? = { _ in nil }
    var hostedIndicator: (String, String) -> TimelineModulationIndicator? = { _, _ in nil }
    var grainPositions: (String) -> TimelineInstrumentDisplay.Grains? = { _ in nil }
    let resetMeter: (UUID) -> Void
    let knobSession: TimelineEffectKnobSession
    let preview: (TimelineInstrumentEdit?) -> Void
    let commit: (TimelineInstrumentEdit) -> Bool
    let addComponent: (String, UUID) -> Void
    var loadModulation: (TimelineInstrumentEdit.Component, UUID) async -> TimelineModulation? = { _, _ in nil }
    var audioDrop: (UUID, URL, Bool) -> Void = { _, _, _ in }
    var audioDropEnabled = false
    var sampleClipTarget: UUID?
    var reportSampleDropFrame: (UUID, CGRect) -> Void = { _, _ in }
    var canTransferComponents: (TimelineInstrumentEdit.ComponentDrop) -> Bool = { _ in false }
    var effectDropTabs: TimelineInstrumentEffectTabs?
    var effectDropLayer: UUID?
    @ViewBuilder let layerEffects: (Instrument.Layer) -> LayerEffects

    @State private var selectedLayers: Set<UUID> = []
    @State private var selectedUnit: String?
    @State private var layerDropGeometry = TimelineLayerDropGeometry()
    @State private var layerOrderPreview = TimelineLayerOrderPreview()
    @State private var componentDrag = TimelineComponentDragState()
    @State private var componentTransfer: ComponentTransfer?
    @State private var layerCopyBase: Set<UUID>?
    @State private var parameterDraft: TimelineInstrumentEdit?
    @State private var renamedMacro: UUID?

    private var layers: [Instrument.Layer] { instrument?.layers ?? [] }
    private var acceptsEdits: Bool { editable && !editPending }
    private static var tabHeight: CGFloat { 24 }

    private struct ComponentTransfer {
        let owner: UUID
        let page: TimelineInstrumentPage
        let previous: StateValues
        let units: [TimelineInstrumentEdit.Component]
    }

    var body: some View {
        VStack(spacing: 0) {
            tabs
            Rectangle().fill(border).frame(height: 1)
            if let instrument {
                ScrollView(.vertical) {
                    VStack(spacing: 8) {
                        switch page {
                        case .all:
                            overview(instrument)
                        case .layer(let id):
                            if let layer = layers.first(where: { $0.id == id }) {
                                componentLane("Layer", subtitle: layer.name, icon: "square.stack.3d.up", page: page, owner: id) {
                                    componentBank(layer.id, values: layer.state, layer: layer)
                                }
                                .modifier(TimelineSampleFileDrop(enabled: audioDropEnabled, tint: accent) { audioDrop(id, $0, true) })
                                layerEffects(layer)
                            }
                        case .lfos:
                            if let bus = instrument.lfoLane, let owner = bus.id {
                                componentLane("LFOs", icon: "waveform.path", page: page, owner: owner) {
                                    componentBank(owner, values: bus.state)
                                }
                            }
                        case .envelopes:
                            if let bus = instrument.envelopeLane, let owner = bus.id {
                                componentLane("Envelopes", icon: "point.topleft.down.to.point.bottomright.curvepath", page: page, owner: owner) {
                                    componentBank(owner, values: bus.state)
                                }
                            }
                        }
                    }
                    .padding(8)
                }
                .background { TimelineOverlayScrollers().accessibilityHidden(true) }
            } else {
                Text("Select a MIDI track or beat subtrack")
                    .foregroundStyle(.secondary)
                    .font(.callout)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .background(background)
        .onChange(of: editPending) { _, pending in
            if !pending {
                parameterDraft = nil
                if let transfer = componentTransfer {
                    componentTransfer = nil
                    if let values = componentValues(transfer.owner), values != transfer.previous {
                        let previous = Set(visibleComponents(transfer.previous))
                        let placed = visibleComponents(values).filter { transfer.units.contains($0) || !previous.contains($0) }
                        page = transfer.page
                        componentDrag.select(placed, owner: transfer.owner)
                    }
                }
                if let base = layerCopyBase {
                    let copies = Set(layers.map(\.id)).subtracting(base)
                    if !copies.isEmpty { selectedLayers = copies }
                    layerCopyBase = nil
                }
            }
        }
        .onChange(of: page) { _, next in
            parameterDraft = nil
            renamedMacro = nil
            if next != .all { layerOrderPreview.clear() }
        }
        .onChange(of: layers.map(\.id), initial: true) { _, ids in
            selectedLayers.formIntersection(ids)
            if let id = page.layer, !ids.contains(id) { page = .all }
        }
        .onChange(of: page) { _, _ in selectedUnit = nil }
    }

    private var tabs: some View {
        HStack(spacing: 4) {
            tabGroup("Layer Pages") {
                ViewThatFits(in: .horizontal) {
                    layerTabs.fixedSize(horizontal: true, vertical: false)
                    ScrollView(.horizontal) {
                        layerTabs
                    }
                    .scrollIndicators(.hidden)
                }
                .frame(height: Self.tabHeight)
                .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { effectDropTabs?.viewport = $0 }
                if instrument != nil {
                    tabDivider
                    Button {
                        submit(.init(operation: .addLayer))
                    } label: {
                        Image(systemName: "plus")
                            .font(.system(size: TimelineControlStyle.segmentLabelSize, weight: .medium))
                            .frame(width: 30, height: Self.tabHeight)
                    }
                    .buttonStyle(TimelineControlStyle(cornerRadius: 0, drawsSurface: false))
                    .disabled(!acceptsEdits)
                    .accessibilityLabel("Add Layer")
                    .help("Add Layer")
                    .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { layerDropGeometry.addTab = $0 }
                }
            }
            if instrument != nil {
                Divider().frame(height: 16)
                tabGroup("Modulation Pages") {
                    tab("LFOs", .lfos)
                        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { effectDropTabs?.modulationTabs[.lfos] = $0 }
                    tabDivider
                    tab("Envelopes", .envelopes)
                        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { effectDropTabs?.modulationTabs[.envelopes] = $0 }
                }
                .fixedSize(horizontal: true, vertical: false)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 8)
        .frame(height: TimelineRulerMetrics.height)
        .background(stripBackground)
    }

    private var layerTabs: some View {
        HStack(spacing: 0) {
            tab("All", .all)
            if !layers.isEmpty {
                tabDivider
                numberedLayerTabs
            }
        }
    }

    private var numberedLayerTabs: some View {
        let layers = layers
        let ids = layers.map(\.id)
        let width: CGFloat = 34 + 7 * CGFloat(String(layers.count).count - 1)
        let gap: CGFloat = 1
        return TimelineLayerReorderBank(bank: .tabs, ids: ids, width: width, gap: gap, acceptsEdits: acceptsEdits,
                                        editPending: editPending, sharedPreview: page == .all ? layerOrderPreview : nil,
                                        selection: $selectedLayers, resolveDrop: tabDrop, click: { id, modifiers, _ in
            selectLayer(id, modifiers: modifiers)
            page = .layer(id)
        }, commit: commitLayerOrder) { drag, animate in
            HStack(spacing: gap) {
                ForEach(Array(layers.enumerated()), id: \.element.id) { index, layer in
                    let moving = drag?.scope?.offset(forMovingRow: index, translation: 0) != nil
                    tab("L\(index + 1)", .layer(layer.id), width: width, lifted: moving)
                        .help(layer.name)
                        .accessibilityLabel(layer.name)
                        .overlay {
                            if effectDropLayer == layer.id {
                                RoundedRectangle(cornerRadius: 4).strokeBorder(accent, lineWidth: 1).allowsHitTesting(false)
                            }
                        }
                        .contextMenu { layerActions(layer) }
                        .overlay(alignment: .trailing) {
                            if index + 1 < layers.count {
                                tabDivider.offset(x: gap).allowsHitTesting(false)
                            }
                        }
                        .timelineGroupStripOffset(drag, index: index, animate: animate)
                        .modifier(TimelineSampleFileDrop(enabled: audioDropEnabled, tint: accent) { audioDrop(layer.id, $0, true) })
                        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { effectDropTabs?.frames[layer.id] = $0 }
                }
            }
            .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { layerDropGeometry.tabs = $0 }
        }
    }

    private var tabDivider: some View {
        Rectangle().fill(.primary.opacity(0.28)).frame(width: 1, height: 10).accessibilityHidden(true)
    }

    private func tabGroup<Content: View>(_ label: String, @ViewBuilder content: () -> Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: 5)
        return HStack(spacing: 0, content: content)
            .background(TimelineControlStyle.surface, in: shape)
            .clipShape(shape)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(label)
    }

    private func tab(_ title: String, _ selection: TimelineInstrumentPage,
                     width: CGFloat? = nil, lifted: Bool = false) -> some View {
        Button {
            if let id = selection.layer { selectLayer(id) }
            page = selection
        } label: {
            Text(title)
                .font(.system(size: TimelineControlStyle.segmentLabelSize, weight: page == selection ? .semibold : .medium))
                .padding(.horizontal, width == nil ? 10 : 0)
                .frame(width: width, height: Self.tabHeight)
        }
        .buttonStyle(TimelineControlStyle(cornerRadius: 0,
                                         selectionFill: page == selection ? accent.opacity(0.24) : nil,
                                         drawsSurface: false))
        .background {
            if lifted { stripBackground.overlay(TimelineControlStyle.surface) }
        }
        .accessibilityAddTraits(page == selection ? .isSelected : [])
        .overlay {
            if let owner = instrument.flatMap({ selection.owner(in: $0) }), owner == componentDrag.target {
                RoundedRectangle(cornerRadius: 4).strokeBorder(accent, lineWidth: 1).allowsHitTesting(false)
            }
        }
        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { frame in
            if let owner = instrument.flatMap({ selection.owner(in: $0) }) { componentDrag.tabs[owner] = frame }
        }
    }

    @ViewBuilder private func overview(_ instrument: Instrument) -> some View {
        lane("Layers", icon: "square.stack.3d.up", action: { submit(.init(operation: .addLayer)) }) {
            HStack(spacing: 0) {
                TimelineUnitRailLabel(title: "Layers")
                    .frame(width: Shell.leadingWidth)
                    .background(border)
                    .accessibilityHidden(true)
                HStack(spacing: TimelineUnitStyle.stripGap) {
                    layerStripBank
                    if let output = instrument.output, let owner = output.id {
                        column("Output") {
                            meter(owner, name: "Output")
                            mixKnobs(owner, values: output.state)
                        }
                    }
                }
                .padding(4)
                Rectangle().fill(border).frame(width: Shell.capHeight, height: TimelineLaneMetrics.unitHeight)
                    .accessibilityHidden(true)
            }
            .timelineUnitShell(background: stripBackground, border: border)
        }
        if let output = instrument.output, let owner = output.id {
            macroLane("Macros", owner: owner, values: output.state)
        }
        ForEach(layers.filter { $0.state["macro_module"]?.object?["present"]?.flag == true }) { layer in
            macroLane(layer.name, owner: layer.id, values: layer.state)
        }
    }

    private var layerStripBank: some View {
        let layers = layers
        let ids = layers.map(\.id)
        let width = TimelineEffectLayout.stripWidth
        let gap = TimelineUnitStyle.stripGap
        return TimelineLayerReorderBank(bank: .strips, ids: ids, width: width, gap: gap, acceptsEdits: acceptsEdits,
                                        editPending: editPending, sharedPreview: layerOrderPreview,
                                        selection: $selectedLayers, resolveDrop: stripDrop, click: { id, modifiers, count in
            if count == 2 {
                selectedLayers = [id]
                page = .layer(id)
            } else if count == 1 {
                selectLayer(id, modifiers: modifiers)
            }
        }, commit: commitLayerOrder) { drag, animate in
            HStack(spacing: gap) {
                ForEach(Array(layers.enumerated()), id: \.element.id) { index, layer in
                    layerStrip(layer, index: index)
                        .timelineGroupStripOffset(drag, index: index, animate: animate)
                        .onGeometryChange(for: TimelineLayerStripDropArea.self, of: TimelineLayerStripDropArea.init) { area in
                            effectDropTabs?.layerStrips[layer.id] = area.visible.offsetBy(dx: area.frame.minX, dy: area.frame.minY)
                        }
                        .onDisappear { effectDropTabs?.layerStrips.removeValue(forKey: layer.id) }
                }
                addStrip("Add Layer") { submit(.init(operation: .addLayer)) }
            }
            .onGeometryChange(for: TimelineLayerStripDropArea.self, of: TimelineLayerStripDropArea.init) {
                layerDropGeometry.strips = $0
            }
        }
    }

    private func commitLayerOrder(_ edit: TimelineInstrumentEdit) -> Bool {
        let accepted = commit(edit)
        if accepted, edit.duplicate == true { layerCopyBase = Set(layers.map(\.id)) }
        return accepted
    }

    private func stripDrop(at point: CGPoint, preview: TimelineEffectStripDragPreview) -> TimelineEffectStripDragPreview {
        guard preview.target == nil, let strips = layerDropGeometry.strips, let scope = preview.scope else { return preview }
        let global = CGPoint(x: strips.frame.minX + point.x, y: strips.frame.minY + point.y)
        var drop = preview
        if layerDropGeometry.addTab.contains(global) {
            drop.target = scope.remainingRows.count
        } else if let id = effectDropTabs?.layer(at: global, among: layers.map(\.id)),
                  let index = layers.firstIndex(where: { $0.id == id }) {
            drop.target = scope.remainingRows.firstIndex(of: index)
        }
        if let target = drop.target { drop.translation = scope.layout.snappedOffset(from: drop.source, to: target) }
        return drop
    }

    private func tabDrop(at point: CGPoint, preview: TimelineEffectStripDragPreview) -> TimelineEffectStripDragPreview {
        guard preview.target == nil, let scope = preview.scope else { return preview }
        let global = CGPoint(x: layerDropGeometry.tabs.minX + point.x, y: layerDropGeometry.tabs.minY + point.y)
        var drop = preview
        if layerDropGeometry.addTab.contains(global) {
            drop.target = scope.remainingRows.count
        } else if page == .all, let area = layerDropGeometry.strips {
            let local = CGPoint(x: global.x - area.frame.minX, y: global.y - area.frame.minY)
            if area.visible.contains(local) {
                let pitch = TimelineEffectLayout.stripWidth + TimelineUnitStyle.stripGap
                let index = Int(local.x / pitch)
                drop.target = index >= layers.count ? scope.remainingRows.count : scope.remainingRows.firstIndex(of: index)
            }
        }
        if let target = drop.target {
            drop.translation = scope.layout.snappedOffset(from: drop.source, to: target)
        }
        return drop
    }

    private func layerStrip(_ layer: Instrument.Layer, index: Int) -> some View {
        column(width: TimelineEffectLayout.stripWidth, footer: {
            HStack(spacing: 8) {
                TimelineStripLabel(title: "L\(index + 1)")
                layerMixToggles(layer).timelineStripDragControl()
            }
        }) {
            meter(layer.id, name: layer.name).timelineStripDragControl()
            mixKnobs(layer.id, values: layer.state, stripControl: true)
        }
        .overlay {
            if selectedLayers.contains(layer.id) {
                RoundedRectangle(cornerRadius: TimelineUnitStyle.stripCornerRadius).strokeBorder(accent, lineWidth: 1.5)
                    .allowsHitTesting(false)
            }
        }
        .contentShape(Rectangle())
        .modifier(TimelineSampleFileDrop(enabled: audioDropEnabled, tint: accent) { audioDrop(layer.id, $0, true) })
        .contextMenu { layerActions(layer) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(layer.name)
    }

    private typealias Component = TimelineInstrumentEdit.Component

    private func componentValues(_ owner: UUID) -> StateValues? {
        if let layer = layers.first(where: { $0.id == owner }) { return layer.state }
        return [instrument?.output, instrument?.lfoLane, instrument?.envelopeLane].compactMap { $0 }
            .first { $0.id == owner }?.state
    }

    private func transferComponents(_ drop: TimelineInstrumentEdit.ComponentDrop) -> Bool {
        let pages: [TimelineInstrumentPage] = [.all, .lfos, .envelopes] + layers.map { .layer($0.id) }
        guard let instrument, let previous = componentValues(drop.destination),
              let target = pages.first(where: { $0.owner(in: instrument) == drop.destination }),
              commit(.init(operation: .transferComponents, transfer: drop)) else { return false }
        let units = drop.components.map { $0.kind == "oscillator" ? .init(kind: "oscillators") : $0 }
            .filter { !drop.duplicate || $0.id == nil }
        componentTransfer = .init(owner: drop.destination, page: target, previous: previous, units: units)
        return true
    }

    private func componentBank(_ owner: UUID, values: StateValues, layer: Instrument.Layer? = nil) -> some View {
        let units = visibleComponents(values)
        return TimelineComponentBank(owner: owner, components: units, dragState: componentDrag,
                                     editable: acceptsEdits, editPending: editPending,
                                     canTransfer: canTransferComponents, commit: transferComponents, remove: { selection in
            submit(.init(operation: .removeComponents, owner: owner, components: selection))
        }, toggleCollapse: { component in
            let path = componentCollapse(component)
            guard !path.isEmpty else { return }
            change(owner, path, .flag(value(at: path, in: values)?.flag != true))
        }) { component in
            componentBody(component, owner: owner, values: values, layer: layer)
        }
    }

    private func visibleComponents(_ values: StateValues) -> [Component] {
        var inventory = [Component]()
        if !entries(values["oscillators"]).isEmpty { inventory.append(.init(kind: "oscillators")) }
        for kind in ["sampler", "noise", "hosted"] where values[kind]?.object != nil { inventory.append(.init(kind: kind)) }
        for (field, kind) in [("envelopes", "envelope"), ("lfos", "lfo")] {
            for entry in entries(values[field]) where entry.values["present"]?.flag != false {
                if kind == "envelope", values["hosted"]?.object != nil, entry.values["mode"]?.choice == "per_note" { continue }
                inventory.append(.init(kind: kind, id: entry.id))
            }
        }
        if values["macro_module"]?.object?["present"]?.flag == true { inventory.append(.init(kind: "macros")) }
        if values["amplitude"]?.object?["present"]?.flag == true, values["hosted"]?.object == nil { inventory.append(.init(kind: "amplitude")) }
        let saved = values["component_order"]?.array?.compactMap { value -> Component? in
            guard let fields = value.object, let kind = fields["kind"]?.choice else { return nil }
            return .init(kind: kind, id: fields["id"]?.choice.flatMap(UUID.init(uuidString:)))
        } ?? []
        var visited = Set<Component>()
        let order = (saved + inventory).filter { inventory.contains($0) && visited.insert($0).inserted }
        return order.filter(\.isSource) + order.filter { !$0.isSource }
    }

    private func componentCollapse(_ component: Component) -> [String] {
        switch component.kind {
        case "oscillators": ["oscillator_collapsed"]
        case "macros": ["macro_module", "collapsed"]
        case "lfos", "envelopes": []
        case "lfo", "envelope": [component.kind + "s", component.id?.uuidString ?? "", "collapsed"]
        default: [component.kind, "collapsed"]
        }
    }

    @ViewBuilder private func componentBody(_ component: Component, owner: UUID, values: StateValues, layer: Instrument.Layer?) -> some View {
        switch component.kind {
        case "oscillators":
            if let layer { oscillatorUnit(layer, oscillators: entries(values["oscillators"])) }
        case "sampler":
            if let layer { sampler(layer) }
        case "noise":
            if let layer { noiseUnit(layer) }
        case "hosted":
            if let hosted = values["hosted"]?.object {
                unit(hosted["plugin"]?.object?["name"]?.choice ?? "Hosted Instrument", owner: owner, values: values,
                     power: ["hosted", "enabled"], collapse: componentCollapse(component), component: component) {
                    TimelineHostedControls(values: hosted, playback: sidechainPlayback, accent: accent,
                                           railColor: railColor, knobSession: knobSession,
                                           background: stripBackground, editable: acceptsEdits,
                                           modulation: { target in
                        hosted["id"]?.choice.flatMap { hostedIndicator($0.lowercased(), target) }
                    })
                }
            }
        case "amplitude":
            let contour = values["amplitude"]?.object?["contour"]?.object != nil
            unit(contour ? "Amplitude Envelope" : "Amplitude", owner: owner, values: values,
                 power: ["amplitude", "enabled"], collapse: componentCollapse(component), component: component) {
                if contour {
                    envelopeColumns(owner, path: ["amplitude", "contour"], values: values,
                                    powered: values["amplitude"]?.object?["enabled"] == .flag(true))
                } else {
                    column("Level") {
                        numeric("Level", owner: owner, path: ["amplitude", "level"], values: values,
                                range: 0...1, reset: 1, readout: .percentage("0%", "100%"))
                    }
                }
            }
        case "macros": macroControls(owner, values)
        case "lfo", "envelope":
            let items = entries(values[component.kind + "s"]).filter { $0.values["present"]?.flag != false }
            if let index = items.firstIndex(where: { $0.id == component.id }) {
                let provider = items[index]
                let path = [component.kind + "s", provider.id.uuidString]
                if component.kind == "lfo" {
                    lfoUnit(owner, path: path, provider: provider, index: index, values: values)
                } else {
                    unit("Envelope \(index + 1)", owner: owner, values: values, power: path + ["enabled"],
                         collapse: path + ["collapsed"], component: component) {
                        envelopeColumns(owner, path: path + ["settings"], values: values,
                                        powered: provider.values["enabled"]?.flag == true, modePath: path + ["mode"], unitID: provider.id)
                    }
                }
            }
        default: EmptyView()
        }
    }

    private func sampler(_ layer: Instrument.Layer) -> some View {
        let values = layer.state
        let owner = layer.id
        let path = ["sampler"]
        let sampler = values["sampler"]?.object ?? [:]
        let grain = sampler["granulizer"]?.object
        let granular = grain != nil
        let input = sampler["input"]?.object
        let length = input?["length_frames"]?.number ?? 0
        let start = sampler["start_frame"]?.number ?? 0
        let end = sampler["end_frame"]?.number ?? length
        let requestedLength: Double? = switch sampler["mode"]?.choice {
        case "time": (sampler["time_ms"]?.number ?? 0) * Double(sampleRate) / 1000
        case "bars": (sampler["bars"]?.number ?? 1) * 240 * Double(sampleRate) / tempo
        default: nil
        }
        return unit(granular ? "Granulizer" : "Sampler", owner: owner, values: values,
                    power: path + ["enabled"], collapse: path + ["collapsed"], component: .init(kind: "sampler")) {
            VStack(alignment: .leading, spacing: TimelineSamplerLayout.gap) {
                Group {
                    if let input, let region = sampleRegion(input), length > 0 {
                        let waveform = waveforms[region.assetId]?.segment(for: region)
                        let clock = TimelineClock(rate: sampleRate, bpm: tempo)
                        TimelineInstrumentSamplePlot(name: region.name, waveform: waveform, clock: clock,
                                                     rate: Double(sampleRate), length: length, start: start, end: end,
                                                     outputLength: requestedLength, accent: accent,
                                                     position: { sampler["id"]?.choice.flatMap(UUID.init(uuidString:)).flatMap(plotPosition)?.position },
                                                     grains: {
                            guard let grain else { return nil }
                            if sampler["enabled"]?.flag != false,
                               let live = sampler["id"]?.choice.flatMap({ grainPositions($0.lowercased()) }) { return live }
                            return .init(scan: (grain["position"]?.number ?? 0) * (end - start),
                                         jitter: grain["position_jitter"]?.number ?? 0, positions: [])
                        }) { start, end in
                            submit(.init(operation: .parameters, owner: owner, path: path, values: [
                                .init(path: ["start_frame"], value: .number(start)),
                                .init(path: ["end_frame"], value: .number(end))
                            ]))
                        }
                        .disabled(!acceptsEdits)
                        .overlay(alignment: .topTrailing) {
                            sampleMenu("Source", owner: owner, hasInput: true)
                                .frame(width: 76, height: 17)
                                .background(stripBackground, in: .rect(cornerRadius: 3))
                                .padding(.trailing, 3)
                        }
                    } else {
                        VStack(spacing: 7) {
                            Text("Drop an audio file or clip")
                                .font(.system(size: 11))
                                .foregroundStyle(.secondary)
                            sampleMenu("Choose Sample", owner: owner, hasInput: false)
                                .frame(height: TimelineSamplerLayout.controlHeight)
                        }
                        .padding(.bottom, 12)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                        .background(.black.opacity(0.18), in: .rect(cornerRadius: 3))
                    }
                }
                .frame(width: TimelineSamplerLayout.previewWidth, height: TimelineSamplerLayout.previewHeight)
                HStack(spacing: TimelineSamplerLayout.gap) {
                    samplerRoot(owner, values: sampler)
                    if !granular { samplerDuration(owner, values: sampler, frames: end - start) }
                    samplerPicker("Trigger", value: sampler["trigger"]?.choice ?? "one_shot",
                                  choices: ["one_shot", "gate"], width: 76) { change(owner, path + ["trigger"], .choice($0)) }
                    if granular { toggle("Loop", owner: owner, path: path + ["granulizer", "looping"], values: values) }
                }
                .frame(height: TimelineSamplerLayout.controlHeight)
            }
            .padding(.horizontal, TimelineSamplerLayout.padding)
            .timelineStripSurface(width: TimelineSamplerLayout.previewWidth + 2 * TimelineSamplerLayout.padding,
                                  background: stripBackground)
            .tint(.primary)
            if granular { granulizerColumns(owner, values: values) }
            column(granular ? "Out" : "Sample") { gain(owner, ["sampler", "gain_db"], values) }
        }
        .modifier(TimelineSampleFileDrop(enabled: audioDropEnabled, tint: accent) { audioDrop(owner, $0, false) })
        .overlay {
            if sampleClipTarget == owner {
                RoundedRectangle(cornerRadius: Shell.cornerRadius)
                    .strokeBorder(accent, lineWidth: 1.5)
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
        .onGeometryChange(for: TimelineLayerStripDropArea.self, of: TimelineLayerStripDropArea.init) { area in
            reportSampleDropFrame(owner, area.visible.offsetBy(dx: area.frame.minX, dy: area.frame.minY))
        }
        .onDisappear { reportSampleDropFrame(owner, .null) }
    }

    private func sampleMenu(_ label: String, owner: UUID, hasInput: Bool) -> some View {
        Menu(label) {
            ForEach(assets.filter { $0.catalogType == "Audio" }, id: \.id) { asset in
                Button(asset.name ?? URL(fileURLWithPath: asset.source?.path ?? "").lastPathComponent) {
                    submit(.init(operation: .sample, owner: owner, asset: asset.id))
                }
            }
            if hasInput {
                Divider()
                Button("Clear Source") { submit(.init(operation: .sample, owner: owner)) }
            }
        }
        .menuStyle(.button)
        .controlSize(.small)
        .tint(.primary)
        .accessibilityLabel("Sample Source")
        .disabled(!acceptsEdits)
    }

    private func sampleRegion(_ input: StateValues) -> TimelineProject.Clip? {
        guard let asset = input["asset_id"]?.choice.flatMap(UUID.init(uuidString:)),
              let length = input["length_frames"]?.number, let frames = UInt64(exactly: length), frames > 0 else { return nil }
        let unitRepeat = input["repeat"]?.object
        let unitStretch = input["stretch"]?.object
        let repeatFrames = unitRepeat?["length_frames"]?.number.flatMap(UInt64.init(exactly:))
        let phase = unitRepeat?["phase_frame"]?.number.flatMap(UInt64.init(exactly:))
        let source = unitStretch?["source_frames"]?.number.flatMap(UInt64.init(exactly:))
        let output = unitStretch?["output_frames"]?.number.flatMap(UInt64.init(exactly:))
        let stretch = source.flatMap { source in output.map { TimelineProject.Clip.Stretch(sourceFrames: source, outputFrames: $0) } }
        return .init(id: asset, assetId: asset, name: input["name"]?.choice ?? "Sample", startFrame: 0,
                     lengthFrames: frames, sourceOffsetFrame: input["source_offset_frame"]?.number.flatMap(UInt64.init(exactly:)),
                     stretch: stretch, repeat: repeatFrames.map { .init(lengthFrames: $0, phaseFrame: phase) },
                     color: nil, muted: nil, reversed: input["reversed"]?.flag, gainDb: nil, fades: nil)
    }

    private func samplerPicker(_ title: String, value: String, choices: [String], width: CGFloat,
                               drawsSurface: Bool = true, change: @escaping (String) -> Void) -> some View {
        Picker(title, selection: Binding(get: { value }, set: { change($0) })) {
            ForEach(choices, id: \.self) { option in
                Text(option == "one_shot" ? "One-shot" : componentLabel(option)).tag(option)
            }
        }
        .labelsHidden()
        .pickerStyle(.menu)
        .buttonStyle(.borderless)
        .controlSize(.small)
        .tint(.primary)
        .frame(width: width, height: TimelineSamplerLayout.controlHeight)
        .background(drawsSurface ? TimelineControlStyle.surface : Color.clear, in: .rect(cornerRadius: 4))
        .disabled(!acceptsEdits)
    }

    private func samplerRoot(_ owner: UUID, values: StateValues) -> some View {
        let root = Int(values["root_note"]?.number ?? 60)
        let names = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"]
        let sharp = names[root % 12].contains("♯")
        let natural = root - (sharp ? 1 : 0)
        let path = ["sampler", "root_note"]
        return HStack(spacing: 0) {
            TimelineInstrumentValueField(name: "Sample Root Note", value: Double(root), range: 0...127,
                                         precision: 0, step: 1,
                                         edit: .init(session: knobSession, pending: editPending, preview: { _ in },
                                                     commit: { commit(.init(operation: .parameter, owner: owner,
                                                                            path: path, value: .number($0))) }),
                                         format: { value in
                let pitch = Int(value)
                return names[pitch % 12].replacingOccurrences(of: "♯", with: "") + String(pitch / 12 - 1)
            }, parse: { text in
                let entry = text.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
                guard let letter = entry.first, let note = names.firstIndex(of: String(letter)) else { return nil }
                let suffix = entry.dropFirst()
                let explicitSharp = suffix.first == "#" || suffix.first == "♯"
                guard let octave = Int(explicitSharp ? suffix.dropFirst() : suffix), (-1...9).contains(octave) else { return nil }
                let sharpAllowed = note != 4 && note != 11
                let offset = sharpAllowed && (explicitSharp || sharp) ? 1 : 0
                let pitch = (octave + 1) * 12 + note + offset
                return (0...127).contains(pitch) ? Double(pitch) : nil
            })
            .frame(width: 43)
            Rectangle().fill(border).frame(width: 1, height: TimelineSamplerLayout.controlHeight)
            Button {
                change(owner, path, .number(Double(sharp ? natural : natural + 1)))
            } label: {
                Text("♯").font(.system(size: 11)).frame(width: 21, height: TimelineSamplerLayout.controlHeight)
            }
            .buttonStyle(TimelineControlStyle(cornerRadius: 0, selectionFill: sharp ? Color.primary.opacity(0.14) : nil,
                                              drawsSurface: false))
            .disabled(natural == 127 || [4, 11].contains(natural % 12))
            .accessibilityLabel("Sharp")
            .accessibilityAddTraits(sharp ? .isSelected : [])
        }
        .frame(height: TimelineSamplerLayout.controlHeight)
        .background(TimelineControlStyle.surface, in: .rect(cornerRadius: 4))
        .clipShape(.rect(cornerRadius: 4))
        .disabled(!acceptsEdits)
    }

    private func samplerDuration(_ owner: UUID, values: StateValues, frames: Double) -> some View {
        let mode = values["mode"]?.choice ?? "off"
        let original = max(0.1, frames * 1000 / Double(sampleRate))
        return HStack(spacing: 0) {
            Group {
                if mode == "off" {
                    Text(frames > 0 ? original.formatted(.number.precision(.fractionLength(1)).grouping(.never)) + " ms" : "0")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 4)
                        .accessibilityLabel("Original Sample Duration")
                } else {
                    let bars = mode == "bars"
                    let field = bars ? "bars" : "time_ms"
                    TimelineInstrumentValueField(name: bars ? "Duration in Bars" : "Duration in Milliseconds",
                                                 value: values[field]?.number ?? 1,
                                                 range: bars ? 1...Double(UInt32.max) : 0.1...max(600_000, original),
                                                 precision: bars ? 0 : 1, step: bars ? 1 : 0.1,
                                                 edit: .init(session: knobSession, pending: editPending, preview: { _ in },
                                                             commit: { commit(.init(operation: .parameter, owner: owner,
                                                                                    path: ["sampler", field], value: .number($0))) }))
                }
            }
            .lineLimit(1)
            .minimumScaleFactor(0.75)
            .frame(width: 60, height: TimelineSamplerLayout.controlHeight)
            Rectangle().fill(border).frame(width: 1, height: TimelineSamplerLayout.controlHeight)
            samplerPicker("Sample Duration Mode", value: mode, choices: ["off", "time", "bars"], width: 60,
                          drawsSurface: false) { mode in
                var edits = [TimelineInstrumentEdit.Parameter(path: ["mode"], value: .choice(mode))]
                if values["mode"]?.choice == "off", frames > 0 {
                    edits.append(.init(path: ["time_ms"], value: .number(original)))
                    edits.append(.init(path: ["bars"], value: .number(max(1, (original * tempo / 240_000).rounded()))))
                }
                submit(.init(operation: .parameters, owner: owner, path: ["sampler"], values: edits))
            }
        }
        .background(TimelineControlStyle.surface, in: .rect(cornerRadius: 4))
        .clipShape(.rect(cornerRadius: 4))
        .disabled(!acceptsEdits)
    }

    @ViewBuilder private func granulizerColumns(_ owner: UUID, values: StateValues) -> some View {
        let path = ["sampler", "granulizer"]
        column("Grain") {
            componentRow {
                numeric("Grain Size", owner: owner, path: path + ["size_ms"], values: values, range: 10...500,
                        reset: 80, readout: .milliseconds("10", "500"), scale: .logarithmic)
            }
            componentRow {
                numeric("Overlap", owner: owner, path: path + ["overlap"], values: values, range: 0.25...8,
                        reset: 4, readout: .decimal("×", digits: 1, min: "0.25", max: "8"))
            }
            componentRow {
                choiceKnob("Window", owner: owner, path: path + ["window"], values: values,
                           options: ["hann", "triangle", "trapezoid"], labels: ["Hann", "Triangle", "Trapezoid"],
                           style: .diagrams, diagrams: [
                            (0...12).map { index in
                                let x = Double(index) / 12
                                return CGPoint(x: x - 0.5, y: cos(x * 2 * .pi) * 0.5)
                            }, TimelineEffectChoice.diagram("triangle"),
                            [CGPoint(x: -0.5, y: 0.5), CGPoint(x: -0.28, y: -0.5),
                             CGPoint(x: 0.28, y: -0.5), CGPoint(x: 0.5, y: 0.5)]
                           ])
            }
        }
        column("Scan") {
            componentRow {
                numeric("Position", owner: owner, path: path + ["position"], values: values, range: 0...1, reset: 0, readout: .percent)
            }
            componentRow {
                numeric("Speed", owner: owner, path: path + ["speed"], values: values, range: -4...4,
                        reset: 1, readout: .decimal("×", digits: 2, min: "−4", max: "+4"), center: 0)
            }
            componentRow {
                numeric("Pitch", owner: owner, path: path + ["pitch"], values: values, range: -48...48,
                        reset: 0, readout: .decimal("st", digits: 1, min: "−48", max: "+48"), center: 0)
            }
        }
        column("Random") {
            componentRow {
                numeric("Position Jitter", owner: owner, path: path + ["position_jitter"], values: values,
                        range: 0...1, reset: 0, readout: .percent)
            }
            componentRow {
                numeric("Pitch Jitter", owner: owner, path: path + ["pitch_jitter"], values: values,
                        range: 0...48, reset: 0, readout: .decimal("st", digits: 1, min: "0", max: "48"))
            }
            componentRow {
                numeric("Pan Jitter", owner: owner, path: path + ["pan"], values: values, range: 0...1, reset: 0, readout: .percent)
            }
        }
    }

    private func macroLane(_ name: String, owner: UUID, values: StateValues) -> some View {
        lane(name, icon: "dial.medium", action: { if acceptsEdits { addComponent("daw.macro", owner) } }) {
            if values["macro_module"]?.object?["present"] == nil {
                plus("Add Macro") { addComponent("daw.macro", owner) }
                    .frame(width: 74, height: TimelineLaneMetrics.unitHeight)
                    .background(stripBackground, in: .rect(cornerRadius: Shell.cornerRadius))
            } else if values["macro_module"]?.object?["present"]?.flag == true {
                componentBank(owner, values: values)
            } else {
                macroControls(owner, values)
            }
        }
    }

    @ViewBuilder private func macroControls(_ owner: UUID, _ values: StateValues) -> some View {
        if let module = values["macro_module"]?.object {
            let present = module["present"]?.flag == true
            unit("Macro", owner: owner, values: values, power: ["macro_module", "enabled"],
                 collapse: ["macro_module", "collapsed"], component: present ? .init(kind: "macros") : nil) {
                let controls = Array(entries(module["controls"]).enumerated()).filter { present && $0.element.values["present"]?.flag == true }
                TimelineInstrumentStripBank(ids: controls.map(\.element.id), width: 86, editable: acceptsEdits && renamedMacro == nil,
                                            move: { id, index in moveStrip(.macro, owner: owner, id: id, index: index) }) { index in
                    let (savedIndex, macro) = controls[index]
                    macroStrip(macro, index: savedIndex, owner: owner, values: values)
                }
                addStrip("Add Macro") { addComponent("daw.macro", owner) }
            }
        }
    }

    private func componentLane<Content: View>(_ title: String, subtitle: String? = nil, icon: String,
                                              page: TimelineInstrumentPage, owner: UUID,
                                              @ViewBuilder body: @escaping () -> Content) -> some View {
        lane(title, subtitle: subtitle, icon: icon, menu: {
            ForEach(components) { folder in
                let entries = folder.entries.filter { page.accepts($0.id, midi: midi) }
                if !entries.isEmpty {
                    Section(folder.name) {
                        ForEach(entries) { entry in
                            Button(entry.name) { addComponent(entry.id, owner) }
                        }
                    }
                }
            }
        }, body: body)
        .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { effectDropTabs?.componentLanes[owner] = $0 }
        .onDisappear { effectDropTabs?.componentLanes.removeValue(forKey: owner) }
    }

    private func lane<Content: View>(_ title: String, icon: String, action: @escaping () -> Void,
                                     @ViewBuilder body: @escaping () -> Content) -> some View {
        TimelineLaneFrame(title: title, icon: icon, background: background, border: border) {
            TimelineLaneAction("Add \(title)", enabled: acceptsEdits, action: action)
        } content: { _ in
            HStack(spacing: TimelineLaneMetrics.horizontalInset, content: body)
        }
    }

    private func lane<MenuBody: View, Content: View>(_ title: String, subtitle: String?, icon: String,
                                                    @ViewBuilder menu: @escaping () -> MenuBody,
                                                    @ViewBuilder body: @escaping () -> Content) -> some View {
        TimelineLaneFrame(title: title, subtitle: subtitle, icon: icon, background: background, border: border) {
            TimelineLaneAction(title: "Add Component", enabled: acceptsEdits, items: menu)
        } content: { _ in
            HStack(spacing: TimelineLaneMetrics.horizontalInset, content: body)
        }
    }

    private func meter(_ id: UUID, name: String) -> some View {
        TimelineLiveView {
            let value = levels(id)
            let left = TimelineEffectTelemetry.Meter(value: Double(value.left), peak: Double(value.heldLeft))
            let right = TimelineEffectTelemetry.Meter(value: Double(value.right), peak: Double(value.heldRight))
            Button { resetMeter(id) } label: {
                VStack(spacing: 2) {
                    TimelineEffectMeter(label: "Left", reading: left, scale: .level, rail: railColor)
                    TimelineEffectMeter(label: "Right", reading: right, scale: .level, rail: railColor)
                }
                .frame(height: 8)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Reset \(name) Meter Peaks")
            .accessibilityValue("Left \(TimelineEffectMeter.levelDescription(left)) · Right \(TimelineEffectMeter.levelDescription(right))")
        }
    }

    private func plus(_ name: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { Image(systemName: "plus") }
            .buttonStyle(.borderless)
            .tint(.primary)
            .disabled(!acceptsEdits)
            .accessibilityLabel(name)
    }

    private func unit<Content: View>(_ name: String, owner: UUID, values: StateValues, power: [String], collapse: [String],
                                     component: TimelineInstrumentEdit.Component?, @ViewBuilder controls: () -> Content) -> some View {
        let key = owner.uuidString + collapse.joined(separator: "/")
        let selected = component.map { componentDrag.owner == owner && componentDrag.selection.contains($0) }
            ?? (selectedUnit == key)
        let enabled = value(at: power, in: values)?.flag != false
        let collapsed = value(at: collapse, in: values)?.flag == true
        let modulationParent = Array(collapse.dropLast())
        let oscillator = component?.kind == "oscillators"
        let openPath = modulationParent + [oscillator ? "oscillator_modulation_open" : "modulation_open"]
        let modulationRoutes = modulationParent + [oscillator ? "oscillator_modulations" : "modulations"]
        let open = value(at: openPath, in: values)?.flag
        return HStack(spacing: 0) {
            VStack(spacing: 0) {
                TimelineUnitDotButton(title: "\(enabled ? "Bypass" : "Enable") \(name)",
                                      on: enabled, color: TimelineUnitStyle.power) {
                    change(owner, power, .flag(!enabled))
                }
                .disabled(!acceptsEdits)
                TimelineUnitRailLabel(title: name, emphasized: selected)
                    .contentShape(Rectangle())
                    .gesture(TapGesture(count: 2).onEnded { change(owner, collapse, .flag(!collapsed)); selectedUnit = key },
                             isEnabled: component == nil)
                    .gesture(TapGesture().onEnded { selectedUnit = key }, isEnabled: component == nil)
            }
            .frame(width: Shell.leadingWidth)
            .background(border)
            .contextMenu {
                Button(enabled ? "Disable" : "Enable") { change(owner, power, .flag(!enabled)) }
                Button(collapsed ? "Expand" : "Collapse") { change(owner, collapse, .flag(!collapsed)) }
                if let component {
                    Divider()
                    Button("Remove \(name)", role: .destructive) {
                        submit(.init(operation: .removeComponent, owner: owner, component: component))
                    }
                }
            }
            if !collapsed {
                HStack(spacing: TimelineUnitStyle.stripGap, content: controls)
                    .padding(TimelineUnitStyle.inset)
                    .environment(\.timelineOpenModulation, open == false && acceptsEdits ? component.map { component in
                        TimelineModulationAction(id: key) {
                            submit(.init(operation: .modulation, owner: owner, component: component,
                                         modulation: .init(operation: .open, enabled: true)))
                        }
                    } : nil)
                if let component, open == true {
                    componentModulation(component, owner: owner,
                                        routes: value(at: modulationRoutes, in: values))
                }
                Rectangle().fill(border).frame(width: Shell.capHeight)
                    .overlay(alignment: .top) {
                        if let component, let open {
                            TimelineUnitDotButton(title: open ? "Hide Modulation" : "Show Modulation",
                                                  on: open, color: accent) {
                                submit(.init(operation: .modulation, owner: owner, component: component,
                                             modulation: .init(operation: .open, enabled: !open)))
                            }
                            .disabled(!acceptsEdits)
                        }
                    }
            }
        }
        .timelineUnitShell(background: stripBackground, border: border, selection: selected ? accent : nil)
    }

    private func componentModulation(_ component: TimelineInstrumentEdit.Component, owner: UUID,
                                     routes: TimelineEffectValue?) -> some View {
        let request: (TimelineModulationEdit) -> TimelineInstrumentEdit = {
            .init(operation: .modulation, owner: owner, component: component, modulation: $0)
        }
        return TimelineEffectModulation(state: ["modulations": routes ?? .array([])], accent: accent,
                                        railColor: railColor, background: stripBackground, border: border,
                                        editable: editable, editPending: editPending, movePending: editPending,
                                        projectRevision: modulationRevision, sidechainPlayback: sidechainPlayback,
                                        load: { await loadModulation(component, owner) },
                                        liveEdit: .init(session: knobSession, pending: editPending,
                                                        preview: { preview($0.map(request)) },
                                                        commit: { commit(request($0)) })) {
            submit(request($0))
        }
    }

    private func column<Content: View>(_ title: String, width: CGFloat = TimelineEffectLayout.stripWidth, @ViewBuilder controls: () -> Content) -> some View {
        column(width: width, footer: { TimelineStripLabel(title: title) }, controls: controls)
    }

    private func column<Footer: View, Content: View>(width: CGFloat, @ViewBuilder footer: () -> Footer,
                                                    @ViewBuilder controls: () -> Content) -> some View {
        VStack(spacing: 4) {
            VStack(spacing: 2, content: controls)
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                .padding(.horizontal, 6).padding(.top, 6)
            footer().timelineStripFooter()
        }
        .timelineStripSurface(width: width, background: stripBackground)
    }

    private func addStrip(_ name: String, action: @escaping () -> Void) -> some View {
        TimelineUnitAddStrip(title: name, action: action).disabled(!acceptsEdits)
    }

    private func numeric(_ name: String, owner: UUID, path: [String], values: StateValues,
                         range: ClosedRange<Double>, reset: Double, step: Double? = nil,
                         readout: TimelineEffectKnobReadout? = nil,
                         scale: TimelineEffectKnobSpec.Scale? = nil, center: Double? = nil,
                         stripControl: Bool = false) -> some View {
        numeric(name, owner: owner, path: path, values: values,
                spec: .init(range, reset: reset, center: center,
                            scale: scale ?? (readout == .gain ? .gain : .linear), step: step),
                readout: readout, stripControl: stripControl)
    }

    @ViewBuilder private func numeric(_ name: String, owner: UUID, path: [String], values: StateValues,
                                      spec: TimelineEffectKnobSpec, readout: TimelineEffectKnobReadout? = nil,
                                      stripControl: Bool = false) -> some View {
        if let number = value(at: path, in: values, owner: parameterDraft?.operation == .parameters ? owner : nil)?.number,
           spec.range.lowerBound < spec.range.upperBound {
            TimelineEffectNumber(name: name, value: number,
                                 spec: spec,
                                 accent: accent, railColor: railColor, readout: readout,
                                 stripControl: stripControl,
                                 modulation: { controlIndicator(owner, path) },
                                 liveEdit: knobEdit(owner, path).map { .number($0) }) {
                change(owner, path, .number($0))
            }
            .disabled(!editable)
        }
    }

    private func controlIndicator(_ owner: UUID, _ path: [String]) -> TimelineModulationIndicator? {
        modulationIndicator(([owner.uuidString] + path).joined(separator: "/").lowercased())
    }

    private func gain(_ owner: UUID, _ path: [String], _ values: StateValues,
                      reset: Double = 0, stripControl: Bool = false) -> some View {
        numeric("Gain", owner: owner, path: path, values: values, range: -1000...12,
                reset: reset, readout: .gain, stripControl: stripControl)
    }

    private func knobEdit(_ owner: UUID, _ path: [String]) -> TimelineEffectKnobEdit<TimelineEffectValue> {
        .init(session: knobSession, pending: editPending, preview: { draft in
            previewParameter(draft.map { .init(operation: .parameter, owner: owner, path: path, value: $0) })
        }, commit: {
            commit(.init(operation: .parameter, owner: owner, path: path, value: $0))
        })
    }

    private func previewParameter(_ edit: TimelineInstrumentEdit?) {
        let path = edit?.path ?? []
        let affectsPlot = path.starts(with: ["amplitude", "contour"]) || path.first == "envelopes"
            || path == ["noise", "color"]
        if affectsPlot || (edit == nil && parameterDraft != nil) { parameterDraft = edit }
        preview(edit)
    }

    private func moveStrip(_ strip: TimelineInstrumentEdit.Strip, owner: UUID, id: UUID, index: Int) {
        submit(.init(operation: .moveStrip, owner: owner, strip: strip, id: id, index: index))
    }

    @ViewBuilder private func mixKnobs(_ owner: UUID, values: StateValues, stripControl: Bool = false) -> some View {
        gain(owner, ["gain_db"], values, stripControl: stripControl)
        numeric("Pan", owner: owner, path: ["pan"], values: values, range: -1...1,
                reset: 0, readout: .decimal("", digits: 2, min: "L", max: "R"), stripControl: stripControl)
    }

    @ViewBuilder private func choice(_ name: String, owner: UUID, path: [String], values: StateValues, options: [String]) -> some View {
        if let selected = value(at: path, in: values)?.choice {
            VStack(spacing: 2) {
                Text(name).font(.caption2).foregroundStyle(.secondary)
                Picker(name, selection: Binding(get: { selected }, set: { change(owner, path, .choice($0)) })) {
                    ForEach(options.contains(selected) ? options : options + [selected], id: \.self) { option in
                        Text(option.replacingOccurrences(of: "_", with: " ").capitalized).tag(option)
                    }
                }
                .labelsHidden()
                .tint(.primary)
                .controlSize(.small)
            }
            .disabled(!acceptsEdits)
        }
    }

    private func layerMixToggles(_ layer: Instrument.Layer) -> some View {
        func segment(_ symbol: String, action: String, field: String, fill: Color) -> TimelineMixToggle {
            TimelineMixToggle(symbol: symbol, label: "\(action) \(layer.name)", tooltip: "\(action) Layer",
                              isOn: Binding(get: { layer.state[field]?.flag ?? false },
                                            set: { change(layer.id, [field], .flag($0)) }),
                              fill: fill, isSegment: true, size: TimelineEffectLayout.footerHeight)
        }
        return TimelineMixTogglePair(label: "Mute and Solo",
                                     leading: segment("M", action: "Mute", field: "muted",
                                                      fill: TimelineAccent.blueGrey.color.opacity(0.28)),
                                     trailing: segment("S", action: "Solo", field: "soloed",
                                                       fill: TimelineMixToggle.soloFill))
            .disabled(!acceptsEdits)
    }

    private func toggle(_ name: String, owner: UUID, path: [String], values: StateValues) -> some View {
        Toggle(name, isOn: Binding(get: { value(at: path, in: values)?.flag ?? false },
                                  set: { change(owner, path, .flag($0)) }))
            .toggleStyle(.button)
            .tint(.primary)
            .controlSize(.small)
            .disabled(!acceptsEdits)
    }

    private func submit(_ edit: TimelineInstrumentEdit) {
        if acceptsEdits { _ = commit(edit) }
    }

    private func change(_ owner: UUID, _ path: [String], _ value: TimelineEffectValue) {
        submit(.init(operation: .parameter, owner: owner, path: path, value: value))
    }

    private func value(at path: [String], in values: StateValues, owner: UUID? = nil) -> TimelineEffectValue? {
        if let owner, let draft = parameterDraft, draft.owner == owner {
            if draft.path == path, let value = draft.value { return value }
            if let field = draft.values?.first(where: { (draft.path ?? []) + $0.path == path }) { return field.value }
        }
        return path.reduce(Optional(TimelineEffectValue.object(values))) { value, key in
            if let object = value?.object { return object[key] }
            return value?.array?.first { $0.object?["id"]?.choice?.caseInsensitiveCompare(key) == .orderedSame }
        }
    }

    private struct Entry: Identifiable {
        let id: UUID
        let values: StateValues
    }

    private func entries(_ value: TimelineEffectValue?) -> [Entry] {
        value?.array?.compactMap { item in
            guard let values = item.object, let id = values["id"]?.choice.flatMap(UUID.init(uuidString:)) else { return nil }
            return Entry(id: id, values: values)
        } ?? []
    }

    private func selectLayer(_ id: UUID, modifiers: NSEvent.ModifierFlags = NSApp.currentEvent?.modifierFlags ?? []) {
        if modifiers.contains(.shift) || modifiers.contains(.command) {
            if !selectedLayers.insert(id).inserted { selectedLayers.remove(id) }
        } else {
            selectedLayers = [id]
        }
    }

    @ViewBuilder private func layerActions(_ layer: Instrument.Layer) -> some View {
        Button("Duplicate Layer") {
            let next = layers.drop(while: { $0.id != layer.id }).dropFirst().first?.id
            _ = commitLayerOrder(.init(operation: .placeLayers, layers: [layer.id], before: next, duplicate: true))
        }
        Button(layer.state["muted"]?.flag == true ? "Unmute Layer" : "Mute Layer") {
            change(layer.id, ["muted"], .flag(layer.state["muted"]?.flag != true))
        }
        Button(layer.state["soloed"]?.flag == true ? "Unsolo Layer" : "Solo Layer") {
            change(layer.id, ["soloed"], .flag(layer.state["soloed"]?.flag != true))
        }
        Divider()
        Button("Delete Layer", role: .destructive) { submit(.init(operation: .removeLayers, layers: [layer.id])) }
            .disabled(layers.count < 2 || !acceptsEdits)
    }
}

private extension TimelineInstrumentView {
    func componentRow<Content: View>(@ViewBuilder _ controls: () -> Content) -> some View {
        VStack(spacing: 2, content: controls)
            .frame(maxWidth: .infinity)
            .frame(height: TimelineUnitStyle.rowPitch - 2, alignment: .top)
    }

    private func oscillatorUnit(_ layer: Instrument.Layer, oscillators: [Entry]) -> some View {
        let values = layer.state
        return unit("Oscillator", owner: layer.id, values: values, power: ["oscillator_enabled"],
                    collapse: ["oscillator_collapsed"], component: .init(kind: "oscillators")) {
            TimelineInstrumentStripBank(ids: oscillators.map(\.id), width: 157, editable: acceptsEdits,
                                        redirect: oscillatorDrop(from: layer.id),
                                        copy: { id, index in
                let transfer = TimelineInstrumentEdit.ComponentDrop(source: layer.id, destination: layer.id,
                    components: [.init(kind: "oscillator", id: id)], destinationIndex: index, duplicate: true)
                if canTransferComponents(transfer) { _ = transferComponents(transfer) }
            },
                                        move: { id, index in moveStrip(.oscillator, owner: layer.id, id: id, index: index) }) { index in
                oscillatorStrip(layer.id, source: oscillators[index], index: index, values: values)
            }
            addStrip("Add Oscillator") { addComponent("daw.oscillator", layer.id) }
            column("Glide") {
                numeric("Glide", owner: layer.id, path: ["oscillator_glide", "glide_time_ms"], values: values,
                        range: 0...1_000, reset: 0, step: 1, readout: .glide)
                    .disabled(!oscillators.contains { $0.values["waveform"]?.choice?.hasSuffix("_noise") == false })
            }
            column("Out") {
                componentRow { gain(layer.id, ["oscillator_level_db"], values) }
                componentRow { oscillatorPitch(layer.id, path: ["oscillator_pitch_semitones"], values: values) }
                componentRow { oscillatorCents(layer.id, path: ["oscillator_cents"], values: values) }
            }
        }
    }

    private func oscillatorDrop(from owner: UUID) -> TimelineEffectStripDragRedirect {
        .init(route: { pointer in
            guard let target = effectDropTabs?.layer(at: pointer.position, among: layers.map(\.id)), target != owner else {
                componentDrag.clearTarget()
                return false
            }
            let transfer = TimelineInstrumentEdit.ComponentDrop(source: owner, destination: target,
                components: [.init(kind: "oscillator", id: pointer.id)], duplicate: pointer.copying)
            let allowed = canTransferComponents(transfer)
            if pointer.released {
                if allowed { _ = transferComponents(transfer) }
                componentDrag.clearTarget()
            } else {
                componentDrag.aim(at: allowed ? target : nil)
                (allowed ? (pointer.copying ? NSCursor.dragCopy : .closedHand) : .operationNotAllowed).set()
            }
            return true
        }, cancel: componentDrag.clearTarget)
    }

    private func oscillatorStrip(_ owner: UUID, source: Entry, index: Int, values: StateValues) -> some View {
        let path = ["oscillators", source.id.uuidString]
        let name = "Osc \(index + 1)"
        let enabled = source.values["muted"]?.flag == false
        let wave = source.values["waveform"]?.choice ?? "sine"
        let tonal = !wave.hasSuffix("_noise")
        let voiceOptions: [TimelineEffectValue] = ["off", "two", "three", "four", "five", "six", "seven", "eight"].map(TimelineEffectValue.choice)
        let voices = (voiceOptions.firstIndex(of: source.values["unison"] ?? .choice("off")) ?? 0) + 1
        return column(width: 157, footer: {
            HStack(spacing: 7) {
                TimelineStripPowerButton(title: name, enabled: enabled) { change(owner, path + ["muted"], .flag(enabled)) }
                    .disabled(!acceptsEdits)
                    .timelineStripDragControl()
                TimelineStripLabel(title: name, active: enabled)
            }
        }) {
            HStack(alignment: .top, spacing: 4) {
                VStack(spacing: 2) {
                    componentRow {
                        TimelineComponentTrace(points: TimelineComponentTrace.waveform(wave),
                                               color: enabled && values["oscillator_enabled"]?.flag == true ? accent : .secondary)
                            .frame(width: 52, height: 26)
                        waveMenu(wave, owner: owner, path: path + ["waveform"])
                    }
                    componentRow { oscillatorPitch(owner, path: path + ["transpose"], values: values, stripControl: true) }
                        .disabled(!tonal)
                    componentRow { gain(owner, path + ["gain_db"], values, reset: -12, stripControl: true) }
                }
                VStack(spacing: 2) {
                    componentRow {
                        Text("Unison").font(.system(size: 10)).foregroundStyle(.secondary)
                        HStack(spacing: 0) {
                            TimelineInstrumentValueField(name: "Unison Voices", value: Double(voices), range: 1...8,
                                                         precision: 0, step: 1, edit: knobEdit(owner, path + ["unison"]).map {
                                voiceOptions[Int($0) - 1]
                            })
                            Rectangle().fill(border).frame(width: 1, height: 20)
                            TimelineInstrumentValueField(name: "Unison Detune", value: source.values["detune_cents"]?.number ?? 10,
                                                         range: 0...100, precision: 1, step: 0.1,
                                                         edit: knobEdit(owner, path + ["detune_cents"]).map { .number($0) })
                                .disabled(voices == 1)
                        }
                        .frame(height: 22)
                        .background(TimelineControlStyle.surface, in: .rect(cornerRadius: 5))
                        .disabled(!tonal || !editable)
                        .timelineStripDragControl()
                    }
                    componentRow { oscillatorCents(owner, path: path + ["cents"], values: values, stripControl: true) }
                        .disabled(!tonal)
                    componentRow {
                        numeric("Width", owner: owner, path: path + ["width"], values: values, range: 0...100,
                                reset: 100, readout: .percentage(nil, nil, fullScale: 100), stripControl: true)
                    }
                    .disabled(tonal && voices == 1)
                }
            }
        }
        .contextMenu {
            Button("Remove \(name)", role: .destructive) {
                submit(.init(operation: .removeComponent, owner: owner, component: .init(kind: "oscillator", id: source.id)))
            }
            .disabled(!acceptsEdits)
        }
    }

    func waveMenu(_ wave: String, owner: UUID, path: [String]) -> some View {
        TimelineUnitMenu(title: "Waveform", value: componentLabel(wave)) {
            Section("Basic") {
                ForEach(["sine", "triangle", "saw", "square"], id: \.self) { option in
                    Button(option.capitalized) { change(owner, path, .choice(option)) }
                }
            }
            Section("Noise") {
                ForEach(["white_noise", "pink_noise", "brown_noise"], id: \.self) { option in
                    Button(componentLabel(option)) { change(owner, path, .choice(option)) }
                }
            }
        }
        .disabled(!acceptsEdits)
        .timelineStripDragControl()
    }

    func oscillatorPitch(_ owner: UUID, path: [String], values: StateValues, stripControl: Bool = false) -> some View {
        numeric("Pitch", owner: owner, path: path, values: values, range: -48...48,
                reset: 0, step: 1, readout: .pitch,
                center: 0, stripControl: stripControl)
    }

    func oscillatorCents(_ owner: UUID, path: [String], values: StateValues, stripControl: Bool = false) -> some View {
        numeric("Cents", owner: owner, path: path, values: values, range: -100...100, reset: 0,
                readout: .cents, center: 0, stripControl: stripControl)
    }

    private func macroStrip(_ macro: Entry, index: Int, owner: UUID, values: StateValues) -> some View {
        let path = ["macro_module", "controls", macro.id.uuidString]
        let title = macro.values["name"]?.choice ?? "Macro \(index + 1)"
        let enabled = macro.values["enabled"]?.flag == true
        return column(width: 86, footer: {
            HStack(spacing: 7) {
                TimelineStripPowerButton(title: title, enabled: enabled) { change(owner, path + ["enabled"], .flag(!enabled)) }
                    .disabled(!acceptsEdits)
                    .timelineStripDragControl()
                if renamedMacro == macro.id {
                    TimelineInlineNameField(label: "Macro Name", name: title, fontSize: 11) { name in
                        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
                        if !name.isEmpty, name != title { change(owner, path + ["name"], .choice(name)) }
                        renamedMacro = nil
                    } cancel: { renamedMacro = nil }
                    .frame(width: 50)
                    .timelineStripDragControl()
                } else {
                    TimelineStripLabel(title: title, active: enabled)
                        .onTapGesture(count: 2) { if acceptsEdits { renamedMacro = macro.id } }
                        .help(title)
                }
            }
            .padding(.horizontal, 4)
        }) {
            numeric("Value", owner: owner, path: path + ["settings", "value"], values: values, range: 0...1,
                    reset: 0, readout: .percentage("0%", "100%"), stripControl: true)
        }
        .contextMenu {
            Button("Rename \(title)") { renamedMacro = macro.id }.disabled(!acceptsEdits)
            Button("Remove \(title)", role: .destructive) {
                submit(.init(operation: .removeMacro, owner: owner, id: macro.id))
            }
            .disabled(!acceptsEdits)
        }
    }

    func componentLabel(_ key: String) -> String {
        key.replacingOccurrences(of: "_", with: " ").capitalized
    }

    @ViewBuilder
    func choiceKnob(_ name: String, owner: UUID, path: [String], values: StateValues, options: [String],
                    labels: [String], style: TimelineEffectChoice.Style, diagrams: [[CGPoint]] = [], reset: Int = 0) -> some View {
        if let selected = value(at: path, in: values)?.choice, let index = options.firstIndex(of: selected) {
            TimelineEffectChoice(name: name, labels: labels, selection: index, style: style,
                                 accent: accent, railColor: railColor, diagrams: diagrams, reset: reset,
                                 liveEdit: knobEdit(owner, path).map { .choice(options[$0]) }) {
                change(owner, path, .choice(options[$0]))
            }
            .disabled(!editable)
        }
    }

    private func lfoUnit(_ owner: UUID, path: [String], provider: Entry, index: Int, values: StateValues) -> some View {
        let base = path + ["settings"]
        let waves = ["sine", "saw_up", "saw_down", "triangle", "square"]
        return unit("LFO \(index + 1)", owner: owner, values: values, power: path + ["enabled"],
                    collapse: path + ["collapsed"], component: .init(kind: "lfo", id: provider.id)) {
            column("Wave") {
                componentRow {
                    choiceKnob("Wave", owner: owner, path: base + ["wave"], values: values, options: waves,
                               labels: waves.map(componentLabel), style: .diagrams, diagrams: waves.map(TimelineEffectChoice.diagram))
                }
                componentRow {
                    numeric("Phase", owner: owner, path: base + ["phase_degrees"], values: values, range: -180...180,
                            reset: 0, readout: .decimal("°", digits: 0, min: "−180", max: "+180"), center: 0)
                }
                componentRow {
                    choiceKnob("Polarity", owner: owner, path: base + ["polarity"], values: values,
                               options: ["unipolar", "bipolar"], labels: ["Uni", "Bi"], style: .twoWay)
                }
            }
            column("Rate") {
                componentRow {
                    choiceKnob("Rate Mode", owner: owner, path: base + ["rate_mode"], values: values,
                               options: ["hz", "note"], labels: ["Hz", "Note"], style: .twoWay, reset: 1)
                }
                componentRow {
                    if value(at: base + ["rate_mode"], in: values)?.choice == "note" {
                        lfoNoteRate(owner, path: base + ["note_rate"], values: values)
                    } else {
                        numeric("Rate", owner: owner, path: base + ["rate_hz"], values: values,
                                spec: .frequency(0.01...20, reset: 2),
                                readout: .decimal("Hz", digits: 2, min: "0.01", max: "20"))
                    }
                }
            }
            column("Depth") {
                componentRow {
                    numeric("Depth", owner: owner, path: base + ["depth"], values: values,
                            range: 0...1, reset: 1, readout: .percentage("0%", "100%"))
                }
                componentRow {
                    choice("Mode", owner: owner, path: base + ["restart"], values: values,
                           options: ["transport", "retrigger", "legato"])
                }
                componentRow {
                    numeric("Smooth", owner: owner, path: base + ["smooth_ms"], values: values, range: 0...100,
                            reset: 1, readout: .decimal("ms", digits: 1, min: "0", max: "100"))
                }
            }
        }
    }

    @ViewBuilder
    func lfoNoteRate(_ owner: UUID, path: [String], values: StateValues) -> some View {
        let labels = ["4b", "2b", "1b", "1/2", "1/4", "1/8", "1/16", "1/32", "1/64"].flatMap { note in
            [note, note + " D", note + " T"]
        }
        let order = [1, 0, 4, 2, 3, 7, 5, 6, 10, 8, 9, 13, 11, 12, 16, 14, 15, 19, 17, 18, 22, 20, 21, 25, 23, 24, 26]
        if let saved = value(at: path, in: values)?.number, let position = order.firstIndex(of: Int(saved)) {
            TimelineEffectChoice(name: "Note Rate", labels: order.map { labels[$0] }, selection: position,
                                 style: .rate, accent: accent, railColor: railColor, reset: 13,
                                 modulation: { controlIndicator(owner, path) },
                                 liveEdit: knobEdit(owner, path).map { .number(Double(order[$0])) }) {
                change(owner, path, .number(Double(order[$0])))
            }
            .disabled(!editable)
        }
    }

    func noiseUnit(_ layer: Instrument.Layer) -> some View {
        let owner = layer.id
        let values = layer.state
        let kind = value(at: ["noise", "kind"], in: values)?.choice ?? "white"
        let tilt = value(at: ["noise", "color"], in: values, owner: owner)?.number ?? 0
        return unit("Noise", owner: owner, values: values, power: ["noise", "enabled"],
                    collapse: ["noise", "collapsed"], component: .init(kind: "noise")) {
            column("Noise") {
                componentRow {
                    choice("Type", owner: owner, path: ["noise", "kind"], values: values, options: ["white", "pink", "brown"])
                }
                componentRow {
                    numeric("Color", owner: owner, path: ["noise", "color"], values: values, range: -1...1,
                            reset: 0, readout: .percentage("Dark", "Bright"), center: 0)
                }
                componentRow {
                    TimelineComponentTrace(points: TimelineComponentTrace.noiseSpectrum(kind, tilt: tilt),
                                           color: values["noise"]?.object?["enabled"]?.flag == true ? accent : .secondary)
                        .frame(width: 60, height: 47)
                }
            }
            column("Out") {
                componentRow { gain(owner, ["noise", "level_db"], values, reset: -12) }
                componentRow {
                    numeric("Width", owner: owner, path: ["noise", "width"], values: values, range: 0...1,
                            reset: 0, readout: .percentage("Mono", "Stereo"))
                }
            }
        }
    }
}

private extension TimelineInstrumentView {
    @ViewBuilder
    func envelopeColumns(_ owner: UUID, path: [String], values: StateValues, powered: Bool, modePath: [String]? = nil, unitID: UUID? = nil) -> some View {
        let curveStyles = TimelineEnvelopeContour.Curve.allCases
        let relative = value(at: path + ["timing"], in: values)?.choice == "note"
        let contour = TimelineEnvelopeContour { value(at: path + $0, in: values, owner: owner) }
        column("Shape", width: 266) {
            TimelineInstrumentEnvelopePlot(contour: contour, powered: powered, accent: accent,
                                           position: { plotPosition(unitID ?? owner) },
                                           edit: .init(session: knobSession, pending: editPending,
                                                       preview: { fields in
                previewParameter(fields.map { .init(operation: .parameters, owner: owner, path: path, values: $0) })
            }, commit: { commit(.init(operation: .parameters, owner: owner, path: path, values: $0)) }))
                .frame(height: 174)
                .disabled(!editable)
        }
        column("Timing") {
            componentRow {
                choiceKnob("Timing", owner: owner, path: path + ["timing"], values: values, options: ["time", "note"],
                           labels: ["Time", "Note"], style: .twoWay)
            }
            if let modePath {
                componentRow {
                    choice("Mode", owner: owner, path: modePath, values: values, options: ["per_note", "retrigger", "legato"])
                }
            }
        }
        ForEach(TimelineEnvelopeContour.Stage.allCases, id: \.self) { stage in
            column(stage.rawValue.capitalized) {
                if stage == .sustain {
                    componentRow {
                        numeric("Sustain", owner: owner, path: path + ["sustain"], values: values,
                                range: 0...1, reset: 0.8, readout: .percentage("0%", "100%"))
                    }
                } else {
                    let base = path + [stage.rawValue]
                    componentRow {
                        if relative && stage != .release {
                            numeric(stage.rawValue.capitalized, owner: owner, path: path + stage.durationPath(noteTiming: true),
                                    values: values, range: 0...1, reset: stage == .attack ? 1 : 0,
                                    readout: .percentage("0%", "100%"))
                        } else {
                            numeric(stage.rawValue.capitalized, owner: owner, path: base + ["time_ms"], values: values,
                                    range: 0...10_000, reset: stage.initialTime,
                                    readout: .envelopeTime, scale: .logarithmicFromZero)
                        }
                    }
                    componentRow {
                        choiceKnob("\(stage.rawValue.capitalized) Curve", owner: owner, path: base + ["shape"], values: values,
                                   options: curveStyles.map(\.rawValue), labels: curveStyles.map(\.label), style: .diagrams,
                                   diagrams: curveStyles.map { $0.diagram(falling: stage != .attack) }, reset: stage == .attack ? 0 : 1)
                    }
                    componentRow {
                        numeric("Curve Strength", owner: owner, path: base + ["amount"], values: values, range: 0...1,
                                reset: 0.5, readout: .percentage("0%", "100%"))
                            .disabled(value(at: base + ["shape"], in: values, owner: owner)?.choice == "linear")
                    }
                }
            }
        }
    }
}
