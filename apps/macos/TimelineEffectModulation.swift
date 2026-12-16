import SwiftUI

struct TimelineEffectModulation: View {
    private static let connectionWidth = TimelineEffectLayout.stripWidth
    private static let rowHeight = TimelineUnitStyle.rowPitch
    private static let gap = TimelineUnitStyle.stripGap

    let state: [String: TimelineEffectValue]
    let accent: Color
    let railColor: Color
    let background: Color
    let border: Color
    let editable: Bool
    let editPending: Bool
    let movePending: Bool
    let projectRevision: UInt64
    let sidechainPlayback: TimelinePlayback
    var monitorSidechain = true
    let load: () async -> TimelineModulation?
    let liveEdit: TimelineEffectKnobEdit<TimelineModulationEdit>
    let edit: (TimelineModulationEdit) -> Void

    private struct LoadContext: Equatable {
        let revision: UInt64
        let state: [String: TimelineEffectValue]
    }

    @State private var model = TimelineModulation()
    @State private var drag: TimelineEffectStripDragPreview?
    @State private var dragOrder: [UUID] = []
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private var acceptsEdits: Bool { editable && !editPending }

    private var routes: [TimelineModulation.Route] {
        let saved = state["modulations"]?.array?.compactMap { $0.object?["id"]?.choice.flatMap(UUID.init(uuidString:)) }
        guard let saved, saved.count == model.routes.count else { return model.routes }
        let byID = Dictionary(uniqueKeysWithValues: model.routes.map { ($0.id, $0) })
        let ordered = saved.compactMap { byID[$0] }
        return ordered.count == saved.count ? ordered : model.routes
    }

    var body: some View {
        let routes = routes
        HStack(spacing: 0) {
            Rectangle().fill(border)
                .frame(width: 2, height: TimelineUnitStyle.unitHeight)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            HStack(spacing: Self.gap) {
                if !routes.isEmpty { connections(routes) }
                TimelineUnitAddStrip(title: "Add Modulation") { edit(.init(operation: .add)) }
                    .disabled(!acceptsEdits || model.destinations.isEmpty)
            }
            .padding(TimelineUnitStyle.inset)
        }
        .controlSize(.small)
        .disabled(!editable)
        .task(id: LoadContext(revision: projectRevision, state: state)) {
            if let latest = await load(), !Task.isCancelled { model = latest }
        }
    }

    private func connections(_ routes: [TimelineModulation.Route]) -> some View {
        let ids = routes.map(\.id)
        let layout = TimelineEffectStripDragLayout(widths: routes.map {
            Self.connectionWidth + ($0.sidechain == nil ? 0 : Self.gap + TimelineSidechainControls.width)
        }, gap: Self.gap)
        let orderMatches = dragOrder == ids
        let active = orderMatches && (drag?.held == true || movePending) ? drag : nil
        return HStack(spacing: Self.gap) {
            ForEach(Array(routes.enumerated()), id: \.element.id) { index, route in
                HStack(spacing: Self.gap) {
                    connection(route, index: index)
                    if let sidechain = route.sidechain, let source = route.track {
                        TimelineSidechainControls(route: route.id, source: source, settings: sidechain, background: background,
                                                  accent: accent, railColor: railColor, playback: sidechainPlayback,
                                                  live: monitorSidechain && model.sources.contains { $0.track == source && $0.available != false },
                                                  editable: acceptsEdits,
                                                  liveEdit: liveEdit.map { .init(operation: .sidechain, id: route.id, settings: $0) }) {
                            edit(.init(operation: .sidechain, id: route.id, settings: $0))
                        }
                    }
                }
                .timelineEffectStripOffset(active, index: index, layout: layout, animate: !reduceMotion && orderMatches)
                .contextMenu {
                    Button("Move Modulation Left") { move(route.id, from: index, to: index - 1) }
                        .disabled(index == 0)
                    Button("Move Modulation Right") { move(route.id, from: index, to: index + 1) }
                        .disabled(index + 1 == routes.count)
                    Divider()
                    Button("Duplicate Modulation") { edit(.init(operation: .duplicate, id: route.id)) }
                    Button("Remove Modulation", role: .destructive) { edit(.init(operation: .remove, id: route.id)) }
                }
            }
        }
        .timelineEffectStripMonitor(enabled: acceptsEdits, strips: ids, layout: layout) { preview in
            if preview != nil { dragOrder = ids }
            drag = preview
        } commit: { id, source, drop in
            guard let target = drop.target else { return }
            move(id, from: source, to: target)
        }
        .onChange(of: ids) { _, _ in drag = nil }
        .onChange(of: acceptsEdits) { _, active in if !active && drag?.held == true { drag = nil } }
        .onChange(of: movePending) { _, pending in
            if !pending && drag?.held == false { drag = nil }
        }
    }

    private func connection(_ route: TimelineModulation.Route, index: Int) -> some View {
        let destination = model.destinations.first { $0.destination == route.destination }
        let title = "Mod \(index + 1)"
        let amount = TimelineModulationAmount(parameter: route.parameter, limit: destination?.limit ?? 1)
        return VStack(spacing: 0) {
            TimelineModulationSelector(title: "Source", value: sourceLabel(route)) { sourceMenu(route) }
                .disabled(!acceptsEdits)
            TimelineModulationSelector(title: "Destination", value: destination.map { label($0.group, $0.label) } ?? "Unavailable") {
                destinationMenu(route)
            }
            .disabled(!acceptsEdits)
            TimelineEffectNumber(name: "Amount", value: route.amount, spec: amount.knob,
                                 accent: accent, railColor: railColor, readout: .modulationAmount(amount),
                                 stripControl: true,
                                 liveEdit: liveEdit.map { .init(operation: .amount, id: route.id, amount: $0) }) {
                edit(.init(operation: .amount, id: route.id, amount: $0))
            }
            .frame(height: Self.rowHeight, alignment: .top)
            .disabled(destination == nil)
            Spacer(minLength: 0)
            HStack(spacing: 7) {
                TimelineStripPowerButton(title: title, enabled: route.enabled) {
                    edit(.init(operation: .power, id: route.id, enabled: !route.enabled))
                }
                .disabled(!acceptsEdits)
                .timelineStripDragControl()
                TimelineStripLabel(title: title, active: route.enabled)
            }
            .timelineStripFooter()
        }
        .padding(.horizontal, 8)
        .padding(.top, 8)
        .timelineStripSurface(width: Self.connectionWidth, background: background)
    }

    @ViewBuilder private func sourceMenu(_ route: TimelineModulation.Route) -> some View {
        Button("None") { edit(.init(operation: .source, id: route.id)) }
        let available = model.destinations.first { $0.destination == route.destination }?.sources ?? model.sources
        let providers = available.filter { $0.track == nil }
        let audio = ["Tracks", "Groups", "Returns"].flatMap { group in
            available.filter { $0.track != nil && $0.group == group }
        }
        if !providers.isEmpty || !audio.isEmpty { Divider() }
        sourceGroups(providers, route: route)
        if !providers.isEmpty && !audio.isEmpty { Divider() }
        sourceGroups(audio, route: route)
    }

    @ViewBuilder private func sourceGroups(_ choices: [TimelineModulation.Source], route: TimelineModulation.Route) -> some View {
        let groups = choices.reduce(into: [String]()) { result, source in
            if !result.contains(sourceKey(source)) { result.append(sourceKey(source)) }
        }
        ForEach(groups, id: \.self) { key in
            let sources = choices.filter { sourceKey($0) == key }
            Menu(sources.first?.group ?? "Sources") {
                ForEach(sources.filter { $0.beat == nil || $0.beat == $0.track }) { source in
                    if let beat = source.beat {
                        let subtracks = sources.filter { $0.beat == beat && $0.track != beat }
                        Menu(source.label) {
                            sourceButton(source, title: "All", route: route)
                            if !subtracks.isEmpty { Divider() }
                            ForEach(subtracks) { sourceButton($0, title: $0.label, route: route) }
                        }
                    } else {
                        sourceButton(source, title: source.label, route: route)
                    }
                }
            }
        }
    }

    private func sourceButton(_ source: TimelineModulation.Source, title: String,
                              route: TimelineModulation.Route) -> some View {
        Button(title) {
            edit(.init(operation: .source, id: route.id, source: source.source, track: source.track))
        }
        .disabled(source.available == false)
    }

    @ViewBuilder private func destinationMenu(_ route: TimelineModulation.Route) -> some View {
        let root = model.destinations.filter { $0.group == nil }
        ForEach(root) { choice in destinationButton(choice, route: route) }
        let groups = model.destinations.reduce(into: [String]()) { result, choice in
            if let group = choice.group, !result.contains(group) { result.append(group) }
        }
        if !root.isEmpty && !groups.isEmpty { Divider() }
        ForEach(groups, id: \.self) { group in
            Menu(group) {
                ForEach(model.destinations.filter { $0.group == group }) { choice in destinationButton(choice, route: route) }
            }
        }
    }

    private func destinationButton(_ choice: TimelineModulation.Choice, route: TimelineModulation.Route) -> some View {
        Button(choice.label) { edit(.init(operation: .assign, id: route.id, destination: choice.destination)) }
    }

    private func sourceLabel(_ route: TimelineModulation.Route) -> String {
        if let source = model.sources.first(where: { $0.source == route.source && $0.track == route.track }) {
            if let beat = source.beat, let parent = model.sources.first(where: { $0.track == beat }) {
                return source.track == beat ? label(parent.label, "All") : label(source.label, parent.label)
            }
            return label(source.group, source.label)
        }
        return route.source == nil && route.track == nil ? "None" : "Unavailable"
    }

    private func sourceKey(_ source: TimelineModulation.Source) -> String { source.groupId?.uuidString ?? source.group }

    private func label(_ group: String?, _ item: String) -> String { group.map { "\($0) · \(item)" } ?? item }

    private func move(_ id: UUID, from source: Int, to target: Int) {
        let routes = routes
        guard acceptsEdits, source != target, routes.indices.contains(target) else { return }
        let boundary = target > source ? target + 1 : target
        let before = routes.indices.contains(boundary) ? routes[boundary].id : nil
        edit(.init(operation: .move, id: id, before: before))
    }
}

struct TimelineModulationSelector<Content: View>: View {
    let title: String
    let value: String
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(spacing: 4) {
            Text(title).font(.system(size: 11)).foregroundStyle(.secondary)
            TimelineUnitMenu(title: title, value: value, content: content)
                .timelineStripDragControl()
        }
        .frame(maxWidth: .infinity)
        .frame(height: TimelineUnitStyle.rowPitch, alignment: .top)
    }
}
